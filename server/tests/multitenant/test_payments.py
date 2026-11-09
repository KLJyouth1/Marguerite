from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

import pytest

from app.errors import ApiError
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService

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
        grants = connection.execute("SELECT unit,delta FROM mt_quota_ledger WHERE org_id=? ORDER BY unit", (identity["org"]["id"],)).fetchall()
    assert [(row[0], row[1]) for row in grants] == [("edg_cache", 100), ("token", 10)]


def test_different_paid_event_ids_still_do_not_deliver_twice(db):
    _, order, _ = paid_order(db, "two-events@example.invalid")
    headers, body = SandboxProvider(SECRET).callback(order, "paid-2", "paid")
    result = PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body)
    assert result["order"]["status"] == "paid"
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()[0] == 1
        assert connection.execute("SELECT COUNT(*) FROM mt_quota_ledger WHERE source_type='period'").fetchone()[0] == 2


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
        assert connection.execute("SELECT COUNT(*) FROM mt_orders").fetchone()[0] == 1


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
        assert connection.execute("SELECT COUNT(*) FROM mt_entitlements").fetchone()[0] == 0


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
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
        ledger_net = connection.execute(
            "SELECT COALESCE(SUM(delta),0) FROM mt_quota_ledger WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()[0]
        events = connection.execute("SELECT COUNT(*) FROM mt_payment_events WHERE event_id='refund-1'").fetchone()[0]
    assert entitlement == "revoked"
    assert tuple(balance) == (0, 4)
    assert ledger_net == -4
    assert events == 1
