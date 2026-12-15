# Tests for app.billing.trials (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""试用模块测试：注册授试用 / 人工发放 / 撤销 / 到期 / 列表。

只建 trials 及其真实依赖（quota_ledger.grant_plan、features.grant_plan_features、
state.transition、multitenant.audit.write_audit）实际触到的表和列；全部断言
均取自 /tmp/billing_fetch/trials.py（桥头 65fcadec）读到的 SQL 与分支。
"""
from __future__ import annotations

import sqlite3

from app.billing import trials
from app.errors import ApiError

AT = 1780272000000  # 2026-06-01 00:00 UTC（固定时刻，周期切分确定）
DAY_MS = 24 * 60 * 60 * 1000


def _connect():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.executescript(
        """
        CREATE TABLE mt_orgs (
            id TEXT PRIMARY KEY, name TEXT, status TEXT,
            created_at_ms INTEGER, updated_at_ms INTEGER);
        CREATE TABLE mt_plans (
            code TEXT PRIMARY KEY, version INTEGER, name TEXT, price_minor INTEGER,
            currency TEXT, token_quota INTEGER, edg_quota INTEGER, quota_period TEXT,
            token_soft_limit INTEGER, token_hard_limit INTEGER,
            edg_soft_limit INTEGER, edg_hard_limit INTEGER,
            token_overage_policy TEXT, edg_overage_policy TEXT, active INTEGER,
            features_json TEXT, tier_id TEXT, updated_at_ms INTEGER);
        CREATE TABLE mt_trials (
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, plan_version INTEGER,
            days INTEGER, status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER,
            granted_by TEXT, revoked_at_ms INTEGER, created_at_ms INTEGER);
        CREATE TABLE mt_orders (
            id TEXT PRIMARY KEY, org_id TEXT, user_id TEXT, idempotency_key TEXT,
            plan_code TEXT, plan_version INTEGER, plan_snapshot_json TEXT,
            campaign_snapshot_json TEXT, coupon_code TEXT, coupon_snapshot_json TEXT,
            discount_minor INTEGER, balance_applied_minor INTEGER, amount_minor INTEGER,
            payable_minor INTEGER, currency TEXT, provider TEXT, provider_order_id TEXT,
            status TEXT, callback_base_url TEXT, notify_url TEXT,
            payment_split_json TEXT, trial_id TEXT, referral_code TEXT,
            anomaly_reason TEXT, refunded_amount_minor INTEGER,
            created_at_ms INTEGER, updated_at_ms INTEGER, paid_at_ms INTEGER,
            refunded_at_ms INTEGER, cancelled_at_ms INTEGER);
        CREATE TABLE mt_order_transitions (
            id TEXT PRIMARY KEY, order_id TEXT, from_status TEXT, to_status TEXT,
            actor_type TEXT, actor_id TEXT, reason TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_entitlements (
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, plan_version INTEGER,
            source_order_id TEXT UNIQUE, status TEXT, starts_at_ms INTEGER,
            ends_at_ms INTEGER, revoked_at_ms INTEGER, created_at_ms INTEGER);
        CREATE TABLE mt_quota_balances (
            org_id TEXT, unit TEXT, period_start_ms INTEGER, period_end_ms INTEGER,
            granted INTEGER, consumed INTEGER, soft_limit INTEGER, hard_limit INTEGER,
            overage_policy TEXT, updated_at_ms INTEGER,
            PRIMARY KEY (org_id, unit, period_start_ms));
        CREATE TABLE mt_quota_ledger (
            id TEXT PRIMARY KEY, org_id TEXT, unit TEXT, period_start_ms INTEGER,
            reason TEXT, source_type TEXT, source_id TEXT, granted_delta INTEGER,
            consumed_delta INTEGER, delta INTEGER, created_at_ms INTEGER,
            UNIQUE (org_id, unit, period_start_ms, reason, source_type, source_id));
        CREATE TABLE mt_feature_catalog (
            key TEXT PRIMARY KEY, name TEXT, category TEXT, description TEXT,
            default_enabled INTEGER, always_disabled INTEGER NOT NULL DEFAULT 0,
            created_at_ms INTEGER);
        CREATE TABLE mt_feature_grants (
            id TEXT PRIMARY KEY, subject_type TEXT, subject_id TEXT, feature_key TEXT,
            value_json TEXT, source_type TEXT, source_id TEXT, status TEXT,
            starts_at_ms INTEGER, ends_at_ms INTEGER, revoked_at_ms INTEGER,
            granted_by TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_feature_changes (
            id TEXT PRIMARY KEY, subject_type TEXT, subject_id TEXT, feature_key TEXT,
            action TEXT, before_json TEXT, after_json TEXT, actor_type TEXT,
            actor_id TEXT, reason TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_audit_log (
            id TEXT PRIMARY KEY, org_id TEXT, actor_type TEXT, actor_id TEXT,
            action TEXT, object_type TEXT, object_id TEXT, request_id TEXT,
            before_json TEXT, after_json TEXT, result TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_runtime_settings (
            key TEXT PRIMARY KEY, value_json TEXT NOT NULL,
            updated_by TEXT NOT NULL DEFAULT '', updated_at_ms INTEGER NOT NULL);
        """
    )
    return conn


def _seed_org(conn, org_id="o1"):
    conn.execute(
        "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?)",
        (org_id, "Org", "active", AT, AT),
    )


def _seed_catalog_chat(conn):
    conn.execute(
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,always_disabled,created_at_ms)"
        " VALUES('workbench.chat','工作台对话','workbench','基础对话与任务执行',1,0,?)",
        (AT,),
    )


def _seed_plan(conn, code="pro"):
    conn.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,features_json,tier_id,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (code, 1, "Pro", 5900, "CNY", 300000, 0, "month",
         300000, 300000, 0, 0, "reject", "reject", 1, '["workbench.chat"]', None, AT),
    )


def _audit_actions(conn, org_id="o1"):
    rows = conn.execute(
        "SELECT action FROM mt_audit_log WHERE org_id=? ORDER BY created_at_ms,action", (org_id,)
    ).fetchall()
    return [row["action"] for row in rows]


def test_ensure_trial_plan_inserts_trial_row():
    conn = _connect()
    row = trials.ensure_trial_plan(conn, at_ms=AT)
    assert row["code"] == "trial"
    assert row["version"] == 1
    assert row["token_quota"] == 300000
    assert row["edg_quota"] == 0
    assert row["quota_period"] == "month"
    assert row["price_minor"] == 0
    assert row["features_json"] == '["workbench.chat"]'
    assert row["tier_id"] is None
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_plans WHERE code='trial'").fetchone()["n"] == 1


def test_ensure_trial_plan_is_idempotent_and_never_overwrites():
    conn = _connect()
    trials.ensure_trial_plan(conn, at_ms=AT)
    conn.execute("UPDATE mt_plans SET name='运营改过' WHERE code='trial'")
    row = trials.ensure_trial_plan(conn, at_ms=AT)
    assert row["name"] == "运营改过"
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_plans WHERE code='trial'").fetchone()["n"] == 1


def test_grant_at_registration_happy_path():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    result = trials.grant_at_registration(
        conn, org_id="o1", user_id="u1", base_url="https://example.invalid", at_ms=AT,
    )
    trial = result["trial"]
    assert trial["status"] == "active"
    assert trial["plan_code"] == "trial"
    assert trial["days"] == trials.TRIAL_DAYS == 30
    assert trial["starts_at_ms"] == AT
    assert trial["ends_at_ms"] == AT + 30 * DAY_MS
    assert trial["granted_by"] == trials.TRIAL_GRANTED_BY == "system:register"
    order = result["order"]
    assert order["status"] == "paid"
    assert order["amount_minor"] == 0
    assert order["payable_minor"] == 0
    assert order["provider"] == "sandbox"
    assert order["trial_id"] == trial["id"]
    assert order["paid_at_ms"] == AT
    assert order["idempotency_key"] == "trial:o1"
    entitlement = result["entitlement"]
    assert entitlement["status"] == "active"
    assert entitlement["source_order_id"] == order["id"]
    assert entitlement["plan_code"] == "trial"
    assert entitlement["ends_at_ms"] == AT + 30 * DAY_MS
    assert result["quota_grants"] == {"token": 300000, "edg_cache": 0}
    assert result["feature_keys"] == ["workbench.chat"]
    balance = conn.execute(
        "SELECT granted,consumed FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()
    assert (balance["granted"], balance["consumed"]) == (300000, 0)
    grant_rows = conn.execute(
        "SELECT status FROM mt_feature_grants WHERE subject_id='o1' AND feature_key='workbench.chat'"
    ).fetchall()
    assert len(grant_rows) == 1 and grant_rows[0]["status"] == "active"
    assert _audit_actions(conn) == ["entitlement.grant", "trial.grant"]


def test_registration_gift_config_drives_days_and_extra_features():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    conn.execute(
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,always_disabled,created_at_ms)"
        " VALUES('market.private.read','私有市场','market','读取私有资产',0,0,?)",
        (AT,),
    )
    updated = trials.update_registration_gift(
        conn,
        value={"enabled": True, "days": 7, "plan_code": "trial",
               "feature_keys": ["market.private.read", "market.private.read"]},
        actor_id="owner-1", at_ms=AT,
    )
    assert updated["days"] == 7 and updated["updated_by"] == "owner-1"
    assert updated["feature_keys"] == ["market.private.read"]
    result = trials.grant_at_registration(
        conn, org_id="o1", user_id="u1", base_url="", at_ms=AT,
    )
    assert result["trial"]["days"] == 7
    assert result["trial"]["ends_at_ms"] == AT + 7 * DAY_MS
    assert result["entitlement"]["ends_at_ms"] == AT + 7 * DAY_MS
    assert result["feature_keys"] == ["workbench.chat", "market.private.read"]
    extra = conn.execute(
        "SELECT source_type,source_id,ends_at_ms FROM mt_feature_grants "
        "WHERE feature_key='market.private.read' AND subject_id='o1'"
    ).fetchall()
    assert len(extra) == 1
    assert extra[0]["source_type"] == "trial"
    assert extra[0]["source_id"] == result["trial"]["id"]
    assert extra[0]["ends_at_ms"] == AT + 7 * DAY_MS


def test_registration_gift_disabled_creates_no_trial_order_or_entitlement():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    trials.update_registration_gift(
        conn, value={"enabled": False, "days": 30, "plan_code": "trial", "feature_keys": []},
        actor_id="owner-1", at_ms=AT,
    )
    result = trials.grant_at_registration(conn, org_id="o1", user_id="u1", at_ms=AT)
    assert result["disabled"] is True and result["trial"] is None
    for table in ("mt_trials", "mt_orders", "mt_entitlements", "mt_quota_ledger",
                  "mt_feature_grants"):
        assert conn.execute(f"SELECT COUNT(*) AS n FROM {table}").fetchone()["n"] == 0, table


def test_grant_happy_path():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    result = trials.grant(
        conn, org_id="o1", plan_code="pro", days=14, granted_by="admin1",
        actor_type="admin", actor_id="admin1", reason="运营发放", at_ms=AT,
    )
    trial = result["trial"]
    assert trial["status"] == "active"
    assert trial["plan_code"] == "pro"
    assert trial["days"] == 14
    assert trial["ends_at_ms"] == AT + 14 * DAY_MS
    assert trial["granted_by"] == "admin1"
    assert result["quota_grants"] == {"token": 300000, "edg_cache": 0}
    assert result["feature_keys"] == ["workbench.chat"]
    assert _audit_actions(conn) == ["trial.grant"]


def test_grant_days_invalid():
    conn = _connect()
    _seed_org(conn)
    _seed_plan(conn)
    for bad_days in (0, -1, 3651):
        try:
            trials.grant(conn, org_id="o1", plan_code="pro", days=bad_days,
                         granted_by="admin1", at_ms=AT)
        except ApiError as err:
            assert err.status_code == 422
            assert err.code == "TRIAL_DAYS_INVALID"
        else:
            assert False, "days=%s 应报 TRIAL_DAYS_INVALID" % bad_days
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_trials").fetchone()["n"] == 0
    # 运营要求支持跨年赠送：上限 3650 天，不能再沿用旧的 365 天。
    granted = trials.grant(conn, org_id="o1", plan_code="pro", days=3650,
                           granted_by="admin1", at_ms=AT)
    assert granted["trial"]["days"] == 3650
    assert granted["trial"]["ends_at_ms"] == AT + 3650 * DAY_MS


def test_grant_org_not_found():
    conn = _connect()
    _seed_plan(conn)
    try:
        trials.grant(conn, org_id="missing", plan_code="pro", days=7,
                     granted_by="admin1", at_ms=AT)
    except ApiError as err:
        assert (err.status_code, err.code) == (404, "ORG_NOT_FOUND")
    else:
        assert False, "组织不存在应报 ORG_NOT_FOUND"


def test_grant_plan_not_found():
    conn = _connect()
    _seed_org(conn)
    try:
        trials.grant(conn, org_id="o1", plan_code="no-such-plan", days=7,
                     granted_by="admin1", at_ms=AT)
    except ApiError as err:
        assert (err.status_code, err.code) == (404, "PLAN_NOT_FOUND")
    else:
        assert False, "计划不存在应报 PLAN_NOT_FOUND"


def test_grant_already_active_conflict():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    trials.grant(conn, org_id="o1", plan_code="pro", days=7, granted_by="admin1", at_ms=AT)
    try:
        trials.grant(conn, org_id="o1", plan_code="pro", days=7, granted_by="admin1", at_ms=AT)
    except ApiError as err:
        assert (err.status_code, err.code) == (409, "TRIAL_ALREADY_ACTIVE")
    else:
        assert False, "已有进行中试用应报 TRIAL_ALREADY_ACTIVE"
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_trials").fetchone()["n"] == 1


def test_revoke_recovers_unused_quota_and_feature():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    granted = trials.grant(conn, org_id="o1", plan_code="pro", days=30,
                           granted_by="admin1", at_ms=AT)
    trial_id = granted["trial"]["id"]
    result = trials.revoke(conn, trial_id, actor_type="admin", actor_id="admin1",
                           reason="人工撤销", at_ms=AT + DAY_MS)
    assert result["already_closed"] is False
    assert result["trial"]["status"] == "revoked"
    assert result["trial"]["revoked_at_ms"] == AT + DAY_MS
    assert result["quota_revoked"] == {"token": 300000}
    balance = conn.execute(
        "SELECT granted FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()
    assert balance["granted"] == 0
    grant_row = conn.execute(
        "SELECT status FROM mt_feature_grants WHERE subject_id='o1' AND feature_key='workbench.chat'"
    ).fetchone()
    assert grant_row["status"] == "revoked"
    assert "trial.revoked" in _audit_actions(conn)


def test_revoke_only_recovers_unused_part_when_partly_consumed():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    granted = trials.grant(conn, org_id="o1", plan_code="pro", days=30,
                           granted_by="admin1", at_ms=AT)
    conn.execute(
        "UPDATE mt_quota_balances SET consumed=100000 WHERE org_id='o1' AND unit='token'"
    )
    result = trials.revoke(conn, granted["trial"]["id"], actor_type="admin",
                           actor_id="admin1", reason="人工撤销", at_ms=AT + DAY_MS)
    # 已消耗的 100000 无法追回，只回收未用的 200000；余额 granted 剩 100000（= consumed）。
    assert result["quota_revoked"] == {"token": 200000}
    balance = conn.execute(
        "SELECT granted,consumed FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()
    assert (balance["granted"], balance["consumed"]) == (100000, 100000)


def test_revoke_twice_returns_already_closed():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    granted = trials.grant(conn, org_id="o1", plan_code="pro", days=30,
                           granted_by="admin1", at_ms=AT)
    trial_id = granted["trial"]["id"]
    trials.revoke(conn, trial_id, actor_type="admin", actor_id="admin1",
                  reason="第一次", at_ms=AT + DAY_MS)
    second = trials.revoke(conn, trial_id, actor_type="admin", actor_id="admin1",
                           reason="第二次", at_ms=AT + 2 * DAY_MS)
    assert second == {"trial_id": trial_id, "status": "revoked", "already_closed": True}
    assert conn.execute(
        "SELECT COUNT(*) AS n FROM mt_audit_log WHERE action='trial.revoked'"
    ).fetchone()["n"] == 1


def test_revoke_missing_trial():
    conn = _connect()
    try:
        trials.revoke(conn, "no-such-trial", actor_type="admin", actor_id="admin1",
                      reason="x", at_ms=AT)
    except ApiError as err:
        assert (err.status_code, err.code) == (404, "TRIAL_NOT_FOUND")
    else:
        assert False, "试用不存在应报 TRIAL_NOT_FOUND"


def test_revoke_when_plan_deleted_recovers_nothing_but_still_closes():
    conn = _connect()
    _seed_org(conn)
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    granted = trials.grant(conn, org_id="o1", plan_code="pro", days=30,
                           granted_by="admin1", at_ms=AT)
    conn.execute("DELETE FROM mt_plans WHERE code='pro'")
    result = trials.revoke(conn, granted["trial"]["id"], actor_type="admin",
                           actor_id="admin1", reason="计划已删", at_ms=AT + DAY_MS)
    assert result["quota_revoked"] == {}
    assert result["trial"]["status"] == "revoked"


def test_expire_due_expires_only_due_trials():
    conn = _connect()
    _seed_org(conn, "o1")
    _seed_org(conn, "o2")
    _seed_catalog_chat(conn)
    _seed_plan(conn)
    short = trials.grant(conn, org_id="o1", plan_code="pro", days=1,
                         granted_by="admin1", at_ms=AT)
    long_trial = trials.grant(conn, org_id="o2", plan_code="pro", days=30,
                              granted_by="admin1", at_ms=AT)
    expired = trials.expire_due(conn, at_ms=AT + 2 * DAY_MS)
    assert len(expired) == 1
    assert expired[0]["trial"]["id"] == short["trial"]["id"]
    assert expired[0]["trial"]["status"] == "expired"
    assert expired[0]["already_closed"] is False
    still_active = conn.execute(
        "SELECT status FROM mt_trials WHERE id=?", (long_trial["trial"]["id"],)
    ).fetchone()
    assert still_active["status"] == "active"
    assert trials.expire_due(conn, at_ms=AT + 2 * DAY_MS) == []


def test_list_for_org_newest_first():
    conn = _connect()
    conn.execute(
        """INSERT INTO mt_trials(id,org_id,plan_code,plan_version,days,status,starts_at_ms,
        ends_at_ms,granted_by,revoked_at_ms,created_at_ms)
        VALUES('t-old','o1','pro',1,7,'revoked',?,?,'admin1',?,?)""",
        (AT, AT + 7 * DAY_MS, AT, AT),
    )
    conn.execute(
        """INSERT INTO mt_trials(id,org_id,plan_code,plan_version,days,status,starts_at_ms,
        ends_at_ms,granted_by,revoked_at_ms,created_at_ms)
        VALUES('t-new','o1','pro',1,30,'active',?,?,'admin1',NULL,?)""",
        (AT + DAY_MS, AT + 31 * DAY_MS, AT + DAY_MS),
    )
    conn.execute(
        """INSERT INTO mt_trials(id,org_id,plan_code,plan_version,days,status,starts_at_ms,
        ends_at_ms,granted_by,revoked_at_ms,created_at_ms)
        VALUES('t-other','o2','pro',1,30,'active',?,?,'admin1',NULL,?)""",
        (AT + 2 * DAY_MS, AT + 32 * DAY_MS, AT + 2 * DAY_MS),
    )
    rows = trials.list_for_org(conn, "o1")
    assert [row["id"] for row in rows] == ["t-new", "t-old"]
    assert trials.list_for_org(conn, "nobody") == []
