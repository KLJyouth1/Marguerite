# Tests for app.billing.migrate (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""002_billing 结构升级步骤测试：只覆盖能用标准库 sqlite3 内存库驱动的
纯函数 / 确定性 helper。需要真实 Database、全量迁移或 MySQL/PostgreSQL
连接的函数不在此测（见文件末尾注释的“测不了”清单）。
全部断言均取自 /tmp/billing_fetch/migrate.py（桥头 65fcadec）读到的代码。
"""
from __future__ import annotations

import json
import sqlite3
from datetime import datetime, timedelta, timezone

from app import sqlcompat
from app.billing import migrate
from app.multitenant.util import now_ms

AT = 1780272000000  # 2026-06-01 00:00 UTC（固定时刻）
CST = timezone(timedelta(hours=8))


def _connect():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    return conn


def _month_start_ms(at_ms):
    current = datetime.fromtimestamp(at_ms / 1000, CST)
    start = current.replace(day=1, hour=0, minute=0, second=0, microsecond=0)
    return int(start.timestamp() * 1000)


PLANS_DDL = """
CREATE TABLE mt_plans (
    code TEXT PRIMARY KEY, version INTEGER, name TEXT, price_minor INTEGER,
    currency TEXT, token_quota INTEGER, edg_quota INTEGER, quota_period TEXT,
    token_soft_limit INTEGER, token_hard_limit INTEGER,
    edg_soft_limit INTEGER, edg_hard_limit INTEGER,
    token_overage_policy TEXT, edg_overage_policy TEXT, active INTEGER,
    features_json TEXT, tier_id TEXT, updated_at_ms INTEGER)
"""

CATALOG_DDL = """
CREATE TABLE mt_feature_catalog (
    key TEXT PRIMARY KEY, name TEXT, category TEXT, description TEXT,
    default_enabled INTEGER, always_disabled INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER)
"""

LEGACY_ORDERS_DDL = """
CREATE TABLE mt_orders (
    id TEXT PRIMARY KEY, org_id TEXT, user_id TEXT, idempotency_key TEXT,
    plan_code TEXT, plan_version INTEGER, plan_snapshot_json TEXT,
    campaign_snapshot_json TEXT, amount_minor INTEGER CHECK (amount_minor >= 0),
    currency TEXT, provider TEXT,
    status TEXT CHECK (status IN ('created','pending','paid','failed','refunded')),
    callback_base_url TEXT, notify_url TEXT,
    created_at_ms INTEGER, updated_at_ms INTEGER)
"""


def _insert_plan(conn, code, *, price_minor=0, token_quota=0, edg_quota=0,
                 name=None, tier_id=None, features_json="[]"):
    conn.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,features_json,tier_id,updated_at_ms)
        VALUES(?,1,?,?, 'CNY',?,?,'month',?,?,?,?, 'reject','reject',1,?,?,?)""",
        (code, name or code, price_minor, token_quota, edg_quota,
         token_quota, token_quota, edg_quota, edg_quota, features_json, tier_id, AT),
    )


# ---------------------------------------------------------------------------
# 小 helper：_value / _column_names / _table_names / _child_rows / _foreign_keys_on
# ---------------------------------------------------------------------------

def test_value_reads_tuple_by_index_and_row_by_key():
    assert migrate._value(("abc", "def"), "name") == "abc"
    assert migrate._value({"name": "xyz"}, "name") == "xyz"
    conn = _connect()
    conn.execute("CREATE TABLE t (name TEXT)")
    conn.execute("INSERT INTO t VALUES('row-name')")
    row = conn.execute("SELECT name FROM t").fetchone()
    assert migrate._value(row, "name") == "row-name"


def test_column_names_and_table_names():
    conn = _connect()
    conn.execute(LEGACY_ORDERS_DDL)
    assert "status" in migrate._column_names(conn)
    assert "payable_minor" not in migrate._column_names(conn)
    assert "mt_orders" in migrate._table_names(conn)
    assert "mt_plans" not in migrate._table_names(conn)
    assert "mt_orders" in sqlcompat.table_names(conn)


def test_child_rows_and_foreign_keys_flag():
    conn = _connect()
    assert migrate._child_rows(conn) == 0
    assert migrate._foreign_keys_on(conn) is False
    conn.execute("CREATE TABLE mt_entitlements (id TEXT PRIMARY KEY)")
    conn.execute("INSERT INTO mt_entitlements VALUES('e1'),('e2')")
    conn.execute("CREATE TABLE mt_payment_events (id TEXT PRIMARY KEY)")
    conn.execute("INSERT INTO mt_payment_events VALUES('p1')")
    assert migrate._child_rows(conn) == 3
    conn.commit()  # PRAGMA foreign_keys 在事务内是空操作，须先提交
    conn.execute("PRAGMA foreign_keys=ON")
    assert migrate._foreign_keys_on(conn) is True


