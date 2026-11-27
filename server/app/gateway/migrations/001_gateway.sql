-- 001_gateway：玛格丽特模型网关（MGW）的渠道、密钥、请求、用量、预扣与审计。
-- 约定：
--   * 金额一律整数微单位（1 元 = 1_000_000 micros），禁止浮点；
--   * 上游凭证只存引用或 AES-GCM 密文，绝不存明文；
--   * gw_usage / gw_audit 只追加，不 UPDATE / DELETE；
--   * source_type 只允许 self_hosted / byok / licensed 三种合法形态。

CREATE TABLE IF NOT EXISTS gw_schema_migrations (
  version TEXT PRIMARY KEY,
  applied_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS gw_channels (
  id TEXT PRIMARY KEY,
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  provider TEXT NOT NULL,
  source_type TEXT NOT NULL CHECK (source_type IN ('self_hosted','byok','licensed')),
  base_url TEXT NOT NULL,
  credential_kind TEXT NOT NULL CHECK (credential_kind IN ('none','env','vault')),
  credential_ref TEXT NOT NULL DEFAULT '',
  credential_secret TEXT NOT NULL DEFAULT '',
  authorization_ref TEXT NOT NULL DEFAULT '',
  models_json TEXT NOT NULL,
  priority INTEGER NOT NULL DEFAULT 100,
  weight INTEGER NOT NULL DEFAULT 1 CHECK (weight > 0),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
  health_json TEXT NOT NULL DEFAULT '{}',
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS gw_api_keys (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT REFERENCES mt_users(id) ON DELETE RESTRICT,
  name TEXT NOT NULL,
  prefix TEXT NOT NULL UNIQUE,
  key_hash TEXT NOT NULL UNIQUE,
  allowed_models_json TEXT NOT NULL DEFAULT '[]',
  rpm INTEGER NOT NULL DEFAULT 0 CHECK (rpm >= 0),
  revoked_at_ms BIGINT,
  created_at_ms BIGINT NOT NULL,
  last_used_at_ms BIGINT
);

CREATE TABLE IF NOT EXISTS gw_requests (
  request_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  key_id TEXT NOT NULL,
  channel_id TEXT,
  idempotency_key TEXT,
  public_model TEXT NOT NULL,
  upstream_provider TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  upstream_version TEXT NOT NULL,
  source_type TEXT NOT NULL CHECK (source_type IN ('self_hosted','byok','licensed')),
  stream INTEGER NOT NULL CHECK (stream IN (0,1)),
  status TEXT NOT NULL,
  http_status INTEGER,
  error_code TEXT,
  prompt_tokens BIGINT NOT NULL DEFAULT 0,
  completion_tokens BIGINT NOT NULL DEFAULT 0,
  total_tokens BIGINT NOT NULL DEFAULT 0,
  started_at_ms BIGINT NOT NULL,
  finished_at_ms BIGINT,
  ttfb_ms INTEGER
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_gw_requests_idem
  ON gw_requests(org_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_gw_requests_org ON gw_requests(org_id, started_at_ms);

CREATE TABLE IF NOT EXISTS gw_usage (
  id TEXT PRIMARY KEY,
  request_id TEXT NOT NULL UNIQUE,
  org_id TEXT NOT NULL,
  key_id TEXT NOT NULL,
  channel_id TEXT,
  public_model TEXT NOT NULL,
  upstream_provider TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  upstream_version TEXT NOT NULL,
  source_type TEXT NOT NULL CHECK (source_type IN ('self_hosted','byok','licensed')),
  prompt_tokens BIGINT NOT NULL CHECK (prompt_tokens >= 0),
  cached_tokens BIGINT NOT NULL DEFAULT 0 CHECK (cached_tokens >= 0),
  completion_tokens BIGINT NOT NULL CHECK (completion_tokens >= 0),
  reasoning_tokens BIGINT NOT NULL DEFAULT 0 CHECK (reasoning_tokens >= 0),
  total_tokens BIGINT NOT NULL CHECK (total_tokens >= 0),
  usage_source TEXT NOT NULL CHECK (usage_source IN ('upstream','estimated')),
  input_micros_per_mtok BIGINT NOT NULL,
  output_micros_per_mtok BIGINT NOT NULL,
  amount_micros BIGINT NOT NULL CHECK (amount_micros >= 0),
  currency TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_gw_usage_org ON gw_usage(org_id, created_at_ms);

CREATE TABLE IF NOT EXISTS gw_reservations (
  request_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  key_id TEXT NOT NULL,
  period_start_ms BIGINT NOT NULL DEFAULT 0,
  reserved_tokens BIGINT NOT NULL DEFAULT 0 CHECK (reserved_tokens >= 0),
  settled_tokens BIGINT NOT NULL DEFAULT 0 CHECK (settled_tokens >= 0),
  refunded_tokens BIGINT NOT NULL DEFAULT 0 CHECK (refunded_tokens >= 0),
  reserved_minor BIGINT NOT NULL DEFAULT 0 CHECK (reserved_minor >= 0),
  settled_minor BIGINT NOT NULL DEFAULT 0 CHECK (settled_minor >= 0),
  refunded_minor BIGINT NOT NULL DEFAULT 0 CHECK (refunded_minor >= 0),
  state TEXT NOT NULL CHECK (state IN ('reserved','settled','refunded','released')),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_gw_reservations_org
  ON gw_reservations(org_id, period_start_ms, state);

CREATE TABLE IF NOT EXISTS gw_audit (
  id TEXT PRIMARY KEY,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target TEXT NOT NULL,
  detail_json TEXT NOT NULL DEFAULT '{}',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_gw_audit_time ON gw_audit(created_at_ms);
