-- 玛格丽特桌面端市场（Marguerite Marketplace）持久层。
-- 所有表以 market_ 前缀，迁移幂等；金额一律用「分」，时间一律 ISO8601 +08:00。

CREATE TABLE IF NOT EXISTS market_settings (
    id TEXT PRIMARY KEY,
    platform_bps INTEGER NOT NULL DEFAULT 3000,
    license_ttl_days INTEGER NOT NULL DEFAULT 14,
    default_offline_grace_days INTEGER NOT NULL DEFAULT 7,
    distribution_enabled INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    updated_by TEXT NOT NULL DEFAULT 'system',
    CHECK (platform_bps BETWEEN 0 AND 10000)
);

CREATE TABLE IF NOT EXISTS market_authors (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('individual', 'team', 'organization')),
    display_name TEXT NOT NULL,
    legal_name TEXT NOT NULL,
    contact_email TEXT NOT NULL COLLATE NOCASE UNIQUE,
    phone TEXT NOT NULL DEFAULT '',
    country TEXT NOT NULL DEFAULT 'CN',
    id_type TEXT NOT NULL DEFAULT '',
    id_last4 TEXT NOT NULL DEFAULT '',
    payout_ref TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    created_at TEXT NOT NULL,
    verified_at TEXT
);

CREATE TABLE IF NOT EXISTS market_author_tokens (
    id TEXT PRIMARY KEY,
    author_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    revoked_at TEXT,
    FOREIGN KEY (author_id) REFERENCES market_authors(id)
);

CREATE INDEX IF NOT EXISTS idx_market_author_tokens_author
    ON market_author_tokens (author_id, revoked_at);

CREATE TABLE IF NOT EXISTS market_agreement_versions (
    code TEXT NOT NULL,
    version TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    body_sha256 TEXT NOT NULL CHECK (length(body_sha256) = 64),
    effective_at TEXT NOT NULL,
    retired_at TEXT,
    PRIMARY KEY (code, version)
);

CREATE TABLE IF NOT EXISTS market_agreement_signatures (
    id TEXT PRIMARY KEY,
    author_id TEXT NOT NULL,
    code TEXT NOT NULL,
    version TEXT NOT NULL,
    signer_name TEXT NOT NULL,
    body_sha256 TEXT NOT NULL CHECK (length(body_sha256) = 64),
    evidence_sha256 TEXT NOT NULL CHECK (length(evidence_sha256) = 64),
    signed_at TEXT NOT NULL,
    ip_hash TEXT NOT NULL,
    ua_hash TEXT NOT NULL,
    UNIQUE (author_id, code, version),
    FOREIGN KEY (author_id) REFERENCES market_authors(id),
    FOREIGN KEY (code, version) REFERENCES market_agreement_versions(code, version)
);

CREATE INDEX IF NOT EXISTS idx_market_signatures_author
    ON market_agreement_signatures (author_id, code, version);

CREATE TABLE IF NOT EXISTS market_products (
    id TEXT PRIMARY KEY,
    author_id TEXT NOT NULL,
    slot TEXT NOT NULL CHECK (slot IN (
        'skill', 'tool', 'mcp', 'agent', 'agent_team', 'connector',
        'theme', 'desktop_build', 'desktop_source'
    )),
    title TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    license_mode TEXT NOT NULL DEFAULT 'third_party' CHECK (license_mode IN ('official', 'third_party')),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN (
        'draft', 'pending_review', 'approved', 'rejected', 'published', 'delisted'
    )),
    current_version TEXT,
    reject_reason_code TEXT NOT NULL DEFAULT '',
    reject_note TEXT NOT NULL DEFAULT '',
    rejected_at TEXT,
    submitted_at TEXT,
    approved_at TEXT,
    published_at TEXT,
    first_published_at TEXT,
    delisted_at TEXT,
    delist_reason TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    FOREIGN KEY (author_id) REFERENCES market_authors(id)
);