def test_table_columns_sqlite_and_unknown_dialect_returns_empty():
    conn = _connect()
    conn.execute(PLANS_DDL)
    assert migrate._table_columns(conn, "mt_plans", "sqlite") == {
        "code", "version", "name", "price_minor", "currency", "token_quota",
        "edg_quota", "quota_period", "token_soft_limit", "token_hard_limit",
        "edg_soft_limit", "edg_hard_limit", "token_overage_policy",
        "edg_overage_policy", "active", "features_json", "tier_id", "updated_at_ms",
    }
    assert migrate._table_columns(conn, "no_such_table", "sqlite") == set()
    # MySQL/PostgreSQL 内省查 information_schema，sqlite 连接上必然失败 → 空集，不抛错。
    assert migrate._table_columns(conn, "mt_plans", "mysql") == set()
    assert migrate._table_columns(conn, "mt_plans", "postgres") == set()


# ---------------------------------------------------------------------------
# _rebuild_orders / _add_plan_features / prepare_billing（sqlite 路径）
# ---------------------------------------------------------------------------

def test_rebuild_orders_upgrades_legacy_table_and_backfills_payable():
    conn = _connect()
    conn.execute(LEGACY_ORDERS_DDL)
    conn.execute(
        """INSERT INTO mt_orders
        (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
         campaign_snapshot_json,amount_minor,currency,provider,status,
         callback_base_url,notify_url,created_at_ms,updated_at_ms)
        VALUES('o-1','org1','u1','k1','pro',1,'{}','{}',5000,'CNY','sandbox','paid',
        'https://example.invalid','https://example.invalid/cb',?,?)""",
        (AT, AT),
    )
    migrate._rebuild_orders(conn)
    row = conn.execute("SELECT * FROM mt_orders WHERE id='o-1'").fetchone()
    assert row["payable_minor"] == 5000  # 新表默认 0，迁移后回填为 amount_minor
    assert row["status"] == "paid"
    assert "cancelled_at_ms" in migrate._column_names(conn)
    # 新 CHECK 允许 cancelled / anomaly，旧 CHECK 不允许。
    conn.execute(
        "INSERT INTO mt_orders(id,org_id,user_id,idempotency_key,plan_code,plan_version,"
        "plan_snapshot_json,campaign_snapshot_json,amount_minor,currency,provider,status,"
        "callback_base_url,notify_url,created_at_ms,updated_at_ms)"
        " VALUES('o-2','org1','u1','k2','pro',1,'{}','{}',0,'CNY','sandbox','cancelled',"
        "'https://example.invalid','https://example.invalid/cb',?,?)",
        (AT, AT),
    )
    assert conn.execute(
        "SELECT COUNT(*) AS n FROM mt_orders WHERE status='cancelled'"
    ).fetchone()["n"] == 1
    indexes = {row["name"] for row in conn.execute(
        "SELECT name FROM sqlite_master WHERE type='index' AND tbl_name='mt_orders'").fetchall()}
    assert {"idx_mt_orders_org", "idx_mt_orders_provider", "idx_mt_orders_status"} <= indexes


def test_rebuild_orders_is_noop_when_table_missing_or_already_new():
    conn = _connect()
    migrate._rebuild_orders(conn)  # 无 mt_orders 表：静默返回
    assert "mt_orders" not in migrate._table_names(conn)
    conn.execute(migrate.ORDERS_DDL)
    conn.execute(
        "INSERT INTO mt_orders(id,org_id,user_id,idempotency_key,plan_code,plan_version,"
        "plan_snapshot_json,campaign_snapshot_json,amount_minor,currency,provider,status,"
        "callback_base_url,notify_url,created_at_ms,updated_at_ms)"
        " VALUES('o-1','org1','u1','k1','pro',1,'{}','{}',100,'CNY','sandbox','created',"
        "'https://example.invalid','https://example.invalid/cb',?,?)",
        (AT, AT),
    )
    migrate._rebuild_orders(conn)  # 已含 payable_minor 与 'cancelled'：直接返回
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_orders").fetchone()["n"] == 1


def test_rebuild_orders_refuses_with_child_rows_and_foreign_keys_on():
    conn = _connect()
    conn.execute("PRAGMA foreign_keys=ON")  # 须在事务开始前开启，否则是空操作
    conn.execute(LEGACY_ORDERS_DDL)
    conn.execute("CREATE TABLE mt_entitlements (id TEXT PRIMARY KEY)")
    conn.execute("INSERT INTO mt_entitlements VALUES('e1')")
    try:
        migrate._rebuild_orders(conn)
    except RuntimeError as err:
        assert "mt_orders" in str(err) and "外键" in str(err)
    else:
        assert False, "子表有数据且外键开启时应报 RuntimeError"


