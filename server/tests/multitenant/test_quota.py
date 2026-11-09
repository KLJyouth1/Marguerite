from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone

from app.errors import ApiError
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService, period_bounds

from .conftest import register

SECRET = "test-sandbox-secret"
NOVEMBER_END = int(datetime(2026, 12, 1, tzinfo=timezone.utc).timestamp() * 1000)


def grant(db, email="quota@example.invalid", now_ms=NOVEMBER_END - 10_000):
    identity = register(db, email)
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=identity["user"]["id"], org_id=identity["org"]["id"],
        plan_code="cloud_starter", provider="sandbox", idempotency_key=email,
        base_url="http://127.0.0.1", now_ms=now_ms,
    )
    headers, body = SandboxProvider(SECRET).callback(order, "grant-paid", "paid")
    PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body, now_ms=now_ms + 1)
    return identity


def test_concurrent_quota_debits_never_overspend(db):
    identity = grant(db)
    service = QuotaService(db)

    def consume(index):
        try:
            return service.consume(
                identity["user"]["id"], identity["org"]["id"], "token", 1, f"usage-{index}",
                now_ms=NOVEMBER_END - 9_000,
            )
        except ApiError as error:
            assert error.code == "QUOTA_EXCEEDED"
            return None

    with ThreadPoolExecutor(max_workers=20) as pool:
        results = list(pool.map(consume, range(20)))

    assert sum(result is not None for result in results) == 10
    with db.connection() as connection:
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
        ledger = connection.execute(
            "SELECT COALESCE(SUM(delta),0),COUNT(*) FROM mt_quota_ledger WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
    assert tuple(balance) == (10, 10)
    assert tuple(ledger) == (0, 11)


def test_period_boundary_is_half_open_and_reset_is_idempotent(db):
    identity = grant(db, "reset@example.invalid")
    service = QuotaService(db)
    before = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "before-reset", now_ms=NOVEMBER_END - 1)
    after = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "after-reset", now_ms=NOVEMBER_END)
    repeated = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "after-reset-2", now_ms=NOVEMBER_END + 1)

    assert before["period_start_ms"] < after["period_start_ms"]
    assert repeated["period_start_ms"] == after["period_start_ms"]
    start, end = period_bounds("month", NOVEMBER_END)
    assert start == NOVEMBER_END
    assert end > NOVEMBER_END
    with db.connection() as connection:
        rows = connection.execute(
            "SELECT period_start_ms,granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' ORDER BY period_start_ms",
            (identity["org"]["id"],),
        ).fetchall()
        period_grants = connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger WHERE org_id=? AND unit='token' AND source_type='period'", (identity["org"]["id"],)
        ).fetchone()[0]
    assert [(row[1], row[2]) for row in rows] == [(10, 1), (10, 2)]
    assert period_grants == 2
