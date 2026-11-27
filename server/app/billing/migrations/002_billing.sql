-- 002_billing：官网商业后台的余额账户、双记流水、优惠码、试用、推荐、权益开关与履约回执。
-- 说明：mt_orders 的结构升级由 app/billing/migrate.py 在应用本文件前完成（需要重建以放宽状态 CHECK）。

CREATE TABLE IF NOT EXISTS mt_accounts (
  id TEXT PRIMARY KEY,
  owner_type TEXT NOT NULL CHECK (owner_type IN ('org','platform')),
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  code TEXT NOT NULL,
  name TEXT NOT NULL,
  currency TEXT NOT NULL,
  normal_side TEXT NOT NULL CHECK (normal_side IN ('debit','credit')),
  balance_minor BIGINT NOT NULL DEFAULT 0,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  CHECK ((owner_type='org' AND org_id IS NOT NULL) OR (owner_type='platform' AND org_id IS NULL))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_mt_accounts_platform ON mt_accounts(code) WHERE owner_type='platform';
CREATE UNIQUE INDEX IF NOT EXISTS idx_mt_accounts_org ON mt_accounts(org_id,currency) WHERE owner_type='org';

-- 借贷双记：同一 entry_group 内借方合计必须等于贷方合计；idempotency_key 与 account_id 联合唯一防止重复入账。
CREATE TABLE IF NOT EXISTS mt_ledger_entries (
  id TEXT PRIMARY KEY,
  entry_group TEXT NOT NULL,
  account_id TEXT NOT NULL REFERENCES mt_accounts(id) ON DELETE RESTRICT,
  org_id TEXT,
  direction TEXT NOT NULL CHECK (direction IN ('debit','credit')),
  amount_minor BIGINT NOT NULL CHECK (amount_minor > 0),
  currency TEXT NOT NULL,
  reason TEXT NOT NULL,
  source_type TEXT NOT NULL,
  source_id TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  balance_after_minor BIGINT NOT NULL,
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user','admin','system')),
  actor_id TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL,
  UNIQUE (idempotency_key,account_id)
);

CREATE INDEX IF NOT EXISTS idx_mt_ledger_group ON mt_ledger_entries(entry_group);
CREATE INDEX IF NOT EXISTS idx_mt_ledger_account ON mt_ledger_entries(account_id,created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_ledger_org ON mt_ledger_entries(org_id,created_at_ms);

CREATE TABLE IF NOT EXISTS mt_coupons (
  code TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('percent','amount')),
  value INTEGER NOT NULL CHECK (value > 0),
  currency TEXT NOT NULL,
  min_amount_minor BIGINT NOT NULL DEFAULT 0 CHECK (min_amount_minor >= 0),
  max_discount_minor BIGINT,
  valid_from_ms BIGINT NOT NULL,
  valid_to_ms BIGINT NOT NULL,
  total_limit INTEGER,
  per_user_limit INTEGER NOT NULL DEFAULT 1 CHECK (per_user_limit > 0),
  used_count INTEGER NOT NULL DEFAULT 0 CHECK (used_count >= 0),
  stack_group TEXT NOT NULL DEFAULT 'default',
  stackable INTEGER NOT NULL DEFAULT 0 CHECK (stackable IN (0,1)),
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_by TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  CHECK (valid_to_ms > valid_from_ms)
);

CREATE TABLE IF NOT EXISTS mt_coupon_redemptions (
  id TEXT PRIMARY KEY,
  coupon_code TEXT NOT NULL REFERENCES mt_coupons(code) ON DELETE RESTRICT,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  order_id TEXT NOT NULL REFERENCES mt_orders(id) ON DELETE RESTRICT,
  discount_minor BIGINT NOT NULL CHECK (discount_minor >= 0),
  status TEXT NOT NULL CHECK (status IN ('reserved','used','void')),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  UNIQUE (coupon_code,order_id)
);

CREATE INDEX IF NOT EXISTS idx_mt_coupon_redemptions_org ON mt_coupon_redemptions(coupon_code,org_id,status);

CREATE TABLE IF NOT EXISTS mt_trials (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  plan_code TEXT NOT NULL REFERENCES mt_plans(code) ON DELETE RESTRICT,
  plan_version INTEGER NOT NULL,
  days INTEGER NOT NULL CHECK (days > 0),
  status TEXT NOT NULL CHECK (status IN ('active','expired','revoked')),
  starts_at_ms BIGINT NOT NULL,
  ends_at_ms BIGINT NOT NULL,
  granted_by TEXT NOT NULL,
  revoked_at_ms BIGINT,
  created_at_ms BIGINT NOT NULL,
  CHECK (ends_at_ms > starts_at_ms)
);

CREATE INDEX IF NOT EXISTS idx_mt_trials_org ON mt_trials(org_id,status,ends_at_ms);

CREATE TABLE IF NOT EXISTS mt_referral_codes (
  code TEXT PRIMARY KEY,
  org_id TEXT NOT NULL UNIQUE REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_referrals (
  id TEXT PRIMARY KEY,
  code TEXT NOT NULL REFERENCES mt_referral_codes(code) ON DELETE RESTRICT,
  referrer_org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  invitee_org_id TEXT NOT NULL UNIQUE REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  status TEXT NOT NULL CHECK (status IN ('pending','rewarded','void')),
  reward_minor BIGINT NOT NULL DEFAULT 0 CHECK (reward_minor >= 0),
  rewarded_at_ms BIGINT,
  created_at_ms BIGINT NOT NULL,
  CHECK (referrer_org_id <> invitee_org_id)
);

CREATE TABLE IF NOT EXISTS mt_feature_catalog (
  key TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  default_enabled INTEGER NOT NULL DEFAULT 0 CHECK (default_enabled IN (0,1)),
  created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_feature_grants (
  id TEXT PRIMARY KEY,
  subject_type TEXT NOT NULL CHECK (subject_type IN ('org','user')),
  subject_id TEXT NOT NULL,
  feature_key TEXT NOT NULL REFERENCES mt_feature_catalog(key) ON DELETE RESTRICT,
  value_json TEXT NOT NULL DEFAULT '{}',
  source_type TEXT NOT NULL CHECK (source_type IN ('plan','trial','order','admin','manual')),
  source_id TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK (status IN ('active','revoked')),
  starts_at_ms BIGINT NOT NULL,
  ends_at_ms BIGINT,
  revoked_at_ms BIGINT,
  granted_by TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_feature_grants_subject ON mt_feature_grants(subject_type,subject_id,status,feature_key);

CREATE TABLE IF NOT EXISTS mt_feature_changes (
  id TEXT PRIMARY KEY,
  subject_type TEXT NOT NULL CHECK (subject_type IN ('org','user')),
  subject_id TEXT NOT NULL,
  feature_key TEXT NOT NULL,
  action TEXT NOT NULL CHECK (action IN ('grant','revoke')),
  before_json TEXT,
  after_json TEXT,
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user','admin','system')),
  actor_id TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_feature_changes_subject ON mt_feature_changes(subject_type,subject_id,created_at_ms);

CREATE TABLE IF NOT EXISTS mt_order_transitions (
  id TEXT PRIMARY KEY,
  order_id TEXT NOT NULL REFERENCES mt_orders(id) ON DELETE RESTRICT,
  from_status TEXT NOT NULL,
  to_status TEXT NOT NULL,
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user','admin','system')),
  actor_id TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_order_transitions_order ON mt_order_transitions(order_id,created_at_ms);

CREATE TABLE IF NOT EXISTS mt_fulfillment_receipts (
  id TEXT PRIMARY KEY,
  order_id TEXT NOT NULL REFERENCES mt_orders(id) ON DELETE RESTRICT,
  entitlement_id TEXT,
  action TEXT NOT NULL CHECK (action IN ('grant','revoke')),
  plan_code TEXT NOT NULL,
  plan_version INTEGER NOT NULL,
  token_quota BIGINT NOT NULL DEFAULT 0,
  edg_quota BIGINT NOT NULL DEFAULT 0,
  feature_keys_json TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL,
  detail_json TEXT NOT NULL DEFAULT '{}',
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_fulfillment_receipts_order ON mt_fulfillment_receipts(order_id,created_at_ms);

CREATE TABLE IF NOT EXISTS mt_refunds (
  id TEXT PRIMARY KEY,
  order_id TEXT NOT NULL REFERENCES mt_orders(id) ON DELETE RESTRICT,
  channel TEXT NOT NULL CHECK (channel IN ('balance','provider')),
  amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
  status TEXT NOT NULL CHECK (status IN ('succeeded','pending','failed')),
  provider_ref TEXT NOT NULL DEFAULT '',
  reason TEXT NOT NULL DEFAULT '',
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user','admin','system')),
  actor_id TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_refunds_order ON mt_refunds(order_id,created_at_ms);
