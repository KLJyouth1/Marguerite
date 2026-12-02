# 04 · token / EDG 缓存配额账本

## 1. 两种独立计费单元

`mt_quota_ledger.unit` 只能是 `token` 或 `edg_cache`，主键、余额快照、周期与唯一约束都包含 unit。token 额度不能为 EDG 缓存付款，EDG 缓存也不能折算成 token；不存在汇率或共享总余额。

## 2. 真相源与快照

`mt_quota_ledger` 是**只追加真相源**：正数为权益授予/调额，负数为真实消费/退款回收。`mt_quota_balances` 只是同事务维护的查询快照，字段包括 `granted`、`consumed`、软限、硬限、超额策略与周期边界。

对账口径：

```text
ledger_net(org,unit,period) = SUM(ledger.delta)
snapshot_net                 = granted - consumed
一致                         = ledger_net == snapshot_net
```

消费流水 delta 为负； granted 与 consumed 均为非负累计值。退款只回收未使用的额度（`recover_grant`：回收量 ≤ granted − consumed，守卫条件 `granted-consumed >= amount`，否则报 409 `QUOTA_REFUND_CONFLICT`），快照净额 `granted − consumed` 永不为负，不存在“后续授予先抵负额”。任何消费仍要求 `granted-consumed >= amount`。注意：这是 token / EDG 配额账本的快照口径，与积分余额无关——积分余额下限为 0、永不为负（结算扣到 0 为止，缺口记入 `mt_deferred_debts`，见计费文档 §13 决定 3），两处“余额”不得混读。

数据库拒绝 UPDATE/DELETE 账本与审计；业务修复只能追加冲正流水，不能改历史。对账任务必须同时按 org、unit、period 比较流水和快照，任何差异都失败，不以快照反改真相源。

## 3. 周期重置

每个 entitlement 的计划声明 `day/week/month`：UTC 日界、UTC 周一开始、UTC 自然月。周期键使用 `period_start_ms`，`period_end_ms` 为开区间上界，即 `[start,end)`；在 end 那一毫秒立即进入新周期。

支付与每次消费都会物化当前周期。新周期从有效 entitlement 授予计划额度，流水 `source_type=period`、`source_id={order_id}:{period_start_ms}`；唯一约束防止并发重置重复发货。旧周期永不清零或改写，历史余额仍可审计。

## 4. 软限、硬限与超额行为

- 软限是预警/降级阈值；达到后响应 `soft_limit_exceeded=true`，请求仍可在硬限内执行。
- 硬限是最大累计 consumed，且消费还受可用净额约束，二者都必须通过。
- `reject`：超额不记账，返回 409 `QUOTA_EXCEEDED`。
- `throttle`：超额不记账，返回 429 与 `retry_after_ms=period_end-now`；调用方负责排队，后端不假称已执行。
- `degrade`：超额不记账，返回 `effect=degrade`；调用方必须改走免费/本地路径，不能把降级响应当作云端调用已完成。

并发消费使用事务 + 原子条件更新：只有余额与硬限都足够才增加 consumed，并同事务插入唯一 usage 流水。任一并发失败不能留下“无流水的扣减”或“有流水但未扣减”。

## 5. 计量四态与节省口径

计费账本只接受 `METERED`；`NOT_EVALUATED` / `NATIVE_NO_DECISION` / `UNMETERED` 进入独立只追加 `mt_metering_ledger`，三者均不扣费。`UNMETERED` 的用量与节省是 NULL/未知，不是 0；用量与节省分列，不能用原始 token 差值冒充节省。覆盖率分母仅使用生产流量的 `host_known_model_tool_rounds`。checkpoint 重放幂等，资产下载与公共赛马使用独立 traffic_class，未接线路径没有 lookup/hit/miss 可伪造。完整约束、后台呈现和 PG 验证边界见 [09-metering-and-postgres-verification.md](09-metering-and-postgres-verification.md)。
