PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS campaigns (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    start TEXT NOT NULL,
    end TEXT NOT NULL,
    visible_pages_json TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('individual', 'organization', 'all')),
    note TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    cta_label TEXT NOT NULL DEFAULT '',
    cta_url TEXT NOT NULL DEFAULT '',
    discount_percent INTEGER NOT NULL DEFAULT 0,
    discount_code TEXT NOT NULL DEFAULT '',
    discount_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_campaigns_window_scope
    ON campaigns (start, end, scope);

CREATE TABLE IF NOT EXISTS license_tiers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    price_cents INTEGER,
    currency TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('individual', 'organization', 'all')),
    features_json TEXT NOT NULL,
    feature_keys_json TEXT NOT NULL DEFAULT '[]',
    rpm INTEGER NOT NULL DEFAULT 0,
    max_concurrency INTEGER NOT NULL DEFAULT 0,
    allowed_models_json TEXT NOT NULL DEFAULT '[]',
    asset_visibility_json TEXT NOT NULL DEFAULT '["public"]',
    channel_scope TEXT NOT NULL DEFAULT 'none',
    wallet_mode TEXT NOT NULL DEFAULT 'none',
    key_limit INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL,
    min_members INTEGER,
    max_members INTEGER,
    sort_order INTEGER NOT NULL UNIQUE,
    CHECK (min_members IS NULL OR min_members >= 0),
    CHECK (max_members IS NULL OR max_members >= min_members)
);

CREATE TABLE IF NOT EXISTS assets (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    license TEXT NOT NULL,
    min_kernel TEXT NOT NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    original_filename TEXT NOT NULL,
    stored_filename TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    visibility TEXT NOT NULL DEFAULT 'public' CHECK (visibility IN ('public', 'private', 'organization')),
    review_note TEXT NOT NULL DEFAULT '',
    reviewed_at TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_assets_filters ON assets (kind, license, min_kernel, id);

CREATE TABLE IF NOT EXISTS downloads (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id TEXT NOT NULL,
    at TEXT NOT NULL,
    ip_hash TEXT NOT NULL,
    ua_hash TEXT NOT NULL,
    FOREIGN KEY (asset_id) REFERENCES assets(id)
);

CREATE INDEX IF NOT EXISTS idx_downloads_asset_at ON downloads (asset_id, at);

CREATE TABLE IF NOT EXISTS asset_access_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    asset_id TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('list', 'read', 'download')),
    subject TEXT NOT NULL,
    entitlement_nonce_hash TEXT NOT NULL CHECK (length(entitlement_nonce_hash) = 0 OR length(entitlement_nonce_hash) = 64),
    device_hash TEXT NOT NULL CHECK (length(device_hash) = 64),
    result TEXT NOT NULL,
    ip_hash TEXT NOT NULL CHECK (length(ip_hash) = 64),
    ua_hash TEXT NOT NULL CHECK (length(ua_hash) = 64)
);

