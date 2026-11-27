# 本地主动关注：让 Marguerite 从工作台变成助理

> 借鉴：`simplexai-labs/linger` 的 `docs/proactive.md`、`docs/wiki-and-memory.md`、
> `docs/task-delegation.md`、`docs/local-inference.md`。本仓只吸收**决策模型与边界**，
> 不复制 Linger 的 Electron 应用、PostgreSQL Wiki、TeamHub 或本地推理引擎。

## 目标

Marguerite 已经有：

- `assistant::scope`：全局 / 项目两层作用域；
- `assistant::profile`：稳定偏好；
- `assistant::brief`：钉住条目、偏好、跨项目事实；
- `assistant::companion`：桌宠气泡只引用真实台账。

缺的是**主动性**：它不会判断“这件事现在值不值得说”，也不会从用户的
“以后直接告诉我 / 太晚了 / 别提醒这类”里学习。

新增 `assistant::proactive` 补这一段，并接进现有角色上下文与网关 RPC。**没有新增页面。**

## 决策模型

一条事件入箱后，按固定顺序判断：

```text
关闭 → 已送达/已静音/已过期 → 同日已判断 → 明确静音规则
→ 安静时段 → 每日上限 → 聊天冷却 → 稍后规则 → 到点 → 默认
```

输出五种动作：

| 动作 | 含义 |
| --- | --- |
| `tell_now` | 现在就说，带标题、摘要、依据、下一步 |
| `follow_up` | 记下，到点再说 |
| `silent` | 这类不再主动说 |
| `defer` | 现在不说，但不是终局（安静时段 / 上限 / 聊天冷却） |
| `skip` | 不参与判断（关闭 / 已终局 / 同日已判断） |

### 四道闸

- **安静时段**：默认 22:00–08:00。邮件/日历/聊天类事件只记录，到点重新判断；
  本地任务/提醒/系统事件不被静音。
- **每日上限**：默认 5 条，达到后推迟到次日安静时段结束。
- **聊天冷却**：用户刚说过话的 3 分钟内不插嘴；`chat.send` 会记录真实用户消息时间。
- **同日去重**：同一 `dedupe_key` 在同一天只入箱一次；同一事件只做一次终局判断。

## 从回复学习

只匹配**显式措辞**，不猜语气：

| 用户回复 | 信号 | 结果 |
| --- | --- | --- |
| “以后这类直接告诉我” | `tell_now` + explicit | 立即成规则 |
| “应该早点告诉我” | `tell_now` | 记一条线索；同类第 2 条成规则 |
| “不用提醒这类” | `stay_silent` | 记线索/成规则后静音 |
| “先记下，晚点再说” | `follow_up` | 稍后再说 |
| “太晚了，早上再说” | `too_late` | 规则 = 安静时段内改为稍后，**不是永久静音** |
| “谢谢 / 收到 / done” | 无 | 不写任何线索 |

规则带 `evidence`（几条线索）、`source`（`explicit_reply` / `user_reply`）、
`created_at_ms`，可在 `assistant.proactive.status` 里逐条看到。

## 呈现方式（不新增页面）

1. **下一次真实对话**：`assistant.brief` 的 `open_loops` 会带最多 3 条待关注事项；
   `role_context::assistant_block` 把它们渲染成“待关注：…”，并明确要求模型
   “只在与本轮相关时提醒一句，不要逐条播报，不要编造台账外的事实”。
2. **网关 RPC**：桌面端/自动化可读取收件箱、判断、记账。
3. **现有抽屉**：`记忆溯源`（Alt+P）里增加默认折叠的“主动关注”区，展开后才读台账；
   可开启策略、判断、记送达/稍后、从回复学习、复盘、手动入箱。没有新增页面。
4. **不主动弹窗**：真正的后台推送仍需调用方显式接入；当前交付不假装已经有系统托盘推送。

## RPC

