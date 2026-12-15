"""002_billing 的结构升级步骤。

mt_orders 的旧 CHECK 不允许 cancelled/anomaly，也不含优惠与余额字段。
SQLite 无法原地修改 CHECK，因此采用“改名为 legacy -> 建新表 -> 复制 -> 删旧表”的
事务内重建；使用 legacy_alter_table 避免把子表外键改写到 legacy 表名。
"""
from __future__ import annotations

from app import sqlcompat
from app.multitenant.util import new_id, now_ms

ORDERS_DDL = """
CREATE TABLE mt_orders (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  idempotency_key TEXT NOT NULL,
  plan_code TEXT NOT NULL REFERENCES mt_plans(code) ON DELETE RESTRICT,
  plan_version INTEGER NOT NULL,
  plan_snapshot_json TEXT NOT NULL,
  campaign_snapshot_json TEXT NOT NULL,
  coupon_code TEXT,
  coupon_snapshot_json TEXT NOT NULL DEFAULT '[]',
  discount_minor BIGINT NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
  balance_applied_minor BIGINT NOT NULL DEFAULT 0 CHECK (balance_applied_minor >= 0),
  amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
  payable_minor BIGINT NOT NULL DEFAULT 0 CHECK (payable_minor >= 0),
  currency TEXT NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('sandbox','wechat','alipay','stripe','balance')),
  provider_order_id TEXT,
  status TEXT NOT NULL CHECK (status IN ('created','pending','paid','failed','refunded','cancelled','anomaly')),
  callback_base_url TEXT NOT NULL,
  notify_url TEXT NOT NULL,
  trial_id TEXT,
  referral_code TEXT,
  anomaly_reason TEXT,
  payment_split_json TEXT NOT NULL DEFAULT '{}',
  refunded_amount_minor BIGINT NOT NULL DEFAULT 0 CHECK (refunded_amount_minor >= 0),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  paid_at_ms BIGINT,
  refunded_at_ms BIGINT,
  cancelled_at_ms BIGINT,
  UNIQUE (org_id,user_id,idempotency_key),
  UNIQUE (provider,provider_order_id)
)
""".strip()

ORDER_INDEXES = (
    "CREATE INDEX IF NOT EXISTS idx_mt_orders_org ON mt_orders(org_id,created_at_ms)",
    "CREATE INDEX IF NOT EXISTS idx_mt_orders_provider ON mt_orders(provider,provider_order_id,status)",
    "CREATE INDEX IF NOT EXISTS idx_mt_orders_status ON mt_orders(status,created_at_ms)",
)

ORDER_COLUMNS = (
    "id", "org_id", "user_id", "idempotency_key", "plan_code", "plan_version",
    "plan_snapshot_json", "campaign_snapshot_json", "coupon_code", "discount_minor",
    "balance_applied_minor", "amount_minor", "payable_minor", "currency", "provider",
    "provider_order_id", "status", "callback_base_url", "notify_url", "trial_id",
    "referral_code", "anomaly_reason", "payment_split_json", "refunded_amount_minor",
    "created_at_ms", "updated_at_ms", "paid_at_ms", "refunded_at_ms", "cancelled_at_ms",
)

FEATURE_SEED = (
    ("workbench.chat", "工作台对话", "workbench", "基础对话与任务执行", 1),
    ("workbench.tools.shell", "本地 Shell 工具", "workbench", "允许工作台调用本机 Shell", 0),
    ("workbench.tools.browser", "浏览器工具", "workbench", "允许工作台驱动浏览器", 0),
    ("workbench.models.premium", "高级模型", "workbench", "使用 Pro 档模型路由", 0),
    ("workbench.agents.multi", "多智能体编排", "workbench", "允许蜂群/专家团并行调度", 0),
    ("workbench.export.pdf", "PDF 导出", "workbench", "导出 PDF 交付物", 0),
    ("market.private.read", "私有市场读取", "market", "读取私有/组织资产", 0),
    ("market.private.download", "私有市场下载", "market", "下载私有/组织资产", 0),
    ("organization.workspace", "组织资产可见性（不含成员席位）", "organization", "仅控制共享组织资产的可见性；成员邀请、席位与协作尚未提供", 0),
    ("support.commercial", "商业支持（未启用）", "support", "保留键：只登记，不随档位签发，也不对外售卖", 0),
)

CLOUD_STARTER_FEATURES = (
    "workbench.chat", "workbench.tools.shell", "workbench.export.pdf", "market.private.read",
)

# 档位阶梯：高一级必须是低一级的超集（与 007_tier_ladder.sql 一致）。
# professional 由 _seed_tiers 插入，晚于 007，所以这里必须自带完整权益。
# support.commercial 是恒禁用保留键，不随任何档位售卖，也不写进权益数组。
CREATOR_FEATURE_KEYS = (
    "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
    "market.private.read", "market.private.download",
)
PROFESSIONAL_FEATURE_KEYS = (
    "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
    "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
    "market.private.read", "market.private.download",
)
ORGANIZATION_FEATURE_KEYS = (
    "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
    "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
    "market.private.read", "market.private.download", "organization.workspace",
)
# 个人档对组织工作区是「不含」，写进 feature_denied_json 以免被读成漏填。
TIER_LADDER = {
    "personal_noncommercial": (("workbench.chat",), ("organization.workspace",)),
    "personal_commercial": (CREATOR_FEATURE_KEYS, ("organization.workspace",)),
    "professional": (PROFESSIONAL_FEATURE_KEYS, ("organization.workspace",)),
    "small_organization": (ORGANIZATION_FEATURE_KEYS, ()),
    "enterprise": (ORGANIZATION_FEATURE_KEYS, ()),
}

# HARDCODED-CONSTANTS
# 迁移脚本写库用的整型布尔与「软限额比例」：语义固定，集中命名。
SQL_TRUE = 1
NON_NEGATIVE = 0
SOFT_LIMIT_RATIO = 0.8
# 旧演示套餐的原值：迁移只认这些原值，避免把后台已改过的档位覆盖掉。
LEGACY_STARTER_PRICE_MINOR = 1000
LEGACY_STARTER_TOKEN_QUOTA = 10
LEGACY_PRO_TOKEN_QUOTA = 100
LEGACY_TEAM_TOKEN_QUOTA = 500
LEGACY_ENTERPRISE_PRICE_MINOR = 99900
LEGACY_ENTERPRISE_TOKEN_QUOTA = 1000


