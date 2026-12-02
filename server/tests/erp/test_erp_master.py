"""F2 主数据验收（AC-07 + 唯一性 + 停用边界）。"""

from __future__ import annotations

import pytest

from app.errors import ApiError
from app.erp import master, orders


def _owner(database):
    from tests.erp.conftest import register

    result = register(database)
    return result["org"]["id"], result["user"]["id"]


def test_product_crud_and_tenant_unique_code(db) -> None:
    org_a, admin_a = _owner(db)
    with db.transaction() as connection:
        product = master.create_master(
            connection, org_id=org_a, user_id=admin_a, kind="product",
            code="SKU-001", name="示踪弹", unit="件", tax_rate_bp=1300, opening_qty_milli=0,
        )
        assert product["status"] == "active"
        with pytest.raises(ApiError) as duplicated:
            master.create_master(
                connection, org_id=org_a, user_id=admin_a, kind="product",
                code="SKU-001", name="重复编码",
            )
        assert duplicated.value.code == "MASTER_CODE_DUPLICATED"
        updated = master.update_master(
            connection, org_id=org_a, user_id=admin_a, kind="product",
            item_id=product["id"], name="示踪弹 II",
        )
        assert updated["name"] == "示踪弹 II"
        listing = master.list_master(connection, org_id=org_a, user_id=admin_a, kind="product")
        assert [p["code"] for p in listing] == ["SKU-001"]


def test_referenced_product_delete_rejected_only_disable(db) -> None:
    """AC-07：商品已被订单引用 → 删除拒绝，只可停用；历史单据快照不变。"""
    org, admin = _owner(db)
    with db.transaction() as connection:
        customer = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="customer", code="C-001", name="客户一")
        product = master.create_master(connection, org_id=org, user_id=admin,
                                       kind="product", code="SKU-007", name="道具箱")
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=customer["id"],
            items=[{"product_id": product["id"], "qty_milli": 2000,
                    "price_minor": 5000, "tax_rate_bp": 1300}],
        )
        with pytest.raises(ApiError) as referenced:
            master.delete_master(connection, org_id=org, user_id=admin,
                                 kind="product", item_id=product["id"])
        assert referenced.value.code == "MASTER_REFERENCED"
        master.update_master(connection, org_id=org, user_id=admin, kind="product",
                             item_id=product["id"], name="改名后的道具箱")
        snapshot = orders.get_order(connection, org_id=org, user_id=admin,
                                    order_id=order["id"])["items"][0]["snapshot"]
        assert snapshot["name"] == "道具箱"
        master.disable_master(connection, org_id=org, user_id=admin, kind="product",
                              item_id=product["id"])
        detail = orders.get_order(connection, org_id=org, user_id=admin, order_id=order["id"])
        assert detail["status"] == "draft"
        with pytest.raises(ApiError) as disabled:
            orders.create_order(
                connection, org_id=org, user_id=admin, kind="sales", party_id=customer["id"],
                items=[{"product_id": product["id"], "qty_milli": 1000,
                        "price_minor": 100, "tax_rate_bp": 0}],
            )
        assert disabled.value.code == "MASTER_DISABLED"


def test_unreferenced_master_deletable(db) -> None:
    org, admin = _owner(db)
    with db.transaction() as connection:
        product = master.create_master(connection, org_id=org, user_id=admin,
                                       kind="product", code="SKU-DELETE", name="可删商品")
        result = master.delete_master(connection, org_id=org, user_id=admin,
                                      kind="product", item_id=product["id"])
        assert result["deleted"] is True


def test_opening_stock_creates_traceable_initial_move(db) -> None:
    org, admin = _owner(db)
    with db.transaction() as connection:
        master.create_master(connection, org_id=org, user_id=admin, kind="product",
                             code="SKU-OPEN", name="期初商品", opening_qty_milli=5000)
        moves = connection.execute(
            "SELECT delta_milli,before_milli,after_milli FROM erp_stock_moves WHERE org_id=?",
            (org,),
        ).fetchall()
        assert len(moves) == 1
        assert (int(moves[0]["delta_milli"]), int(moves[0]["before_milli"]),
                int(moves[0]["after_milli"])) == (5000, 0, 5000)
