# Tests for app.billing.features (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""能力开关 features.py 的测试：grant/revoke、档位阶梯、plan 下发、resolve/check。"""
from __future__ import annotations

import json
import sqlite3

from app.billing import features
from app.errors import ApiError

AT = 1796176800000  # 2026-12-02 10:00 CST


def _conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.executescript(
        """
        CREATE TABLE mt_feature_catalog(
            key TEXT PRIMARY KEY, name TEXT, category TEXT, description TEXT,
            default_enabled INTEGER, always_disabled INTEGER);
        CREATE TABLE mt_orgs(id TEXT PRIMARY KEY);
        CREATE TABLE mt_users(id TEXT PRIMARY KEY);
        CREATE TABLE mt_feature_grants(
            id TEXT PRIMARY KEY, subject_type TEXT, subject_id TEXT, feature_key TEXT,
            value_json TEXT, source_type TEXT, source_id TEXT, status TEXT,
            starts_at_ms INTEGER, ends_at_ms INTEGER, revoked_at_ms INTEGER,
            granted_by TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_feature_changes(
            id TEXT PRIMARY KEY, subject_type TEXT, subject_id TEXT, feature_key TEXT,
            action TEXT, before_json TEXT, after_json TEXT, actor_type TEXT,
            actor_id TEXT, reason TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_plans(
            code TEXT, version INTEGER, features_json TEXT, tier_id TEXT,
            PRIMARY KEY(code, version));
        CREATE TABLE license_tiers(
            id TEXT PRIMARY KEY, sort_order INTEGER,
            feature_keys_json TEXT, feature_denied_json TEXT);
        CREATE TABLE mt_entitlements(
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, plan_version INTEGER,
            status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER);
        CREATE TABLE mt_trials(
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, plan_version INTEGER,
            status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER);
        """
    )
    conn.execute(
        "INSERT INTO mt_feature_catalog VALUES"
        "('video_export','视频导出','video','导出成片',1,0),"
        "('code_agent','编程助手','code','写代码',0,0),"
        "('office_ppt','演示文稿','office','做 PPT',0,0),"
        "('legacy_x','旧能力','misc','已下线',0,1)"
    )
    conn.execute("INSERT INTO mt_orgs VALUES('o1')")
    conn.execute("INSERT INTO mt_users VALUES('u1')")
    return conn


def _grants(conn, **where):
    rows = conn.execute("SELECT * FROM mt_feature_grants").fetchall()
    return [dict(r) for r in rows]


def _changes(conn):
    return [dict(r) for r in conn.execute(
        "SELECT * FROM mt_feature_changes ORDER BY created_at_ms").fetchall()]


def _expect_error(fn, status_code, code):
    try:
        fn()
    except ApiError as err:
        assert err.status_code == status_code, (err.status_code, err.code)
        assert err.code == code, (err.status_code, err.code)
        return err
    raise AssertionError(f"expected ApiError {status_code} {code}")


def test_catalog_sorted_by_category_then_key():
    conn = _conn()
    rows = features.catalog(conn)
    assert [(r["category"], r["key"]) for r in rows] == [
        ("code", "code_agent"),
        ("misc", "legacy_x"),
        ("office", "office_ppt"),
        ("video", "video_export"),
    ]
    assert rows[0]["name"] == "编程助手"
    assert rows[0]["default_enabled"] == 0


def test_catalog_empty_when_no_rows():
    conn = _conn()
    conn.execute("DELETE FROM mt_feature_catalog")
    assert features.catalog(conn) == []


def test_always_disabled_keys_only_flagged():
    conn = _conn()
    assert features.always_disabled_keys(conn) == {"legacy_x"}


def test_grant_new_defaults_enabled_true_and_records_change():
    conn = _conn()
    got = features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                         value=None, granted_by="admin-1", actor_id="admin-1", at_ms=AT)
    assert got["status"] == "active"
    assert got["subject_type"] == "org" and got["subject_id"] == "o1"
    assert json.loads(got["value_json"]) == {"enabled": True}
    assert got["source_type"] == "admin" and got["source_id"] == ""
    assert got["starts_at_ms"] == AT and got["created_at_ms"] == AT
    assert got["ends_at_ms"] is None and got["revoked_at_ms"] is None
    changes = _changes(conn)
    assert len(changes) == 1
    assert changes[0]["action"] == "grant"
    assert changes[0]["before_json"] is None
    assert json.loads(changes[0]["after_json"])["id"] == got["id"]


def test_grant_explicit_value_and_ends_at():
    conn = _conn()
    got = features.grant(conn, subject_type="user", subject_id="u1", feature_key="office_ppt",
                         value={"enabled": False, "limit": 3}, source_type="manual",
                         source_id="m-1", ends_at_ms=AT + 1000, granted_by="admin-1",
                         actor_id="admin-1", reason="test", at_ms=AT)
    assert json.loads(got["value_json"]) == {"enabled": False, "limit": 3}
    assert got["ends_at_ms"] == AT + 1000
    assert _changes(conn)[0]["reason"] == "test"


