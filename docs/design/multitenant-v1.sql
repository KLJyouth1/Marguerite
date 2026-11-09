-- Marguerite 多租户 v1 · SQLite 可执行 DDL
-- 配套设计：docs/design/2026-11-06-multitenant-quality-harness.md
--
-- 本文件的约束不是注释，是硬约束：
--   I1 部署不可跳过 -> deployment_actions 的 CHECK 禁止 Provisioning 被标记 reused
--   I2 质量守恒     -> quality_receipts 的 CHECK 禁止伪造 VerifiedReuse
--   I3 节省再投资   -> quota_ledger 的 CHECK 禁止 verification_spent 超预算
--   I4 标定前不开闸 -> VerifiedReuse 必须绑定 Calibrated 实测基线；合成数据不得标定
-- append-only 由触发器强制（账本、质量回执、标定基线均不可 UPDATE / DELETE）。
--
-- 2026-11-06 增量：离线基线三元组（quality_floor_bp / baseline_receipt_id /
-- calibration_state）四侧同步落盘 —— 本 DDL、quality-receipt-v1.schema.json、
-- scripts/check_quality_gate.py、scripts/verify_multitenant_ddl.py。只改一侧即漂移。
--
-- PostgreSQL 16 的 RLS 等价策略放在文件尾部注释块（SQLite 不支持 CREATE POLICY）。

PRAGMA foreign_keys = ON;

CREATE TABLE tenants (
  tenant_id      TEXT PRIMARY KEY,
  display_name   TEXT NOT NULL,
  plan_code      TEXT NOT NULL DEFAULT 'free'
                 CHECK (plan_code IN ('free','pro','enterprise')),
  status         TEXT NOT NULL DEFAULT 'active'
                 CHECK (status IN ('active','suspended','closed')),
  created_at_ms  INTEGER NOT NULL,
  updated_at_ms  INTEGER NOT NULL
);

CREATE TABLE identities (
  user_id        TEXT PRIMARY KEY,
  tenant_id      TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  subject        TEXT NOT NULL,
  provider       TEXT NOT NULL,
  role           TEXT NOT NULL DEFAULT 'member'
                 CHECK (role IN ('owner','admin','member')),
  created_at_ms  INTEGER NOT NULL,
  UNIQUE (provider, subject)
);

CREATE TABLE auth_sessions (
  session_id        TEXT PRIMARY KEY,
  user_id           TEXT NOT NULL REFERENCES identities(user_id) ON DELETE RESTRICT,
  tenant_id         TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  device_code_hash  TEXT NOT NULL,
  issued_at_ms      INTEGER NOT NULL,
  expires_at_ms     INTEGER NOT NULL,
  revoked           INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0,1))
);

CREATE TABLE subscriptions (
  subscription_id  TEXT PRIMARY KEY,
  tenant_id        TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  plan_code        TEXT NOT NULL
                   CHECK (plan_code IN ('free','pro','enterprise')),
  period_start_ms  INTEGER NOT NULL,
  period_end_ms    INTEGER NOT NULL,
  status           TEXT NOT NULL DEFAULT 'active'
                   CHECK (status IN ('active','past_due','cancelled')),
  payment_ref      TEXT,
  UNIQUE (tenant_id, period_start_ms),
  CHECK (period_end_ms > period_start_ms)
);

-- 灰度与权益：rollout_pct 让「灰度中」「仅企业版」成为可审计数据，而不是 UI 隐藏。
CREATE TABLE entitlements (
  entitlement_id  TEXT PRIMARY KEY,
  tenant_id       TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  feature_key     TEXT NOT NULL,
  enabled         INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
  rollout_pct     INTEGER NOT NULL DEFAULT 0 CHECK (rollout_pct BETWEEN 0 AND 100),
  source          TEXT NOT NULL DEFAULT 'plan'
                  CHECK (source IN ('plan','override','campaign')),
  expires_at_ms   INTEGER,
  UNIQUE (tenant_id, feature_key, source)
);

