# Tests for app.billing.tier_gate (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import sqlite3

from app.billing import tier_gate
from app.errors import ApiError
from app.multitenant.util import now_ms


def _connection():
    connection = sqlite3.connect(":memory:")
    connection.row_factory = sqlite3.Row
    connection.executescript(
        """
        CREATE TABLE license_tiers(
            id TEXT PRIMARY KEY, name TEXT, sort_order INTEGER, rpm INTEGER,
            max_concurrency INTEGER, allowed_models_json TEXT,
            asset_visibility_json TEXT, channel_scope TEXT, wallet_mode TEXT,
            key_limit INTEGER);
        CREATE TABLE mt_plans(
            code TEXT PRIMARY KEY, tier_id TEXT, price_minor INTEGER,
            token_quota INTEGER, edg_quota INTEGER, max_devices INTEGER,
            device_limit_policy TEXT, monthly_stars INTEGER,
            monthly_reset_cards INTEGER, reset_card_period TEXT,
            reset_card_interval INTEGER, quota_period TEXT);
        CREATE TABLE mt_entitlements(
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, status TEXT,
            starts_at_ms INTEGER, ends_at_ms INTEGER, created_at_ms INTEGER);
        CREATE TABLE mt_trials(
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, status TEXT,
            starts_at_ms INTEGER, ends_at_ms INTEGER, created_at_ms INTEGER);
        CREATE TABLE gw_api_keys(
            id TEXT PRIMARY KEY, org_id TEXT, revoked_at_ms INTEGER);
        """
    )
    return connection


def _add_tier(connection, tier_id, **overrides):
    tier = {
        "id": tier_id, "name": "专业档", "sort_order": 2, "rpm": 60,
        "max_concurrency": 5, "allowed_models_json": '["model-a", "model-b"]',
        "asset_visibility_json": '["public", "private"]',
        "channel_scope": "shared", "wallet_mode": "platform", "key_limit": 3,
    }
    tier.update(overrides)
    connection.execute(
        """INSERT INTO license_tiers
        (id,name,sort_order,rpm,max_concurrency,allowed_models_json,
         asset_visibility_json,channel_scope,wallet_mode,key_limit)
        VALUES(?,?,?,?,?,?,?,?,?,?)""",
        (tier["id"], tier["name"], tier["sort_order"], tier["rpm"],
         tier["max_concurrency"], tier["allowed_models_json"],
         tier["asset_visibility_json"], tier["channel_scope"],
         tier["wallet_mode"], tier["key_limit"]),
    )


def _add_plan(connection, code, tier_id, **overrides):
    plan = {
        "code": code, "tier_id": tier_id, "price_minor": 3900,
        "token_quota": 3000000, "edg_quota": 0, "max_devices": 3,
        "device_limit_policy": "reject", "monthly_stars": 100,
        "monthly_reset_cards": 1, "reset_card_period": "month",
        "reset_card_interval": 1, "quota_period": "month",
    }
    plan.update(overrides)
    connection.execute(
        """INSERT INTO mt_plans
        (code,tier_id,price_minor,token_quota,edg_quota,max_devices,
         device_limit_policy,monthly_stars,monthly_reset_cards,
         reset_card_period,reset_card_interval,quota_period)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?)""",
        (plan["code"], plan["tier_id"], plan["price_minor"], plan["token_quota"],
         plan["edg_quota"], plan["max_devices"], plan["device_limit_policy"],
         plan["monthly_stars"], plan["monthly_reset_cards"],
         plan["reset_card_period"], plan["reset_card_interval"],
         plan["quota_period"]),
    )


def _add_entitlement(connection, entitlement_id, org_id, plan_code, now,
                     status="active", starts_offset=-60_000, ends_offset=3_600_000,
                     created_offset=-1_000):
    connection.execute(
        """INSERT INTO mt_entitlements
        (id,org_id,plan_code,status,starts_at_ms,ends_at_ms,created_at_ms)
        VALUES(?,?,?,?,?,?,?)""",
        (entitlement_id, org_id, plan_code, status,
         now + starts_offset,
         None if ends_offset is None else now + ends_offset,
         now + created_offset),
    )


def _add_trial(connection, trial_id, org_id, plan_code, now,
               status="active", starts_offset=-60_000, ends_offset=3_600_000):
    connection.execute(
        """INSERT INTO mt_trials
        (id,org_id,plan_code,status,starts_at_ms,ends_at_ms,created_at_ms)
        VALUES(?,?,?,?,?,?,?)""",
        (trial_id, org_id, plan_code, status,
         now + starts_offset, now + ends_offset, now - 1_000),
    )


