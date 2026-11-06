# Agent Harness 开源实现与论文调研：Marguerite 能力/架构差距矩阵（2026-11-02）

> 目的：为 Marguerite 的规划、工具执行、上下文、记忆、多智能体与评测六条主线提供可证伪的外部参照，并把差距落到可执行的改动点。
>
> 方法：外部仓库优先读源码（GitHub contents API），论文优先读 arXiv abs 摘要；Marguerite 侧全部以当前工作区源码为证据。
>
> 证据分级：**S** = 源码实读；**D** = 官方文档；**A** = 论文摘要；**R** = 仅 README / 仓库结构。
>
> 元数据：stars 与 `pushed_at` 均为 2026-11-02 通过 `gh api` 抓取；Marguerite 对账 HEAD 为 `526c0a7`（2026-11-02），工作区存在未提交改动，本文**只读不改**。
>
> 约束遵守：只新增本文件；未修改源码；未 commit / stash / 切分支；未执行任何外部下载或安装脚本。

---

## 0. 结论：三条最致命的差距

### 0.1 计划状态不按会话归属，且执行中不会自动重规划

Marguerite 不是没有计划系统：`plan::PlanStore` 把 `PlanRevision` / `PlanRun` 持久化到全局 `data_dir/plans.json`（`core/src/plan/mod.rs:288-306`），`plan::runner::run_autonomous` 会为复杂任务自动拆解并逐步执行（`core/src/plan/runner.rs:461-659`）。问题在三个接缝：

1. **计划不按会话归属**。`PlanRun` 字段里没有 `session_id`（`core/src/plan/mod.rs:217-236`）；压缩交接状态明确写着「计划库（plans.json）不按会话归属，无法判定本会话的活动计划」（`core/src/context/compact_state.rs:132-133`）。
2. **重规划没有自动触发**。`replan_run` 的唯一仓内入口是 `plans.replan` RPC（`core/src/plan/mod.rs:1682`，`core/src/gateway/methods.rs:2570`）；`plan::runner` 中没有任何 `replan` 调用点。执行中即使产物缺失或工具连续失败，也不会生成新修订。
3. **检查点不是步骤级续跑**。`agent/task_checkpoint.rs` 自己声明「一期 replay 是整任务重发，不是从断点接着跑」「已落副作用的幂等账本」属于二期（`core/src/agent/task_checkpoint.rs:11-17`），且 `CheckpointStore` 除自身单测外无生产调用点；真正接入 runner 的是 `automation/long_running` 的 checkpoint，它每 N 步存 `runId/stepId/completedSteps`（`core/src/plan/runner.rs:852-868`），但 `resume()` 只校验存在 checkpoint 并置为 `Resumed`（`core/src/automation/long_running.rs:238-255`），不重放步骤。

对比之下，LangGraph 每个 superstep 先落 checkpoint、用 `interrupt` / `Command(resume)` 恢复（`libs/langgraph/langgraph/pregel/_loop.py`）；CrewAI 有 `generate_plan` / `_create_todos_from_plan` / `handle_replan_now`（`libs/crewai/src/crewai/agents/agent_executor.py`）；dsh 的 goal / todo 都是 session log 的可重放状态（`packages/goal/goal/src/domain.ts`、`packages/todo/tool-todo/src/types.ts`），并在模型请求与工具分发前强制 flush checkpoint（`packages/session/session-checkpoint-policy/src/index.ts`）。

**后果**：长任务一旦偏离或中断，只能整单重跑或人工调用 `plans.replan`；这正是「长程任务跑偏」在架构层的根因，而不是提示词问题。

### 0.2 工具失败防线「有库无接线」

Marguerite 已经移植/实现了三套失败策略，但它们都没有真正生效：

- `tools/timeout_policy.rs` 模块头写明「默认关闭 … 当前无生产接线点」（`core/src/tools/timeout_policy.rs:14`）；全仓 grep 除定义与测试外无 `timeout_policy::` 调用。
- `model/failure_policy.rs` 同样「默认关闭 … 当前无生产接线点」（`core/src/model/failure_policy.rs:27`）；全仓无 `failure_policy::` 调用。
- `context/compaction_policy.rs` 同样默认关闭且无生产接线（`core/src/context/compaction_policy.rs:14`）。

实际生效的是另一套较粗的防线：`tool_cycle::dispatch_cached` 用固定 `tokio::time::timeout`（默认 30s，长任务工具 600–900s，模型 `timeout_sec` 上限 1800s）包住工具（`core/src/agent/tool_cycle.rs:828-902`、`:162-184`），失败后返回 `ToolResult::Timeout`；`CircuitBreaker` 在连续 5 次错误、60s 窗口错误率 >15%、同参连续 3 步时熔断（`core/src/agent/tool_cycle.rs:201-210`、`:327-384`）；`ToolCache` 只对只读白名单工具做结果缓存（`core/src/agent/tool_cache.rs:67-121`）。

缺的不是「一个超时」，而是**工具级重试语义、幂等键、副作用账本、稳定错误码**。OpenAI Agents SDK 的 `FunctionTool.timeout_seconds` 默认把超时变成模型可见的 `error_as_result`（`src/agents/tool.py`），`RetryPolicyContext` 用 `replay_safety` 明确区分 safe / unsafe / unknown 重放（`src/agents/retry.py`）；CrewAI 的 `ToolFailurePolicy` 把失败分成 6 类并标注 `retryable`（`lib/crewai/src/crewai/tools/tool_failure.py`）；dsh 的 timeout-policy 以插件形式挂在 `tools/execute` 链上（是否加载由部署组合决定），超时返回结构化 `TOOL_TIMEOUT`（`packages/guard/timeout-policy/src/index.ts`）。Marguerite 把 dsh 的这套思想抄进了 `timeout_policy.rs`，但停在了库里。

**后果**：在计划路径上，工具失败会升级为「整步失败 → 整 run 取消」；聊天路径虽把错误回灌给模型，但没有结构化重试语义。两条路径都没有账本判断写类工具的副作用是否已经发生。

### 0.3 并行成员共享工作区，没有单写者 / 写租约

`Team::run` 是「一次性 spawn 全部成员、无依赖图调度」的单波扇出（`core/src/agent/team.rs:278-322`，注释原文「单波并行扇出：一次性 spawn 全部成员（无依赖图调度）」）；所有成员共享同一个 `SubAgentManager` 的 `ToolRegistry` 与同一工作区（`core/src/agent/subagent.rs:207-240`、`:920-941`）。子代理的上下文确实隔离了——每个 child 只拿到 `task + context + system`，不继承父消息历史（`core/src/agent/subagent.rs:928-941`）——但**文件写入没有隔离**：

- `agent/worktree.rs` 有完整的 `WorktreeManager`（`core/src/agent/worktree.rs:233-380`），但全仓 grep 只命中模块自身与测试，**零生产调用点**。
- `orchestration/task_state.rs` 有「单节点失败只阻塞下游」的正确状态机（`core/src/orchestration/task_state.rs:176-181`），但 `TaskState` 同样**零生产调用点**；plan runner 在产物缺失时直接 `cancel_and_broadcast` 整个 run（`core/src/plan/runner.rs:824-843`）。
- 团队信箱 `Mailbox` 按角色名路由（`core/src/agent/team.rs:64-128`、`:412-419`），但没有按路径的写锁，也没有 per-member 工具/权限范围。

对比：LangGraph 的 `LastValue.update` 在同一步收到两个写会抛 `InvalidUpdateError`，强制单写或显式 reducer（`libs/langgraph/langgraph/channels/last_value.py`）；AutoGen 的 group chat manager 串行选 speaker、按 topic 路由（`_base_group_chat.py` / `_base_group_chat_manager.py`）；dsh 的 child agent 持久化 `delegationDepth`、`parentSession`、`seedLength`，并在 child 自己的 scope 里施加 `toolFilter` / `persona`（`packages/subagent/subagent/src/child-agent.ts`）；Cline 用 git stash + 每 session 独立 `GIT_INDEX_FILE` 做 checkpoint（`sdk/packages/core/src/session/hooks/checkpoint-hooks.ts`）。

**后果**：并行成员会互相覆盖文件、看到对方的半成品；一个分支失败会把整单拖停，和 `TaskState` 注释里写的「历史教训：编排层一处失败就 abort 全树」是同一类问题。

### 0.4 横切判断：不是「没有机制」，而是「机制休眠」

