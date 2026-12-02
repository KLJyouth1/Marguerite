# Tests for app.billing.quota_ledger (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""配额账本 quota_ledger.py 的测试：ensure_period 建行、grant_plan 入账与上限抬升。"""
from __future__ import annotations

import sqlite3

from app.billing import quota_ledger
from app.multitenant.quota import period_bounds

AT = 1796176800000  # 2026-12-02 10:00 CST（北京时间 12 月）
MONTH_START, MONTH_END = 1796054400000, 1798732800000  # 2026-12-01 / 2027-01-01 00:00 CST


def _conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.executescript(
        """
        CREATE TABLE mt_quota_balances(
            org_id TEXT, unit TEXT, period_start_ms INTEGER, period_end_ms INTEGER,
            granted INTEGER, consumed INTEGER, soft_limit INTEGER, hard_limit INTEGER,
            overage_policy TEXT, updated_at_ms INTEGER,
            PRIMARY KEY(org_id, unit, period_start_ms));
        CREATE TABLE mt_quota_ledger(
            id TEXT PRIMARY KEY, org_id TEXT, unit TEXT, period_start_ms INTEGER,
            reason TEXT, source_type TEXT, source_id TEXT,
            granted_delta INTEGER, consumed_delta INTEGER, delta INTEGER,
            created_at_ms INTEGER);
        """
    )
    return conn


def _plan(**overrides):
    plan = {
        "quota_period": "month",
        "token_quota": 300000,
        "edg_quota": 1000,
        "token_soft_limit": 300000,
        "token_hard_limit": 300000,
        "token_overage_policy": "reject",
        "edg_soft_limit": 1000,
        "edg_hard_limit": 1000,
        "edg_overage_policy": "reject",
    }
    plan.update(overrides)
    return plan


def _balance(conn, unit="token"):
    return conn.execute(
        "SELECT * FROM mt_quota_balances WHERE org_id='o1' AND unit=?", (unit,)).fetchone()


def _ledger(conn):
    return [dict(r) for r in conn.execute(
        "SELECT * FROM mt_quota_ledger ORDER BY unit").fetchall()]


def test_period_bounds_month_matches_real_implementation():
    # 对照 app.multitenant.quota.period_bounds 的真实行为（北京时间自然月）。
    assert period_bounds("month", AT) == (MONTH_START, MONTH_END)


def test_ensure_period_creates_token_row_with_plan_limits():
    conn = _conn()
    row = quota_ledger.ensure_period(conn, "o1", "token", _plan(), AT)
    assert row is not None
    assert row["org_id"] == "o1" and row["unit"] == "token"
    assert row["period_start_ms"] == MONTH_START
    assert row["period_end_ms"] == MONTH_END
    assert row["granted"] == 0 and row["consumed"] == 0
    assert row["soft_limit"] == 300000 and row["hard_limit"] == 300000
    assert row["overage_policy"] == "reject"
    assert row["updated_at_ms"] == AT


def test_ensure_period_is_idempotent_second_call_returns_same_row():
    conn = _conn()
    first = quota_ledger.ensure_period(conn, "o1", "token", _plan(), AT)
    second = quota_ledger.ensure_period(conn, "o1", "token", _plan(), AT)
    assert dict(second) == dict(first)
    count = conn.execute("SELECT COUNT(*) AS n FROM mt_quota_balances").fetchone()["n"]
    assert count == 1


def test_ensure_period_edg_unit_uses_edg_limits():
    conn = _conn()
    row = quota_ledger.ensure_period(conn, "o1", "edg_cache", _plan(), AT)
    assert row["unit"] == "edg_cache"
    assert row["soft_limit"] == 1000 and row["hard_limit"] == 1000
    assert row["overage_policy"] == "reject"


def test_ensure_period_day_bounds_follow_period_bounds():
    conn = _conn()
    start, end = period_bounds("day", AT)
    row = quota_ledger.ensure_period(conn, "o1", "token", _plan(quota_period="day"), AT)
    assert row["period_start_ms"] == start
    assert row["period_end_ms"] == end
    assert start != MONTH_START


def test_ensure_period_keeps_preexisting_row_untouched():
    conn = _conn()
    conn.execute(
        "INSERT INTO mt_quota_balances VALUES('o1','token',?, ?,5000,100,300000,300000,'reject',?)",
        (MONTH_START, MONTH_END, AT - 1))
    row = quota_ledger.ensure_period(conn, "o1", "token", _plan(), AT)
    assert row["granted"] == 5000 and row["consumed"] == 100
    assert row["updated_at_ms"] == AT - 1