def _value(row, key: str):
    return row[key] if not isinstance(row, tuple) else row[0]


def _column_names(connection) -> set[str]:
    rows = connection.execute("PRAGMA table_info(mt_orders)").fetchall()
    names = set()
    for row in rows:
        try:
            names.add(row["name"])
        except (TypeError, IndexError):
            names.add(row[1])
    return names


def _table_names(connection) -> set[str]:
    rows = connection.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
    return {_value(row, "name") for row in rows}


def _child_rows(connection) -> int:
    tables = _table_names(connection)
    total = 0
    for table in ("mt_payment_events", "mt_entitlements", "mt_coupon_redemptions"):
        if table not in tables:
            continue
        total += int(connection.execute(f"SELECT COUNT(*) AS n FROM {table}").fetchone()[0])
    return total


def _foreign_keys_on(connection) -> bool:
    row = connection.execute("PRAGMA foreign_keys").fetchone()
    return bool(row[0])


def _rebuild_orders(connection) -> None:
    current = connection.execute(
        "SELECT sql FROM sqlite_master WHERE type='table' AND name='mt_orders'"
    ).fetchone()
    if current is None:
        return
    sql = _value(current, "sql") or ""
    if "payable_minor" in sql and "'cancelled'" in sql:
        return
    if _child_rows(connection) > 0 and _foreign_keys_on(connection):
        raise RuntimeError(
            "mt_orders 重建需要在关闭外键的连接上执行（子表已有数据）；"
            "请通过 Database.migrate() 或应用启动完成升级"
        )
    names = _column_names(connection)
    copy_columns = [name for name in ORDER_COLUMNS if name in names]
    connection.execute("DROP TABLE IF EXISTS mt_orders_new")
    connection.execute(ORDERS_DDL.replace("CREATE TABLE mt_orders (", "CREATE TABLE mt_orders_new (", 1))
    columns_sql = ",".join(copy_columns)
    connection.execute(
        f"INSERT INTO mt_orders_new ({columns_sql}) SELECT {columns_sql} FROM mt_orders"
    )
    connection.execute("DROP TABLE mt_orders")
    connection.execute("ALTER TABLE mt_orders_new RENAME TO mt_orders")
    connection.execute("UPDATE mt_orders SET payable_minor=amount_minor WHERE payable_minor=0")
    for statement in ORDER_INDEXES:
        connection.execute(statement)


def _add_plan_features(connection) -> None:
    columns = set()
    rows = connection.execute("PRAGMA table_info(mt_plans)").fetchall()
    for row in rows:
        try:
            columns.add(row["name"])
        except (TypeError, IndexError):
            columns.add(row[1])
    if "features_json" not in columns:
        connection.execute("ALTER TABLE mt_plans ADD COLUMN features_json TEXT NOT NULL DEFAULT '[]'")


def _seed_feature_catalog(connection, at_ms: int) -> None:
    for key, name, category, description, default_enabled in FEATURE_SEED:
        connection.execute(
            """INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,created_at_ms)
            VALUES(?,?,?,?,?,?) ON CONFLICT(key) DO NOTHING""",
            (key, name, category, description, default_enabled, at_ms),
        )
    # always_disabled 列由 prepare_tier_ladder 在 007 阶段按守卫添加；
    # MySQL 全新库上 seed 可能先于该列落地执行（1054 Unknown column，
    # 2026-12-07 实测），这里幂等补齐，与 prepare_tier_ladder 同构。
    seed_dialect = getattr(connection, "dialect", "sqlite")
    catalog_columns = _table_columns(connection, "mt_feature_catalog", seed_dialect)
    if catalog_columns and "always_disabled" not in catalog_columns:
        connection.execute(
            "ALTER TABLE mt_feature_catalog ADD COLUMN always_disabled INTEGER NOT NULL DEFAULT 0"
        )
    connection.execute(
        "UPDATE mt_feature_catalog SET name=?,description=?,default_enabled=0,always_disabled=1 "
        "WHERE key='support.commercial'",
        ("商业支持（未启用）", "保留键：只登记，不随档位签发，也不对外售卖"),
    )


def prepare_feature_source(connection) -> None:
    """006：把权益收口到 ``license_tiers.feature_keys_json``。

    旧库里 mt_plans.features_json 可能带着已经卖出去的键；先并进所属授权档，
    避免切换真源时静默少授权，再把缓存列整体重写成档位值。
    """
    import json

    # 表名查询按方言自适应（sqlite_master / information_schema）；
    # 旧代码的非 sqlite 分支写死了 table_schema='public'，MySQL 上会
    # 查不到表而静默跳过整个权益合并——这是迁移到 MySQL 时必须修的点。
    tables = sqlcompat.table_names(connection)
    if not {"license_tiers", "mt_plans", "mt_feature_catalog"}.issubset(tables):
        return
    catalog = {_value(row, "key") for row in connection.execute("SELECT key FROM mt_feature_catalog").fetchall()}
    if not catalog:
        # 全新库的能力字典要到 seed_billing 才种下（迁移先于它执行）。此时档位值来自
        # seed.sql，本来就是可信的；在这里过滤只会把权益整批清空。
        return
    for tier in connection.execute("SELECT id,feature_keys_json FROM license_tiers").fetchall():
        # 只保留登记在 mt_feature_catalog 的键：未登记的键在 features.resolve() 里
        # 本来就会被丢弃，留着只会让公开目录出现无法命名的原始键。顺序沿用档位原值，
        # 补进来的旧计划键追加在后，保证签名载荷稳定。
        keys = [
            key for key in json.loads(_value(tier, "feature_keys_json") or "[]") if key in catalog
        ]
        for plan in connection.execute(
            "SELECT features_json FROM mt_plans WHERE tier_id=?", (_value(tier, "id"),),
        ).fetchall():
            for key in json.loads(_value(plan, "features_json") or "[]"):
                if key in catalog and key not in keys:
                    keys.append(key)
        payload = json.dumps(keys, ensure_ascii=False)
        connection.execute(
            "UPDATE license_tiers SET feature_keys_json=? WHERE id=?", (payload, _value(tier, "id")),
        )
        connection.execute(
            "UPDATE mt_plans SET features_json=? WHERE tier_id=?", (payload, _value(tier, "id")),
        )


