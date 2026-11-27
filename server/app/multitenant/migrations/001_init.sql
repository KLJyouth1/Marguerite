CREATE TABLE IF NOT EXISTS mt_users (
  id TEXT PRIMARY KEY,
  email TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  email_verified_at_ms BIGINT,
  status TEXT NOT NULL CHECK (status IN ('active','disabled')),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_orgs (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('active','suspended')),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_memberships (
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  role TEXT NOT NULL CHECK (role IN ('owner','admin','member')),
  created_at_ms BIGINT NOT NULL,
  PRIMARY KEY (org_id,user_id)
);

CREATE TABLE IF NOT EXISTS mt_sessions (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  access_hash TEXT NOT NULL UNIQUE,
  refresh_hash TEXT NOT NULL UNIQUE,
  csrf_hash TEXT NOT NULL,
  device_name TEXT NOT NULL,
  client_ip TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  last_seen_at_ms BIGINT NOT NULL,
  access_expires_at_ms BIGINT NOT NULL,
  refresh_expires_at_ms BIGINT NOT NULL,
  revoked_at_ms BIGINT
);

CREATE TABLE IF NOT EXISTS mt_login_rate_limits (
  key_hash TEXT PRIMARY KEY,
  failure_count INTEGER NOT NULL CHECK (failure_count >= 0),
  first_failed_at_ms BIGINT NOT NULL,
  locked_until_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_email_tokens (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  token_hash TEXT NOT NULL UNIQUE,
  purpose TEXT NOT NULL CHECK (purpose IN ('verify','recovery')),
  base_url_snapshot TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  expires_at_ms BIGINT NOT NULL,
  consumed_at_ms BIGINT
);

CREATE TABLE IF NOT EXISTS mt_email_deliveries (
  id TEXT PRIMARY KEY,
  user_id TEXT REFERENCES mt_users(id) ON DELETE RESTRICT,
  email TEXT NOT NULL,
  purpose TEXT NOT NULL CHECK (purpose IN ('verify','recovery')),
  mode TEXT NOT NULL CHECK (mode IN ('sandbox','smtp')),
  result TEXT NOT NULL,
  base_url_snapshot TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_resources (
  id TEXT PRIMARY KEY,
  owner_org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  kind TEXT NOT NULL CHECK (kind IN ('asset','community_edg')),
  scope TEXT NOT NULL CHECK (scope IN ('tenant','public_asset','community_edg')),
  payload_json TEXT NOT NULL,
  created_by_user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  CHECK ((scope='public_asset' AND kind='asset') OR scope<>'public_asset'),
  CHECK ((scope='community_edg' AND kind='community_edg') OR scope<>'community_edg')
);

CREATE TABLE IF NOT EXISTS mt_resource_shares (
  resource_id TEXT NOT NULL REFERENCES mt_resources(id) ON DELETE RESTRICT,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  created_at_ms BIGINT NOT NULL,
  PRIMARY KEY (resource_id,org_id)
);

CREATE TABLE IF NOT EXISTS mt_plans (
  code TEXT PRIMARY KEY,
  version INTEGER NOT NULL CHECK (version > 0),
  name TEXT NOT NULL,
  price_minor BIGINT NOT NULL CHECK (price_minor >= 0),
  currency TEXT NOT NULL,
  token_quota BIGINT NOT NULL CHECK (token_quota >= 0),
  edg_quota BIGINT NOT NULL CHECK (edg_quota >= 0),
  quota_period TEXT NOT NULL CHECK (quota_period IN ('day','week','month')),
  token_soft_limit BIGINT NOT NULL CHECK (token_soft_limit >= 0),
  token_hard_limit BIGINT NOT NULL CHECK (token_hard_limit >= token_soft_limit),
  edg_soft_limit BIGINT NOT NULL CHECK (edg_soft_limit >= 0),
  edg_hard_limit BIGINT NOT NULL CHECK (edg_hard_limit >= edg_soft_limit),
  token_overage_policy TEXT NOT NULL CHECK (token_overage_policy IN ('reject','throttle','degrade')),
  edg_overage_policy TEXT NOT NULL CHECK (edg_overage_policy IN ('reject','throttle','degrade')),
  active INTEGER NOT NULL CHECK (active IN (0,1)),
  updated_at_ms BIGINT NOT NULL,
  tier_id TEXT
);

CREATE TABLE IF NOT EXISTS mt_campaigns (
  id TEXT PRIMARY KEY,
  starts_at_ms BIGINT NOT NULL,
  ends_at_ms BIGINT NOT NULL,
  percent_off INTEGER NOT NULL CHECK (percent_off BETWEEN 0 AND 100),
  priority INTEGER NOT NULL,
  active INTEGER NOT NULL CHECK (active IN (0,1)),
  updated_at_ms BIGINT NOT NULL,
  CHECK (ends_at_ms > starts_at_ms)
);

CREATE TABLE IF NOT EXISTS mt_orders (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  idempotency_key TEXT NOT NULL,
  plan_code TEXT NOT NULL REFERENCES mt_plans(code) ON DELETE RESTRICT,
  plan_version INTEGER NOT NULL,
  plan_snapshot_json TEXT NOT NULL,
  campaign_snapshot_json TEXT NOT NULL,
  amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
  currency TEXT NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('sandbox','wechat','alipay','stripe')),
  provider_order_id TEXT,
  status TEXT NOT NULL CHECK (status IN ('created','pending','paid','failed','refunded')),
  callback_base_url TEXT NOT NULL,
  notify_url TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  paid_at_ms BIGINT,
  refunded_at_ms BIGINT,
  UNIQUE (org_id,user_id,idempotency_key),
  UNIQUE (provider,provider_order_id)
);

CREATE TABLE IF NOT EXISTS mt_payment_events (
  provider TEXT NOT NULL,
  event_id TEXT NOT NULL,
  order_id TEXT NOT NULL REFERENCES mt_orders(id) ON DELETE RESTRICT,
  event_type TEXT NOT NULL CHECK (event_type IN ('pending','paid','failed','refunded')),
  payload_hash TEXT NOT NULL,
  received_at_ms BIGINT NOT NULL,
  PRIMARY KEY (provider,event_id)
);

CREATE TABLE IF NOT EXISTS mt_entitlements (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  plan_code TEXT NOT NULL REFERENCES mt_plans(code) ON DELETE RESTRICT,
  plan_version INTEGER NOT NULL,
  source_order_id TEXT NOT NULL UNIQUE REFERENCES mt_orders(id) ON DELETE RESTRICT,
  status TEXT NOT NULL CHECK (status IN ('active','revoked')),
  starts_at_ms BIGINT NOT NULL,
  ends_at_ms BIGINT,
  revoked_at_ms BIGINT,
  created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_quota_balances (
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  unit TEXT NOT NULL CHECK (unit IN ('token','edg_cache')),
  period_start_ms BIGINT NOT NULL,
  period_end_ms BIGINT NOT NULL,
  granted BIGINT NOT NULL CHECK (granted >= 0),
  consumed BIGINT NOT NULL CHECK (consumed >= 0),
  soft_limit BIGINT NOT NULL CHECK (soft_limit >= 0),
  hard_limit BIGINT NOT NULL CHECK (hard_limit >= soft_limit),
  overage_policy TEXT NOT NULL CHECK (overage_policy IN ('reject','throttle','degrade')),
  updated_at_ms BIGINT NOT NULL,
  PRIMARY KEY (org_id,unit,period_start_ms),
  CHECK (period_end_ms > period_start_ms)
);

CREATE TABLE IF NOT EXISTS mt_quota_ledger (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  unit TEXT NOT NULL CHECK (unit IN ('token','edg_cache')),
  period_start_ms BIGINT NOT NULL,
  reason TEXT NOT NULL CHECK (reason IN ('grant','consumption','refund','adjustment')),
  source_type TEXT NOT NULL CHECK (source_type IN ('period','usage','refund','admin')),
  source_id TEXT NOT NULL,
  granted_delta BIGINT NOT NULL,
  consumed_delta BIGINT NOT NULL CHECK (consumed_delta >= 0),
  delta BIGINT NOT NULL,
  metering_state TEXT NOT NULL DEFAULT 'METERED' CHECK (metering_state='METERED'),
  created_at_ms BIGINT NOT NULL,
  CHECK (delta = granted_delta - consumed_delta),
  UNIQUE (org_id,unit,period_start_ms,reason,source_type,source_id),
  FOREIGN KEY (org_id,unit,period_start_ms)
    REFERENCES mt_quota_balances(org_id,unit,period_start_ms) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS mt_metering_ledger (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  unit TEXT NOT NULL CHECK (unit IN ('token','edg_cache')),
  period_start_ms BIGINT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('METERED','NOT_EVALUATED','NATIVE_NO_DECISION','UNMETERED')),
  traffic_class TEXT NOT NULL CHECK (traffic_class IN ('production','asset_download','public_race')),
  source_id TEXT NOT NULL,
  usage_amount BIGINT CHECK (usage_amount >= 0),
  saved_amount BIGINT CHECK (saved_amount >= 0),
  host_known_model_tool_rounds BIGINT CHECK (host_known_model_tool_rounds >= 0),
  created_at_ms BIGINT NOT NULL,
  UNIQUE (org_id,unit,traffic_class,source_id),
  CHECK ((state='METERED' AND usage_amount IS NOT NULL)
    OR (state<>'METERED' AND usage_amount IS NULL AND saved_amount IS NULL
        AND host_known_model_tool_rounds IS NULL)),
  CHECK (traffic_class='production' OR (saved_amount IS NULL AND host_known_model_tool_rounds IS NULL))
);

CREATE TABLE IF NOT EXISTS mt_audit_log (
  id TEXT PRIMARY KEY,
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user','admin','system')),
  actor_id TEXT NOT NULL,
  action TEXT NOT NULL,
  object_type TEXT NOT NULL,
  object_id TEXT NOT NULL,
  request_id TEXT NOT NULL,
  before_json TEXT,
  after_json TEXT,
  result TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mt_device_grants (
  device_code_hash TEXT PRIMARY KEY,
  user_code TEXT NOT NULL UNIQUE,
  client_name TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('pending','approved','denied','consumed')),
  user_id TEXT REFERENCES mt_users(id) ON DELETE RESTRICT,
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  base_url_snapshot TEXT NOT NULL,
  interval_seconds INTEGER NOT NULL CHECK (interval_seconds > 0),
  created_at_ms BIGINT NOT NULL,
  expires_at_ms BIGINT NOT NULL,
  verified_at_ms BIGINT,
  consumed_at_ms BIGINT
);

CREATE TABLE IF NOT EXISTS mtq_deployment_actions (
  action_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  task_id TEXT NOT NULL,
  side_effect_class TEXT NOT NULL CHECK (side_effect_class IN ('Provisioning','Execution','ReadOnly')),
  executed INTEGER NOT NULL CHECK (executed IN (0,1)),
  reused INTEGER NOT NULL CHECK (reused IN (0,1)),
  smoke_passed INTEGER NOT NULL CHECK (smoke_passed IN (0,1)),
  executed_at_ms BIGINT,
  CHECK (NOT (side_effect_class='Provisioning' AND reused=1)),
  CHECK (NOT (side_effect_class='Provisioning' AND executed=1 AND smoke_passed=0))
);

CREATE TABLE IF NOT EXISTS mtq_calibration_baselines (
  baseline_receipt_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  quality_floor_bp INTEGER NOT NULL CHECK (quality_floor_bp BETWEEN 0 AND 10000),
  actor_q_bp INTEGER NOT NULL CHECK (actor_q_bp BETWEEN 0 AND 10000),
  sample_count INTEGER NOT NULL CHECK (sample_count >= 0),
  calibration_state TEXT NOT NULL CHECK (calibration_state IN ('Uncalibrated','Calibrated')),
  provenance TEXT NOT NULL CHECK (provenance IN ('measured','synthetic')),
  baseline_produced_by TEXT NOT NULL CHECK (baseline_produced_by IN ('IndependentVerifier','OfflineRegressionJudge')),
  guard_version TEXT NOT NULL,
  tool_versions_hash TEXT NOT NULL,
  model_version TEXT NOT NULL,
  verifier_kind TEXT NOT NULL CHECK (verifier_kind IN ('DeterministicRule','IndependentModel','RegressionSuite')),
  measured_at_ms BIGINT NOT NULL,
  report_ref TEXT NOT NULL,
  CHECK (calibration_state<>'Calibrated' OR (provenance='measured' AND sample_count>=30 AND report_ref<>'' AND verifier_kind<>'DeterministicRule')),
  CHECK (provenance<>'synthetic' OR calibration_state='Uncalibrated')
);

CREATE TABLE IF NOT EXISTS mtq_quality_receipts (
  receipt_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  node_id TEXT NOT NULL,
  guard_version TEXT NOT NULL,
  tool_versions_hash TEXT NOT NULL,
  model_version TEXT NOT NULL,
  actor_q_bp INTEGER NOT NULL,
  reuse_q_bp INTEGER NOT NULL,
  delta_q_bp INTEGER NOT NULL,
  saved_tokens INTEGER NOT NULL CHECK (saved_tokens >= 0),
  verification_budget INTEGER NOT NULL CHECK (verification_budget >= 0),
  verifier_kind TEXT NOT NULL CHECK (verifier_kind IN ('DeterministicRule','IndependentModel','RegressionSuite')),
  verifier_conf_bp INTEGER NOT NULL CHECK (verifier_conf_bp BETWEEN 0 AND 10000),
  deployment_executed INTEGER NOT NULL CHECK (deployment_executed IN (0,1)),
  deployment_smoke_passed INTEGER NOT NULL CHECK (deployment_smoke_passed IN (0,1)),
  verdict TEXT NOT NULL CHECK (verdict IN ('VerifiedReuse','RejectToActor','RecommendOnly')),
  quality_floor_bp INTEGER NOT NULL CHECK (quality_floor_bp BETWEEN 0 AND 10000),
  baseline_receipt_id TEXT NOT NULL,
  calibration_state TEXT NOT NULL CHECK (calibration_state IN ('Uncalibrated','Calibrated')),
  recorded_at_ms BIGINT NOT NULL,
  CHECK (delta_q_bp = reuse_q_bp-actor_q_bp),
  CHECK (verdict<>'VerifiedReuse' OR (delta_q_bp>=0 AND deployment_executed=1 AND deployment_smoke_passed=1
    AND saved_tokens>0 AND verifier_kind<>'DeterministicRule' AND calibration_state='Calibrated'
    AND baseline_receipt_id<>'' AND reuse_q_bp>=quality_floor_bp))
);

CREATE TABLE IF NOT EXISTS mtq_reuse_audit (
  audit_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  node_id TEXT NOT NULL,
  hit_kind TEXT NOT NULL CHECK (hit_kind IN ('ExactHit','SemanticHit','CallbackBypass')),
  verdict TEXT NOT NULL CHECK (verdict IN ('VerifiedReuse','RejectToActor','RecommendOnly')),
  reject_reason TEXT,
  receipt_json TEXT NOT NULL,
  guard_json TEXT NOT NULL,
  token_saved INTEGER NOT NULL,
  guard_cost_us INTEGER NOT NULL,
  recorded_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS mtq_quality_budget_ledger (
  quality_budget_entry_id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  quality_period_key TEXT NOT NULL,
  actor_tokens_budget INTEGER NOT NULL CHECK (actor_tokens_budget >= 0),
  actor_tokens_used INTEGER NOT NULL CHECK (actor_tokens_used >= 0),
  saved_tokens INTEGER NOT NULL CHECK (saved_tokens >= 0),
  verification_budget INTEGER NOT NULL CHECK (verification_budget >= 0),
  verification_spent INTEGER NOT NULL CHECK (verification_spent >= 0),
  recorded_at_ms BIGINT NOT NULL,
  CHECK (verification_spent <= verification_budget),
  CHECK (verification_budget <= saved_tokens)
);

CREATE INDEX IF NOT EXISTS idx_mt_memberships_user ON mt_memberships(user_id,org_id);
CREATE INDEX IF NOT EXISTS idx_mt_sessions_user ON mt_sessions(user_id,revoked_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_email_tokens_user ON mt_email_tokens(user_id,purpose,expires_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_resources_owner ON mt_resources(owner_org_id,kind,scope);
CREATE INDEX IF NOT EXISTS idx_mt_shares_org ON mt_resource_shares(org_id,resource_id);
CREATE INDEX IF NOT EXISTS idx_mt_orders_org ON mt_orders(org_id,created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_orders_provider ON mt_orders(provider,provider_order_id,status);
CREATE INDEX IF NOT EXISTS idx_mt_entitlements_org ON mt_entitlements(org_id,status,starts_at_ms,ends_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_ledger_account ON mt_quota_ledger(org_id,unit,period_start_ms,created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_audit_target ON mt_audit_log(org_id,object_type,object_id,created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_metering_account ON mt_metering_ledger(org_id,unit,period_start_ms,traffic_class);

CREATE VIEW IF NOT EXISTS mt_metering_report AS
SELECT
  org_id,
  unit,
  period_start_ms,
  SUM(CASE WHEN state='METERED' AND traffic_class='production' THEN usage_amount END) AS usage_amount,
  SUM(CASE WHEN state='METERED' AND traffic_class='production' THEN saved_amount END) AS saved_amount,
  COALESCE(SUM(CASE WHEN traffic_class='production' THEN host_known_model_tool_rounds ELSE 0 END),0) AS host_known_model_tool_rounds,
  COALESCE(SUM(CASE WHEN state='UNMETERED' THEN 1 ELSE 0 END),0) AS unmetered_events,
  COALESCE(SUM(CASE WHEN state='NOT_EVALUATED' THEN 1 ELSE 0 END),0) AS not_evaluated_events,
  COALESCE(SUM(CASE WHEN state='NATIVE_NO_DECISION' THEN 1 ELSE 0 END),0) AS native_no_decision_events
FROM mt_metering_ledger
GROUP BY org_id,unit,period_start_ms;