def test_add_plan_features_adds_column_once():
    conn = _connect()
    conn.execute(
        "CREATE TABLE mt_plans (code TEXT PRIMARY KEY, version INTEGER, name TEXT)"
    )
    migrate._add_plan_features(conn)
    assert "features_json" in migrate._table_columns(conn, "mt_plans", "sqlite")
    migrate._add_plan_features(conn)  # 已存在：不再 ALTER
    assert "features_json" in migrate._table_columns(conn, "mt_plans", "sqlite")


def test_prepare_billing_sqlite_rebuilds_orders_and_adds_plan_features():
    conn = _connect()
    conn.execute(LEGACY_ORDERS_DDL)
    conn.execute(
        "CREATE TABLE mt_plans (code TEXT PRIMARY KEY, version INTEGER, name TEXT)"
    )
    migrate.prepare_billing(conn)
    assert "payable_minor" in migrate._column_names(conn)
    assert "features_json" in {
        row[1] for row in conn.execute("PRAGMA table_info(mt_plans)").fetchall()
    }


# ---------------------------------------------------------------------------
# _seed_feature_catalog / prepare_feature_source / prepare_tier_ladder
# ---------------------------------------------------------------------------

def test_seed_feature_catalog_inserts_ten_keys_and_disables_support_commercial():
    conn = _connect()
    conn.execute(CATALOG_DDL)
    migrate._seed_feature_catalog(conn, AT)
    rows = conn.execute("SELECT key,default_enabled,always_disabled FROM mt_feature_catalog").fetchall()
    assert len(rows) == 10
    assert len({row["key"] for row in rows}) == 10
    by_key = {row["key"]: row for row in rows}
    assert by_key["workbench.chat"]["default_enabled"] == 1
    assert by_key["workbench.tools.shell"]["default_enabled"] == 0
    assert by_key["support.commercial"]["always_disabled"] == 1
    migrate._seed_feature_catalog(conn, AT)  # 幂等：ON CONFLICT DO NOTHING
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_feature_catalog").fetchone()["n"] == 10


def test_prepare_feature_source_returns_silently_without_tables():
    conn = _connect()
    migrate.prepare_feature_source(conn)
    assert migrate._table_names(conn) == set()


def test_prepare_feature_source_returns_when_catalog_empty():
    conn = _connect()
    conn.execute(CATALOG_DDL)
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, feature_keys_json TEXT)")
    conn.execute("CREATE TABLE mt_plans (code TEXT PRIMARY KEY, tier_id TEXT, features_json TEXT)")
    conn.execute("INSERT INTO license_tiers VALUES('professional','[\"workbench.chat\"]')")
    conn.execute("INSERT INTO mt_plans VALUES('cloud_pro','professional','[\"workbench.chat\"]')")
    migrate.prepare_feature_source(conn)
    row = conn.execute("SELECT feature_keys_json FROM license_tiers WHERE id='professional'").fetchone()
    assert json.loads(row["feature_keys_json"]) == ["workbench.chat"]


def test_prepare_feature_source_merges_plan_keys_and_drops_unregistered():
    conn = _connect()
    conn.execute(CATALOG_DDL)
    migrate._seed_feature_catalog(conn, AT)
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, feature_keys_json TEXT)")
    conn.execute("CREATE TABLE mt_plans (code TEXT PRIMARY KEY, tier_id TEXT, features_json TEXT)")
    conn.execute(
        "INSERT INTO license_tiers VALUES('professional','[\"workbench.chat\",\"ghost.key\"]')"
    )
    conn.execute(
        "INSERT INTO mt_plans VALUES('cloud_pro','professional',"
        "'[\"workbench.tools.shell\",\"workbench.chat\",\"ghost.key\"]')"
    )
    migrate.prepare_feature_source(conn)
    # 档位原值顺序在前，旧计划键追加在后；未登记的 ghost.key 两边都被滤掉。
    tier_keys = json.loads(conn.execute(
        "SELECT feature_keys_json FROM license_tiers WHERE id='professional'").fetchone()["feature_keys_json"])
    plan_keys = json.loads(conn.execute(
        "SELECT features_json FROM mt_plans WHERE code='cloud_pro'").fetchone()["features_json"])
    assert tier_keys == ["workbench.chat", "workbench.tools.shell"]
    assert plan_keys == ["workbench.chat", "workbench.tools.shell"]


