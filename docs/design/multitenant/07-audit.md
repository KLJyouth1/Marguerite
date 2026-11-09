# 07 · 审计与对账

`mt_audit_log` 每次记录：`id`、发生时间、`org_id`（平台动作可空）、`actor_type(user/admin/system)`、`actor_id`、动作、对象类型/ID、请求 ID、前后 JSON、结果。日志不得包含口令、access/refresh token、支付密钥、完整邮件 token 或签名原文。

必须留痕的动作：

- `price.update` / `campaign.upsert`：谁改的价格或活动、前后 minor units、窗口与折扣。
- `quota.adjust`：谁调的哪种 unit、哪个周期、delta、原因；原因必填。
- `payment.paid` / `payment.failed` / `payment.refunded`：provider 事件 ID、订单与结果。
- `entitlement.grant` / `entitlement.revoke`：来源订单与计划版本。
- 成员/角色、资源共享白名单、会话吊销与邮件发送结果。

审计和账本由数据库触发器禁止 UPDATE/DELETE；平台后台也没有删除接口。业务纠错通过追加补偿事件完成。

对账至少包含三类：

1. 财务：`SUM(成功 paid - refunded)` 与订单状态、provider 事件逐项对应；未知 provider 事件直接报警。
2. 权益：每个 paid 订单有且仅有一个来源 entitlement；refunded 后不得 active。
3. 配额：按 org/unit/period 比较 `SUM(ledger.delta)` 与 `granted-consumed`，不等即失败，不自动以快照覆盖流水。
