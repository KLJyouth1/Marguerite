"""F4/F5 销售与采购订单：状态机 + 快照 + 出入库联动。

状态机（PRD F4，采购侧对称）：
  sales:    draft → confirmed → partially_shipped → shipped → partially_paid → settled → closed（+ cancelled）
  purchase: draft → confirmed → partially_received → received → partially_paid → settled → closed（+ cancelled）
* 只允许合法边（FORWARD_EDGES / REVERSAL_EDGES），非法迁移 422 并提示合法边；
* 迁移留痕 erp_order_transitions（append-only）；
* 确认后可出库量 = 订单量 − 已出库量（行级 moved_milli）；
* 行级金额整数分四舍五入（中间量毫分精度，确定性），合计 = Σ行；
* 商品/客户/供应商快照固化在行上，主数据改名不改历史单据。
"""

from __future__ import annotations

import json
from typing import Any

from app.errors import ApiError

from ..multitenant.audit import write_audit
from ..multitenant.util import new_id, now_ms
from . import inventory, ledger_order
from .permissions import require_erp_role

SALES_STATUSES: tuple[str, ...] = (
    "draft", "confirmed", "partially_shipped", "shipped", "partially_paid", "settled", "closed",
)
PURCHASE_STATUSES: tuple[str, ...] = (
    "draft", "confirmed", "partially_received", "received", "partially_paid", "settled", "closed",
)
# 红冲回退边：核销被冲回时允许的状态回退（同样留痕、同样受状态机约束）。
REVERSAL_EDGES: dict[str, tuple[tuple[str, str], ...]] = {
    "settled": (
        ("settled", "partially_paid"), ("settled", "shipped"), ("settled", "received"),
    ),
    "partially_paid": (("partially_paid", "shipped"), ("partially_paid", "received")),
}

FORWARD_EDGES: dict[str, tuple[tuple[str, str], ...]] = {
    "sales": (
        ("draft", "confirmed"), ("draft", "cancelled"),
        ("confirmed", "partially_shipped"), ("confirmed", "shipped"), ("confirmed", "cancelled"),
        ("partially_shipped", "partially_shipped"), ("partially_shipped", "shipped"),
        ("shipped", "partially_paid"), ("shipped", "settled"), ("shipped", "closed"),
        ("partially_paid", "partially_paid"), ("partially_paid", "settled"),
        ("settled", "closed"),
    ),
    "purchase": (
        ("draft", "confirmed"), ("draft", "cancelled"),
        ("confirmed", "partially_received"), ("confirmed", "received"), ("confirmed", "cancelled"),
        ("partially_received", "partially_received"), ("partially_received", "received"),
        ("received", "partially_paid"), ("received", "settled"), ("received", "closed"),
        ("partially_paid", "partially_paid"), ("partially_paid", "settled"),
        ("settled", "closed"),
    ),
}


def _write_action(kind: str) -> str:
    return "order.sales.write" if kind == "sales" else "order.purchase.write"


def _read_action(kind: str) -> str:
    return "order.sales.read" if kind == "sales" else "order.purchase.read"


def _movement_status(kind: str, any_moved: bool, all_moved: bool) -> str:
    if kind == "sales":
        return "shipped" if all_moved else "partially_shipped"
    return "received" if all_moved else "partially_received"


def _movement_done_status(kind: str) -> str:
    return "shipped" if kind == "sales" else "received"


def line_total_minor(qty_milli: int, price_minor: int, tax_rate_bp: int) -> int:
    """行级含税总额（分/minor）：qty(milli) × price(minor) × (1 + tax_bp/10000)。

    金额一律 minor（012_erp_mvp.sql 设计边界）：中间量 raw 的单位是 1e-7 分，
    整数分四舍五入（+5_000_000 / 10_000_000 即五入），全程整数运算、方向确定，
    保证合计 = Σ行 且对平差恒 0.00。
    """
    raw = qty_milli * price_minor * (10_000 + tax_rate_bp)
    return (raw + 5_000_000) // 10_000_000


def _order_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "kind": row["kind"], "doc_no": row["doc_no"],
        "party_id": row["party_id"], "status": row["status"],
        "total_minor": int(row["total_minor"]), "owner_user_id": row["owner_user_id"],
        "created_at_ms": int(row["created_at_ms"]), "updated_at_ms": int(row["updated_at_ms"]),
    }


def _item_row(row: Any) -> dict:
    return {
        "id": row["id"], "order_id": row["order_id"], "product_id": row["product_id"],
        "snapshot": json.loads(str(row["snapshot_json"])),
        "qty_milli": int(row["qty_milli"]), "price_minor": int(row["price_minor"]),
        "tax_rate_bp": int(row["tax_rate_bp"]),
        "line_total_minor": int(row["line_total_minor"]),
        "moved_milli": int(row["moved_milli"]),
    }