-- 双账本：Actor 预算 + 验证预算。entry_id 是幂等键。
CREATE TABLE quota_ledger (
  entry_id               TEXT PRIMARY KEY,
  tenant_id              TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  user_id                TEXT NOT NULL REFERENCES identities(user_id) ON DELETE RESTRICT,
  period_key             TEXT NOT NULL,
  actor_tokens_budget    INTEGER NOT NULL DEFAULT 0 CHECK (actor_tokens_budget >= 0),
  actor_tokens_used      INTEGER NOT NULL DEFAULT 0 CHECK (actor_tokens_used >= 0),
  saved_tokens           INTEGER NOT NULL DEFAULT 0 CHECK (saved_tokens >= 0),
  verification_budget    INTEGER NOT NULL DEFAULT 0 CHECK (verification_budget >= 0),
  verification_spent     INTEGER NOT NULL DEFAULT 0 CHECK (verification_spent >= 0),
  recorded_at_ms         INTEGER NOT NULL,
  CHECK (verification_spent <= verification_budget),
  CHECK (verification_budget <= saved_tokens)
);

-- I1：部署类动作必须真实执行，且永不被标记为复用。
CREATE TABLE deployment_actions (
  action_id          TEXT PRIMARY KEY,
  tenant_id          TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  task_id            TEXT NOT NULL,
  side_effect_class  TEXT NOT NULL
                     CHECK (side_effect_class IN ('Provisioning','Execution','ReadOnly')),
  executed           INTEGER NOT NULL DEFAULT 0 CHECK (executed IN (0,1)),
  reused             INTEGER NOT NULL DEFAULT 0 CHECK (reused IN (0,1)),
  smoke_passed       INTEGER NOT NULL DEFAULT 0 CHECK (smoke_passed IN (0,1)),
  executed_at_ms     INTEGER,
  CHECK (NOT (side_effect_class = 'Provisioning' AND reused = 1)),
  CHECK (NOT (side_effect_class = 'Provisioning' AND executed = 1 AND smoke_passed = 0))
);

-- I4：离线基线。真相源是 append-only 快照，每次标定产生新行，不覆盖旧值。
-- baseline_produced_by 的枚举里根本没有 ActorSelf —— 评估者分离由类型系统硬编码。
-- provenance=synthetic 只能停在 Uncalibrated，合成基准永不获准切换自动复用。
-- sample_count >= 30 是工程下限占位，不是统计功效计算结果；实测标定协议确定后回填，
-- 该项已登记在 docs/audit/2026-11-06-measurement-gap-register.md 的待标定项。
-- 不建外键：回执是 append-only 历史证据，可能引用已归档的旧基线；引用有效性由
-- calibrate_quality_gate.py 与守卫校验，不用外键阻止历史写入。
CREATE TABLE calibration_baselines (
  baseline_receipt_id   TEXT PRIMARY KEY,
  tenant_id             TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  quality_floor_bp      INTEGER NOT NULL CHECK (quality_floor_bp BETWEEN 0 AND 10000),
  actor_q_bp            INTEGER NOT NULL CHECK (actor_q_bp BETWEEN 0 AND 10000),
  sample_count          INTEGER NOT NULL CHECK (sample_count >= 0),
  calibration_state     TEXT NOT NULL
                        CHECK (calibration_state IN ('Uncalibrated','Calibrated')),
  provenance            TEXT NOT NULL
                        CHECK (provenance IN ('measured','synthetic')),
  baseline_produced_by  TEXT NOT NULL
                        CHECK (baseline_produced_by IN ('IndependentVerifier','OfflineRegressionJudge')),
  guard_version         TEXT NOT NULL,
  tool_versions_hash    TEXT NOT NULL,
  model_version         TEXT NOT NULL,
  verifier_kind         TEXT NOT NULL
                        CHECK (verifier_kind IN ('DeterministicRule','IndependentModel','RegressionSuite')),
  measured_at_ms        INTEGER NOT NULL,
  report_ref            TEXT NOT NULL DEFAULT '',
  CHECK (calibration_state <> 'Calibrated' OR (
      provenance = 'measured'
      AND sample_count >= 30
      AND report_ref <> ''
      AND verifier_kind <> 'DeterministicRule'
  )),
  CHECK (provenance <> 'synthetic' OR calibration_state = 'Uncalibrated')
);