def prepare_tier_ladder(connection) -> None:
    """007：补列 + 写入单调档位阶梯。

    纯 SQL 做不到「表不存在就跳过」和「列已存在就不 ALTER」，而多租户单测库只有
    mt_* 表、没有站点表 license_tiers，所以放在 Python 钩子里按表/列守卫。
    """
    import json

    dialect = getattr(connection, "dialect", "sqlite")
    catalog_columns = _table_columns(connection, "mt_feature_catalog", dialect)
    if catalog_columns and "always_disabled" not in catalog_columns:
        connection.execute(
            "ALTER TABLE mt_feature_catalog ADD COLUMN always_disabled INTEGER NOT NULL DEFAULT 0"
        )
    if catalog_columns:
        connection.execute(
            "UPDATE mt_feature_catalog SET always_disabled=1 WHERE key='support.commercial'"
        )
    if not _table_columns(connection, "license_tiers", dialect):
        return
    if "feature_denied_json" not in _table_columns(connection, "license_tiers", dialect):
        connection.execute(
            "ALTER TABLE license_tiers ADD COLUMN feature_denied_json TEXT NOT NULL DEFAULT '[]'"
        )
    for tier_id, (keys, denied) in TIER_LADDER.items():
        connection.execute(
            "UPDATE license_tiers SET feature_keys_json=?,feature_denied_json=? WHERE id=?",
            (json.dumps(list(keys), ensure_ascii=False), json.dumps(list(denied), ensure_ascii=False),
             tier_id),
        )


# 2026-11-23：把演示用配额（10/100/500/1000）与错位价格一次性迁到首版真实值。
# 只匹配旧演示值，避免覆盖运营已经改过的档位。
SUBSCRIPTION_PLAN_FIXES = {
    "cloud_starter": {
        "price_minor": 3900, "token_quota": 3_000_000, "edg_quota": 30_000_000,
        "name": "Creator（个人商用）",
    },
    "cloud_pro": {
        "token_quota": 8_000_000, "edg_quota": 80_000_000,
        "name": "Pro（云端）",
    },
    "cloud_team": {
        "token_quota": 40_000_000, "edg_quota": 400_000_000,
        "name": "Studio（团队候补）",
    },
    "cloud_enterprise": {
        "price_minor": 0, "token_quota": 200_000_000, "edg_quota": 2_000_000_000,
        "name": "Enterprise（合同）",
    },
}
SUBSCRIPTION_TIER_DISPLAY = {
    "personal_noncommercial": ["本地 BYOK", "个人工作区", "社区更新"],
    "personal_commercial": ["个人商用授权", "300 万 token / 月", "60 RPM · 单密钥"],
    "professional": ["800 万 token / 月", "120 RPM · 双密钥", "私有市场与高级工具"],
    "small_organization": ["4000 万 token / 月", "组织可见性资产", "团队候补，暂不开放自助购买"],
    "enterprise": ["2 亿 token 起", "专属渠道与合同价", "仅登记与人工开通"],
}
SUBSCRIPTION_TIER_IDS = {"personal_noncommercial", "personal_commercial", "professional",
                        "small_organization", "enterprise"}
# 旧演示档位实际发出的「每期」额度。009 只对仍然原样挂着这些值的活跃周期做补差，
# 不碰管理员额外发放的额度，也不碰用户已经消耗的用量。
LEGACY_PERIOD_QUOTAS = {
    "cloud_starter": {"token": 10, "edg_cache": 100},
    "cloud_pro": {"token": 100, "edg_cache": 1_000},
    "cloud_team": {"token": 500, "edg_cache": 5_000},
    "cloud_enterprise": {"token": 1_000, "edg_cache": 10_000},
}


# 注册试用档（2026-11-30）：新组织注册即得 30 天试用。
# 数额 = 入门付费档 personal_commercial（39 元 / 3,000,000 token/月）的 1/10，
# 即 300,000 token/月；免费档 token_quota 为 0（本地 BYOK，不含中转额度），
# 试用必须 30 天到期，否则变相成为永久免费中转档。
# tier_id 为空：不挂任何授权档，grant_plan_features 直接读本行 features_json；
# features_json 按免费档来（["workbench.chat"]）。
TRIAL_PLAN = {
    "code": "trial",
    "version": 1,
    "name": "试用",
    "price_minor": 0,
    "currency": "CNY",
    "token_quota": 300_000,
    "edg_quota": 0,
    "quota_period": "month",
    "token_soft_limit": 300_000,
    "token_hard_limit": 300_000,
    "token_overage_policy": "reject",
    "edg_soft_limit": 0,
    "edg_hard_limit": 0,
    "edg_overage_policy": "reject",
    "active": 1,
    "tier_id": None,
    "features_json": '["workbench.chat"]',
}


