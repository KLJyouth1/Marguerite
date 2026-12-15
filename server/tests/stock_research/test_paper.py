from __future__ import annotations

from decimal import Decimal
import sqlite3
import threading

import pytest

from app.stock_research.errors import (
    IdempotencyConflict,
    InsufficientFunds,
    InsufficientPosition,
    LimitPriceViolation,
    PaperForbidden,
    PaperNotFound,
    PaperOrderNotCancellable,
)
from app.stock_research.paper import (
    account_snapshot,
    cancel_order,
    create_account,
    fill_order,
    get_account,
    list_fills,
    list_ledger,
    list_orders,
    list_positions,
    place_order,
    reset_account,
)

ORG = "org-a"
USER = "user-a"
SYMBOL = "600000"


def _account(db, initial="10000.00", account_id="pac-a", org=ORG, user=USER):
    return create_account(
        db, org_id=org, user_id=user, account_id=account_id,
        name=f"组合-{account_id}", initial_cash=initial, at_ms=1_700_000_000_000,
    )


def _assert_ledger_replays(db, account_id: str) -> None:
    """从初始 0 开始逐行重放 available/frozen 增量，必须等于行内 after。"""
    rows = db.execute(
        "SELECT * FROM mcp_paper_ledger WHERE account_id=? ORDER BY rowid",
        (account_id,),
    ).fetchall()
    available = Decimal("0.00")
    frozen = Decimal("0.00")
    for row in rows:
        available += Decimal(row["cash_available_delta"])
        frozen += Decimal(row["cash_frozen_delta"])
        assert available == Decimal(row["cash_available_after"]), row["id"]
        assert frozen == Decimal(row["cash_frozen_after"]), row["id"]
        assert available >= 0 and frozen >= 0
    account = db.execute(
        "SELECT cash_available,cash_frozen FROM mcp_paper_accounts WHERE id=?", (account_id,)
    ).fetchone()
    assert available == Decimal(account["cash_available"])
    assert frozen == Decimal(account["cash_frozen"])


def test_schema_is_idempotent_and_account_initial_deposit(db) -> None:
    from app.stock_research.paper import ensure_schema
    ensure_schema(db)
    ensure_schema(db)
    account = _account(db)
    assert account["cash_available"] == "10000.00"
    assert account["cash_frozen"] == "0.00"
    tables = {
        row[0] for row in db.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'mcp_paper_%'"
        )
    }
    assert tables == {
        "mcp_paper_accounts", "mcp_paper_orders", "mcp_paper_fills",
        "mcp_paper_positions", "mcp_paper_ledger",
    }
    assert db.execute(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name LIKE 'mt_%'"
    ).fetchone()[0] == 0
    _assert_ledger_replays(db, account["id"])


