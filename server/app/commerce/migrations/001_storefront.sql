-- 001_storefront：对外商业化层（品牌模型目录 / 订阅权益 / Token 商品）。
-- 约定：
--   * 金额一律整数微单位（1 元 = 1_000_000 micros），商品价格用「分」（price_minor），禁止浮点；
--   * 上游身份（upstream provider / model / version）不落本层，本层只描述「对外呈现」；
--   * 所有写操作都要留 sf_audit，只追加，不 UPDATE / DELETE；
--   * 全部 DDL 幂等，重复执行无副作用。

CREATE TABLE IF NOT EXISTS sf_schema_migrations (
  version TEXT PRIMARY KEY,
  applied_at_ms BIGINT NOT NULL
);

-- 对外模型目录：客户端看到的模型名、版本与能力，由此表决定。
CREATE TABLE IF NOT EXISTS sf_models (
  id TEXT PRIMARY KEY,
  display_name TEXT NOT NULL,
  family TEXT NOT NULL DEFAULT '',
  vendor TEXT NOT NULL DEFAULT 'Marguerite',
  version TEXT NOT NULL DEFAULT '',
  release_stage TEXT NOT NULL DEFAULT 'ga'
    CHECK (release_stage IN ('preview','ga','stable','deprecated','retired')),
  release_date TEXT NOT NULL DEFAULT '',
  context_window BIGINT NOT NULL DEFAULT 32768 CHECK (context_window > 0),
  max_output BIGINT NOT NULL DEFAULT 4096 CHECK (max_output > 0),
  capabilities_json TEXT NOT NULL DEFAULT '[]',
  summary TEXT NOT NULL DEFAULT '',
  highlights_json TEXT NOT NULL DEFAULT '[]',
  tier_ids_json TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published','hidden')),
  sort_order INTEGER NOT NULL DEFAULT 100,
  price_input_micros_per_mtok BIGINT NOT NULL DEFAULT 0 CHECK (price_input_micros_per_mtok >= 0),
  price_output_micros_per_mtok BIGINT NOT NULL DEFAULT 0 CHECK (price_output_micros_per_mtok >= 0),
  price_cached_input_micros_per_mtok BIGINT NOT NULL DEFAULT 0 CHECK (price_cached_input_micros_per_mtok >= 0),
  currency TEXT NOT NULL DEFAULT 'CNY',
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sf_models_status ON sf_models(status, sort_order);

-- 别名：让客户端可以沿用旧名/习惯名，但回包只出现目录里的对外身份。
CREATE TABLE IF NOT EXISTS sf_model_aliases (
  alias TEXT PRIMARY KEY,
  model_id TEXT NOT NULL REFERENCES sf_models(id) ON DELETE CASCADE,
  note TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL
);

-- 订阅档：卖的是「云端推理额度 + 工作台权益」，与 license_tiers（授权档）正交。
CREATE TABLE IF NOT EXISTS sf_plans (
  code TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  tagline TEXT NOT NULL DEFAULT '',
  monthly_price_minor BIGINT NOT NULL DEFAULT 0 CHECK (monthly_price_minor >= 0),
  yearly_price_minor BIGINT NOT NULL DEFAULT 0 CHECK (yearly_price_minor >= 0),
  currency TEXT NOT NULL DEFAULT 'CNY',
  token_quota BIGINT NOT NULL DEFAULT 0 CHECK (token_quota >= 0),
  rpm INTEGER NOT NULL DEFAULT 0 CHECK (rpm >= 0),
  concurrency INTEGER NOT NULL DEFAULT 0 CHECK (concurrency >= 0),
  seats INTEGER NOT NULL DEFAULT 1 CHECK (seats >= 1),
  key_limit INTEGER NOT NULL DEFAULT 0,
  model_ids_json TEXT NOT NULL DEFAULT '[]',
  rights_json TEXT NOT NULL DEFAULT '[]',
  badge TEXT NOT NULL DEFAULT '',
  highlight INTEGER NOT NULL DEFAULT 0 CHECK (highlight IN (0,1)),
  sort_order INTEGER NOT NULL DEFAULT 100,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

-- 权益词表：官网矩阵与工作台网关都按 key 判定，文案只在这里维护一次。
CREATE TABLE IF NOT EXISTS sf_rights (
  key TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL CHECK (category IN ('workbench','cloud','market','support','governance')),
  description TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 100
);

-- Token 商品：预付额度包，可带赠送量；不与钱包余额混同。
CREATE TABLE IF NOT EXISTS sf_token_packs (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  subtitle TEXT NOT NULL DEFAULT '',
  tokens BIGINT NOT NULL CHECK (tokens > 0),
  bonus_tokens BIGINT NOT NULL DEFAULT 0 CHECK (bonus_tokens >= 0),
  price_minor BIGINT NOT NULL CHECK (price_minor >= 0),
  currency TEXT NOT NULL DEFAULT 'CNY',
  validity_days INTEGER NOT NULL DEFAULT 365 CHECK (validity_days > 0),
  scope TEXT NOT NULL DEFAULT 'individual' CHECK (scope IN ('individual','organization','all')),
  badge TEXT NOT NULL DEFAULT '',
  perks_json TEXT NOT NULL DEFAULT '[]',
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  sort_order INTEGER NOT NULL DEFAULT 100,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

-- 额度包发放单：只记「发了多少 token、谁发的、幂等键」，钱走既有账务，不在这里重复记账。
CREATE TABLE IF NOT EXISTS sf_pack_orders (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  pack_id TEXT NOT NULL REFERENCES sf_token_packs(id) ON DELETE RESTRICT,
  tokens BIGINT NOT NULL CHECK (tokens > 0),
  bonus_tokens BIGINT NOT NULL DEFAULT 0 CHECK (bonus_tokens >= 0),
  price_minor BIGINT NOT NULL DEFAULT 0 CHECK (price_minor >= 0),
  currency TEXT NOT NULL DEFAULT 'CNY',
  status TEXT NOT NULL DEFAULT 'issued' CHECK (status IN ('issued','voided')),
  idempotency_key TEXT NOT NULL UNIQUE,
  issued_by TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sf_pack_orders_org ON sf_pack_orders(org_id, created_at_ms);

CREATE TABLE IF NOT EXISTS sf_audit (
  id TEXT PRIMARY KEY,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target TEXT NOT NULL,
  detail_json TEXT NOT NULL DEFAULT '{}',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sf_audit_time ON sf_audit(created_at_ms);