def prepare_subscription_catalog(connection) -> None:
    """008：修正演示额度/价格，统一档位文案，并清掉恒禁用的商业支持键。

    该迁移只对旧演示值生效；已经由后台改过的额度或价格原样保留。
    """
    import json

    tables = {_value(row, "name") for row in connection.execute(
        "SELECT name FROM sqlite_master WHERE type='table'"
    ).fetchall()} if getattr(connection, "dialect", "sqlite") == "sqlite" else set()
    if not tables:
        tables = {_value(row, "table_name") for row in connection.execute(
            "SELECT table_name FROM information_schema.tables WHERE table_schema='public'"
        ).fetchall()}
    if "mt_plans" not in tables:
        return
    for code, fix in SUBSCRIPTION_PLAN_FIXES.items():
        row = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
        if row is None:
            continue
        current = dict(row)
        old_demo = (
            code == "cloud_starter" and current.get("price_minor") == LEGACY_STARTER_PRICE_MINOR
            and current.get("token_quota") == LEGACY_STARTER_TOKEN_QUOTA
        ) or (
            code == "cloud_pro" and current.get("token_quota") == LEGACY_PRO_TOKEN_QUOTA
        ) or (
            code == "cloud_team" and current.get("token_quota") == LEGACY_TEAM_TOKEN_QUOTA
        ) or (
            code == "cloud_enterprise" and current.get("price_minor") == LEGACY_ENTERPRISE_PRICE_MINOR
            and current.get("token_quota") == LEGACY_ENTERPRISE_TOKEN_QUOTA
        )
        if not old_demo:
            continue
        token_quota = int(fix["token_quota"])
        edg_quota = int(fix["edg_quota"])
        price_minor = int(fix.get("price_minor", current.get("price_minor") or 0))
        name = fix.get("name") or current.get("name") or code
        connection.execute(
            """UPDATE mt_plans SET price_minor=?,name=?,token_quota=?,edg_quota=?,
            token_soft_limit=?,token_hard_limit=?,edg_soft_limit=?,edg_hard_limit=?,
            updated_at_ms=? WHERE code=?""",
            (price_minor, name, token_quota, edg_quota,
             int(token_quota * SOFT_LIMIT_RATIO), token_quota,
             int(edg_quota * SOFT_LIMIT_RATIO), edg_quota, now_ms(), code),
        )
    if "license_tiers" not in tables:
        return
    for tier_id, display in SUBSCRIPTION_TIER_DISPLAY.items():
        connection.execute(
            "UPDATE license_tiers SET features_json=? WHERE id=?",
            (json.dumps(display, ensure_ascii=False), tier_id),
        )
    for tier in connection.execute("SELECT id,feature_keys_json FROM license_tiers").fetchall():
        try:
            keys = json.loads(_value(tier, "feature_keys_json") or "[]")
        except (TypeError, ValueError):
            continue
        if not isinstance(keys, list):
            continue
        filtered = [key for key in keys if key != "support.commercial"]
        if filtered != keys:
            connection.execute(
                "UPDATE license_tiers SET feature_keys_json=? WHERE id=?",
                (json.dumps(filtered, ensure_ascii=False), _value(tier, "id")),
            )
    for tier_id in ("personal_commercial", "professional"):
        row = connection.execute(
            "SELECT allowed_models_json FROM license_tiers WHERE id=?", (tier_id,)
        ).fetchone()
        if row is None:
            continue
        try:
            models = json.loads(row["allowed_models_json"] or "[]")
        except (TypeError, ValueError):
            continue
        if any(str(model).startswith("marguerite-chat-") for model in models):
            connection.execute(
                "UPDATE license_tiers SET allowed_models_json=? WHERE id=?",
                (json.dumps(["marguerite-m-lite"], ensure_ascii=False), tier_id),
            )
    if "sf_models" in tables:
        # 公开模型目录只允许真实已接入的那一个；历史占位模型降为 draft，避免“5 个模型”假目录。
        connection.execute(
            """UPDATE sf_models SET display_name='Marguerite M Lite',family='M',
            version='2026.11',release_stage='ga',context_window=32768,max_output=4096,
            capabilities_json='[\"stream\",\"tools\"]',
            tier_ids_json='[\"personal_commercial\",\"professional\",\"small_organization\",\"enterprise\"]',
            status='published',price_input_micros_per_mtok=1000000,
            price_output_micros_per_mtok=2400000,
            price_cached_input_micros_per_mtok=0,updated_at_ms=?
            WHERE id='marguerite-m-lite'""",
            (now_ms(),),
        )
        for model_id, display in (
            ("marguerite-chat-lite", "Marguerite M Lite（预留）"),
            ("marguerite-chat-pro", "Marguerite M Pro（预留）"),
            ("marguerite-reasoning-pro", "Marguerite R1（预留）"),
            ("marguerite-m2", "Marguerite M2（预留）"),
            ("marguerite-v2-vision", "Marguerite V2 Vision（预留）"),
        ):
            connection.execute(
                "UPDATE sf_models SET status='draft',display_name=? WHERE id=?",
                (display, model_id),
            )
    # 价格同源：计划价已经落库，档位展示价跟随；企业合同价（null）保持 null。
    for code in SUBSCRIPTION_PLAN_FIXES:
        plan = connection.execute("SELECT price_minor,tier_id FROM mt_plans WHERE code=?", (code,)).fetchone()
        if plan is None or not _value(plan, "tier_id"):
            continue
        tier = connection.execute(
            "SELECT price_cents FROM license_tiers WHERE id=?", (_value(plan, "tier_id"),)
        ).fetchone()
        if tier is not None and tier["price_cents"] is not None and tier["price_cents"] != plan["price_minor"]:
            connection.execute(
                "UPDATE license_tiers SET price_cents=? WHERE id=?",
                (plan["price_minor"], _value(plan, "tier_id")),
            )
    # 注册试用档：008 只在迁移首次应用时跑一次（已应用过的库不再重跑），
    # 因此这里只负责新库播种；已存在的库由注册路径的 ensure_trial_plan 幂等补齐。
    # ON CONFLICT DO NOTHING：运营改过试用行时原样保留，绝不覆盖。
    plan = TRIAL_PLAN
    connection.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,features_json,tier_id,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING""",
        (plan["code"], plan["version"], plan["name"], plan["price_minor"], plan["currency"],
         plan["token_quota"], plan["edg_quota"], plan["quota_period"],
         plan["token_soft_limit"], plan["token_hard_limit"],
         plan["edg_soft_limit"], plan["edg_hard_limit"],
         plan["token_overage_policy"], plan["edg_overage_policy"], plan["active"],
         plan["features_json"], plan["tier_id"], now_ms()),
    )


def reconcile_subscription_quotas(connection) -> None:
    """009：把活跃档位周期里仍是旧演示值的“每期发放”补到当前套餐额度。

    只匹配 source_type=period 的历史发放行；管理员补发与真实消耗都保留。
    因而同一条记录重复执行不会重复加额度：调整行有固定 source_id 且先查重。
    """
    from app.multitenant.quota import period_bounds

    tables = {_value(row, "name") for row in connection.execute(
        "SELECT name FROM sqlite_master WHERE type='table'"
    ).fetchall()} if getattr(connection, "dialect", "sqlite") == "sqlite" else set()
    if not tables:
        tables = {_value(row, "table_name") for row in connection.execute(
            "SELECT table_name FROM information_schema.tables WHERE table_schema='public'"
        ).fetchall()}
    required = {"mt_entitlements", "mt_plans", "mt_quota_balances", "mt_quota_ledger"}
    if not required.issubset(tables):
        return
    at = now_ms()
    rows = connection.execute(
        """SELECT e.org_id,e.source_order_id,e.plan_code,e.plan_version,
        p.quota_period,p.token_quota,p.token_soft_limit,p.token_hard_limit,
        p.edg_quota,p.edg_soft_limit,p.edg_hard_limit
        FROM mt_entitlements e
        JOIN mt_plans p ON p.code=e.plan_code AND p.version=e.plan_version
        WHERE e.status='active' AND e.source_order_id IS NOT NULL
          AND e.starts_at_ms<=? AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)""",
        (at, at),
    ).fetchall()
    for row in rows:
        values = dict(row)
        legacy = LEGACY_PERIOD_QUOTAS.get(values["plan_code"])
        if not legacy:
            continue
        start, end = period_bounds(values["quota_period"], at)
        for unit in ("token", "edg_cache"):
            prefix = "token" if unit == "token" else "edg"
            target = int(values[f"{prefix}_quota"] or NON_NEGATIVE)
            old = int(legacy[unit])
            if target <= old:
                continue
            period = connection.execute(
                """SELECT granted_delta FROM mt_quota_ledger
                WHERE org_id=? AND unit=? AND period_start_ms=? AND reason='grant'
                  AND source_type='period' AND source_id LIKE ?
                ORDER BY created_at_ms DESC LIMIT 1""",
                (values["org_id"], unit, start, f"{values['source_order_id']}:%"),
            ).fetchone()
            if period is None or int(period["granted_delta"]) != old:
                continue
            balance = connection.execute(
                "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (values["org_id"], unit, start),
            ).fetchone()
            if balance is None:
                continue
            delta = target - old
            source_id = f"009:{values['source_order_id']}:{start}:{unit}"
            exists = connection.execute(
                """SELECT 1 FROM mt_quota_ledger
                WHERE org_id=? AND unit=? AND period_start_ms=? AND reason='adjustment'
                  AND source_type='period' AND source_id=?""",
                (values["org_id"], unit, start, source_id),
            ).fetchone()
            if exists is not None:
                continue
            connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                 granted_delta,consumed_delta,delta,created_at_ms)
                VALUES(?,?,?,?, 'adjustment','period',?,?,0,?,?)""",
                (new_id(), values["org_id"], unit, start, source_id, delta, delta, at),
            )
            connection.execute(
                """UPDATE mt_quota_balances SET granted=granted+?,soft_limit=?,hard_limit=?,
                updated_at_ms=? WHERE org_id=? AND unit=? AND period_start_ms=?""",
                (delta, int(values[f"{prefix}_soft_limit"] or NON_NEGATIVE),
                 int(values[f"{prefix}_hard_limit"] or NON_NEGATIVE), at,
                 values["org_id"], unit, start),
            )