-- I2：VerifiedReuse 四要件由数据库强制，应用层绕不过去。
-- 2026-11-06 追加 I4：还须绑定已标定的实测基线，且观测质量不低于下界。
CREATE TABLE quality_receipts (
  receipt_id                TEXT PRIMARY KEY,
  tenant_id                 TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  node_id                   TEXT NOT NULL,
  guard_version             TEXT NOT NULL,
  tool_versions_hash        TEXT NOT NULL,
  model_version             TEXT NOT NULL,
  actor_q_bp                INTEGER NOT NULL,
  reuse_q_bp                INTEGER NOT NULL,
  delta_q_bp                INTEGER NOT NULL,
  saved_tokens              INTEGER NOT NULL DEFAULT 0 CHECK (saved_tokens >= 0),
  verification_budget       INTEGER NOT NULL DEFAULT 0 CHECK (verification_budget >= 0),
  verifier_kind             TEXT NOT NULL
                            CHECK (verifier_kind IN ('DeterministicRule','IndependentModel','RegressionSuite')),
  verifier_conf_bp          INTEGER NOT NULL CHECK (verifier_conf_bp BETWEEN 0 AND 10000),
  deployment_executed       INTEGER NOT NULL DEFAULT 0 CHECK (deployment_executed IN (0,1)),
  deployment_smoke_passed   INTEGER NOT NULL DEFAULT 0 CHECK (deployment_smoke_passed IN (0,1)),
  verdict                   TEXT NOT NULL
                            CHECK (verdict IN ('VerifiedReuse','RejectToActor','RecommendOnly')),
  quality_floor_bp          INTEGER NOT NULL DEFAULT 0
                            CHECK (quality_floor_bp BETWEEN 0 AND 10000),
  baseline_receipt_id       TEXT NOT NULL DEFAULT '',
  calibration_state         TEXT NOT NULL DEFAULT 'Uncalibrated'
                            CHECK (calibration_state IN ('Uncalibrated','Calibrated')),
  recorded_at_ms            INTEGER NOT NULL,
  CHECK (delta_q_bp = reuse_q_bp - actor_q_bp),
  CHECK (verdict <> 'VerifiedReuse' OR (
      delta_q_bp >= 0
      AND deployment_executed = 1
      AND deployment_smoke_passed = 1
      AND saved_tokens > 0
      AND verifier_kind <> 'DeterministicRule'
      AND calibration_state = 'Calibrated'
      AND baseline_receipt_id <> ''
      AND reuse_q_bp >= quality_floor_bp
  ))
);

CREATE TABLE reuse_audit (
  audit_id          TEXT PRIMARY KEY,
  tenant_id         TEXT NOT NULL REFERENCES tenants(tenant_id) ON DELETE RESTRICT,
  node_id           TEXT NOT NULL,
  hit_kind          TEXT NOT NULL
                    CHECK (hit_kind IN ('ExactHit','SemanticHit','CallbackBypass')),
  verdict           TEXT NOT NULL
                    CHECK (verdict IN ('VerifiedReuse','RejectToActor','RecommendOnly')),
  reject_reason     TEXT,
  receipt_json      TEXT NOT NULL,
  guard_json        TEXT NOT NULL,
  token_saved       INTEGER NOT NULL DEFAULT 0,
  guard_cost_us     INTEGER NOT NULL DEFAULT 0,
  recorded_at_ms    INTEGER NOT NULL
);

CREATE TRIGGER quota_ledger_no_update BEFORE UPDATE ON quota_ledger
BEGIN SELECT RAISE(ABORT, 'quota_ledger is append-only'); END;

CREATE TRIGGER quota_ledger_no_delete BEFORE DELETE ON quota_ledger
BEGIN SELECT RAISE(ABORT, 'quota_ledger is append-only'); END;

CREATE TRIGGER quality_receipts_no_update BEFORE UPDATE ON quality_receipts
BEGIN SELECT RAISE(ABORT, 'quality_receipts is append-only'); END;