def get_order(connection, *, org_id: str, user_id: str, order_id: str) -> dict:
    order = connection.execute(
        "SELECT * FROM erp_orders WHERE org_id=? AND id=?", (org_id, order_id)
    ).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    require_erp_role(connection, org_id=org_id, user_id=user_id,
                     action=_read_action(str(order["kind"])),
                     object_type="order", object_id=order_id)
    items = connection.execute(
        "SELECT * FROM erp_order_items WHERE org_id=? AND order_id=? ORDER BY id", (org_id, order_id)
    ).fetchall()
    transitions = connection.execute(
        "SELECT * FROM erp_order_transitions WHERE org_id=? AND order_id=?"
        + ledger_order(connection),
        (org_id, order_id),
    ).fetchall()
    return {
        **_order_row(order),
        "items": [_item_row(r) for r in items],
        "transitions": [dict(r) for r in transitions],
    }


def list_orders(connection, *, org_id: str, user_id: str, kind: str,
                status: str = "") -> list[dict]:
    require_erp_role(connection, org_id=org_id, user_id=user_id, action=_read_action(kind),
                     object_type="order")
    sql = "SELECT * FROM erp_orders WHERE org_id=? AND kind=?"
    params: list[str] = [org_id, kind]
    if status:
        sql += " AND status=?"
        params.append(status)
    sql += " ORDER BY created_at_ms DESC, id"
    return [_order_row(r) for r in connection.execute(sql, tuple(params)).fetchall()]


