-- 014_payouts：提现申请表 mt_payouts（D-09，2026-12-02）。
--
-- 字段口径以 website/admin/finance.html“提现规则”一节为准（财务系统
-- 设计稿同名表此前只存在于设计稿，未进任何迁移；本迁移首次建表）：
-- 金额一律整数分（amount_minor / fee_minor / net_minor）；
-- 状态机 pending → approved → paying → paid，rejected / failed 为终态；
-- 银行卡只存后四位（bank_last4）、实名只存掩码（realname_mask），
-- 完整卡号与身份证号永不入库。
-- paying / paid 由公司对公账户线下出款后登记，本批只实现
-- approve / reject 两条审批路由（pending → approved / rejected）。
CREATE TABLE IF NOT EXISTS mt_payouts (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  amount_minor BIGINT NOT NULL CHECK (amount_minor > 0),
  fee_minor BIGINT NOT NULL DEFAULT 0 CHECK (fee_minor >= 0),
  net_minor BIGINT NOT NULL CHECK (net_minor >= 0),
  status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'paying', 'paid', 'rejected', 'failed')),
  bank_last4 TEXT NOT NULL DEFAULT '',
  realname_mask TEXT NOT NULL DEFAULT '',
  reason TEXT NOT NULL DEFAULT '',
  decided_by TEXT,
  decided_at_ms BIGINT,
  paid_at_ms BIGINT,
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mt_payouts_status
  ON mt_payouts (status, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_payouts_user
  ON mt_payouts (user_id, created_at_ms);
