# 意图识别与信任度模式（classifier / rules / intent_election / mode）

<cite>
**本文档引用的文件**
- [classifier.rs](file://core/src/intent/classifier.rs)
- [rules.rs](file://core/src/intent/rules.rs)
- [need.rs](file://core/src/intent/need.rs)
- [router.rs](file://core/src/intent/router.rs)
- [intent_election.rs](file://core/src/agent/intent_election.rs)
- [multi_strategy.rs](file://core/src/agent/multi_strategy.rs)
- [mode_route.rs](file://core/src/gateway/mode_route.rs)
- [mode.rs](file://core/src/gateway/mode.rs)
- [mod.rs (mode)](file://core/src/mode/mod.rs)
- [privileges.rs](file://core/src/mode/privileges.rs)
- [trust.rs](file://core/src/guard/trust.rs)
</cite>

## 目录
1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障诊断指南](#故障诊断指南)
9. [结论](#结论)

## 引言

本子系统是 Marguerite 工作台的「意图识别与信任度模式」核心，负责把用户的一句话指令拆解为**可执行的意图信号**，并依据当前运行时模式决定：走计划先行的只读探索路径、直接调 Agent 审批执行、多候选强编排、Bloom 深度并行，还是 OmniTranscend 全谱超模路径。

它由四个协作层构成：

| 层次 | 职责 | 关键文件 |
| --- | --- | --- |
| 意图分类 | 基于规则 + 关键词的正则匹配，输出 `IntentType` 与置信度 | `classifier.rs` |
| 规则引擎 | 用户可自定义的 Always/Requested/Manual 规则，支持条件组合 | `rules.rs` |
| 意图选举 | 纯规则打分，产出能力需求画像、候选技能/工具与澄清信号 | `intent_election.rs` |
| 信任度模式 | 五档运行模式 → 编排入口形态映射 + 工具访问边界 + 审批撤销 | `mode_route.rs` / `mode/mod.rs` / `trust.rs` / `privileges.rs` |

## 项目结构

意图系统位于 `core/src/intent/`，Agent 层选举逻辑位于 `core/src/agent/`，模式路由与特权定义位于 `core/src/gateway/` 与 `core/src/mode/`，信任存储位于 `core/src/guard/`。

```mermaid
graph TB
    subgraph "意图识别层"
        C["classifier<br/>本地意图分类器"]
        R["rules<br/>规则引擎"]
        N["need<br/>能力需求画像"]
        IR["router<br/>意图路由表"]
    end

    subgraph "Agent 决策层"
        IE["intent_election<br/>意图选举"]
        MS["multi_strategy<br/>多策略并行"]
    end

    subgraph "模式与治理层"
        MR["mode_route<br/>模式到编排入口映射"]
        MD["mode<br/>ModeKind / 运行时模式"]
        PR["privileges<br/>BloomPrivileges"]
        TR["trust<br/>TrustLevel 三级记忆"]
    end

    C --> IR
    R --> IR
    N --> IE
    C --> IE
    IE --> MR
    MR --> MD
    MD --> PR
    MD --> TR
    IE --> MS
```

**图表来源**
- [classifier.rs:1-120](file://core/src/intent/classifier.rs#L1-L120)
- [rules.rs:1-90](file://core/src/intent/rules.rs#L1-L90)
- [intent_election.rs:1-120](file://core/src/agent/intent_election.rs#L1-L120)
- [mode_route.rs:1-80](file://core/src/gateway/mode_route.rs#L1-L80)

**章节来源**
- [intent mod.rs:1-21](file://core/src/intent/mod.rs#L1-L21)
- [mode_route.rs:1-80](file://core/src/gateway/mode_route.rs#L1-L80)

## 核心组件

### 本地意图分类器（Classifier）

`Classifier` 是一个完全无 LLM 依赖的规则+正则分类器，用于高频意图的即时识别。其内部维护一条 `ClassificationRule` 列表，每条规则包含意图类型、关键词数组、正则数组和权重（0.0–1.0）。分类主流程 `classify()` 会对输入做小写归一化，对每条规则分别计算：

- 关键词匹配得分 = 命中关键词数 / 关键词总数 × 权重；
- 若正则命中，则在关键词得分基础上追加 `weight * 0.3` 的加成（封顶为该规则权重），避免稀释已有词表；
- 按意图聚合最高分作为最终意图，置信度封顶为 1.0；
- 当置信度低于阈值（默认 0.6，可通过环境变量 `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` 调整）或意图为 `Unknown` 时，标记 `needs_llm = true` 交由 LLM 消歧。

内置规则覆盖 `Explain`、`Refactor`、`Build`、`Fix`、`Test`、`Doc`、`Commit`、`Search` 共 8 类高频意图，以及兜底 `Unknown`。其中 `Build` 的关键词设计刻意保持精简，以「帮我做一个 FPS 游戏」这类真实输入能在一次命中多个词后越过 0.6 阈值；英文句式则通过正则补充，保证 `Build me a ...` 也能被捕获。置信度阈值支持从环境变量读取，非法值回退 0.6。

`ClassificationResult` 携带 `intent`、`confidence`、`needs_llm` 三个字段，其中 `IntentType::task_label()` 提供面向 WebUI 步骤进度徽章的中文标签（编码/文档/检索/对话）。

**章节来源**
- [classifier.rs:1-120](file://core/src/intent/classifier.rs#L1-L120)
- [classifier.rs:200-380](file://core/src/intent/classifier.rs#L200-L380)
- [classifier.rs:381-563](file://core/src/intent/classifier.rs#L381-L563)

### 规则引擎（RulesEngine）

`RulesEngine` 实现用户可自定义的条件-动作规则系统，核心是三种执行模式 `RuleMode`：

- `Always`：始终自动执行；
- `Requested`：仅在用户请求时执行；
- `Manual`：手动触发。

条件 `RuleCondition` 支持意图匹配、文件 glob 模式匹配、关键词匹配，以及 `And`/`Or` 递归组合。评估时，`evaluate()` 会过滤出 `Always` 与 `Requested` 规则，逐一求值并收集动作；`trigger()` 仅处理 `Manual` 规则。条件求值是递归实现的：`FilePattern` 支持带 `*`/`?` 的 glob，内部会转成正则；`KeywordMatch` 做大小写不敏感子串匹配。

规则本身支持 `SetConfig`、`RunSkill`、`InjectPrompt`、`LogWarning` 四类动作。引擎提供了 `load`/`save` 方法从 YAML 序列化加载与持久化，便于外部配置管理。

**章节来源**
- [rules.rs:1-200](file://core/src/intent/rules.rs#L1-L200)

### 能力需求画像（CapabilityNeed）

`need.rs` 模块实现确定性推导「一句话需要什么能力面」，**不点名任何技能/工具，也不调用 LLM**。它用一组常量词表（如 `IMAGE_INPUT_CUES`、`FILE_WRITE_CUES`、`SHELL_CUES`、`NETWORK_CUES`、`THREE_D_CUES`、`AUDIO_VIDEO_CUES`、`IRREVERSIBLE_CUES`）配合正则，推断出六个布尔维度加一个不可逆标志。

关键点：
- 目标歧义判定使用 `MIN_AMBIGUOUS_TARGETS = 3`，即请求中出现至少 3 个可识别文件才视为歧义；
- 全部判据都是关键词 + 正则，**不读时钟、不读全局状态**，因此同一输入永远得到同一输出；
- 这是一个「能力面」推断而非心理动机推断，漏判只会退化为「没有额外能力要求」，不会误伤执行。

`derive_capability_need()` 对外暴露该能力面，`ambiguous_targets()` 单独判断歧义。

**章节来源**
- [need.rs:1-200](file://core/src/intent/need.rs#L1-L200)

### 意图路由（IntentRouter）

`IntentRouter` 维护 `IntentType → Vec<IntentHandler>` 的映射，并支持 `Unknown` 的兜底处理器。`route()` 的逻辑是：

1. 若 `needs_llm = true`，直接路由到 `fallback` 处理器；
2. 否则按意图查处理器列表；
3. 按 `priority`（0–255，越高越优先）降序取最高优先级处理器执行；
4. 若无处理器，也走 `fallback`。

处理器条目支持序列化为 YAML（仅保存名称、描述、意图、优先级，不含函数指针），并通过 `load`/`reload`/`save` 支持热加载。上下文 `IntentContext` 承载用户文本、关联文件、命令行参数与应用配置。

**章节来源**
- [router.rs:1-200](file://core/src/intent/router.rs#L1-L200)

### 意图选举（Intent Election）

`intent_election.rs` 把一句用户请求变成「能力需求画像 + 有排序的候选技能/工具 + 是否需要澄清」。其设计契约非常严格：

- **纯规则、零 LLM、零时钟**：同一输入永远同一输出；
- 打分公式 = 触发词重叠 × 0.4 + 历史成功率 × 0.4 + 成本/延迟 × 0.2；
- 历史成功率与成本/延迟必须由调用方注入（`ElectionMetrics` trait），本模块不读全局台账；
- `needs_clarification` 只在三种情况下非空：不可逆动作、多个歧义目标、所需能力当前不可用；
- 默认关闭：需设置 `MARGUERITE_FEATURE_INTENT_ELECTION=1`（或 `true`）才启用；关闭时调用方不构造事件、不改变任何行为。

打分函数 `score_candidate()` 先做触发词重叠计数，再读取注入指标，计算三项得分加权总和。候选集合由能力 haystack（技能名、触发词、工具名 + 工具别名）与可用工具/技能分别扫描得出，并按分数降序、名字升序、种类稳定排序。澄清判断顺序是：不可逆动作 → 目标歧义 → 能力不可用。

可选优化器 selector：若传入 `selector` 后端且候选多于一个，会追加一轮择优调用挑选最佳；择优失败只记日志并退回拼接全部候选，绝不抹掉已成功的结果。开关解析 `enabled_from()` 接受忽略大小写的首尾空白，仅 `1`/`true` 视为真。

**章节来源**
- [intent_election.rs:1-200](file://core/src/agent/intent_election.rs#L1-L200)
- [intent_election.rs:201-571](file://core/src/agent/intent_election.rs#L201-L571)

### 多策略并行（MultiStrategy）

`multi_strategy.rs` 借鉴 TUMIX 的多 agent 并行 + 多策略（text/code/search）迭代共享细化思想，实现单任务多策略并发求解 + 结果聚合。

- `Strategy<B>` 含策略名、系统提示、后端与可选 fleet 模型路由标签；
- `run_multi_strategy()` 会为每个策略构造 `[System(System 提示), User(任务)]` 消息，并用 `tokio::join!` 驱动全部策略**真正并行**执行；
- 结果去重：首行内容作为指纹，内容完全一致视为重复，记录 deduped 计数；
- 错误容忍：任一策略失败只丢弃该条产出，其余成功结果仍保留；仅当**没有任何**策略成功时才返回首个错误（保持 fail-fast 语义，但不再误杀已完成的策略）；
- `selector` 可选：为空时直接拼接聚合结果（省一次调用）；不为空且候选 > 1 时发起择优调用，择优失败回退到拼接全部候选。

配套的 `ToolLoopBackend` 把「带工具的多轮执行」包装成 `ChatBackend`，使每个策略都能真实调用 `read_file`/`code_exec`/`browser`/`system_control`/`vision` 等工具，并在 Bloom 传给多策略 fallback 的场景下仍能发现锚定后被剔除的工具（发现目录取注册表全量）。单次回路最多 8 轮 plan→act→observe，直到模型不再产生 `tool_calls` 即收敛。

统计项 `MultiStrategyStats` 暴露原子计数器：`strategies_ran`、`unique_results`、`deduped`、`failed`，便于观测去重率与失败率。

**章节来源**
- [multi_strategy.rs:1-200](file://core/src/agent/multi_strategy.rs#L1-L200)
- [multi_strategy.rs:201-400](file://core/src/agent/multi_strategy.rs#L201-L400)

## 架构总览

下面这张图刻画了「同一条指令被路由到 solo 还是 swarm」的完整决策流程：意图分类 → 意图选举 → 信任度模式 → 编排模式选择。

```mermaid
flowchart TD
    Start(["用户指令进入"]) --> Classify["意图分类 Classifier.classify()"]
    Classify --> ConfCheck{"置信度 >= 阈值?"}
    ConfCheck -->|"否"| LLMResolve["LLM 消歧 (needs_llm)"]
    ConfCheck -->|"是"| Election["意图选举 elect()"]

    Election --> Need["推导 CapabilityNeed"]
    Need --> Cover{"可用工具覆盖能力面?"}
    Cover -->|"否"| ClarifyUnavail["needs_clarification = capability_unavailable"]
    Cover -->|"是"| Score["触发词重叠 + 历史成功率 + 成本 加权打分"]

    Score --> ClearCheck{"需要澄清?"}
    ClearCheck -->|"不可逆/歧义/能力不可用"| Ask["中断用户确认"]
    ClearCheck -->|"否"| ModeRoute["模式路由 mode_route(kind)"]

    ModeRoute --> PlanFirst{"PlanFirst?"}
    PlanFirst -->|"是"| Solo["AgentMode.Solo 只读探索"]
    PlanFirst -->|"否"| Bias["bias_strategy(analyzed) 抬到模式形态下界"]
    Bias --> CostGate{"成本闸通过?"}
    CostGate -->|"是"| Swarm["AgentMode.Cluster / ExpertTeam 蜂群"]
    CostGate -->|"否"| DualLeader["AgentMode.DualLeader 双领队"]
    Swarm --> End(["交付执行"])
    DualLeader --> End
    Solo --> End
    Ask --> End
    LLMResolve --> End
```

**图表来源**
- [classifier.rs:120-180](file://core/src/intent/classifier.rs#L120-L180)
- [intent_election.rs:201-360](file://core/src/agent/intent_election.rs#L201-L360)
- [mode_route.rs:1-120](file://core/src/gateway/mode_route.rs#L1-L120)

### 五档运行模式与编排入口

`ModeKind`（plan / agent / ensemble / bloom / omni-transcend）是派生的运行时执行档位，由 `from_user_mode` 从 3×3 用户模式推导，控制工具可用性与审批行为。`mode_route()` 把五档模式一一映射为编排内核的入口形态 `ModeRoute`，这是单一事实源：

| 运行时模式 | 编排入口 | 策略标签 | 允许写操作 | 形态偏置下界 |
| --- | --- | --- | --- | --- |
| Plan | PlanFirst | PlanFirst | 否 | AgentMode.Solo |
| Agent | Direct | Direct | 是 | 保持分析结果 |
| Ensemble | MultiCandidate | MultiCandidate | 是 | AgentMode.ExpertTeam |
| Bloom | DeepParallel | DeepParallel | 是 | AgentMode.DualLeader（下界） |
| OmniTranscend | OmniSpectrum | OmniSpectrum | 是 | AgentMode.Cluster |

其中 `PlanFirst` 拒绝写类动作，其余放行；`DeepParallel` 只做下界抬升（低于 `DualLeader` 的抬上来，更高的 `ExpertTeam`/`Cluster` 原样放行），从而让蜂群在 Bloom 下可达。`OmniSpectrum` 直接抬到 `Cluster`（最大形态）。`AgentMode.Pipeline`（交付流水线）优先于模式偏置，不被覆盖。五档两两互异的断言保证了模式切换一定产生可观测的编排差异。

**章节来源**
- [mode_route.rs:1-120](file://core/src/gateway/mode_route.rs#L1-L120)

## 详细组件分析

### 意图分类 → 意图选举 → 模式路由的时序

下面的时序图展示了从输入到最终编排决策的完整调用链。

```mermaid
sequenceDiagram
    participant Client as "调用方"
    participant C as "Classifier"
    participant NE as "need (CapabilityNeed)"
    participant IE as "IntentElection"
    participant MR as "ModeRoute"
    participant MD as "ModeKind"

    Client->>C: classify(text)
    C->>C: 遍历 rules 计算关键词/正则得分
    C-->>Client: ClassificationResult(intent, confidence, needs_llm)
    Note over C: 置信度 < 阈值 或 Unknown 时 needs_llm=true

    Client->>NE: derive_capability_need(request)
    NE-->>Client: CapabilityNeed(image/file/shell/network/3d/audio_video/irreversible)
    Client->>IE: elect_with_metrics(request, skills, tools, metrics)
    IE->>IE: 扫描技能与工具的 triggers 做重叠打分
    IE->>NE: covers(haystack, tokens)
    NE-->>IE: 能力面是否被覆盖
    IE-->>Client: ElectionResult(need, candidates, needs_clarification)

    Client->>MD: runtime_mode()
    MD-->>Client: ModeKind
    Client->>MR: mode_route(kind)
    MR-->>Client: ModeRoute(dispatch_entry, strategy_label, bias_strategy)
```

**图表来源**
- [classifier.rs:120-180](file://core/src/intent/classifier.rs#L120-L180)
- [need.rs:1-200](file://core/src/intent/need.rs#L1-L200)
- [intent_election.rs:201-400](file://core/src/agent/intent_election.rs#L201-L400)
- [mode_route.rs:1-120](file://core/src/gateway/mode_route.rs#L1-L120)

### 信任度模式与审批/撤销约束

`TrustLevel` 定义了三级信任记忆，按「工具 × 模式 × 会话」匹配：

| 档位 | 生命周期 | 落盘 | 撤销 | 语义 |
| --- | --- | --- | --- | --- |
| Low | 跨会话 | 是 | 随时撤销 | 记忆授权 |
| Medium | 仅当前会话 | 否 | 随会话结束失效 | 会话信任 |
| High | 跨会话 | 是 | 随时撤销 | 永久信任 |

`TrustStore` 中的 `TrustEntry` 除了 `level`、`tool`、`mode`、`session`、`granted_at_ms` 外，还记录了 `args_fingerprint`（规范化 JSON → SHA-256 → 前 16 字节 hex）与 `expires_at_ms`。`matches()` 按工具通配符 `*`、模式限定、会话匹配、过期时间、参数指纹逐层判定，**fail-closed**：未绑定指纹且查询方拿不出指纹时不放行。参数指纹采用字典序重建对象键，确保 `{a:1,b:2}` 与 `{b:2,a:1}` 算出相同指纹，避免因 `serde_json` 插入序不同而静默失效。

在模式层面，`BloomPrivileges`（别名 `EnsemblePrivileges`）声明 Bloom/Ensemble 下的特权：`auto_approve`（免确认）、`skip_permissions`（跳过预检）、`allowed_tools`（逗号白名单）、`max_concurrent_tools`、`auto_retry_failures`、`unrestricted_filesystem`、`allow_network_all`、`allow_shell_all`、`deep_dual_model`。默认值为温和态（免确认 + 全工具 + 网络放行，但不跳过预检、不放开水 shell 全放行），最大值对齐 MaxMode。这些特权**不绕过沙箱白名单**，只决定审批语义。

模式 `mode.get` 还会根据 `config.bloom.parallel_enabled` 决定是否把有效模式提升到 Bloom（运行时模式优先于静态配置），并把旧的 bloom/research/automation/safe/work 能力收编进强度档位，不再作为独立 UI 模式暴露。

**章节来源**
- [trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)
- [trust.rs:200-400](file://core/src/guard/trust.rs#L200-L400)
- [privileges.rs:1-159](file://core/src/mode/privileges.rs#L1-L159)
- [mode.rs:1-200](file://core/src/gateway/mode.rs#L1-L200)

### 意图选举的打分与澄清判定流程

```mermaid
flowchart TD
    Entry(["elect_with_metrics"]) --> Lower["lowercased request"]
    Lower --> Need["derive_capability_need"]
    Need --> SkillScan["扫描技能 descriptors 做触发词重叠"]
    SkillScan --> ToolScan["扫描工具 descriptors 做触发词重叠"]
    ToolScan --> Sort["按 score 降序、name 升序稳定排序"]
    Sort --> Haystack["capability_haystack 合并技能/工具名与别名"]
    Haystack --> Unrev{"irreversible_action?"}
    Unrev -->|"是"| ClIrrev["needs_clarification = irreversible_action"]
    Unrev -->|"否"| Ambig{"ambiguous_targets?"}
    Ambig -->|"是"| ClAmbig["needs_clarification = ambiguous_targets"]
    Ambig -->|"否"| Cov{"capability_covered?"}
    Cov -->|"否"| ClUnavail["needs_clarification = capability_unavailable"]
    Cov -->|"是"| Done["needs_clarification = None"]
    ClIrrev --> Out(["返回 ElectionResult"])
    ClAmbig --> Out
    ClUnavail --> Out
    Done --> Out
```

**图表来源**
- [intent_election.rs:201-360](file://core/src/agent/intent_election.rs#L201-L360)
- [need.rs:1-200](file://core/src/intent/need.rs#L1-L200)

### 工具别名与触发词派生

`tool_descriptor(name)` 会把工具名本身、下划线/连字符/点分隔的词段，以及中文常见别名（如 `read_file` → 「读取文件」「查看文件」，`write_file`/`append_file` → 「写入文件」「保存文件」，`shell_exec`/`code_exec` → 「终端」「命令行」「执行命令」等）拼成 `triggers`，随后排序并去重。`capability_haystack` 把技能的 `name`、`triggers`、`tools` 与工具的 `name`、`triggers` 一起压平，再由 `covers` 判断某个 token 是否在 haystack 中。

**章节来源**
- [intent_election.rs:180-260](file://core/src/agent/intent_election.rs#L180-L260)

### 多策略收敛条件

`run_tool_loop_for_strategy` 每次循环检查模型的 `tool_calls`：若为空说明模型已给出最终文本，直接返回完成；否则执行工具并观察结果，累计最多 8 轮。同时，每轮的 `disclosure_catalog` 会从注册表取全量工具描述，并把本次 `tool_defs` 中新增的定义补入，避免被锚定掉的工具搜索不到。当 `tool_defs.is_empty()` 时表示调用方要求纯文本（用作 selector 择优器），此时不进行工具发现。

**章节来源**
- [multi_strategy.rs:201-400](file://core/src/agent/multi_strategy.rs#L201-L400)

## 依赖关系分析

```mermaid
graph LR
    Classifier["classifier::Classifier"] --> Regex["regex::Regex"]
    RulesEngine["rules::RulesEngine"] --> IntentType["intent::classifier::IntentType"]
    RulesEngine --> SerdeYaml["serde_yaml"]
    Need["need::CapabilityNeed"] --> Regex
    IntentRouter["router::IntentRouter"] --> ClassificationResult["classifier::ClassificationResult"]
    IntentElection["intent_election"] --> Need
    IntentElection --> ElectionMetrics["ElectionMetrics trait"]
    MultiStrategy["multi_strategy"] --> ToolCycle["tool_cycle::ToolCycle"]
    MultiStrategy --> ModelRouter["model::router::ModelRouter"]
    MultiStrategy --> ModeRuntime["mode::runtime_mode"]
    ModeRoute["mode_route::ModeRoute"] --> ModeKind["mode::ModeKind"]
    ModeKind --> Spec["spec::builtin::for_kind"]
    TrustStore["guard::trust::TrustStore"] --> Sha256["sha256"]
    Privileges["privileges::BloomPrivileges"] --> Default["Default trait"]
```

**图表来源**
- [classifier.rs:1-20](file://core/src/intent/classifier.rs#L1-L20)
- [rules.rs:1-20](file://core/src/intent/rules.rs#L1-L20)
- [intent_election.rs:1-20](file://core/src/agent/intent_election.rs#L1-L20)
- [multi_strategy.rs:1-30](file://core/src/agent/multi_strategy.rs#L1-L30)
- [mode_route.rs:1-20](file://core/src/gateway/mode_route.rs#L1-L20)
- [trust.rs:1-20](file://core/src/guard/trust.rs#L1-L20)

### intent 相关配置的跨组件传递路径

| 配置项 | 上游来源 | 下游消费者 | 作用 |
| --- | --- | --- | --- |
| `memory` | `persistence::config::Config` | `IntentContext.config`、`mode` 规格快照 | 会话级能力与记忆资源 |
| `skills` | `gateway::skills` / 技能注册表 | `intent_election` 的 `SkillDescriptor` | 技能名、触发词、工具声明 |
| `log` | `Config` | `tracing`、`event_if_enabled` | 选举事件载荷的采集 |

具体链路：

1. `IntentContext::new()` 接收 `Args` 与 `Config`，后者携带应用级配置（含 memory、log 相关项）；
2. `rules.rs` 的 `RuleContext` 携带 `intent`、`file`、`text`，供 `RulesEngine.evaluate()/trigger()` 求值；
3. `intent_election.elect_with_metrics()` 注入 `ElectionMetrics`，把外部账本的 `historical_success_rate` 与 `relative_cost` 接入打分；
4. `mode.rs` 的 `mode_get` 从 `Config::load()` 读取 `bloom.parallel_enabled` 决定有效模式，并从 `spec::builtin::for_kind` 生成 catalog；
5. `multi_strategy.ToolLoopBackend` 通过 `crate::mode::runtime_mode()` 获取当前模式，构建 `SessionToolFace` 与 `ToolDisclosure`，把策略视角与门控矩阵对齐。

**章节来源**
- [router.rs:20-50](file://core/src/intent/router.rs#L20-L50)
- [intent_election.rs:1-60](file://core/src/agent/intent_election.rs#L1-L60)
- [mode.rs:20-80](file://core/src/gateway/mode.rs#L20-L80)

## 性能考量

- **意图分类**：`classify()` 对所有规则的关键词做 `contains` 子串匹配，复杂度为 O(Rules × Keywords × Len)，规则数量固定且很小，开销可忽略；`needs_llm` 分支只在低置信度或 `Unknown` 时触发。
- **规则引擎**：`evaluate()` 与 `trigger()` 线性扫描规则列表，条件求值包含一次 regex 编译（glob 转换后缓存），属于一次性开销。
- **意图选举**：`capability_haystack` 构建 haystack 为 O(Skills + Tools)，打分阶段每个候选做一次字符串包含匹配；评分常数因子极小，且不读全局状态。
- **多策略并行**：各策略通过 `tokio::join!` 真正并行，失败策略只丢自身结果；择优器只在候选数 > 1 且显式传入时才调用。
- **信任匹配**：`matches()` 对每条 `TrustEntry` 做轻量比较；参数指纹用 SHA-256 前 16 字节，避免明文落地。

[本节为通用指导，不引用具体源码]

## 故障诊断指南

### 规则未命中

**现象**：用户输入没有触发任何规则，`rules` 为空或 `evaluate()` 返回空动作。

**排查步骤**：
1. 检查 `RuleMode`：`Requested` 与 `Manual` 模式下 `evaluate()` 不会自动返回动作，`trigger()` 才会处理 `Manual`；
2. 检查 `RuleCondition`：`FilePattern` 若不带 `*`/`?` 会走 `contains` 子串匹配，否则转正则；确认文件名大小写与实际路径一致（代码里已统一转小写）；
3. 检查 `KeywordMatch`：匹配是小写子串匹配，确认关键词与输入文本的小写形式确实重合；
4. 检查 `And`/`Or` 组合是否导致条件过严。

**章节来源**
- [rules.rs:90-200](file://core/src/intent/rules.rs#L90-L200)

### 意图误判

**现象**：`classify()` 返回了错误的 `IntentType`，或该高亮的徽章不正确。

**排查步骤**：
1. 查看 `default_rules()` 中的 `keywords` 与 `patterns`：关键词命中是**子串匹配**，切勿放入裸 `write a`/`make`/`implement` 以免误吞现有用例；
2. 注意 `Build` 的规则注释指出词表最多只能加到 13，否则会稀释中文命中使总分跌破 0.6；
3. 置信度阈值默认 0.6，可通过环境变量 `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` 调整（合法范围 0.0–1.0，否则回退）；
4. 若置信度低于阈值，`needs_llm = true`，会被路由到 `Fallback` 处理器而不是 `Unknown` 分支；
5. `IntentType::task_label()` 会映射到中文标签，确认 `Refactor|Build` 都显示为「编码」、`Question|Unknown` 显示为「对话」。

**章节来源**
- [classifier.rs:120-180](file://core/src/intent/classifier.rs#L120-L180)
- [classifier.rs:200-380](file://core/src/intent/classifier.rs#L200-L380)

### 信任度旋钮不生效

**现象**：设置了 `low`/`medium`/`high` 信任档位后，高风险动作仍反复弹出确认卡。

**排查步骤**：
1. 确认 `TrustLevel.persists()`：只有 `Low`/`High` 落盘，`Medium` 仅内存会话，重启即消失；
2. 检查 `TrustEntry.matches()` 的匹配链：工具必须为 `*` 或完全相等；模式必须精确匹配（或条目未限定模式）；`Medium` 必须与会话一致；过期时间未到；
3. 参数指纹问题：若条目绑定了 `args_fingerprint` 而查询方传入了 `None`，结果为**不放行**。这是设计上的安全约定——无法证明是同一参数形态就不放行；
4. 检查 `expires_at_ms`：到期后回到 0-确认（fail-closed），并非继续宽松；
5. 检查 `BloomPrivileges.auto_approve`：Bloom 下免确认由它控制，但**不影响**信任条目匹配，二者正交；
6. 检查模式限定：条目 `mode == Some(...)` 且与实际运行时模式不一致时会静默不命中。

**章节来源**
- [trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)
- [trust.rs:200-400](file://core/src/guard/trust.rs#L200-L400)
- [privileges.rs:60-120](file://core/src/mode/privileges.rs#L60-L120)

### 意图选举未按预期排序

**现象**：`candidates` 的 ordering 不符合预期，注入的历史成功率没起作用。

**排查步骤**：
1. 确认已使用 `elect_with_metrics()` 而非 `elect()`（后者硬编码 `NeutralMetrics`，两项均为 0.5）；
2. 检查 `CandidateMetrics.historical_success_rate` 与 `relative_cost` 是否被正确 `clamp(0.0, 1.0)`；
3. 打分三项权重固定：触发词 0.4、历史成功率 0.4、成本 0.2；同分时按 name 升序、kind 升序稳定排序；
4. 确认 `feature_enabled()` 开关（`MARGUERITE_FEATURE_INTENT_ELECTION`）是否开启，关闭时不应产生事件，但选举本身仍会执行；
5. 检查 `needs_clarification` 是否提前终止了后续决策：不可逆 → 歧义 → 能力不可用，三者只要命中一项就会返回澄清原因。

**章节来源**
- [intent_election.rs:201-360](file://core/src/agent/intent_election.rs#L201-L360)
- [intent_election.rs:1-60](file://core/src/agent/intent_election.rs#L1-L60)

### 模式切换后行为无变化

**现象**：前端 `mode.switch` 后，行为与切换前一致。

**排查步骤**：
1. 确认 `mode_route()` 返回的是互异路由，断言覆盖「五档两两互异」与「strategy_label 五档互异」；
2. 确认 `PlanFirst` 的 `allows_write()` 为 false，其它为 true —— 写类动作在 Plan 下被拒；
3. 确认 `bias_strategy` 对 `Pipeline` 不覆盖；
4. 确认 `DeepParallel` 只做下界抬升，不会压制更高的 `ExpertTeam`/`Cluster`；
5. 确认 `mode.get` 的 `effective_kind` 已考虑 `config.bloom.parallel_enabled`（运行时优先于静态配置）。

**章节来源**
- [mode_route.rs:1-120](file://core/src/gateway/mode_route.rs#L1-L120)
- [mode.rs:20-80](file://core/src/gateway/mode.rs#L20-L80)

## 结论

本子系统以「规则先行、LLM 兜底」的分层设计，实现了意图识别与信任度模式的解耦：

- `classifier.rs` 用规则+正则在极低开销下完成高频意图识别，并以 `needs_llm` 把模糊情况交给 LLM；
- `rules.rs` 提供用户可定制的 Always/Requested/Manual 规则系统，支持 And/Or 组合与文件 glob 匹配；
- `intent_election.rs` 以纯规则、零 LLM、零时钟的确定性打分（触发词 0.4 + 历史 0.4 + 成本 0.2）产出能力需求画像与候选排序，并提供仅三值的 `needs_clarification` 澄清信号；
- `mode_route.rs` 与 `mode/mod.rs` 把五档运行模式映射为互异的编排入口形态，PlanFirst 拒绝写、DeepParallel 做下界抬升、OmniSpectrum 直达 Cluster，保障模式切换必然产生可观测差异；
- `trust.rs` 的三级信任（Low/Medium/High）按工具×模式×会话×参数指纹精确匹配，Fail-Closed 保证安全边界不受特权影响。

整体链路「意图分类 → 意图选举 → 信任度模式 → 编排模式选择」确保了同一条指令既能准确落到 solo 的单 Agent 审批路径，也能在 Bloom/OmniTranscend 下通过成本闸升入 swarm 的扇出形态。

[本节为总结性陈述，不引用具体源码]