| 机制 | 位置 | 现状 | 证据 |
|---|---|---|---|
| `TaskState` DAG 运行时 | `core/src/orchestration/task_state.rs` | 零生产调用点 | 全仓 grep 仅模块自身与测试 |
| `TaskCheckpoint` / `CheckpointStore` | `core/src/agent/task_checkpoint.rs` | 零生产调用点；二期未做 | 模块头 `:11-17`；grep 仅自身与测试 |
| `WorktreeManager` | `core/src/agent/worktree.rs` | 零生产调用点 | grep 仅模块自身与测试 |
| `timeout_policy` | `core/src/tools/timeout_policy.rs` | 默认关闭、无接线 | `:14`；grep 无调用 |
| `failure_policy` | `core/src/model/failure_policy.rs` | 默认关闭、无接线 | `:27`；grep 无调用 |
| `compaction_policy` | `core/src/context/compaction_policy.rs` | 默认关闭、无接线 | `:14`；grep 无调用 |
| 基准评分面板 | `core/src/agent/benchmarks/registry.rs` | 全部 `Unverified` | `:30-68` |

这解释了为什么「看起来什么都有」但长任务仍然跑偏：**正确的基础设施被建在了旁路，主链路仍走旧路径**。

---

## 1. 对象与实读证据

### 1.1 开源 harness / agent 框架

> Stars 与 `pushed_at` 为 2026-11-02 抓取；「实读证据」只列本次实际通过 GitHub contents API 或本地文件读到的路径与符号；标「仅读 README」的没有源码证据。

| 对象 | URL / 版本 | Stars | 最近推送 | 实读证据（文件 → 类/函数） | 等级 |
|---|---|---:|---|---|---|
| OpenAI Agents SDK | https://github.com/openai/openai-agents-python | 30449 | 2026-11-01T04:56:10Z | `src/agents/run_state.py` → `RunState`（durable pause/resume）；`src/agents/retry.py` → `RetryPolicyContext`（`replay_safety`）；`src/agents/tool.py` → `FunctionTool.timeout_seconds` / `timeout_behavior`；`src/agents/memory/session.py` → `run_compaction`；`src/agents/handoffs/history.py` → `nest_handoff_history` | S |
| LangGraph | https://github.com/langchain-ai/langgraph | 44308 | 2026-11-02T04:37:36Z | `libs/langgraph/langgraph/pregel/_loop.py` → `PregelLoop.tick`（每 superstep checkpoint + `GraphInterrupt`）；`pregel/_retry.py` → `run_with_retry`；`channels/last_value.py` → `LastValue.update`；`libs/prebuilt/langgraph/prebuilt/tool_node.py` → `ToolNode` | S |
| AutoGen | https://github.com/microsoft/autogen | 61670 | 2026-10-28T14:45:27Z | `python/.../_group_chat/_base_group_chat.py` → `BaseGroupChat`（`SingleThreadedAgentRuntime` + topic）；`_base_group_chat_manager.py` → `handle_agent_response` / `_apply_termination_condition`；`_terminations.py` → `MaxMessageTermination` / `HandoffTermination`；`_swarm_group_chat.py` → `select_speaker` / `save_state` | S |
| CrewAI | https://github.com/crewAIInc/crewAI | 60403 | 2026-11-02T06:37:07Z | `lib/crewai/src/crewai/agents/agent_executor.py` → `generate_plan` / `_create_todos_from_plan` / `handle_replan_now`；`tools/tool_failure.py` → `ToolFailurePolicy`；`tools/tool_usage.py` → `_check_tool_repeated_usage`；`crew.py` → `from_checkpoint` / `fork`；`memory/unified_memory.py` → `Memory.remember` / `recall` / `scope` | S |
| Letta | https://github.com/letta-ai/letta（tag `0.16.8`） | 25319 | 2026-10-18T22:28:04Z | `letta/agents/letta_agent_v3.py` → `LettaAgentV3.step` / `_compute_tool_return_truncation_chars`；`letta/services/summarizer/compact.py` → `compact_messages`；`letta/services/block_manager.py` → `update_block_async` / `_rebuild_system_prompts_for_connected_agents`；`letta/groups/sleeptime_multi_agent_v4.py` → `run_sleeptime_agents` | S（tag；main 已无该路径） |
| DSPy | https://github.com/stanfordnlp/dspy | 38882 | 2026-11-01T14:28:30Z | `dspy/predict/react.py` → `ReAct(max_iters=20)`；`dspy/adapters/types/tool.py` → `Tool._validate_and_parse_args`；`dspy/primitives/base_module.py` → `dump_state` / `load_state`；`dspy/evaluate/evaluate.py` → `Evaluate` | S |
| Semantic Kernel | https://github.com/microsoft/semantic-kernel | 28725 | 2026-10-31T00:48:15Z | `python/semantic_kernel/kernel.py` → `Kernel.invoke`；`filters/auto_function_invocation/auto_function_invocation_context.py` → `terminate` / `function_result`；`processes/process_builder.py` → `ProcessBuilder.build`；`agents/group_chat/agent_group_chat.py` → `AgentGroupChat` | S |
| Pydantic AI | https://github.com/pydantic/pydantic-ai | 20992 | 2026-11-02T06:15:57Z | `pydantic_ai_slim/pydantic_ai/_agent_graph.py` → `build_agent_graph` / `GraphAgentState`；`conversation.py` → `Conversation`（`revision` 乐观并发）；`tool_manager.py` → `ToolManager(default_max_retries=1)`；`tools.py` → `Tool(timeout, max_retries, requires_approval)`；`durable_exec/_base.py` | S |
| Mastra | https://github.com/mastra-ai/mastra | 29268 | 2026-11-02T07:01:52Z | `packages/core/src/workflows/workflow.ts` → `Workflow.resume` / `restart` / `timeTravel`；`tools/tool.ts` → `requireApproval`；`tools/validation.ts` → `validateToolInput`；`workflows/execution-engine.ts` → `persistResumeClaim` / `pruneSnapshot` | S |
| LlamaIndex Workflows | https://github.com/run-llama/llama_index | 52779 | 2026-10-26T21:25:10Z | `llama-index-core/.../agent/workflow/base_agent.py` → `BaseWorkflowAgent`（`DEFAULT_MAX_ITERATIONS=20`、`_call_tool`）；`multi_agent_workflow.py` → handoff / `can_handoff_to`；`memory/chat_summary_memory_buffer.py` → `ChatSummaryMemoryBuffer` | S |
| Claude Agent SDK（官方薄壳） | https://github.com/anthropics/claude-agent-sdk-python | 8406 | 2026-10-31T01:47:12Z | `src/claude_agent_sdk/_internal/client.py` → `InternalClient.process_query` / `_configure_can_use_tool`；循环、预算、压缩语义在官方文档（`max_turns` / `max_budget_usd` / `hooks` / compaction） | S + D |
| opencode | https://github.com/sst/opencode | 223924 | 2026-11-02T06:25:10Z | `packages/core/src/session/execution.ts` → `SessionExecution.interrupt` / `terminal` / `SessionRunCoordinator`；`session/compaction.ts` → `SessionCompaction.compact` / `precompute`；`tool/plugin/shell.ts` → `DEFAULT_TIMEOUT_MS=120000`；`tool/plugin/patch.ts` → `PatchTool`；`permission.ts` → `Permission.evaluate` / `ask` | S |
| Cline | https://github.com/cline/cline | 71192 | 2026-11-02T02:24:11Z | `sdk/packages/agents/src/agent-runtime.ts` → `AgentRuntime`（`maxIterations`、`PROVIDER_ERROR_MAX_RETRIES=3`、`MAX_TOKENS_RECOVERY_LIMIT=3`）；`sdk/packages/core/.../message-builder.ts` → `MessageBuilder`；`sdk/packages/core/.../checkpoint-hooks.ts` → git stash + 独立 `GIT_INDEX_FILE` | S |
| OpenHands | https://github.com/All-Hands-AI/OpenHands | 92469 | 2026-11-02T06:40:51Z | **仅读 README / 官方文档**；当前仓库已是 Electron 桌面壳，Python agent 核心不在该仓库，未读到可核验的源码函数 | R + D |
| dsh（本地 clone） | https://github.com/deepseek-ai/deepseek-harness，`third_party/harness/harness-core`，commit `47f9438`（2026-08-13） | — | 2026-08-13 | 见 §1.3 | S |

> 说明：OpenAI / Pydantic AI / DSPy / Semantic Kernel / LangGraph 未找到内置 eval 框架；这是「未找到」，不等于「不存在」。LlamaIndex 的 workflow retry / checkpoint 实现在外部 `llama-index-workflows` 包，本仓只读到 re-export 与 agent 层。

### 1.2 论文

> 全部通过 `export.arxiv.org/api/query?id_list=...` 核对 ID 与标题，并读 abs 摘要；**仅读摘要，未读全文**。年份取 arXiv 首发年。