def test_grant_plan_token_and_edg():
    conn = _conn()
    result = quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(),
                                     source_type="period", source_id="ord-1", at_ms=AT)
    assert result == {"token": 300000, "edg_cache": 1000}
    token = _balance(conn, "token")
    assert token["granted"] == 300000 and token["consumed"] == 0
    assert token["hard_limit"] == 300000
    edg = _balance(conn, "edg_cache")
    assert edg["granted"] == 1000
    rows = _ledger(conn)
    assert len(rows) == 2
    by_unit = {r["unit"]: r for r in rows}
    assert by_unit["token"]["reason"] == "grant"
    assert by_unit["token"]["source_type"] == "period"
    assert by_unit["token"]["source_id"] == "ord-1"
    assert by_unit["token"]["period_start_ms"] == MONTH_START
    assert (by_unit["token"]["granted_delta"], by_unit["token"]["consumed_delta"],
            by_unit["token"]["delta"]) == (300000, 0, 300000)
    assert (by_unit["edg_cache"]["granted_delta"], by_unit["edg_cache"]["delta"]) == (1000, 1000)


def test_grant_plan_zero_quotas_creates_nothing():
    conn = _conn()
    result = quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(token_quota=0, edg_quota=0),
                                     source_type="period", source_id="ord-1", at_ms=AT)
    assert result == {"token": 0, "edg_cache": 0}
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_quota_balances").fetchone()["n"] == 0
    assert _ledger(conn) == []


def test_grant_plan_negative_quota_treated_as_zero():
    conn = _conn()
    result = quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(token_quota=-5, edg_quota=0),
                                     source_type="period", source_id="ord-1", at_ms=AT)
    assert result == {"token": 0, "edg_cache": 0}
    assert _balance(conn, "token") is None


def test_grant_plan_token_only_when_edg_zero():
    conn = _conn()
    result = quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(edg_quota=0),
                                     source_type="period", source_id="ord-1", at_ms=AT)
    assert result == {"token": 300000, "edg_cache": 0}
    assert _balance(conn, "token") is not None
    assert _balance(conn, "edg_cache") is None
    assert len(_ledger(conn)) == 1


def test_grant_plan_unknown_source_type_normalized_to_admin():
    conn = _conn()
    quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(edg_quota=0),
                            source_type="trial", source_id="tr-1", at_ms=AT)
    assert _ledger(conn)[0]["source_type"] == "admin"


def test_grant_plan_known_source_types_kept():
    for source_type in ("period", "usage", "refund", "admin"):
        conn = _conn()
        quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(edg_quota=0),
                                source_type=source_type, source_id="s-1", at_ms=AT)
        assert _ledger(conn)[0]["source_type"] == source_type


def test_grant_plan_raises_hard_limit_to_cover_total_granted():
    # 第一笔试用建行：hard_limit=300000；第二笔购买只加 granted 不建行，
    # hard_limit 必须抬到 granted 总额，否则新增额度消费不到。
    conn = _conn()
    quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(),
                            source_type="period", source_id="trial-1", at_ms=AT)
    quota_ledger.grant_plan(conn, org_id="o1",
                            plan=_plan(token_quota=3000000, edg_quota=0,
                                       token_soft_limit=3000000, token_hard_limit=3000000),
                            source_type="period", source_id="ord-2", at_ms=AT)
    token = _balance(conn, "token")
    assert token["granted"] == 3300000
    assert token["hard_limit"] == 3300000


def test_grant_plan_single_grant_does_not_change_hard_limit():
    conn = _conn()
    quota_ledger.grant_plan(conn, org_id="o1", plan=_plan(),
                            source_type="period", source_id="trial-1", at_ms=AT)
    token = _balance(conn, "token")
    assert token["granted"] == 300000
    assert token["hard_limit"] == 300000
    # hard_limit 高于 granted 时也不下调
    conn2 = _conn()
    quota_ledger.grant_plan(conn2, org_id="o1",
                            plan=_plan(token_quota=100000, edg_quota=0,
                                       token_soft_limit=300000, token_hard_limit=300000),
                            source_type="period", source_id="trial-1", at_ms=AT)
    token2 = _balance(conn2, "token")
    assert token2["granted"] == 100000
    assert token2["hard_limit"] == 300000