def clarify_organization_workspace(connection) -> None:
    """010：把 organization.workspace 的能力名改成它实际能做到的事。

    该键只参与组织资产可见性判定，不含成员邀请/席位/共享工作区；
    保留键本身以免动到历史授权，但后台与账户中心不得再把它读成“团队能力”。
    """
    tables = {_value(row, "name") for row in connection.execute(
        "SELECT name FROM sqlite_master WHERE type='table'"
    ).fetchall()} if getattr(connection, "dialect", "sqlite") == "sqlite" else set()
    if not tables:
        tables = {_value(row, "table_name") for row in connection.execute(
            "SELECT table_name FROM information_schema.tables WHERE table_schema='public'"
        ).fetchall()}
    if "mt_feature_catalog" in tables:
        connection.execute(
            """UPDATE mt_feature_catalog SET name=?,description=?
            WHERE key='organization.workspace'""",
            ("组织资产可见性（不含成员席位）",
             "仅控制共享组织资产的可见性；成员邀请、席位与协作尚未提供"),
        )
    if "license_tiers" in tables:
        for tier_id in ("small_organization", "enterprise"):
            row = connection.execute(
                "SELECT note FROM license_tiers WHERE id=?", (tier_id,)
            ).fetchone()
            if row is None:
                continue
            note = _value(row, "note") or ""
            updated = note.replace(
                "成员邀请与组织工作区尚未提供",
                "成员邀请与席位尚未提供；organization.workspace 仅控制组织资产可见性",
            )
            if updated != note:
                connection.execute(
                    "UPDATE license_tiers SET note=? WHERE id=?", (updated, tier_id)
                )