| 方法 | 入参 | 作用 |
| --- | --- | --- |
| `assistant.proactive.status` | `{}` | 策略、计数、规则、线索、落盘路径 |
| `assistant.proactive.inbox` | `{state?}` | 收件箱（new/deferred/delivered/silent/expired/all） |
| `assistant.proactive.enqueue` | `{source, kind, title, summary?, facts?, next_step?, occurred_at_ms?, due_at_ms?, dedupe_key?}` | 入箱；同日同键去重 |
| `assistant.proactive.decide` | `{id, now_ms?}` | 只判断，不记账 |
| `assistant.proactive.settle` | `{id, delivered, defer_minutes?}` | 投递结果记账 |
| `assistant.proactive.reply` | `{id, reply}` | 从回复学习 |
| `assistant.proactive.review` | `{}` | 每日复盘 + 线索合并（不做模型总结） |
| `assistant.proactive.policy.set` | `{enabled?, quiet_start_hour?, quiet_end_hour?, max_per_day?, chat_quiet_minutes?, follow_up_minutes?}` | 改策略；非法值拒绝 |

时间参数接受毫秒数或 RFC3339。

### 一个完整往返

```json
// 1) 开启（默认关闭）
{"method":"assistant.proactive.policy.set","params":{"enabled":true}}

// 2) 入箱
{"method":"assistant.proactive.enqueue","params":{
  "source":"task","kind":"task_done","title":"导出完成",
  "summary":"24 秒先导片已落盘","facts":["产物：.../teaser.mp4"],
  "next_step":"检查首帧","due_at_ms":1763700000000,
  "dedupe_key":"task:teaser:done"}}

// 3) 判断（不记账）
{"method":"assistant.proactive.decide","params":{"id":"evt-..."}}

// 4) 真的投递后才记账
{"method":"assistant.proactive.settle","params":{"id":"evt-...","delivered":true}}

// 5) 用户回复“以后这类直接告诉我”
{"method":"assistant.proactive.reply","params":{"id":"evt-...","reply":"以后这类直接告诉我"}}
```

## 数据与隐私

- 落盘：`~/.marguerite/assistant_proactive.json`（可用配置目录覆盖隔离）。
- 只存事件标题、摘要、依据、类型、时间、状态、规则；不存邮件正文全文、不存密钥。
- 默认关闭；关闭时 `decide` 返回 `skip`，不写“已读/已送达”。
- 损坏 JSON 回落默认值，不阻塞助理启动。
- 不影响既有审批策略：`assistant.proactive` 是只读/本地台账 RPC，不执行工具、不绕过审批。

## 与 Linger 的映射

| Linger | Marguerite 落点 | 说明 |
| --- | --- | --- |
| Proactive Another Me | `assistant::proactive` | 判断、安静时段、每日上限、聊天冷却、回复学习 |
| Personal Wiki | 现有 `assistant::brief` + `memory` 事实层 | 不新建第二套 Wiki 存储 |
| Agent Memory | 现有 `memory` 分层 + 角色上下文 | 不复制 Linger 的 `MEMORY.md` 目录 |
| Task Delegation | 现有 `orchestration` / 子代理 | 不新增 AlterEgo 进程模型 |
| Local inference | 现有 `models.local.ollama` | 不替换本地模型管理 |

## 测试

```bash
cargo test -p marguerite-core assistant::proactive --lib
cargo test -p marguerite-core gateway::assistant::tests::proactive_rpc_roundtrip --lib
```

覆盖：

- 默认关闭；
- 安静时段只 defer、不丢；
- 每日上限、聊天冷却；
- 同日去重、终局判断；
- 显式回复立即成规则、两条同类线索合并成一条规则；
- “太晚了”改写时间而不是永久静音；
- 道谢/确认不产生线索；
- 上下文为空不注入、超长裁剪；
- 策略非法值拒绝；
- RPC 往返（开启 → 入箱 → 判断 → 送达 → 学习）。

## 诚实边界

- 当前没有接入 Gmail/Outlook/Google Calendar/Slack 的轮询；事件由调用方通过
  `enqueue` 放入。**没有连接器就不假装“在监控你的邮箱”。**
- 没有系统托盘/桌宠后台推送；主动性目前体现在“下一次对话的角色上下文”与 RPC。
- `review` 是规则合并与计数，不是模型总结；不把统计包装成“AI 反思”。
- 规则只按显式措辞学习；不推断情绪、不猜隐含偏好。