| 类别 | 论文（arXiv ID，年份） | 实读来源 | 核心机制 | 对应问题 |
|---|---|---|---|---|
| 规划 | ReAct（2210.03629，2022） | abs 摘要 | 推理轨迹与动作交替；推理用于跟踪/更新计划并处理异常 | a、b |
| 规划 | LATS（2310.04406，2023） | abs 摘要 | MCTS + LM 价值函数 + 自反思 + 环境反馈，支持探索与回溯 | a |
| 规划 | ADaPT（2311.05772，2023） | abs 摘要 | 仅当执行器无法完成子任务时才递归分解，按任务复杂度/模型能力自适应 | a、b |
| 工具 | Toolformer（2302.04761，2023） | abs 摘要 | 自监督学习调哪个 API、何时调、传什么参数、如何并入后续预测 | b |
| 工具 | ToolSandbox（2408.04682，2024） | abs 摘要 | 有状态工具执行、工具间隐式状态依赖、用户模拟器、轨迹里程碑动态评分 | b、评测 |
| 工具 | τ-bench（2406.12045，2024） | abs 摘要 | LM 模拟用户 + 领域策略/API，比对对话终态数据库；`pass^k` 衡量多次试验可靠性 | b、评测 |
| 上下文 | Lost in the Middle（2307.03172，2023） | abs 摘要 | 相关信息位于长上下文中部时性能显著下降，首尾位置最好 | a、评测 |
| 上下文 | MemGPT（2310.08560，2023） | abs 摘要 | 虚拟上下文管理，在分层记忆间搬移数据，以中断控制模型与用户间控制流 | a |
| 上下文 | ACE（2510.04618，2025） | abs 摘要 | 把上下文当作演化 playbook，以生成/反思/策展的增量结构化更新防止 brevity bias 与 context collapse | a、评测 |
| 多智能体 | AutoGen（2308.08155，2023） | abs 摘要 | 可对话、可定制 agent，用自然语言或代码编程会话模式，支持人/工具/LLM 混合 | c |
| 多智能体 | MetaGPT（2308.00352，2023） | abs 摘要 | 把 SOP 编码进 prompt 序列，角色流水线分工并由领域 agent 校验中间产物，抑制级联幻觉 | c |
| 多智能体 | MAST / Why Do Multi-Agent LLM Systems Fail?（2503.13657，2025） | abs 摘要 | 1600+ 轨迹跨 7 框架，归纳 14 种失败模式为系统设计、智能体错位、任务验证三类；LLM 评审与人类 κ=0.88 | c、评测 |
| 恢复/反思 | CRITIC（2305.11738，2023） | abs 摘要 | 初稿后用搜索、代码解释器等外部工具核验特定方面，再依据工具反馈改写 | b、a |
| 恢复/反思 | Agent Workflow Memory（2409.07429，2024） | abs 摘要 | 从经验归纳可复用工作流并选择性注入；Mind2Web、WebArena 相对成功率 +24.6%、+51.1% | a、b |
| 评测 | SWE-bench（2310.06770，2023） | abs 摘要 | 2294 个真实 GitHub issue，执行测试判定，跨函数/文件并需处理超长上下文 | 评测 |
| 评测 | Terminal-Bench（2601.11868，2026） | abs 摘要 | 89 个高难 CLI 任务，每任务独立环境、人工解与完整测试；前沿模型得分 <65% | 评测 |

### 1.3 dsh 本地源码（`third_party/harness/harness-core`）

> dsh 是本地 clone，commit `47f9438`（2026-08-13）；不是上游最新。此前 `docs/research/dsh-rc8-to-011rc1-delta.md` 已勘过一轮，本轮补充读的是主链路的「状态持久化 / 执行器 / 工具防线」源码。

| 维度 | 实读文件 → 符号 | 机制 |
|---|---|---|
| 规划/长任务 | `packages/core/agent-loop/src/agent.ts` → `ReactLoopAgent`、`Inbox`、`cancel` | 每个请求由 session log 派生；`followup` / `steer` / `inject` 区分下一轮、下一步、静默注入；`runMaintenance` 与主循环互斥 |
| 检查点 | `packages/session/session-checkpoint-policy/src/index.ts` → `apply` / `afterCheckpoint` | 模型请求、顶层工具分发、每一步前都先 `sessions.flush`；checkpoint 失败时 fail-closed，不调用下游 adapter / 工具主体 |
| 会话持久化 | `packages/session/session-persistence/src/index.ts` → `SessionPersistence` | append-only event log + header；`append` 持久化后才 resolve；`load` 会平衡中断尾部 |
| 压缩 | `packages/compaction/compaction-basic/src/index.ts` → `BasicCompactionEngine.compactIfNeeded` | `agent/pre-step` 压力触发；replay-aware；`compactionRetries` / `maxOverflowRetries` |
| 工具超时 | `packages/guard/timeout-policy/src/index.ts` → `apply` / `TOOL_TIMEOUT` | 协作式 deadline；工具声明 `timeoutMs` 并响应 `exec.signal`；超时替换为结构化 `TOOL_TIMEOUT` |
| 重复工具 | `packages/guard/repeat-tool-reminder/src/index.ts` → `apply` / `thresholds=[3,5,8]` | 每次重复注入纠偏提醒，不否决调用 |
| Plan 模式 | `packages/plan/plan-mode/src/index.ts` → `PlanModeController` / `EXIT_PLAN_MODE` | plan 只是 session log 里的 `plan/mode` 状态，resume/fork 可恢复；没有强 PlanStore |
| Goal | `packages/goal/goal/src/domain.ts`、`fold.ts` → `goal/change` / `FoldedGoal` | goal 是可重放的全量快照事件；有 `maxGoalRounds`、`revision`、`pause/resume/block/complete` |
| Todo | `packages/todo/tool-todo/src/types.ts` → `todos` projection | 每次 `todo/write` 是整表替换，last-wins；从 session log 折叠 |
| 子代理 | `packages/subagent/subagent/src/child-agent.ts` → `resolveChildDepth` / `childSessionMeta` / `SUBAGENT_DELEGATION_CONTEXT` | 持久化 `delegationDepth`、`parentSession`、`seedLength`；child 只继承父 preset，自己的 persona/toolFilter 在 child scope 内生效 |
| 沙箱 | `packages/sandbox/sandbox-policy/src/index.ts` → `SandboxPolicyService.resolve` | 默认 `read-only`，`workspace-write` 以 session cwd 为边界；`danger-full-access` 需显式；ACL provider 在 `sandbox-windows-acl` |
| 评测 | 未读 | `packages/session/session-telemetry` 目录存在（glob 证据），本次未读实现，不作为源码证据 |

---

## 2. 六维矩阵

> 每行按「主流做法 / Marguerite 现状（带文件证据）/ 差距 / 建议优先级」给出。详细论证见 §2.1–§2.6。