def test_buy_partial_fills_sell_cost_pnl_and_identity(db) -> None:
    account = _account(db, "10000.00")
    order = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="buy", quantity=100, order_type="limit", limit_price="10.00",
        fee_bps=10, idempotency_key="buy-1", at_ms=10,
    )
    # 预留 1000 + 1.00 = 1001.00；可用 8999，冻结 1001。
    assert order["reserved_cash"] == "1001.00"
    assert get_account(db, org_id=ORG, user_id=USER, account_id=account["id"])[
        "cash_available"
    ] == "8999.00"

    first = fill_order(
        db, org_id=ORG, user_id=USER, order_id=order["id"], quantity=40,
        price="9.50", idempotency_key="fill-1", quote_source="synthetic-test",
        quote_as_of="2026-01-05T00:00:00+08:00", at_ms=20,
    )
    # 成交额 380.00，费 0.38，实际成本 380.38；按比例释放 400.40 预留，退 20.02。
    assert first["fee"] == "0.38"
    assert first["cash_delta"] == "-380.38"
    assert first["realized_pnl"] == "0.00"
    partial = list_orders(db, org_id=ORG, user_id=USER, account_id=account["id"])[0]
    assert partial["status"] == "partially_filled"
    assert partial["remaining_quantity"] == 60
    assert partial["consumed_reserved_cash"] == "380.38"
    assert partial["released_reserved_cash"] == "20.02"

    second = fill_order(
        db, org_id=ORG, user_id=USER, order_id=order["id"], quantity=60,
        price="10.00", idempotency_key="fill-2", at_ms=30,
    )
    assert second["gross_amount"] == "600.00"
    assert second["fee"] == "0.60"
    assert second["cash_delta"] == "-600.60"
    bought = list_positions(db, org_id=ORG, user_id=USER, account_id=account["id"])[0]
    assert bought["quantity"] == 100
    assert bought["available_quantity"] == 100
    assert bought["total_cost"] == "980.98"  # 380.38 + 600.60

    sell = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="sell", quantity=100, order_type="limit", limit_price="11.00",
        fee_bps=10, idempotency_key="sell-1", at_ms=40,
    )
    frozen_position = list_positions(db, org_id=ORG, user_id=USER, account_id=account["id"])[0]
    assert frozen_position["available_quantity"] == 0
    assert frozen_position["frozen_quantity"] == 100
    with pytest.raises(InsufficientPosition):
        place_order(
            db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
            side="sell", quantity=1, order_type="limit", limit_price="11",
            idempotency_key="sell-too-many", at_ms=41,
        )
    with pytest.raises(LimitPriceViolation):
        fill_order(
            db, org_id=ORG, user_id=USER, order_id=sell["id"], quantity=100,
            price="10.99", idempotency_key="bad-limit", at_ms=42,
        )

    sold = fill_order(
        db, org_id=ORG, user_id=USER, order_id=sell["id"], quantity=100,
        price="11.00", idempotency_key="sell-fill-1", at_ms=50,
    )
    # 1100 - 1.10 = 1098.90；成本 980.98，实现盈利 117.92。
    assert sold["gross_amount"] == "1100.00"
    assert sold["fee"] == "1.10"
    assert sold["cash_delta"] == "1098.90"
    assert sold["realized_pnl"] == "117.92"
    final = get_account(db, org_id=ORG, user_id=USER, account_id=account["id"])
    assert final["cash_available"] == "10117.92"
    assert final["cash_frozen"] == "0.00"
    assert final["realized_pnl"] == "117.92"

    snapshot = account_snapshot(
        db, org_id=ORG, user_id=USER, account_id=account["id"],
        mark_prices={SYMBOL: "12.00"},
    )
    assert snapshot["positions"][0]["quantity"] == 0
    assert snapshot["positions"][0]["total_cost"] == "0.00"
    assert snapshot["totals"]["identity_ok"] is True
    assert snapshot["totals"]["identity_difference"] == "0.00"
    assert snapshot["totals"]["accounting_equity_at_cost"] == "10117.92"
    assert snapshot["totals"]["unrealized_pnl"] == "0.00"
    _assert_ledger_replays(db, account["id"])


def test_cancel_releases_buy_cash_and_sell_position(db) -> None:
    account = _account(db, "5000.00")
    buy = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="buy", quantity=10, order_type="limit", limit_price="20.00",
        idempotency_key="buy-cancel", at_ms=10,
    )
    cancelled = cancel_order(db, org_id=ORG, user_id=USER, order_id=buy["id"], at_ms=11)
    assert cancelled["status"] == "cancelled"
    assert cancelled["remaining_quantity"] == 0
    assert cancelled["released_reserved_cash"] == "200.00"
    assert get_account(db, org_id=ORG, user_id=USER, account_id=account["id"])[
        "cash_available"
    ] == "5000.00"
    with pytest.raises(PaperOrderNotCancellable):
        cancel_order(db, org_id=ORG, user_id=USER, order_id=buy["id"], at_ms=12)

    filled_buy = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="buy", quantity=10, order_type="limit", limit_price="20.00",
        idempotency_key="buy-ok", at_ms=20,
    )
    fill_order(
        db, org_id=ORG, user_id=USER, order_id=filled_buy["id"], quantity=10,
        price="20.00", idempotency_key="buy-fill", at_ms=21,
    )
    sell = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="sell", quantity=10, order_type="limit", limit_price="21.00",
        idempotency_key="sell-cancel", at_ms=30,
    )
    cancel_order(db, org_id=ORG, user_id=USER, order_id=sell["id"], at_ms=31)
    position = list_positions(db, org_id=ORG, user_id=USER, account_id=account["id"])[0]
    assert position["available_quantity"] == 10
    assert position["frozen_quantity"] == 0
    snapshot = account_snapshot(db, org_id=ORG, user_id=USER, account_id=account["id"])
    assert snapshot["totals"]["identity_ok"] is True
    _assert_ledger_replays(db, account["id"])


