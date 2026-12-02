-- 012_erp_mvp：多租户 ERP MVP（docs/prd/2026-11-17-erp-mvp.md 的 F1–F8）。
--
-- 设计边界（与 PRD 逐条对应）：
-- * 全部业务表带 org_id 租户标识，所有查询强制租户过滤（过 check_multitenant_ddl 口径）。
-- * 金额一律 minor（分）、数量一律 milli（千分之一单位）、税率 bp——真实整数类型，
--   禁止浮点，报表对平差恒 0。
-- * 库存只能由单据驱动：erp_stock 是唯一余额表，变动只经 erp_stock_moves 流水
--   （append-only）落账，CHECK 约束强制 after = before + delta 且 after >= 0。
-- * 订单状态机迁移只经 erp_order_transitions（append-only）留痕。
-- * 收付款流水 erp_payments（append-only）：改错走红冲（新增 reversal 行），不删改历史。
-- * 主数据被单据引用禁删只停用：删除守卫在服务层（引用检查），
--   DDL 层用 status CHECK 固定 active/disabled 两态。
-- * 审计直接复用 mt_audit_log（append-only，由 db.py 统一装触发器），不另造审计表。

-- F1：ERP 六角色（默认拒绝：无显式授权的角色行不得执行任何写操作；
-- mt_memberships 里 owner/admin 的租户管理员隐式持有 erp admin）。
CREATE TABLE IF NOT EXISTS erp_members (
    org_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin','sales','purchase','warehouse','finance','viewer')),
    created_at_ms BIGINT NOT NULL,
    PRIMARY KEY (org_id, user_id)
);

-- F2：客户/供应商（kind 区分）与商品三类主数据；编码租户内唯一。
CREATE TABLE IF NOT EXISTS erp_parties (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('customer','supplier')),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','disabled')),
    created_by_user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    UNIQUE (org_id, kind, code)
);

CREATE TABLE IF NOT EXISTS erp_products (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    unit TEXT NOT NULL DEFAULT '件',
    spec TEXT NOT NULL DEFAULT '',
    tax_rate_bp INTEGER NOT NULL DEFAULT 0 CHECK (tax_rate_bp BETWEEN 0 AND 13000),
    opening_qty_milli INTEGER NOT NULL DEFAULT 0 CHECK (opening_qty_milli >= 0),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','disabled')),
    created_by_user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    UNIQUE (org_id, code)
);

-- F3：库存余额（唯一余额表）与 append-only 流水。
CREATE TABLE IF NOT EXISTS erp_stock (
    org_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    qty_milli INTEGER NOT NULL DEFAULT 0 CHECK (qty_milli >= 0),
    updated_at_ms BIGINT NOT NULL,
    PRIMARY KEY (org_id, product_id)
);

CREATE TABLE IF NOT EXISTS erp_stock_docs (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('inbound','outbound','count')),
    status TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','pending')),
    order_id TEXT,
    actor_user_id TEXT NOT NULL,
    memo TEXT NOT NULL DEFAULT '',
    created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS erp_stock_moves (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    doc_id TEXT NOT NULL,
    doc_kind TEXT NOT NULL CHECK (doc_kind IN ('inbound','outbound','count','initial')),
    product_id TEXT NOT NULL,
    delta_milli INTEGER NOT NULL,
    before_milli INTEGER NOT NULL CHECK (before_milli >= 0),
    after_milli INTEGER NOT NULL CHECK (after_milli >= 0 AND after_milli = before_milli + delta_milli),
    actor_user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL
);

-- F4/F5：销售与采购订单 + 行级快照 + append-only 状态迁移留痕。
CREATE TABLE IF NOT EXISTS erp_orders (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('sales','purchase')),
    doc_no TEXT NOT NULL,
    party_id TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN (
        'draft','confirmed','partially_shipped','shipped',
        'partially_received','received','partially_paid','settled',
        'closed','cancelled')),
    total_minor INTEGER NOT NULL CHECK (total_minor >= 0),
    owner_user_id TEXT NOT NULL,
    cancelled_at_ms BIGINT,
    closed_at_ms BIGINT,
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    UNIQUE (org_id, doc_no)
);

CREATE TABLE IF NOT EXISTS erp_order_items (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    order_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    snapshot_json TEXT NOT NULL,
    qty_milli INTEGER NOT NULL CHECK (qty_milli > 0),
    price_minor INTEGER NOT NULL CHECK (price_minor >= 0),
    tax_rate_bp INTEGER NOT NULL CHECK (tax_rate_bp BETWEEN 0 AND 13000),
    line_total_minor INTEGER NOT NULL CHECK (line_total_minor >= 0),
    moved_milli INTEGER NOT NULL DEFAULT 0 CHECK (moved_milli >= 0),
    UNIQUE (order_id, product_id)
);

CREATE TABLE IF NOT EXISTS erp_order_transitions (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    order_id TEXT NOT NULL,
    from_status TEXT NOT NULL,
    to_status TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    actor_user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL
);

-- F6：收付款 append-only 流水（红冲 = 新增 status='reversal' 的负向行，
-- 原行保持 posted 不动；有效核销 = SUM(CASE posted THEN +amount ELSE -amount END)）。
CREATE TABLE IF NOT EXISTS erp_payments (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    order_id TEXT NOT NULL,
    direction TEXT NOT NULL CHECK (direction IN ('receipt','payment')),
    amount_minor INTEGER NOT NULL CHECK (amount_minor > 0),
    status TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','reversal')),
    reversal_of_id TEXT,
    memo TEXT NOT NULL DEFAULT '',
    actor_user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_erp_stock_moves_org_product
    ON erp_stock_moves(org_id, product_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_erp_orders_org_kind ON erp_orders(org_id, kind, status);
CREATE INDEX IF NOT EXISTS idx_erp_payments_org_order ON erp_payments(org_id, order_id);
