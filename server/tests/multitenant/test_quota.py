from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone

from app.errors import ApiError
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService, period_bounds

from .conftest import register

SECRET = "test-sandbox-secret"
# 业务时区是 Asia/Shanghai：12 月账期的起点是北京时间 2026-12-01 00:00，
# 换算成 UTC 为 2026-11-30 16:00。下面所有「跨周期」用例都以这个边界为准。
DECEMBER_START = int(datetime(2026, 12, 1, tzinfo=timezone(timedelta(hours=8))).timestamp() * 1000)


def grant(db, email="quota@example.invalid", now_ms=DECEMBER_START - 10_000):
    # 注册（含试用授额）与下单/回调必须落在同一条模拟时间线上：都取 now_ms。
    # 若注册用真实当前时间，试用会落到宿主当月账期，与模拟的 11 月订单不再叠加，
    # 下面的 3_300_000 断言就会随日历漂移（2026-12-03 实测红）。
    identity = register(db, email, at_ms=now_ms)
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
                identity["user"]["id"], identity["org"]["id"], "token", 200_000, f"usage-{index}",
                now_ms=DECEMBER_START - 9_000,
            )
        except ApiError as error:
            assert error.code == "QUOTA_EXCEEDED"
            return None

    with ThreadPoolExecutor(max_workers=20) as pool:
        results = list(pool.map(consume, range(20)))

    assert sum(result is not None for result in results) == 16
    with db.connection() as connection:
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
        ledger = connection.execute(
            "SELECT COALESCE(SUM(delta),0),COUNT(*) FROM mt_quota_ledger WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
    # 注册试用 300_000 与购买的 cloud_starter 3_000_000 在首月叠加（ensure_period
    # 按每条有效权益授额），总额 3_300_000：20 次 × 200_000 只能成功 16 次。
    assert tuple(balance) == (3_300_000, 3_200_000)
    assert tuple(ledger) == (100_000, 18)


def test_period_boundary_is_half_open_and_reset_is_idempotent(db):
    identity = grant(db, "reset@example.invalid")
    service = QuotaService(db)
    before = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "before-reset", now_ms=DECEMBER_START - 1)
    after = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "after-reset", now_ms=DECEMBER_START)
    repeated = service.consume(identity["user"]["id"], identity["org"]["id"], "token", 1, "after-reset-2", now_ms=DECEMBER_START + 1)

    assert before["period_start_ms"] < after["period_start_ms"]
    assert repeated["period_start_ms"] == after["period_start_ms"]
    start, end = period_bounds("month", DECEMBER_START)
    assert start == DECEMBER_START
    assert end > DECEMBER_START
    with db.connection() as connection:
        rows = connection.execute(
            "SELECT period_start_ms,granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' ORDER BY period_start_ms",
            (identity["org"]["id"],),
        ).fetchall()
        period_grants = connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger WHERE org_id=? AND unit='token' AND source_type='period'", (identity["org"]["id"],)
        ).fetchone()[0]
    # 跨月时试用权益仍在 30 天有效期内，两个周期都叠加试用 300_000 + 购买 3_000_000；
    # period 授额行每周期 2 行（试用 + 购买），共 4 行。
    assert [(row[1], row[2]) for row in rows] == [(3_300_000, 1), (3_300_000, 2)]
    assert period_grants == 4


def test_period_boundary_uses_business_timezone():
    """配额周期按 Asia/Shanghai 切日：UTC 23:30 与次日 UTC 00:30 属于同一业务日。"""
    from app.multitenant.quota import BUSINESS_TIMEZONE

    assert BUSINESS_TIMEZONE == "Asia/Shanghai"

    def utc_ms(*args):
        return int(datetime(*args, tzinfo=timezone.utc).timestamp() * 1000)

    # UTC 23:30 = 北京次日 07:30；UTC 次日 00:30 = 北京 08:30。
    # 旧 UTC 口径会把这两个时刻拆到两个自然日，统一业务时区后必须同属一天。
    late_utc = utc_ms(2026, 11, 30, 23, 30)
    next_day_utc = utc_ms(2026, 12, 1, 0, 30)
    start_a, end_a = period_bounds("day", late_utc)
    start_b, end_b = period_bounds("day", next_day_utc)
    assert (start_a, end_a) == (start_b, end_b)
    assert start_a == utc_ms(2026, 11, 30, 16, 0)  # 北京 2026-12-01 00:00

    # 北京 23:30（UTC 15:30）与北京次日 00:30（UTC 16:30）才是真正的跨日边界。
    beijing_evening = utc_ms(2026, 11, 30, 15, 30)
    beijing_midnight_after = utc_ms(2026, 11, 30, 16, 30)
    evening_start, _ = period_bounds("day", beijing_evening)
    midnight_start, _ = period_bounds("day", beijing_midnight_after)
    assert evening_start == utc_ms(2026, 11, 29, 16, 0)  # 北京 2026-11-30 00:00
    assert midnight_start == utc_ms(2026, 11, 30, 16, 0)  # 北京 2026-12-01 00:00
    assert evening_start < midnight_start