def test_insufficient_funds_and_position_do_not_write_partial_state(db) -> None:
    account = _account(db, "100.00")
    with pytest.raises(InsufficientFunds):
        place_order(
            db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
            side="buy", quantity=11, order_type="limit", limit_price="10.00",
            idempotency_key="too-expensive", at_ms=10,
        )
    assert list_orders(db, org_id=ORG, user_id=USER, account_id=account["id"]) == []
    assert get_account(db, org_id=ORG, user_id=USER, account_id=account["id"])[
        "cash_available"
    ] == "100.00"
    with pytest.raises(InsufficientPosition):
        place_order(
            db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
            side="sell", quantity=1, order_type="market", idempotency_key="no-position",
            at_ms=11,
        )


def test_idempotent_order_and_fill_replay_only_one_row(db) -> None:
    account = _account(db)
    kwargs = dict(
        org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="buy", quantity=2, order_type="limit", limit_price="10.00",
        idempotency_key="same-order", at_ms=10,
    )
    first = place_order(db, **kwargs)
    second = place_order(db, **{**kwargs, "at_ms": 999})
    assert first["id"] == second["id"]
    assert len(list_orders(db, org_id=ORG, user_id=USER, account_id=account["id"])) == 1
    with pytest.raises(IdempotencyConflict):
        place_order(db, **{**kwargs, "quantity": 3})

    fill_kwargs = dict(
        org_id=ORG, user_id=USER, order_id=first["id"], quantity=2, price="10.00",
        idempotency_key="same-fill", at_ms=20,
    )
    fill = fill_order(db, **fill_kwargs)
    replay = fill_order(db, **{**fill_kwargs, "at_ms": 999})
    assert fill["id"] == replay["id"]
    assert len(list_fills(db, org_id=ORG, user_id=USER, order_id=first["id"])) == 1
    assert db.execute("SELECT count(*) FROM mcp_paper_fills").fetchone()[0] == 1
    assert db.execute(
        "SELECT count(*) FROM mcp_paper_ledger WHERE entry_type='buy_fill'"
    ).fetchone()[0] == 1
    with pytest.raises(IdempotencyConflict):
        fill_order(db, **{**fill_kwargs, "price": "9.90"})


def test_cross_user_and_cross_org_authorization(db) -> None:
    account = _account(db)
    with pytest.raises(PaperForbidden):
        get_account(db, org_id=ORG, user_id="other-user", account_id=account["id"])
    with pytest.raises(PaperNotFound):
        get_account(db, org_id="org-b", user_id=USER, account_id=account["id"])

    order = place_order(
        db, org_id=ORG, user_id=USER, account_id=account["id"], symbol=SYMBOL,
        side="buy", quantity=1, order_type="limit", limit_price="10",
        idempotency_key="auth-order", at_ms=10,
    )
    with pytest.raises(PaperForbidden):
        cancel_order(db, org_id=ORG, user_id="other-user", order_id=order["id"])
    with pytest.raises(PaperNotFound):
        cancel_order(db, org_id="org-b", user_id=USER, order_id=order["id"])


def test_reset_is_account_scoped_and_replay_does_not_erase_new_trade(db) -> None:
    first = _account(db, account_id="pac-a")
    second = _account(db, account_id="pac-b", user="user-b")
    order = place_order(
        db, org_id=ORG, user_id=USER, account_id=first["id"], symbol=SYMBOL,
        side="buy", quantity=2, order_type="limit", limit_price="10",
        idempotency_key="before-reset", at_ms=10,
    )
    fill_order(
        db, org_id=ORG, user_id=USER, order_id=order["id"], quantity=2,
        price="10", idempotency_key="before-reset-fill", at_ms=11,
    )
    reset = reset_account(
        db, org_id=ORG, user_id=USER, account_id=first["id"],
        idempotency_key="reset-1", at_ms=20,
    )
    assert reset["account"]["cash_available"] == "10000.00"
    assert reset["orders"] == [] and reset["positions"] == []
    assert reset["totals"]["identity_ok"] is True
    other = get_account(db, org_id=ORG, user_id="user-b", account_id=second["id"])
    assert other["cash_available"] == "10000.00"

    new_order = place_order(
        db, org_id=ORG, user_id=USER, account_id=first["id"], symbol=SYMBOL,
        side="buy", quantity=1, order_type="limit", limit_price="10",
        idempotency_key="after-reset", at_ms=30,
    )
    replay = reset_account(
        db, org_id=ORG, user_id=USER, account_id=first["id"],
        idempotency_key="reset-1", at_ms=31,
    )
    assert len(replay["orders"]) == 1
    assert replay["orders"][0]["id"] == new_order["id"]
    assert get_account(db, org_id=ORG, user_id=USER, account_id=first["id"])[
        "cash_available"
    ] == "9990.00"


