-- 005_quota_ledger_negative_consumed：允许冲正消费记录写入负 consumed_delta。
--
-- 背景：网关 refund 会同时回退余额侧 consumed 和账本侧消费量。旧表 CHECK
-- (consumed_delta >= 0) 只允许记一条 delta=0 的 refund 行，导致
-- 「SUM(delta) 是否等于 granted-consumed」在冲正后失真：余额已经退回，
-- 账本却仍停留在冲正前的净额，对账只能靠人工解释。
--
-- 本迁移放开 consumed_delta 负值，但保留 delta = granted_delta - consumed_delta，
-- 因此冲正行天然写成 (granted_delta=0, consumed_delta=-R, delta=+R)，
-- 与余额 side 的 consumed -= R 完全对齐。granted_delta 仍不受负值约束之外的
-- 限制：发卡/回收走 grant/refund 两类行，delta 的正负由两侧差值决定。
--
-- SQLite 无法直接删除 CHECK 约束，因此统一采用「建新表 → 拷数据 → 删旧表 → 改名」，
-- 该写法在 SQLite 与 PostgreSQL 上语义一致。append-only 触发器随旧表一起删除，
-- migrate_connection 结束后会统一重建。

DROP TABLE IF EXISTS mt_quota_ledger_new;

CREATE TABLE mt_quota_ledger_new (
  id TEXT PRIMARY KEY,
  org_id TEXT NOT NULL,
  unit TEXT NOT NULL CHECK (unit IN ('token','edg_cache')),
  period_start_ms BIGINT NOT NULL,
  reason TEXT NOT NULL CHECK (reason IN ('grant','consumption','refund','adjustment')),
  source_type TEXT NOT NULL CHECK (source_type IN ('period','usage','refund','admin')),
  source_id TEXT NOT NULL,
  granted_delta BIGINT NOT NULL,
  consumed_delta BIGINT NOT NULL,
  delta BIGINT NOT NULL,
  metering_state TEXT NOT NULL DEFAULT 'METERED' CHECK (metering_state='METERED'),
  created_at_ms BIGINT NOT NULL,
  CHECK (delta = granted_delta - consumed_delta),
  UNIQUE (org_id,unit,period_start_ms,reason,source_type,source_id),
  FOREIGN KEY (org_id,unit,period_start_ms)
    REFERENCES mt_quota_balances(org_id,unit,period_start_ms) ON DELETE RESTRICT
);

INSERT INTO mt_quota_ledger_new
(id,org_id,unit,period_start_ms,reason,source_type,source_id,granted_delta,consumed_delta,delta,metering_state,created_at_ms)
SELECT id,org_id,unit,period_start_ms,reason,source_type,source_id,granted_delta,consumed_delta,delta,metering_state,created_at_ms
FROM mt_quota_ledger;

DROP TABLE mt_quota_ledger;

ALTER TABLE mt_quota_ledger_new RENAME TO mt_quota_ledger;

CREATE INDEX IF NOT EXISTS idx_mt_ledger_account ON mt_quota_ledger(org_id,unit,period_start_ms,created_at_ms);
