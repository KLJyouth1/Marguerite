-- 006_feature_single_source：权益唯一真源收口。
--
-- 判定：license_tiers.feature_keys_json 是唯一真源；mt_plans.features_json 是
-- 同一份数据的缓存投影（由 app.billing.features.sync_plan_features 回写），
-- 任何读路径都以授权档为准，缓存过期也不会造成两套答案。
--
-- 本迁移只做一件 SQL 可移植的事：把旧官网权益键（sf_rights）的归宿落到数据里。
-- 旧键不再出现在公开目录的 rights 里；官网可按 replacement_key 映射，
-- status='retired' 表示服务端没有任何对应能力，只能标注「暂未接入」。
-- 不按名字猜：只有语义完全一致的 governance.org 映射到 organization.workspace。

CREATE TABLE IF NOT EXISTS mt_legacy_rights_map (
  legacy_key TEXT PRIMARY KEY,
  legacy_name TEXT NOT NULL,
  legacy_category TEXT NOT NULL,
  replacement_key TEXT,
  status TEXT NOT NULL CHECK (status IN ('mapped','retired')),
  note TEXT NOT NULL DEFAULT ''
);

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.file_intel','文件智能','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.memory','分层记忆','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.kb','知识库','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.llmlab','LLM 实验台','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.ttc','TTC 预算推理','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.agentloop','Agent 循环','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.experts','专家团','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.research','深度研究','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('workbench.harness','工具编排','workbench',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('cloud.key','云端密钥','cloud',NULL,'retired','依赖 API Key 体系，尚未落地')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('cloud.shared','共享推理通道','cloud',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('cloud.priority_queue','优先队列','cloud',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('cloud.dedicated','独享通道','cloud',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('market.public','公开资产','market',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('market.private','私有资产','market',NULL,'retired','与 market.private.read/download 非一一对应，不猜')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('support.community','社区支持','support',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('support.priority','优先工单','support',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('support.sla','SLA 与专属技术经理','support',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('governance.org','组织工作区','governance','organization.workspace','mapped','语义同名，直接映射')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('governance.audit','审计与导出','governance',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;

INSERT INTO mt_legacy_rights_map(legacy_key,legacy_name,legacy_category,replacement_key,status,note)
VALUES ('governance.sso','SSO 与目录同步','governance',NULL,'retired','服务端无对应门禁键')
ON CONFLICT(legacy_key) DO NOTHING;