def prepare_billing(connection, dialect: str = "sqlite") -> None:
    """在应用 002_billing.sql 之前完成无法用纯 SQL 表达的结构升级。"""
    if dialect == "mysql":
        # 与 postgres 分支同构：补列 + 替换 mt_orders 状态 CHECK。
        # 差异有二，都是 MySQL 语法所迫：
        # ① MySQL 没有 ADD COLUMN IF NOT EXISTS，先查列是否存在再 ALTER；
        # ② MySQL 的旧 CHECK 是 001_init.sql 里未命名的 CHECK，建表时自动
        #    命名为 mt_orders_chk_1 这类名字（不是 postgres 那样自动命名为
        #    mt_orders_status_check），因此不能按名字 DROP——改为按子句内容
        #    查出所有提到 status 的 CHECK 再逐个删掉，最后加新的命名 CHECK。
        #    若未来有别的列的 CHECK 子句提到 status，会被一并删掉重建；
        #    目前 mt_orders 上只有 status 这一处用到 status，见设计文档。
        orders_columns = _table_columns(connection, "mt_orders", dialect)
        for column, ddl in (
            ("coupon_code", "TEXT"),
            ("coupon_snapshot_json", "TEXT NOT NULL DEFAULT '[]'"),
            ("discount_minor", "BIGINT NOT NULL DEFAULT 0"),
            ("balance_applied_minor", "BIGINT NOT NULL DEFAULT 0"),
            ("payable_minor", "BIGINT NOT NULL DEFAULT 0"),
            ("trial_id", "TEXT"),
            ("referral_code", "TEXT"),
            ("anomaly_reason", "TEXT"),
            ("payment_split_json", "TEXT NOT NULL DEFAULT '{}'"),
            ("refunded_amount_minor", "BIGINT NOT NULL DEFAULT 0"),
            ("cancelled_at_ms", "BIGINT"),
        ):
            if column not in orders_columns:
                connection.execute(f"ALTER TABLE mt_orders ADD COLUMN {column} {ddl}")
        # LIKE 模式必须走参数绑定：裸 '%status%' 里的 % 会被 PyMySQL
        # 当成 printf 格式符展开，报 not enough arguments for format string。
        for row in connection.execute(
            "SELECT cc.constraint_name AS name FROM information_schema.check_constraints cc "
            "JOIN information_schema.table_constraints tc "
            "ON cc.constraint_name = tc.constraint_name AND cc.constraint_schema = tc.table_schema "
            "WHERE tc.table_schema = DATABASE() AND tc.table_name = 'mt_orders' "
            "AND tc.constraint_type = 'CHECK' AND cc.check_clause LIKE ?",
            ("%status%",),
        ).fetchall():
            connection.execute(f"ALTER TABLE mt_orders DROP CHECK {row['name']}")
        connection.execute(
            "ALTER TABLE mt_orders ADD CONSTRAINT mt_orders_status_check "
            "CHECK (status IN ('created','pending','paid','failed','refunded','cancelled','anomaly'))"
        )
        plans_columns = _table_columns(connection, "mt_plans", dialect)
        if "features_json" not in plans_columns:
            connection.execute(
                "ALTER TABLE mt_plans ADD COLUMN features_json TEXT NOT NULL DEFAULT '[]'"
            )
        return
    if dialect == "postgres":
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS coupon_code TEXT"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS coupon_snapshot_json TEXT NOT NULL DEFAULT '[]'"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS discount_minor BIGINT NOT NULL DEFAULT 0"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS balance_applied_minor BIGINT NOT NULL DEFAULT 0"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS payable_minor BIGINT NOT NULL DEFAULT 0"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS trial_id TEXT"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS referral_code TEXT"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS anomaly_reason TEXT"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS payment_split_json TEXT NOT NULL DEFAULT '{}'"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS refunded_amount_minor BIGINT NOT NULL DEFAULT 0"
        )
        connection.execute(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS cancelled_at_ms BIGINT"
        )
        connection.execute("ALTER TABLE mt_orders DROP CONSTRAINT IF EXISTS mt_orders_status_check")
        connection.execute(
            "ALTER TABLE mt_orders ADD CONSTRAINT mt_orders_status_check "
            "CHECK (status IN ('created','pending','paid','failed','refunded','cancelled','anomaly'))"
        )
        connection.execute(
            "ALTER TABLE mt_plans ADD COLUMN IF NOT EXISTS features_json TEXT NOT NULL DEFAULT '[]'"
        )
        return
    _rebuild_orders(connection)
    _add_plan_features(connection)


TIER_COLUMNS = (
    ("rpm", "INTEGER NOT NULL DEFAULT 0"),
    ("max_concurrency", "INTEGER NOT NULL DEFAULT 0"),
    ("allowed_models_json", "TEXT NOT NULL DEFAULT '[]'"),
    ("asset_visibility_json", "TEXT NOT NULL DEFAULT '[\"public\"]'"),
    ("channel_scope", "TEXT NOT NULL DEFAULT 'none'"),
    ("wallet_mode", "TEXT NOT NULL DEFAULT 'none'"),
    ("key_limit", "INTEGER NOT NULL DEFAULT 0"),
)

TIER_LIMITS = {
    # 免费：无平台网关，仅公开资产。
    "personal_noncommercial": (0, 0, [], ["public"], "none", "none", 0),
    # 个人商用：唯一已发布的云端模型，60 RPM，1 把密钥。
    "personal_commercial": (
        60, 2, ["marguerite-m-lite"],
        ["public", "private"], "shared", "payg", 1,
    ),
    # 专业：同一模型身份，更高额度与并发，120 RPM，2 把密钥。
    "professional": (
        120, 4, ["marguerite-m-lite"],
        ["public", "private"], "shared", "payg", 2,
    ),
    # 团队候补：组织资产可见性，300 RPM，5 把密钥；成员邀请尚未提供。
    "small_organization": (
        300, 8, ["*"], ["public", "private", "organization"],
        "shared", "shared_wallet", 5,
    ),
    # 企业：专属渠道 + 合同价，600 RPM，密钥数按合同。
    "enterprise": (
        600, 16, ["*"], ["public", "private", "organization"],
        "dedicated", "contract", -1,
    ),
}

# 首版真实配额。历史演示值 10/100/500/1000 只够跑一次冒烟，不能作为月度额度。
# 额度按原始 token 个数存储，不能把「万」或「百万」当单位。
PLAN_SEED = (
    ("cloud_free", "免费（BYOK）", 0, 0, 0, "personal_noncommercial"),
    ("cloud_pro", "Pro（云端）", 5900, 8_000_000, 80_000_000, "professional"),
    ("cloud_team", "Studio（团队候补）", 19900, 40_000_000, 400_000_000, "small_organization"),
    ("cloud_enterprise", "Enterprise（合同）", 0, 200_000_000, 2_000_000_000, "enterprise"),
)

# 五档首版定价：0 / 39 / 59 / 199 / null。这里只把旧的「待确认」占位文案迁移成
# 「首版定价，可在后台调整」；已由后台改过的 note 不在迁移范围内。
FIRST_VERSION_NOTES = {
    "personal_noncommercial": (
        "个人非商用授权展示；不含支付或激活",
        "个人非商用：0 元；本地 BYOK，不含平台模型网关；可在后台调整",
    ),
    "personal_commercial": (
        "个人商用授权展示；价格待所有者确认，不含支付或激活",
        "个人商用：首版定价 39 元/月，含 300 万 token、60 RPM；可在后台调整",
    ),
    "professional": (
        "专业档：高级模型白名单、120 RPM、双密钥；用量按钱包牌价。",
        "专业：首版定价 59 元/月，含 800 万 token、120 RPM；可在后台调整",
    ),
    "small_organization": (
        "按自然人成员数计，≤20 人（含）；价格待所有者确认；未提供组织/成员工作区功能",
        "团队候补：首版展示价 199 元/月，含 4000 万 token；成员邀请与组织工作区尚未提供，暂不开放自助购买",
    ),
    "enterprise": (
        "按自然人成员数计，>20 人；价格待定，仅作授权展示；未提供组织/成员工作区功能",
        "企业：合同价，价格待定；含 2 亿 token 起；仅登记与人工开通，不开放自助购买",
    ),
}