def create_order(
    connection, *, org_id: str, user_id: str, kind: str, party_id: str,
    items: list[dict], doc_no: str = "", memo: str = "", at_ms: int | None = None,
) -> dict:
    """开单（草稿）：校验角色/主数据可用性，行级快照固化，合计 = Σ行。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action=_write_action(kind),
                     object_type="order", object_id=kind)
    if kind not in ("sales", "purchase"):
        raise ApiError(422, "ORDER_KIND_INVALID", "订单 kind 必须是 sales 或 purchase")
    if not items:
        raise ApiError(422, "ORDER_ITEMS_EMPTY", "订单至少要有一行明细")
    party_kind = "customer" if kind == "sales" else "supplier"
    from . import master as master_service

    master_service.assert_active_master(connection, org_id, party_kind, party_id)
    at = at_ms if at_ms is not None else now_ms()
    order_id = new_id()
    doc_no = doc_no.strip()
    if not doc_no:
        doc_no = f"{'SO' if kind == 'sales' else 'PO'}-{at}-{new_id()[:8]}"
    if len(doc_no) > 80:
        raise ApiError(422, "ORDER_DOC_NO_INVALID", "单据号过长（≤80）")
    existing = connection.execute(
        "SELECT 1 FROM erp_orders WHERE org_id=? AND doc_no=?", (org_id, doc_no)
    ).fetchone()
    if existing is not None:
        raise ApiError(409, "ORDER_DOC_NO_DUPLICATED", "单据号在本租户内已存在")
    total = 0
    for item in items:
        product_id = str(item.get("product_id", ""))
        qty_milli = int(item.get("qty_milli", 0))
        price_minor = int(item.get("price_minor", 0))
        tax_rate_bp = int(item.get("tax_rate_bp", 0))
        if qty_milli <= 0:
            raise ApiError(422, "ORDER_QTY_INVALID", "行数量必须为正（milli 计）")
        if price_minor < 0:
            raise ApiError(422, "ORDER_PRICE_INVALID", "行单价不能为负")
        if not 0 <= tax_rate_bp <= 13000:
            raise ApiError(422, "TAX_RATE_INVALID", "税率必须在 0–13000bp 之间")
        product = master_service.assert_active_master(connection, org_id, "product", product_id)
        snapshot = {
            "product_id": product["id"], "code": product["code"], "name": product["name"],
            "unit": product["unit"], "spec": product["spec"], "tax_rate_bp": product["tax_rate_bp"],
            "memo": memo[:200],
        }
        line_total = line_total_minor(qty_milli, price_minor, tax_rate_bp)
        total += line_total
        connection.execute(
            """INSERT INTO erp_order_items
            (id,org_id,order_id,product_id,snapshot_json,qty_milli,price_minor,tax_rate_bp,
             line_total_minor,moved_milli)
            VALUES(?,?,?,?,?,?,?,?,?,0)""",
            (new_id(), org_id, order_id, product_id, json.dumps(snapshot, ensure_ascii=False),
             qty_milli, price_minor, tax_rate_bp, line_total),
        )
    connection.execute(
        """INSERT INTO erp_orders
        (id,org_id,kind,doc_no,party_id,status,total_minor,owner_user_id,
         cancelled_at_ms,closed_at_ms,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,'draft',?,?,NULL,NULL,?,?)""",
        (order_id, org_id, kind, doc_no, party_id, total,
         # 非管理员只能给自己开单（数据范围：本人）；管理员可代任一成员开单。
         str(items[0].get("owner_user_id", user_id)) if _is_admin(connection, org_id, user_id) else user_id,
         at, at),
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.order.create.{kind}", object_type="order", object_id=order_id,
        after={"doc_no": doc_no, "total_minor": total}, at_ms=at,
    )
    order = connection.execute("SELECT * FROM erp_orders WHERE id=?", (order_id,)).fetchone()
    return _order_row(order)


def _is_admin(connection, org_id: str, user_id: str) -> bool:
    row = connection.execute(
        "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id)
    ).fetchone()
    return row is not None and row["role"] in ("owner", "admin")


def _transition(
    connection, *, org_id: str, order_row: Any, to_status: str, reason: str,
    user_id: str, at_ms: int,
) -> None:
    kind = str(order_row["kind"])
    order_id = str(order_row["id"])
    from_status = str(order_row["status"])
    if from_status == to_status:
        return
    legal = {to for frm, to in FORWARD_EDGES[kind] if frm == from_status}
    if (from_status, to_status) not in REVERSAL_EDGES.get(from_status, ()):  # type: ignore[comparison-overlap]
        if to_status not in legal:
            raise ApiError(
                422, "ORDER_TRANSITION_ILLEGAL",
                f"非法状态迁移 {from_status} → {to_status}；合法迁移：{sorted(legal) or '无'}",
            )
    connection.execute(
        """INSERT INTO erp_order_transitions
        (id,org_id,order_id,from_status,to_status,reason,actor_user_id,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?)""",
        (new_id(), org_id, order_id, from_status, to_status, reason[:200], user_id, at_ms),
    )
    extra = ""
    params: list[Any] = [to_status, at_ms]
    if to_status == "cancelled":
        extra = ",cancelled_at_ms=?"
        params.append(at_ms)
    if to_status == "closed":
        extra = ",closed_at_ms=?"
        params.append(at_ms)
    params.append(order_id)
    connection.execute(f"UPDATE erp_orders SET status=?,updated_at_ms=?{extra} WHERE id=?", tuple(params))
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.order.transition.{kind}", object_type="order", object_id=order_id,
        before={"status": from_status}, after={"status": to_status, "reason": reason[:200]}, at_ms=at_ms,
    )


def confirm_order(connection, *, org_id: str, user_id: str, order_id: str,
                  at_ms: int | None = None) -> dict:
    return _simple_transition(connection, org_id=org_id, user_id=user_id, order_id=order_id,
                              to_status="confirmed", reason="confirm", at_ms=at_ms)


def cancel_order(connection, *, org_id: str, user_id: str, order_id: str,
                 at_ms: int | None = None) -> dict:
    return _simple_transition(connection, org_id=org_id, user_id=user_id, order_id=order_id,
                              to_status="cancelled", reason="cancel", at_ms=at_ms)


def close_order(connection, *, org_id: str, user_id: str, order_id: str,
                at_ms: int | None = None) -> dict:
    order = _load_order_for_write(connection, org_id=org_id, user_id=user_id, order_id=order_id)
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="order.close",
                     object_type="order", object_id=order_id)
    at = at_ms if at_ms is not None else now_ms()
    _transition(connection, org_id=org_id, order_row=order, to_status="closed",
                reason="close", user_id=user_id, at_ms=at)
    return get_order(connection, org_id=org_id, user_id=user_id, order_id=order_id)


def _simple_transition(connection, *, org_id: str, user_id: str, order_id: str,
                       to_status: str, reason: str, at_ms: int | None) -> dict:
    order = _load_order_for_write(connection, org_id=org_id, user_id=user_id, order_id=order_id)
    at = at_ms if at_ms is not None else now_ms()
    _transition(connection, org_id=org_id, order_row=order, to_status=to_status,
                reason=reason, user_id=user_id, at_ms=at)
    return get_order(connection, org_id=org_id, user_id=user_id, order_id=order_id)


def _load_order_for_write(connection, *, org_id: str, user_id: str, order_id: str) -> Any:
    order = connection.execute(
        "SELECT * FROM erp_orders WHERE org_id=? AND id=?", (org_id, order_id)
    ).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    role = require_erp_role(connection, org_id=org_id, user_id=user_id,
                            action=_write_action(str(order["kind"])),
                            object_type="order", object_id=order_id)
    if str(order["owner_user_id"]) != user_id and role != "admin":
        raise ApiError(403, "ORDER_NOT_OWNED", "非管理员只能操作本人订单")
    return order


def move_order(connection, *, org_id: str, user_id: str, order_id: str,
               lines: list[dict], at_ms: int | None = None) -> dict:
    """出库（sales）/入库（purchase）：驱动库存 + 行级 moved_milli + 状态迁移。

    可出/可入量 = 行数量 − moved_milli；超出即 409。库存不足（超卖）由
    inventory.apply_move 拒绝，事务回滚保证单据与库存一致。
    """
    order = _load_order_for_write(connection, org_id=org_id, user_id=user_id, order_id=order_id)
    kind = str(order["kind"])
    if kind not in ("sales", "purchase"):
        raise ApiError(422, "ORDER_KIND_INVALID", "订单 kind 必须是 sales 或 purchase")
    status = str(order["status"])
    if status not in ("confirmed", "partially_shipped", "partially_received"):
        raise ApiError(422, "ORDER_TRANSITION_ILLEGAL",
                       f"当前状态 {status} 不允许出库/入库；须先确认订单")
    if not lines:
        raise ApiError(422, "ORDER_MOVE_EMPTY", "出库/入库至少要有一行明细")
    at = at_ms if at_ms is not None else now_ms()
    items = {
        str(r["product_id"]): r
        for r in connection.execute(
            "SELECT * FROM erp_order_items WHERE org_id=? AND order_id=?", (org_id, order_id)
        ).fetchall()
    }
    doc_id = new_id()
    doc_kind = "outbound" if kind == "sales" else "inbound"
    connection.execute(
        """INSERT INTO erp_stock_docs
        (id,org_id,kind,status,order_id,actor_user_id,memo,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?)""",
        (doc_id, org_id, doc_kind, "posted", order_id, user_id, "", at),
    )
    moves = []
    for line in lines:
        product_id = str(line.get("product_id", ""))
        qty_milli = int(line.get("qty_milli", 0))
        item = items.get(product_id)
        if item is None:
            raise ApiError(422, "ORDER_ITEM_NOT_FOUND", f"订单行不存在：{product_id}")
        remaining = int(item["qty_milli"]) - int(item["moved_milli"])
        if qty_milli <= 0 or qty_milli > remaining:
            raise ApiError(
                409, "ORDER_MOVE_OVERFLOW",
                f"可出/可入量不足：行剩余 {remaining} milli，请求 {qty_milli} milli",
            )
        delta = -qty_milli if kind == "sales" else qty_milli
        moves.append(inventory.apply_move(
            connection, org_id=org_id, product_id=product_id, delta_milli=delta,
            doc_id=doc_id, doc_kind=doc_kind, user_id=user_id, at_ms=at,
        ))
        connection.execute(
            "UPDATE erp_order_items SET moved_milli=moved_milli+? WHERE org_id=? AND order_id=? AND product_id=?",
            (qty_milli, org_id, order_id, product_id),
        )
    updated = connection.execute(
        "SELECT * FROM erp_order_items WHERE org_id=? AND order_id=?", (org_id, order_id)
    ).fetchall()
    any_moved = any(int(r["moved_milli"]) > 0 for r in updated)
    all_moved = all(int(r["moved_milli"]) >= int(r["qty_milli"]) for r in updated)
    _transition(
        connection, org_id=org_id, order_row=order,
        to_status=_movement_status(kind, any_moved, all_moved),
        reason=f"{doc_kind}:{doc_id}", user_id=user_id, at_ms=at,
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.order.{doc_kind}", object_type="order", object_id=order_id,
        after={"doc_id": doc_id, "moves": moves}, at_ms=at,
    )
    return get_order(connection, org_id=org_id, user_id=user_id, order_id=order_id)


def effective_paid_minor(connection, org_id: str, order_id: str) -> int:
    row = connection.execute(
        """SELECT COALESCE(SUM(CASE WHEN status='posted' THEN amount_minor ELSE -amount_minor END),0)
        AS paid FROM erp_payments WHERE org_id=? AND order_id=?""",
        (org_id, order_id),
    ).fetchone()
    return int(row["paid"])


def paid_status_target(kind: str, paid_minor: int, total_minor: int,
                       movement_status: str) -> str:
    """按有效核销额推导收款态：0 → 出库完成态；部分 → partially_paid；足额 → settled。"""
    if paid_minor <= 0:
        return movement_status
    if paid_minor >= total_minor and total_minor > 0:
        return "settled"
    return "partially_paid"