CREATE INDEX IF NOT EXISTS idx_market_products_status
    ON market_products (status, updated_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_market_products_author
    ON market_products (author_id, created_at DESC, id);

CREATE TABLE IF NOT EXISTS market_product_versions (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL,
    version TEXT NOT NULL,
    original_filename TEXT NOT NULL,
    stored_filename TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    changelog TEXT NOT NULL DEFAULT '',
    min_client TEXT NOT NULL DEFAULT '0.0.0',
    scan_status TEXT NOT NULL DEFAULT 'passed',
    created_at TEXT NOT NULL,
    UNIQUE (product_id, version),
    FOREIGN KEY (product_id) REFERENCES market_products(id)
);

CREATE TABLE IF NOT EXISTS market_product_materials (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    original_filename TEXT NOT NULL,
    stored_filename TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    note TEXT NOT NULL DEFAULT '',
    filed_at TEXT NOT NULL,
    UNIQUE (product_id, kind),
    FOREIGN KEY (product_id) REFERENCES market_products(id)
);

CREATE TABLE IF NOT EXISTS market_review_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    product_id TEXT NOT NULL,
    at TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN (
        'submit', 'approve', 'reject', 'publish', 'delist', 'appeal_accept', 'appeal_deny'
    )),
    from_status TEXT NOT NULL,
    to_status TEXT NOT NULL,
    reason_code TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (product_id) REFERENCES market_products(id)
);

CREATE INDEX IF NOT EXISTS idx_market_review_events_product
    ON market_review_events (product_id, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS market_appeals (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    review_event_id INTEGER NOT NULL,
    statement TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'denied')),
    created_at TEXT NOT NULL,
    decided_at TEXT,
    decided_by TEXT NOT NULL DEFAULT '',
    decision_note TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (product_id) REFERENCES market_products(id),
    FOREIGN KEY (author_id) REFERENCES market_authors(id)
);

CREATE TABLE IF NOT EXISTS market_tiers (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    price_cents INTEGER NOT NULL CHECK (price_cents >= 0),
    currency TEXT NOT NULL DEFAULT 'CNY',
    license_scope TEXT NOT NULL DEFAULT 'personal' CHECK (license_scope IN ('personal', 'team', 'enterprise')),
    seats INTEGER NOT NULL DEFAULT 1 CHECK (seats >= 1),
    max_devices INTEGER NOT NULL DEFAULT 1 CHECK (max_devices >= 1),
    transferable INTEGER NOT NULL DEFAULT 0,
    resale_allowed INTEGER NOT NULL DEFAULT 0,
    share_bps INTEGER NOT NULL CHECK (share_bps BETWEEN 0 AND 10000),
    features_json TEXT NOT NULL DEFAULT '[]',
    model_grants_json TEXT NOT NULL DEFAULT '[]',
    offline_grace_seconds INTEGER NOT NULL DEFAULT 604800 CHECK (offline_grace_seconds >= 0),
    watermark_level TEXT NOT NULL DEFAULT 'standard' CHECK (watermark_level IN ('none', 'standard', 'aggressive')),
    created_at TEXT NOT NULL,
    UNIQUE (product_id, code),
    FOREIGN KEY (product_id) REFERENCES market_products(id)
);

CREATE TABLE IF NOT EXISTS market_perks (
    id TEXT PRIMARY KEY,
    tier_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('consumable', 'entitlement')),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity >= 1),
    validity_days INTEGER NOT NULL DEFAULT 0 CHECK (validity_days >= 0),
    note TEXT NOT NULL DEFAULT '',
    UNIQUE (tier_id, code),
    FOREIGN KEY (tier_id) REFERENCES market_tiers(id)
);

CREATE TABLE IF NOT EXISTS market_orders (
    id TEXT PRIMARY KEY,
    order_no TEXT NOT NULL UNIQUE,
    author_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    tier_id TEXT NOT NULL,
    buyer_email TEXT NOT NULL COLLATE NOCASE,
    amount_cents INTEGER NOT NULL CHECK (amount_cents >= 0),
    currency VARCHAR(8) NOT NULL DEFAULT 'CNY',
    status VARCHAR(32) NOT NULL DEFAULT 'created' CHECK (status IN ('created', 'paid', 'refunded', 'canceled')),
    provider VARCHAR(32) NOT NULL DEFAULT 'sandbox',
    idempotency_key TEXT NOT NULL,
    created_at TEXT NOT NULL,
    paid_at TEXT,
    refunded_at TEXT,
    refund_reason VARCHAR(500) NOT NULL DEFAULT '',
    refund_requested_at TEXT,
    refund_request_note VARCHAR(500) NOT NULL DEFAULT '',
    UNIQUE (buyer_email, idempotency_key),
    FOREIGN KEY (product_id) REFERENCES market_products(id),
    FOREIGN KEY (tier_id) REFERENCES market_tiers(id)
);

