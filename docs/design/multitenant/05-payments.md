# 05 · 订单、支付适配器与回调

## 1. 状态机

```mermaid
stateDiagram-v2
  [*] --> created
  created --> pending: provider 下单成功
  created --> failed: provider 明确拒单
  pending --> paid: 验签且金额/币种匹配的 paid 回调
  pending --> failed: 验签的 failed 回调
  paid --> refunded: 验签的全额退款回调
  failed --> pending: 补单/重新下单返回同一 provider 单号
  paid --> paid: 重复 paid（幂等，无新增权益）
  refunded --> refunded: 重复退款（幂等）
```

`paid` 不允许回到 pending/failed；`refunded` 为终态。当前只支持全额退款，部分退款必须另开设计，不能把部分金额当全额回收权益。

## 2. 并发下单与幂等

客户端必须提供 `Idempotency-Key`；`(org_id,user_id,idempotency_key)` 唯一。创建事务先写 `created`，provider 返回后同事务保存 provider 单号并转 pending。同键同参数重放返回原订单；同键不同计划返回 409。唯一约束是最终防线，应用预查不是防重复依据。

订单保存计划版本、标价/活动/成交 minor units、币种、provider 单号与**回调基址快照**。金额使用整数 minor units，不用浮点；浏览器提交的金额、折扣、额度均不采信。

## 3. 回调

provider 适配器接口：

```text
create_order(order, idempotency_key) -> ProviderPayment
verify_callback(headers, raw_body) -> ProviderEvent
query_order(provider_order_id) -> ProviderEvent  # 掉单补单
refund(order) -> ProviderRefund                  # 只发起，仍由回调确认
```

预留 `wechat`、`alipay`、`stripe` 三个注册名，但未配置商户密钥时不注册可调用的真实实现，返回 `PAYMENT_PROVIDER_NOT_CONFIGURED`，不回落到沙箱。

沙箱实现使用 HMAC-SHA256：`event_id.timestamp.raw_body` 为签名输入，带时间窗与事件 ID；响应显式 `mode=sandbox`。它证明签名、状态机与账本链路，不证明任何真实收款能力。

`mt_payment_events(provider,event_id)` 唯一并保存 payload hash：同事件同载荷直接返回当前订单；同 ID 不同载荷为 409。不同事件 ID 的重复 paid 也不能重复发货，由订单状态、entitlement 来源订单唯一约束和账本来源唯一约束共同兜底。

## 4. 掉单补单、退款与冲正

补单任务按 provider 单号查询真实状态，再把查询结果送入与回调相同的验签后领域入口（查询来源标记为 reconcile）；不使用“客户端说已付款”补单。订单长期 pending 只报警，不自动 paid。

退款由 provider 回调确认后，在一个事务中转 refunded、吊销 entitlement、追加负向配额流水并写审计。重复退款不重复回收。任何补偿都追加新事件/流水，不删除旧订单、旧支付事件或旧账本。
