-- Official MCP developer access. SQLite-compatible and idempotent.
-- The main session should execute this through the common migrator; dialect
-- translation for MySQL/PostgreSQL belongs to that integration layer.

CREATE TABLE IF NOT EXISTS mcp_developer_applications (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    org_id TEXT,
    email TEXT NOT NULL,
    email_verified INTEGER NOT NULL DEFAULT 0,
    purpose TEXT NOT NULL,
    website_url TEXT NOT NULL DEFAULT '',
    scene TEXT NOT NULL DEFAULT '',
    agreement_version TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    risk_level TEXT NOT NULL DEFAULT 'low',
    risk_flags_json TEXT NOT NULL DEFAULT '[]',
    risk_hash TEXT NOT NULL DEFAULT '',
    review_reason TEXT NOT NULL DEFAULT '',
    reviewed_by TEXT,
    reviewed_at_ms BIGINT,
    active_key_id TEXT,
    issued_count INTEGER NOT NULL DEFAULT 0,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    UNIQUE(user_id),
    UNIQUE(user_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS idx_mcp_applications_status
    ON mcp_developer_applications(status, created_at_ms);

CREATE TABLE IF NOT EXISTS mcp_api_keys (
    id TEXT PRIMARY KEY,
    application_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    org_id TEXT,
    name TEXT NOT NULL DEFAULT 'default',
    prefix TEXT NOT NULL UNIQUE,
    key_hash TEXT NOT NULL UNIQUE,
    scopes_json TEXT NOT NULL,
    rpm INTEGER NOT NULL DEFAULT 60,
    status TEXT NOT NULL DEFAULT 'active',
    expires_at_ms BIGINT,
    last_used_at_ms BIGINT,
    created_by TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    revoked_at_ms BIGINT,
    revoked_by TEXT,
    revoke_reason TEXT NOT NULL DEFAULT '',
    suspended_at_ms BIGINT,
    suspended_by TEXT,
    resume_reason TEXT NOT NULL DEFAULT '',
    rotated_from_key_id TEXT,
    replaced_by_key_id TEXT
);

CREATE INDEX IF NOT EXISTS idx_mcp_keys_user
    ON mcp_api_keys(user_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mcp_keys_application
    ON mcp_api_keys(application_id, created_at_ms);

CREATE TABLE IF NOT EXISTS mcp_key_audit (
    id TEXT PRIMARY KEY,
    key_id TEXT,
    application_id TEXT,
    user_id TEXT,
    org_id TEXT,
    action TEXT NOT NULL,
    request_id TEXT,
    tool_name TEXT,
    result TEXT NOT NULL,
    http_status INTEGER,
    duration_ms INTEGER,
    detail_json TEXT NOT NULL DEFAULT '{}',
    created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mcp_audit_key_time
    ON mcp_key_audit(key_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mcp_audit_user_time
    ON mcp_key_audit(user_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mcp_audit_request
    ON mcp_key_audit(request_id);

CREATE TABLE IF NOT EXISTS mcp_claim_tokens (
    id TEXT PRIMARY KEY,
    token_hash TEXT NOT NULL UNIQUE,
    user_id TEXT NOT NULL,
    application_id TEXT NOT NULL,
    key_id TEXT NOT NULL,
    email TEXT NOT NULL,
    wrapped_key TEXT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    consumed_at_ms BIGINT,
    consumed_by_user_id TEXT,
    delivery_status TEXT NOT NULL DEFAULT 'pending',
    delivery_attempts INTEGER NOT NULL DEFAULT 0,
    last_error_code TEXT NOT NULL DEFAULT '',
    last_attempt_at_ms BIGINT,
    sent_at_ms BIGINT,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mcp_claims_key
    ON mcp_claim_tokens(key_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mcp_claims_delivery
    ON mcp_claim_tokens(delivery_status, created_at_ms);
