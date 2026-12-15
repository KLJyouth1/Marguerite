# 编排模式与团队协作（solo/max/team/cluster/swarm + SubAgent/TeamMember）

<cite>
**本文档引用的文件**
- [core/src/orchestration/mod.rs](file://core/src/orchestration/mod.rs)
- [core/src/orchestration/dag.rs](file://core/src/orchestration/dag.rs)
- [core/src/orchestration/choice.rs](file://core/src/orchestration/choice.rs)
- [core/src/orchestration/cancel.rs](file://core/src/orchestration/cancel.rs)
- [core/src/orchestration/deliverable.rs](file://core/src/orchestration/deliverable.rs)
- [core/src/orchestration/member_registry.rs](file://core/src/orchestration/member_registry.rs)
- [core/src/orchestration/task_state.rs](file://core/src/orchestration/task_state.rs)
- [core/src/agent/team.rs](file://core/src/agent/team.rs)
- [core/src/agent/subagent.rs](file://core/src/agent/subagent.rs)
- [core/src/agent/trellis.rs](file://core/src/agent/trellis.rs)
- [core/src/agent/mod.rs](file://core/src/agent/mod.rs)
- [core/src/domain/mod.rs](file://core/src/domain/mod.rs)
- [core/src/team/dag.rs](file://core/src/team/dag.rs)
- [core/src/team/budget.rs](file://core/src/team/budget.rs)
- [core/src/team/isolation.rs](file://core/src/team/isolation.rs)
- [core/src/governance/completion_gate.rs](file://core/src/governance/completion_gate.rs)
- [core/src/events/mod.rs](file://core/src/events/mod.rs)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介

本仓库的自动编排（Orchestration）子系统位于 `core/src/orchestration`，其职责是：给定用户一句话，**自动**决定采用哪一种编排形态（Solo / MAX 双带队 / 专家团队 / 集群 / 交付流水线），把任务分解为角色专精的子 Agent 并行或顺序执行，最后由 lead 综合成最终答复。模块文档中明确声明三条设计约束：零用户编排 UI、复用既有原语（`AgentRuntime` / `SubAgentManager` / `ModelRouter` / `Classifier`）、`Orchestrator::analyze` 为纯规则分析不调用 LLM（可离线运行）。因此前端可以只读展示「这条输入会被选择何种编排」，而真实调度全部发生在后端。

与编排引擎衔接的上下游包括：
- **意图选举与信任度模式**：`analyze` 先调用 `Classifier` 做意图分类与复杂度评估；路由到 `AgentMode` 后由上层（PlanGate / 模式层）决定是否真的启用编排，并在 Bloom（蜂群）路径下接入 Captain + Copilot 双模型。
- **`AgentRuntime`**：作为 lead 运行时持有会话、工具链与工作区，供 `dispatch_*` 各分支消费。
- **`PlanGate` / `CompletionGate`**：前者在 dispatch 前做宪法前置裁决，后者在产出之后做反幻觉/非空/时间压力/敷衍检测，两者共同构成编排门控。

本文件围绕以下目标展开：`mod.rs` 的模式入口与注册机制、`solo` 与 `max` 的职责边界、`team.rs` 的团队契约、`dag.rs` 的 DAG 蜂群推进，以及它们与 `SubAgentManager` / `trellis_wait_all` / `TeamMember` / `TeamOutcome` 的数据流转。

## 项目结构

编排模块采用「一个主入口 + 按功能拆分子模块」的组织方式：

```mermaid
graph TB
    subgraph "orchestration 模块"
        MOD["mod.rs<br/>Orchestrator / analyze / dispatch"]
        CH["choice.rs<br/>BloomForm 枚举"]
        CG["cancel.rs<br/>CancelGuard / 取消传播"]
        DG["dag.rs<br/>TaskNode / decompose / run_dag / topo_layers"]
        DL["deliverable.rs<br/>DeliverableContract"]
        MR["member_registry.rs<br/>成员名册"]
        TS["task_state.rs<br/>任务状态"]
    end
    subgraph "agent 协作层"
        SUB["subagent.rs<br/>SubAgent / SubAgentManager"]
        TEAM["team.rs<br/>Team / TeamMember / Mailbox"]
        TRELLIS["trellis.rs<br/>trellis_wait_all / TrellisDone"]
    end
    subgraph "领域与治理"
        DOMAIN["domain/mod.rs<br/>AgentMode"]
        PLAN["governance/completion_gate.rs<br/>PlanGate / CompletionGate"]
        EV["events/mod.rs<br/>EventBus / Envelope"]
    end
    MOD --> DOMAIN
    MOD --> PLAN
    MOD --> EV
    MOD --> SUB
    MOD --> TEAM
    MOD --> DG
    DG --> SUB
    TEAM --> SUB
    SUB --> TRELLIS
```

**图表来源**
- [core/src/orchestration/mod.rs:24-36](file://core/src/orchestration/mod.rs#L24-L36)
- [core/src/orchestration/dag.rs:1-20](file://core/src/orchestration/dag.rs#L1-L20)
- [core/src/agent/trellis.rs:1-15](file://core/src/agent/trellis.rs#L1-L15)

**本节引用来源**
- [core/src/orchestration/mod.rs:1-36](file://core/src/orchestration/mod.rs#L1-L36)

## 核心组件

### `Orchestrator`：编排器的全局骨架

`Orchestrator` 是编排器对象，持有 lead 运行时、子 Agent 管理器、分类器、模型路由器、工具登记处、两道门禁（`plan_gate`、`completion_gate`）、工作区根、Persona 宪章，以及研究/视觉/自动化等一等能力。它还维护本轮的 `last_run_id`（用于失败兜底帧的 runId 一致性）、`run_notice`（`run_started` 首帧携带派发决策提示，避免被误认为模式切换）、`cancel_guard`（停止按钮经 `cancel::cancel_session` 命中）和 `run_reporter`。

`mode` 字段区分当前运行模式（`Plan` / `Agent` / `Bloom`）。`force_solo` 强制忽略 DualLeader / ExpertTeam / Cluster 策略抉择——计划执行体在拆解为原子任务时必须设置此项，否则在缺少工具/网络的环境下会失控挂起。`solo_with_tools` 控制 Solo 分支是否启用工具回路（默认 false 以向后兼容单轮文本行为）。

构造入口提供多种 `new*` 变体，其中 `connect_configured_mcp_clients` 负责装配 MCP 客户端：catalog 托管的 server 只做连接不拉工具目录（`lazy = true`），由 `activate_mcp_for_turn` 按回合命中懒激活；自定义 server 则在独立线程里建 runtime 并连接，失败 best-effort 跳过。`spawn_mcp_assembly` 在阻塞池上装配，避免占住异步运行时线程。

关键方法签名位置：
- `impl Orchestrator` 起始于行附近，`analyze` 定义于行附近，`dispatch_bloom` 与 `dispatch_bloom_swarm` 定义于行附近，`build_team` 辅助函数定义于行附近。

**本节引用来源**
- [core/src/orchestration/mod.rs:53-115](file://core/src/orchestration/mod.rs#L53-L115)
- [core/src/orchestration/mod.rs:117-220](file://core/src/orchestration/mod.rs#L117-L220)
- [core/src/orchestration/mod.rs:357-408](file://core/src/orchestration/mod.rs#L357-L408)
- [core/src/orchestration/mod.rs:684-700](file://core/src/orchestration/mod.rs#L684-L700)

### `SubtaskSpec` / `TaskAnalysis` / `OrchestrationOutcome`：分析的三段式数据

- `SubtaskSpec`：描述一个子 Agent 的规格（role / system_prompt / task / intent / complexity / deps）。role 使用 `String` 而非静态字符串，因为蜂群规模与名册长度由用户选择决定，静态表无法覆盖任意多个成员，否则会出现重名导致信箱串台。`deps` 由 `assign_dependencies` 离线确定性填充，为空即无依赖可并行，非空则须在其全部完成后才被 spawn。
- `TaskAnalysis`：分析结果（intent / complexity / needs_llm / strategy / subtasks / contract / rationale）。`contract` 仅在 `AgentMode::Pipeline` 时有值，供 `router_decision` 向前端投递结构化 subtasks 并完成门禁核验契约声明的 `target_path`。
- `OrchestrationOutcome`：编排执行结果（strategy / lead_reply / subagent_summaries / analysis / completion_verdict / reflect_verdict / llm_call_count / total_elapsed_ms）。其中 `reflect_verdict` 仅 Reflect 形态有值，`go=false` 表示产出未被自检通过不可信。

`OrchestrationOutcome::report_completion` 根据 `completion_verdict.allowed` 向 reporter 上报 `run_completed` 或 `run_failed`，并把 reply 与 summaries 截断（reply 上限 8000 字符、summaries 单项上限 800 字符）以避免事件体积膨胀。

**本节引用来源**
- [core/src/orchestration/mod.rs:213-262](file://core/src/orchestration/mod.rs#L213-L262)
- [core/src/orchestration/mod.rs:264-356](file://core/src/orchestration/mod.rs#L264-L356)

### 模式入口与五种模式的统一启动

`Orchestrator::analyze(text)` 是纯规则入口，返回 `TaskAnalysis`；`dispatch` / `finish_dispatch` 是实际执行链路。当 `mode` 为 `Bloom` 时走 `dispatch_bloom`，它先解析 `BloomForm`（来自 `choice.rs`），再落到 `dispatch_bloom_auto` 或 `dispatch_bloom_swarm`；其余模式维持既有「分析 → 选形态 → 执行 → 综合」链路，行为不变。

五种 `AgentMode` 定义于 `core/src/domain/mod.rs`：
- `Solo`：等价于标准 AI 助手单 Agent 编码循环（基线）。
- `DualLeader`：MAX 双带队，规划者先行、执行者据计划落地。
- `ExpertTeam`：专家团队并行。
- `Cluster`：集群并行分发。
- `Pipeline`：交付流水线（复合任务，此时 `analysis.contract` 有值）。

`AgentMode::derive` 从 `UserMode` 映射而来：MinimalAsk/StandardAsk/ExtremeAsk → Solo；MinimalPlan/StandardPlan → Solo；ExtremePlan → ExpertTeam；MinimalDoIt → DualLeader；StandardDoIt → ExpertTeam；ExtremeDoIt → Cluster。

`strategy_for_text` 中的复杂路径 fan-out 默认分片数为 `DEFAULT_FANOUT = 6`，每个分片对应一个并行「编码实现」子代理，受 `SubAgentConfig::max_concurrent` 并发上限约束。蜂群/子专家/自主闭环上限现由 `current_bloom_spec()` 按运行时模式取内置 YAML 规格，再叠加用户 `swarm_config.json` 覆盖。

**本节引用来源**
- [core/src/orchestration/mod.rs:1603-1640](file://core/src/orchestration/mod.rs#L1603-L1640)
- [core/src/orchestration/mod.rs:2080-2105](file://core/src/orchestration/mod.rs#L2080-L2105)
- [core/src/orchestration/mod.rs:2486-2600](file://core/src/orchestration/mod.rs#L2486-L2600)
- [core/src/orchestration/mod.rs:4378-4391](file://core/src/orchestration/mod.rs#L4378-L4391)
- [core/src/domain/mod.rs:25-75](file://core/src/domain/mod.rs#L25-L75)

### `solo` 单代理分支的职责边界与适用场景

`Solo` 是最小可行路径：当意图单一且复杂度低时直接走 lead 的单 Agent 循环，无需子代理与团队。`Orchestrator::dispatch` 中对 `AgentMode::Solo` 的分支直接返回 `finish_dispatch(..., AgentMode::Solo, answer, vec![], None)`。

边界要点：
- `force_solo` 由计划执行体设置，避免计划子步骤再次升级为多 Agent 策略（既浪费额度，又会在缺少工具/网络环境下挂起）。
- `solo_with_tools` 默认 false 保持文本行为；计划执行体置 true，使产物门禁（Gap1）与步骤级核验（Gap3）能拿到真实落盘依据。
- 若工具回路失败或不可用，Bloom 路径会退回到 `dispatch_bloom_auto` 保证可用性。

适用场景：简单问答、解释型查询、不需要跨角色分工的任务。

**本节引用来源**
- [core/src/orchestration/mod.rs:357-390](file://core/src/orchestration/mod.rs#L357-L390)
- [core/src/orchestration/mod.rs:2072-2133](file://core/src/orchestration/mod.rs#L2072-L2133)

### `max`（增强模式 / DualLeader）如何叠加额外能力与扩展步骤

MAX 双带队在规划阶段与执行阶段之间插入显式的规划者→执行者两步序。`dispatch_bloom` 对非 bloom 走法会设置 `analysis.strategy = AgentMode::DualLeader`，并由 `dual_leader_specs()` 产出对应的 `SubtaskSpec` 列表，随后交给统一的团队执行路径。

增强点体现在：
- `current_bloom_spec()` 在 `OmniTranscend` 模式下切换到 `omni_transcend.yaml`（深想 4/验证 4/蜂群 13/子专家 6/预算 160k/24 步/锚定 5 段），其余回 `bloom.yaml`。
- `AutoLoopGuard` 提供盲重试守卫：同一失败签名连续出现两次即停，避免「改了又改还是同一个问题」。
- `qa_pass` / `qa_failure_signature` 提供确定性 QA 判定与签名，供 `run_bloom_auto` 对比。
- 产物归因 `impact_modules` 只做纯字符串归并（不读盘、不猜语言），用于事后审计「一次跨模块改动到底碰了几块」。

**本节引用来源**
- [core/src/orchestration/mod.rs:96-115](file://core/src/orchestration/mod.rs#L96-L115)
- [core/src/orchestration/mod.rs:117-212](file://core/src/orchestration/mod.rs#L117-L212)
- [core/src/orchestration/mod.rs:4378-4391](file://core/src/orchestration/mod.rs#L4378-L4391)

### `team.rs` 的团队协作契约

#### `TeamMember`：角色定义

`TeamMember` 描述团队成员：role / system_prompt / task / intent / complexity / deps。`depends_on(role)` 支持链式声明依赖（须在其余成员全部完成后方可唤醒）。它是 `Team` 的成员键，因此必须唯一。

#### `Mailbox`：P2P 消息与成员通信

`Mailbox` 提供 `send` / `send_to` / `broadcast` / `drain_for` / `peek_for` / `len` / `is_empty`。`drain_for` 是非破坏性读取后的清空语义（保留其他角色的消息），`peek_for` 不移除，适合广播给同角色的所有成员。

#### `TeamOutcome`：聚合语义

`TeamOutcome` 含 `member_results: Vec<(String, String)>`（角色, 结论；失败成员的结论也是失败原因不丢弃）与 `aggregated`（按 `[角色] 结论` 拼接供 lead 综合）。`is_empty()` 判断空团队。

#### `Team`：执行内核

`Team` 有 `members`、可选 `prefix_cache`（W-2，团队内共享 KV 块）、可选 `prefetch`（W-9，队级预填充去重）与 `session`。`run` 与 `run_p2p` 两个版本。`ensure_concurrency(self.members.len())` 按成员数抬升并发闸门，避免大团队被默认 5 并发卡住。

`run_p2p` 的核心算法：
1. 提升并发闸门，初始化 mailbox、`done`（已结束）、`succeeded`（成功）、`remaining`。
2. 每轮扫描 `remaining`，找出依赖已满足的成员集合 `ready`。
3. 若无 ready：区分「依赖失败」与「真正的环依赖」，失败节点记 `[依赖失败：前置角色 {dep} 未执行]`，环节点记 `[依赖环：... 无法调度]` 并退出。
4. 对 ready 成员 `spawn_with_spec`，收集 `wave`。
5. `wait_for_member_ids` 等待本波完成；判定成功与否，成功才 `broadcast` 并加入 `succeeded`；无论成败都计入 `done` 与 `member_results`。
6. 仅移除已真实 spawn 并完成的成员索引，绝不波及未 spawn 的同角色成员。

这修复了历史缺陷「同角色异依赖被静默丢弃」。

**本节引用来源**
- [core/src/agent/team.rs:25-200](file://core/src/agent/team.rs#L25-L200)
- [core/src/agent/team.rs:385-764](file://core/src/agent/team.rs#L385-L764)

### `trellis_wait_all`：并行等待与超时处理

`trellis_wait_all` 解决 `SubAgentManager::wait_all` 内部「每完成一个就重新锁 + 扫描全量 agents」的隐性忙轮询问题。实现要点：
- 一次订阅 `**.tool_result`，用 `HashSet` 维护待等待集合，绝不重新遍历 HashMap，从不 sleep。
- 若 `EventBus` 为 `None`，自动回退到 `SubAgentManager::wait_all` 旧路径（向后兼容）。
- 初始快照：对已完成终态的 id 直接收集，避免 subscribe 前事件已被发出而丢失。
- 历史回放：遍历 `bus.history_all()`，不能只取「最近 1ms」，因为并行调度可能让 publish 与 wait 之间超过 1ms。
- 主循环 recv 事件，过滤 `payload.tool == "expert"`，pending 空即退出。

结果类型 `TrellisDone` 含 `subagent_id` / `ok` / `summary` / `status`（由 summary + ok 合成 Completed/Failed；超时路径仍走 `SubAgentManager` 自身的 Timeout）。配套 `trellis_wait_any` 与 `is_terminal`、`summarize_status`、`take_sorted`、`try_handle_end_env`、`extract_matching` 等内部 helper。

**本节引用来源**
- [core/src/agent/trellis.rs:1-15](file://core/src/agent/trellis.rs#L1-L15)
- [core/src/agent/trellis.rs:40-175](file://core/src/agent/trellis.rs#L40-L175)
- [core/src/agent/trellis.rs:176-260](file://core/src/agent/trellis.rs#L176-L260)

### `cluster.rs` / `cluster_specs`：集群模式

集群模式的规格生成函数为 `cluster_specs(text)`，其触发逻辑位于 `strategy_for_text` 中：检测到批量 / 枚举型 fan-out 任务时返回 `AgentMode::Cluster`，理由文案为「检测到批量 / 枚举型 fan-out 任务，采用集群并行分发」。

需要说明的是：在本快照中，集群分支的具体 Worker 分配与状态同步实现集中在 `team` 层与 `team/dag.rs`、`team/executor.rs`、`team/routing.rs`、`team/budget.rs`、`team/isolation.rs`、`team/budget.rs` 等子模块；`orchestration` 层主要负责**判定该走集群分支并传入 FanOut DAG**。因此 `dispatch_bloom` 中对 `AgentMode::Cluster | AgentMode::ExpertTeam` 的统一汇聚后交由 `build_team` 构建团队并进入 `run_p2p` 或 `run` 执行体。

**本节引用来源**
- [core/src/orchestration/mod.rs:4357-4391](file://core/src/orchestration/mod.rs#L4357-L4391)

### `swarm.rs` 的 DAG 蜂群模式

蜂群路径由 `dispatch_bloom_swarm` 驱动。它与 `dispatch_bloom_auto` 的区别在于 fan-out 规模更大，需要显式的 DAG 拓扑与阶段推进。

DAG 内核 `dag.rs` 定义了：
- `TaskNode`：id / role / goal / deps / priority / intent / complexity。
- `DagKind`：`Build`（调研 → 规划 → 编码实现 → 测试验证，4 节点）、`Draft`（规划 → 编码实现 → 测试验证）、`Document`（规划 → 文档 → 测试验证）、`Reflect`（调研 → 规划 → 编码实现 → 反思自检 s2_5 → 测试验证）、`FanOut { fanout }`（编码实现按枚举条目或分片数拆为 N 个并行子节点）。
- `decompose(goal, kind)`：确定性模板分解，不调 LLM，结果稳定。
- `topo_layers(nodes)`：Kahn 拓扑分层 + 稳定排序（priority 降序、id 升序）+ 环拍平兜底。
- `propagate_dependency_failures(nodes, failed)`：依赖失败传播。
- `reflect_pass(summaries)`：阶段性输出自检。
- `is_failed_stage_output(text)`：判定某一段阶段产出是否为失败占位（覆盖 `[子专家执行失败]`、`[子专家执行超时]`、`[子专家未完成]`、`[子专家无结果返回]`、`[成员 spawn 失败`、`[依赖环` 等标记，以及通用兜底 `[子任务…]/[子专家…]` 中含失败/无结果/超时的情况）。
- `run_dag(subagents, bus, nodes, context, role_system)`：逐层执行并等待每层完成，下游节点注入上游全部产出后执行；`aggregate(nodes, outputs)` 按层序拼接各子代理结论供 lead 综合。

`run_dag` 注释明确指出：自 C6 起 `dispatch_team_dag` 已改走与 `dispatch_team` 同源的统一依赖执行体 `build_team` + `Team::run_p2p`，本函数不再被调用，仅作为可一键回滚的参考实现保留。这解释了为何文档要求关注 `team::Team` 的执行流而非 `dag::run_dag`。

**本节引用来源**
- [core/src/orchestration/dag.rs:1-200](file://core/src/orchestration/dag.rs#L1-L200)
- [core/src/orchestration/dag.rs:201-480](file://core/src/orchestration/dag.rs#L201-L480)
- [core/src/orchestration/dag.rs:480-805](file://core/src/orchestration/dag.rs#L480-L805)

### 编排模式与意图选举、信任度模式的衔接位置

- 意图选举：`analyze` 先调用 `crate::intent::classifier::Classifier` 得到 `ClassifierIntent` 与 `Complexity`，再由 `strategy_for_text` 映射为 `AgentMode`。`needs_llm` 标识是否需要 LLM 消歧；`analyze` 本身不调 LLM。
- 信任度模式：`Orchestrator` 持有一个 `PlanGate` 用于 dispatch 前宪法前置裁决，以及 `CompletionGate` 用于产出后置核验（BlockReason / CompletionVerdict / RealShellRunner / ShellRunner）。`ORCHESTRATOR` 还注入 `persona_charter`（MasterCharter），P10/P15 在 dispatch 前形成硬分支，L/F 仅作提示段。
- 与 `AgentRuntime` 的关系：`lead: AgentRuntime` 作为编排器的 lead，承担会话上下文、消息收发与工具执行；`SubAgentManager` 作为子代理管理器负责 spawn 与生命周期管理。
- 与 `PlanGate` / `CompletionGate` 的关系：`plan_gate` 在 dispatch 前裁决；`completion_gate` 在 `finish_dispatch` 后裁决，并通过 `report_completion` 把 verdict 反馈给进度上报器。

```mermaid
sequenceDiagram
    participant Client as "调用方"
    participant Orchestrator as "Orchestrator"
    participant Classifier as "Classifier"
    participant Gate as "PlanGate"
    participant Team as "Team / SubAgentManager"
    participant Completion as "CompletionGate"
    participant Report as "ProgressReporter"

    Client->>Orchestrator: analyze(text)
    Orchestrator->>Classifier: classify(text)
    Classifier-->>Orchestrator: intent, complexity
    Orchestrator-->>Client: TaskAnalysis(strategy, subtasks)

    Client->>Orchestrator: dispatch(text)
    Orchestrator->>Gate: 前置裁决
    Gate-->>Orchestrator: decision
    Orchestrator->>Team: build_team(specs) + run/run_p2p
    Team-->>Orchestrator: OrchestrationOutcome
    Orchestrator->>Completion: 后置核验
    Completion-->>Orchestrator: CompletionVerdict
    Orchestrator->>Report: report_completion(ledReply, verdict)
```

**图表来源**
- [core/src/orchestration/mod.rs:1603-1640](file://core/src/orchestration/mod.rs#L1603-L1640)
- [core/src/orchestration/mod.rs:2486-2600](file://core/src/orchestration/mod.rs#L2486-L2600)
- [core/src/orchestration/mod.rs:4820-4850](file://core/src/orchestration/mod.rs#L4820-L4850)
- [core/src/agent/team.rs:385-764](file://core/src/agent/team.rs#L385-L764)

## 架构总览

```mermaid
graph TB
    subgraph "编排入口"
        ORC["Orchestrator<br/>analyze / dispatch / finish_dispatch"]
        CFG["current_bloom_spec()<br/>BloomAnchoringSpec"]
    end
    subgraph "模式判定"
        AM["AgentMode<br/>Solo/DualLeader/ExpertTeam/Cluster/Pipeline"]
        STR["strategy_for_text<br/>复杂度 + 意图 → 模式"]
    end
    subgraph "执行层"
        TEAM["Team / TeamMember / Mailbox"]
        SUB["SubAgentManager<br/>spawn_with_spec / get_result / wait_all"]
        DAG["dag.rs<br/>TaskNode / decompose / topo_layers"]
        TR["trellis_wait_all"]
    end
    subgraph "治理与观察"
        PG["PlanGate"]
        CG["CompletionGate"]
        EV["EventBus"]
        PR["ProgressReporter"]
    end
    ORC --> CFG
    ORC --> AM
    ORC --> PG
    ORC --> CG
    ORC --> TEAM
    TEAM --> SUB
    ORC --> DAG
    DAG --> SUB
    SUB --> TR
    ORC --> EV
    ORC --> PR
```

**图表来源**
- [core/src/orchestration/mod.rs:684-700](file://core/src/orchestration/mod.rs#L684-L700)
- [core/src/agent/team.rs:1-25](file://core/src/agent/team.rs#L1-L25)
- [core/src/orchestration/dag.rs:1-20](file://core/src/orchestration/dag.rs#L1-L20)
- [core/src/agent/trellis.rs:40-60](file://core/src/agent/trellis.rs#L40-L60)

## 详细组件分析

### 模式触发条件对照表

| 编排模式 | 触发条件（指令特征） | 并发需求 | 权限要求 | 说明 |
| --- | --- | --- | --- | --- |
| `Solo` | 简单意图、低复杂度；`AgentMode::derive` 从 MinimalAsk/StandardAsk/ExtremeAsk/MinimalPlan/StandardPlan 映射 | 单 Agent，无子代理 | 仅需 lead 基本工具 | 默认路径，`analyze` 即可预测 |
| `DualLeader`（MAX） | 「规划/执行」或「设计/评审」双侧张力；`MinimalDoIt` | 两阶段顺序，规划者先行 | 需工具回路与规划模型 | `dispatch_bloom` 中强制改写为 DualLeader |
| `ExpertTeam` | 检测到 n 个专精角色需求；`StandardDoIt` | 团队成员并行 | 需多角色系统人设 | 走 `build_team` + `Team::run(run_p2p)` |
| `Cluster` | 批量 / 枚举型 fan-out；`ExtremeDoIt` | fan-out 多 Worker 并行 | 需 FanOut DAG 与并发限制 | `DEFAULT_FANOUT = 6` 受 `max_concurrent` 约束 |
| `Pipeline` | 复合交付物；`contract` 非空 | 流水线串行阶段 | 需交付契约与 `target_path` | 仅 `Pipeline` 时 `analysis.contract` 有值 |

**本节引用来源**
- [core/src/domain/mod.rs:25-97](file://core/src/domain/mod.rs#L25-L97)
- [core/src/orchestration/mod.rs:96-115](file://core/src/orchestration/mod.rs#L96-L115)
- [core/src/orchestration/mod.rs:2526-2538](file://core/src/orchestration/mod.rs#L2526-L2538)
- [core/src/orchestration/mod.rs:4357-4391](file://core/src/orchestration/mod.rs#L4357-L4391)

### `TeamMember` → `SubAgent` → `Task` 数据流转图

```mermaid
flowchart TD
    A["TeamMember<br/>(role/system_prompt/task/intent/complexity/deps)"] --> B["Team::run_p2p<br/>扫描 ready 成员"]
    B --> C["SubAgentManager::spawn_with_spec"]
    C --> D["SubAgent<br/>真实执行含角色人设+模型路由+工具链"]
    D --> E{"执行结果"}
    E -->|Completed| F["get_result(id)<br/>取出产出文本"]
    E -->|Failed| G["get_status(id) → Failed/TimedOut<br/>写入失败占位标记"]
    E -->|Pending/Running| H["[子专家未完成]<br/>[子专家无结果返回]"]
    F --> I["Mailbox.broadcast<br/>向依赖者广播"]
    G --> I
    H --> I
    I --> J["TeamOutcome.member_results<br/>按角色保存结论"]
    J --> K["TeamOutcome.aggregated<br/>[角色] 结论 拼接"]
    K --> L["Orchestrator.finish_dispatch<br/>CompletionGate 核验"]
    G --> M["is_failed_stage_output<br/>反射自检 go/no-go"]
    H --> M
```

**图表来源**
- [core/src/agent/team.rs:385-764](file://core/src/agent/team.rs#L385-L764)
- [core/src/orchestration/dag.rs:480-805](file://core/src/orchestration/dag.rs#L480-L805)

### 子代理卡死与依赖失败传播

`SubAgentManager` 的生命周期由 `spawn_with_spec` 创建、`get_status` / `get_result` 查询、`wait_all` / `trellis_wait_all` 回收。关键风险点：

1. **子代理卡死**：`trellis_wait_all` 依赖 `**.tool_result` 事件；若 `EventBus` 为 None 会退化到 `manager.wait_for`。`trellis.rs` 的注释指出旧 `wait_all` 存在 O(N) per completion 的隐性问题。超时由 `SubAgentManager` 自身的 Timeout 处理，`TreillisDone::status` 会反映 `TimedOut`。
2. **依赖失败传播**：`propagate_dependency_failures` 返回「自身失败或被任意上游失败波及」的节点集合，调度层据此跳过下游而不是继续执行，避免把占位文本当成结论继续放大。
3. **环依赖兜底**：`topo_layers` 在无入度 0 节点时把剩余节点强制拍平到当前层（不死锁兜底）；`Team::run_p2p` 中无 ready 时区分失败前置与真正环依赖，环节点记 `[依赖环：...]`。

**本节引用来源**
- [core/src/orchestration/dag.rs:400-480](file://core/src/orchestration/dag.rs#L400-L480)
- [core/src/agent/trellis.rs:40-175](file://core/src/agent/trellis.rs#L40-L175)
- [core/src/agent/team.rs:385-460](file://core/src/agent/team.rs#L385-L460)

### 完成门禁与拒绝路径

`OrchestrationOutcome::report_completion` 依据 `completion_verdict.allowed` 决定上报 `run_completed` 或 `run_failed`，并把 warnings 拼接为错误信息。`REFLECT_GATE_MARKER` 常量（`"[REFLECT_GATE]"`）用于区分「DAG 不可用」与「反思自检未通过」，避免降级冒充成功。`qa_pass` 与 `qa_failure_signature` 用于 Bloom 自主闭环的确定性 QA 判定与重复失败检测。

**本节引用来源**
- [core/src/orchestration/mod.rs:264-356](file://core/src/orchestration/mod.rs#L264-L356)
- [core/src/orchestration/mod.rs:113-115](file://core/src/orchestration/mod.rs#L113-L115)

## 依赖关系分析

```mermaid
graph LR
    ORCH["orchestration/mod.rs"] --> DM["domain/mod.rs<br/>AgentMode"]
    ORCH --> AGRT["agent/runtime::AgentRuntime"]
    ORCH --> SAM["agent/subagent::SubAgentManager"]
    ORCH --> TMS["agent/team::Team"]
    ORCH --> DG["orchestration/dag.rs"]
    ORCH --> PLG["governance::PlanGate"]
    ORCH --> CTG["governance::CompletionGate"]
    ORCH --> EVT["events::EventBus"]
    TMS --> SAM
    DG --> SAM
    SAM --> TRELLIS["agent/trellis.rs<br/>trellis_wait_all"]
```

**图表来源**
- [core/src/orchestration/mod.rs:38-52](file://core/src/orchestration/mod.rs#L38-L52)
- [core/src/agent/team.rs:1-25](file://core/src/agent/team.rs#L1-L25)
- [core/src/orchestration/dag.rs:1-20](file://core/src/orchestration/dag.rs#L1-L20)
- [core/src/agent/trellis.rs:1-15](file://core/src/agent/trellis.rs#L1-L15)

**本节引用来源**
- [core/src/orchestration/mod.rs:38-52](file://core/src/orchestration/mod.rs#L38-L52)
- [core/src/agent/team.rs:1-25](file://core/src/agent/team.rs#L1-L25)

## 性能考虑

- **并发闸门**：`Team::run_p2p` 先 `ensure_concurrency(self.members.len())`，避免大团队被默认 5 并发卡住；fan-out 默认 6 但受 `SubAgentConfig::max_concurrent` 约束。
- **MCP 装配**：`connect_configured_mcp_clients` 的注释指出旧写法在循环内 join 会导致 N×10s 串行阻塞，改为全部起线程后统一 join，总耗时约等于最慢那一台；`spawn_mcp_assembly` 在 `spawn_blocking` 上执行，避免占用异步运行时线程。
- **KV 缓存**：`Team::default` 默认注入 `SharedPrefixCache`（容量 16），`PrefetchDedup` 可选注入用于 W-9 预填充去重，`Session` 可选用于会话级去重。
- **wait 路径**：`trellis_wait_all` 取代了 `wait_all` 内部 O(N) 扫描，改为订阅 + HashSet，永不 sleep 也不遍历 HashMap。
- **事件体积**：`report_completion` 对 reply 与 summaries 做截断，防止事件过大拖垮 EventBus。
- **视觉通道**：`vision_from_config` 在 2026-11-25 修正为「有凭证就先试，失败再降级」，视觉模型的 `timeout_secs` 取 `crate::model::llm::default_timeout_secs()`，避免截图链路频繁假超时。

**本节引用来源**
- [core/src/agent/team.rs:385-400](file://core/src/agent/team.rs#L385-L400)
- [core/src/agent/team.rs:155-175](file://core/src/agent/team.rs#L155-L175)
- [core/src/orchestration/mod.rs:560-680](file://core/src/orchestration/mod.rs#L560-L680)
- [core/src/orchestration/mod.rs:264-300](file://core/src/orchestration/mod.rs#L264-L300)
- [core/src/agent/trellis.rs:40-175](file://core/src/agent/trellis.rs#L40-L175)

## 故障排查指南

### 子代理卡死

**现象**：编排长时间不结束，或前端卡片永久「运行中」。

**排查思路**：
1. 确认 `EventBus` 是否已注入：若为 None，`trellis_wait_all` 会退化为 `manager.wait_for`，此时应检查 `SubAgentManager` 是否注册了正确的 session / agent ID。
2. 检查 `SubAgentStatus` 终态：`is_terminal` 只接受 `Completed` / `Failed` / `TimedOut`；若处于 `Pending` / `Running`，说明 `tool_result` 事件未按约定发出。
3. 查看 `trellis_wait_all` 的历史回放路径：`bus.history_all()` 是否返回事件；若历史窗口太短可能漏掉竞态。
4. 参考 `Orchestrator.last_run_id` 注释：后台蜂群失败/超时时的兜底终态帧原本用 long_running 的 taskId 当 runId，与 run_started/成员帧不一致，导致前端 `findRun` 匹配不上——现在兜底帧复用同一个 id。

**相关代码片段路径**：`core/src/agent/trellis.rs` 的 `try_handle_end_env`、`is_terminal`、`summarize_status`。

**本节引用来源**
- [core/src/agent/trellis.rs:40-175](file://core/src/agent/trellis.rs#L40-L175)
- [core/src/orchestration/mod.rs:117-160](file://core/src/orchestration/mod.rs#L117-L160)

### DAG 循环依赖

**现象**：部分子代理始终不执行，日志中出现 `[依赖环：成员 {} 的前置未达成，无法调度]`。

**排查思路**：
1. 检查 `TeamMember::depends_on` 的声明是否正确形成有向无环图；`Team::run_p2p` 在 `ready` 为空时会分别给出「依赖失败」与「环依赖」两类报错，前者是前置确实失败了，后者是确属环。
2. 检查 `topo_layers` 的环兜底：当没有入度 0 节点时，剩余节点会被强制拍平到当前层，这可能导致异常节点混入执行。应优先修复声明而非依赖兜底。
3. 检查 `propagate_dependency_failures` 是否误伤下游：失败的节点会把全部下游纳入 `affected`，这是预期行为。
4. `run_dag` 的 fallback 注释提醒：该函数已不再被主流程调用，当前统一走 `build_team` + `Team::run_p2p`，排查应聚焦后者。

**相关代码片段路径**：`core/src/agent/team.rs` 的 `run_p2p` 中 no-ready 分支；`core/src/orchestration/dag.rs` 的 `propagate_dependency_failures`、`topo_layers`、`run_dag`。

**本节引用来源**
- [core/src/agent/team.rs:385-460](file://core/src/agent/team.rs#L385-L460)
- [core/src/orchestration/dag.rs:400-480](file://core/src/orchestration/dag.rs#L400-L480)

### 集群节点失联

**现象**：`AgentMode::Cluster` 路径下发后部分分片无结果，最终产出被判定为未完成。

**排查思路**：
1. `Strategy_for_text` 的 fan-out 触发取决于「批量 / 枚举型」特征；确认指令是否命中该分支，或 `strategy_for_text` 的结果是否符合预期。
2. `DEFAULT_FANOUT = 6` 只是起点，受 `SubAgentConfig::max_concurrent` 限制；若并发上限过低，大量子代理会在队列中排队，表现为卡顿。
3. `Team::run_p2p` 中失败节点的占位标记（`[子专家执行失败]` / `[子专家执行超时]` / `[子专家未完成]` / `[子专家无结果返回]` / `[成员 spawn 失败: ...]`）会进 `member_results` 并被 `is_failed_stage_output` 识别，进而影响反射自检的 `go` 判定。
4. 检查 MCP 装配是否失败导致工具缺失：`connect_configured_mcp_clients` 中 catalog 托管 server 配置有误会 skip，自定义 server 连接失败会 best-effort 跳过，均不阻断引擎启动。

**相关代码片段路径**：`core/src/orchestration/mod.rs` 的 `strategy_for_text`、`connect_configured_mcp_clients`、`spawn_mcp_assembly`。

**本节引用来源**
- [core/src/orchestration/mod.rs:96-115](file://core/src/orchestration/mod.rs#L96-L115)
- [core/src/orchestration/mod.rs:4357-4391](file://core/src/orchestration/mod.rs#L4357-L4391)
- [core/src/orchestration/mod.rs:560-680](file://core/src/orchestration/mod.rs#L560-L680)

### 常见诊断清单

| 症状 | 可能原因 | 定位位置 |
| --- | --- | --- |
| 永远不走 swarm 而停留在 Solo/DualLeader | `analyze` 的策略判定未达到阈值 | `strategy_for_text` |
| swarm 被绕过直接进入 auto | `dispatch_bloom` 中 `choice::BloomForm` 解析结果不是 FanOut | `dispatch_bloom` |
| 产物门禁过不了 | 产出为空、过短或含失败信号 | `qa_pass` / `report_completion` |
| 同一问题反复失败消耗预算 | `AutoLoopGuard.observe` 未触发（需连续两轮相同签名） | `AutoLoopGuard` |
| 反射门判错 | `is_failed_stage_output` 的标记集未与维护同步 | `is_failed_stage_output` |
| MCP 服务未生效 | catalog 托管配置失败或 lazy 未激活 | `connect_configured_mcp_clients` |
| 视觉能力被误判 | 模型名不在启发式词表 | `is_vision_model` / `vision_from_config` |

**本节引用来源**
- [core/src/orchestration/mod.rs:117-212](file://core/src/orchestration/mod.rs#L117-L212)
- [core/src/orchestration/mod.rs:2486-2600](file://core/src/orchestration/mod.rs#L2486-L2600)
- [core/src/orchestration/dag.rs:300-380](file://core/src/orchestration/dag.rs#L300-L380)

## 结论

编排子系统以 `Orchestrator::analyze` 为纯规则入口、以 `dispatch_*` 为执行出口，围绕 `AgentMode` 的五种形态实现了从零 UI 的用户决策到真实多 Agent 执行的完整闭环。`team.rs` 通过 `TeamMember` / `Mailbox` / `TeamOutcome` 提供了角色间 P2P 协作的原语，`dag.rs` 提供了确定性模板分解与拓扑分层，`trellis.rs` 解决了 `wait_all` 的隐性忙轮询问题。两层协同的关键在于：`team::Team` 的 `run_p2p` 是当前的统一依赖执行体，`dag::run_dag` 仅作为回滚参考；同时 `CompletionGate` / `PlanGate` 在两端把关，`AutoLoopGuard` / `Reflection` / `is_failed_stage_output` 提供失败可判定性。排查时应优先从事件订阅路径（`trellis_wait_all` 的历史回放与终态快照）、依赖失效传播（`propagate_dependency_failures`）与 MCP 装配失败三类入手。

[本节为总结性内容，不直接分析具体源文件]

## 附录

### 主要数据结构速览

| 类型 | 模块 | 职责 |
| --- | --- | --- |
| `SubtaskSpec` | orchestration/mod.rs | 子 Agent 规格（role/system_prompt/task/intent/complexity/deps） |
| `TaskAnalysis` | orchestration/mod.rs | 分析结果（intent/complexity/strategy/subtasks/contract/rationale） |
| `OrchestrationOutcome` | orchestration/mod.rs | 执行结果（strategy/lead_reply/summaries/verdict/elapsed） |
| `AgentMode` | domain/mod.rs | 五种编排形态 |
| `TeamMember` | agent/team.rs | 团队成员（含 deps） |
| `Mailbox` | agent/team.rs | 定向/广播/抽取/清空 |
| `TeamOutcome` | agent/team.rs | 成员结果与聚合上下文 |
| `TaskNode` | orchestration/dag.rs | DAG 节点 |
| `Reflection` | orchestration/dag.rs | 反射自检结果（go/failed_stages/notes） |
| `TrellisDone` | agent/trellis.rs | trellis wait 结果 |

**本节引用来源**
- [core/src/orchestration/mod.rs:213-356](file://core/src/orchestration/mod.rs#L213-L356)
- [core/src/domain/mod.rs:25-97](file://core/src/domain/mod.rs#L25-L97)
- [core/src/agent/team.rs:25-200](file://core/src/agent/team.rs#L25-L200)
- [core/src/orchestration/dag.rs:20-200](file://core/src/orchestration/dag.rs#L20-L200)
- [core/src/agent/trellis.rs:40-60](file://core/src/agent/trellis.rs#L40-L60)