"""F3 库存验收：守恒（AC-04）、并发不超卖（AC-05）、流水可追溯。"""

from __future__ import annotations

import sqlite3
import threading

import pytest

from app.errors import ApiError
from app.erp import inventory, master


def _seed(db, opening_milli: int) -> tuple[str, str, str]:
    from tests.erp.conftest import register

    result = register(db)
    org, admin = result["org"]["id"], result["user"]["id"]
    with db.transaction() as connection:
        product = master.create_master(connection, org_id=org, user_id=admin, kind="product",
                                       code="SKU-INV", name="库存商品",
                                       opening_qty_milli=opening_milli)
    return org, admin, product["id"]


def test_conservation_chain_traceable(db) -> None:
    """AC-04：期初 100，入库 20，出库 30，盘亏 5 → 期末 85；每笔前后值可追溯。"""
    org, admin, product_id = _seed(db, opening_milli=100_000)
    with db.transaction() as connection:
        inventory.post_document(connection, org_id=org, user_id=admin, kind="inbound",
                                lines=[{"product_id": product_id, "qty_milli": 20_000}])
        inventory.post_document(connection, org_id=org, user_id=admin, kind="outbound",
                                lines=[{"product_id": product_id, "qty_milli": 30_000}])
        count = inventory.create_count(connection, org_id=org, user_id=admin,
                                       lines=[{"product_id": product_id,
                                               "counted_qty_milli": 85_000}])
        inventory.confirm_count(connection, org_id=org, user_id=admin,
                                doc_id=count["doc"]["id"])
        moves = inventory.list_moves(connection, org_id=org, user_id=admin,
                                     product_id=product_id)
        assert [(m["before_milli"], m["after_milli"]) for m in moves] == [
            (0, 100_000), (100_000, 120_000), (120_000, 90_000), (90_000, 85_000),
        ]
        balance = inventory.list_balance(connection, org_id=org, user_id=admin)
        assert balance[0]["qty_milli"] == 85_000


def test_direct_ledger_forgery_rejected_by_check(db) -> None:
    """绕过单据直接改流水/余额被 DDL 约束拒绝（守恒是物理约束，不是约定）。"""
    org, admin, product_id = _seed(db, opening_milli=10_000)
    path = str(db.url).removeprefix("sqlite:///")
    with sqlite3.connect(path) as raw:
        with pytest.raises(sqlite3.IntegrityError):
            raw.execute(
                """INSERT INTO erp_stock_moves
                (id,org_id,doc_id,doc_kind,product_id,delta_milli,before_milli,after_milli,
                 actor_user_id,created_at_ms) VALUES('fake',?,?,?,?,-1000,?,100000,?,1)""",
                (org, "doc", "count", product_id, 10_000, admin),
            )
        with pytest.raises(sqlite3.IntegrityError):
            raw.execute(
                "UPDATE erp_stock SET qty_milli=999999 WHERE org_id=? AND product_id=?",
                (org, product_id),
            )


def test_outbound_over_stock_rejected(db) -> None:
    org, admin, product_id = _seed(db, opening_milli=5_000)
    with db.transaction() as connection:
        with pytest.raises(ApiError) as oversell:
            inventory.post_document(connection, org_id=org, user_id=admin, kind="outbound",
                                    lines=[{"product_id": product_id, "qty_milli": 6_000}])
        assert oversell.value.code == "STOCK_INSUFFICIENT"


def test_100_concurrent_outbound_on_10_exactly_10_succeed(db) -> None:
    """AC-05：库存 10，100 并发各出库 1 → 恰 10 成功、90 拒绝、超卖 = 0。"""
    org, admin, product_id = _seed(db, opening_milli=10_000)
    success = []
    rejected = []

    def attempt() -> None:
        try:
            with db.transaction() as connection:
                inventory.post_document(connection, org_id=org, user_id=admin, kind="outbound",
                                        lines=[{"product_id": product_id, "qty_milli": 1_000}])
            success.append(1)
        except ApiError as exc:
            assert exc.code == "STOCK_INSUFFICIENT"
            rejected.append(1)

    threads = [threading.Thread(target=attempt) for _ in range(100)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=120)
    assert len(success) == 10, f"恰好 10 笔成功，实际 {len(success)}"
    assert len(rejected) == 90
    with db.transaction() as connection:
        assert inventory.current_qty(connection, org, product_id) == 0
        moves = connection.execute(
            "SELECT COUNT(*) AS n FROM erp_stock_moves WHERE org_id=? AND doc_kind='outbound'",
            (org,),
        ).fetchone()
        assert int(moves["n"]) == 10, "超卖 = 0：出库流水笔数等于成功笔数"
