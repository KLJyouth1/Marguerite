-- 003_tier_ops：档位级运营能力的可审计落表。
--
-- 设计边界：
-- * 群体发卡拆成「批次」与「逐组织项目」两层：批次负责幂等与总状态，
--   项目负责失败隔离与重试；两者都只保存事实，不保存重置卡明文。
-- * 充值送的每次命中写一条兑换记录，单用户上限与「送了几次」都从这里数，
--   不依赖内存计数，也不允许后台改一次余额却留下两笔赠送。
-- * 迁移必须幂等：老库启动时只创建缺失的表与索引。

CREATE TABLE IF NOT EXISTS mt_reset_card_grants (
  id TEXT PRIMARY KEY,
  idempotency_key TEXT UNIQUE,
  actor_id TEXT NOT NULL,
  filter_json TEXT NOT NULL DEFAULT '{}',
  count_per_org INTEGER NOT NULL CHECK (count_per_org BETWEEN 1 AND 100),
  expires_at_ms BIGINT,
  reason TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK (status IN ('running','completed','partial','failed')),
  total_orgs INTEGER NOT NULL DEFAULT 0 CHECK (total_orgs >= 0),
  succeeded_orgs INTEGER NOT NULL DEFAULT 0 CHECK (succeeded_orgs >= 0),
  failed_orgs INTEGER NOT NULL DEFAULT 0 CHECK (failed_orgs >= 0),
  cards_issued INTEGER NOT NULL DEFAULT 0 CHECK (cards_issued >= 0),
  last_error TEXT NOT NULL DEFAULT '',
  created_at_ms BIGINT NOT NULL,
  updated_at_ms BIGINT NOT NULL,
  completed_at_ms BIGINT
);

CREATE INDEX IF NOT EXISTS idx_mt_reset_card_grants_created
  ON mt_reset_card_grants (created_at_ms DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_mt_reset_card_grants_status
  ON mt_reset_card_grants (status, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS mt_reset_card_grant_items (
  grant_id TEXT NOT NULL,
  org_id TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('pending','issued','failed','skipped')),
  attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  cards_issued INTEGER NOT NULL DEFAULT 0 CHECK (cards_issued >= 0),
  error_code TEXT NOT NULL DEFAULT '',
  error_message TEXT NOT NULL DEFAULT '',
  updated_at_ms BIGINT NOT NULL,
  PRIMARY KEY (grant_id, org_id)
);

CREATE INDEX IF NOT EXISTS idx_mt_reset_card_grant_items_status
  ON mt_reset_card_grant_items (grant_id, status);

CREATE TABLE IF NOT EXISTS mt_recharge_bonus_redemptions (
  id TEXT PRIMARY KEY,
  bonus_id TEXT NOT NULL,
  org_id TEXT NOT NULL,
  user_id TEXT NOT NULL,
  amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
  bonus_stars BIGINT NOT NULL DEFAULT 0 CHECK (bonus_stars >= 0),
  bonus_cards INTEGER NOT NULL DEFAULT 0 CHECK (bonus_cards >= 0),
  source_id TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  UNIQUE (bonus_id, org_id, source_id)
);

CREATE INDEX IF NOT EXISTS idx_mt_recharge_bonus_redemptions_rule
  ON mt_recharge_bonus_redemptions (bonus_id, org_id, created_at_ms DESC);
