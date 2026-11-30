from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

import pytest

from app.billing import accounts
from app.errors import ApiError
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService, period_bounds

from .conftest import register

SECRET = "test-sandbox-secret"


def paid_order(db, email="buyer@example.invalid", key="order-1", now_ms=1_700_000_000_000):
    identity = register(db, email)
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=identity["user"]["id"], org_id=identity["org"]["id"],
        plan_code="cloud_starter", provider="sandbox", idempotency_key=key,
        base_url="http://127.0.0.1", now_ms=now_ms,
    )
    headers, body = SandboxProvider(SECRET).callback(order, "paid-1", "paid")
    result = PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body, now_ms=now_ms + 1)
    return identity, order, result["order"]


def test_duplicate_callback_delivers_entitlement_and_quota_once(db):
    identity, order, _ = paid_order(db)
    headers, body = SandboxProvider(SECRET).callback(order, "paid-1", "paid")
    service = PaymentService(db, sandbox_secret=SECRET)
    duplicate = service.process_callback("sandbox", headers, body, now_ms=1_700_000_000_100)

    assert duplicate["duplicate"] is True
    assert duplicate["mode"] == "sandbox"
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()[0] == 1
        assert connection.execute("SELECT COUNT(*) FROM mt_payment_events WHERE provider='sandbox'").fetchone()[0] == 1
        grants = connection.execute("SELECT unit,delta FROM mt_quota_ledger WHERE org_id=? ORDER BY unit,delta", (identity["org"]["id"],)).fetchall()
    # 注册试用 300_000 token 先落账（注册时立即授额），再加购买的 3_000_000；
    # 重复回调仍只交付一次：账本里试用与购买各只有一行授额。
    assert [(row[0], row[1]) for row in grants] == [("edg_cache", 30_000_000), ("token", 300_000), ("token", 3_000_000)]


def test_different_paid_event_ids_still_do_not_deliver_twice(db):
    _, order, _ = paid_order(db, "two-events@example.invalid")
    headers, body = SandboxProvider(SECRET).callback(order, "paid-2", "paid")
    result = PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body)
    assert result["order"]["status"] == "paid"
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()[0] == 1
        # period 授额行：注册试用 token 1 行 + 购买 token/edg 2 行，共 3 行。
        assert connection.execute("SELECT COUNT(*) FROM mt_quota_ledger WHERE source_type='period'").fetchone()[0] == 3


def test_concurrent_same_idempotency_key_creates_one_order(db):
    identity = register(db, "concurrent-order@example.invalid")

    def create(_):
        return PaymentService(db, sandbox_secret=SECRET).create_order(
            user_id=identity["user"]["id"], org_id=identity["org"]["id"],
            plan_code="cloud_starter", provider="sandbox", idempotency_key="same-key",
            base_url="http://127.0.0.1",
        )

    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(create, range(8)))

    assert {result["id"] for result in results} == {results[0]["id"]}
    with db.connection() as connection:
        # 注册时已有一行试用订单（trial_id 非空）；同一幂等键的购买订单只能有一行。
        assert connection.execute("SELECT COUNT(*) FROM mt_orders WHERE plan_code='cloud_starter'").fetchone()[0] == 1


def test_failed_callback_releases_balance_hold(db):
    identity = register(db, "failed-payment@example.invalid")
    org_id = identity["org"]["id"]
    at = 1_700_000_000_000
    with db.transaction() as connection:
        accounts.topup(connection, org_id=org_id, amount_minor=300, idempotency_key="seed-balance",
                       actor_type="admin", actor_id="pytest", at_ms=at)
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=identity["user"]["id"], org_id=org_id, plan_code="cloud_starter",
        provider="sandbox", idempotency_key="failed-order", base_url="http://127.0.0.1",
        use_balance=True, now_ms=at,
    )
    assert order["balance_applied_minor"] == 300
    assert order["status"] == "pending"

    headers, body = SandboxProvider(SECRET).callback(order, "fail-1", "failed")
    result = PaymentService(db, sandbox_secret=SECRET).process_callback(
        "sandbox", headers, body, now_ms=at + 10,
    )

    assert result["order"]["status"] == "failed"
    with db.connection() as connection:
        # 失败是终态（cancel 不接受 failed），余额抵扣必须在回调内退回。
        assert accounts.balance_of(connection, org_id)["balance_minor"] == 300