CREATE INDEX IF NOT EXISTS idx_asset_access_audit_asset_at
    ON asset_access_audit (asset_id, action, at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_asset_access_audit_subject_at
    ON asset_access_audit (subject, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS admin_users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    admin_role TEXT NOT NULL CHECK (admin_role IN ('owner', 'reviewer', 'operator')),
    created_at TEXT NOT NULL,
    disabled_at TEXT,
    key_hash TEXT NOT NULL DEFAULT '',
    key_fingerprint TEXT NOT NULL DEFAULT '',
    key_issued_at TEXT,
    key_rotated_at TEXT
);

CREATE TABLE IF NOT EXISTS admin_sessions (
    id TEXT PRIMARY KEY,
    admin_user_id TEXT NOT NULL,
    csrf_token TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    ip TEXT NOT NULL,
    user_agent TEXT NOT NULL,
    mfa_verified_at TEXT,
    FOREIGN KEY (admin_user_id) REFERENCES admin_users(id)
);

CREATE INDEX IF NOT EXISTS idx_admin_sessions_user ON admin_sessions (admin_user_id, revoked_at, expires_at);
CREATE INDEX IF NOT EXISTS idx_admin_sessions_expiry ON admin_sessions (expires_at, revoked_at);

CREATE TABLE IF NOT EXISTS admin_login_limits (
    key_hash TEXT PRIMARY KEY,
    failure_count INTEGER NOT NULL DEFAULT 0,
    first_failed_at TEXT NOT NULL,
    locked_until TEXT
);

CREATE TABLE IF NOT EXISTS admin_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    admin_user_id TEXT NOT NULL,
    action TEXT NOT NULL,
    object_type TEXT NOT NULL,
    object_id TEXT NOT NULL,
    result TEXT NOT NULL,
    ip TEXT NOT NULL,
    request_summary_hash TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS idx_admin_audit_at ON admin_audit (at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_admin_audit_object ON admin_audit (object_type, object_id, at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_admin_audit_admin ON admin_audit (admin_user_id, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS email_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    type TEXT NOT NULL,
    recipient TEXT NOT NULL,
    template TEXT NOT NULL,
    result TEXT NOT NULL,
    failure_reason TEXT NOT NULL DEFAULT '',
    retry_count INTEGER NOT NULL DEFAULT 0,
    provider_message_id TEXT,
    base_url_snapshot TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_email_messages_at ON email_messages (at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_email_messages_recipient ON email_messages (recipient, at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_email_messages_type ON email_messages (type, at DESC, id DESC);

CREATE TABLE IF NOT EXISTS email_consent_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('subscribed', 'unsubscribed')),
    at TEXT NOT NULL,
    source TEXT NOT NULL,
    unsubscribe_token TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS applications (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL,
    ip_hash TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    review_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    reviewed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_applications_abuse ON applications (email, ip_hash, created_at);

CREATE TABLE IF NOT EXISTS invites (
    code TEXT PRIMARY KEY,
    application_id TEXT NOT NULL UNIQUE,
    email TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    used_at TEXT,
    revoked_at TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (application_id) REFERENCES applications(id)
);

CREATE TABLE IF NOT EXISTS trials (
    id TEXT PRIMARY KEY,
    invite_code TEXT NOT NULL UNIQUE,
    email TEXT NOT NULL,
    started_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'expired', 'revoked')),
    FOREIGN KEY (invite_code) REFERENCES invites(code)
);

CREATE TABLE IF NOT EXISTS license_tier_revocations (
    tier_id TEXT PRIMARY KEY,
    revoked_at TEXT NOT NULL,
    FOREIGN KEY (tier_id) REFERENCES license_tiers(id)
);

CREATE TABLE IF NOT EXISTS invite_grants (
    code TEXT PRIMARY KEY,
    tier_id TEXT NOT NULL,
    FOREIGN KEY (code) REFERENCES invites(code),
    FOREIGN KEY (tier_id) REFERENCES license_tiers(id)
);

CREATE TABLE IF NOT EXISTS license_users (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL COLLATE NOCASE UNIQUE,
    password_hash TEXT,
    created_at TEXT NOT NULL,
    disabled_at TEXT,
    -- 站点账号（mt_users）与桌面授权的显式桥接；历史授权行保持 NULL。
    mt_user_id TEXT,
    mt_org_id TEXT
);

CREATE TABLE IF NOT EXISTS licenses (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL UNIQUE,
    tier_id TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked')),
    activated_at TEXT NOT NULL,
    revoked_at TEXT,
    -- manual = 后台/邀请码授权；account = 由站点账号自动开通，可随套餐同步。
    source TEXT NOT NULL DEFAULT 'manual',
    FOREIGN KEY (user_id) REFERENCES license_users(id),
    FOREIGN KEY (tier_id) REFERENCES license_tiers(id)
);

CREATE INDEX IF NOT EXISTS idx_licenses_tier_status ON licenses (tier_id, status);

CREATE TABLE IF NOT EXISTS activation_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    revoked_at TEXT,
    FOREIGN KEY (user_id) REFERENCES license_users(id)
);

CREATE INDEX IF NOT EXISTS idx_activation_tokens_user ON activation_tokens (user_id, revoked_at);

-- 桌面设备码登录：与站点账号 / 组织授权绑定，不向桌面端发放网页会话。
CREATE TABLE IF NOT EXISTS desktop_device_grants (
    device_code_hash TEXT PRIMARY KEY,
    user_code TEXT NOT NULL UNIQUE,
    client_name TEXT NOT NULL,
    client_ip TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL CHECK (status IN ('pending','approved','denied','consumed')),
    user_id TEXT,
    org_id TEXT,
    base_url_snapshot TEXT NOT NULL,
    interval_seconds INTEGER NOT NULL CHECK (interval_seconds > 0),
    created_at_ms BIGINT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    verified_at_ms BIGINT,
    consumed_at_ms BIGINT
);

CREATE TABLE IF NOT EXISTS desktop_devices (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    license_user_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    activation_token_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    last_seen_at_ms BIGINT,
    revoked_at_ms BIGINT,
    FOREIGN KEY (license_user_id) REFERENCES license_users(id)
);

CREATE INDEX IF NOT EXISTS idx_desktop_devices_user ON desktop_devices (user_id, revoked_at_ms);
CREATE INDEX IF NOT EXISTS idx_desktop_device_grants_expiry ON desktop_device_grants (status, expires_at_ms);