def _table_columns(connection, table: str, dialect: str) -> set[str]:
    try:
        if dialect == "postgres":
            rows = connection.execute(
                "SELECT column_name FROM information_schema.columns WHERE table_name=?",
                (table,),
            ).fetchall()
            return {str(row["column_name"] if hasattr(row, "keys") else row[0]) for row in rows}
        if dialect == "mysql":
            rows = connection.execute(
                "SELECT column_name FROM information_schema.columns "
                "WHERE table_schema = DATABASE() AND table_name=?",
                (table,),
            ).fetchall()
            # MySQL 的 information_schema 结果列名按系统表定义返回大写
            # （COLUMN_NAME），按小写键取值会 KeyError——且 hasattr(keys)
            # 判定为真后抛错被外层 except 静默成空集，使列守卫失效
            # （2026-12-07 实测 always_disabled 守卫因此漏判报 1054）。
            # 统一按下标取第一列，与 sqlite 分支的 row[1] 同理。
            return {str(row[0]) for row in rows}
        return {row[1] for row in connection.execute(f"PRAGMA table_info({table})").fetchall()}
    except Exception:
        return set()


def _ensure_tier_columns(connection, dialect: str) -> None:
    tier_columns = _table_columns(connection, "license_tiers", dialect)
    if not tier_columns:
        return
    for name, ddl in TIER_COLUMNS:
        if name in tier_columns:
            continue
        if dialect == "postgres":
            connection.execute(f"ALTER TABLE license_tiers ADD COLUMN IF NOT EXISTS {name} {ddl}")
        else:
            connection.execute(f"ALTER TABLE license_tiers ADD COLUMN {name} {ddl}")
    plan_columns = _table_columns(connection, "mt_plans", dialect)
    if plan_columns and "tier_id" not in plan_columns:
        if dialect == "postgres":
            connection.execute("ALTER TABLE mt_plans ADD COLUMN IF NOT EXISTS tier_id TEXT")
        else:
            connection.execute("ALTER TABLE mt_plans ADD COLUMN tier_id TEXT")


def _seed_tiers(connection, dialect: str) -> None:
    import json

    tier_columns = _table_columns(connection, "license_tiers", dialect)
    if not tier_columns:
        return
    # feature_denied_json 由 prepare_tier_ladder（007 阶段）按守卫添加；
    # MySQL 全新库上 007 执行时站点表 license_tiers 尚未创建（守卫跳过
    # 加列），而此处 seed 时表已由 CREATE TABLE IF NOT EXISTS 建好但缺列
    # （1054 Unknown column，2026-12-07 实测），幂等补齐后再 INSERT。
    if "feature_denied_json" not in tier_columns:
        connection.execute(
            "ALTER TABLE license_tiers ADD COLUMN feature_denied_json TEXT NOT NULL DEFAULT '[]'"
        )
    connection.execute(
        """INSERT INTO license_tiers
        (id,name,price_cents,currency,scope,features_json,feature_keys_json,feature_denied_json,note,
         min_members,max_members,sort_order)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO NOTHING""",
        (
            "professional", "专业", 5900, "CNY", "individual",
            json.dumps(["800 万 token / 月", "120 RPM · 双密钥", "私有市场与高级工具"], ensure_ascii=False),
            json.dumps(PROFESSIONAL_FEATURE_KEYS, ensure_ascii=False),
            json.dumps(["organization.workspace"], ensure_ascii=False),
            "专业：首版定价 59 元/月，含 800 万 token、120 RPM；可在后台调整",
            None, None, 25,
        ),
    )
    # 只迁移旧占位文案；后台自定义过的 note 原样保留，避免启动时冲掉运营改动。
    for tier_id, (old_note, new_note) in FIRST_VERSION_NOTES.items():
        connection.execute(
            "UPDATE license_tiers SET note=? WHERE id=? AND note=?",
            (new_note, tier_id, old_note),
        )
    for tier_id, limits in TIER_LIMITS.items():
        rpm, concurrency, models, visibility, scope, wallet, key_limit = limits
        connection.execute(
            """UPDATE license_tiers SET rpm=?,max_concurrency=?,allowed_models_json=?,
            asset_visibility_json=?,channel_scope=?,wallet_mode=?,key_limit=? WHERE id=?""",
            (
                rpm, concurrency, json.dumps(models, ensure_ascii=False),
                json.dumps(visibility, ensure_ascii=False), scope, wallet, key_limit, tier_id,
            ),
        )
    if not _table_columns(connection, "mt_plans", dialect):
        return
    for code, name, price_minor, token_quota, edg_quota, tier_id in PLAN_SEED:
        connection.execute(
            """INSERT INTO mt_plans
            (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
             token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
             token_overage_policy,edg_overage_policy,active,updated_at_ms,tier_id)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING""",
            (
                code, SQL_TRUE, name, price_minor, "CNY", token_quota, edg_quota, "month",
                max(NON_NEGATIVE, int(token_quota * SOFT_LIMIT_RATIO)), token_quota, max(NON_NEGATIVE, int(edg_quota * SOFT_LIMIT_RATIO)), edg_quota,
                "reject", "reject", SQL_TRUE, now_ms(), tier_id,
            ),
        )
        connection.execute("UPDATE mt_plans SET tier_id=? WHERE code=?", (tier_id, code))
    connection.execute(
        "UPDATE mt_plans SET tier_id='personal_commercial' WHERE code='cloud_starter'"
    )