CREATE INDEX IF NOT EXISTS idx_market_orders_product ON market_orders (product_id, created_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_market_orders_author ON market_orders (author_id, created_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_market_orders_buyer ON market_orders (buyer_email, created_at DESC, id);

CREATE TABLE IF NOT EXISTS market_order_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id TEXT NOT NULL,
    at TEXT NOT NULL,
    action TEXT NOT NULL,
    actor TEXT NOT NULL,
    detail_json TEXT NOT NULL DEFAULT '{}',
    FOREIGN KEY (order_id) REFERENCES market_orders(id)
);

CREATE INDEX IF NOT EXISTS idx_market_order_events_order
    ON market_order_events (order_id, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS market_ledger_entries (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    entry_type TEXT NOT NULL CHECK (entry_type IN ('sale', 'refund')),
    gross_cents INTEGER NOT NULL,
    platform_fee_cents INTEGER NOT NULL,
    author_share_cents INTEGER NOT NULL,
    currency TEXT NOT NULL DEFAULT 'CNY',
    at TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (order_id) REFERENCES market_orders(id)
);

CREATE INDEX IF NOT EXISTS idx_market_ledger_product ON market_ledger_entries (product_id, at, id);
CREATE INDEX IF NOT EXISTS idx_market_ledger_author ON market_ledger_entries (author_id, at, id);
CREATE INDEX IF NOT EXISTS idx_market_ledger_order ON market_ledger_entries (order_id);

CREATE TABLE IF NOT EXISTS market_grant_ledger (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    tier_id TEXT NOT NULL,
    buyer_email TEXT NOT NULL COLLATE NOCASE,
    perk_code TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('consumable', 'entitlement')),
    name TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK (quantity >= 1),
    remaining INTEGER NOT NULL CHECK (remaining >= 0),
    validity_days INTEGER NOT NULL DEFAULT 0,
    granted_at TEXT NOT NULL,
    expires_at TEXT,
    revoked_at TEXT,
    FOREIGN KEY (order_id) REFERENCES market_orders(id)
);

CREATE INDEX IF NOT EXISTS idx_market_grants_order ON market_grant_ledger (order_id, kind);

CREATE TABLE IF NOT EXISTS market_grant_consumptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    grant_id TEXT NOT NULL,
    at TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK (quantity >= 1),
    device_hash TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (grant_id) REFERENCES market_grant_ledger(id)
);

CREATE TABLE IF NOT EXISTS market_licenses (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL UNIQUE,
    product_id TEXT NOT NULL,
    tier_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    buyer_email TEXT NOT NULL COLLATE NOCASE,
    status VARCHAR(32) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked', 'suspended')),
    license_key_id VARCHAR(191) NOT NULL DEFAULT '',
    version VARCHAR(191) NOT NULL DEFAULT '',
    bound_device_hash TEXT,
    max_devices INTEGER NOT NULL DEFAULT 1,
    issued_at TEXT NOT NULL,
    revoked_at TEXT,
    revoke_reason VARCHAR(500) NOT NULL DEFAULT '',
    suspicion_count INTEGER NOT NULL DEFAULT 0,
    last_token_at TEXT,
    FOREIGN KEY (order_id) REFERENCES market_orders(id)
);

CREATE INDEX IF NOT EXISTS idx_market_licenses_product ON market_licenses (product_id, status, issued_at DESC, id);
CREATE INDEX IF NOT EXISTS idx_market_licenses_buyer ON market_licenses (buyer_email, status, issued_at DESC, id);