def test_prepare_tier_ladder_adds_columns_and_writes_ladder():
    conn = _connect()
    conn.execute(
        "CREATE TABLE mt_feature_catalog (key TEXT PRIMARY KEY, name TEXT, category TEXT,"
        " description TEXT, default_enabled INTEGER, created_at_ms INTEGER)"
    )
    conn.execute(
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,created_at_ms)"
        " VALUES('support.commercial','商业支持（未启用）','support','保留键',0,?)",
        (AT,),
    )
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, feature_keys_json TEXT)")
    for tier_id in migrate.TIER_LADDER:
        conn.execute("INSERT INTO license_tiers VALUES(?,'[]')", (tier_id,))
    migrate.prepare_tier_ladder(conn)
    assert "always_disabled" in {
        row[1] for row in conn.execute("PRAGMA table_info(mt_feature_catalog)").fetchall()
    }
    assert conn.execute(
        "SELECT always_disabled FROM mt_feature_catalog WHERE key='support.commercial'"
    ).fetchone()["always_disabled"] == 1
    assert "feature_denied_json" in {
        row[1] for row in conn.execute("PRAGMA table_info(license_tiers)").fetchall()
    }
    for tier_id, (keys, denied) in migrate.TIER_LADDER.items():
        row = conn.execute(
            "SELECT feature_keys_json,feature_denied_json FROM license_tiers WHERE id=?",
            (tier_id,),
        ).fetchone()
        assert json.loads(row["feature_keys_json"]) == list(keys)
        assert json.loads(row["feature_denied_json"]) == list(denied)
    migrate.prepare_tier_ladder(conn)  # 幂等重跑
    assert conn.execute(
        "SELECT always_disabled FROM mt_feature_catalog WHERE key='support.commercial'"
    ).fetchone()["always_disabled"] == 1


def test_prepare_tier_ladder_without_license_tiers_only_fixes_catalog():
    conn = _connect()
    conn.execute(
        "CREATE TABLE mt_feature_catalog (key TEXT PRIMARY KEY, name TEXT, category TEXT,"
        " description TEXT, default_enabled INTEGER, created_at_ms INTEGER)"
    )
    conn.execute(
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,created_at_ms)"
        " VALUES('support.commercial','商业支持','support','保留键',0,?)",
        (AT,),
    )
    migrate.prepare_tier_ladder(conn)  # 无 license_tiers 表：只修目录列，不抛错
    assert conn.execute(
        "SELECT always_disabled FROM mt_feature_catalog WHERE key='support.commercial'"
    ).fetchone()["always_disabled"] == 1


# ---------------------------------------------------------------------------
# prepare_subscription_catalog（008）/ reconcile_subscription_quotas（009）
# / clarify_organization_workspace（010）
# ---------------------------------------------------------------------------

def test_prepare_subscription_catalog_fixes_legacy_demo_values():
    conn = _connect()
    conn.execute(PLANS_DDL)
    _insert_plan(conn, "cloud_starter", price_minor=1000, token_quota=10,
                 edg_quota=100, name="旧演示")
    migrate.prepare_subscription_catalog(conn)
    row = conn.execute("SELECT * FROM mt_plans WHERE code='cloud_starter'").fetchone()
    assert row["price_minor"] == 3900
    assert row["token_quota"] == 3000000
    assert row["edg_quota"] == 30000000
    assert row["name"] == "Creator（个人商用）"
    assert row["token_soft_limit"] == int(3000000 * migrate.SOFT_LIMIT_RATIO)
    assert row["token_hard_limit"] == 3000000


def test_prepare_subscription_catalog_leaves_non_legacy_plans_alone():
    conn = _connect()
    conn.execute(PLANS_DDL)
    _insert_plan(conn, "cloud_starter", price_minor=3900, token_quota=3000000,
                 edg_quota=30000000, name="运营改过")
    migrate.prepare_subscription_catalog(conn)
    row = conn.execute("SELECT * FROM mt_plans WHERE code='cloud_starter'").fetchone()
    assert row["name"] == "运营改过"
    assert row["token_quota"] == 3000000


def test_prepare_subscription_catalog_seeds_trial_plan_idempotently():
    conn = _connect()
    conn.execute(PLANS_DDL)
    # 试用档播种在 license_tiers 分支之后：无 license_tiers 表时函数提前 return，
    # 试用行不会被种下（真实行为，见 prepare_subscription_catalog 末段）。
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, features_json TEXT,"
                 " feature_keys_json TEXT, allowed_models_json TEXT, price_cents INTEGER, note TEXT)")
    migrate.prepare_subscription_catalog(conn)
    row = conn.execute("SELECT * FROM mt_plans WHERE code='trial'").fetchone()
    assert row is not None
    assert row["token_quota"] == 300000
    assert row["quota_period"] == "month"
    assert row["features_json"] == '["workbench.chat"]'
    conn.execute("UPDATE mt_plans SET name='运营改过' WHERE code='trial'")
    migrate.prepare_subscription_catalog(conn)  # ON CONFLICT DO NOTHING：不覆盖
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_plans WHERE code='trial'").fetchone()["n"] == 1
    assert conn.execute("SELECT name FROM mt_plans WHERE code='trial'").fetchone()["name"] == "运营改过"