def _ensure_account_tables(connection) -> None:
    """邮件模板、签到、星辰与重置卡：幂等新增，老库启动即补齐。"""
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_email_templates (
            kind TEXT PRIMARY KEY,
            subject TEXT NOT NULL,
            body TEXT NOT NULL,
            updated_at_ms BIGINT NOT NULL
        )"""
    )
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_checkins (
            id TEXT PRIMARY KEY,
            org_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            checkin_date TEXT NOT NULL,
            points INTEGER NOT NULL DEFAULT 1,
            created_at_ms BIGINT NOT NULL,
            UNIQUE(org_id, user_id, checkin_date)
        )"""
    )
    # 星辰是「组织积分」，只通过账本增减；签到、套餐赠送、后台补发都走同一张表。
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_star_balances (
            org_id TEXT PRIMARY KEY,
            balance BIGINT NOT NULL DEFAULT 0 CHECK (balance >= 0),
            updated_at_ms BIGINT NOT NULL
        )"""
    )
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_star_ledger (
            id TEXT PRIMARY KEY,
            org_id TEXT NOT NULL,
            delta BIGINT NOT NULL,
            kind TEXT NOT NULL,
            reason TEXT NOT NULL,
            source_id TEXT NOT NULL,
            actor_type TEXT NOT NULL,
            actor_id TEXT NOT NULL,
            created_at_ms BIGINT NOT NULL,
            UNIQUE(org_id, kind, source_id)
        )"""
    )
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_reset_cards (
            id TEXT PRIMARY KEY,
            org_id TEXT NOT NULL,
            code_hash TEXT NOT NULL UNIQUE,
            code_hint TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'issued',
            source TEXT NOT NULL,
            source_id TEXT NOT NULL,
            source_index INTEGER NOT NULL DEFAULT 0,
            reason TEXT NOT NULL DEFAULT '',
            created_by TEXT NOT NULL,
            created_at_ms BIGINT NOT NULL,
            expires_at_ms BIGINT,
            redeemed_at_ms BIGINT,
            redeemed_by TEXT,
            UNIQUE(org_id, source_id, source_index)
        )"""
    )
    try:
        connection.execute("CREATE INDEX IF NOT EXISTS idx_mt_reset_cards_org ON mt_reset_cards(org_id, created_at_ms)")
        connection.execute("CREATE INDEX IF NOT EXISTS idx_mt_star_ledger_org ON mt_star_ledger(org_id, created_at_ms)")
    except Exception:  # noqa: BLE001 - 老库索引已存在时忽略
        pass
    # 充值送：按「单笔实付金额阈值」赠送星辰与重置卡。规则独立成表，
    # 与站点展示活动（campaigns）和折扣活动（mt_campaigns）分开，
    # 避免把「打几折」和「送多少」混进同一行。
    connection.execute(
        """CREATE TABLE IF NOT EXISTS mt_recharge_bonuses (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            min_amount_minor BIGINT NOT NULL CHECK (min_amount_minor > 0),
            bonus_stars BIGINT NOT NULL DEFAULT 0 CHECK (bonus_stars >= 0),
            bonus_cards INTEGER NOT NULL DEFAULT 0 CHECK (bonus_cards >= 0),
            starts_at_ms BIGINT NOT NULL,
            ends_at_ms BIGINT NOT NULL,
            active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
            priority INTEGER NOT NULL DEFAULT 0,
            note TEXT NOT NULL DEFAULT '',
            created_at_ms BIGINT NOT NULL,
            updated_at_ms BIGINT NOT NULL,
            CHECK (ends_at_ms > starts_at_ms)
        )"""
    )
    try:
        connection.execute(
            "CREATE INDEX IF NOT EXISTS idx_mt_recharge_bonuses_window "
            "ON mt_recharge_bonuses(active, starts_at_ms, ends_at_ms)"
        )
    except Exception:  # noqa: BLE001
        pass
    dialect = getattr(connection, "dialect", "sqlite")
    # 充值送规则（2026-11-14）：叠加与单用户上限必须落列，否则后台只能存一个说明性备注。
    # per_user_limit = 0 表示不限次数；非 0 时按活动窗口内该组织的兑换记录计数。
    for name, ddl in (
        ("stackable", "INTEGER NOT NULL DEFAULT 0"),
        ("per_user_limit", "INTEGER NOT NULL DEFAULT 0"),
    ):
        bonus_columns = _table_columns(connection, "mt_recharge_bonuses", dialect)
        if name in bonus_columns:
            continue
        if dialect == "postgres":
            connection.execute(f"ALTER TABLE mt_recharge_bonuses ADD COLUMN IF NOT EXISTS {name} {ddl}")
        else:
            connection.execute(f"ALTER TABLE mt_recharge_bonuses ADD COLUMN {name} {ddl}")
    plan_columns = _table_columns(connection, "mt_plans", getattr(connection, "dialect", "sqlite"))
    if not plan_columns:
        return
    for name, ddl in (
        ("monthly_stars", "BIGINT NOT NULL DEFAULT 0"),
        ("monthly_reset_cards", "INTEGER NOT NULL DEFAULT 0"),
        # 档位权益（2026-11-14）：设备绑定上限与重置卡发放周期都由后台按档位配置。
        # reset_card_period ∈ day/week/month/quarter/year/rolling/once/none；
        # reset_card_interval：自然周期=每 N 个周期发一次，rolling=每 N 天一个窗口。
        ("max_devices", "INTEGER NOT NULL DEFAULT 1"),
        ("reset_card_period", "TEXT NOT NULL DEFAULT 'month'"),
        ("reset_card_interval", "INTEGER NOT NULL DEFAULT 1"),
        # 设备超限处置：reject=拒绝新绑定；evict_oldest=自动吊销最早绑定的一台。
        ("device_limit_policy", "TEXT NOT NULL DEFAULT 'reject'"),
    ):
        if name in plan_columns:
            continue
        if dialect == "postgres":
            connection.execute(f"ALTER TABLE mt_plans ADD COLUMN IF NOT EXISTS {name} {ddl}")
        else:
            connection.execute(f"ALTER TABLE mt_plans ADD COLUMN {name} {ddl}")


def seed_billing(connection) -> None:
    dialect = getattr(connection, "dialect", "sqlite")
    _seed_feature_catalog(connection, now_ms())
    _ensure_tier_columns(connection, dialect)
    _seed_tiers(connection, dialect)
    _ensure_account_tables(connection)
    # 权益唯一真源是 license_tiers.feature_keys_json；每次启动把 mt_plans 的
    # features_json 缓存对齐，历史脏值或手工改档后不会留下第二套答案。
    from app.billing.features import sync_plan_features

    if _table_columns(connection, "license_tiers", dialect):
        for tier in connection.execute("SELECT id FROM license_tiers").fetchall():
            sync_plan_features(connection, _value(tier, "id"))
