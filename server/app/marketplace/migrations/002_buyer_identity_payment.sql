-- 002：买家身份归属 + 真实支付回调幂等 + 分发开关审计。
--
-- 语义说明（改这里必须同步改 service.py 的 PAYMENT_ORDER_COLUMNS / PAYMENT_SCHEMA）：
-- * `market_orders` 补两列：`buyer_identity_id` 指向 buyer_identity.id，
--   `provider_order_id` 存渠道侧单号（微信 transaction_id / native 下单返回）。
--   SQLite 没有 `ADD COLUMN IF NOT EXISTS`，所以运行时由
--   `service.ensure_payment_schema()` 先查 `PRAGMA table_info` 再补列，
--   本文件是该 DDL 的声明式副本（`migrate_marketplace` 目前只执行 001）。
-- * `market_payment_events`：按 (provider, event_id) 去重的回调幂等表；
--   payload_hash 用于区分「同一事件重放」与「同一事件 ID 内容不同」。
-- * `market_settings_events`：分发开关等运营设置变更的审计流水。

ALTER TABLE market_orders ADD COLUMN buyer_identity_id TEXT;
ALTER TABLE market_orders ADD COLUMN provider_order_id TEXT;
-- 新匿名订单写入所属订单 ID；首次补列时由迁移代码吊销无法区分的历史无范围令牌。
ALTER TABLE market_buyer_tokens ADD COLUMN order_id VARCHAR(191) NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS market_payment_events (
    provider TEXT NOT NULL,
    event_id TEXT NOT NULL,
    order_id VARCHAR(191) NOT NULL DEFAULT '',
    payload_hash VARCHAR(191) NOT NULL DEFAULT '',
    received_at TEXT NOT NULL,
    PRIMARY KEY (provider, event_id)
);

CREATE TABLE IF NOT EXISTS market_settings_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    setting TEXT NOT NULL,
    old_value VARCHAR(191) NOT NULL DEFAULT '',
    new_value VARCHAR(191) NOT NULL DEFAULT '',
    at TEXT NOT NULL,
    actor VARCHAR(191) NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_market_payment_events_order
    ON market_payment_events (order_id, received_at DESC);