def test_missing_sandbox_secret_fails_closed(db):
    identity = register(db, "no-sandbox-secret@example.invalid")
    with pytest.raises(ApiError) as caught:
        PaymentService(db, sandbox_secret="").create_order(
            user_id=identity["user"]["id"], org_id=identity["org"]["id"],
            plan_code="cloud_starter", provider="sandbox", idempotency_key="no-secret",
            base_url="http://127.0.0.1",
        )
    assert caught.value.code == "PAYMENT_NOT_CONFIGURED"


def test_production_rejects_sandbox_order(db, monkeypatch):
    monkeypatch.setenv("MARGUERITE_ENV", "production")
    identity = register(db, "prod-sandbox@example.invalid")
    with pytest.raises(ApiError) as caught:
        PaymentService(db, sandbox_secret=SECRET).create_order(
            user_id=identity["user"]["id"], org_id=identity["org"]["id"],
            plan_code="cloud_starter", provider="sandbox", idempotency_key="prod-order",
            base_url="http://127.0.0.1",
        )
    assert caught.value.code == "PAYMENT_NOT_CONFIGURED"


def test_callback_rejects_bad_signature_without_changing_order(db):
    identity = register(db, "bad-signature@example.invalid")
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=identity["user"]["id"], org_id=identity["org"]["id"],
        plan_code="cloud_starter", provider="sandbox", idempotency_key="bad-signature",
        base_url="http://127.0.0.1",
    )
    headers, body = SandboxProvider(SECRET).callback(order, "bad-event", "paid")
    headers["X-Sandbox-Signature"] = "0" * 64
    with pytest.raises(ApiError) as caught:
        PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body)
    assert caught.value.code == "PAYMENT_SIGNATURE_INVALID"
    with db.connection() as connection:
        assert connection.execute("SELECT status FROM mt_orders WHERE id=?", (order["id"],)).fetchone()[0] == "pending"
        # 注册试用已有一行权益；坏签名的回调不得再为这笔购买订单建权益。
        assert connection.execute("SELECT COUNT(*) FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()[0] == 0


def test_full_refund_revokes_entitlement_and_recovers_quota_once(db):
    identity, order, _ = paid_order(db, "refund@example.invalid")
    quota = QuotaService(db)
    quota.consume(identity["user"]["id"], identity["org"]["id"], "token", 4, "usage-before-refund", now_ms=1_700_000_000_200)
    headers, body = SandboxProvider(SECRET).callback(order, "refund-1", "refunded")
    service = PaymentService(db, sandbox_secret=SECRET)
    refunded = service.process_callback("sandbox", headers, body, now_ms=1_700_000_000_300)
    assert refunded["order"]["status"] == "refunded"
    service.process_callback("sandbox", headers, body, now_ms=1_700_000_000_301)

    with db.connection() as connection:
        entitlement = connection.execute("SELECT status FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()[0]
        # 退款发生在 2023-11 周期；注册试用落在注册时（2026-11）的当期余额行，
        # 不在该周期内，因此余额与账本净额必须按周期过滤，否则会把试用 300_000 算进来。
        refund_start, _ = period_bounds("month", 1_700_000_000_200)
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' AND period_start_ms=?",
            (identity["org"]["id"], refund_start),
        ).fetchone()
        ledger_net = connection.execute(
            "SELECT COALESCE(SUM(delta),0) FROM mt_quota_ledger WHERE org_id=? AND unit='token' AND period_start_ms=?",
            (identity["org"]["id"], refund_start),
        ).fetchone()[0]
        events = connection.execute("SELECT COUNT(*) FROM mt_payment_events WHERE event_id='refund-1'").fetchone()[0]
        trial_balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' AND period_start_ms!=?",
            (identity["org"]["id"], refund_start),
        ).fetchone()
    assert entitlement == "revoked"
    # 旧断言是 (0,4) / ledger_net=-4：它锁定了「退款按 plan.quota 全量扣 granted」的旧口径，
    # 结果 granted < consumed，余额变负并会吞掉下一次购买的额度。正确口径是只回收
    # 未使用的 10-4=6，所以 granted 剩 4、consumed 保持 4，账本净额回到 0。
    assert tuple(balance) == (4, 4)
    assert ledger_net == 0
    assert events == 1
    # 退款只撤销购买订单的权益、只回收购买周期的额度；试用权益与试用余额原样保留。
    assert tuple(trial_balance) == (300_000, 0)
