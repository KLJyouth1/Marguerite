"""F2 主数据：客户/供应商/商品三类 CRUD。

规则：编码租户内唯一；被单据引用的主数据禁删只停用；停用后不可新开单、
历史单据（行级快照）完整可查。
"""

from __future__ import annotations

from typing import Any

from app.errors import ApiError

from ..multitenant.audit import write_audit
from ..multitenant.util import new_id, now_ms
from .permissions import require_erp_role

PARTY_KINDS: tuple[str, str] = ("customer", "supplier")

_CODE_MAX = 64
_NAME_MAX = 200
_SPEC_MAX = 200


def _party_table(kind: str) -> str:
    if kind not in PARTY_KINDS:
        raise ApiError(422, "PARTY_KIND_INVALID", "主数据 kind 必须是 customer 或 supplier")
    return "erp_parties"


def _product_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "code": row["code"], "name": row["name"],
        "unit": row["unit"], "spec": row["spec"], "tax_rate_bp": int(row["tax_rate_bp"]),
        "opening_qty_milli": int(row["opening_qty_milli"]), "status": row["status"],
        "created_at_ms": int(row["created_at_ms"]), "updated_at_ms": int(row["updated_at_ms"]),
    }


def _party_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "kind": row["kind"], "code": row["code"],
        "name": row["name"], "status": row["status"],
        "created_at_ms": int(row["created_at_ms"]), "updated_at_ms": int(row["updated_at_ms"]),
    }


def _check_code_name(code: str, name: str) -> tuple[str, str]:
    code = code.strip()
    name = name.strip()
    if not code or len(code) > _CODE_MAX:
        raise ApiError(422, "MASTER_CODE_INVALID", f"编码必填且不超过 {_CODE_MAX} 字符")
    if not name or len(name) > _NAME_MAX:
        raise ApiError(422, "MASTER_NAME_INVALID", f"名称必填且不超过 {_NAME_MAX} 字符")
    return code, name


def _assert_unique(connection, table: str, org_id: str, code: str, exclude_id: str = "") -> None:
    row = connection.execute(
        f"SELECT id FROM {table} WHERE org_id=? AND code=? AND id<>?", (org_id, code, exclude_id)
    ).fetchone()
    if row is not None:
        raise ApiError(409, "MASTER_CODE_DUPLICATED", "编码在本租户内已存在")


def _assert_deletable(connection, table: str, org_id: str, item_id: str) -> None:
    referenced = connection.execute(
        f"SELECT 1 FROM erp_order_items WHERE org_id=? AND product_id=? LIMIT 1", (org_id, item_id)
    ).fetchone()
    if table == "erp_parties" and referenced is None:
        party_kind = connection.execute(
            "SELECT kind FROM erp_parties WHERE org_id=? AND id=?", (org_id, item_id)
        ).fetchone()
        if party_kind is not None:
            referenced = connection.execute(
                "SELECT 1 FROM erp_orders WHERE org_id=? AND party_id=? LIMIT 1", (org_id, item_id)
            ).fetchone()
    if referenced is not None:
        raise ApiError(409, "MASTER_REFERENCED", "已被单据引用，禁删只停用")


def _deny_missing_master(connection, *, org_id: str, user_id: str, kind: str,
                         item_id: str, role: str) -> None:
    """写路径目标在本租户不存在（含跨租户猜 ID）→ 拒绝留痕后 404。

    F1 异常处理「越权请求 → 拒绝 + 审计记录」/ AC-02「审计留痕」：与 RBAC 403
    同口径写 erp.denied.<action>（after 带生效角色）；对外仍是 404 不泄露存在性。
    读路径不留痕（get_master 的 404 静默）。
    """
    action = "product.write" if kind == "product" else f"{kind}.write"
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.denied.{action}", object_type="master", object_id=item_id,
        before=None, after={"erp_role": role, "action": action},
        result="denied", at_ms=now_ms(),
    )
    raise ApiError(404, "MASTER_NOT_FOUND", "主数据不存在")