CREATE TRIGGER quality_receipts_no_delete BEFORE DELETE ON quality_receipts
BEGIN SELECT RAISE(ABORT, 'quality_receipts is append-only'); END;

CREATE TRIGGER calibration_baselines_no_update BEFORE UPDATE ON calibration_baselines
BEGIN SELECT RAISE(ABORT, 'calibration_baselines is append-only'); END;

CREATE TRIGGER calibration_baselines_no_delete BEFORE DELETE ON calibration_baselines
BEGIN SELECT RAISE(ABORT, 'calibration_baselines is append-only'); END;

-- 对账视图：净节省 = 省下 - 验证实耗；只统计合法 VerifiedReuse。
CREATE VIEW v_tenant_budget AS
SELECT
  q.tenant_id,
  q.period_key,
  SUM(q.actor_tokens_used)                       AS actor_used,
  SUM(q.saved_tokens)                            AS saved,
  SUM(q.verification_spent)                      AS verification_spent,
  SUM(q.saved_tokens - q.verification_spent)     AS net_saved
FROM quota_ledger q
GROUP BY q.tenant_id, q.period_key;

-- 质量守恒视图：每一条 VerifiedReuse 都必须能出示 ΔQ 与部署冒烟证据。
CREATE VIEW v_quality_guard AS
SELECT
  r.tenant_id,
  r.node_id,
  r.delta_q_bp,
  r.saved_tokens,
  r.verifier_kind,
  r.verifier_conf_bp,
  r.deployment_executed,
  r.deployment_smoke_passed,
  r.guard_version,
  r.tool_versions_hash,
  r.model_version,
  r.quality_floor_bp,
  r.baseline_receipt_id,
  r.calibration_state
FROM quality_receipts r
WHERE r.verdict = 'VerifiedReuse' AND r.delta_q_bp >= 0
  AND r.calibration_state = 'Calibrated';

CREATE INDEX idx_receipts_tenant_node ON quality_receipts(tenant_id, node_id);
CREATE INDEX idx_quota_tenant_period  ON quota_ledger(tenant_id, period_key);
CREATE INDEX idx_actions_tenant_task ON deployment_actions(tenant_id, task_id);
CREATE INDEX idx_baselines_tenant    ON calibration_baselines(tenant_id, measured_at_ms);

/* ---------------------------------------------------------------------------
PostgreSQL 16 等价隔离策略（非 SQLite 语法，不参与上面的 executescript）：

  ALTER TABLE tenants            ENABLE ROW LEVEL SECURITY;
  ALTER TABLE identities         ENABLE ROW LEVEL SECURITY;
  ALTER TABLE auth_sessions      ENABLE ROW LEVEL SECURITY;
  ALTER TABLE subscriptions      ENABLE ROW LEVEL SECURITY;
  ALTER TABLE entitlements       ENABLE ROW LEVEL SECURITY;
  ALTER TABLE quota_ledger       ENABLE ROW LEVEL SECURITY;
  ALTER TABLE deployment_actions ENABLE ROW LEVEL SECURITY;
  ALTER TABLE quality_receipts   ENABLE ROW LEVEL SECURITY;
  ALTER TABLE reuse_audit        ENABLE ROW LEVEL SECURITY;
  ALTER TABLE calibration_baselines ENABLE ROW LEVEL SECURITY;

  -- 每表一策；tenant_id 来自已验签 JWT claim，绝不取自请求体。
  CREATE POLICY tenant_isolation ON quality_receipts
    USING      (tenant_id = current_setting('app.tenant_id', true))
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true));
  -- 其余九表同构，逐表建立，不共用默认租户回落。

  -- 每请求事务内：
  BEGIN;
  SET LOCAL app.tenant_id = '<verified-jwt-claim>';
  ... statements ...
  COMMIT;

  -- 应用连接使用非 BYPASSRLS 角色；迁移角色单独授予，不混用。
  -- 缺失或未设置 app.tenant_id 时 current_setting(..., true) 返回 NULL，
  -- 比较结果为 NULL -> 零行可见，符合「缺失即拒」而非「回落到默认租户」。
--------------------------------------------------------------------------- */