| 维度 | 主流做法（代表对象） | Marguerite 现状（文件证据） | 差距 | 优先级 |
|---|---|---|---|---|
| **规划（含线性/重规划）** | LangGraph：superstep + checkpoint + interrupt + `Command(resume)`；CrewAI：plan/todos + `replan_now`；OpenAI：RunState 检查点 + `max_turns`；dsh：session log 派生的 goal/todo/plan mode；ADaPT：失败才递归分解；LATS：MCTS 回溯 | `plan::PlanStore` 全局 `plans.json`（`core/src/plan/mod.rs:288-306`）；`PlanRun` 无 `session_id`（`:217-236`）；`plan::runner::run_autonomous` 自动拆解+逐步执行（`core/src/plan/runner.rs:461-659`）；`replan_run` 仅 `plans.replan` RPC（`plan/mod.rs:1682`、`gateway/methods.rs:2570`）；`TaskState` / `TaskCheckpoint` 零生产调用；`long_running` checkpoint 只到状态级（`automation/long_running.rs:238-255`） | 计划不按会话归属；执行中不自动重规划；checkpoint 不能步骤级续跑；单步失败取消整 run（`plan/runner.rs:824-843`） | **P0** |
| **执行与工具（注册/沙箱/超时/取消/幂等）** | OpenAI：per-tool timeout→`error_as_result` + `replay_safety`；CrewAI：6 类 `ToolFailure` + retryable；Pydantic AI：校验 + 默认 1 次重试 + 审批延期；Mastra：审批 + step/total/firstChunk 超时；opencode：120s 默认、后台无超时、patch 预验证、permission deny>ask>allow；dsh：协作式 `TOOL_TIMEOUT` + repeat reminder + read-only 默认（ACL 目录未读） | `register_builtin_tools_with_roots` 注册全工具族（`core/src/tools/builtin.rs:127-210`）；`safe_resolve` 防路径逃逸（`core/src/tools/fs_path.rs:65-103`）；`CommandGuard` / `SsrfGuard`（`builtin.rs:135-136`）；`dispatch_cached` 审批在超时之外 + `tokio::time::timeout` + 幂等缓存（`agent/tool_cycle.rs:828-902`）；`CircuitBreaker` 5 连错/15%/同参 3 步（`:201-210`、`:327-384`）；`ToolCache` 只读白名单（`agent/tool_cache.rs:67-121`） | `timeout_policy` / `failure_policy` 默认关闭且零调用；无工具级重试语义；无副作用幂等键/账本；无 OS 级沙箱；错误码仍是 `ToolResult::Timeout` 而非稳定 `TOOL_TIMEOUT` | **P0** |
| **上下文与缓存** | OpenAI：Session + Responses 压缩；Letta：90% 触发 + 工具返回 20% 窗口截断；opencode：15%/≥16k buffer + keep + 后台预压缩；dsh：token meter + replay-aware compaction + tool-result pruner；Mastra：快照 resume | `context/session.rs:compact` 四层（折叠→语义摘要→滑窗→快照）（`:773-849`）；`SummaryCache` LRU（`context/cache.rs`）；稳定前缀 + StreamingLLM 窗口（`context/optimize.rs:18-57`）；中间截断 20k/4k（`context/middle_truncate.rs:29-57`）；大输出落盘 4MB/256/64MB + `tool_output_retrieve`（`context/spool.rs:25-90`）；`compaction_policy` 默认关闭无接线 | 没有 pre-step 压力钩子；没有 provider overflow→压缩→重试闭环；没有 replay-aware / 工具配对保护；缓存只有命中计数，没有请求级缓存归因 | **P1** |
| **记忆** | Letta：memory blocks + sleep-time agents + 共享 block 更新后重建所有挂接 agent 的 prompt；OpenAI：Session + sandbox memory extract；CrewAI：`MemoryScope`；MemGPT：分层虚拟上下文 | 8 层楼层开关（`memory/layers.rs:14-47`）；L1–L3 分层 + 词面优先打分（`memory/tiered.rs:1-28`）；唯一写回闸门 `remember_fact`（`memory/writeback.rs:77-93`）；跨项目事实 JSONL（`memory/cross_project.rs` + `writeback.rs`）；`RoleContext` 只读记忆（`agent/role_context.rs:22-27`、`:130`）；子代理无记忆注入（`agent/subagent.rs:928-941`） | 团队没有共享只读记忆块；没有 consolidation / sleep-time；写路径只在主对话；tiered 是进程级单例，无法按 agent 隔离 | **P1** |
| **多智能体编排** | LangGraph：`LastValue` 单写 + 子图 namespace；AutoGen：manager 串行选 speaker + topic 路由；dsh：child 持久化 depth/lineage/seed + per-child toolFilter；CrewAI：hierarchical manager + `MemoryScope`；Cline：git stash checkpoint | `Team::run` 单波并行扇出（`agent/team.rs:278-322`）；`Team::run_p2p` 依赖波 + `Mailbox` 按角色投递（`:360-419`）；`SubAgentManager` 并发闸门默认 5/上限 64（`agent/subagent.rs:34-43`、`budget_policy.rs:83-90`）；子代理只拿 task+context（`:928-941`）；`WorktreeManager` 零调用；`TaskState` 零调用 | 无单写者/路径写锁；并行成员共享工作区与全量工具面；无 per-member 工具/记忆 scope；无 child session lineage/seed 边界；单分支失败拖停整单 | **P0** |
| **可观测与评测** | OpenAI tracing spans；Pydantic AI OTel；Mastra observability 目录（目录证据）；dsh `session-telemetry` 目录（未读）；评测用 SWE-bench / Terminal-Bench / τ-bench（执行/终态比对 + `pass^k`） | 类型化 `EventBus` + 历史回放（`core/src/events/mod.rs:1-17`）；`ProgressReporter` 成员/工具/阶段事件（`agent/subagent.rs:127-194`）；SQLite usage 台账（`usage/mod.rs:29-97`）；`CompressionReport` 汇总（`agent/obs.rs:29-121`）；`benchmarks/registry.rs` 全部 `Unverified`（`:30-68`）；`capability_bench` 仅 60 条离线路由用例（`agent/capability_bench.rs:1-14`） | 没有 trace 导出（OTel/Langfuse）；没有端到端 eval / benchmark adapter / `pass^k`；没有工具失败分类指标；基准面板诚实但为空 | **P1** |

### 2.1 规划

**主流做法**

- **显式状态 + 持久化**：LangGraph 每个 superstep 先落 checkpoint，`interrupt` 抛 `GraphInterrupt`，恢复时重放 pending writes（`_loop.py`）；dsh 的每个请求由 session log 派生，goal/todo/plan mode 都是可重放事件（`agent.ts`、`goal/domain.ts`、`todo/types.ts`）。
- **重规划触发**：CrewAI `AgentExecutor.generate_plan` → `_create_todos_from_plan`，并提供 `handle_replan_now` 重规划入口；ADaPT 只在执行器失败时递归分解；LATS 用 MCTS 搜索与回溯；OpenHands 用独立 goal judge 在每轮后审计证据并继续跑（官方文档）。
- **验证器**：OpenHands 的 `/goal` 由独立 judge LLM 看 transcript 权威证据；dsh 在模型/工具边界 checkpoint fail-closed；CrewAI 有 guardrail。
- **线性 vs 分层**：OpenAI/Pydantic/DSPy 主要是线性循环 + 轮数上限；LangGraph/CrewAI/dsh 支持图/层级；ADaPT 是「按需分解」的折中。

**Marguerite 现状**

- 有 `PlanRevision` / `PlanRun` / `StepStatus` / `RunStatus` 状态机（`core/src/plan/mod.rs:45-88`、`:89-113`、`:217-236`）；`run_autonomous` 会 `plans_create` → `plans_run` → 逐步 `Orchestrator::dispatch` → `plans_run_advance`（`core/src/plan/runner.rs:494-659`、`:890-898`）。
- 有执行前审批闸门：`plan.require_approval` 时走 `ApprovalGate`，未批准不启动（`runner.rs:513-608`）。
- 有完成门禁：`CompletionGate` 四道检查（反幻觉 / 产物非空 / 时间压力 / 敷衍话术）（`core/src/governance/completion_gate.rs:1-14`），并在 plan runner 里做步骤产物核验（`runner.rs:812-843`）。
- 有反思门禁：`dag::reflect_pass` 对阶段产出做确定性 go/no-go（`core/src/orchestration/dag.rs:300-362`）。
- **缺口**：`replan_run` 只由 `plans.replan` RPC 调（`plan/mod.rs:1682`）；runner 没有消费它。计划库不按会话归属（`compact_state.rs:132-133`）。`TaskState` 的「失败只阻塞下游」没有接入。`TaskCheckpoint` 明确不做步骤级续跑。`long_running` checkpoint 只记录 `runId/stepId/completedSteps`，`resume` 只改状态。

**差距**

1. 计划是「全局计划库」而不是「会话运行态」，多会话/多任务会互相干扰，压缩交接也无法引用当前计划。
2. 执行中偏离不会自动重规划；`replan` 是人工/RPC 动作，长任务没有自愈回路。
3. 失败语义是「整 run 取消」，而不是「阻塞下游、无关分支继续」；这与 `TaskState` 模块头的设计原则相反。
4. 检查点不能步骤级续跑，崩溃后只能整任务重发；`TaskCheckpoint` 的二期承诺（幂等账本、跨进程锁）仍未兑现。

**建议优先级：P0。** 这是长程任务跑偏的第一根因，且改动集中在 plan/orchestration，收益最大。

### 2.2 执行与工具

**主流做法**

- **超时**：OpenAI `FunctionTool.timeout_seconds` + `timeout_behavior="error_as_result"`，把超时变成模型可见错误而不是抛异常；Mastra 分 step/total/firstChunk；opencode 默认 120s、后台命令默认无超时；dsh 协作式 deadline，超时映射为稳定 `TOOL_TIMEOUT`。
- **重试语义**：OpenAI `RetryPolicyContext` 用 `replay_safety` 区分 safe/unsafe/unknown，普通 retry 不绕过重放保护；CrewAI `ToolFailurePolicy` 6 类 + `retryable`；Pydantic AI 工具默认 `max_retries=1`，超时以 retry prompt 回灌模型；Cline 对 provider 错误 3 次指数退避。
- **幂等**：OpenAI 有 pending session write 对账；Pydantic AI `Conversation.revision` 乐观并发；Marguerite 目前只有只读工具结果缓存，没有写工具幂等键。
- **审批/沙箱**：OpenAI `needs_approval`；Mastra `requireApproval`；opencode permission ruleset `deny > ask > allow`，`Unattended` 默认拒绝；dsh 默认 `read-only` 沙箱（Windows ACL provider 目录存在，本次未读实现）；Cline 读类/编辑类分别由 `readFiles` / `editFiles` 控制，未知工具强制弹 UI。
- **错误分类**：OpenAI provider 错误 + 重放安全；CrewAI 6 类工具失败；Marguerite provider 侧有 `AUTH_FAILED / RATE_LIMITED / TIMEOUT / NETWORK / SERVER / OTHER`（`core/src/model/error_taxonomy.rs:24-63`）与步骤错误 `GovernanceGate / Constitution / ReflectGate / Provider / Unknown`（`core/src/errors.rs:22-35`）。

