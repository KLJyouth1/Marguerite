-- 013_balance_floor_zero：余额下限改回 0（已定口径，2026-11-30）。
--
-- 依据：余额下限为 0（结算扣到 0 为止，余额永不为负）；宽限 -50 只是
-- 预检放行额度（余额 - 预估 >= -50 即可开工），不是余额下限；欠账上限
-- 500 只在 mt_deferred_debts 表里执行（决定 3，迁移 012）。
-- 数据模型 §2.1.1 / §3.4 的 CHECK >= 0 是对的；011 迁移里的
-- CHECK >= -500 是旧口径，与已定口径抵触。
--
-- 绝不原地改 011（已上桥的迁移只追加不修改）：本迁移用 005 同款
-- 「建新表 → 拷数据 → 删旧表 → 改名」重建两张表，只改两处 CHECK
-- （balance >= -500 → >= 0，balance_after >= -500 → >= 0），
-- 其余定义与 011 一字不改；索引随重建一并恢复。
--
-- 历史负余额行：拷数据时用 MAX(..., 0) 钳到 0（否则新 CHECK 会使迁移
-- 失败）。注意：mt_credit_accounts 只有 org_id、没有 user_id，钳掉的
-- 差额无法归因到具体用户，因此不自动转成 mt_deferred_debts 的欠账行；
-- 应用前须先跑预检（有行须先人工按任务 / 用户归因，把差额记入
-- mt_deferred_debts 再应用）：
--   SELECT org_id, balance FROM mt_credit_accounts WHERE balance < 0;
--   SELECT id, org_id, balance_after FROM mt_credit_ledger WHERE balance_after < 0;
-- 新库（011 → 012 → 013 顺序建库）不可能有负余额行（新版
-- finance_ledger.py 永不写负余额），可直接应用。钳后该组织的对账
-- （余额 = 流水加总）会因历史钳掉的差额而不平，须人工对账处理，
-- 不许把钳掉的差额当成没发生过。
--
-- append-only 触发器随旧表一起删除，migrate_connection 结束后统一
-- 重建（见 005）。MySQL / PostgreSQL 方言验证待 Windows / CI
-- （与 012 相同，见 012 的遗留）。

DROP TABLE IF EXISTS mt_credit_accounts_new;

CREATE TABLE mt_credit_accounts_new (
  org_id TEXT PRIMARY KEY REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  balance BIGINT NOT NULL DEFAULT 0 CHECK (balance >= 0),
  frozen BIGINT NOT NULL DEFAULT 0 CHECK (frozen >= 0),
  total_recharged BIGINT NOT NULL DEFAULT 0 CHECK (total_recharged >= 0),
  total_consumed BIGINT NOT NULL DEFAULT 0 CHECK (total_consumed >= 0),
  total_refunded BIGINT NOT NULL DEFAULT 0 CHECK (total_refunded >= 0),
  total_granted BIGINT NOT NULL DEFAULT 0 CHECK (total_granted >= 0),
  version INTEGER NOT NULL DEFAULT 0 CHECK (version >= 0),
  currency TEXT NOT NULL DEFAULT 'CNY',
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

-- 余额下限为 0：历史负余额行钳到 0（见文件头：须先人工归因，勿静默丢账）。
INSERT INTO mt_credit_accounts_new
(org_id,balance,frozen,total_recharged,total_consumed,total_refunded,
 total_granted,version,currency,created_at_ms,updated_at_ms)
SELECT org_id,MAX(balance,0),frozen,total_recharged,total_consumed,total_refunded,
 total_granted,version,currency,created_at_ms,updated_at_ms
FROM mt_credit_accounts;

DROP TABLE mt_credit_accounts;

ALTER TABLE mt_credit_accounts_new RENAME TO mt_credit_accounts;

DROP TABLE IF EXISTS mt_credit_ledger_new;

CREATE TABLE mt_credit_ledger_new (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  kind TEXT NOT NULL CHECK (kind IN ('recharge','consume','refund','reversal','grant')),
  delta BIGINT NOT NULL CHECK (delta <> 0),
  balance_after BIGINT NOT NULL CHECK (balance_after >= 0),
  idempotency_key TEXT NOT NULL,
  order_id TEXT,
  task_id TEXT,
  source_type TEXT NOT NULL,
  source_id TEXT NOT NULL,
  billing_snapshot_json TEXT,
  reason TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  UNIQUE (org_id, idempotency_key)
);

-- balance_after 下限为 0：历史负快照行钳到 0（见文件头）。
INSERT INTO mt_credit_ledger_new
(id,org_id,user_id,kind,delta,balance_after,idempotency_key,
 order_id,task_id,source_type,source_id,billing_snapshot_json,
 reason,created_at_ms)
SELECT id,org_id,user_id,kind,delta,MAX(balance_after,0),idempotency_key,
 order_id,task_id,source_type,source_id,billing_snapshot_json,
 reason,created_at_ms
FROM mt_credit_ledger;

DROP TABLE mt_credit_ledger;

ALTER TABLE mt_credit_ledger_new RENAME TO mt_credit_ledger;

CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_org_time
  ON mt_credit_ledger(org_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_task ON mt_credit_ledger(task_id);
CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_order ON mt_credit_ledger(order_id);
