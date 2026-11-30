-- 011_finance_ledger：财务账本一阶段（阶段 1：账本与充值 / 消耗记账）。
--
-- 依据：docs/design/financial-system-2026-11-30.md §2 / §6 阶段 1、
-- docs/design/financial-data-model-2026-11-30.md §2.1–§2.2、
-- 落地说明 docs/design/financial-ledger-stage1-2026-11-30.md。
--
-- 建三张表：
--   mt_chart_of_accounts（科目字典，最小可用 13 个科目，行由
--     app/finance_ledger.py 的 ensure_chart_of_accounts() 幂等播种，
--     不在本迁移里写死时间戳）；
--   mt_credit_accounts（积分账户：余额 / 冻结 / 累计 / 乐观锁版本）；
--   mt_credit_ledger（积分流水：只追加，幂等唯一键）。
--
-- 两处与数据模型文档的落地偏差（均在落地说明里写清原因，不静默改）：
--   1. 不另建 mt_cash_ledger：002_billing 的 mt_ledger_entries 已是
--      通用复式总账（entry_group / account_id / direction /
--      amount_minor / idempotency_key / balance_after_minor / actor），
--      字段比数据模型 §2.2.2 的 mt_cash_ledger 只多不少；两套总账并存
--      会对不上账，故合并为一张，现金分录写 mt_ledger_entries，
--      科目由 mt_chart_of_accounts.code 映射到 mt_accounts 行。
--   2. 余额允许短暂为负到 -500：数据模型 §2.1.1 / §3.4 写 balance
--      CHECK >= 0，但主文档 §2.5（任务跑完再提示、欠账抵扣、上限 500）
--      要求透支；以主文档 §2.5 为准，CHECK (balance >= -500)，
--      balance_after 同理。数据模型该两处待修订（见落地说明 §2）。
--
-- 只做阶段 1：不建分成 / 结算 / 提现 / 对账 / 订阅表（阶段 2–4），
-- 不接真实支付（商户号未定，provider_order_id 在阶段 1 恒为空）。

CREATE TABLE IF NOT EXISTS mt_chart_of_accounts (
  code TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('asset','liability','income','cost','expense')),
  parent_code TEXT REFERENCES mt_chart_of_accounts(code) ON DELETE RESTRICT,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

-- 积分账户：按组织开户。balance 可短暂为负（透支欠账），下限 -500
-- 见主文档 §2.5；frozen 是冻结额（与消耗含义不同，单列）。
CREATE TABLE IF NOT EXISTS mt_credit_accounts (
  org_id TEXT PRIMARY KEY REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  balance BIGINT NOT NULL DEFAULT 0 CHECK (balance >= -500),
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

-- 积分流水：只追加。delta != 0（无变动不写流水）；balance_after 是
-- 写账后余额快照（可为负到 -500，见上）；幂等键在同一组织内唯一。
CREATE TABLE IF NOT EXISTS mt_credit_ledger (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  kind TEXT NOT NULL CHECK (kind IN ('recharge','consume','refund','reversal','grant')),
  delta BIGINT NOT NULL CHECK (delta <> 0),
  balance_after BIGINT NOT NULL CHECK (balance_after >= -500),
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

CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_org_time
  ON mt_credit_ledger(org_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_task ON mt_credit_ledger(task_id);
CREATE INDEX IF NOT EXISTS idx_mt_credit_ledger_order ON mt_credit_ledger(order_id);