def test_grant_same_source_upserts_and_keeps_id():
    conn = _conn()
    first = features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                           value={"enabled": True}, source_type="order", source_id="ord-9",
                           granted_by="sys", actor_id="sys", at_ms=AT)
    second = features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                            value={"enabled": False}, source_type="order", source_id="ord-9",
                            granted_by="sys", actor_id="sys", at_ms=AT + 5)
    assert second["id"] == first["id"]
    assert json.loads(second["value_json"]) == {"enabled": False}
    assert second["created_at_ms"] == AT + 5
    assert len(_grants(conn)) == 1
    changes = _changes(conn)
    assert len(changes) == 2
    assert changes[1]["before_json"] is not None
    assert json.loads(changes[1]["before_json"])["id"] == first["id"]


def test_grant_different_source_creates_second_row():
    conn = _conn()
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, source_type="order", source_id="ord-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, source_type="trial", source_id="tr-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    assert len(_grants(conn)) == 2


def test_grant_invalid_subject_type():
    conn = _conn()
    _expect_error(
        lambda: features.grant(conn, subject_type="team", subject_id="o1",
                               feature_key="code_agent", value=None,
                               granted_by="a", actor_id="a", at_ms=AT),
        422, "FEATURE_SUBJECT_INVALID")


def test_grant_missing_subject():
    conn = _conn()
    _expect_error(
        lambda: features.grant(conn, subject_type="org", subject_id="no-such",
                               feature_key="code_agent", value=None,
                               granted_by="a", actor_id="a", at_ms=AT),
        404, "FEATURE_SUBJECT_NOT_FOUND")


def test_grant_missing_feature():
    conn = _conn()
    _expect_error(
        lambda: features.grant(conn, subject_type="org", subject_id="o1",
                               feature_key="ghost", value=None,
                               granted_by="a", actor_id="a", at_ms=AT),
        404, "FEATURE_NOT_FOUND")


def test_grant_invalid_source_type():
    conn = _conn()
    _expect_error(
        lambda: features.grant(conn, subject_type="org", subject_id="o1",
                               feature_key="code_agent", value=None, source_type="weird",
                               granted_by="a", actor_id="a", at_ms=AT),
        422, "FEATURE_SOURCE_INVALID")


def test_revoke_single_grant():
    conn = _conn()
    got = features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                         value=None, granted_by="admin-1", actor_id="admin-1", at_ms=AT)
    result = features.revoke(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                             granted_by="admin-2", actor_id="admin-2", reason="off", at_ms=AT + 10)
    assert result == {"revoked": 1, "feature_key": "code_agent", "subject_id": "o1"}
    row = _grants(conn)[0]
    assert row["status"] == "revoked"
    assert row["revoked_at_ms"] == AT + 10
    assert row["granted_by"] == "admin-2"
    assert got["id"] == row["id"]
    changes = _changes(conn)
    assert changes[-1]["action"] == "revoke"
    assert json.loads(changes[-1]["before_json"])["status"] == "active"
    assert json.loads(changes[-1]["after_json"])["status"] == "revoked"


def test_revoke_without_active_grant_404():
    conn = _conn()
    _expect_error(
        lambda: features.revoke(conn, subject_type="org", subject_id="o1",
                                feature_key="code_agent", granted_by="a", actor_id="a", at_ms=AT),
        404, "FEATURE_GRANT_NOT_FOUND")


def test_revoke_source_filter_only_matching_source():
    conn = _conn()
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, source_type="order", source_id="ord-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, source_type="trial", source_id="tr-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    result = features.revoke(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                             source_type="trial", granted_by="a", actor_id="a", at_ms=AT)
    assert result["revoked"] == 1
    statuses = {g["source_type"]: g["status"] for g in _grants(conn)}
    assert statuses == {"order": "active", "trial": "revoked"}


def test_revoke_source_across_subjects_and_idempotent_second_call():
    conn = _conn()
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, source_type="trial", source_id="tr-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    features.grant(conn, subject_type="user", subject_id="u1", feature_key="office_ppt",
                   value=None, source_type="trial", source_id="tr-1",
                   granted_by="sys", actor_id="sys", at_ms=AT)
    assert features.revoke_source(conn, source_type="trial", source_id="tr-1",
                                  actor_id="sys", reason="trial ended", at_ms=AT + 7) == 2
    assert {g["status"] for g in _grants(conn)} == {"revoked"}
    assert {c["actor_type"] for c in _changes(conn) if c["action"] == "revoke"} == {"system"}
    assert features.revoke_source(conn, source_type="trial", source_id="tr-1",
                                  actor_id="sys", reason="again", at_ms=AT + 8) == 0