def create_master(
    connection,
    *,
    org_id: str,
    user_id: str,
    kind: str,
    code: str,
    name: str,
    unit: str = "件",
    spec: str = "",
    tax_rate_bp: int = 0,
    opening_qty_milli: int = 0,
    at_ms: int | None = None,
) -> dict:
    """新建主数据。kind ∈ {customer, supplier, product}；product 支持期初库存字段。"""
    table = "erp_products" if kind == "product" else _party_table(kind)
    action = f"erp.master.create.{kind}"
    require_erp_role(connection, org_id=org_id, user_id=user_id,
                     action="product.write" if kind == "product" else f"{kind}.write",
                     object_type="master", object_id=code)
    code, name = _check_code_name(code, name)
    spec = str(spec or "").strip()[:_SPEC_MAX]
    unit = str(unit or "件").strip()[:32] or "件"
    if kind == "product":
        if not 0 <= tax_rate_bp <= 13000:
            raise ApiError(422, "TAX_RATE_INVALID", "税率必须在 0–13000bp（0–130%）之间")
        if opening_qty_milli < 0:
            raise ApiError(422, "OPENING_QTY_INVALID", "期初库存不能为负")
    _assert_unique(connection, table, org_id, code)
    item_id = new_id()
    at = at_ms if at_ms is not None else now_ms()
    if kind == "product":
        connection.execute(
            """INSERT INTO erp_products
            (id,org_id,code,name,unit,spec,tax_rate_bp,opening_qty_milli,status,
             created_by_user_id,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,?,?,?,'active',?,?,?)""",
            (item_id, org_id, code, name, unit, spec, tax_rate_bp, opening_qty_milli, user_id, at, at),
        )
        if opening_qty_milli > 0:
            # 期初库存也是一笔流水（doc_kind='initial'），保证守恒式从 0 可追溯。
            connection.execute(
                """INSERT INTO erp_stock(org_id,product_id,qty_milli,updated_at_ms) VALUES(?,?,?,?)""",
                (org_id, item_id, opening_qty_milli, at),
            )
            connection.execute(
                """INSERT INTO erp_stock_moves
                (id,org_id,doc_id,doc_kind,product_id,delta_milli,before_milli,after_milli,
                 actor_user_id,created_at_ms)
                VALUES(?,?,?,?,?,?,0,?,?,?)""",
                (new_id(), org_id, item_id, "initial", item_id, opening_qty_milli,
                 opening_qty_milli, user_id, at),
            )
    else:
        connection.execute(
            """INSERT INTO erp_parties
            (id,org_id,kind,code,name,status,created_by_user_id,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,'active',?,?,?)""",
            (item_id, org_id, kind, code, name, user_id, at, at),
        )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id, action=action,
        object_type="master", object_id=item_id, after={"kind": kind, "code": code, "name": name}, at_ms=at,
    )
    row = connection.execute(f"SELECT * FROM {table} WHERE id=?", (item_id,)).fetchone()
    return _product_row(row) if kind == "product" else _party_row(row)


def update_master(
    connection, *, org_id: str, user_id: str, kind: str, item_id: str,
    name: str | None = None, unit: str | None = None, spec: str | None = None,
    tax_rate_bp: int | None = None, at_ms: int | None = None,
) -> dict:
    """改名/规格/税率等；编码不可改（它是单据引用的稳定键）。"""
    table = "erp_products" if kind == "product" else _party_table(kind)
    role = require_erp_role(connection, org_id=org_id, user_id=user_id,
                            action="product.write" if kind == "product" else f"{kind}.write",
                            object_type="master", object_id=item_id)
    row = connection.execute(
        f"SELECT * FROM {table} WHERE org_id=? AND id=?", (org_id, item_id)
    ).fetchone()
    if row is None:
        _deny_missing_master(connection, org_id=org_id, user_id=user_id,
                             kind=kind, item_id=item_id, role=role)
    before = {"name": row["name"], "status": row["status"]}
    at = at_ms if at_ms is not None else now_ms()
    if kind == "product":
        new_name = row["name"] if name is None else _check_code_name(row["code"], name)[1]
        new_unit = row["unit"] if unit is None else (str(unit).strip()[:32] or "件")
        new_spec = row["spec"] if spec is None else str(spec).strip()[:_SPEC_MAX]
        new_tax = int(row["tax_rate_bp"]) if tax_rate_bp is None else tax_rate_bp
        if not 0 <= new_tax <= 13000:
            raise ApiError(422, "TAX_RATE_INVALID", "税率必须在 0–13000bp 之间")
        connection.execute(
            """UPDATE erp_products SET name=?,unit=?,spec=?,tax_rate_bp=?,updated_at_ms=?
            WHERE org_id=? AND id=?""",
            (new_name, new_unit, new_spec, new_tax, at, org_id, item_id),
        )
    else:
        new_name = row["name"] if name is None else _check_code_name(row["code"], name)[1]
        connection.execute(
            "UPDATE erp_parties SET name=?,updated_at_ms=? WHERE org_id=? AND id=?",
            (new_name, at, org_id, item_id),
        )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.master.update.{kind}", object_type="master", object_id=item_id,
        before=before, after={"name": new_name}, at_ms=at,
    )
    updated = connection.execute(f"SELECT * FROM {table} WHERE id=?", (item_id,)).fetchone()
    return _product_row(updated) if kind == "product" else _party_row(updated)


