-- 012_deferred_debts：递延欠账表（决定 3，P3，2026-11-30）。
--
-- 依据：Noah 授权 Muse 定夺的三项 P3 决定之三——任务跑完余额不足时，
-- 超支的积分记入本表；单用户未结欠账上限 500 积分，超限不再宽限，
-- 直接拦截新任务并提示充值；下次充值先按创建时间顺序抵扣未结欠账，
-- 抵扣完余额才增加。
--
-- 本表是负债表，不是余额表：欠账只追加行（status='open'），结算时
-- 把状态置 'settled'；账本流水（mt_quota_ledger / mt_credit_ledger）
-- 仍只追加、不修改。时间字段沿用仓库惯例用 *_ms（BIGINT 毫秒戳），
-- 对应决定原文的 created_at / settled_at。
--
-- 字段：
--   id             行 id（uuid hex，见 app.multitenant.util.new_id）；
--   user_id        欠账用户（mt_users.id）；
--   org_id         欠账发生时的组织（mt_orgs.id；可空——充值抵扣按
--                  user 查，与组织无关）；
--   credits        欠账积分，正整数（CHECK > 0）；
--   source_task_id 欠账来源任务，即结算 usage_id（relay:<request-id>），
--                  与 (user_id) 组成唯一键，重复记账只记一次；
--   created_at_ms  记账毫秒戳；settled_at_ms 结清毫秒戳（未结为 NULL）；
--   status         open / settled / waived。
--
-- 充值抵扣与上限判定见 server/app/relay.py（_LiveMetering 的
-- record_deferred_debt / open_deferred_total /
-- settle_deferred_debts_on_recharge）与 server/app/relay_credits.py
-- 的纯函数 allocate_recharge_to_debts / deferred_debt_blocked；
-- 分配口径只此一处，不另造一套。

CREATE TABLE IF NOT EXISTS mt_deferred_debts (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES mt_users(id) ON DELETE RESTRICT,
  org_id TEXT REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  credits BIGINT NOT NULL CHECK (credits > 0),
  source_task_id TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  settled_at_ms BIGINT,
  status TEXT NOT NULL DEFAULT 'open'
    CHECK (status IN ('open', 'settled', 'waived')),
  UNIQUE (user_id, source_task_id)
);

-- 未结欠账查询 + 充值抵扣排序：按用户、按创建时间顺序取 open 行。
CREATE INDEX IF NOT EXISTS idx_mt_deferred_debts_user_open
  ON mt_deferred_debts(user_id, status, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_mt_deferred_debts_org
  ON mt_deferred_debts(org_id);
CREATE INDEX IF NOT EXISTS idx_mt_deferred_debts_task
  ON mt_deferred_debts(source_task_id);
