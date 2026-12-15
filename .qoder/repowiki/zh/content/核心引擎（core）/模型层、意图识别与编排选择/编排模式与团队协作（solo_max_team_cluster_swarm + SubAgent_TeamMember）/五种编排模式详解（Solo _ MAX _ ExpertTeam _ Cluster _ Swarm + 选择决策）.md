# 五种编排模式详解（Solo / MAX / ExpertTeam / Cluster / Swarm + 选择决策）

<cite>
**本文档引用的文件**
- [mod.rs](file://core/src/orchestration/mod.rs)
- [choice.rs](file://core/src/orchestration/choice.rs)
- [dag.rs](file://core/src/orchestration/dag.rs)
</cite>

## 目录
1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 引言

`core/src/orchestration/` 模块是「自动编排调度器」的核心实现：它把用户的一句话输入自动拆成合适的编排形态，再交给 AgentRuntime、SubAgentManager、模型路由器、治理门禁、完成门禁等既有原语去执行。模块的公开文档强调三个关键设计约束：**零用户编排 UI**（前端不得让用户手动选形态）、**复用既有原语**（不重复造轮子）、以及 `Orchestrator::analyze` 为**纯规则分析**——不调用 LLM，可在离线或无 API Key 环境下运行，供前端只读展示“这条输入会被如何编排”。

本文聚焦该模块中的**形态自动决策与执行分支**，覆盖 Orchestrator 字段装配、TaskAnalysis 语义、SubtaskSpec 与依赖填充、Bloom 形态判定链（AutoLoop / Swarm / Deep）、SwarmGate 成本闸、以及 Solo、DualLeader（MAX）、ExpertTeam、Cluster、Swarm 五种模式的职责边界。最后给出触发条件对照表、常见问题排查思路与优化建议。

## 项目结构

`orchestration` 目录按职责拆分，形成一条从“输入 → 分析 → 形态选择 → 分派执行 → 结果聚合”的流水线：

| 文件 | 职责 |
| --- | --- |
| `mod.rs` | Orchestrator 主体：字段装配、`analyze` 纯规则分析、`dispatch` / `dispatch_bloom` 入口、各类子模式、`finish_dispatch`、成本闸与会话级取消句柄、蜂群切面与成员名生成 |
| `choice.rs` | Bloom 形态选择的单一事实源：`bloom_form` 三段判定顺序、`SwarmGate`、`swarm_gate_blocker`、`MIN_SWARM_ROLES` |
| `dag.rs` | 任务 DAG 内核：`TaskNode`、`DagKind`（Build/Draft/Document/Reflect/FanOut）、`decompose`、`topo_layers`、`run_dag`、`aggregate`、反思自检与失败传播 |
| `deliverable.rs` | 交付物契约检测（`DeliverableContract`） |
| `member_registry.rs` | 蜂群/专家成员登记 |
| `task_state.rs` | 任务状态建模 |
| `cancel.rs` | 本轮编排取消句柄 |

```mermaid
graph TB
    subgraph "编排入口"
        D["dispatch<br/>调度主入口"]
        B["dispatch_bloom<br/>双模型并行入口"]
    end

    subgraph "分析层"
        A["analyze<br/>纯规则 TaskAnalysis"]
        C["choice::bloom_form<br/>三段形态判定"]
    end

    subgraph "形态分发"
        G["cost gate / swarm_gate_blocker"]
        R["mode_route<br/>DeepParallel / OmniSpectrum"]
    end

    subgraph "执行层"
        AL["dispatch_bloom_auto<br/>AutoLoop 自主闭环"]
        SW["dispatch_bloom_swarm<br/>Swarm 蜂群"]
        DL["Complexity 深度路径<br/>Simple/Medium/Complex"]
        DA["dag::run_dag<br/>团队 DAG"]
    end

    subgraph "收尾"
        F["finish_dispatch<br/>汇总 OrchestrationOutcome"]
    end

    D --> B
    D --> A
    B --> A
    A --> C
    C --> G
    C --> R
    C --> AL
    C --> SW
    C --> DL
    DL --> DA
    AL --> F
    SW --> F
    DA --> F
```

**图表来源**
- [mod.rs:2480-2928](file://core/src/orchestration/mod.rs#L2480-L2928)
- [choice.rs:1-120](file://core/src/orchestration/choice.rs#L1-L120)
- [dag.rs:1-40](file://core/src/orchestration/dag.rs#L1-L40)

**节来源**
- [mod.rs:1-60](file://core/src/orchestration/mod.rs#L1-L60)
- [choice.rs:1-30](file://core/src/orchestration/choice.rs#L1-L30)

## 核心组件

### Orchestrator 字段装配

`Orchestrator` 持有一整套可组合设施，字段命名即其语义：

| 字段 | 类型 / 含义 | 作用 |
| --- | --- | --- |
| `lead` | `AgentRuntime` | Lead 代理运行时，负责首轮工具回路与结果回收 |
| `subagents` | `SubAgentManager` | SubAgent 生命周期管理与并发调度 |
| `classifier` | `Classifier` | 意图分类器，输出 `ClassificationResult`（intent、confidence、needs_llm） |
| `model_router` | `Arc<ModelRouter>` | 意图/复杂度路由（保留引用以对齐设计约束） |
| `tool_registry` | `Arc<ToolRegistry>` | 本地 + MCP 工具注册表 |
| `plan_gate` | `PlanGate` | 宪法前置裁决（治理门） |
| `completion_gate` | `CompletionGate` | 产出后验证，防幻觉与敷衍 |
| `completion_shell` | `Arc<dyn ShellRunner>` | 完成门禁用同步 shell 执行器 |
| `workspace` | `PathBuf` | 工作区根，用于完成门核验自报文件是否落盘 |
| `persona_charter` | `MasterCharter` | P10/P15 硬分支依据 |
| `research` | `Arc<ResearchCapability>` | KB + 注入 LLM 研究能力 |
| `vision` | `Arc<VisionCapability>` | 一等多模态视觉能力 |
| `automation` | `Arc<Mutex<AutomationManager>>` | cron / 长任务调度 |
| `events` | `Option<Arc<EventBus>>` | 事件总线 |
| `session` | `Option<String>` | 会话键 |
| `last_run_id` | `Mutex<Option<String>>` | 最近一次编排 runId，兜底帧复用 |
| `run_notice` | `Mutex<Option<ModeNotice>>` | 首帧派发决策提示（成本闸拦截/全谱档成本披露） |
| `cancel_guard` | `Mutex<Option<CancelGuard>>` | 本轮取消句柄 |
| `team_gate` | `RolloutGate` | 团队/蜂群/集群的门控开关，由 `MARGUERITE_TEAM_KERNEL` 环境灰度 |
| `run_reporter` | `Mutex<Option<ProgressReporter>>` | 整单产物复核上报器 |
| `force_solo` | `bool` | 强制单干降级 |
| `solo_with_tools` | `bool` | Solo 仍带工具 |
| `anchoring_spec` | `Option<BloomAnchoringSpec>` | 锚定规格显式覆盖 |
| `anchor` | `Option<AnchorState>` | 会话级锚定状态 |

此外还有 `is_active` 判据：未被 `set_force_solo` 降级且运行模式属于多智能体档位时才进入多 Agent 路径；`team_gate.is_active(&session)` 则控制可靠性开关分支。

**节来源**
- [mod.rs:310-410](file://core/src/orchestration/mod.rs#L310-L410)
- [mod.rs:1060-1090](file://core/src/orchestration/mod.rs#L1060-L1090)
- [mod.rs:1140-1200](file://core/src/orchestration/mod.rs#L1140-L1200)

### analyze 与 OrchestrationOutcome 调用链路

`analyze` 只做纯规则计算：`classifier.classify` → `map_router_complexity` → `deliverable::detect` → `self.plan(...)`，返回 `TaskAnalysis`。**它不调 LLM**。

`dispatch` 的完整调用链（含 Bloom 分流）：

```mermaid
sequenceDiagram
    participant Client as "调用方"
    participant O as "Orchestrator.dispatch"
    participant C as "classifier.classify"
    participant P as "plan / plan_gate / completion_gate"
    participant BR as "bridge_request_from_analysis"
    participant RM as "run_bloom_swarm / run_team_dag"
    participant FD as "finish_dispatch"

    Client->>O: dispatch(text)
    O->>O: activate_mcp_for_turn(session)
    O->>O: charter_intervention_outcome ?
    O->>O: try_team_kernel(text, session) ?
    O->>C: classify(text)
    C-->>O: ClassificationResult
    O->>P: plan(...) → TaskAnalysis
    O->>FD: finish_dispatch(analysis, strategy, lead_reply, summaries, verdicts)
    FD-->>Client: OrchestrationOutcome
    Note over O,RM: bloom_form 在三段判定后，走 dispatch_bloom_swarm 或 DAG 路径
```

`OrchestrationOutcome` 字段即为各条数据汇聚点：

| 字段 | 含义 |
| --- | --- |
| `strategy` | 实际采用的编排形态 |
| `lead_reply` | Lead 综合后的最终答复 |
| `subagent_summaries` | 各子 Agent 结论（按形态收集） |
| `analysis` | 本次决策的 `TaskAnalysis` |
| `completion_verdict` | 完成门禁裁决（反幻觉/非空/时间压力/敷衍检测） |
| `reflect_verdict` | 反思门禁裁决，仅 Reflect 形态有值 |
| `llm_call_count` | 累计 LLM 调用次数（遥测） |
| `total_elapsed_ms` | 累计耗时（毫秒） |

**节来源**
- [mod.rs:1603-1625](file://core/src/orchestration/mod.rs#L1603-L1625)
- [mod.rs:220-290](file://core/src/orchestration/mod.rs#L220-L290)
- [mod.rs:1626-1710](file://core/src/orchestration/mod.rs#L1626-L1710)

## 架构总览

```mermaid
flowchart TD
    Input["用户指令"] --> Classify["Classifier::classify<br/>intent / confidence / needs_llm"]
    Classify --> Analyze["Orchestrator::analyze<br/>TaskAnalysis（纯规则）"]
    Analyze --> Gate{"plan_gate 治理门"}
    Gate --> ModeRoute["gateway::mode_route::mode_route<br/>DeepParallel / OmniSpectrum"]
    ModeRoute --> Goal{"is_bloom_goal_task ?"}
    Goal -->|是| AutoLoop["bloom_form = AutoLoop"]
    Goal -->|否| RouteCheck{"route == OmniSpectrum ?"}
    RouteCheck -->|是| Open["swarm_open = true"]
    RouteCheck -->|否| CheckCost{"swarm_gate_blocker<br/>roles_below_threshold / cost_above_cap"}
    CheckCost -->|放行| Open
    CheckCost -->|拦截| Deep["bloom_form = Deep"]
    Open --> FormCheck{"analyzed == Cluster 或 ExpertTeam ?"}
    FormCheck -->|是| Swarm["bloom_form = Swarm"]
    FormCheck -->|否| Deep
    AutoLoop --> DispatchAuto["dispatch_bloom_auto"]
    Swarm --> DispatchSwarm["dispatch_bloom_swarm"]
    Deep --> ComplexityRoute["按 complexity 路由"]
    ComplexityRoute --> ToolLoop["Simple: run_tool_loop_or_bloom"]
    ComplexityRoute --> DualModel["Medium: run_dual_model_tools"]
    ComplexityRoute --> DagRoute["Complex: run_team_dag"]
    DagRoute --> Build["DagKind::Build"]
    DagRoute --> Draft["DagKind::Draft"]
    DagRoute --> Document["DagKind::Document"]
    DagRoute --> Reflect["DagKind::Reflect"]
    DagRoute --> FanOut["DagKind::FanOut"]
    ToolLoop --> Finish["finish_dispatch"]
    DualModel --> Finish
    Build --> Finish
    Draft --> Finish
    Document --> Finish
    Reflect --> Finish
    FanOut --> Finish
    DispatchAuto --> Finish
    DispatchSwarm --> Finish
```

**图表来源**
- [mod.rs:2480-2928](file://core/src/orchestration/mod.rs#L2480-L2928)
- [choice.rs:100-140](file://core/src/orchestration/choice.rs#L100-L140)
- [dag.rs:90-260](file://core/src/orchestration/dag.rs#L90-L260)

## 详细组件分析

### 1. TaskAnalysis 的纯规则语义

`TaskAnalysis` 是编排决策的**只读依据**，其字段定义如下：

| 字段 | 类型 | 语义 |
| --- | --- | --- |
| `intent` | `ClassifierIntent` | 本地分类器识别的意图 |
| `complexity` | `Complexity` | 评估出的复杂度 |
| `needs_llm` | `bool` | 是否需要 LLM 消歧 |
| `strategy` | `AgentMode` | 自动选定的编排形态 |
| `subtasks` | `Vec<SubtaskSpec>` | 分解出的子任务（Solo 为空） |
| `contract` | `Option<DeliverableContract>` | 复合任务的交付物契约（仅 Pipeline 时有值） |
| `rationale` | `String` | 决策理由，用于可观测性与前端只读展示 |

关键点：**`analyze` 不调 LLM**，因此可以在离线/无 API Key 下运行。`contract` 的存在使得下游 `router_decision` 可以把结构化 `subtasks`（含 id/kind/target_path）和完成门禁核验契约声明的 `target_path` 投向前端。

**节来源**
- [mod.rs:205-245](file://core/src/orchestration/mod.rs#L205-L245)
- [mod.rs:1603-1625](file://core/src/orchestration/mod.rs#L1603-L1625)

### 2. SubtaskSpec 与 assign_dependencies

`SubtaskSpec` 描述一个子 Agent 的规格：

| 字段 | 说明 |
| --- | --- |
| `role` | 人类可读角色名；同时是 `Team` 的成员键，必须唯一 |
| `system_prompt` | 该子 Agent 的系统人设提示 |
| `task` | 具体子任务描述 |
| `intent` | 模型路由意图 |
| `complexity` | 模型路由复杂度 |
| `deps` | 依赖的其它 subtask 的 role 名（由 `assign_dependencies` 离线确定性填充） |

`assign_dependencies` 是**离线确定性**的角色间依赖检测：先克隆所有 role 名以避免可变借用冲突，再用 `prereq_keywords` 对每个 role 查找前置关键词，命中其他 subtask 的 role 即视为前置依赖；若前置角色不存在则 deps 为空（**安全降级为并行**）。关键词规则图天然无环，叠加 `run_p2p` 的环硬化构成双重保险。

```mermaid
flowchart LR
    S["SubtaskSpec 集合"] --> Clone["克隆角色名集合"]
    Clone --> Loop["逐个遍历 role"]
    Loop --> KW["prereq_keywords(role)"]
    KW --> Match{"其他 role 包含前置关键词？"}
    Match -->|是| AddDeps["加入 deps"]
    Match -->|否| KeepEmpty["保持空依赖"]
    AddDeps --> Dedup["dedup 去重"]
    KeepEmpty --> Done(["输出带 deps 的 SubtaskSpec"])
    Dedup --> Done
```

**图表来源**
- [mod.rs:4513-4560](file://core/src/orchestration/mod.rs#L4513-L4560)

`expand_swarm_specs` 与 `expand_roster_specs` 则负责将角色模板按蜂群切面扩槽，并**清掉依赖**，因为“并行规模要求同时起跑”，避免被自动检测串成流水线。

**节来源**
- [mod.rs:193-213](file://core/src/orchestration/mod.rs#L193-L213)
- [mod.rs:4513-4560](file://core/src/orchestration/mod.rs#L4513-L4560)
- [mod.rs:4810-5200](file://core/src/orchestration/mod.rs#L4810-L5200)

### 3. choice.rs：bloom_form 三段判定与 SwarmGate

`choice.rs` 是形态选择的**单一事实源**，注释明确记录历史缺陷：判定顺序曾写在 `dispatch_bloom` 注释里、分写成两个独立 if，导致“蜂群永远不可达”的死分支——`analysis.strategy` 被改写成 `DualLeader` 后，`match Cluster | ExpertTeam` 永不命中。本模块把**顺序本身变成可执行、可断言的代码**。

#### 三段判定顺序（负载判定顺序，不是笔误）

1. **目标型任务**（`goal_task`，关键词见 `Orchestrator::is_bloom_goal_task`）→ `BloomForm::AutoLoop`：执行 → QA → 自动修复。
2. **分析形态为 `AgentMode::Cluster` / `AgentMode::ExpertTeam`，且成本闸放行** → `BloomForm::Swarm`：FlashSwarm 扇出分片 + ProExpert 专家团队，双领队并行。
3. **其余** → `BloomForm::Deep`：Captain + Copilot 双模型并行，后续按 complexity 路由。

为什么 auto 在 swarm 之前：“实现登录并写测试”这类聚焦实现任务同时命中目标动词与 ExpertTeam，两者本就冲突；若让扇出先命中，聚焦实现会被改道去多成员扇出，更贵更难收敛。故取“强目标信号优先”，扇出只在非目标型任务上生效。

```mermaid
flowchart TD
    Start(["bloom_form(goal_task, analyzed, route, gate)"]) --> IfGoal{"goal_task ?"}
    IfGoal -->|是| AutoLoop["返回 BloomForm.AutoLoop"]
    IfGoal -->|否| RouteCheck{"route == OmniSpectrum ?"}
    RouteCheck -->|是| Open["swarm_open = true"]
    RouteCheck -->|否| Block{"swarm_gate_blocker(gate) 返回 None ?"}
    Block -->|是| Open
    Block -->|否| Closed["swarm_open = false"]
    Open --> FormMatch{"analyzed == Cluster 或 ExpertTeam ?"}
    Closed --> FormMatch
    FormMatch -->|是| Swarm["返回 BloomForm.Swarm"]
    FormMatch -->|否| Deep["返回 BloomForm.Deep"]
```

**图表来源**
- [choice.rs:100-140](file://core/src/orchestration/choice.rs#L100-L140)

#### SwarmGate 与 swarm_gate_blocker

`SwarmGate` 由**既有设施**求得，本模块不新造阈值/预算体系：

| 字段 | 含义 |
| --- | --- |
| `roles` | `detect_roles` 命中的专精角色数 |
| `estimated_members` | 估算成员数（分片 + 子专家，均按既有上限截断） |
| `budget_remaining` | 既有会话预算剩余比例（`usage::tightest_budget_snapshot().remaining_ratio`；`None` 表示未配预算 → 不熔断） |

`swarm_gate_blocker` 返回 `Option<&'static str>`：`None` 放行；`Some(code)` 拦截并用理由码播报，杜绝静默降级。理由码：

| 理由码 | 触发条件 |
| --- | --- |
| `"roles_below_threshold"` | 角色数不足 `MIN_SWARM_ROLES` |
| `"cost_above_cap"` | 既有会话预算已非 `Healthy`（复用 `BudgetState` 的 0.20/0.08 阈值） |

`MIN_SWARM_ROLES = 2` 是与 `plan()` 里“角色数 ≥ 2 才判 `ExpertTeam`”使用的**同一个阈值**，否则会出现“决策层刚判成专家团队、成本闸却说角色不够”的自相矛盾。蜂群在 Bloom 下的可达性 = **形态 + 成本闸**；`OmniSpectrum` 把形态抬到顶，蜂群在其中始终可达。

```mermaid
flowchart TD
    GStart(["swarm_gate_blocker(SwarmGate)"]) --> RoleCheck{"gate.roles < MIN_SWARM_ROLES ?"}
    RoleCheck -->|是| ReturnRole["返回 Some('roles_below_threshold')"]
    RoleCheck -->|否| BudgetCheck{"budget_remaining 非 Healthy ?"}
    BudgetCheck -->|是| ReturnCost["返回 Some('cost_above_cap')"]
    BudgetCheck -->|否| Pass["返回 None（放行）"]
```

**图表来源**
- [choice.rs:30-90](file://core/src/orchestration/choice.rs#L30-L90)

`bloom_form` 中还有一个重要契约：**Bloom 是默认档，形态下界抬升之后扇出任务会自动进入蜂群，必须有人替用户把住成本**；而 `OmniSpectrum`（OmniTranscend）是用户显式选择的“全谱”档，蜂群是它自述的能力，成本由这次显式选择承担，故保持无条件可达。这也是 `ModeRoute` 对蜂群可达性的直接影响。

**节来源**
- [choice.rs:1-140](file://core/src/orchestration/choice.rs#L1-L140)
- [mod.rs:3080-3110](file://core/src/orchestration/mod.rs#L3080-L3110)

### 4. 五种模式的职责边界与适用场景

下表按**指令复杂度 × 并发需求 × 权限要求 × 是否触达子代理**四个维度对比五类模式，并标注对应代码位置。

| 模式 | 典型复杂度 | 并发需求 | 权限要求 | 是否触达子代理 | 适合场景 | 主要调用点 |
| --- | --- | --- | --- | --- | --- | --- |
| **Solo** | Simple | 低 | 白名单内工具 | 否（仅 lead 工具回路） | 简单指令、搜索查询、一次性问答 | `run_tool_loop_or_bloom` / `run_bloom_text` |
| **MAX / DualLeader** | Medium | 中（Captain + Copilot 双模型 `tokio::join!`） | 中（需启用工具） | 否（文本/工具推理） | 需要审校补充中等任务 | `run_dual_model_tools`、`dispatch_bloom` 的 Medium 分支 |
| **ExpertTeam** | Complex | 高（角色专精子 Agent 集合） | 高（需成员 spawn） | 是（Team 原语） | 多角色协作任务 | `run_team_dag(DagKind::Build)`、蜂群失败回落 |
| **Cluster** | Complex | 高（集群节点发现与状态同步） | 高 | 是（Team 原语） | 大规模并行探索、多视角分析 | `run_bloom_swarm` 成功路径（标记为 Cluster） |
| **Swarm** | Complex | 最高（DAG 蜂群） | 最高（分片 + 子专家） | 是（Team 原语 + DAG） | 批量/枚举、需要 N 路并行分片的任务 | `dispatch_bloom_swarm`、`choice::BloomForm::Swarm` |

> 注意：`Pipeline`（交付流水线）在 bloom_form 中落入 `Deep`，注释明确说明“`Solo / DualLeader / Pipeline` 不扇出：交付流水线的契约 DAG 由共享执行体按 complexity 路由跑，不能被当成蜂群扇出”。

#### SwarmGate 的成本闸语义对模式可达性的影响

| 条件 | 行为 |
| --- | --- |
| 目标型任务 | 一律 AutoLoop，不走 Swarm |
| Cluster/ExpertTeam + swarm_open | Swarm |
| 其他形态 | Deep |
| route == OmniSpectrum | swarm_open 恒真，不阻断 |
| route != OmniSpectrum 且 roles < 2 | 退 DualLeader（理由码 `roles_below_threshold`） |
| route != OmniSpectrum 且预算非 Healthy | 退 DualLeader（理由码 `cost_above_cap`） |

**节来源**
- [mod.rs:2480-2928](file://core/src/orchestration/mod.rs#L2480-L2928)
- [mod.rs:3110-3180](file://core/src/orchestration/mod.rs#L3110-L3180)
- [choice.rs:100-140](file://core/src/orchestration/choice.rs#L100-L140)

### 5. Intent 分类器 Classifier::classify 的输出如何进入决策链

`analyze` 的第一步就是 `self.classifier.classify(text)`，得到 `ClassificationResult`，其关键字段（intent、confidence、needs_llm）随后参与：

- `intent` → `map_router_complexity` 推导 `complexity`；
- `needs_llm` → 写入 `TaskAnalysis.needs_llm`，供前端知道“本条输入是否需要 LLM 消歧”；
- `intent` → 决定 `planner` 侧的 intent 路由（如 `IntentType::Code`、`Reasoning`、`Summarization`、`Chat`）；
- `confidence` 间接影响“是否需要更多校验/反思”，但**不参与形态选择**——形态选择只依赖 `analysis.strategy`（`AgentMode`）与 `Route`。

`ClassificationResult` 不会直接出现在 `OrchestrationOutcome` 里；真正沉淀到调用方的是 `analysis.intent` 与 `analysis.needs_llm`，以及 `analysis.strategy` / `analysis.rationale`。

```mermaid
flowchart LR
    Text["用户文本"] --> Classify["Classifier::classify"]
    Classify --> CR["ClassificationResult<br/>intent / confidence / needs_llm"]
    CR --> Complexity["map_router_complexity"]
    CR --> Strategy["plan(text, intent, contract)"]
    Complexity --> TA["TaskAnalysis.complexity"]
    Strategy --> TAStrategy["TaskAnalysis.strategy"]
    CR --> TANeedsLLM["TaskAnalysis.needs_llm"]
    TA --> OR["OrchestrationOutcome.analysis"]
    TAStrategy --> OR
    TANeedsLLM --> OR
```

**图表来源**
- [mod.rs:1603-1625](file://core/src/orchestration/mod.rs#L1603-L1625)

### 6. dag.rs：DAG 分解、分层拓扑与执行

`dag.rs` 提供“复杂任务自己拆、自己干”的原语，对齐三层结构但**全部真实执行**：

| 组件 | 职责 |
| --- | --- |
| `TaskNode` | 节点：id、role、goal、deps、priority、intent、complexity |
| `DagKind` | 形态：Build / Draft / Document / Reflect / FanOut |
| `decompose` | 按形态生成带依赖的任务 DAG（不调 LLM） |
| `topo_layers` | Kahn 分层：同批可并行 |
| `run_dag` | 逐层执行，下游注入上游全部产出 |
| `aggregate` | 按层序拼接各子代理结论供 lead 综合 |
| `reflect_pass` | 对各阶段产出做反思自检 |
| `propagate_dependency_failures` | 依赖失败传播 |

`DagKind` 的五类模板：

| 形态 | 节点序列 | 特点 |
| --- | --- | --- |
| `Build` | 调研(t1) → 架构设计(t2) → 编码实现(t3) → 测试验证(t4) | 经典构建闭环，t3 依赖 t1+t2 |
| `Draft` | 架构设计(t1) → 编码实现(t2) → 测试验证(t3) | 快速产出，无调研 |
| `Document` | 架构设计(t1) → 文档(t2) → 测试验证(t3) | 起草角色为文档专家 |
| `Reflect` | 调研(t1) → 架构设计(t2) → 编码实现(t3) → 反思自检(t_reflect) → 测试验证(t4) | s2_5 反思检查 |
| `FanOut` | 调研(t1)、架构设计(t2) → 多编码实现(t3_*) → 测试验证(t4) | 支持“上千 subagent” |

`determine_dag_kind` 的路径（位于 `dispatch_bloom` 的 Complex 分支）：

```mermaid
flowchart TD
    Start(["Complexity::Complex 分支"]) --> Fanout{"fanout_signal(text) ?"}
    Fanout -->|是| FO["DagKind::FanOut{ fanout: DEFAULT_FANOUT }"]
    Fanout -->|否| Reflect{"reflect_signal(text) ?"}
    Reflect -->|是| RF["DagKind::Reflect"]
    Reflect -->|否| BD["DagKind::Build"]
    FO --> RunDag["run_team_dag(kind)"]
    RF --> RunDag
    BD --> RunDag
```

**图表来源**
- [mod.rs:2740-2800](file://core/src/orchestration/mod.rs#L2740-L2800)
- [dag.rs:90-260](file://core/src/orchestration/dag.rs#L90-L260)

#### FanOut 分片细节

`DagKind::FanOut` 的实现中，编码实现节点优先使用目标里的枚举条目（`extract_enumerated(goal)`），否则按 `fanout` 分片生成“第 i/n 部分”；上游调研与架构设计先行并行，最后统一测试验证。这保证了“多文件/多模块并行”的真实并行执行。

#### 分层与失败传播

`topo_layers` 每层先找 ready 节点（所有依赖已完成或无依赖），若无 ready 则把剩余节点**强制拍平到当前层**作为环兜底，随后按 `priority` 降序、`id` 升序稳定排序，保证离线可测与结果稳定。`propagate_dependency_failures` 循环直到集合不再增长，返回自身失败或被任意上游失败波及的节点集合——这是必须的，因为执行器把“无结果 / spawn 失败”写成占位文本放进 outputs，下游若不跳过就会被继续 spawn 并把占位当上游产出注入。

#### 反思门禁 REFLECT_GATE_MARKER

`REFLECT_GATE_MARKER = "[REFLECT_GATE]"` 用于区分“DAG 不可用”与“反思自检未通过”，避免降级冒充成功。在 `dispatch_bloom` 的 Complex 分支中，若错误以该前缀开头则**如实上抛，不可降级冒充成功**。

**节来源**
- [dag.rs:1-40](file://core/src/orchestration/dag.rs#L1-L40)
- [dag.rs:90-260](file://core/src/orchestration/dag.rs#L90-L260)
- [dag.rs:401-480](file://core/src/orchestration/dag.rs#L401-L480)
- [mod.rs:45-60](file://core/src/orchestration/mod.rs#L45-L60)

### 7. begin_orchestration / dispatch / dispatch_bloom / finish_dispatch 的返回值

`begin_orchestration` 在本轮编排开始时创建进度上报器，并把 runId 与 run_notice 挂到首帧上——注释解释了为什么必须这么设计：后台蜂群失败/超时时的兜底终态帧原本用 long_running 的 taskId 当 runId，与 run_started/成员的 `orch-*` 不一致，导致前端 `findRun` 永远匹配不上，卡片永久“运行中”。`run_notice` 则承载“为什么开 2 个不是 5 个”的成本闸拦截说明。

`dispatch_bloom` 内部保留了 `analysis.strategy` 的副本（`analyzed_strategy` / `analyzed_rationale`），然后才把 `analysis.strategy` 统一改写为 `AgentMode::DualLeader` 作为叙述口径。这一顺序正是为了解决历史缺陷：**如果分派依据改用改写后的值，`Cluster | ExpertTeam` 分支就永不到**。

`finish_dispatch` 是 15 个调用点共同调用的收口方法，负责把 lead_reply、subagent_summaries、analysis、completion_verdict、reflect_verdict 汇总为 `OrchestrationOutcome`，并通过 `report_completion` 上报。

```mermaid
stateDiagram-v2
    [*] --> Planning
    Planning --> GateEvaluate : evaluate_dispatch
    GateEvaluate --> GateDecision : plan_gate
    GateDecision --> ModeDispatch : mode_route
    ModeDispatch --> BloomChoice : bloom_form
    BloomChoice --> AutoLoop : goal_task
    BloomChoice --> Swarm : Cluster/ExpertTeam + 闸门放行
    BloomChoice --> Deep : 其余
    AutoLoop --> Finishing : finish_dispatch
    Swarm --> Finishing : finish_dispatch
    Deep --> Finishing : finish_dispatch
    Finishing --> [*] : OrchestrationOutcome
```

**图表来源**
- [mod.rs:2480-2928](file://core/src/orchestration/mod.rs#L2480-L2928)
- [mod.rs:2920-3000](file://core/src/orchestration/mod.rs#L2920-L3000)

**节来源**
- [mod.rs:3950-4020](file://core/src/orchestration/mod.rs#L3950-L4020)
- [mod.rs:3200-3400](file://core/src/orchestration/mod.rs#L3200-L3400)

## 依赖关系分析

编排模块内部的依赖呈单向流：`choice` 与 `dag` 是 `orchestration` 内的最小单元，`mod` 依赖二者以及外部 `classifier`、`router`、`governance`、`mcp`、`vision`、`research`、`automation`。

```mermaid
graph LR
    Choice["choice.rs"]
    Dag["dag.rs"]
    Deliverable["deliverable.rs"]
    Cancel["cancel.rs"]
    Mod["mod.rs"]
    Classifier["intent::classifier"]
    Router["model::router"]
    Governance["governance::PlanGate / CompletionGate"]
    Events["events::EventBus"]
    Team["agent::team::Team"]
    SubAgent["agent::subagent::SubAgentManager"]
    ModeRoute["gateway::mode_route::mode_route"]

    Mod --> Choice
    Mod --> Dag
    Mod --> Deliverable
    Mod --> Cancel
    Mod --> Classifier
    Mod --> Router
    Mod --> Governance
    Mod --> Events
    Mod --> Team
    Mod --> SubAgent
    Mod --> ModeRoute
```

**图表来源**
- [mod.rs:1-90](file://core/src/orchestration/mod.rs#L1-L90)

**节来源**
- [mod.rs:1-90](file://core/src/orchestration/mod.rs#L1-L90)

## 性能考量

- **离线可测性**：`decompose`、`topo_layers`、`assign_dependencies`、`reflect_pass` 均不调 LLM，保证单元测试可确定性执行与复现。
- **稳定性排序**：`topo_layers` 采用 `priority` 降序 + `id` 升序，消除集合迭代不确定性，使每次运行批次顺序一致。
- **环兜底**：无入度 0 节点时强制拍平剩余节点，避免死锁；`propagate_dependency_failures` 循环直到不动点。
- **成本闸在入口处切断**：`swarm_gate_blocker` 在 `bloom_form` 之前就决定蜂群可达性，避免构造大量成员后再被拒绝。
- **预算量具复用**：`swarm_gate` 使用 `usage::tightest_budget_snapshot().remaining_ratio` 取实测用量，而非会话态里恒为 0 的 used。
- **自动闭环守卫**：`AutoLoopGuard` 用 `qa_failure_signature` 指纹记录连续两轮相同失败即停，防止同一问题反复消耗修复预算。

[本节为通用指导，不直接分析具体源码片段]

## 故障排查指南

以下三条是文档编写目标中明确列出的高频疑难。

### 问题 1：蜂群因成本闸退双领队，但前端显示“扇出”

**现象**：用户观察到“看着像蜂群、实际没开”，前端却渲染了扇出效果。

**根因**：成本闸在 `bloom_form` 中被拦截后，`analysis.strategy` 已被改写为 `DualLeader`，形态分派落在 Deep 路径；但若不在 Deep 分支里补发“本次派发”首帧，前端没有 notice 提示，就会误以为扇出了。

**排查步骤**：
1. 查看 `swarm_gate` 的 `roles`、`estimated_members`、`budget_remaining` 三值，确认是否触发了 `"roles_below_threshold"` 或 `"cost_above_cap"`；
2. 确认 `dispatch_bloom` 的 Deep 分支是否命中 `matches!(analyzed_strategy, Cluster | ExpertTeam)` 分支，从而发出 `"> 蜂群成本闸未通过（{reason}）"` 思考消息；
3. 确认是否调用了 `set_run_notice(swarm_gate_notice(reason, &gate))` 并在 `deep_reporter = self.begin_orchestration("deep", text, None)` 之后 `commit_start(None)` —— 这正是为了避免“thinking 被关掉或折叠又变成什么都没看见”。

**节来源**
- [mod.rs:2600-2660](file://core/src/orchestration/mod.rs#L2600-L2660)
- [choice.rs:30-90](file://core/src/orchestration/choice.rs#L30-L90)

### 问题 2：analysis.strategy 被改写成 DualLeader 导致后续 match 永不命中

**现象**：蜂群形同虚设，Cluster/ExpertTeam 的分支永远进不去。

**根因**：`dispatch_bloom` 内部存在“先存副本，后改写”的顺序；如果代码误用改写后的 `analysis.strategy` 做形态判断，`Cluster | ExpertTeam` 自然永不匹配。

**排查步骤**：
1. 核对是否使用了 `analyzed_strategy` 副本而非 `analysis.strategy` 进行分派判断；
2. 确认 `bloom_form` 的第二个参数传入的是**分析结果 + 模式下界偏置之后的形态**，而不是被改写成叙述口径的 `DualLeader`；
3. 参考 `bloom_form` 的文档与用例，不要在此处再存一份第二份判定逻辑，否则两处迟早漂移。

**节来源**
- [mod.rs:2545-2570](file://core/src/orchestration/mod.rs#L2545-L2570)
- [choice.rs:100-140](file://core/src/orchestration/choice.rs#L100-L140)

### 问题 3：Solo 被误升级多 Agent 挂起

**现象**：简单指令被升级成多个 agent，长时间等待。

**根因**：`is_active` 判据未生效，或 `force_solo` / `solo_with_tools` 设置不当，导致走多 Agent 分支；也可能是 `team_gate` 未关闭但仍尝试组建团队。

**排查步骤**：
1. 确认 `set_force_solo(true)` 是否已生效（`is_active` 会返回 false）；
2. 确认 `team_gate.is_active(&session)` 的返回值与环境变量 `MARGUERITE_TEAM_KERNEL` 的取值；
3. 确认 `try_team_kernel` 是否返回了 Some，从而短路直走 `dispatch_core`。

**节来源**
- [mod.rs:1142-1165](file://core/src/orchestration/mod.rs#L1142-L1165)
- [mod.rs:1680-1710](file://core/src/orchestration/mod.rs#L1680-L1710)

### 其他相关排障点

- **反思门禁失败冒充成功**：`REFLECT_GATE_MARKER` 开头的错误必须如实上抛，不能降级；核查 `is_failed_stage_output` 的标记集合是否与执行器的失败标记保持同步。
- **失败产出放大**：`propagate_dependency_failures` 必须在 `run_dag` 的每一层前先算好 blocked，否则下游会把占位文本当上游产出继续注入。
- **Web 检索快路吞掉交付物**：`allows_web_search_fastpath` 在携带交付物义务（Pipeline / 计划子步骤）时返回 false，若这里放行，会导致“搜索…整理成 html 再成 ppt”这类任务沦为一次纯检索、产物永不落盘。
- **前端 findRun 一直运行中**：兜底终态帧必须复用 `begin_orchestration` 生成的 runId，而不是 long_running 的 taskId。

**节来源**
- [mod.rs:2660-2740](file://core/src/orchestration/mod.rs#L2660-L2740)
- [dag.rs:520-600](file://core/src/orchestration/dag.rs#L520-L600)
- [mod.rs:320-365](file://core/src/orchestration/mod.rs#L320-L365)

## 优化建议

### MARGUERITE_INTENT_CONFIDENCE_THRESHOLD

意图分类的置信度阈值应由环境变量注入而非硬编码，避免在不同部署环境中出现“阈值过高导致 Always needs_llm”或“阈值过低导致误分类”。当前 `Analyzer::analyze` 直接透传 `c.needs_llm`，建议在 `Classifier` 层集中管理该阈值，并提供一致性断言（现有 `bloom_form` 的用例已经体现了“阈值必须两侧钉死”的设计原则）。

### budget_policy 的轮数与超时解析

`budget_policy::resolve` 在 `record_working_ledger` 中被调用（`scale` 决定 `PassTier`，进而决定是否建账本）。建议：
- 把轮数上限与超时参数统一从配置解析，而不是散落各处；
- 对“两秒就说全部完成”的情况，确保 `turn_started` 与 `total_elapsed_ms` 一定来自真实计时点，避免 `duration: None` 让时间压力检查失效。

### MARGUERITE_TEAM_KERNEL 灰度

`Orchestrator.team_gate` 由 `crate::team::RolloutGate::from_env(crate::team::TEAM_KERNEL_ENV)` 初始化。建议：
- 灰度期间严格验证 `try_team_kernel` 返回值的分支行为；
- 关闭可靠性开关时务必清除上一回合可能残留的结算（`*slot = None`），避免下一回合误用旧证据；
- 灰度窗口内记录 `settlement_for_ledger` 快照，保证 working ledger 数据来源只有两处真实裁决（编队回合终态结算或完成门禁 verdict）。

**节来源**
- [mod.rs:1695-1710](file://core/src/orchestration/mod.rs#L1695-L1710)
- [mod.rs:1660-1680](file://core/src/orchestration/mod.rs#L1660-L1680)
- [mod.rs:1075-1085](file://core/src/orchestration/mod.rs#L1075-L1085)

## 结论

`core/src/orchestration/` 通过 **TaskAnalysis 纯规则分析 → bloom_form 三段判定 → 成本闸 + 模式路由 → 五类执行分支 → finish_dispatch 汇总** 的清晰流水线，实现了“零用户编排 UI”的设计约束。其中：

- `TaskAnalysis` 是唯一不变的分析事实，不调 LLM；
- `bloom_form` 把判定顺序写成可断言的代码，彻底修复“蜂群永远不可达”的历史缺陷；
- `SwarmGate` 与 `MIN_SWARM_ROLES = 2` 保证形态决策与成本闸的一致性；
- `DagKind` 的 Build / Draft / Document / Reflect / FanOut 五类模板配合 Kahn 分层拓扑排序，完成了“复杂任务自己拆、自己干”的目标；
- 三种排障切入点（成本闸前端显示偏差、strategy 改写导致分支失活、Solo 误升级）均已定位到具体代码位置。

理解这套机制，就能在不改动 LLM 的前提下，安全地调整意图阈值、预算策略与团队内核灰度，而不破坏编排契约。