def disable_master(connection, *, org_id: str, user_id: str, kind: str, item_id: str,
                   at_ms: int | None = None) -> dict:
    table = "erp_products" if kind == "product" else _party_table(kind)
    role = require_erp_role(connection, org_id=org_id, user_id=user_id,
                            action="product.write" if kind == "product" else f"{kind}.write",
                            object_type="master", object_id=item_id)
    row = connection.execute(
        f"SELECT id,status FROM {table} WHERE org_id=? AND id=?", (org_id, item_id)
    ).fetchone()
    if row is None:
        _deny_missing_master(connection, org_id=org_id, user_id=user_id,
                             kind=kind, item_id=item_id, role=role)
    at = at_ms if at_ms is not None else now_ms()
    connection.execute(
        f"UPDATE {table} SET status='disabled',updated_at_ms=? WHERE org_id=? AND id=?",
        (at, org_id, item_id),
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.master.disable.{kind}", object_type="master", object_id=item_id,
        before={"status": row["status"]}, after={"status": "disabled"}, at_ms=at,
    )
    return {"id": item_id, "status": "disabled"}


def delete_master(connection, *, org_id: str, user_id: str, kind: str, item_id: str,
                  at_ms: int | None = None) -> dict:
    """删除仅限从未被引用的主数据；被引用一律 409（禁删只停用）。"""
    table = "erp_products" if kind == "product" else _party_table(kind)
    role = require_erp_role(connection, org_id=org_id, user_id=user_id,
                            action="product.write" if kind == "product" else f"{kind}.write",
                            object_type="master", object_id=item_id)
    row = connection.execute(
        f"SELECT id,code FROM {table} WHERE org_id=? AND id=?", (org_id, item_id)
    ).fetchone()
    if row is None:
        _deny_missing_master(connection, org_id=org_id, user_id=user_id,
                             kind=kind, item_id=item_id, role=role)
    _assert_deletable(connection, table, org_id, item_id)
    at = at_ms if at_ms is not None else now_ms()
    connection.execute(f"DELETE FROM {table} WHERE org_id=? AND id=?", (org_id, item_id))
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.master.delete.{kind}", object_type="master", object_id=item_id,
        before={"code": row["code"]}, after=None, at_ms=at,
    )
    return {"id": item_id, "deleted": True}


def list_master(connection, *, org_id: str, user_id: str, kind: str, include_disabled: bool = True) -> list[dict]:
    table = "erp_products" if kind == "product" else _party_table(kind)
    require_erp_role(connection, org_id=org_id, user_id=user_id,
                     action=f"{'product' if kind == 'product' else kind}.read",
                     object_type="master")
    sql = f"SELECT * FROM {table} WHERE org_id=?"
    if not include_disabled:
        sql += " AND status='active'"
    sql += " ORDER BY code"
    rows = connection.execute(sql, (org_id,)).fetchall()
    return [_product_row(r) if kind == "product" else _party_row(r) for r in rows]


def get_master(connection, *, org_id: str, user_id: str, kind: str, item_id: str) -> dict:
    table = "erp_products" if kind == "product" else _party_table(kind)
    require_erp_role(connection, org_id=org_id, user_id=user_id,
                     action=f"{'product' if kind == 'product' else kind}.read",
                     object_type="master", object_id=item_id)
    row = connection.execute(
        f"SELECT * FROM {table} WHERE org_id=? AND id=?", (org_id, item_id)
    ).fetchone()
    if row is None:
        raise ApiError(404, "MASTER_NOT_FOUND", "主数据不存在")
    return _product_row(row) if kind == "product" else _party_row(row)


def assert_active_master(connection, org_id: str, kind: str, item_id: str) -> dict:
    """开单前的主数据可用性校验：必须存在且 active（停用不可新开单）。"""
    table = "erp_products" if kind == "product" else _party_table(kind)
    row = connection.execute(
        f"SELECT * FROM {table} WHERE org_id=? AND id=?", (org_id, item_id)
    ).fetchone()
    if row is None:
        raise ApiError(404, "MASTER_NOT_FOUND", "主数据不存在")
    if row["status"] != "active":
        raise ApiError(409, "MASTER_DISABLED", "主数据已停用，不可新开单")
    return _product_row(row) if kind == "product" else _party_row(row)