**Marguerite 现状**

- 注册：`register_builtin_tools_with_roots` 一次性注册文件、shell、终端、浏览器、媒体、Office、MCP 等（`core/src/tools/builtin.rs:127-210`）；`ToolRegistry::register_local` 是 append-only，同名覆盖会被拒绝并记账（`core/src/mcp/registry.rs:158-160`、`:229`）。
- 路径安全：`safe_resolve` 组件级前缀 + 软链祖先 canonicalize（`core/src/tools/fs_path.rs:26-103`）；`safe_resolve_any` 多根（`:125-140`）。
- 执行：`dispatch_cached` 先过高危审批（在超时之外，避免 60s 审批被 30s 工具超时掐死），再走 `ToolCache` 或 `tokio::time::timeout`（`core/src/agent/tool_cycle.rs:828-902`）；超时返回 `ToolResult::Timeout`；错误返回 `EXECUTION_ERROR`。
- 韧性：`CircuitBreaker` 连续 5 次错误、60s 窗口错误率 >15%（最少 8 样本）、同参连续 3 步；`pauses_task` 把「同参重复」交回 doom-loop，避免误杀（`:201-210`、`:327-384`、`:462-477`）；doom-loop 3 次纠偏、5 次硬中止（`agent/stream_loop.rs:47-59`）。
- 审批：`ApprovalGate` 单挂起、非交互 fail-closed、超时 fail-closed（`core/src/guard/gateway.rs:84-218`）；高危工具在 `suspend_for_high_risk` 挂起（`tool_cycle.rs:933-960`）。
- **缺口**：`timeout_policy` / `failure_policy` 无调用；工具定义没有统一 `timeoutMs` 字段；没有 `ToolInvocation` 幂等键/副作用账本；没有写工具补偿；没有 OS 级沙箱（`security::exec::sandboxed_exec` 是命令护栏 + 工作区 cwd + 进程树终止，不是文件系统 ACL）（`core/src/security/exec.rs:1-14`、`:118`）。

**差距**

1. 超时策略是「执行层固定默认 + 少数长任务工具硬编码」，不是工具自己的声明式预算；模型显式 `timeout_sec` 只到 1800s。
2. 失败只回灌文本，没有「可重试 / 不可重试 / 需压缩 / 需补工具 / 需用户授权」的结构化动作；`failure_policy` 建好了却没用。
3. 写工具重试不安全：没有幂等键，没有「副作用已发生」账本，`task_checkpoint` 也明确不做。
4. 沙箱强度弱于 dsh 的 read-only 默认 + Windows ACL；当前靠 `CommandGuard` + `safe_resolve` + `SsrfGuard`，对任意脚本/子进程的文件写入约束有限。

**建议优先级：P0。** 工具失败是长任务最常见的断点，且改动集中在 `tool_cycle` + 两个休眠模块，成本可控。

### 2.3 上下文与缓存

**主流做法**

- OpenAI：`Session` + Responses compaction（`run_compaction` 路径）；`previous_response_id` 复用服务端上下文。
- Letta：`context_token_estimate` 驱动压缩；触发阈值 = context_window × `SUMMARIZATION_TRIGGER_MULTIPLIER`（proactive 90%）；工具返回截断 ≈ context_window × 20% × 4 字符，最小 5000；`compact_messages` 支持 self-summarize / sliding-window / summarize-all，压后仍超阈值则 fallback。
- opencode：`SessionCompaction` 支持 auto / overflow / manual；buffer 默认 15% 且 ≥16k，keep 保留近期原文，`precompute` 在接近阈值时后台摘要；`toolOutput.truncate` 在结果进上下文前截断。
- dsh：`ctx.tokenMeter` 统一计量；`BasicCompactionEngine` 在 `agent/pre-step` 压力触发，replay-aware，`compactionRetries` / `maxOverflowRetries`；另有 `compaction-tool-result-pruner`。
- Mastra：workflow snapshot 持久化 + prune + resume claim。

**Marguerite 现状**

- `context/session.rs:compact` 是四层：折叠超长条目 → 语义摘要（LLM 优先，确定性回退，`SummaryCache` 复用）→ 保留最近 N 轮原文 → 预压缩快照（可回滚）（`:773-849`）；有 `compaction_count` / `compression_ratio` / `compact_state`。
- `context/optimize.rs` 稳定前缀（leading System run）+ StreamingLLM 滑窗（sink + recent），并给出 `prefix_cacheable_ratio`（`:18-104`）。
- `context/middle_truncate.rs` 头 20k / 尾 4k + 省略标记；`context/spool.rs` 4MB/文件、256 文件、64MB 总量，内容指纹落盘 + `tool_output_retrieve` 工具（`:25-90`）。
- `agent/tool_cache.rs` 只读白名单结果缓存 + TTL + FIFO 驱逐 + 命中率；`agent/prefix_scope.rs` 共享前缀缓存；`agent/bloom_cache.rs` 语义缓存。
- `context/pressure.rs` 把窗口压力折成 `contextStatus` 三档（watch/advise/compact，0.60/0.75/0.85），与自动压缩 alert 同口径。
- **缺口**：`compaction_policy` 默认关闭无接线；没有 pre-step 压力钩子（dsh 的 `agent/pre-step`）；没有 provider `context_overflow` → 压缩 → 重试的闭环（`failure_policy` 有 `CompressContext` 建议但未用）；压缩没有工具配对/来源标记等 replay-aware 保护。

**差距**

1. 压缩由「入口 alert / 手动 compact」驱动，不是每个模型请求前的统一决策。
2. 撞上 provider 400 后没有自动压缩重试；长会话仍可能直接失败。
3. 工具输出截断/落盘很好，但没有把「截断原因、原始指纹、取回次数」汇总成可审计的上下文预算报表（`obs.rs` 只汇总已有计数，且部分字段没有生产者）。
4. 前缀缓存有观测（`prefix_saved_tokens`），但没有按请求/按工具的缓存归因与失效原因。

**建议优先级：P1。** 现有四层压缩已可用，缺的是「请求前钩子 + overflow 恢复」这两个接缝。

### 2.4 记忆

**主流做法**

- Letta：memory blocks 是可编辑的持久块；`update_block_async` 更新共享 block 后 `_rebuild_system_prompts_for_connected_agents`，保证所有挂接 agent 的 system prompt 一致；`sleeptime_multi_agent_v4` 让后台 agent 只做 memory 管理（prompt 明示「你不是主 agent」）。
- OpenAI Agents SDK：`Session` 短期 + sandbox 关闭时做 memory extract/merge（原始记忆上限 256）。
- CrewAI：`Memory.remember/recall/scope/slice`，`MemoryScope(root_path)` 隔离。
- MemGPT：分层虚拟上下文 + 中断控制。
- ACE：把上下文当演化 playbook，增量生成/反思/策展。

**Marguerite 现状**

- 8 层楼层（sensory / short_term / long_term / recall / cross_project / behavior / tiered / experience），开关真实裁剪，关掉的层连检索都不做（`core/src/memory/layers.rs:1-47`）。
- L1–L3 分层 + 渐进检索；打分改成「词面优先 + 相对截断」，flyhash 只做索引不参与打分（`core/src/memory/tiered.rs:1-28`）。
- 写回唯一入口 `memory::writeback::remember_fact`，先过 `promote::decide`（Drop/Promote/Keep），Drop 一个字节都不写；同 key 冲突标 `superseded_by` 留痕（`core/src/memory/writeback.rs:1-30`、`:77-93`）。
- `RoleContext` 给多策略/专家/团队/调用链四条路径注入只读记忆、连续性简报、助理简报；明确「只有读，写入仍只走 memory_save 与主对话 remember」（`core/src/agent/role_context.rs:22-27`、`:130-140`）。
- **缺口**：`execute_subagent_task` 只构造 system + task，不注入任何记忆（`agent/subagent.rs:928-941`）；团队没有共享只读记忆块；`memory::inject` 的 tiered 是进程级单例（`memory/inject.rs:34-37`），无法按 agent 隔离；没有 consolidation / sleep-time / 记忆淘汰策略。

**差距**

1. 多智能体没有「共享只读记忆 + 各自私有工作记忆」的分层；团队要么各自空白，要么通过 summary 文本互相污染。
2. 没有后台 consolidation：长期记忆只靠主对话写回，团队产生的经验无法沉淀。
3. 记忆隔离粒度是进程级，无法按 run/agent 做 scope；跨项目事实只按 `source::text` 去重，没有来源可信度/时效衰减。
4. 有 `temporal` / `projection` / `retrieval_intent` 等增强模块，但多数默认关闭，主链路仍用旧五路召回。