CREATE TABLE IF NOT EXISTS market_buyer_tokens (
    id TEXT PRIMARY KEY,
    buyer_email TEXT NOT NULL COLLATE NOCASE,
    token_hash TEXT NOT NULL UNIQUE,
    -- 空 = 已验证站点会话的账号级令牌；非空 = 仅限该订单的匿名下单令牌。
    order_id VARCHAR(191) NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    revoked_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_market_buyer_tokens_email
    ON market_buyer_tokens (buyer_email, created_at DESC);

CREATE TABLE IF NOT EXISTS market_license_activations (
    id TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    device_hash TEXT NOT NULL,
    device_name TEXT NOT NULL DEFAULT '',
    client_version TEXT NOT NULL DEFAULT '',
    activated_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    revoked_at TEXT,
    UNIQUE (license_id, device_hash),
    FOREIGN KEY (license_id) REFERENCES market_licenses(id)
);

CREATE INDEX IF NOT EXISTS idx_market_activations_device ON market_license_activations (device_hash, revoked_at);

CREATE TABLE IF NOT EXISTS market_license_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    license_id TEXT NOT NULL,
    at TEXT NOT NULL,
    action TEXT NOT NULL,
    device_hash TEXT NOT NULL DEFAULT '',
    client_version TEXT NOT NULL DEFAULT '',
    result TEXT NOT NULL,
    reason_code TEXT NOT NULL DEFAULT '',
    detail_json TEXT NOT NULL DEFAULT '{}',
    FOREIGN KEY (license_id) REFERENCES market_licenses(id)
);

CREATE INDEX IF NOT EXISTS idx_market_license_events_license
    ON market_license_events (license_id, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS market_watermarks (
    id TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    order_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    watermark_code TEXT NOT NULL,
    buyer_fingerprint TEXT NOT NULL,
    manifest_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (license_id) REFERENCES market_licenses(id)
);

CREATE INDEX IF NOT EXISTS idx_market_watermarks_code ON market_watermarks (watermark_code);

CREATE TABLE IF NOT EXISTS market_models (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    vendor TEXT NOT NULL,
    region TEXT NOT NULL CHECK (region IN ('cn', 'global')),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'preview', 'retired')),
    note TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS market_model_unlocks (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL,
    license_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    tier_id TEXT NOT NULL,
    model_id TEXT NOT NULL,
    unlocked_at TEXT NOT NULL,
    revoked_at TEXT,
    UNIQUE (license_id, model_id),
    FOREIGN KEY (license_id) REFERENCES market_licenses(id),
    FOREIGN KEY (model_id) REFERENCES market_models(id)
);

CREATE INDEX IF NOT EXISTS idx_market_unlocks_license ON market_model_unlocks (license_id, revoked_at);

CREATE TABLE IF NOT EXISTS market_devices (
    id TEXT PRIMARY KEY,
    device_hash TEXT NOT NULL UNIQUE,
    device_name TEXT NOT NULL DEFAULT '',
    client_version TEXT NOT NULL DEFAULT '',
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS market_device_tokens (
    id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    revoked_at TEXT,
    FOREIGN KEY (device_id) REFERENCES market_devices(id)
);

CREATE INDEX IF NOT EXISTS idx_market_device_tokens_device
    ON market_device_tokens (device_id, revoked_at);

CREATE TABLE IF NOT EXISTS market_integrity_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    license_id TEXT NOT NULL,
    at TEXT NOT NULL,
    device_hash TEXT NOT NULL DEFAULT '',
    signature_ok INTEGER NOT NULL DEFAULT 0,
    tamper_flags_json TEXT NOT NULL DEFAULT '[]',
    client_version TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    FOREIGN KEY (license_id) REFERENCES market_licenses(id)
);

CREATE TABLE IF NOT EXISTS market_update_channels (
    id TEXT PRIMARY KEY,
    min_client TEXT NOT NULL DEFAULT '0.0.0',
    hard_floor TEXT NOT NULL DEFAULT '0.0.0',
    deadline TEXT,
    policy_note TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL,
    updated_by TEXT NOT NULL DEFAULT 'system'
);

