-- 股票研究模拟盘 v1：独立 mcp_paper_* 前缀，不依赖任何 mt_* 表。
-- SQLite 可直接执行；全部 CREATE TABLE IF NOT EXISTS。
-- 金额使用定点十进制文本（服务层统一量化到 0.01 元），数量使用正整数股。
-- org_id/user_id 只作为调用方已认证的归属参数保存与校验，本 SQL 不伪造鉴权或外键。
-- 后续接入 MySQL 时，由主会话的 sqlcompat/迁移器翻译并复核 ON CONFLICT 等方言。

CREATE TABLE IF NOT EXISTS mcp_paper_accounts (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    owner_user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    base_currency TEXT NOT NULL DEFAULT 'CNY',
    initial_cash TEXT NOT NULL,
    cash_available TEXT NOT NULL,
    cash_frozen TEXT NOT NULL,
    realized_pnl TEXT NOT NULL DEFAULT '0.00',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','reset')),
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    reset_at_ms BIGINT,
    last_reset_idempotency_key TEXT,
    UNIQUE (org_id, owner_user_id, name)
);

CREATE TABLE IF NOT EXISTS mcp_paper_orders (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    symbol TEXT NOT NULL,
    side TEXT NOT NULL CHECK (side IN ('buy','sell')),
    order_type TEXT NOT NULL CHECK (order_type IN ('market','limit')),
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    limit_price TEXT,
    status TEXT NOT NULL CHECK (status IN ('new','partially_filled','filled','cancelled')),
    filled_quantity INTEGER NOT NULL DEFAULT 0 CHECK (filled_quantity >= 0),
    remaining_quantity INTEGER NOT NULL CHECK (remaining_quantity >= 0),
    reserved_cash TEXT NOT NULL DEFAULT '0.00',
    consumed_reserved_cash TEXT NOT NULL DEFAULT '0.00',
    released_reserved_cash TEXT NOT NULL DEFAULT '0.00',
    fee_bps INTEGER NOT NULL DEFAULT 0,
    idempotency_key TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    filled_at_ms BIGINT,
    cancelled_at_ms BIGINT,
    UNIQUE (account_id, idempotency_key),
    CHECK (limit_price IS NULL OR (order_type = 'limit' AND CAST(limit_price AS REAL) > 0)),
    CHECK (
        (status = 'cancelled' AND remaining_quantity = 0)
        OR (status <> 'cancelled' AND filled_quantity + remaining_quantity = quantity)
    ),
    CHECK (filled_quantity <= quantity)
);

CREATE TABLE IF NOT EXISTS mcp_paper_fills (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    symbol TEXT NOT NULL,
    side TEXT NOT NULL CHECK (side IN ('buy','sell')),
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    price TEXT NOT NULL,
    gross_amount TEXT NOT NULL,
    fee TEXT NOT NULL,
    cash_delta TEXT NOT NULL,
    realized_pnl TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    quote_as_of TEXT,
    quote_source TEXT,
    created_at_ms BIGINT NOT NULL,
    UNIQUE (order_id, idempotency_key)
);

CREATE TABLE IF NOT EXISTS mcp_paper_positions (
    account_id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    symbol TEXT NOT NULL,
    quantity INTEGER NOT NULL DEFAULT 0 CHECK (quantity >= 0),
    available_quantity INTEGER NOT NULL DEFAULT 0 CHECK (available_quantity >= 0),
    frozen_quantity INTEGER NOT NULL DEFAULT 0 CHECK (frozen_quantity >= 0),
    total_cost TEXT NOT NULL DEFAULT '0.00',
    realized_pnl TEXT NOT NULL DEFAULT '0.00',
    updated_at_ms BIGINT NOT NULL,
    PRIMARY KEY (account_id, symbol),
    CHECK (available_quantity + frozen_quantity = quantity)
);

-- 仅追加的资金/持仓流水。entry_type: deposit/buy/buy_fee/sell/sell_fee/
-- sell_realized/buy_reserve/release/sell_reserve_freeze/sell_reserve_release/reset。
-- 每行保存变动后余额，便于审计；资金流水满足 available/frozen 的前后守恒。
CREATE TABLE IF NOT EXISTS mcp_paper_ledger (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    org_id TEXT NOT NULL,
    order_id TEXT,
    fill_id TEXT,
    entry_type TEXT NOT NULL,
    cash_available_delta TEXT NOT NULL DEFAULT '0.00',
    cash_frozen_delta TEXT NOT NULL DEFAULT '0.00',
    cash_available_after TEXT NOT NULL,
    cash_frozen_after TEXT NOT NULL,
    position_symbol TEXT,
    position_qty_delta INTEGER NOT NULL DEFAULT 0,
    position_qty_after INTEGER,
    realized_pnl_delta TEXT NOT NULL DEFAULT '0.00',
    memo TEXT NOT NULL DEFAULT '',
    idempotency_key TEXT,
    created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mcp_paper_orders_account
    ON mcp_paper_orders(account_id, created_at_ms, id);
CREATE INDEX IF NOT EXISTS idx_mcp_paper_fills_order
    ON mcp_paper_fills(order_id, created_at_ms, id);
CREATE INDEX IF NOT EXISTS idx_mcp_paper_ledger_account
    ON mcp_paper_ledger(account_id, created_at_ms, id);
