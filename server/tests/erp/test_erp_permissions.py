"""F1 权限矩阵逐格 + 租户隔离负例（AC-02 / AC-03）。"""

from __future__ import annotations

import json

import pytest

from app.errors import ApiError
from app.erp import inventory, master, orders, payments, reports


def _owner(database, email: str = "owner@example.invalid"):
    from tests.erp.conftest import register

    result = register(database, email=email)
    return result["org"]["id"], result["user"]["id"]


def _grant(database, org_id: str, email: str, role: str | None) -> str:
    """给既有邮箱用户建 mt 成员行；role 非 None 时再写 ERP 角色授权行，返回 user_id。"""
    from app.multitenant.util import now_ms

    with database.transaction() as connection:
        user = connection.execute("SELECT id FROM mt_users WHERE email=?", (email,)).fetchone()
        user_id = user["id"]
        connection.execute(
            "INSERT OR IGNORE INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'member',?)",
            (org_id, user_id, now_ms()),
        )
        if role is not None:
            connection.execute(
                """INSERT INTO erp_members(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)
                ON CONFLICT(org_id,user_id) DO UPDATE SET role=excluded.role""",
                (org_id, user_id, role, now_ms()),
            )
    return user_id


@pytest.fixture()
def seeded(db):
    """一个租户：管理员 + 六类角色用户各一 + 基础主数据。"""
    org, admin = _owner(db)
    emails = {
        "sales": "sales@example.invalid",
        "purchase": "purchase@example.invalid",
        "warehouse": "warehouse@example.invalid",
        "finance": "finance@example.invalid",
        "viewer": "viewer@example.invalid",
        "none": "nobody@example.invalid",
    }
    from tests.erp.conftest import register

    for email in emails.values():
        # 直接管一个跨租户账号：先注册为独立租户主，再加为本租户成员。
        register(db, email=email, org_name=f"Org-{email}")
    roles = {"sales": "sales", "purchase": "purchase", "warehouse": "warehouse",
             "finance": "finance", "viewer": "viewer"}
    users = {name: _grant(db, org, email, roles.get(name)) for name, email in emails.items()}
    with db.transaction() as connection:
        customer = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="customer", code="C-1", name="客户")
        supplier = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="supplier", code="S-1", name="供应商")
        product = master.create_master(connection, org_id=org, user_id=admin, kind="product",
                                       code="SKU-1", name="商品", opening_qty_milli=100_000)
    return {"org": org, "admin": admin, "users": users,
            "customer": customer, "supplier": supplier, "product": product}


def test_role_matrix_denials_are_cell_by_cell(db, seeded) -> None:
    org, users = seeded["org"], seeded["users"]
    product_id = seeded["product"]["id"]
    matrix_cases = [
        # (用户, 函数, 期望)
        ("warehouse", lambda c: payments.post_payment(
            c, org_id=org, user_id=users["warehouse"], order_id="x", amount_minor=1), 403),
        ("warehouse", lambda c: master.delete_master(
            c, org_id=org, user_id=users["warehouse"], kind="customer",
            item_id=seeded["customer"]["id"]), 403),
        ("warehouse", lambda c: reports.audit_entries(c, org_id=org, user_id=users["warehouse"]), 403),
        ("sales", lambda c: inventory.post_document(
            c, org_id=org, user_id=users["sales"], kind="inbound",
            lines=[{"product_id": product_id, "qty_milli": 1}]), 403),
        ("viewer", lambda c: master.create_master(
            c, org_id=org, user_id=users["viewer"], kind="product",
            code="SKU-X", name="只读不可建"), 403),
        ("finance", lambda c: master.create_master(
            c, org_id=org, user_id=users["finance"], kind="customer",
            code="C-X", name="财务不可建客户"), 403),
    ]
    for name, call, expected in matrix_cases:
        with db.transaction() as connection:
            with pytest.raises(ApiError) as denied:
                call(connection)
            assert denied.value.status_code == expected, f"角色 {name} 矩阵格不符合预期"
    # finance 可读审计；viewer 可读库存/报表但不可写
    with db.transaction() as connection:
        assert reports.audit_entries(connection, org_id=org, user_id=users["finance"]) is not None
        assert inventory.list_balance(connection, org_id=org, user_id=users["viewer"]) is not None


def test_member_without_erp_role_is_denied_by_default(db, seeded) -> None:
    """默认拒绝：成员无 ERP 授权行 → 一切写操作 403。"""
    org = seeded["org"]
    with db.transaction() as connection:
        with pytest.raises(ApiError) as denied:
            inventory.post_document(
                connection, org_id=org, user_id=seeded["users"]["none"], kind="inbound",
                lines=[{"product_id": seeded["product"]["id"], "qty_milli": 1}],
            )
        assert denied.value.status_code == 403


def test_cross_tenant_access_is_404_and_audited(db, seeded) -> None:
    """AC-02：租户 B 访问租户 A 资源 → 404 不泄露存在性；拒绝留审计。"""
    org_b, admin_b = _owner(db, email="owner-b@example.invalid")
    target_id = seeded["product"]["id"]
    with db.transaction() as connection:
        with pytest.raises(ApiError) as read_denied:
            master.get_master(connection, org_id=org_b, user_id=admin_b,
                              kind="product", item_id=target_id)
        assert read_denied.value.status_code == 404
        with pytest.raises(ApiError) as write_denied:
            master.disable_master(connection, org_id=org_b, user_id=admin_b,
                                  kind="product", item_id=target_id)
        assert write_denied.value.status_code == 404
        # 越权拒绝留痕（写路径），读路径不留 org B 的痕（404 在成员检查处先发生）
        rows = connection.execute(
            "SELECT action,after_json FROM mt_audit_log WHERE org_id=? AND action LIKE 'erp.denied.%'",
            (org_b,),
        ).fetchall()
        assert rows, "越权拒绝必须留审计"
        assert "erp_role" in json.loads(rows[0]["after_json"])


def test_warehouse_cannot_confirm_count_only_admin(db, seeded) -> None:
    """盘点差异确认是管理员专属格（AC-03 矩阵逐格）。"""
    org, users = seeded["org"], seeded["users"]
    with db.transaction() as connection:
        count = inventory.create_count(
            connection, org_id=org, user_id=users["warehouse"],
            lines=[{"product_id": seeded["product"]["id"], "counted_qty_milli": 90_000}],
        )
        with pytest.raises(ApiError) as denied:
            inventory.confirm_count(connection, org_id=org, user_id=users["warehouse"],
                                    doc_id=count["doc"]["id"])
        assert denied.value.status_code == 403
        confirmed = inventory.confirm_count(connection, org_id=org, user_id=seeded["admin"],
                                            doc_id=count["doc"]["id"])
        assert confirmed["status"] == "posted"