def _tier(**overrides):
    tier = {
        "id": "pro", "name": "专业档", "order": 2, "rpm": 60,
        "max_concurrency": 5, "allowed_models": ["model-a", "model-b"],
        "asset_visibility": ["public", "private"], "channel_scope": "shared",
        "wallet_mode": "platform", "key_limit": 3,
    }
    tier.update(overrides)
    return tier


def test_tier_view_full_row():
    row = {
        "id": "pro", "name": "专业档", "sort_order": 2, "rpm": 60,
        "max_concurrency": 5, "allowed_models_json": '["model-a", "model-b"]',
        "asset_visibility_json": '["public"]', "channel_scope": "dedicated",
        "wallet_mode": "platform", "key_limit": 3,
    }
    assert tier_gate.tier_view(row) == {
        "id": "pro", "name": "专业档", "order": 2, "rpm": 60,
        "max_concurrency": 5, "allowed_models": ["model-a", "model-b"],
        "asset_visibility": ["public"], "channel_scope": "dedicated",
        "wallet_mode": "platform", "key_limit": 3,
    }


def test_tier_view_defaults_and_invalid_json():
    assert tier_gate.tier_view({}) == {
        "id": None, "name": None, "order": None, "rpm": 0,
        "max_concurrency": 0, "allowed_models": [],
        "asset_visibility": ["public"], "channel_scope": "none",
        "wallet_mode": "none", "key_limit": 0,
    }
    row = {
        "allowed_models_json": "not-json",
        "asset_visibility_json": '{"not": "a list"}',
    }
    view = tier_gate.tier_view(row)
    assert view["allowed_models"] == []
    assert view["asset_visibility"] == ["public"]
    row = {"allowed_models_json": "[1, true]", "asset_visibility_json": None}
    view = tier_gate.tier_view(row)
    assert view["allowed_models"] == ["1", "True"]
    assert view["asset_visibility"] == ["public"]


def test_resolve_org_tier_entitlement():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro")
    _add_tier(connection, tier_gate.FREE_TIER, name="免费档", rpm=0,
              allowed_models_json="[]", channel_scope="none", key_limit=0)
    _add_plan(connection, "pro-monthly", "pro")
    _add_entitlement(connection, "ent-1", "org-1", "pro-monthly", now)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["id"] == "pro"
    assert view["name"] == "专业档"
    assert view["source"] == "entitlement"
    assert view["plan_code"] == "pro-monthly"
    assert view["plan_price_minor"] == 3900
    assert view["plan_token_quota"] == 3000000
    assert view["entitlement_id"] == "ent-1"
    assert view["rpm"] == 60
    assert view["plan"] == {
        "code": "pro-monthly", "max_devices": 3,
        "device_limit_policy": "reject", "monthly_stars": 100,
        "monthly_reset_cards": 1, "reset_card_period": "month",
        "reset_card_interval": 1, "quota_period": "month",
    }


def test_resolve_org_tier_latest_entitlement_wins():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro", name="专业档", rpm=60)
    _add_tier(connection, "team", name="团队档", rpm=120)
    _add_plan(connection, "pro-monthly", "pro")
    _add_plan(connection, "team-monthly", "team")
    _add_entitlement(connection, "ent-old", "org-1", "pro-monthly", now,
                     created_offset=-60_000)
    _add_entitlement(connection, "ent-new", "org-1", "team-monthly", now,
                     created_offset=-1_000)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["id"] == "team"
    assert view["rpm"] == 120
    assert view["entitlement_id"] == "ent-new"


def test_resolve_org_tier_trial_caps_rpm_at_30():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro", rpm=100)
    _add_tier(connection, tier_gate.FREE_TIER, name="免费档", rpm=0,
              allowed_models_json="[]", channel_scope="none", key_limit=0)
    _add_plan(connection, "pro-monthly", "pro")
    _add_trial(connection, "trial-1", "org-1", "pro-monthly", now)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["source"] == "trial"
    assert view["rpm"] == 30
    assert view["entitlement_id"] == "trial-1"


def test_resolve_org_tier_trial_rpm_zero_not_capped_up():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro", rpm=0)
    _add_plan(connection, "pro-monthly", "pro")
    _add_trial(connection, "trial-1", "org-1", "pro-monthly", now)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["source"] == "trial"
    assert view["rpm"] == 0


def test_resolve_org_tier_expired_entitlement_falls_back_to_default():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro", rpm=60)
    _add_tier(connection, tier_gate.FREE_TIER, name="免费档", rpm=0,
              allowed_models_json="[]", channel_scope="none", key_limit=0)
    _add_plan(connection, "pro-monthly", "pro")
    _add_entitlement(connection, "ent-1", "org-1", "pro-monthly", now,
                     ends_offset=-1_000)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["source"] == "default"
    assert view["id"] == tier_gate.FREE_TIER


