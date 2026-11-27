from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

from app.multitenant.db import Database
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.util import now_ms

AT = now_ms()


def test_concurrent_paid_callbacks_grant_once(tmp_path):
    database = Database(f"sqlite:///{(tmp_path / 'pay.db').as_posix()}", busy_timeout_ms=15_000)
    database.migrate()
    with database.transaction() as connection:
        connection.execute(
            "INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,created_at_ms,updated_at_ms) "
            "VALUES('u1','owner@example.com','x',NULL,'active',?,?)", (AT, AT))
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES('o1','Org','active',?,?)",
            (AT, AT))
        connection.execute(
            "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES('o1','u1','owner',?)", (AT,))

    service = PaymentService(database, sandbox_secret="test-secret")
    order = service.create_order(
        user_id="u1", org_id="o1", plan_code="cloud_starter", provider="sandbox",
        idempotency_key="order-1", base_url="https://example.invalid", now_ms=AT,
    )
    assert order["status"] == "pending"
    headers, body = SandboxProvider("test-secret").callback(order, "evt-once", "paid")

    def hit(_):
        return PaymentService(database, sandbox_secret="test-secret").process_callback(
            "sandbox", headers, body, now_ms=AT)

    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(hit, range(8)))

    assert sum(1 for item in results if item["duplicate"] is False) == 1
    assert sum(1 for item in results if item["duplicate"] is True) == 7

    with database.connection() as connection:
        revenue = connection.execute(
            "SELECT COALESCE(SUM(amount_minor),0) AS n FROM mt_ledger_entries "
            "WHERE account_id='platform:revenue' AND direction='credit'").fetchone()["n"]
        grants = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_quota_ledger WHERE reason='grant' AND unit='token'").fetchone()["n"]
        entitlements = connection.execute("SELECT COUNT(*) AS n FROM mt_entitlements").fetchone()["n"]
        receipts = connection.execute("SELECT COUNT(*) AS n FROM mt_fulfillment_receipts").fetchone()["n"]
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE unit='token'").fetchone()
    assert revenue == 3900
    assert grants == 1
    assert entitlements == 1
    assert receipts == 1
    assert (balance["granted"], balance["consumed"]) == (3_000_000, 0)