def test_prepare_subscription_catalog_returns_without_mt_plans():
    conn = _connect()
    # 注意：空库上 sqlite_master 查不到任何表时，函数会落入 information_schema
    # 分支并在 sqlite 上报 OperationalError；这里先放一张无关表，让 sqlite
    # 分支正常走通、无 mt_plans 时静默返回。
    conn.execute("CREATE TABLE mt_orgs (id TEXT PRIMARY KEY)")
    migrate.prepare_subscription_catalog(conn)
    assert migrate._table_names(conn) == {"mt_orgs"}


def test_prepare_subscription_catalog_syncs_tier_display_and_price():
    conn = _connect()
    conn.execute(PLANS_DDL)
    conn.execute(
        "CREATE TABLE license_tiers (id TEXT PRIMARY KEY, features_json TEXT,"
        " feature_keys_json TEXT, allowed_models_json TEXT, price_cents INTEGER, note TEXT)"
    )
    conn.execute(
        "INSERT INTO license_tiers VALUES('personal_commercial','[\"旧文案\"]',"
        "'[\"workbench.chat\",\"support.commercial\"]','[\"marguerite-chat-lite\"]',1000,'x')"
    )
    conn.execute(
        "INSERT INTO license_tiers VALUES('professional','[\"旧文案\"]','[]',"
        "'[\"marguerite-chat-pro\"]',5900,'y')"
    )
    _insert_plan(conn, "cloud_starter", price_minor=1000, token_quota=10,
                 edg_quota=100, tier_id="personal_commercial")
    migrate.prepare_subscription_catalog(conn)
    tier = conn.execute("SELECT * FROM license_tiers WHERE id='personal_commercial'").fetchone()
    assert json.loads(tier["features_json"]) == migrate.SUBSCRIPTION_TIER_DISPLAY["personal_commercial"]
    assert "support.commercial" not in json.loads(tier["feature_keys_json"])
    assert json.loads(tier["allowed_models_json"]) == ["marguerite-m-lite"]
    assert tier["price_cents"] == 3900  # 计划价已落库，档位展示价跟随
    pro = conn.execute("SELECT allowed_models_json FROM license_tiers WHERE id='professional'").fetchone()
    assert json.loads(pro["allowed_models_json"]) == ["marguerite-m-lite"]


