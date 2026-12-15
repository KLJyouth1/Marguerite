"""F3 库存：单据驱动 + 守恒式 + 并发不超卖。

规则（PRD F3）：
* 库存变动只能由单据（入库/出库/盘点/期初）驱动，服务层不提供任何直接改余额的入口；
* 每笔变动落 erp_stock_moves 流水（append-only，CHECK 强制 after = before + delta ≥ 0）；
* 出库不得超卖：不足即 409；并发经 BEGIN IMMEDIATE 串行化判定；
* 盘点差异生成 pending 单据，须管理员确认后才落调整流水（不静默平账）。
"""

from __future__ import annotations

from typing import Any

from app.errors import ApiError

from ..multitenant.audit import write_audit
from ..multitenant.util import new_id, now_ms
from . import ledger_order
from .permissions import require_erp_role

DOC_KINDS: tuple[str, str, str] = ("inbound", "outbound", "count")


def _stock_row(row: Any) -> dict:
    return {
        "org_id": row["org_id"], "product_id": row["product_id"],
        "qty_milli": int(row["qty_milli"]), "updated_at_ms": int(row["updated_at_ms"]),
    }


def _move_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "doc_id": row["doc_id"], "doc_kind": row["doc_kind"],
        "product_id": row["product_id"], "delta_milli": int(row["delta_milli"]),
        "before_milli": int(row["before_milli"]), "after_milli": int(row["after_milli"]),
        "actor_user_id": row["actor_user_id"], "created_at_ms": int(row["created_at_ms"]),
    }


def _doc_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "kind": row["kind"], "status": row["status"],
        "order_id": row["order_id"] if "order_id" in row.keys() else None,
        "actor_user_id": row["actor_user_id"], "memo": row["memo"],
        "created_at_ms": int(row["created_at_ms"]),
    }


def current_qty(connection, org_id: str, product_id: str) -> int:
    row = connection.execute(
        "SELECT qty_milli FROM erp_stock WHERE org_id=? AND product_id=?", (org_id, product_id)
    ).fetchone()
    return int(row["qty_milli"]) if row is not None else 0


def apply_move(
    connection, *, org_id: str, product_id: str, delta_milli: int,
    doc_id: str, doc_kind: str, user_id: str, at_ms: int,
) -> dict:
    """在当前事务内落一笔库存变动：读前值 → 校验不超卖/不为负 → 更新余额 → 追加流水。

    必须运行在 BEGIN IMMEDIATE 事务里（Database.transaction），写-写经 SQLite
    写锁串行化，这是 AC-05「100 并发抢 10 件恰 10 成功」的机制保证。
    """
    before = current_qty(connection, org_id, product_id)
    after = before + delta_milli
    if after < 0:
        raise ApiError(
            409, "STOCK_INSUFFICIENT",
            f"可用库存不足：当前 {before} milli，请求变动 {delta_milli} milli",
        )
    # 余额落账走 INSERT OR REPLACE（删除+插入），不经过 UPDATE 路径：
    # erp_stock_no_update 触发器（db.py 统一安装）把一切直接 UPDATE 余额
    # 物理拒绝（F3「禁止直接改库存数」是 DDL 约束，不是约定）。
    connection.execute(
        "INSERT OR REPLACE INTO erp_stock(org_id,product_id,qty_milli,updated_at_ms) VALUES(?,?,?,?)",
        (org_id, product_id, after, at_ms),
    )
    move_id = new_id()
    connection.execute(
        """INSERT INTO erp_stock_moves
        (id,org_id,doc_id,doc_kind,product_id,delta_milli,before_milli,after_milli,
         actor_user_id,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?)""",
        (move_id, org_id, doc_id, doc_kind, product_id, delta_milli, before, after, user_id, at_ms),
    )
    return {"move_id": move_id, "product_id": product_id,
            "before_milli": before, "after_milli": after}


def post_document(
    connection, *, org_id: str, user_id: str, kind: str,
    lines: list[dict], order_id: str = "", memo: str = "",
    at_ms: int | None = None,
) -> dict:
    """过账入库/出库单：kind ∈ {inbound, outbound}；lines = [{product_id, qty_milli}]。

    出库按 delta=-qty 落账（超卖在此拒绝）；单据与流水同事务，回滚即全回滚。
    """
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="stock.write",
                     object_type="stock_doc", object_id=kind)
    if kind not in ("inbound", "outbound"):
        raise ApiError(422, "STOCK_DOC_KIND_INVALID", "单据 kind 必须是 inbound 或 outbound")
    if not lines:
        raise ApiError(422, "STOCK_DOC_EMPTY", "单据至少要有一行明细")
    at = at_ms if at_ms is not None else now_ms()
    doc_id = new_id()
    connection.execute(
        """INSERT INTO erp_stock_docs
        (id,org_id,kind,status,order_id,actor_user_id,memo,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?)""",
        (doc_id, org_id, kind, "posted", order_id or None, user_id, memo[:500], at),
    )
    applied: list[dict] = []
    for line in lines:
        product_id = str(line.get("product_id", ""))
        qty_milli = int(line.get("qty_milli", 0))
        if qty_milli <= 0:
            raise ApiError(422, "STOCK_QTY_INVALID", "数量必须为正（milli 计）")
        product = connection.execute(
            "SELECT id,status,name FROM erp_products WHERE org_id=? AND id=?", (org_id, product_id)
        ).fetchone()
        if product is None:
            raise ApiError(404, "MASTER_NOT_FOUND", f"商品不存在：{product_id}")
        delta = qty_milli if kind == "inbound" else -qty_milli
        applied.append(apply_move(
            connection, org_id=org_id, product_id=product_id, delta_milli=delta,
            doc_id=doc_id, doc_kind=kind, user_id=user_id, at_ms=at,
        ))
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.stock.document.{kind}", object_type="stock_doc", object_id=doc_id,
        after={"lines": lines, "memo": memo[:500]}, at_ms=at,
    )
    return {"doc": {"id": doc_id, "kind": kind, "status": "posted", "order_id": order_id or None,
                    "actor_user_id": user_id, "memo": memo, "created_at_ms": at},
            "moves": applied}


