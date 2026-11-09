# 06 · 权益与“钱到账/额度到账”原子性

支付 `paid` 回调的数据库事务依次完成：

1. 锁定并核对订单：provider 单号、金额、币种和状态必须匹配。
2. 插入支付事件并推进订单为 paid。
3. 以 `source_order_id=order.id` 创建或复用 entitlement；该列唯一，一张订单最多一份同来源权益。
4. 物化当前 token 与 EDG 两个配额周期，分别以 `order:{order_id}` / 周期来源写正流水并更新快照。
5. 写审计后提交。任一步失败，整个事务回滚，API 返回失败供 provider 重试。

因此不会出现订单 paid 但无权益、权益 active 但额度未到账、或额度到账但订单仍 pending 的可见中间态。唯一约束不是“跳过错误”的理由：同事务发现同来源记录时必须核对计划/额度指纹，不一致按 409 处理。

退款回调采用相反事务：订单 refunded + entitlement revoked + 当前周期负向流水 + 审计同时提交。已消费额度不能倒改为零；回收使净额变负时保留该债务事实并阻止后续消费。后续周期因为 entitlement 已 revoked 不再授予。

周期重置只读取 active 且当前时间位于 `[starts_at,COALESCE(ends_at,+∞))` 的 entitlement；订单退款后，即使旧计划仍有余额快照，也不会在新周期复活。