def test_mark_price_missing_does_not_fabricate_valuation(db) -> None:
    account = _account(db)
    snapshot = account_snapshot(db, org_id=ORG, user_id=USER, account_id=account["id"])
    assert snapshot["totals"]["market_value"] is None
    assert snapshot["totals"]["unrealized_pnl"] is None
    assert snapshot["totals"]["valuation_complete"] is False

    valued_empty = account_snapshot(
        db, org_id=ORG, user_id=USER, account_id=account["id"], mark_prices={}
    )
    assert valued_empty["totals"]["market_value"] == "0.00"
    assert valued_empty["totals"]["unrealized_pnl"] == "0.00"
    assert valued_empty["totals"]["valuation_complete"] is True


def test_concurrent_duplicate_placements_sqlite_one_order(tmp_path) -> None:
    """两个连接并发同键下单，最终只能有一单和一次资金冻结。

    账户与 schema 预先提交，Barrier 只同步线程起跑，绝不在持有 SQLite 写锁时等待。
    第二个事务可能等锁后读到已提交订单并幂等返回，也可能由调用方收到明确的
    ``database is locked``；后者属于调用方重试边界，但不得产生第二笔订单或第二次冻结。
    """
    path = tmp_path / "concurrent.db"
    setup = sqlite3.connect(path, timeout=5)
    setup.row_factory = sqlite3.Row
    from app.stock_research.paper import ensure_schema
    ensure_schema(setup)
    create_account(
        setup, org_id=ORG, user_id=USER, account_id="pac-concurrent",
        initial_cash="1000", at_ms=1,
    )
    setup.commit()
    setup.close()

    results: list[str] = []
    errors: list[Exception] = []
    barrier = threading.Barrier(2)

    def worker() -> None:
        connection = sqlite3.connect(path, timeout=5)
        connection.row_factory = sqlite3.Row
        try:
            barrier.wait(timeout=5)  # 此时尚未 BEGIN，不持有写锁。
            connection.execute("BEGIN IMMEDIATE")
            order = place_order(
                connection, org_id=ORG, user_id=USER, account_id="pac-concurrent",
                symbol=SYMBOL, side="buy", quantity=1, order_type="limit",
                limit_price="10", idempotency_key="concurrent-same", at_ms=2,
            )
            connection.commit()
            results.append(order["id"])
        except Exception as exc:  # 记录真实锁冲突，不把异常静默成成功。
            connection.rollback()
            errors.append(exc)
        finally:
            connection.close()

    threads = [threading.Thread(target=worker) for _ in range(2)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=15)
    assert all(not thread.is_alive() for thread in threads)
    assert len(results) >= 1, errors
    assert all("locked" in str(exc).lower() for exc in errors), errors

    check = sqlite3.connect(path)
    check.row_factory = sqlite3.Row
    assert check.execute("SELECT count(*) FROM mcp_paper_orders").fetchone()[0] == 1
    assert check.execute("SELECT count(*) FROM mcp_paper_fills").fetchone()[0] == 0
    assert check.execute(
        "SELECT count(*) FROM mcp_paper_ledger WHERE entry_type='buy_reserve'"
    ).fetchone()[0] == 1
    account = check.execute(
        "SELECT cash_available,cash_frozen FROM mcp_paper_accounts WHERE id='pac-concurrent'"
    ).fetchone()
    assert account["cash_available"] == "990.00"
    assert account["cash_frozen"] == "10.00"
    replay = account_snapshot(
        check, org_id=ORG, user_id=USER, account_id="pac-concurrent"
    )
    assert replay["totals"]["identity_ok"] is True
    check.close()