def test_plan_feature_keys_prefers_tier_row():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[\"code_agent\"]', '[]')")
    plan = {"tier_id": "t1", "features_json": '["office_ppt"]'}
    assert features.plan_feature_keys(conn, plan) == ["code_agent"]


def test_plan_feature_keys_falls_back_to_plan_cache():
    conn = _conn()
    assert features.plan_feature_keys(conn, {"tier_id": "missing", "features_json": '["office_ppt"]'}) == ["office_ppt"]
    assert features.plan_feature_keys(conn, {"features_json": '["code_agent"]'}) == ["code_agent"]
    assert features.plan_feature_keys(conn, {"tier_id": "t1", "features_json": "not-json"}) == []
    assert features.plan_feature_keys(conn, {}) == []


def test_sync_plan_features_updates_cache_and_missing_tier_zero():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[\"code_agent\", \"office_ppt\"]', '[]')")
    conn.execute("INSERT INTO mt_plans VALUES('pro', 1, '[]', 't1')")
    conn.execute("INSERT INTO mt_plans VALUES('free', 1, '[]', 't9')")
    assert features.sync_plan_features(conn, "t1") == 1
    row = conn.execute("SELECT features_json FROM mt_plans WHERE code='pro'").fetchone()
    assert json.loads(row["features_json"]) == ["code_agent", "office_ppt"]
    assert features.sync_plan_features(conn, "no-tier") == 0


def test_set_tier_features_writes_keys_and_clears_newly_allowed_denials():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[]', '[\"code_agent\", \"office_ppt\"]')")
    conn.execute("INSERT INTO mt_plans VALUES('pro', 1, '[]', 't1')")
    features.set_tier_features(conn, "t1", ["code_agent"])
    row = conn.execute("SELECT feature_keys_json, feature_denied_json FROM license_tiers WHERE id='t1'").fetchone()
    assert json.loads(row["feature_keys_json"]) == ["code_agent"]
    assert json.loads(row["feature_denied_json"]) == ["office_ppt"]
    cached = conn.execute("SELECT features_json FROM mt_plans WHERE code='pro'").fetchone()
    assert json.loads(cached["features_json"]) == ["code_agent"]


def test_set_tier_features_rejects_always_disabled_key_without_writing():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[]', '[]')")
    _expect_error(lambda: features.set_tier_features(conn, "t1", ["code_agent", "legacy_x"]),
                  422, "FEATURE_ALWAYS_DISABLED")
    row = conn.execute("SELECT feature_keys_json FROM license_tiers WHERE id='t1'").fetchone()
    assert json.loads(row["feature_keys_json"]) == []


def test_assert_tier_monotonic_valid_ladder_passes():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES"
                 "('t1', 1, '[\"code_agent\"]', '[\"office_ppt\"]'),"
                 "('t2', 2, '[\"code_agent\", \"office_ppt\"]', '[]')")
    features.assert_tier_monotonic(conn)  # no raise


def test_assert_tier_monotonic_higher_tier_missing_key():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES"
                 "('t1', 1, '[\"code_agent\", \"office_ppt\"]', '[]'),"
                 "('t2', 2, '[\"code_agent\"]', '[]')")
    err = _expect_error(lambda: features.assert_tier_monotonic(conn), 409, "TIER_LADDER_INVALID")
    assert "office_ppt" in err.message


def test_assert_tier_monotonic_allowed_denied_overlap():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[\"code_agent\"]', '[\"code_agent\"]')")
    err = _expect_error(lambda: features.assert_tier_monotonic(conn), 409, "TIER_LADDER_INVALID")
    assert "code_agent" in err.message


def test_assert_tier_monotonic_higher_tier_adds_denial():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES"
                 "('t1', 1, '[\"code_agent\"]', '[]'),"
                 "('t2', 2, '[\"code_agent\"]', '[\"office_ppt\"]')")
    err = _expect_error(lambda: features.assert_tier_monotonic(conn), 409, "TIER_LADDER_INVALID")
    assert "office_ppt" in err.message


def test_grant_plan_features_grants_only_catalog_keys_and_skips_existing():
    conn = _conn()
    plan = {"tier_id": None, "features_json": '["code_agent", "office_ppt", "ghost_key"]'}
    returned = features.grant_plan_features(
        conn, org_id="o1", plan=plan, source_type="order", source_id="ord-1",
        granted_by="sys", at_ms=AT)
    assert returned == ["code_agent", "office_ppt", "ghost_key"]
    assert len(_grants(conn)) == 2
    assert {g["feature_key"] for g in _grants(conn)} == {"code_agent", "office_ppt"}
    assert {g["source_type"] for g in _grants(conn)} == {"order"}
    # second call: existing active grants are skipped, no duplicate rows
    features.grant_plan_features(conn, org_id="o1", plan=plan, source_type="order",
                                 source_id="ord-1", granted_by="sys", at_ms=AT)
    assert len(_grants(conn)) == 2