**建议优先级：P1。** 记忆本身不弱，缺的是「团队共享读 + 后台整合 + 隔离」。

### 2.5 多智能体编排

**主流做法**

- LangGraph：`Send` 扇出 + 子图 namespace；`LastValue` 同一步两个写直接抛 `InvalidUpdateError`，强制单写或显式 reducer。
- AutoGen：`BaseGroupChat` 内嵌 `SingleThreadedAgentRuntime`，topic 路由 + 输出队列；manager 串行选 speaker；termination 是条件组合；`Swarm` 只认最后一条 `HandoffMessage.target`，`save_state/load_state` 存 current speaker/turn。
- dsh：child agent 持久化 `delegationDepth` / `parentSession` / `seedLength`；child 只继承父 preset，自己的 persona/toolFilter 在 child scope 内；`SUBAGENT_DELEGATION_CONTEXT` 明确「权限在启动时固定，不能从内部扩大」；out-of-process / ACP / Claude Code / Codex 多种 child runner。
- CrewAI：hierarchical manager 分派；`MemoryScope` 隔离；`Crew.from_checkpoint/fork` 事件重放。
- Cline：checkpoint 用 git stash + 每 session 独立 `GIT_INDEX_FILE`，恢复用事务。

**Marguerite 现状**

- 编排形态：`Orchestrator::analyze` 纯规则选 Solo / DualLeader / ExpertTeam / Cluster（`core/src/orchestration/mod.rs:1-13`、`:125-166`）；`dispatch` 分派；`DagKind` 模板分解 + `topo_layers`（`core/src/orchestration/dag.rs:62-85`、`:364-403`）。
- `Team::run`：单波 spawn 全部成员，无依赖图；`Team::run_p2p`：按 `TeamMember.deps` 分波，`Mailbox` 定向/广播（`agent/team.rs:278-322`、`:360-419`）。
- `SubAgentManager`：并发信号量默认 5、上限 64；单成员超时按 `budget_policy` 自适应；取消信号 `select!` 协作退出（`agent/subagent.rs:34-43`、`:568-649`、`budget_policy.rs:83-97`）。
- 子代理上下文：只 `task + context + system`，不继承父历史（`:928-941`），这是正确的隔离方向；团队通过 `aggregated` 文本汇总（`team.rs:348-357`）。
- **缺口**：共享 `ToolRegistry` 与工作区；`WorktreeManager` 零调用；`TaskState` 零调用；没有 per-member `ToolScope` / `MemoryScope` / `WorkspaceLease`；没有 child session lineage/seed；plan runner 单步失败取消整 run。

**差距**

1. 没有单写者：并行成员可同时写同一文件；没有路径锁/租约/写集。
2. 没有工作区隔离：`worktree` 基础设施存在但没接；Cline/LangGraph 的 namespace/worktree 思路未落地。
3. 没有 per-member 权限/工具范围：所有成员拿全量工具面，高危工具只靠全局审批；dsh 的 per-child `toolFilter` 更细。
4. 失败隔离错误：`TaskState` 的正确语义没接，plan runner 仍整单取消。
5. 消息路由弱：`Mailbox` 按角色名，不是按 agent/session id；同名角色/多实例时容易串台（`team.rs:92-104`）。

**建议优先级：P0。** 并行写污染和失败扩散是「多智能体互相污染」的直接根因。

### 2.6 可观测与评测

**主流做法**

- OpenAI：tracing spans（Agent / Function / Handoff / Generation）；Pydantic AI：OTel instrumentation；Mastra：observability 目录含 Langfuse / OTel / LangSmith / DeepEval 导出器；dsh 的 `session-telemetry` 目录存在（本次未读实现，不作为源码证据）。
- 评测：SWE-bench 用执行测试判定；τ-bench 比对终态数据库 + `pass^k`；ToolSandbox 用轨迹里程碑部分分；Terminal-Bench 每任务独立环境 + 完整测试；MAST 提供多智能体失败分类。
- 多数框架**在本次实读路径内没有内置 eval**（OpenAI / Pydantic / DSPy / SK / LangGraph 未找到），评测通常在独立包或外部平台（如 `pydantic_evals`、LangSmith）。

**Marguerite 现状**

- `EventBus` 类型化信封 + 主题匹配 + 历史回放（`core/src/events/mod.rs:1-17`）；`ProgressReporter` 发 `member_started / tool_call / tool_result / member_completed / member_thinking`（`agent/subagent.rs:127-194`）。
- `usage` SQLite 台账：`run_id` / `session` / `model` / prompt/completion/cache_read/cache_creation / created_ms（`core/src/usage/mod.rs:29-97`）；task-local `SESSION` / `RUN_ID` 归因（`:53-57`）；`context::pressure` 产出 `contextStatus`。
- `CompressionReport` 汇总 tool cache / doom repeats / truncated chars / spooled / read stubs，未上报项不输出 0（`agent/obs.rs:15-121`）。
- `benchmarks/registry.rs` 五项全部 `Unverified`，前端显示「—」；`capability_bench` 60 条离线路由用例，明确「不是真实模型基准」（`agent/capability_bench.rs:1-14`）。
- **缺口**：没有 OTel/Langfuse trace 导出；没有端到端 eval harness / benchmark adapter / `pass^k`；没有工具失败分类率、重规划次数、步骤续跑成功率、上下文压缩收益等质量指标；`obs.rs` 的部分字段没有生产者（doom/truncated/spooled/read_stubs 只有构造函数，主链路未汇总）。

**差距**

1. 观测是「事件流 + 用量台账」，不是「可回放的 trace」；跨 agent 的因果链（child → parent → user）没有 trace id。
2. 评测是「离线路由 60 条 + 未验证面板」，没有真实任务成功率；无法证伪「长任务能力」。
3. 缺少失败画像：哪些工具失败最多、哪些错误可重试、重规划是否有效、压缩后是否丢关键证据，都没有指标。
4. 没有 `pass^k` 可靠性度量；单次成功率会系统性高估。

**建议优先级：P1。** 评测是发版门禁的一部分（AGENTS §8 已要求「无新鲜验证证据不得声称完成」），当前只有单元/集成测试，没有 agent 级 eval。

---

## 3. 三个重点问题

### 3.1 a. 别人的 harness 在「长程任务不跑偏」上靠什么？

| 机制 | 代表实现 | 实读证据 | Marguerite 对应 |
|---|---|---|---|
| **计划/目标持久化** | dsh goal/todo/plan mode 都是 session log 可重放事件；CrewAI plan/todos + `from_checkpoint`；OpenAI `RunState` durable pause/resume | `packages/goal/goal/src/domain.ts` / `fold.ts`；`crew.py` `from_checkpoint`；`src/agents/run_state.py` | `PlanStore` 全局 `plans.json`；`long_running` checkpoint；`TaskCheckpoint` 未接线 |
| **重规划触发** | CrewAI `handle_replan_now`；ADaPT 失败才递归分解；LATS MCTS 回溯；OpenHands goal judge 未完成发 followup | `agent_executor.py`；ADaPT abs；LATS abs；OpenHands docs | `replan_run` 只在 `plans.replan` RPC；runner 无调用 |
| **检查点/恢复** | LangGraph 每 superstep checkpoint + `interrupt` + `Command(resume)`；dsh 模型/工具边界 flush；Mastra `resume/restart/timeTravel` | `_loop.py`；`session-checkpoint-policy/src/index.ts`；`workflow.ts` | `long_running` 每 N 步 checkpoint，但 `resume` 只改状态；`TaskCheckpoint` 二期未做 |
| **验证器** | OpenHands 独立 judge LLM 审计证据；dsh checkpoint fail-closed；CrewAI guardrail；Marguerite `CompletionGate` | OpenHands docs；dsh `afterCheckpoint`；`governance/completion_gate.rs` | 有 `CompletionGate` 四道检查 + 步骤产物核验 + `reflect_pass`，但核验失败只取消，不回灌重规划 |
| **上下文/记忆** | MemGPT 分层虚拟上下文；ACE 演化 playbook；Letta 90% 压缩 | abs；Letta `compact.py` | 四层压缩 + 8 层记忆，但无 pre-step 钩子、无 consolidation |

**结论**：主流 harness 的「不跑偏」不是靠一个更强的提示词，而是 **持久化状态 + 可恢复检查点 + 明确的偏离触发 + 独立验证器** 四件套。Marguerite 四件套里「验证器」和「持久化」有一半，**「偏离触发」和「步骤级恢复」基本没有**。这是最该补的。

**最小闭环建议**：

