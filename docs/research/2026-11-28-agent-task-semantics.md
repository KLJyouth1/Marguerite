# 智能体任务中断后，Marguerite 可以安全地继续哪一步？

2026-11-28 · 静态源码简报。本地引用指向调研时的工作树，HEAD 为 `406e4e4b4f691feef9c2eba9fda61f8ff1bff7aa`。外部链接锁定各自读取的提交。研究未执行项目代码、测试或模拟。

**优先处理“动作可能已经生效，但本地还没有回执”的情况。** Marguerite 的计划检查点可以标记已经提交的步骤，聊天回合也有工具调用记录。若外部发送成功后进程退出，恢复所需的另一条证据来自接收方。OpenClaw 的发送结果核对、OpenWorker 的重复请求收据、OpenHands 的会话预算分别回答了三个不同的问题：要不要重发、同一个请求该返回什么、恢复后还能花多少。

## 仓库身份与许可

| 样本 | 选取依据 | 该快照的许可原文 |
|---|---|---|
| `andrewyng/openworker` | [README](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/README.md) 定位为日常工作的 AI coworker。下文取样其 Rust harness，结论限于相应组件。GitHub 同名的 `SpaceAfterYou/OpenWorker` 是 SoulWorker 游戏服务端模拟器，`supergis/OpenWorker` 是并行数据处理框架，均排除。 | [根 MIT](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/LICENSE)、[runtime MIT](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/runtime/LICENSE)、[store-postgres MIT](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/store-postgres/LICENSE) |
| `openclaw/openclaw` | 选择含网关及消息渠道基础设施的[主仓](https://github.com/openclaw/openclaw/blob/2e1affa390cfb406679930e0a8a1f1972577ba1c/README.md)。取样对象是出站消息投递，一条投递对应一次外部发送。 | [MIT](https://github.com/openclaw/openclaw/blob/2e1affa390cfb406679930e0a8a1f1972577ba1c/LICENSE) |
| `OpenHands/OpenHands` 与 `OpenHands/software-agent-sdk` | [主仓 README 的组件表](https://github.com/OpenHands/OpenHands/blob/0c2a556241ba0b2bbf367920999b51887387eb29/README.md) 将 Agent Canvas 和 Agent Server 分开。会话持久化、预算和确认策略取自同组织 SDK。两仓独立固定提交，本次未核定版本配对。 | [Canvas MIT](https://github.com/OpenHands/OpenHands/blob/0c2a556241ba0b2bbf367920999b51887387eb29/LICENSE)、[SDK MIT](https://github.com/OpenHands/software-agent-sdk/blob/cf8158bc25f5552c50ad131a5f0ce2dbc297789b/LICENSE) |

## 五项机制与本地落点

| 机制 | 上游源码给出的行为和边界 | Marguerite 当前落点 | 建议 |
|---|---|---|---|
| 任务恢复 | OpenHands 本地会话用持久化目录和会话 ID 定位状态，恢复已有工具定义，并先持久化事件再通知调用方。[会话初始化](https://github.com/OpenHands/software-agent-sdk/blob/cf8158bc25f5552c50ad131a5f0ce2dbc297789b/openhands-sdk/openhands/sdk/conversation/impl/local_conversation.py#L439-L526)、[回调顺序](https://github.com/OpenHands/software-agent-sdk/blob/cf8158bc25f5552c50ad131a5f0ce2dbc297789b/openhands-sdk/openhands/sdk/conversation/impl/local_conversation.py#L567-L572) | [普通任务检查点](../../core/src/agent/task_checkpoint.rs) 可枚举中断任务，整任务重放返回 `TASK_REPLAY_UNSUPPORTED`。[计划检查点](../../core/src/plan/checkpoint.rs) 则按 `run_id`、`step_id` 记录已提交步骤和产物。 | 在恢复入口明确展示“可从步骤继续”或“仅可检查与收尾”。只有存在执行输入和明确恢复位置时才提供继续操作。 |
| 幂等 | OpenWorker 以 `request_id` 加事务锁。已有记录的 actor 或参数不同即冲突，一致时在权限检查后返回原会话收据。范围限于创建会话。[重复判定](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/store-postgres/src/ingress.rs#L34-L57)、[事务入口](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/store-postgres/src/ingress.rs#L246-L272) | [聊天工具调用](../../core/src/agent/stream_loop.rs) 以 scope、工具和参数生成幂等键，并记录调用序号和 `call_id`。[回合检查点](../../core/src/agent/turn_checkpoint.rs) 是追踪单次动作的落点。 | 区分“用户有意再次执行同参动作”和“同一动作重试”。向外部渠道传递稳定的动作标识，结果未知时优先查回执；仅凭同参哈希不足以决定跳过。 |
| 预算 | OpenWorker 区分模型调用次数、总输出 token 和单次上限，给摘要预留额度，提供先预留再结算的方法。[预算实现](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/runtime/src/budget.rs#L70-L119) OpenHands 另设累计 LLM 成本上限，恢复时省略新值会保留已存上限。[会话预算契约](https://github.com/OpenHands/software-agent-sdk/blob/cf8158bc25f5552c50ad131a5f0ce2dbc297789b/openhands-sdk/openhands/sdk/conversation/impl/local_conversation.py#L338-L357) | [TurnBudget](../../core/src/agent/turn_budget.rs) 按回合管理步数、工具调用与 token，可随进展扩容；[计划记录](../../core/src/plan/checkpoint.rs) 用 `token_scope` 区分步骤增量和运行累计。 | 保留回合弹性，另按 run 持久化硬上限、预留和实耗。续跑沿用余额；先区分增量与累计再汇总，避免重复扣减。 |
| 队列 | OpenClaw 的 SQLite 投递记录可领取并续租平台发送权。[领取与续租](https://github.com/openclaw/openclaw/blob/2e1affa390cfb406679930e0a8a1f1972577ba1c/src/infra/delivery-queue-sqlite-claim.kernel.ts#L126-L199) 对结果未知的发送，只有渠道适配器声明支持核对才调用对应方法，确认送达后可取回平台消息 ID。[结果核对](https://github.com/openclaw/openclaw/blob/2e1affa390cfb406679930e0a8a1f1972577ba1c/src/infra/outbound/delivery-queue-reconciliation.ts#L13-L109) | [自动化 backlog](../../core/src/automation/task_queue.rs) 的 `resume` 将暂停项重新置为 `Queued`；另有[持久任务队列](../../core/src/persistence/task_queue.rs) 保存后台任务状态。重新排队只决定何时再次调度。 | 在实际发送的消费者处关联领取者、租期和平台回执。租期结束可转交核对责任；缺少渠道查询能力时，将结果标为待确认，避免直接再发。 |
| 权限 | OpenHands 将执行前确认拆为总是确认、从不确认和按风险确认的策略。[确认策略](https://github.com/OpenHands/software-agent-sdk/blob/cf8158bc25f5552c50ad131a5f0ce2dbc297789b/openhands-sdk/openhands/sdk/security/confirmation_policy.py#L9-L63) OpenWorker 的重复创建路径在提供身份时仍检查原会话的访问权。[收据读取授权](https://github.com/andrewyng/openworker/blob/74e59b3c620e4fb75ed4e78b90211abd641473e3/harness/store-postgres/src/ingress.rs#L254-L267) | [审批策略矩阵](../../core/src/guard/approval_policy.rs) 按工具、参数、无人值守上下文裁决，拒绝优先，未命中默认询问。该模块明确区分可审批操作和不可通过审批解除的工作区边界。 | 恢复时先确认当前主体可读任务与回执，再按当前工具参数裁决是否允许新的外部动作。历史批准可作审计记录，参数或权限变化后应重新裁决。 |

## 接入顺序

1. **先连接步骤记录与外部回执。** 在已有 `run_id`、`step_id` 和工具调用记录间建立对应关系。对“已提交”“明确未执行”“结果未知”分别给出继续、重试或核对选项。优先覆盖发消息等可向接收方查询的动作。
2. **再让队列和预算沿用同一运行身份。** 队列交接处理执行权，预算记录处理跨回合累计。恢复入口读取两者后，才能向操作员解释“谁能继续”和“还可用多少额度”。

这些建议来自所引提交的静态阅读。渠道能否返回可靠回执、并发消费者是否只执行一次、Rust 与 Python 侧车在同一中断点是否一致，均未取得运行时证据。
