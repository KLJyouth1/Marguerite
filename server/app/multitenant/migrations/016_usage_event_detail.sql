-- 016_usage_event_detail：可审计的用量事件明细。
--
-- 既有 mt_metering_ledger.traffic_class 表达生产/资产下载/公开竞速等流量
-- 归属，不能改写成对话/任务/MCP 业务分类。本表通过 metering_id/source_id
-- 与原计量事实关联，并保留配额 usage_id；旧账本的余额、唯一键和幂等语义
-- 均不改变。历史行没有业务上下文，只允许回填为 unclassified。
CREATE TABLE IF NOT EXISTS mt_usage_events (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL REFERENCES mt_orgs(id) ON DELETE RESTRICT,
  user_id TEXT REFERENCES mt_users(id) ON DELETE RESTRICT,
  metering_id TEXT,
  usage_id TEXT NOT NULL,
  source_id TEXT NOT NULL,
  request_id VARCHAR(191),
  provider VARCHAR(191),
  model VARCHAR(191),
  model_status VARCHAR(32) NOT NULL DEFAULT 'missing'
    CHECK (model_status IN ('reported','missing','unknown')),
  model_reason TEXT NOT NULL,
  category VARCHAR(32) NOT NULL DEFAULT 'unclassified'
    CHECK (category IN ('conversation','task','mcp','other','unclassified')),
  category_reason TEXT NOT NULL,
  context_source VARCHAR(191),
  session_id VARCHAR(191),
  conversation_id VARCHAR(191),
  task_id VARCHAR(191),
  run_id VARCHAR(191),
  tool_name VARCHAR(191),
  mcp_server VARCHAR(191),
  traffic_class VARCHAR(32) NOT NULL,
  unit VARCHAR(32) NOT NULL CHECK (unit IN ('token','edg_cache')),
  state VARCHAR(32) NOT NULL,
  period_start_ms BIGINT NOT NULL,
  occurred_at_ms BIGINT NOT NULL,
  occurred_at_source VARCHAR(32) NOT NULL
    CHECK (occurred_at_source IN ('reported','settlement_time','historical_ledger')),
  usage_amount BIGINT CHECK (usage_amount >= 0),
  prompt_tokens BIGINT CHECK (prompt_tokens >= 0),
  cached_tokens BIGINT CHECK (cached_tokens >= 0),
  completion_tokens BIGINT CHECK (completion_tokens >= 0),
  total_tokens BIGINT CHECK (total_tokens >= 0),
  credits BIGINT CHECK (credits >= 0),
  amount_minor BIGINT CHECK (amount_minor >= 0),
  currency VARCHAR(16),
  pricing_status VARCHAR(32) NOT NULL DEFAULT 'price_not_reported'
    CHECK (pricing_status IN ('reported','missing_model','unknown_model','price_not_reported')),
  pricing_reason TEXT NOT NULL,
  created_at_ms BIGINT NOT NULL,
  UNIQUE (org_id,unit,traffic_class,source_id),
  UNIQUE (org_id,unit,request_id)
);

CREATE INDEX IF NOT EXISTS idx_mt_usage_events_query
  ON mt_usage_events(org_id,unit,occurred_at_ms,category,model);
CREATE INDEX IF NOT EXISTS idx_mt_usage_events_request
  ON mt_usage_events(org_id,request_id);
CREATE INDEX IF NOT EXISTS idx_mt_usage_events_task
  ON mt_usage_events(org_id,task_id,run_id);

-- 只补历史计量事实；重复执行由 NOT EXISTS 与明细唯一键共同兜底。
-- 这里不用 ON CONFLICT 是为了避开 MySQL 对 INSERT...SELECT 行别名位置的
-- 兼容差异；request_id、model、用户与业务上下文在旧账本中不存在，保持
-- NULL，绝不猜测。
INSERT INTO mt_usage_events
  (id,org_id,user_id,metering_id,usage_id,source_id,request_id,provider,model,
   model_status,model_reason,category,category_reason,context_source,session_id,conversation_id,
   task_id,run_id,tool_name,mcp_server,traffic_class,unit,state,period_start_ms,
   occurred_at_ms,occurred_at_source,usage_amount,prompt_tokens,cached_tokens,completion_tokens,
   total_tokens,credits,amount_minor,currency,pricing_status,pricing_reason,created_at_ms)
SELECT
  m.id,m.org_id,NULL,m.id,m.source_id,m.source_id,NULL,NULL,NULL,
  'missing','historical_ledger_without_model','unclassified',
  'historical_ledger_without_business_context',NULL,NULL,NULL,
  NULL,NULL,NULL,NULL,m.traffic_class,m.unit,m.state,m.period_start_ms,
  m.created_at_ms,'historical_ledger',m.usage_amount,NULL,NULL,NULL,NULL,NULL,NULL,NULL,
  'missing_model','historical_ledger_without_model_or_price',m.created_at_ms
FROM mt_metering_ledger m
WHERE NOT EXISTS (
  SELECT 1 FROM mt_usage_events e
  WHERE e.org_id=m.org_id AND e.unit=m.unit
    AND e.traffic_class=m.traffic_class AND e.source_id=m.source_id
);
