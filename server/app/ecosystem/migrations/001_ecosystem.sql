-- 生态市场（Ecosystem）持久层。
-- 设计边界：
--   1) 免费内容使用外部链接；收费应用、设计稿与作品使用权益保护的私有包；
--   2) 购买前必须留下协议同意证据（版本 + 正文哈希 + 上下文 + 时间）；
--   3) 积分与余额只通过账本变更，禁止直接 UPDATE 余额；
--   4) 所有金额单位为分，积分与货币兑换比例由 eco_settings 单一真源提供。

CREATE TABLE IF NOT EXISTS eco_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS eco_agreements (
    code TEXT NOT NULL,
    version TEXT NOT NULL,
    title TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL,
    body_sha256 TEXT NOT NULL,
    context_json TEXT NOT NULL DEFAULT '[]',
    effective_at TEXT NOT NULL,
    retired_at TEXT,
    PRIMARY KEY (code, version)
);

CREATE TABLE IF NOT EXISTS eco_agreement_acceptances (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL DEFAULT '',
    agreement_code TEXT NOT NULL,
    agreement_version TEXT NOT NULL,
    body_sha256 TEXT NOT NULL,
    context TEXT NOT NULL,
    evidence_json TEXT NOT NULL DEFAULT '{}',
    accepted_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_eco_accept_user
    ON eco_agreement_acceptances (user_id, agreement_code, accepted_at DESC);
CREATE INDEX IF NOT EXISTS idx_eco_accept_email
    ON eco_agreement_acceptances (email, agreement_code, accepted_at DESC);

CREATE TABLE IF NOT EXISTS eco_creators (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'individual',
    status TEXT NOT NULL DEFAULT 'pending',
    country TEXT NOT NULL DEFAULT 'CN',
    payout_method TEXT NOT NULL DEFAULT '',
    payout_account_masked TEXT NOT NULL DEFAULT '',
    tax_id_masked TEXT NOT NULL DEFAULT '',
    commission_bps INTEGER NOT NULL DEFAULT 2000,
    rating REAL NOT NULL DEFAULT 0,
    sales_count INTEGER NOT NULL DEFAULT 0,
    verified_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS eco_listings (
    id TEXT PRIMARY KEY,
    creator_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    summary TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    cover_style TEXT NOT NULL DEFAULT 'aurora',
    tags_json TEXT NOT NULL DEFAULT '[]',
    external_url TEXT NOT NULL,
    preview_url TEXT NOT NULL DEFAULT '',
    license_terms TEXT NOT NULL DEFAULT 'personal',
    pricing_model TEXT NOT NULL DEFAULT 'one_time',
    price_cents INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY',
    iap_json TEXT NOT NULL DEFAULT '{}',
    game_json TEXT NOT NULL DEFAULT '{}',
    work_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'draft',
    featured INTEGER NOT NULL DEFAULT 0,
    is_demo INTEGER NOT NULL DEFAULT 0,
    rating REAL NOT NULL DEFAULT 0,
    rating_count INTEGER NOT NULL DEFAULT 0,
    sales_count INTEGER NOT NULL DEFAULT 0,
    version TEXT NOT NULL DEFAULT '1.0.0',
    min_client TEXT NOT NULL DEFAULT '0.0.0',
    sha256 TEXT NOT NULL DEFAULT '',
    size_bytes INTEGER NOT NULL DEFAULT 0,
    delivery_mode TEXT NOT NULL DEFAULT 'local',
    package_name TEXT NOT NULL DEFAULT '',
    published_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_eco_listings_kind
    ON eco_listings (status, kind, featured DESC, published_at DESC);
CREATE INDEX IF NOT EXISTS idx_eco_listings_creator
    ON eco_listings (creator_id, created_at DESC);

CREATE TABLE IF NOT EXISTS eco_listing_versions (
    id TEXT PRIMARY KEY,
    listing_id TEXT NOT NULL,
    version TEXT NOT NULL,
    changelog TEXT NOT NULL DEFAULT '',
    external_url TEXT NOT NULL,
    sha256 TEXT NOT NULL DEFAULT '',
    size_bytes INTEGER NOT NULL DEFAULT 0,
    min_client TEXT NOT NULL DEFAULT '0.0.0',
    created_at TEXT NOT NULL,
    UNIQUE (listing_id, version)
);

CREATE TABLE IF NOT EXISTS eco_orders (
    id TEXT PRIMARY KEY,
    listing_id TEXT NOT NULL,
    buyer_user_id TEXT NOT NULL DEFAULT '',
    buyer_email TEXT NOT NULL,
    quantity INTEGER NOT NULL DEFAULT 1,
    list_price_cents INTEGER NOT NULL DEFAULT 0,
    amount_cents INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'CNY',
    status TEXT NOT NULL DEFAULT 'created',
    payment_provider TEXT NOT NULL DEFAULT '',
    idempotency_key TEXT NOT NULL DEFAULT '',
    consent_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    paid_at TEXT,
    refunded_at TEXT,
    revoked_reason TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_eco_orders_buyer
    ON eco_orders (buyer_user_id, created_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_eco_orders_listing
    ON eco_orders (listing_id, created_at DESC, id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_eco_orders_idempotency
    ON eco_orders (buyer_user_id, idempotency_key)
    WHERE idempotency_key <> '';

CREATE TABLE IF NOT EXISTS eco_entitlements (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL,
    listing_id TEXT NOT NULL,
    buyer_user_id TEXT NOT NULL,
    buyer_email TEXT NOT NULL,
    license_key TEXT NOT NULL UNIQUE,
    license_scope TEXT NOT NULL DEFAULT 'personal',
    seats INTEGER NOT NULL DEFAULT 1,
    max_devices INTEGER NOT NULL DEFAULT 3,
    status TEXT NOT NULL DEFAULT 'active',
    install_plan_json TEXT NOT NULL DEFAULT '{}',
    issued_at TEXT NOT NULL,
    revoked_at TEXT,
    used_seconds INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_eco_entitlements_buyer
    ON eco_entitlements (buyer_user_id, status, issued_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_eco_entitlements_listing
    ON eco_entitlements (listing_id, status, issued_at DESC);

CREATE TABLE IF NOT EXISTS eco_wallets (
    user_id TEXT PRIMARY KEY,
    email TEXT NOT NULL DEFAULT '',
    points INTEGER NOT NULL DEFAULT 0,
    credits_cents INTEGER NOT NULL DEFAULT 0,
    lifetime_points INTEGER NOT NULL DEFAULT 0,
    lifetime_credits_cents INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS eco_wallet_ledger (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    points_delta INTEGER NOT NULL DEFAULT 0,
    credits_delta_cents INTEGER NOT NULL DEFAULT 0,
    amount_minor INTEGER NOT NULL DEFAULT 0,
    ref TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_eco_wallet_ledger_user
    ON eco_wallet_ledger (user_id, created_at DESC, id);

CREATE TABLE IF NOT EXISTS eco_game_runs (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    listing_id TEXT NOT NULL,
    map_code TEXT NOT NULL,
    tier TEXT NOT NULL,
    entry_points INTEGER NOT NULL,
    result TEXT NOT NULL DEFAULT 'pending',
    extracted INTEGER NOT NULL DEFAULT 0,
    kills INTEGER NOT NULL DEFAULT 0,
    headshots INTEGER NOT NULL DEFAULT 0,
    loot_value INTEGER NOT NULL DEFAULT 0,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    points_awarded INTEGER NOT NULL DEFAULT 0,
    credits_awarded_cents INTEGER NOT NULL DEFAULT 0,
    integrity_score INTEGER NOT NULL DEFAULT 100,
    flags_json TEXT NOT NULL DEFAULT '[]',
    proof_hash TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    settled_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_eco_game_runs_user
    ON eco_game_runs (user_id, created_at DESC, id);

CREATE TABLE IF NOT EXISTS eco_reviews (
    id TEXT PRIMARY KEY,
    listing_id TEXT NOT NULL,
    order_id TEXT NOT NULL DEFAULT '',
    user_id TEXT NOT NULL,
    display_name TEXT NOT NULL DEFAULT '',
    rating INTEGER NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    -- 先审后发：新评价默认待审，只有后台批准后才会进入公开列表。
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_eco_reviews_listing
    ON eco_reviews (listing_id, status, created_at DESC);

CREATE TABLE IF NOT EXISTS eco_moderation_events (
    id TEXT PRIMARY KEY,
    listing_id TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS eco_payouts (
    id TEXT PRIMARY KEY,
    creator_id TEXT NOT NULL,
    period TEXT NOT NULL,
    gross_cents INTEGER NOT NULL DEFAULT 0,
    commission_bps INTEGER NOT NULL DEFAULT 0,
    net_cents INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL,
    settled_at TEXT
);

-- ---------------------------------------------------------------------------
-- 协议种子：正文哈希在迁移器里按真实正文重算，不使用占位值。
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO eco_agreements
    (code, version, title, summary, body, body_sha256, context_json, effective_at)
VALUES
('user', '2026-11-21', 'Marguerite 账户与平台使用协议',
 '注册、登录、账户安全、禁止行为与平台责任边界。',
 '一、账户与身份：你须提供真实可用的邮箱并自行保管登录凭据；账户下的购买、发布、结算与积分变动视为你本人行为。二、使用边界：不得利用平台从事违法、侵权、诈骗、恶意软件分发、绕过授权或攻击他人系统的行为。三、服务变更：平台可因安全、合规或产品迭代调整功能，重大不利变更须提前公告。四、责任限制：平台按现状提供服务，不对第三方外部链接的可用性、完整性作担保。五、争议解决：适用中华人民共和国法律，争议由平台运营地有管辖权的人民法院处理。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["register","purchase","publish","game"]', '2026-11-21T00:00:00+08:00'),

('privacy', '2026-11-21', '个人信息保护与数据处理说明',
 '收集范围、用途、保存期限、共享边界与用户权利。',
 '一、收集范围：邮箱、显示名、登录会话、设备标识、订单与积分账本、必要的安全审计日志。二、用途：身份验证、交付数字商品、反作弊与风控、客服与争议处理。三、最小化：不收集与上述目的无关的通讯录、相册、精确位置。四、共享：除法定情形或交付所必需（支付、邮件、对象存储）外不向第三方提供；外部链接由你自行决定是否访问。五、保存：账户存续期间保存；注销后按法定留存期删除或匿名化。六、权利：你可请求查询、更正、导出、删除个人信息。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["register","purchase","publish","game"]', '2026-11-21T00:00:00+08:00'),

('buyer', '2026-11-21', '买家服务协议与数字商品交付规则',
 '交付方式、许可范围、退款条件、外部链接风险与售后。',
 '一、交付：作品与游戏采用外部链接交付，平台在订单支付成功后发放许可并同步到桌面端；作者须保证链接在售期内有效。二、许可范围：除商品页另有说明，默认授予个人、非独占、不可转售的使用许可，最多 3 台设备激活。三、退款：未使用且支付后 7 日内可申请全额退款；已产生实质使用（累计超过 2 小时或已消耗内购/积分）不支持无理由退款；商品与描述严重不符、链接长期不可用或含恶意代码的，平台可强制退款并下架。四、风险提示：外部链接由作者托管，下载前请核对哈希与来源；平台不存储、不转存、不代为分发文件。五、售后：作者须在 7 日内响应质量问题；平台在作者失联时可介入下架与退款。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["purchase","game"]', '2026-11-21T00:00:00+08:00'),

('seller', '2026-11-21', '创作者与卖家协议',
 '发布资质、内容合规、外部链接义务、分成结算与违约责任。',
 '一、资质：你须年满 18 周岁或取得监护人同意，并保证对上传/链接的内容拥有完整权利或合法授权。二、内容合规：禁止 malware、盗版素材、仇恨与歧视、色情、赌博、侵犯隐私、规避授权、虚假宣传。三、外部链接：你自行托管文件并对可用性、完整性、哈希一致性负责；平台不提供存储与转存。四、分成：默认平台服务费 20%，创作者 80%；结算周期为交易完成且无争议后 T+7。五、违约：出现侵权、恶意代码、刷单、诱导站外交易或拒不履约时，平台可下架、冻结结算、追偿并移交监管。六、税务：你自行承担因收入产生的税费并配合平台完成必要的身份与税务核验。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["publish"]', '2026-11-21T00:00:00+08:00'),

('license', '2026-11-21', '数字商品许可与桌面端激活规则',
 '许可令牌、设备绑定、离线宽限、更新与吊销。',
 '一、许可：每个订单签发一枚许可令牌，绑定购买账户与设备指纹，默认最多 3 台设备。二、激活：桌面端联网激活后可离线使用 7 日，超期需重新校验；设备变更可在个人中心解绑。三、更新：许可覆盖同一主版本的更新；跨主版本升级是否收费以商品页为准。四、禁止：不得共享许可、批量注册、绕过设备校验、逆向许可协议。五、吊销：退款、拒付、侵权投诉成立或检测到欺诈时许可立即失效。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["purchase","game"]', '2026-11-21T00:00:00+08:00'),

('refund', '2026-11-21', '退款、争议与拒付处理规则',
 '退款窗口、使用计量、争议举证、拒付后果。',
 '一、窗口：支付后 7 日内且未实质使用可申请无理由退款；游戏类以单次进入即视为开始使用。二、计量：平台以许可激活、运行时长、内购消耗与下载记录作为使用证据。三、争议：买卖双方须在 7 日内提交订单号、问题描述与可验证证据；平台依据日志、哈希与第三方链接状态作出处理。四、拒付：恶意拒付将冻结账户、吊销许可并保留追偿权利。五、处理时限：平台在收到完整材料后 5 个工作日内给出结论。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["purchase","game"]', '2026-11-21T00:00:00+08:00'),

('game', '2026-11-21', '游戏专区与积分经济规则',
 '免费/内购/买断、积分入场、产出上限、反作弊与封禁。',
 '一、商品形态：游戏可分免费、内购、买断三种；内购须在商品页明示项目与价格。二、积分入场：不同地图与难度消耗不同积分，难度越高，人机强度、收益比例与同场人数上限越高。三、产出：积分与游戏货币的产出受单局上限、每日上限与难度系数约束；积分可兑换游戏货币，游戏货币可兑换积分，兑换存在双向价差与每日限额。四、反作弊：平台校验单局时长、击杀效率、收益比例、重复结算与客户端完整性；异常对局不计收益并进入复核。五、封禁：刷分、脚本、篡改客户端、团伙套利可导致积分清零、账户封禁与许可吊销。六、未成年人：未成年人应在监护人同意与时限管理下使用。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["game"]', '2026-11-21T00:00:00+08:00'),

('ip', '2026-11-21', '知识产权与侵权投诉规则',
 '权属声明、授权链、投诉材料、下架与反通知。',
 '一、权属：创作者保留其作品著作权，授予平台展示、推广、交付与必要的技术处理许可。二、授权链：使用第三方素材、模型、字体、音乐须提供可核验授权；AI 生成内容须说明工具与人工修改程度。三、投诉：权利人可提交权属证明、侵权链接与联系方式，平台在 48 小时内初核并视情况先行下架。四、反通知：创作者可提交不侵权说明与授权证据申请恢复。五、重复侵权：同一创作者累计两次成立将永久关闭发布权限。',
 '0000000000000000000000000000000000000000000000000000000000000000', '["publish","purchase"]', '2026-11-21T00:00:00+08:00');

-- ---------------------------------------------------------------------------
-- 经济参数单一真源
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO eco_settings (key, value_json, updated_at) VALUES
('economy', '{"points_per_cny":100,"credit_to_points_bps":10000,"daily_exchange_cap_credits_cents":50000,"game_daily_earn_cap_points":3000,"refund_window_days":7,"refund_usage_seconds":7200,"platform_commission_bps":2000,"creator_share_bps":8000,"settlement_days":7,"exchange_min_credits_cents":100,"exchange_daily_operations":20,"game_max_points_per_run_multiplier":1,"game_max_points_per_run_flat":200,"game_credit_award_bps":0,"game_min_duration_seconds":60,"game_max_kill_rate_per_min":10,"game_max_loot_per_kill":100000,"game_max_kills":40,"game_max_duration_seconds":7200,"game_max_loot_value":2000000}', '2026-11-21T00:00:00+08:00'),
('game_maps', '{"maps":[{"code":"desert","name":"沙漠城镇","tiers":[{"tier":"scout","name":"侦察","entry_points":0,"bot_damage_bp":8000,"payout_bp":8000,"max_players":12},{"tier":"raid","name":"突袭","entry_points":200,"bot_damage_bp":11000,"payout_bp":12000,"max_players":18},{"tier":"abyss","name":"深渊","entry_points":800,"bot_damage_bp":15000,"payout_bp":18000,"max_players":24}]},{"code":"spacebase","name":"航天基地","tiers":[{"tier":"scout","name":"侦察","entry_points":50,"bot_damage_bp":8500,"payout_bp":9000,"max_players":12},{"tier":"raid","name":"突袭","entry_points":300,"bot_damage_bp":12000,"payout_bp":14000,"max_players":18},{"tier":"abyss","name":"深渊","entry_points":1000,"bot_damage_bp":16000,"payout_bp":20000,"max_players":24}]}]}', '2026-11-21T00:00:00+08:00');

-- ---------------------------------------------------------------------------
-- 商品目录不预置任何演示数据：空目录由前端显示空态，真实商品只能通过
-- 创作者发布 + 后台审核产生。历史库里的 demo-studio / example.com 占位行
-- 由 migrate_ecosystem() 的清理步骤删除。
-- ---------------------------------------------------------------------------
