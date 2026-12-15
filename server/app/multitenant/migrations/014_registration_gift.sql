-- 014_registration_gift：全局运营开关（当前唯一键 registration_gift）。
--
-- 与 mt_plans / mt_trials 不同，这张表不属于任何组织：它控制「新账号注册时
-- 送多少天、用哪个计划、附加哪些能力」，因此刻意没有 org_id，也不挂外键。
-- value_json 由 billing.registration_gift 校验后整体覆盖写，避免后台把
-- 半结构化配置拆成多列后出现部分更新。
CREATE TABLE IF NOT EXISTS mt_runtime_settings (
  key TEXT PRIMARY KEY,
  value_json TEXT NOT NULL,
  updated_by TEXT NOT NULL DEFAULT '',
  updated_at_ms BIGINT NOT NULL
);