def test_resolve_org_tier_default_free_tier():
    connection = _connection()
    _add_tier(connection, tier_gate.FREE_TIER, name="免费档", rpm=0,
              allowed_models_json="[]", channel_scope="none", key_limit=0)
    view = tier_gate.resolve_org_tier(connection, "org-unknown")
    assert view["source"] == "default"
    assert view["id"] == tier_gate.FREE_TIER
    assert view["plan_code"] is None
    assert view["entitlement_id"] is None


def test_resolve_org_tier_missing_free_tier_raises_503():
    connection = _connection()
    try:
        tier_gate.resolve_org_tier(connection, "org-1")
    except ApiError as err:
        assert err.status_code == 503
        assert err.code == "TIER_NOT_CONFIGURED"
    else:
        assert False, "expected ApiError when no tier is configured"


def test_resolve_org_tier_plan_defaults():
    connection = _connection()
    now = now_ms()
    _add_tier(connection, "pro")
    _add_plan(connection, "pro-monthly", "pro", max_devices=None,
              device_limit_policy=None, monthly_stars=None,
              monthly_reset_cards=None, reset_card_period=None,
              reset_card_interval=None, quota_period=None)
    _add_entitlement(connection, "ent-1", "org-1", "pro-monthly", now)
    view = tier_gate.resolve_org_tier(connection, "org-1")
    assert view["plan"]["max_devices"] == 1
    assert view["plan"]["device_limit_policy"] == "reject"
    assert view["plan"]["monthly_stars"] == 0
    assert view["plan"]["monthly_reset_cards"] == 0
    assert view["plan"]["reset_card_period"] == "month"
    assert view["plan"]["reset_card_interval"] == 1
    assert view["plan"]["quota_period"] == "month"


def test_assert_gateway_allowed_passes():
    tier_gate.assert_gateway_allowed(_tier())


def test_assert_gateway_allowed_scope_none_raises():
    try:
        tier_gate.assert_gateway_allowed(_tier(channel_scope="none"))
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_GATEWAY_NOT_ALLOWED"
    else:
        assert False, "expected ApiError for channel_scope none"


def test_assert_gateway_allowed_zero_rpm_raises():
    try:
        tier_gate.assert_gateway_allowed(_tier(rpm=0))
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_GATEWAY_NOT_ALLOWED"
    else:
        assert False, "expected ApiError for rpm 0"


def test_assert_model_allowed():
    tier_gate.assert_model_allowed(_tier(), "model-a")
    tier_gate.assert_model_allowed(_tier(allowed_models=["*"]), "anything")
    try:
        tier_gate.assert_model_allowed(_tier(), "model-z")
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_MODEL_NOT_ALLOWED"
        assert "model-z" in err.message
    else:
        assert False, "expected ApiError for disallowed model"


def test_assert_model_allowed_empty_list_raises():
    try:
        tier_gate.assert_model_allowed(_tier(allowed_models=[]), "model-a")
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_MODEL_NOT_ALLOWED"
    else:
        assert False, "expected ApiError when no models are allowed"


def test_assert_models_subset():
    tier_gate.assert_models_subset(_tier(), ["model-a", "model-b"])
    tier_gate.assert_models_subset(_tier(), [])
    tier_gate.assert_models_subset(_tier(allowed_models=["*"]), ["model-z"])
    try:
        tier_gate.assert_models_subset(_tier(), ["model-a", "model-z"])
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_MODEL_NOT_ALLOWED"
        assert "model-z" in err.message
        assert err.message.startswith("专业档档不允许模型：model-z")
    else:
        assert False, "expected ApiError for denied model in subset"


def test_assert_models_subset_empty_allowed_raises():
    try:
        tier_gate.assert_models_subset(_tier(allowed_models=[]), ["model-a"])
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_MODEL_NOT_ALLOWED"
    else:
        assert False, "expected ApiError when no models are allowed"


def test_effective_rpm():
    tier = _tier(rpm=60)
    assert tier_gate.effective_rpm(tier, 0) == 60
    assert tier_gate.effective_rpm(tier, -5) == 60
    assert tier_gate.effective_rpm(tier, 60) == 60
    assert tier_gate.effective_rpm(tier, 30) == 30
    try:
        tier_gate.effective_rpm(tier, 61)
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_RPM_EXCEEDED"
    else:
        assert False, "expected ApiError for requested rpm over limit"


def test_effective_rpm_zero_limit_raises():
    try:
        tier_gate.effective_rpm(_tier(rpm=0), 10)
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_GATEWAY_NOT_ALLOWED"
    else:
        assert False, "expected ApiError for rpm limit 0"