def _seed_plan_entitlement(conn):
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[\"code_agent\"]', '[]')")
    conn.execute("INSERT INTO mt_plans VALUES('pro', 1, '[]', 't1')")
    conn.execute("INSERT INTO mt_entitlements VALUES('e1', 'o1', 'pro', 1, 'active', 0, NULL)")


def test_resolve_defaults_plan_and_explicit_admin_grant():
    conn = _conn()
    _seed_plan_entitlement(conn)
    resolved = features.resolve(conn, org_id="o1", at_ms=AT)
    assert resolved["video_export"]["enabled"] is True  # default_enabled=1
    assert resolved["video_export"]["explicit"] is False
    assert resolved["code_agent"]["enabled"] is True  # plan, non-explicit
    assert resolved["code_agent"]["sources"] == [
        {"source": "plan", "enabled": True, "ends_at_ms": None}]
    assert resolved["office_ppt"]["enabled"] is False
    # explicit admin grant disabling a plan-enabled key wins
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value={"enabled": False}, source_type="admin", source_id="",
                   granted_by="a", actor_id="a", at_ms=AT)
    resolved = features.resolve(conn, org_id="o1", at_ms=AT)
    assert resolved["code_agent"]["enabled"] is False
    assert resolved["code_agent"]["explicit"] is True
    assert resolved["code_agent"]["value"] == {"enabled": False}


def test_resolve_trial_enables_key():
    conn = _conn()
    conn.execute("INSERT INTO license_tiers VALUES('t1', 1, '[\"office_ppt\"]', '[]')")
    conn.execute("INSERT INTO mt_plans VALUES('trial-plan', 1, '[]', 't1')")
    conn.execute("INSERT INTO mt_trials VALUES('tr1', 'o1', 'trial-plan', 1, 'active', 0, ?)", (AT + 1000,))
    resolved = features.resolve(conn, org_id="o1", at_ms=AT)
    assert resolved["office_ppt"]["enabled"] is True
    assert resolved["office_ppt"]["sources"][0]["source"] == "trial"
    assert resolved["office_ppt"]["value"] == {}


def test_resolve_ignores_expired_and_future_grants():
    conn = _conn()
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="code_agent",
                   value=None, granted_by="a", actor_id="a", at_ms=AT, ends_at_ms=AT - 1)
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="office_ppt",
                   value=None, granted_by="a", actor_id="a", at_ms=AT + 10000)
    resolved = features.resolve(conn, org_id="o1", at_ms=AT)
    assert resolved["code_agent"]["enabled"] is False
    assert resolved["office_ppt"]["enabled"] is False
    assert resolved["code_agent"]["sources"] == []
    assert resolved["office_ppt"]["sources"] == []


def test_resolve_user_grant_only_applies_with_user_id():
    conn = _conn()
    features.grant(conn, subject_type="user", subject_id="u1", feature_key="office_ppt",
                   value=None, source_type="manual", source_id="",
                   granted_by="a", actor_id="a", at_ms=AT)
    assert features.resolve(conn, org_id="o1", at_ms=AT)["office_ppt"]["enabled"] is False
    resolved = features.resolve(conn, org_id="o1", user_id="u1", at_ms=AT)
    assert resolved["office_ppt"]["enabled"] is True
    assert resolved["office_ppt"]["explicit"] is True


def test_resolve_always_disabled_forced_off_with_semantics():
    conn = _conn()
    features.grant(conn, subject_type="org", subject_id="o1", feature_key="legacy_x",
                   value=None, granted_by="a", actor_id="a", at_ms=AT)
    entry = features.resolve(conn, org_id="o1", at_ms=AT)["legacy_x"]
    assert entry["enabled"] is False
    assert entry["always_disabled"] is True
    assert entry["semantics"] == "未启用"


def test_effective_sorted_by_key():
    conn = _conn()
    keys = [item["feature_key"] for item in features.effective(conn, org_id="o1", at_ms=AT)]
    assert keys == sorted(keys) == ["code_agent", "legacy_x", "office_ppt", "video_export"]


def test_check_returns_entry_and_unknown_key_404():
    conn = _conn()
    entry = features.check(conn, org_id="o1", user_id=None, feature_key="video_export", at_ms=AT)
    assert entry["feature_key"] == "video_export"
    assert entry["enabled"] is True
    _expect_error(
        lambda: features.check(conn, org_id="o1", user_id=None, feature_key="ghost", at_ms=AT),
        404, "FEATURE_NOT_FOUND")
