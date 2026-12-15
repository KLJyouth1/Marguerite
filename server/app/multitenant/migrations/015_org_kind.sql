-- 015_org_kind：区分个人空间与组织工作区。
--
-- 注册时个人账户也需要一个归属主体（配额、订单、设备与成员关系仍按 org_id
-- 隔离），但不应强迫用户编造组织名。kind 只用于呈现与注册分流，不改变既有
-- 权限模型：personal 同样只有 owner，organization 可继续使用多成员能力。
-- 老库全部回填为 organization，保持既有控制台文案与行为不变。
ALTER TABLE mt_orgs ADD COLUMN kind VARCHAR(20) NOT NULL DEFAULT 'organization';