1. `PlanRun` 加 `session_id`，`PlanStore` 按 session 建索引；压缩交接引用当前 plan。
2. 每步结束把 `step_id / artifact hashes / tool ledger / failure class / budget burn` 写进 checkpoint。
3. runner 在三种信号上调用 `replan_run`：产物缺失、同类工具连续失败 ≥2、预算消耗 >80%；只重规划剩余步骤，不整单取消。
4. 独立 verifier 不只看模型自述：复用 `CompletionGate` 的 `FileExists / FileContains / CommandSucceeds`，再加「证据引用必须指向真实文件/命令输出」的检查。

### 3.2 b. 在「工具调用失败」上靠什么？

| 机制 | 代表实现 | 实读证据 | Marguerite 对应 |
|---|---|---|---|
| **超时策略** | OpenAI 每工具 `timeout_seconds`，超时→`error_as_result`；Mastra step/total/firstChunk；opencode 120s 默认、后台无超时；dsh 协作式 `TOOL_TIMEOUT` | `src/agents/tool.py`；Mastra `loop/timeout.ts`；opencode `shell.ts`；dsh `timeout-policy/src/index.ts` | `tool_cycle` 固定 timeout + 长任务工具硬编码；`timeout_policy` 默认关闭无接线 |
| **幂等键** | OpenAI pending session write 对账；Pydantic AI `Conversation.revision` 乐观并发；dsh checkpoint 前 flush | `run_state.py`；`conversation.py`；`session-checkpoint-policy` | `ToolCache` 只对只读工具做结果缓存；写工具无幂等键/账本 |
| **重试语义** | OpenAI `replay_safety` safe/unsafe/unknown；CrewAI 6 类 `ToolFailurePolicy` + `retryable`；Pydantic AI 默认 1 次 + 超时 retry prompt；Cline provider 3 次指数退避 | `retry.py`；`tool_failure.py`；`tool_manager.py`；`agent-runtime.ts` | plan runner 按整步重试（`runner.rs:742-807`）；工具级无重试策略 |
| **错误码分类** | OpenAI provider + replay safety；CrewAI 6 类；Marguerite provider 6 类 + 步骤 5 类 | `error_taxonomy.rs` / `errors.rs` | 有分类，但 `failure_policy` 没接线；`ToolResult::Timeout` 不是稳定码 |
| **审批/沙箱** | Mastra `requireApproval`；opencode deny>ask>allow + `Unattended` 默认拒绝；dsh read-only 默认 + ACL；Cline 读/编辑分开 + 未知工具弹 UI | `tool.ts`；`permission.ts`；`sandbox-policy/src/index.ts`；`sdk-tool-policies.ts` | `ApprovalGate` + `suspend_for_high_risk` + `CommandGuard` + `safe_resolve`；无 OS 级 ACL |
| **部分失败/降级** | CrewAI 失败结果不丢弃其余策略；Marguerite `multi_strategy` 也保留成功策略（`agent/multi_strategy.rs:112-120`） | 同左 | 这一步做对了；但回到工具级仍是整步失败 |

**结论**：主流做法是 **「超时是工具声明 + 重试有安全语义 + 副作用有账本 + 错误有稳定分类」**。Marguerite 有最后一个（分类）和半个第一个（固定超时），缺中间两个。

**最小闭环建议**：

1. 在 `tool_cycle::dispatch_cached` 里接 `timeout_policy::resolve`，工具定义新增 `timeout_ms`；超时统一返回 `TOOL_TIMEOUT`。
2. 接 `failure_policy::classify`，把 `FailurePlan.actions` 映射成 `ToolOutcome`：`RetryWithBackoff` / `CompressContext` / `SupplyTool` / `RequestUserInput` / `ReportToUser`。
3. 新增 `ToolInvocationLedger`：`call_id / tool / args_hash / idempotency_key / side_effect_class / status / started_ms / finished_ms`；写工具必须带 key，重试前查账本。
4. 对 `shell_exec / write_file / delete_file / move_file / apply_patch / git` 标记 `side_effect_class`，并记录补偿动作（删除/还原/跳过）。

### 3.3 c. 在「多智能体不互相污染」上靠什么？

| 机制 | 代表实现 | 实读证据 | Marguerite 对应 |
|---|---|---|---|
| **单写者** | LangGraph `LastValue.update` 同一步两个写抛 `InvalidUpdateError`；AutoGen manager 串行选 speaker；dsh session log 单写 | `last_value.py`；`_base_group_chat_manager.py`；`session-persistence/src/index.ts` | 无；`Team::run` 单波扇出，共享工作区 |
| **消息路由** | AutoGen topic + output queue；CrewAI manager 分派；dsh `Inbox` 区分 next-turn/next-step；Marguerite `Mailbox` 按角色 | `_base_group_chat.py`；AutoGen manager；`agent.ts` `Inbox`；`team.rs:64-128` | `Mailbox` 按角色名，不是 agent/session id；同名角色/多实例易串台 |
| **上下文隔离** | dsh child `delegationDepth` / `parentSession` / `seedLength` + per-child `toolFilter` / persona；LangGraph 子图 namespace；CrewAI `MemoryScope` | `child-agent.ts`；LangGraph subgraph；`unified_memory.py` `MemoryScope` | 子代理只拿 task+context（正确）；但无 per-member tool/memory scope；共享 `ToolRegistry` |
| **工作区隔离** | Cline git stash + 每 session `GIT_INDEX_FILE`；Cursor `/worktree`；Marguerite `WorktreeManager` 未接 | `checkpoint-hooks.ts`；Cursor docs；`worktree.rs` | `WorktreeManager` 零调用；所有成员同一 workspace |
| **失败隔离** | Marguerite `TaskState` 设计「失败只阻塞下游」，但未接；LangGraph 节点错误策略；AutoGen termination 不影响无关 agent | `task_state.rs:176-181`；LangGraph `ToolNode.handle_tool_errors`；AutoGen termination | plan runner 单步失败 `cancel_and_broadcast` 整 run（`runner.rs:824-843`） |
| **记忆隔离** | Letta 共享 block 更新后重建所有挂接 agent prompt；CrewAI `MemoryScope` | `block_manager.py`；`unified_memory.py` | `tiered` 进程级单例；`RoleContext` 只读但子代理不注入 |

**结论**：主流做法是 **「单写者 + 命名空间/作用域 + 显式消息路由 + 失败隔离」**。Marguerite 在「上下文隔离」上方向正确（child 不继承父历史），但 **「文件/工具/记忆」三层没有 scope**，且失败隔离状态机没接。

**最小闭环建议**：

1. `WorkspaceLease`：以 `(session, run, member, path)` 为键的写租约；写工具先申请，冲突时阻塞或返回 `WRITE_CONFLICT`；读工具不受限。
2. 并行代码任务默认分配 `WorktreeManager` 工作树（`worktree.rs` 已有实现），完成后按分支合并/丢弃。
3. `SubAgentConfig` 增加 `tool_scope` / `memory_scope` / `workspace_lease`；child session meta 记录 `parent_session` / `seed_length` / `delegation_depth`（对齐 dsh `childSessionMeta`）。
4. `TaskState` 接入 plan runner / Team：`fail()` 只 `block_downstream`，无关分支继续；每个节点发 `node_started / node_completed / node_blocked` 事件。
5. `Mailbox` 从「按角色」升级为「按 agent_id + role」；消息带 `run_id / member_id / parent_id`，防止同名串台。

---

## 4. 最该补的 10 条差距

> 成本用「改动面/风险」表示：**低** = 单模块、无迁移；**中** = 跨 2–3 模块、需测试；**高** = 跨层 + 数据迁移/兼容。优先级 P0 先做，P1 次之，P2 可排期。