def _seed_reconcile(conn, *, grant_token=10, grant_edg=100):
    at = now_ms()
    start = _month_start_ms(at)
    conn.execute(PLANS_DDL)
    _insert_plan(conn, "cloud_starter", price_minor=3900, token_quota=3000000,
                 edg_quota=30000000, name="Creator（个人商用）")
    conn.execute(
        """CREATE TABLE mt_entitlements (
            id TEXT PRIMARY KEY, org_id TEXT, plan_code TEXT, plan_version INTEGER,
            source_order_id TEXT, status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER,
            created_at_ms INTEGER)"""
    )
    conn.execute(
        """CREATE TABLE mt_quota_balances (
            org_id TEXT, unit TEXT, period_start_ms INTEGER, period_end_ms INTEGER,
            granted INTEGER, consumed INTEGER, soft_limit INTEGER, hard_limit INTEGER,
            overage_policy TEXT, updated_at_ms INTEGER,
            PRIMARY KEY (org_id, unit, period_start_ms))"""
    )
    conn.execute(
        """CREATE TABLE mt_quota_ledger (
            id TEXT PRIMARY KEY, org_id TEXT, unit TEXT, period_start_ms INTEGER,
            reason TEXT, source_type TEXT, source_id TEXT, granted_delta INTEGER,
            consumed_delta INTEGER, delta INTEGER, created_at_ms INTEGER)"""
    )
    conn.execute(
        "INSERT INTO mt_entitlements VALUES('ent-1','o1','cloud_starter',1,'ord-1','active',?,NULL,?)",
        (at - 1000, at),
    )
    for unit, granted in (("token", grant_token), ("edg_cache", grant_edg)):
        conn.execute(
            "INSERT INTO mt_quota_balances VALUES('o1',?,?,NULL,?,?,?,?, 'reject',?)",
            (unit, start, granted, granted, granted, granted, at),
        )
        conn.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,reason,source_type,source_id,
             granted_delta,consumed_delta,delta,created_at_ms)
            VALUES(?,?,?,?, 'grant','period',?,?,0,?,?)""",
            ("led-" + unit, "o1", unit, start, "ord-1:%d" % start, granted, granted, at),
        )
    return at, start


def test_reconcile_subscription_quotas_tops_up_legacy_period_grants():
    conn = _connect()
    at, start = _seed_reconcile(conn)
    migrate.reconcile_subscription_quotas(conn)
    token = conn.execute(
        "SELECT granted,soft_limit,hard_limit FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()
    assert token["granted"] == 3000000
    assert token["soft_limit"] == 3000000
    assert token["hard_limit"] == 3000000
    edg = conn.execute(
        "SELECT granted FROM mt_quota_balances WHERE org_id='o1' AND unit='edg_cache'"
    ).fetchone()
    assert edg["granted"] == 30000000
    adjustments = conn.execute(
        "SELECT source_id,granted_delta FROM mt_quota_ledger WHERE reason='adjustment'"
    ).fetchall()
    assert {row["source_id"] for row in adjustments} == {
        "009:ord-1:%d:token" % start, "009:ord-1:%d:edg_cache" % start,
    }
    assert {row["granted_delta"] for row in adjustments} == {3000000 - 10, 30000000 - 100}
    migrate.reconcile_subscription_quotas(conn)  # 固定 source_id 查重：重跑不重复加
    assert conn.execute(
        "SELECT COUNT(*) AS n FROM mt_quota_ledger WHERE reason='adjustment'"
    ).fetchone()["n"] == 2
    assert conn.execute(
        "SELECT granted FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()["granted"] == 3000000


def test_reconcile_subscription_quotas_skips_non_legacy_grant():
    conn = _connect()
    _seed_reconcile(conn, grant_token=999, grant_edg=100)
    migrate.reconcile_subscription_quotas(conn)
    # token 的历史发放 999 不是旧演示值 10：跳过，不补差；edg 仍是旧值 100，会补差。
    assert conn.execute(
        "SELECT COUNT(*) AS n FROM mt_quota_ledger WHERE reason='adjustment' AND unit='token'"
    ).fetchone()["n"] == 0
    assert conn.execute(
        "SELECT granted FROM mt_quota_balances WHERE org_id='o1' AND unit='token'"
    ).fetchone()["granted"] == 999


def test_reconcile_subscription_quotas_returns_without_required_tables():
    conn = _connect()
    # 同 prepare_subscription_catalog：空库会落入 information_schema 分支而报错，
    # 先放一张无关表，让 sqlite 分支走通、缺必需表时静默返回。
    conn.execute("CREATE TABLE mt_orgs (id TEXT PRIMARY KEY)")
    migrate.reconcile_subscription_quotas(conn)
    assert migrate._table_names(conn) == {"mt_orgs"}


def test_clarify_organization_workspace_renames_capability():
    conn = _connect()
    conn.execute(CATALOG_DDL)
    conn.execute(
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,created_at_ms)"
        " VALUES('organization.workspace','组织工作区','organization','团队能力',0,?)",
        (AT,),
    )
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, note TEXT)")
    conn.execute(
        "INSERT INTO license_tiers VALUES('small_organization','团队候补；成员邀请与组织工作区尚未提供，暂不开放')"
    )
    conn.execute("INSERT INTO license_tiers VALUES('enterprise','企业；成员邀请与组织工作区尚未提供')")
    migrate.clarify_organization_workspace(conn)
    row = conn.execute(
        "SELECT name,description FROM mt_feature_catalog WHERE key='organization.workspace'"
    ).fetchone()
    assert row["name"] == "组织资产可见性（不含成员席位）"
    assert row["description"] == "仅控制共享组织资产的可见性；成员邀请、席位与协作尚未提供"
    note = conn.execute(
        "SELECT note FROM license_tiers WHERE id='small_organization'"
    ).fetchone()["note"]
    assert "成员邀请与席位尚未提供；organization.workspace 仅控制组织资产可见性" in note
    assert "成员邀请与组织工作区尚未提供" not in note
    migrate.clarify_organization_workspace(conn)  # 幂等重跑
    conn2 = _connect()
    # 空库同样会落入 information_schema 分支而报错，先放一张无关表再调。
    conn2.execute("CREATE TABLE mt_orgs (id TEXT PRIMARY KEY)")
    migrate.clarify_organization_workspace(conn2)


# ---------------------------------------------------------------------------
# _ensure_tier_columns / _seed_tiers / _ensure_account_tables / seed_billing
# ---------------------------------------------------------------------------

def test_ensure_tier_columns_adds_missing_columns():
    conn = _connect()
    conn.execute("CREATE TABLE license_tiers (id TEXT PRIMARY KEY, name TEXT)")
    conn.execute("CREATE TABLE mt_plans (code TEXT PRIMARY KEY, version INTEGER)")
    migrate._ensure_tier_columns(conn, "sqlite")
    tier_cols = migrate._table_columns(conn, "license_tiers", "sqlite")
    assert {"rpm", "max_concurrency", "allowed_models_json", "asset_visibility_json",
            "channel_scope", "wallet_mode", "key_limit"} <= tier_cols
    assert "tier_id" in migrate._table_columns(conn, "mt_plans", "sqlite")
    migrate._ensure_tier_columns(conn, "sqlite")  # 幂等重跑
    conn2 = _connect()
    migrate._ensure_tier_columns(conn2, "sqlite")  # 无 license_tiers 表：静默返回


def test_seed_tiers_inserts_professional_and_updates_limits_and_notes():
    conn = _connect()
    conn.execute(
        "CREATE TABLE license_tiers (id TEXT PRIMARY KEY, name TEXT, price_cents INTEGER,"
        " currency TEXT, scope TEXT, features_json TEXT, feature_keys_json TEXT,"
        " feature_denied_json TEXT, note TEXT, min_members INTEGER, max_members INTEGER,"
        " sort_order INTEGER, rpm INTEGER NOT NULL DEFAULT 0,"
        " max_concurrency INTEGER NOT NULL DEFAULT 0, allowed_models_json TEXT NOT NULL DEFAULT '[]',"
        " asset_visibility_json TEXT NOT NULL DEFAULT '[\"public\"]',"
        " channel_scope TEXT NOT NULL DEFAULT 'none', wallet_mode TEXT NOT NULL DEFAULT 'none',"
        " key_limit INTEGER NOT NULL DEFAULT 0)"
    )
    for tier_id, (old_note, _new_note) in migrate.FIRST_VERSION_NOTES.items():
        if tier_id == "professional":
            continue  # professional 留给 _seed_tiers 自己插入
        conn.execute("INSERT INTO license_tiers(id,note) VALUES(?,?)", (tier_id, old_note))
    conn.execute(PLANS_DDL)
    _insert_plan(conn, "cloud_starter", price_minor=3900, token_quota=3000000, edg_quota=30000000)
    migrate._seed_tiers(conn, "sqlite")
    pro = conn.execute("SELECT * FROM license_tiers WHERE id='professional'").fetchone()
    assert pro["name"] == "专业"
    assert pro["note"] == "专业：首版定价 59 元/月，含 800 万 token、120 RPM；可在后台调整"
    assert pro["rpm"] == 120
    assert pro["max_concurrency"] == 4
    assert json.loads(pro["allowed_models_json"]) == ["marguerite-m-lite"]
    assert json.loads(pro["feature_keys_json"]) == list(migrate.PROFESSIONAL_FEATURE_KEYS)
    assert pro["key_limit"] == 2
    free_note = conn.execute(
        "SELECT note FROM license_tiers WHERE id='personal_noncommercial'"
    ).fetchone()["note"]
    assert free_note == migrate.FIRST_VERSION_NOTES["personal_noncommercial"][1]
    plans = {row["code"]: row for row in conn.execute("SELECT code,token_quota,tier_id FROM mt_plans").fetchall()}
    assert plans["cloud_free"]["token_quota"] == 0
    assert plans["cloud_pro"]["token_quota"] == 8000000
    assert plans["cloud_team"]["token_quota"] == 40000000
    assert plans["cloud_enterprise"]["token_quota"] == 200000000
    assert plans["cloud_starter"]["tier_id"] == "personal_commercial"
    assert plans["cloud_pro"]["tier_id"] == "professional"
    # 幂等重跑：已存在的 professional 行不被 INSERT 覆盖（运营改过的 note 保留），计划行不重复。
    conn.execute("UPDATE license_tiers SET note='运营自定义' WHERE id='professional'")
    migrate._seed_tiers(conn, "sqlite")
    assert conn.execute(
        "SELECT note FROM license_tiers WHERE id='professional'"
    ).fetchone()["note"] == "运营自定义"
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_plans WHERE code='cloud_pro'").fetchone()["n"] == 1


def test_ensure_account_tables_creates_tables_and_plan_columns():
    conn = _connect()
    migrate._ensure_account_tables(conn)
    tables = migrate._table_names(conn)
    assert {"mt_email_templates", "mt_checkins", "mt_star_balances", "mt_star_ledger",
            "mt_reset_cards", "mt_recharge_bonuses"} <= tables
    assert "stackable" in migrate._table_columns(conn, "mt_recharge_bonuses", "sqlite")
    assert "per_user_limit" in migrate._table_columns(conn, "mt_recharge_bonuses", "sqlite")
    migrate._ensure_account_tables(conn)  # IF NOT EXISTS：幂等
    try:
        conn.execute("INSERT INTO mt_star_balances VALUES('o1',-1,?)", (AT,))
    except sqlite3.IntegrityError:
        pass
    else:
        assert False, "星辰余额 CHECK (balance >= 0) 应拒绝负值"
    conn.execute(PLANS_DDL)
    migrate._ensure_account_tables(conn)
    plan_cols = migrate._table_columns(conn, "mt_plans", "sqlite")
    assert {"monthly_stars", "monthly_reset_cards", "max_devices", "reset_card_period",
            "reset_card_interval", "device_limit_policy"} <= plan_cols


def test_seed_billing_seeds_catalog_tiers_accounts_and_syncs_plan_features():
    conn = _connect()
    conn.execute(CATALOG_DDL)  # seed_billing 不建目录表：001 迁移须已建好
    conn.execute(
        "CREATE TABLE license_tiers (id TEXT PRIMARY KEY, name TEXT, price_cents INTEGER,"
        " currency TEXT, scope TEXT, features_json TEXT, feature_keys_json TEXT,"
        " feature_denied_json TEXT, note TEXT, min_members INTEGER, max_members INTEGER,"
        " sort_order INTEGER)"
    )
    for tier_id, (old_note, _new_note) in migrate.FIRST_VERSION_NOTES.items():
        if tier_id == "professional":
            continue  # professional 留给 _seed_tiers 自己插入完整行；预插空行会挡住它
        conn.execute("INSERT INTO license_tiers(id,note) VALUES(?,?)", (tier_id, old_note))
    conn.execute(PLANS_DDL)
    _insert_plan(conn, "cloud_pro", price_minor=5900, token_quota=8000000,
                 edg_quota=80000000, tier_id="professional", features_json='["旧脏值"]')
    migrate.seed_billing(conn)
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_feature_catalog").fetchone()["n"] == 10
    assert conn.execute(
        "SELECT COUNT(*) AS n FROM license_tiers WHERE id='professional'"
    ).fetchone()["n"] == 1
    assert "mt_star_balances" in migrate._table_names(conn)
    synced = conn.execute(
        "SELECT features_json FROM mt_plans WHERE code='cloud_pro'"
    ).fetchone()["features_json"]
    assert json.loads(synced) == list(migrate.PROFESSIONAL_FEATURE_KEYS)


# ---------------------------------------------------------------------------
# 模块常量口径
# ---------------------------------------------------------------------------

def test_module_constants():
    assert migrate.TRIAL_PLAN["code"] == "trial"
    assert migrate.TRIAL_PLAN["token_quota"] == 300000
    assert migrate.TRIAL_PLAN["edg_quota"] == 0
    assert migrate.TRIAL_PLAN["quota_period"] == "month"
    assert "'cancelled'" in migrate.ORDERS_DDL
    assert "'anomaly'" in migrate.ORDERS_DDL
    assert "payable_minor" in migrate.ORDERS_DDL
    assert len(migrate.FEATURE_SEED) == 10
    assert len({key for key, *_rest in migrate.FEATURE_SEED}) == 10
    assert set(migrate.PROFESSIONAL_FEATURE_KEYS) >= set(migrate.CREATOR_FEATURE_KEYS)
    assert set(migrate.ORGANIZATION_FEATURE_KEYS) >= set(migrate.PROFESSIONAL_FEATURE_KEYS)
    assert migrate.TIER_LADDER["personal_commercial"][1] == ("organization.workspace",)
    assert migrate.TIER_LADDER["small_organization"][1] == ()
    assert migrate.SUBSCRIPTION_PLAN_FIXES["cloud_starter"]["price_minor"] == 3900
    assert migrate.SUBSCRIPTION_PLAN_FIXES["cloud_starter"]["token_quota"] == 3000000
    assert migrate.SOFT_LIMIT_RATIO == 0.8


# ---------------------------------------------------------------------------
# 测不了（需要真实 Database / 全量迁移 / MySQL 或 PostgreSQL 连接）：
# - prepare_billing(connection, dialect="mysql" / "postgres")：两分支直接发
#   MySQL/PostgreSQL 方言 SQL（information_schema、ADD COLUMN IF NOT EXISTS、
#   DROP CONSTRAINT），sqlite3 内存库上必然报 OperationalError，无法驱动。
# - reconcile_subscription_quotas / prepare_subscription_catalog 的 MySQL
#   分支（information_schema.tables）：同上，需真实 MySQL 连接。
# - seed_billing 之外的全量迁移编排（Database.migrate / site_migrate）：
#   不在本模块内，且需整库迁移文件与真实 Database，本环境没有。
# - 附带观察（未改代码，仅记录）：prepare_subscription_catalog /
#   reconcile_subscription_quotas / clarify_organization_workspace 在完全空
#   的 sqlite 库上会落入 information_schema 分支并报 OperationalError，
#   而不是静默返回——“缺表即返回”只在库里至少已有一张表时成立。实库
#   001 已建表，不影响正常启动。
# - 附带观察：_seed_feature_catalog 假定 mt_feature_catalog 已有
#   always_disabled 列（007 prepare_tier_ladder 补的列）；seed_billing
#   假定 mt_feature_catalog 表本身已存在（001 建表）。
# ---------------------------------------------------------------------------
