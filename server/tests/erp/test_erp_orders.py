"""F4/F5 订单状态机验收（AC-06）+ 出入库联动与行级合计。"""

from __future__ import annotations

import pytest

from app.errors import ApiError
from app.erp import inventory, master, orders, payments
from app.erp.orders import line_total_minor


def _seed(db):
    from tests.erp.conftest import register

    result = register(db)
    org, admin = result["org"]["id"], result["user"]["id"]
    with db.transaction() as connection:
        customer = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="customer", code="C-1", name="客户")
        supplier = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="supplier", code="S-1", name="供应商")
        product = master.create_master(connection, org_id=org, user_id=admin, kind="product",
                                       code="SKU-SO", name="商品", opening_qty_milli=50_000)
    return {"org": org, "admin": admin, "customer": customer,
            "supplier": supplier, "product": product}


def test_line_total_integer_rounding_is_deterministic() -> None:
    # 1.5 件 × 333 分 × 13% 税 = 564.435 分：金额一律 minor（012_erp_mvp.sql），
    # 整数分四舍五入（中间量 1e-7 分，+5_000_000/10_000_000 即五入），方向确定。
    assert line_total_minor(1500, 333, 1300) == (1500 * 333 * 11300 + 5000000) // 10000000
    assert line_total_minor(1000, 10000, 0) == 10000


def test_sales_state_machine_legal_path_and_illegal_edge(db) -> None:
    """AC-06：合法路径全通；非法迁移（草稿→已结清）拒绝并提示合法边。"""
    seeded = _seed(db)
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    with db.transaction() as connection:
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=seeded["customer"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 10_000,
                    "price_minor": 10_000, "tax_rate_bp": 1300}],
        )
        assert order["status"] == "draft"
        order_id = order["id"]
        # 非法迁移：草稿直接关闭（企图跳到已结清路径）
        with pytest.raises(ApiError) as illegal:
            orders.close_order(connection, org_id=org, user_id=admin, order_id=order_id)
        assert illegal.value.code == "ORDER_TRANSITION_ILLEGAL"
        assert "draft" in illegal.value.message
        # 核销在出库前也不允许（状态机线性口径）
        with pytest.raises(ApiError) as early_payment:
            payments.post_payment(connection, org_id=org, user_id=admin,
                                  order_id=order_id, amount_minor=1)
        assert early_payment.value.code == "PAYMENT_NOT_ALLOWED"
        assert orders.confirm_order(connection, org_id=org, user_id=admin,
                                    order_id=order_id)["status"] == "confirmed"
        partial = orders.move_order(connection, org_id=org, user_id=admin, order_id=order_id,
                                    lines=[{"product_id": product["id"], "qty_milli": 4_000}])
        assert partial["status"] == "partially_shipped"
        with pytest.raises(ApiError) as overflow:
            orders.move_order(connection, org_id=org, user_id=admin, order_id=order_id,
                              lines=[{"product_id": product["id"], "qty_milli": 7_000}])
        assert overflow.value.code == "ORDER_MOVE_OVERFLOW"
        full = orders.move_order(connection, org_id=org, user_id=admin, order_id=order_id,
                                 lines=[{"product_id": product["id"], "qty_milli": 6_000}])
        assert full["status"] == "shipped"
        # 出库后库存守恒：期初 50000 − 10000 = 40000
        assert inventory.current_qty(connection, org, product["id"]) == 40_000
        total = full["total_minor"]
        assert total == line_total_minor(10_000, 10_000, 1300)
        after_partial = payments.post_payment(connection, org_id=org, user_id=admin,
                                              order_id=order_id, amount_minor=total // 2)
        assert after_partial["order_status"] == "partially_paid"
        after_full = payments.post_payment(connection, org_id=org, user_id=admin,
                                           order_id=order_id,
                                           amount_minor=total - total // 2)
        assert after_full["order_status"] == "settled"
        closed = orders.close_order(connection, org_id=org, user_id=admin, order_id=order_id)
        assert closed["status"] == "closed"
        transitions = [t["to_status"] for t in closed["transitions"]]
        assert transitions == ["confirmed", "partially_shipped", "shipped",
                               "partially_paid", "settled", "closed"]


def test_purchase_symmetric_machine_receives_stock(db) -> None:
    seeded = _seed(db)
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    with db.transaction() as connection:
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="purchase",
            party_id=seeded["supplier"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 8_000,
                    "price_minor": 2_000, "tax_rate_bp": 0}],
        )
        order_id = order["id"]
        assert orders.confirm_order(connection, org_id=org, user_id=admin,
                                    order_id=order_id)["status"] == "confirmed"
        before = inventory.current_qty(connection, org, product["id"])
        received = orders.move_order(connection, org_id=org, user_id=admin, order_id=order_id,
                                     lines=[{"product_id": product["id"], "qty_milli": 8_000}])
        assert received["status"] == "received"
        assert inventory.current_qty(connection, org, product["id"]) == before + 8_000
        paid = payments.post_payment(connection, org_id=org, user_id=admin,
                                     order_id=order_id, amount_minor=16_000)
        assert paid["order_status"] == "settled"


def test_cancel_only_from_draft_or_confirmed(db) -> None:
    seeded = _seed(db)
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    with db.transaction() as connection:
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=seeded["customer"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 1_000,
                    "price_minor": 100, "tax_rate_bp": 0}],
        )
        cancelled = orders.cancel_order(connection, org_id=org, user_id=admin,
                                        order_id=order["id"])
        assert cancelled["status"] == "cancelled"
        with pytest.raises(ApiError):
            orders.confirm_order(connection, org_id=org, user_id=admin, order_id=order["id"])


def test_non_admin_cannot_touch_others_order(db) -> None:
    """数据范围：销售只能操作本人订单（本人/本组口径的本人格）。"""
    seeded = _seed(db)
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    from app.multitenant.util import now_ms

    with db.transaction() as connection:
        sales_user_id = "u_sales_%s" % now_ms()
        connection.execute(
            """INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,
            display_name,avatar,created_at_ms,updated_at_ms)
            VALUES(?,?,?,NULL,'active','','',?,?)""",
            (sales_user_id, f"so-{sales_user_id}@example.invalid", "x", now_ms(), now_ms()),
        )
        connection.execute(
            "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'member',?)",
            (org, sales_user_id, now_ms()),
        )
        connection.execute(
            "INSERT INTO erp_members(org_id,user_id,role,created_at_ms) VALUES(?,?,'sales',?)",
            (org, sales_user_id, now_ms()),
        )
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=seeded["customer"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 1_000,
                    "price_minor": 100, "tax_rate_bp": 0}],
        )
        with pytest.raises(ApiError) as denied:
            orders.confirm_order(connection, org_id=org, user_id=sales_user_id,
                                 order_id=order["id"])
        assert denied.value.code == "ORDER_NOT_OWNED"