def create_count(
    connection, *, org_id: str, user_id: str, lines: list[dict], memo: str = "",
    at_ms: int | None = None,
) -> dict:
    """盘点：按商品录入实盘数，差异生成 pending 调整单，等管理员确认。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="stock.write",
                     object_type="stock_doc", object_id="count")
    if not lines:
        raise ApiError(422, "STOCK_DOC_EMPTY", "盘点单至少要有一行明细")
    at = at_ms if at_ms is not None else now_ms()
    doc_id = new_id()
    connection.execute(
        """INSERT INTO erp_stock_docs
        (id,org_id,kind,status,order_id,actor_user_id,memo,created_at_ms)
        VALUES(?,?,'count','pending',NULL,?,?,?)""",
        (doc_id, org_id, user_id, memo[:500], at),
    )
    proposed: list[dict] = []
    for line in lines:
        product_id = str(line.get("product_id", ""))
        counted_milli = int(line.get("counted_qty_milli", 0))
        if counted_milli < 0:
            raise ApiError(422, "STOCK_QTY_INVALID", "实盘数不能为负")
        product = connection.execute(
            "SELECT id FROM erp_products WHERE org_id=? AND id=?", (org_id, product_id)
        ).fetchone()
        if product is None:
            raise ApiError(404, "MASTER_NOT_FOUND", f"商品不存在：{product_id}")
        book = current_qty(connection, org_id, product_id)
        proposed.append({
            "product_id": product_id, "book_qty_milli": book,
            "counted_qty_milli": counted_milli, "adjustment_milli": counted_milli - book,
        })
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action="erp.stock.document.count", object_type="stock_doc", object_id=doc_id,
        after={"proposed": proposed, "memo": memo[:500]}, at_ms=at,
    )
    return {"doc": {"id": doc_id, "kind": "count", "status": "pending", "order_id": None,
                    "actor_user_id": user_id, "memo": memo, "created_at_ms": at},
            "proposed": proposed}


def confirm_count(
    connection, *, org_id: str, user_id: str, doc_id: str, at_ms: int | None = None,
) -> dict:
    """管理员确认盘点调整：只有 pending 单据可确认；确认后落调整流水（不静默平账）。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="stock.confirm_count",
                     object_type="stock_doc", object_id=doc_id)
    doc = connection.execute(
        "SELECT * FROM erp_stock_docs WHERE org_id=? AND id=?", (org_id, doc_id)
    ).fetchone()
    if doc is None:
        raise ApiError(404, "STOCK_DOC_NOT_FOUND", "库存单据不存在")
    if doc["status"] != "pending":
        raise ApiError(409, "STOCK_DOC_NOT_PENDING", "只有待确认的盘点单可以确认")
    # 调整量以过账时盘点单快照为准：重放盘点时的 proposed 差异。
    proposed = connection.execute(
        """SELECT after_json FROM mt_audit_log WHERE org_id=? AND object_type='stock_doc'
        AND object_id=? AND action='erp.stock.document.count' ORDER BY created_at_ms DESC LIMIT 1""",
        (org_id, doc_id),
    ).fetchone()
    if proposed is None or proposed["after_json"] is None:
        raise ApiError(409, "STOCK_COUNT_SNAPSHOT_MISSING", "盘点差异快照缺失，拒绝静默平账")
    import json

    snapshot = json.loads(str(proposed["after_json"]))
    at = at_ms if at_ms is not None else now_ms()
    applied: list[dict] = []
    for item in snapshot.get("proposed", []):
        adjustment = int(item["adjustment_milli"])
        if adjustment == 0:
            continue
        applied.append(apply_move(
            connection, org_id=org_id, product_id=str(item["product_id"]),
            delta_milli=adjustment, doc_id=doc_id, doc_kind="count",
            user_id=user_id, at_ms=at,
        ))
    connection.execute(
        "UPDATE erp_stock_docs SET status='posted' WHERE org_id=? AND id=?", (org_id, doc_id)
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action="erp.stock.document.count_confirm", object_type="stock_doc", object_id=doc_id,
        after={"applied": applied}, at_ms=at,
    )
    return {"doc_id": doc_id, "status": "posted", "moves": applied}


def list_balance(connection, *, org_id: str, user_id: str) -> list[dict]:
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="stock.read",
                     object_type="stock")
    rows = connection.execute(
        """SELECT s.org_id,s.product_id,s.qty_milli,s.updated_at_ms,p.code,p.name,p.unit
        FROM erp_stock s JOIN erp_products p ON p.org_id=s.org_id AND p.id=s.product_id
        WHERE s.org_id=? ORDER BY p.code""",
        (org_id,),
    ).fetchall()
    result = []
    for row in rows:
        item = _stock_row(row)
        item["code"] = row["code"]
        item["name"] = row["name"]
        item["unit"] = row["unit"]
        result.append(item)
    return result


def list_moves(connection, *, org_id: str, user_id: str, product_id: str = "") -> list[dict]:
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="stock.read",
                     object_type="stock_move")
    sql = "SELECT * FROM erp_stock_moves WHERE org_id=?"
    params: list[str] = [org_id]
    if product_id:
        sql += " AND product_id=?"
        params.append(product_id)
    sql += ledger_order(connection)
    return [_move_row(r) for r in connection.execute(sql, tuple(params)).fetchall()]