CREATE TABLE IF NOT EXISTS market_relay_channels (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    region TEXT NOT NULL DEFAULT 'cn',
    upstream_ref TEXT NOT NULL DEFAULT '',
    credential_ref TEXT NOT NULL DEFAULT '',
    owner_provided INTEGER NOT NULL DEFAULT 1,
    enabled INTEGER NOT NULL DEFAULT 1,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS market_relay_settings (
    id TEXT PRIMARY KEY,
    relay_enabled INTEGER NOT NULL DEFAULT 0,
    require_license INTEGER NOT NULL DEFAULT 1,
    block_reverse_proxy INTEGER NOT NULL DEFAULT 1,
    audit_only INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL,
    updated_by TEXT NOT NULL DEFAULT 'system'
);

-- 追加型表的防篡改：签署、审核、订单事件、分账、许可事件、水印、赠品消耗、完整性事件只允许插入。
CREATE TRIGGER IF NOT EXISTS market_agreement_signatures_no_update
BEFORE UPDATE ON market_agreement_signatures
BEGIN SELECT RAISE(ABORT, 'market_agreement_signatures is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_agreement_signatures_no_delete
BEFORE DELETE ON market_agreement_signatures
BEGIN SELECT RAISE(ABORT, 'market_agreement_signatures is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_review_events_no_update
BEFORE UPDATE ON market_review_events
BEGIN SELECT RAISE(ABORT, 'market_review_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_review_events_no_delete
BEFORE DELETE ON market_review_events
BEGIN SELECT RAISE(ABORT, 'market_review_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_order_events_no_update
BEFORE UPDATE ON market_order_events
BEGIN SELECT RAISE(ABORT, 'market_order_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_order_events_no_delete
BEFORE DELETE ON market_order_events
BEGIN SELECT RAISE(ABORT, 'market_order_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_ledger_entries_no_update
BEFORE UPDATE ON market_ledger_entries
BEGIN SELECT RAISE(ABORT, 'market_ledger_entries is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_ledger_entries_no_delete
BEFORE DELETE ON market_ledger_entries
BEGIN SELECT RAISE(ABORT, 'market_ledger_entries is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_license_events_no_update
BEFORE UPDATE ON market_license_events
BEGIN SELECT RAISE(ABORT, 'market_license_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_license_events_no_delete
BEFORE DELETE ON market_license_events
BEGIN SELECT RAISE(ABORT, 'market_license_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_watermarks_no_update
BEFORE UPDATE ON market_watermarks
BEGIN SELECT RAISE(ABORT, 'market_watermarks is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_watermarks_no_delete
BEFORE DELETE ON market_watermarks
BEGIN SELECT RAISE(ABORT, 'market_watermarks is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_grant_consumptions_no_update
BEFORE UPDATE ON market_grant_consumptions
BEGIN SELECT RAISE(ABORT, 'market_grant_consumptions is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_grant_consumptions_no_delete
BEFORE DELETE ON market_grant_consumptions
BEGIN SELECT RAISE(ABORT, 'market_grant_consumptions is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_integrity_events_no_update
BEFORE UPDATE ON market_integrity_events
BEGIN SELECT RAISE(ABORT, 'market_integrity_events is append-only'); END;

CREATE TRIGGER IF NOT EXISTS market_integrity_events_no_delete
BEFORE DELETE ON market_integrity_events
BEGIN SELECT RAISE(ABORT, 'market_integrity_events is append-only'); END;

-- ---------------------------------------------------------------------------
-- 种子：协议版本（五类强制签署）
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO market_agreement_versions (code, version, title, body, body_sha256, effective_at)
VALUES (
    'security', '1.0', '安全协议',
    '上传者承诺其提交的 skills、tools、mcp、agents、agent 团队、连接器、主题与二开桌面端不包含后门、窃取凭证、未告知的远程执行、恶意挖矿、横向移动或破坏宿主环境的功能。上传者须在材料备案中披露全部网络出站目标、所需系统权限、读取的本地路径与自动更新行为。平台有权在发现安全风险时立即下架、吊销已签发许可并保全证据。因上传者隐瞒行为导致的用户损失由上传者承担。',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '2026-11-14T00:00:00+08:00'
);
INSERT OR IGNORE INTO market_agreement_versions (code, version, title, body, body_sha256, effective_at)
VALUES (
    'ip', '1.0', '知识产权协议',
    '上传者声明其对上传物享有合法权利或已取得完整授权，上传行为不侵犯任何第三方的著作权、商标权、专利权、商业秘密或其他权益。上传者授权平台为展示、审核、分发、防伪与维权之目的存储、复制、转码、嵌入购买标识并向购买者提供。发生权利争议时，上传者应在收到通知后三个工作日内提供权属证明并承担全部处置成本。',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '2026-11-14T00:00:00+08:00'
);
INSERT OR IGNORE INTO market_agreement_versions (code, version, title, body, body_sha256, effective_at)
VALUES (
    'original', '1.0', '原创声明',
    '上传者声明上传物为本人或本团队独立创作，未直接复制他人作品，未使用来源不明或授权不明的代码、模型权重、素材与字体。若包含开源组件，须在材料备案中列明许可证名称与版本，并确保与商业分发兼容。声明不实的，平台可按驳回、下架、冻结结算与追偿处理。',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '2026-11-14T00:00:00+08:00'
);
INSERT OR IGNORE INTO market_agreement_versions (code, version, title, body, body_sha256, effective_at)
VALUES (
    'repost', '1.0', '转载授权',
    '上传者同意平台在官网、桌面端市场、活动页与对外宣传中转载、摘录、展示上传物的名称、简介、截图与演示内容。第三方媒体转载须经平台书面同意并保留上传者署名。上传者保留撤回转载授权的权利，撤回不影响撤回前已发生的展示与分发。',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '2026-11-14T00:00:00+08:00'
);
INSERT OR IGNORE INTO market_agreement_versions (code, version, title, body, body_sha256, effective_at)
VALUES (
    'interpretation', '1.0', '解释权归属',
    '本协议及市场规则的最终解释权归平台所有者，但解释不得排除上传者与购买者依法享有的权利。协议版本更新时，上传者须重新签署后方可提交新版本或继续获得结算。争议适用平台所有者所在地法律，先协商，协商不成提交平台所有者所在地有管辖权的法院。',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '2026-11-14T00:00:00+08:00'
);

-- ---------------------------------------------------------------------------
-- 种子：模型目录（购买态解锁后由桌面端同步接口下发，不是手填清单）
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO market_models (id, display_name, vendor, region, status, note) VALUES
    ('gpt-5.1', 'GPT-5.1', 'OpenAI', 'global', 'active', '官方渠道，实际可用性取决于网关渠道路由'),
    ('claude-opus-4.5', 'Claude Opus 4.5', 'Anthropic', 'global', 'active', '官方渠道，实际可用性取决于网关渠道路由'),
    ('gemini-3-pro', 'Gemini 3 Pro', 'Google', 'global', 'active', '官方渠道，实际可用性取决于网关渠道路由'),
    ('deepseek-v4', 'DeepSeek V4', 'DeepSeek', 'cn', 'active', '国内直连渠道'),
    ('qwen3.5-max', 'Qwen3.5 Max', 'Alibaba', 'cn', 'active', '国内直连渠道'),
    ('kimi-k2.5', 'Kimi K2.5', 'Moonshot', 'cn', 'active', '国内直连渠道'),
    ('glm-5', 'GLM-5', 'Zhipu', 'cn', 'active', '国内直连渠道');

-- ---------------------------------------------------------------------------
-- 种子：平台设置 / 更新通道 / 中继开关
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO market_settings (id, platform_bps, license_ttl_days, default_offline_grace_days, distribution_enabled, updated_at)
VALUES ('default', 3000, 14, 7, 0, '2026-11-14T00:00:00+08:00');

INSERT OR IGNORE INTO market_update_channels (id, min_client, hard_floor, deadline, policy_note, updated_at)
VALUES ('desktop', '1.0.0', '0.9.0', '2026-12-31T23:59:59+08:00', '低于硬性下限的客户端必须更新后才能继续校验许可', '2026-11-14T00:00:00+08:00');

INSERT OR IGNORE INTO market_relay_settings (id, relay_enabled, require_license, block_reverse_proxy, audit_only, updated_at)
VALUES ('default', 0, 1, 1, 1, '2026-11-14T00:00:00+08:00');

-- 官方主体：官方商品的作者归属，不签发上传者令牌；官方商品只能由管理员创建。
INSERT OR IGNORE INTO market_authors
    (id, kind, display_name, legal_name, contact_email, phone, country, id_type, id_last4,
     payout_ref, status, created_at, verified_at)
VALUES
    ('mkt_author_official', 'organization', 'Marguerite 官方', 'Marguerite 官方团队',
     'official@marguerite.local', '', 'CN', 'business', '0000',
     'internal', 'active', '2026-11-14T00:00:00+08:00', '2026-11-14T00:00:00+08:00');