| # | 改动点 | 收益 | 成本 | 依赖 | 优先级 |
|---|---|---|---|---|---|
| 1 | **计划按会话归属 + 自动重规划**：`PlanRun` 加 `session_id`；`PlanStore` 按 session 索引；`plan::runner` 在产物缺失/同类工具连续失败 ≥2/预算 >80% 时调用 `replan_run`，只重规划剩余步骤，不 `cancel_and_broadcast` 整单 | 长任务偏离时自愈；不再整单重跑；压缩交接能引用当前计划 | 中 | `plan/mod.rs` schema、`plan/runner.rs`、`context/compact_state.rs`、事件协议 | **P0** |
| 2 | **工作区写租约 + worktree 隔离**：新增 `WorkspaceLease` / `WriteSet`；写工具申请路径租约；并行代码任务分配 `WorktreeManager` 工作树；冲突返回 `WRITE_CONFLICT` | 消除并行成员覆盖/半成品污染；可合并/回滚 | 高 | `agent/worktree.rs`、`tools/builtin/file_ops.rs`、`tools/builtin/patch.rs`、`orchestration/mod.rs` | **P0** |
| 3 | **接通 timeout/failure policy**：`tool_cycle::dispatch_cached` 读工具 `timeout_ms`；用 `failure_policy::classify` 产出 `TOOL_TIMEOUT / RETRYABLE_TRANSIENT / COMPRESS_CONTEXT / SUPPLY_TOOL / POLICY_REFUSED`；默认开启并保留 env 覆盖 | 统一超时/重试语义；模型能按码纠错；不再 30s 硬杀长工具 | 中 | `tools/timeout_policy.rs`、`model/failure_policy.rs`、`agent/tool_cycle.rs`、`agent/tool_schema.rs` | **P0** |
| 4 | **工具调用账本 + 幂等键**：新增 `ToolInvocationLedger`（SQLite/JSONL）；`call_id / tool / args_hash / idempotency_key / side_effect_class / status`；写工具必须带 key；重试前查账本，已成功则跳过或补偿 | 重试安全；断点续跑不重复副作用；可审计 | 高 | `agent/task_checkpoint.rs`、`automation/long_running.rs`、所有写工具 | **P0** |
| 5 | **步骤级 checkpoint/resume**：plan runner 每步把 `step_id / artifact hashes / tool ledger / budget` 写入 `CheckpointStore`；启动时 `list_interrupted` 恢复；从最后完成步继续，不整任务重发 | 崩溃/重启不丢已完成工作；长任务可续 | 中 | #1、#4、`agent/task_checkpoint.rs`、`plan/runner.rs` | **P1** |
| 6 | **`TaskState` 接入调度**：以 `TaskState` 作为 Team/plan DAG 的权威调度器；`fail()` 只阻塞下游；每节点发事件；按 `parallel_batches` 派发 | 失败隔离；确定性并行；不再一处失败 abort 全树 | 中 | `orchestration/task_state.rs`、`agent/team.rs`、`orchestration/dag.rs` | **P1** |
| 7 | **pre-step 压缩 + overflow 恢复**：每次模型请求前按 `compaction_policy.resolve` 判断压力；provider `context_overflow` 时压缩 + 重试一次；保留工具配对/来源标记 | 避免 400；长会话稳定；压缩可解释 | 中 | `context/compaction_policy.rs`、`context/session.rs`、`agent/stream_loop.rs`、`model/failure_policy.rs` | **P1** |
| 8 | **per-agent scope 隔离**：`SubAgentConfig` 增加 `tool_scope / memory_scope / workspace_lease`；child session meta 记录 `parent_session / seed_length / delegation_depth`；`RoleContext` 只注入白名单记忆 | 防越权/记忆污染；child 历史可重建；团队可控 | 中 | `agent/subagent.rs`、`agent/role_context.rs`、`memory/layers.rs` | **P1** |
| 9 | **eval harness + trace 导出**：新增 `core/src/eval`（或 `scripts/bench`）适配 SWE-bench Verified 子集、Terminal-Bench 子集、τ-bench；记录 `pass^k`；从 `EventBus` 导出 OTel/Langfuse span；指标含完成率、工具失败率、重规划次数、压缩比、单任务成本 | 可证伪的质量；发版门禁有 agent 级证据 | 高 | `events`、`usage`、`security/exec`、外部 benchmark 数据 | **P2** |
| 10 | **团队共享只读记忆 + 后台 consolidation**：编译 `TeamMemoryBlock`（cross_project / experience / tiered）只读注入 Team 成员；新增 sleep-time consolidation 任务做 promote/dedupe/淘汰；写句柄不共享 | 团队一致性；经验沉淀；不互相污染 | 中 | `memory/writeback.rs`、`memory/promote.rs`、`agent/role_context.rs`、`automation/schedule` | **P2** |

---

## 5. 不可得项与边界

| 项 | 状态 | 原因 |
|---|---|---|
| OpenHands 源码函数 | **不可得** | 当前 `All-Hands-AI/OpenHands` 仓库已是 Electron 桌面壳，Python agent 核心不在该仓库；未读到可核验的 `local_conversation.py` / `stuck_detector.py` / `goal/judge.py`。本文只用其官方文档结论（goal judge / max_iterations），标 D |
| Letta 主分支源码 | **不可得** | 主分支已重构为文档/许可，`letta/` 路径不存在；改读 tag `0.16.8`，标 S（tag） |
| opencode `session/processor.ts` | **不可得（当前 HEAD）** | Marguerite `stream_loop.rs` 注释引用的是旧路径；当前 HEAD 未找到 `processor.ts`，执行器在 `session/execution.ts`。因此「opencode 当前 HEAD 的显式 doom-loop 检测」未读到，不将其作为现有机制 |
| LlamaIndex workflow retry / checkpoint | **不可得** | 实现位于外部 `llama-index-workflows` 包（`pyproject` 声明 ≥2.14,<3），本仓只读到 re-export / agent 层 |
| OpenAI / Pydantic / DSPy / SK / LangGraph 内置 eval | **未找到** | 本次实读路径未发现 eval 框架；这是「未找到」，不等于「不存在」。Pydantic AI 生态的 `pydantic_evals`、LangGraph 生态的 LangSmith 评测均未读 |
| dsh telemetry / ACL 实现 | **未读** | `session-telemetry`、`sandbox-windows-acl` 只做目录级 glob，未读实现；正文只将其标为目录证据 |
| Semantic Kernel 通用沙箱 / 重试 | **未找到 / 已废弃** | 未找到通用沙箱；`kernel_reliability_extension.py` 的 `retry_mechanism` 已 deprecated，默认 `PassThroughWithoutRetry` |
| 论文全文 | **未读** | 仅通过 arXiv API 核对 ID/标题并读 abs 摘要；论文中的具体增益数字来自摘要，未复现实验 |
| dsh 上游最新 | **未核验** | 本地 clone 为 `47f9438`（2026-08-13），不是上游最新；`dsh-rc8-to-011rc1-delta.md` 覆盖到 rc.11，但本轮未拉取新代码 |
| 外部代码执行 | **未执行** | 遵守约束：不运行任何下载/安装/外部脚本；只做 HTTP 读取与 `gh api` |
| Star 数 | **时点值** | 2026-11-02 抓取，会随时间变化；不作为长期结论 |

---

## 6. 参考

### 6.1 仓库

- OpenAI Agents SDK — https://github.com/openai/openai-agents-python
- LangGraph — https://github.com/langchain-ai/langgraph
- AutoGen — https://github.com/microsoft/autogen
- CrewAI — https://github.com/crewAIInc/crewAI
- Letta — https://github.com/letta-ai/letta（tag `0.16.8`）
- DSPy — https://github.com/stanfordnlp/dspy
- Semantic Kernel — https://github.com/microsoft/semantic-kernel
- Pydantic AI — https://github.com/pydantic/pydantic-ai
- Mastra — https://github.com/mastra-ai/mastra
- LlamaIndex — https://github.com/run-llama/llama_index
- Claude Agent SDK — https://github.com/anthropics/claude-agent-sdk-python
- opencode — https://github.com/sst/opencode
- Cline — https://github.com/cline/cline
- OpenHands — https://github.com/All-Hands-AI/OpenHands
- dsh（本地）— https://github.com/deepseek-ai/deepseek-harness（`third_party/harness/harness-core`，commit `47f9438`）

### 6.2 论文

- ReAct — https://arxiv.org/abs/2210.03629
- LATS — https://arxiv.org/abs/2310.04406
- ADaPT — https://arxiv.org/abs/2311.05772
- Toolformer — https://arxiv.org/abs/2302.04761
- ToolSandbox — https://arxiv.org/abs/2408.04682
- τ-bench — https://arxiv.org/abs/2406.12045
- Lost in the Middle — https://arxiv.org/abs/2307.03172
- MemGPT — https://arxiv.org/abs/2310.08560
- ACE — https://arxiv.org/abs/2510.04618
- AutoGen — https://arxiv.org/abs/2308.08155
- MetaGPT — https://arxiv.org/abs/2308.00352
- MAST — https://arxiv.org/abs/2503.13657
- CRITIC — https://arxiv.org/abs/2305.11738
- Agent Workflow Memory — https://arxiv.org/abs/2409.07429
- SWE-bench — https://arxiv.org/abs/2310.06770
- Terminal-Bench — https://arxiv.org/abs/2601.11868

### 6.3 官方文档

- Claude Agent SDK · How the agent loop works — https://code.claude.com/docs/en/agent-sdk/agent-loop
- Claude · Compaction at a token threshold — https://platform.claude.com/docs/en/build-with-claude/compaction-threshold
- OpenHands · Goal Completion Loop — https://docs.openhands.dev/sdk/guides/convo-goal
- OpenHands · Conversation Goals — https://docs.openhands.dev/sdk/guides/agent-server/conversation-goals
- Cursor Changelog 2026-04-02 — https://cursor.com/changelog/04-02-26