def test_assert_key_limit():
    connection = _connection()
    connection.execute("INSERT INTO gw_api_keys(id,org_id,revoked_at_ms) VALUES('k1','org-1',NULL)")
    connection.execute("INSERT INTO gw_api_keys(id,org_id,revoked_at_ms) VALUES('k2','org-1',NULL)")
    connection.execute("INSERT INTO gw_api_keys(id,org_id,revoked_at_ms) VALUES('k3','org-1',1000)")
    tier_gate.assert_key_limit(connection, _tier(key_limit=3), "org-1")
    try:
        tier_gate.assert_key_limit(connection, _tier(key_limit=2), "org-1")
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_KEY_LIMIT"
        assert "2" in err.message
    else:
        assert False, "expected ApiError at key limit"


def test_assert_key_limit_zero_limit_raises_with_no_keys():
    connection = _connection()
    try:
        tier_gate.assert_key_limit(connection, _tier(key_limit=0), "org-1")
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_KEY_LIMIT"
    else:
        assert False, "expected ApiError for key_limit 0 even with 0 keys"


def test_assert_key_limit_negative_limit_skips_check():
    connection = _connection()
    for key_id in ("k1", "k2", "k3"):
        connection.execute(
            "INSERT INTO gw_api_keys(id,org_id,revoked_at_ms) VALUES(?,?,NULL)",
            (key_id, "org-1"),
        )
    tier_gate.assert_key_limit(connection, _tier(key_limit=-1), "org-1")


def test_channel_allowed():
    assert tier_gate.channel_allowed(_tier(channel_scope="dedicated"), "org-1", {"org_id": "org-1"}) is True
    assert tier_gate.channel_allowed(_tier(channel_scope="dedicated"), "org-1", {"org_id": "org-2"}) is False
    assert tier_gate.channel_allowed(_tier(channel_scope="shared"), "org-1", {"org_id": "org-1"}) is True
    assert tier_gate.channel_allowed(_tier(channel_scope="shared"), "org-1", {"org_id": None}) is True
    assert tier_gate.channel_allowed(_tier(channel_scope="shared"), "org-1", None) is True
    assert tier_gate.channel_allowed(_tier(channel_scope="shared"), "org-1", {"org_id": "org-2"}) is False
    assert tier_gate.channel_allowed(_tier(channel_scope="none"), "org-1", {"org_id": "org-1"}) is False


def test_channel_scope_error():
    err = tier_gate.channel_scope_error(_tier(channel_scope="dedicated"))
    assert err.status_code == 403
    assert err.code == "TIER_CHANNEL_REQUIRED"
    err = tier_gate.channel_scope_error(_tier(channel_scope="shared"))
    assert err.status_code == 403
    assert err.code == "TIER_CHANNEL_FORBIDDEN"
    err = tier_gate.channel_scope_error(_tier(channel_scope="none"))
    assert err.code == "TIER_CHANNEL_FORBIDDEN"


def test_assert_asset_visibility():
    tier_gate.assert_asset_visibility(_tier(), "public")
    tier_gate.assert_asset_visibility(_tier(), "private")
    try:
        tier_gate.assert_asset_visibility(_tier(), "internal")
    except ApiError as err:
        assert err.status_code == 403
        assert err.code == "TIER_ASSET_VISIBILITY"
    else:
        assert False, "expected ApiError for disallowed visibility"


def test_assert_asset_visibility_missing_key_defaults_to_public():
    tier = _tier()
    del tier["asset_visibility"]
    tier_gate.assert_asset_visibility(tier, "public")
    try:
        tier_gate.assert_asset_visibility(tier, "private")
    except ApiError as err:
        assert err.code == "TIER_ASSET_VISIBILITY"
    else:
        assert False, "expected ApiError when asset_visibility defaults to public only"
    tier_gate.assert_asset_visibility(_tier(asset_visibility=[]), "public")


def test_acquire_release_concurrency():
    key_id = "conc-test-basic"
    tier_gate.acquire_concurrency(key_id, 2)
    tier_gate.acquire_concurrency(key_id, 2)
    try:
        tier_gate.acquire_concurrency(key_id, 2)
    except ApiError as err:
        assert err.status_code == 429
        assert err.code == "TIER_CONCURRENCY_LIMITED"
    else:
        assert False, "expected ApiError at concurrency limit"
    tier_gate.release_concurrency(key_id)
    tier_gate.acquire_concurrency(key_id, 2)
    tier_gate.release_concurrency(key_id)
    tier_gate.release_concurrency(key_id)
    assert key_id not in tier_gate._ACTIVE


def test_acquire_concurrency_zero_limit_raises():
    try:
        tier_gate.acquire_concurrency("conc-test-zero", 0)
    except ApiError as err:
        assert err.status_code == 429
        assert err.code == "TIER_CONCURRENCY_LIMITED"
    else:
        assert False, "expected ApiError for limit 0"


def test_release_concurrency_unknown_key_is_noop():
    tier_gate.release_concurrency("conc-test-never-acquired")
    assert "conc-test-never-acquired" not in tier_gate._ACTIVE
