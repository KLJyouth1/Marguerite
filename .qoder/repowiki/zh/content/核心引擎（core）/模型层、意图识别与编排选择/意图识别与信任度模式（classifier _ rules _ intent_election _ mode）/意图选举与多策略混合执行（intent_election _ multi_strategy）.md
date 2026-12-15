# 意图选举与多策略混合执行（intent_election / multi_strategy）

<cite>
**本文档引用的文件**
- [core/src/agent/intent_election.rs](file://core/src/agent/intent_election.rs)
- [core/src/agent/multi_strategy.rs](file://core/src/agent/multi_strategy.rs)
- [core/src/agent/mod.rs](file://core/src/agent/mod.rs)
- [core/src/gateway/chat.rs](file://core/src/gateway/chat.rs)
- [core/src/gateway/config.rs](file://core/src/gateway/config.rs)
- [core/src/orchestration/mod.rs](file://core/src/orchestration/mod.rs)
- [core/src/orchestration/choice.rs](file://core/src/orchestration/choice.rs)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障诊断指南](#故障诊断指南)
9. [结论](#结论)
10. [附录：端到端数据结构变更追踪](#附录：端到端数据结构变更追踪)

## 简介

本文聚焦 Marguerite 引擎中「意图选举」与「多策略混合执行」两条关键路径，对应两个 Rust 模块：

- **`intent_election.rs`**：把一句用户请求变成「能力需求画像 + 有排序的候选技能/工具 + 是否需要澄清」。它是**纯规则、零 LLM、零时钟**的决策器，打分公式固定为触发词重叠 × 0.4 + 历史成功率 × 0.4 + 成本/延迟 × 0.2。它不执行任何技能或工具，也不改写提示词；默认关闭，由环境变量 `MARGUERITE_FEATURE_INTENT_ELECTION=1` 或 `true` 开启，关闭时不产生任何事件、不改变任何行为。
- **`multi_strategy.rs`**：实现 TUMIX 式多策略并行求解——多个策略凭据各自携带系统提示、后端与目标模型标签，通过 `tokio::join_all` 并行执行，结果按内容去重聚合，并可经一个 selector 择优。它还提供角色→模型的 Fleet 路由解析与覆盖表。

此外，编排层 (`orchestration/choice.rs`) 决定单条指令被路由到 solo 还是 swarm/Bloom 形态，而 gateway 层 (`gateway/chat.rs`) 是 intent election 的调用入口。

## 项目结构

这两个模块位于 `core/src/agent/` 下，统一从 `core/src/agent/mod.rs` 重新导出。意图选举在 gateway 层消费，多策略在编排层与 harness 消费。

```mermaid
graph TB
    subgraph "网关层"
        GWChat["gateway/chat.rs<br/>用户消息入站"]
        GWConfig["gateway/config.rs<br/>角色路由配置"]
    end

    subgraph "Agent 模块"
        IE["intent_election.rs<br/>意图选举"]
        MS["multi_strategy.rs<br/>多策略混合执行"]
        AMOD["agent/mod.rs<br/>re-export 聚合"]
    end

    subgraph "编排层"
        ORCH["orchestration/mod.rs<br/>Orchestrator 分发"]
        CHOICE["orchestration/choice.rs<br/>BloomForm 选择"]
    end

    GWChat --> IE
    GWChat --> ORCH
    GWConfig --> MS
    ORCH --> CHOICE
    ORCH --> MS
    AMOD --> IE
    AMOD --> MS
```

**图表来源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)
- [core/src/orchestration/mod.rs:3400-3460](file://core/src/orchestration/mod.rs#L3400-L3460)
- [core/src/orchestration/choice.rs:1-300](file://core/src/orchestration/choice.rs#L1-L300)

**章节来源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)

## 核心组件

### intent_election.rs 的关键类型与接口

| 类型/函数 | 作用 |
| --- | --- |
| `CandidateKind` | 枚举 `skill` / `tool`，用于区分候选来源 |
| `SkillDescriptor` | 技能描述：名字、触发词、声明的工具，**只加载元数据不读正文** |
| `ToolDescriptor` | 工具描述：由工具名派生（名字本身、下划线/连字符分词、中文别名），去重稳定排序 |
| `CandidateMetrics` | 候选的历史成功率与相对成本/延迟；含 `NEUTRAL` 中性读数 |
| `ElectionMetrics` | 注入接口：`metrics_for(kind, name) -> CandidateMetrics`，实现方可以是台账/缓存/测试夹具 |
| `NeutralMetrics` | 中性实现：两项都返回常数，不读全局 |
| `Candidate` | 排序后的候选：name、kind、score、reasons |
| `ClarifyReason` | 三种不可扩展的澄清原因：`irreversible_action` / `ambiguous_targets` / `capability_unavailable` |
| `ElectionResult` | 选举结果：`need`、有序 `candidates`、可选 `needs_clarification` |
| `elect(request, skills, tools)` | **入口**：使用中性历史/成本读数，不读任何全局 |
| `elect_with_metrics(..., metrics)` | 可注入历史/成本读数的入口 |
| `feature_enabled()` / `enabled_from(raw)` | 功能开关解析（`MARGUERITE_FEATURE_INTENT_ELECTION`） |
| `tool_descriptor(name)` / `tool_descriptors(names)` | 由工具名派生描述符 |
| `election_event_payload(result)` / `event_if_enabled(enabled, result)` | 稳定载荷与按开关过滤的事件输出 |
| `capability_covered(need, haystack)` | 检查需求（图片/文件/Shell/网络/3D/音视频）是否可由当前技能+工具集合满足 |
| `trigger_overlap` / `score_candidate` | 触发词重叠计数与加权打分 |

打分公式（代码即契约）：`overlap * 0.4 + success * 0.4 + (1 - relative_cost) * 0.2`。历史成功率与成本/延迟必须由调用方注入，本模块不读全局台账。

**章节来源**
- [core/src/agent/intent_election.rs:1-200](file://core/src/agent/intent_election.rs#L1-L200)
- [core/src/agent/intent_election.rs:201-420](file://core/src/agent/intent_election.rs#L201-L420)

### multi_strategy.rs 的关键类型与接口

| 类型/函数 | 作用 |
| --- | --- |
| `Strategy<B>` | 单一求解策略：name、system、backend、model（fleet 路由标签） |
| `MultiStrategyStats` | 线程安全原子统计：`strategies_ran` / `unique_results` / `deduped` / `failed` |
| `MultiResult` | 一次并行运行结果：`aggregated`、`final_answer`、`stats` |
| `run_multi_strategy(prompt, strategies, selector)` | **核心入口**：并行执行所有策略，去重聚合，可选择优 |
| `dedupe(results)` | 首行完全一致视为重复的简单去重 |
| `strategy(name, system, backend)` / `strategy_with_model(name, system, backend, model)` | 便捷构造单个策略 |
| `ToolLoopBackend` | 把带工具的多轮执行包装为 `ChatBackend`，让每个策略真正调用工具 |
| `tool_strategy(name, ...)` / `tool_strategy_with_session(name, ..., session)` | 便捷构造带工具回路的策略 |
| `run_tool_loop_for_strategy(...)` | 单策略的 plan → act → observe 回路，最多 8 轮，收敛文本 |
| `FleetRouter` | 能力 → 目标的 fleet 路由表：`add` / `from_manifest` / `resolve` / `len` / `is_empty` |
| `resolve_role_model(role, default)` | 角色 → 模型偏好解析，覆盖表优先于内置表 |
| `set_role_model_overrides` / `clear_role_model_overrides` / `role_model_overrides` | W3 `agent.roles` 覆盖表的写入/清空/导出 |
| `builtin_role_route_table()` | 只读导出内置角色表，供前端 UI 消费 |

`run_multi_strategy` 的实现要点：先构造各策略的 `[System(策略角度), User(任务)]` 消息，再用 `futures_util::future::join_all` 真正并行驱动全部策略；保留成功产出，仅当**没有任何**策略成功时才返回首个错误；随后对内容去重并统计；若提供 selector 且唯一结果数大于 1，则调用 selector 择优，择优失败只降级拼接，不得抹掉已成功的候选。

`ToolLoopBackend::chat` 把传入的消息中的 System 内容作为策略视角的系统提示、User 内容作为任务，交给 `run_tool_loop_for_strategy` 执行最多 8 轮的 ToolCycle，最后以 `"tool-loop"` 模型名与空 tool_calls 返回。

**章节来源**
- [core/src/agent/multi_strategy.rs:1-200](file://core/src/agent/multi_strategy.rs#L1-L200)
- [core/src/agent/multi_strategy.rs:200-340](file://core/src/agent/multi_strategy.rs#L200-L340)
- [core/src/agent/multi_strategy.rs:582-660](file://core/src/agent/multi_strategy.rs#L582-L660)

## 架构总览

```mermaid
sequenceDiagram
    participant Client as "客户端/工作区"
    participant Gateway as "gateway/chat.rs"
    participant Election as "intent_election.rs"
    participant Orchestration as "orchestration/mod.rs"
    participant Choice as "orchestration/choice.rs"
    participant MultiStrat as "multi_strategy.rs"

    Client->>Gateway: chat.send(message, params)
    Gateway->>Gateway: 初始化能量预算并落盘会话
    Gateway->>Election: elect(message, skill_descriptors, tool_descriptors)
    Election-->>Gateway: ElectionResult(need, candidates, needs_clarification)
    Gateway->>Gateway: event_if_enabled(true, &election) 发布 status/election
    Gateway->>Gateway: router::classify 得到 route_decision
    Gateway->>Orchestration: dispatch_bloom(text) 或普通路径
    Orchestration->>Choice: bloom_form(goal_task, analyzed, route, gate)
    Choice-->>Orchestration: BloomForm(AutoLoop/Swarm/Deep)
    Orchestration->>Orchestration: 按需 run_multi_strategy_tools
    Orchestration->>MultiStrat: run_multi_strategy(prompt, strategies, selector)
    MultiStrat->>MultiStrat: join_all 并行执行各 Strategy.backend.chat
    MultiStrat->>MultiStrat: 去重聚合 + stats
    MultiStrat->>MultiStrat: 可选 selector 择优
    MultiStrat-->>Orchestration: MultiResult(aggregated, final_answer, stats)
    Orchestration-->>Client: 编排结果
```

**图表来源**
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)
- [core/src/orchestration/mod.rs:2486-2605](file://core/src/orchestration/mod.rs#L2486-L2605)
- [core/src/orchestration/choice.rs:88-120](file://core/src/orchestration/choice.rs#L88-L120)
- [core/src/agent/multi_strategy.rs:86-200](file://core/src/agent/multi_strategy.rs#L86-L200)

## 详细组件分析

### 意图选举决策流程

意图选举的决策发生在 gateway 侧，调用点位于 `gateway/chat.rs`，紧邻能量预算初始化和话题落盘之后，因此输入仍是用户原始消息（上下文引用与附件尚未拼入）。

#### 步骤一：能力画像与候选收集

- 读取已合并的技能列表 `merged_skills(ctx)`，转换为 `SkillDescriptor`（`intent` 字段映射为 `triggers`）。
- 对 `tool_schema::FIXED_FACE` 中所有工具调用 `tool_descriptors` 生成描述符。
- 调用 `elect(message, &skill_descriptors, &tool_descriptors)`，内部走 `election_with`：先对每个 skill 调 `score_candidate`，再对每个 tool 调 `score_candidate`，收集候选后按 score 降序、name 升序、kind 升序稳定排序。
- 用 `capability_haystack(skills, tools)` 构建关键词 haystack，再通过 `capability_covered(need, haystack)` 判断六个维度（图片、文件写入、Shell、网络、3D、音视频）是否都能被现有技能/工具覆盖。
- 最终计算 `needs_clarification`：**不可逆动作** 优先于 **歧义目标** 优先于 **能力不可用**。

#### 步骤二：三条终态分支及回退顺序

`needs_clarification` 的 `Some(ClarifyReason::...)` 表示需要打断用户，三种取值形成严格的优先级链：

| 优先级 | 条件 | `needs_clarification` | 含义 |
| --- | --- | --- | --- |
| 1 | `need.irreversible_action` 为真 | `IrreversibleAction` | 请求包含不可逆动作 |
| 2 | `ambiguous_targets(request)` 为真 | `AmbiguousTargets` | 请求涉及多个目标且无消歧标记 |
| 3 | `!capability_covered(&need, &haystack)` | `CapabilityUnavailable` | 所需能力当前不可用 |
| — | 上述均不成立 | `None` | 不需要打断用户 |

若为 `None`，则走真实执行路径（后续由 `router::classify` 与编排层决定具体形态）。

#### 步骤三：事件产出

`event_if_enabled(true, &election)` 仅在开关启用时返回 payload，payload 字段包括 `kind="election"`、`need`、`candidates`、`needs_clarification`，并在 `gateway/chat.rs` 中通过 `ctx.bus.publish(Envelope{EventType::Status, ...})` 发布到状态总线。

```mermaid
flowchart TD
    Start(["输入：用户消息 request"]) --> Lower["lowered_request = trim + to_lowercase"]
    Lower --> Need["derive_capability_need(request)"]
    Need --> ScoreAll["对每个 skill/tool 调用 score_candidate"]
    ScoreAll --> HasCandidates{"有候选?"}
    HasCandidates -->|否| Clarify["计算 needs_clarification"]
    HasCandidates -->|是| Sort["按 score↓ name↑ kind↑ 稳定排序"]
    Sort --> Haystack["capability_haystack(skills, tools)"]
    Haystack --> Covers["capability_covered(need, haystack)"]
    Covers --> Clarify
    Clarify --> Irrev{"irreversible_action?"}
    Irrev -->|是| C1["AmbiguousTargets 不判<br/>直接返回 IrreversibleAction"]
    Irrev -->|否| Ambig{"ambiguous_targets?"}
    Ambig -->|是| C2["返回 AmbiguousTargets"]
    Ambig -->|否| Cap{"capability_covered?"}
    Cap -->|否| C3["返回 CapabilityUnavailable"]
    Cap -->|是| C4["返回 None"]
    C1 --> Result(["ElectionResult"])
    C2 --> Result
    C3 --> Result
    C4 --> Result
```

**图表来源**
- [core/src/agent/intent_election.rs:330-420](file://core/src/agent/intent_election.rs#L330-L420)
- [core/src/agent/intent_election.rs:270-330](file://core/src/agent/intent_election.rs#L270-L330)

**章节来源**
- [core/src/agent/intent_election.rs:1-200](file://core/src/agent/intent_election.rs#L1-L200)
- [core/src/agent/intent_election.rs:201-420](file://core/src/agent/intent_election.rs#L201-L420)
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)

### 多策略混合执行

#### 单策略与多策略组合

`Strategy<B>` 是一个泛型结构体，持有 strategy name、system prompt、任意 `ChatBackend` 实现以及可选的 `model` 标签。`strategy(name, system, backend)` 与 `strategy_with_model(name, system, backend, model)` 分别提供不带/带 fleet 路由标签的构造方式。

`run_multi_strategy` 的工作方式：
1. 遍历 `strategies`，为每个策略构造 `[Message::System(system), Message::User(prompt)]`。
2. 对所有 `backend.chat(msgs)` 建 future 列表，并用 `join_all` 真正并发执行。
3. 逐个收集结果：`Ok` 推入 contents，`Err` 记录首次错误并把 `failed` 计数加一。
4. 若 contents 为空，返回首个错误（保持 fail-fast，单策略失败 propagate）；否则进入去重。
5. 去重后构造 `MultiStrategyStats`，统计 `strategies_ran`、`unique_results`、`deduped`、`failed`。
6. 若 `selector` 为 `Some`：唯一结果 ≤ 1 时直接取该结果；否则把候选按编号拼接，给 selector 发一条择优提示，择优成功取其 content，择优失败降级拼接所有 aggregated。
7. 若 `selector` 为 `None`：空 aggregated 返回 `None`，否则拼接为 `final_answer`。

#### 权重分配与收益逻辑

权重常量定义在文件头注释中：触发词重叠 0.4、历史成功率 0.4、成本/延迟 0.2。这些常量作用于**候选打分阶段**（`score_candidate`），而非策略间的权重——策略之间是**平等并行**，没有权重参数；差异化由各自的 system 提示、backend、model 标签与去重后的聚合语义体现。

#### 收敛条件

- **迭代上限**：`run_tool_loop_for_strategy` 内 `for _ in 0..8` 最多 8 轮 plan → act → observe，超出返回错误 `"多策略工具回路超过最大轮数，未能收敛"`。
- **预算耗尽**：回合级预算由 gateway 侧 `turn_budget::TurnBudgetLimits::for_request` 与 `energy_budget::begin_turn` 维护，不在 `multi_strategy` 内部判定；但编排层的蜂群成本闸（`swarm_gate_blocker`）基于会话剩余比例熔断。
- **收敛判定**：每轮 `resp.tool_calls.is_empty()` 即为收敛，提前返回 `resp.content`。

#### 子策略结果合并与冲突仲裁

合并：`dedupe(contents)` 用 `HashSet` 做内容级去重，相同字符串只保留首次出现者，丢弃计数累加。`MultiResult.aggregated` 是按策略顺序的稳定序列。

仲裁：`selector` 承担仲裁职责。它接收 `[System("你是择优者...", "只输出该候选的内容，不要解释"), User("任务：... 候选结果：...")]`，择优成功返回最佳候选内容，择优失败则降级为 `\n\n---\n` 连接的全量候选串，并打 warn 日志 `多策略择优失败，改为保留全部成功候选`。

#### 工具回路与审批归因

`ToolLoopBackend` 把真实工具循环包装成 `ChatBackend`。`run_tool_loop_for_strategy` 中：
- 若 `tool_defs` 非空，从注册表全量描述工具，再把 `tool_defs` 补充进 catalog（避免锚定后子集搜不到工具）。
- 根据 `disclosure_catalog.len()` 与 `tool_defs.len()` 判断是否 narrowed，选择 `SessionToolFace::bootstrap_narrowed` 或 `bootstrap`。
- 若发现器开启，追加 discovery notice 引导模型先调 `DISCOVER_TOOLS_NAME`。
- 每轮取出 `active_tools`，调 `router.chat_with_tools`；若返回 tool_calls，分三类处理：
  - 发现工具 → `discovery_query(args) -> disclosure.discover(query)`；
  - 未加载 schema → 报错 `TOOL_SCHEMA_NOT_LOADED`；
  - 其余 → `CycleToolCall::new` + `execute_sequential` 执行。
- 每个工具输出经 `truncate_for_context` 中间截断，写回 `crate::context::session` 上下文台账，并经 `spotlight::wrap_if_untrusted` 包裹后再入历史。
- 工具输出对应的 `Message::Tool` 入历史时 `elapsed_ms` 置 `None`（多策略聚合未按单工具计时）。

```mermaid
classDiagram
    class Strategy~B~ {
        +string name
        +string system
        +B backend
        +Option~String~ model
    }
    class MultiResult {
        +Vec~String~ aggregated
        +Option~String~ final_answer
        +MultiStrategyStats stats
    }
    class MultiStrategyStats {
        +AtomicU64 strategies_ran
        +AtomicU64 unique_results
        +AtomicU64 deduped
        +AtomicU64 failed
    }
    class ToolLoopBackend {
        +ModelRouter router
        +Arc~ToolRegistry~ registry
        +Vec~ToolDef~ tool_defs
        +Option~String~ session
        +chat(messages) LLMResponse
    }
    class FleetRouter {
        +HashMap~String,String~ routes
        +new() FleetRouter
        +from_manifest(m) FleetRouter
        +add(capability, model) void
        +resolve(capability) Option~&str~
        +len() usize
        +is_empty() bool
    }
    class ElectionResult {
        +CapabilityNeed need
        +Vec~Candidate~ candidates
        +Option~ClarifyReason~ needs_clarification
    }
    class SkillDescriptor {
        +String name
        +Vec~String~ triggers
        +Vec~String~ tools
    }
    class ToolDescriptor {
        +String name
        +Vec~String~ triggers
    }
    class Candidate {
        +String name
        +CandidateKind kind
        +f64 score
        +Vec~String~ reasons
    }

    Strategy --> ToolLoopBackend : "backend 实例"
    MultiResult --> MultiStrategyStats : "包含"
    ElectionResult --> Candidate : "包含"
    SkillDescriptor --> ToolDescriptor : "共同输入"
```

**图表来源**
- [core/src/agent/multi_strategy.rs:1-100](file://core/src/agent/multi_strategy.rs#L1-L100)
- [core/src/agent/multi_strategy.rs:100-200](file://core/src/agent/multi_strategy.rs#L100-L200)
- [core/src/agent/multi_strategy.rs:200-340](file://core/src/agent/multi_strategy.rs#L200-L340)
- [core/src/agent/intent_election.rs:120-170](file://core/src/agent/intent_election.rs#L120-L170)

**章节来源**
- [core/src/agent/multi_strategy.rs:86-200](file://core/src/agent/multi_strategy.rs#L86-L200)
- [core/src/agent/multi_strategy.rs:200-340](file://core/src/agent/multi_strategy.rs#L200-L340)
- [core/src/agent/multi_strategy.rs:582-660](file://core/src/agent/multi_strategy.rs#L582-L660)

### 「同一条指令被路由到 solo 还是 swarm」的完整决策流程图

编排层的选择集中在 `orchestration/choice.rs` 的 `bloom_form` 与 `swarm_gate_blocker`。其判定顺序是**强约束**（不是笔误）：

1. **目标型实现任务**（`goal_task` 为真）→ `AutoLoop`（执行 → QA → 自动修复）。这是最高优先级。
2. **分析形态为 `AgentMode::Cluster` / `AgentMode::ExpertTeam`，且成本闸放行** → `Swarm`。
3. **其余** → `Deep`（Captain + Copilot 双模型并行，后续按 complexity 路由）。

成本闸 `swarm_gate_blocker` 的拦截理由码：
- `"roles_below_threshold"`：`gate.roles < MIN_SWARM_ROLES`（阈值 = 2）。
- `"cost_above_cap"`：`budget_remaining` 非空且 `BudgetState::for_ratio(remaining)` 不是 `Healthy`（复用既有 0.20 / 0.08 阈值）。

`OmniSpectrum`（OmniTranscend）模式无条件放行 `swarm_open = true`；其他模式（`DeepParallel`）才过闸。这解释了为什么 OmniTranscend 下蜂群始终可达。

```mermaid
flowchart TD
    S(["指令进入 Orchestrator"]) --> Goal{"目标型实现任务?"}
    Goal -->|是| AL["BloomForm::AutoLoop<br/>执行→QA→自动修复"]
    Goal -->|否| Route{"route 是 OmniSpectrum?"}
    Route -->|是| Open["swarm_open = true"]
    Route -->|否| Gate["swarm_gate_blocker(gate)"]
    Gate --> Block{"被拦截?"}
    Block -->|是| Deep["BloomForm::Deep"]
    Block -->|否| Open
    Open --> Mode{"analyzed 是 Cluster 或 ExpertTeam?"}
    Mode -->|是| SW["BloomForm::Swarm<br/>FlashSwarm 分片 + ProExpert 团队"]
    Mode -->|否| Deep
    SW --> Execute["dispatch_bloom_swarm<br/>fanout 扇出"]
    Deep --> DL["dispatch_bloom_deep<br/>DualLeader 双领队"]
    AL --> AutoExec["dispatch_bloom_auto"]
```

**图表来源**
- [core/src/orchestration/choice.rs:88-120](file://core/src/orchestration/choice.rs#L88-L120)
- [core/src/orchestration/choice.rs:54-87](file://core/src/orchestration/choice.rs#L54-L87)
- [core/src/orchestration/mod.rs:2486-2605](file://core/src/orchestration/mod.rs#L2486-L2605)

**章节来源**
- [core/src/orchestration/choice.rs:1-300](file://core/src/orchestration/choice.rs#L1-L300)
- [core/src/orchestration/mod.rs:2486-2605](file://core/src/orchestration/mod.rs#L2486-L2605)

### 每条终态路由的信任级别、工具访问边界与撤销点

| 终态路由 | 信任级别 / 访问边界 | 撤销点 |
| --- | --- | --- |
| **solo（纯文本单轮）** | 仅对话，不走 ToolCycle；不含工具执行，因此无工具副作用风险 | 无副作用，无需撤销 |
| **solo_with_tools（RunSoloToolLoop）** | 通过 `run_solo_tool_loop` 接入完整 ToolCycle，具备 read_file/write_file/code_exec 等权限 | `ToolCycle` 内的 `CircuitBreaker` 熔断；调用方可 `cancel` 中断 |
| **AutoLoop（Bloom auto）** | 执行 → QA → 自动修复，具备工具能力，需过 gate | QA 失败即中止修复；预算耗尽时停止 |
| **Swarm（Bloom swarm）** | FlashSwarm 分片 + ProExpert 专家团队，成员级工具调用；由 `SwarmGate` 控制（角色≥2 + 预算 Healthy） | `dispatch_bloom_swarm` 内按锚定规格限制迭代与子专家数量；成本闸拦截后降级 Deep |
| **Deep（DualLeader / 双领队）** | Captain + Copilot 并行，后续按 complexity 路由，具备工具能力 | `turn_budget` / `energy_budget` 预算耗尽；`detect_doom_loop` 死循环检测 |
| **bloom 缓存命中** | BloomDecisionCache 语义命中时直接短路，不落盘真实工具调用 | 命中即完成，无副作用；未命中走真实编排 |
| **omni 全能模式** | 由 `current_bloom_spec()` 切到 omni_transcend.yaml 规格，蜂群无条件可达 | 复用同一套预算与轮回上限；异常时抛错上抛 |

关于 **bloom 缓存命中**：`gateway/chat.rs` 调用的是 `intent_election`，真正的 bloom cache 命中点位于 `orchestration/mod.rs` 的 `dispatch_bloom` 上游（缓存键由调用方构造，命中则跳过完整编排）。命中路径不产生工具调用，因此不存在副作用撤销问题；未命中才进入 `dispatch_bloom` → `choice::bloom_form` → 三路分派。

关于 **omni 全能模式**：`current_bloom_spec()` 在 `ModeKind::OmniTranscend` 下读取 omni 规格，其 anchoring 段决定锚定范围（如锚定 5 段）；编排时 `bloom_anchoring_spec()` 回传，`dispatch_bloom` 据此恢复/新建 `AnchorState`。

**章节来源**
- [core/src/orchestration/mod.rs:83-100](file://core/src/orchestration/mod.rs#L83-L100)
- [core/src/orchestration/mod.rs:1196-1270](file://core/src/orchestration/mod.rs#L1196-L1270)
- [core/src/orchestration/choice.rs:54-120](file://core/src/orchestration/choice.rs#L54-L120)
- [core/src/agent/multi_strategy.rs:200-340](file://core/src/agent/multi_strategy.rs#L200-L340)

### 与 agent / subagent / team / orchestration 的调用关系图

```mermaid
graph LR
    GM["Gateway(chat.rs)"] --> IE["intent_election::elect"]
    GM --> OR["Orchestrator.dispatch_bloom"]
    OR --> CH["choice::bloom_form"]
    OR --> RL["run_multi_strategy_tools"]
    RL --> MS["multi_strategy::run_multi_strategy"]
    RL --> TS["tool_strategy_with_session"]
    TS --> TL["ToolLoopBackend.chat"]
    TL --> TLOOP["run_tool_loop_for_strategy"]
    MS --> STATS["MultiStrategyStats"]
    OR --> SA["SubAgentManager"]
    OR --> TM["Team 编排"]
```

**图表来源**
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)
- [core/src/orchestration/mod.rs:2486-2605](file://core/src/orchestration/mod.rs#L2486-L2605)
- [core/src/orchestration/mod.rs:3418-3446](file://core/src/orchestration/mod.rs#L3418-L3446)
- [core/src/agent/multi_strategy.rs:295-340](file://core/src/agent/multi_strategy.rs#L295-L340)

选举结果如何下发给 AgentRuntime 启动对应编排形态：
- **纯代理（agent）**：`ElectiionResult.needs_clarification == None` 时走正常路由，由 `router::classify` 得到 `RouteDecision` 后交给 `Orchestrator::dispatch`，若模式命中 Bloom 入口则走 `dispatch_bloom`。
- **ensemble 混合**：编排层在 Deep 路径下以 DualLeader 形式组合 captain/copilot（`run_multi_strategy_tools` 中 direct/stepwise/critical 三个策略 + 择优器）。
- **bloom 缓存命中**：命中时短路，不走 `dispatch_bloom`。
- **omni 全能模式**：`ModeKind::OmniTranscend` 下 `current_bloom_spec()` 返回 omni 规格，`bloom_form` 无条件放开 swarm。

**章节来源**
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)
- [core/src/orchestration/mod.rs:3418-3446](file://core/src/orchestration/mod.rs#L3418-L3446)

### 入口函数签名与 strategy 注册接口

意图选举入口：

- `pub fn elect(request: &str, available_skills: &[SkillDescriptor], available_tools: &[ToolDescriptor]) -> ElectionResult`
- `pub fn elect_with_metrics(request: &str, available_skills: &[SkillDescriptor], available_tools: &[ToolDescriptor], metrics: &dyn ElectionMetrics) -> ElectionResult`

其中 `ElectionMetrics` 是唯一的注入接口：

- `fn metrics_for(&self, kind: CandidateKind, name: &str) -> CandidateMetrics`

`SkillDescriptor` 与 `ToolDescriptor` 是候选输入；`CandidateMetrics` 含 `historical_success_rate` 与 `relative_cost`。

Strategy 相关接口：

- `pub fn run_multi_strategy<B: ChatBackend>(prompt: &str, strategies: Vec<Strategy<B>>, selector: Option<B>) -> Result<MultiResult>`
- `pub fn strategy(name: &str, system: &str, backend: B) -> Strategy<B>`
- `pub fn strategy_with_model(name: &str, system: &str, backend: B, model: &str) -> Strategy<B>`
- `pub fn tool_strategy(name: &str, system: &str, router, registry, tool_defs) -> Strategy<ToolLoopBackend>`
- `pub fn tool_strategy_with_session(name: &str, system: &str, router, registry, tool_defs, session) -> Strategy<ToolLoopBackend>`

Fleet 路由：

- `pub struct FleetRouter { routes: HashMap<String, String> }`，提供 `new`、`from_manifest`、`add`、`resolve`、`len`、`is_empty`。
- `pub fn resolve_role_model(role: &str, default: &str) -> String`
- `pub fn set_role_model_overrides(overrides: &BTreeMap<String, String>)`
- `pub fn clear_role_model_overrides()`
- `pub fn role_model_overrides() -> BTreeMap<String, String>`
- `pub fn builtin_role_route_table() -> &'static [(&'static str, &'static str)]`

这些 API 都在 `core/src/agent/mod.rs` 中 re-export 暴露，例如 `pub use multi_strategy::{run_multi_strategy, strategy, tool_strategy, tool_strategy_with_session, MultiResult, MultiStrategyStats, Strategy, ToolLoopBackend};`。

**章节来源**
- [core/src/agent/intent_election.rs:400-420](file://core/src/agent/intent_election.rs#L400-L420)
- [core/src/agent/intent_election.rs:100-140](file://core/src/agent/intent_election.rs#L100-L140)
- [core/src/agent/multi_strategy.rs:86-100](file://core/src/agent/multi_strategy.rs#L86-L100)
- [core/src/agent/multi_strategy.rs:295-340](file://core/src/agent/multi_strategy.rs#L295-L340)
- [core/src/agent/multi_strategy.rs:582-620](file://core/src/agent/multi_strategy.rs#L582-L620)
- [core/src/agent/mod.rs:51-56](file://core/src/agent/mod.rs#L51-L56)

### 调度器与编排入口的分派链路

`Orchestrator::dispatch_bloom` 是 Bloom 模式的唯一入口，内部先构建 `BloomSpec`（来自 `current_bloom_spec()`），恢复 `AnchorState`，然后按 `choice::bloom_form` 的结果分派：

- `AutoLoop` → `dispatch_bloom_auto`
- `Swarm` → `dispatch_bloom_swarm`（复用已有锚定态，避免同轮重复计步）
- 其余 → `Deep`（双领队）

`run_multi_strategy_tools` 是 Bloom 模式下「多解择优 + 工具落地」的执行路径：构造 direct、stepwise、critical 三个 `tool_strategy_with_session` 策略，plus 一个空的 `ToolLoopBackend` 作为 selector，调用 `run_multi_strategy` 后取 `final_answer`。

**章节来源**
- [core/src/orchestration/mod.rs:2486-2605](file://core/src/orchestration/mod.rs#L2486-L2605)
- [core/src/orchestration/mod.rs:3418-3446](file://core/src/orchestration/mod.rs#L3418-L3446)

## 依赖关系分析

```mermaid
graph LR
    Intent["intent_election.rs"] --> Need["intent::need::{derive_capability_need, ambiguous_targets}"]
    Intent --> Serde["serde / serde_json"]
    GatewayChat["gateway/chat.rs"] --> Intent
    GatewayChat --> Router["router::classify"]
    GatewayChat --> TurnBudget["turn_budget / energy_budget"]
    Orchestrator["orchestration/mod.rs"] --> Choice["orchestration/choice.rs"]
    Orchestrator --> MultiStrat["multi_strategy.rs"]
    Orchestrator --> Anchor["AnchorState / bloom anchor"]
    MultiStrat --> ModelRouter["model/router.rs"]
    MultiStrat --> ToolRegistry["mcp/registry"]
    MultiStrat --> ToolCycle["agent/tool_cycle"]
    MultiStrat --> ContextTrunc["context/middle_truncate"]
    MultiStrat --> Security["security/spotlight"]
    MultiStrat --> Fleet["FleetRouter"]
```

**图表来源**
- [core/src/agent/intent_election.rs:12-20](file://core/src/agent/intent_election.rs#L12-L20)
- [core/src/agent/multi_strategy.rs:20-36](file://core/src/agent/multi_strategy.rs#L20-L36)
- [core/src/orchestration/mod.rs:3418-3446](file://core/src/orchestration/mod.rs#L3418-L3446)

依赖特征：
- `intent_election` 对外部几乎零依赖（仅 `serde` 与 `intent::need`），符合「纯规则、零 LLLM、零时钟」的设计契约。
- `multi_strategy` 依赖较深：`model/router`、`mcp/registry`、`tool_cycle`、`context/middle_truncate`、`security/spotlight`、`usage`、`mode`、`plugins/manifest`。
- `orchestration` 同时依赖 `choice`、`multi_strategy`、`anchor` 与 `tool_cycle`。
- `gateway` 同时依赖 `intent_election`、`router`、`turn_budget`、`energy_budget` 与 `orchestration`。

**章节来源**
- [core/src/agent/intent_election.rs:1-20](file://core/src/agent/intent_election.rs#L1-L20)
- [core/src/agent/multi_strategy.rs:1-36](file://core/src/agent/multi_strategy.rs#L1-L36)
- [core/src/orchestration/mod.rs:3418-3446](file://core/src/orchestration/mod.rs#L3418-L3446)

## 性能考量

**意图选举的复杂度**：候选数为 `S + T`（技能数 + 工具数），`score_candidate` 中对每个候选做一次 `trigger_overlap`，其为 `O(total_triggers · M)`（M 为 trigger 个数）；整体 `O((S+T) · total_triggers · M)`。打分与排序是 `O((S+T) log(S+T))`。由于不涉及 LLM 调用，每次请求开销恒定且极小。

**历史读数的代价**：`ElectionMetrics::metrics_for` 的复杂度取决于实现方。默认 `NeutralMetrics` 是 O(1)。

**多策略并行**：`run_multi_strategy` 用 `join_all` 一次性拉起所有 `backend.chat`，因此总体耗时趋近于最慢的那个策略（假设策略间独立），而不是串行求和。这是有意为之的「并行求解 + 择优」设计。

**去重开销**：`dedupe` 逐条 `HashSet::insert`，O(n) 次哈希插入；`n` 即策略数，非常小。

**工具回路上限**：`run_tool_loop_for_strategy` 硬编码最多 8 轮，超过即返回错误。这提供了明确的收敛上界。

**择优器的额外调用**：当唯一结果数 > 1 时才会额外发起一次 `selector.chat`；唯一结果时直接短路，不产生额外开销。

**上下文截断**：工具输出经 `middle_truncate::truncate_for_context` 与 `spotlight::wrap_if_untrusted` 双重处理，避免大体积输出膨胀上下文。

[本节提供通用指导，不直接分析具体文件]

## 故障诊断指南

### 意图选举死循环

现象：请求长时间无响应或重复产出相同 `needs_clarification`。

根因排查要点：
- `election_with` 是**纯函数**，内部只有线性扫描 + 排序，自身不会循环。死循环一定不在这里。
- 若反复调用 `elect` 仍无进展，通常是上层（gateway）在 `router::classify` 之后的编排路径卡住，而非选举模块。
- 确认开关：`feature_enabled()` 必须为真才产生活跃事件；误以为「挂了」往往只是开关未开启导致无 `election` 事件。
- 验证 `candidate.sort_by` 使用 `partial_cmp`，比较失败时退化为 `Equal`，不会抛错。

**章节来源**
- [core/src/agent/intent_election.rs:330-420](file://core/src/agent/intent_election.rs#L330-L420)
- [core/src/gateway/chat.rs:859-873](file://core/src/gateway/chat.rs#L859-L873)

### 策略权重失衡导致收敛过慢

现象：择优器迟迟不收敛、或多轮工具回路过 8 轮仍未收敛。

根因排查要点：
- 策略间**不存在**权重参数，差异由 system prompt 与 backend 决定。如果期望某个策略更「强」，应调整其 system 提示或为其指定更强 model 标签（`strategy_with_model`）。
- 检查 `FleetRouter.resolve(capability)` 是否正确返回目标模型；未登记时返回 `None`，由调用方回退默认模型。
- 若 `role_model_overrides` 覆盖了预期角色，注意覆盖表**优先于内置表**；空模型值被视为未设置（跳过），不会阻断内置表。
- 8 轮回路超限时返回错误 `"多策略工具回路超过最大轮数，未能收敛"`，可通过日志定位是哪个策略的 `chat` 长期返回 tool_calls。

**章节来源**
- [core/src/agent/multi_strategy.rs:582-660](file://core/src/agent/multi_strategy.rs#L582-L660)
- [core/src/agent/multi_strategy.rs:780-900](file://core/src/agent/multi_strategy.rs#L780-L900)

### Swarm 分支未按预期触发

现象：复杂任务走了 Deep 而非 Swarm。

根因排查要点：
- 先看 `choice::bloom_form` 的三个分支顺序：**目标型任务永远优先**于 Swarm。若任务命中 `is_bloom_goal_task` 关键词，必然走 AutoLoop。
- 再看成本闸：`swarm_gate_blocker` 在 `roles < MIN_SWARM_ROLES`（阈值为 2）或预算非 `Healthy` 时拦截。预算阈值复用 `BudgetState::for_ratio` 的 0.20 / 0.08，0.20 为闭区间下边界。
- `OmniSpectrum` 模式 `swarm_open = true`，**绕过成本闸**；若你希望 Omni 也受控成本，需在上层改判据。
- 检查 `Analyzied` 是否为 `Cluster` 或 `ExpertTeam`——`Solo` / `DualLeader` / `Pipeline` 一律走 `Deep`。
- 回归用例 `simple_task_stays_dual_leader`、`role_breadth_alone_is_not_enough_with_tight_budget`、`fanout_without_role_breadth_stays_deep` 可辅助定位是哪条约束生效。

**章节来源**
- [core/src/orchestration/choice.rs:54-120](file://core/src/orchestration/choice.rs#L54-L120)
- [core/src/orchestration/choice.rs:187-250](file://core/src/orchestration/choice.rs#L187-L250)

### Bloom 缓存命中率低

现象：大量请求未命中 Bloom 缓存，实际走了完整编排。

根因排查要点：
- 缓存键的稳定性是关键：任何输入扰动（`message` 原文、`model_name`、`workspaceIds`、附件、`@` 引用展开内容）都会使缓存失效。
- `gw_chat` 中意图选举放在 `persist_session` **之前**，因为此时 message 仍是用户原文；若在上下文引用与附件展开之后查询，语义已经变化，缓存无法复用。
- 检查调用点是否真的经过 `dispatch_bloom`（Bloom 入口快路）；若上层 `mode_route` 未命中 `uses_bloom_entry()`，直接走其他路径，缓存自然不生效。
- `current_bloom_spec()` 在 `OmniTranscend` 下切换规格，不同规格的锚定段不同，也会影响缓存语义。
- 关注 `AnchorState` 的冷启动 vs 复用：`dispatch_bloom` 保存锚定态后，`dispatch_bloom_swarm` / `dispatch_bloom_auto` 的委托路径会**复用**已有锚定态，避免同轮重复计步。

**章节来源**
- [core/src/gateway/chat.rs:830-900](file://core/src/gateway/chat.rs#L830-L900)
- [core/src/orchestration/mod.rs:1196-1270](file://core/src/orchestration/mod.rs#L1196-L1270)

## 结论

- **意图选举**是一个轻量、确定性的前置观测层：纯规则、零 LLLM、零时钟，打分公式固定、澄清原因仅有三种，默认关闭且不产生任何副作用。它的价值在于为上层提供稳定的「能力画像 + 候选 + 澄清信号」，但不参与真实路由与执行。
- **多策略混合执行**实现了 TUMIX 式的多角并行求解：策略平等并行、结果去重聚合、择优器可选且容错（择优失败降级拼接），并提供工具回路的闭环能力（最多 8 轮 plan→act→observe）。
- **编排选型**的核心在 `orchestration/choice.rs`，判定顺序（目标型 → 扇出 → 深度）是硬性契约，成本闸（角色数 + 预算 Healthy）只在非 Omni 模式下生效；Omni 模式下蜂群无条件可达。
- 两者的协作关系是：gateway 侧先用意图选举做观测，再由编排层决定具体形态；`multi_strategy` 作为编排层的一个可插拔执行原语，被 `run_multi_strategy_tools` 用作 Bloom 下的多解择优路径。

[本节为总结性陈述，不直接分析具体文件]

## 附录：端到端数据结构变更追踪

下面跟踪「同一条指令从网关入站到多策略返回」过程中关键字段的变化轨迹。

| 阶段 | 数据结构 | 关键字段 | 说明 |
| --- | --- | --- | --- |
| 网关入站 | `gateway/chat.rs` 的 `message` | `String` | 用户原始消息，尚未拼入 `@` 引用与附件 |
| 意图选举 | `ElectionResult` | `need`、`candidates`、`needs_clarification` | `need` 由 `derive_capability_need` 生成；`candidates` 按 `(score, name, kind)` 三元排序 |
| 事件发射 | `Envelope` | `kind="election"` | 含 `need.candidates[].name/kind/score/reasons` 与 `needs_clarification` |
| 路由分类 | `RouteDecision` | `thinking_mode`、`effort_override` | 由 `router::classify` 生成；前端 thinking 开关会覆盖 |
| 编排分派 | `BloomForm` | `AutoLoop` / `Swarm` / `Deep` | 由 `bloom_form(goal_task, analyzed, route, gate)` 决定 |
| 多策略执行 | `Strategy<B>` | `name`、`system`、`model` | direct / stepwise / critical 三策略 + 可选 selector |
| 并行结果 | `MultiResult` | `aggregated`、`final_answer`、`stats` | `aggregated` 去重后按策略顺序；`stats` 含四原子计数 |
| 工具回路 | `LLMResponse` | `content`、`model="tool-loop"` | 第 N 轮 tool_calls 为空即收敛 |

关键不变量：
- `ElectionResult` 的排序稳定：score 降序 → name 升序 → kind 升序。
- `MultiStrategyStats.strategies_ran` 等于传入策略数，`failed` 等于失败策略数，`deduped` 等于被丢弃的重复条目数。
- `run_tool_loop_for_strategy` 的最大轮数是 8，超过报显式错误。
- `bloom_form` 的目标型优先级是固定的，不能通过调整成本闸规避。

**章节来源**
- [core/src/agent/intent_election.rs:140-170](file://core/src/agent/intent_election.rs#L140-L170)
- [core/src/agent/intent_election.rs:390-420](file://core/src/agent/intent_election.rs#L390-L420)
- [core/src/agent/multi_strategy.rs:86-100](file://core/src/agent/multi_strategy.rs#L86-L100)
- [core/src/agent/multi_strategy.rs:150-200](file://core/src/agent/multi_strategy.rs#L150-L200)
- [core/src/orchestration/choice.rs:88-120](file://core/src/orchestration/choice.rs#L88-L120)