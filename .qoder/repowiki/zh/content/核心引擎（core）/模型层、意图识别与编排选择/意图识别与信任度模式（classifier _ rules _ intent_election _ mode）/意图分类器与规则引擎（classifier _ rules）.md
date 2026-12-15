# 意图分类器与规则引擎（classifier / rules）

<cite>
**本文档引用的文件**
- [core/src/intent/mod.rs](file://core/src/intent/mod.rs)
- [core/src/intent/classifier.rs](file://core/src/intent/classifier.rs)
- [core/src/intent/rules.rs](file://core/src/intent/rules.rs)
- [core/src/intent/router.rs](file://core/src/intent/router.rs)
- [core/src/skills/registry.rs](file://core/src/skills/registry.rs)
- [core/src/skills/mod.rs](file://core/src/skills/mod.rs)
- [core/src/skills/engine.rs](file://core/src/skills/engine.rs)
- [core/tests/third_party_integration.rs](file://core/tests/third_party_integration.rs)
</cite>

## 目录

1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 简介

本文件系统梳理意图识别子系统前半段实现，聚焦 `core/src/intent` 下的三类代码：

| 目标 | 位置 | 职责 |
|---|---|---|
| 轻量本地分类器 | `core/src/intent/classifier.rs` | 基于关键词、正则与权重打分，把自然语言指令映射到 `IntentType` |
| 用户规则引擎 | `core/src/intent/rules.rs` | 通过 YAML 声明 `RuleCondition` 与 `RuleAction`，支持 `Always` / `Requested` / `Manual` 三种执行模式 |
| 路由与上下文 | `core/src/intent/router.rs` | 提供 `IntentContext`、`IntentOutput`，按 `ClassificationResult.intent` + 处理器优先级选择执行器，并提供兜底回退 |

该子系统的输入是用户指令文本；中间输出是候选意图和置信度；下游据此决定是否继续调用 LLM 消歧，或直接交给已注册的处理器。技能清单位于 `skills` 目录，其中每个技能以 `intent` 字段声明可匹配的关键词，并通过 `SkillRegistry::register_batch_ranked` 完成拓扑与 rank 排序后注入。

需要说明的是：当前代码属于“规则 + 关键词”的本地判定层，没有直接暴露 `EmbeddingProvider` 或语义向量 API；语义特征目前由下游上游流程负责传入，分类器自身只消费字符串文本与内置规则。这一点在后续文档中将明确区分。

## 项目结构

```mermaid
graph TB
    subgraph "意图模块"
        IntentMod["core/src/intent/mod.rs"]
        Classifier["core/src/intent/classifier.rs"]
        Rules["core/src/intent/rules.rs"]
        Router["core/src/intent/router.rs"]
    end

    subgraph "技能系统"
        SkillMod["core/src/skills/mod.rs"]
        Registry["core/src/skills/registry.rs"]
        Engine["core/src/skills/engine.rs"]
    end

    TestIntegration["core/tests/third_party_integration.rs"]

    SkillMod --> Registry
    SkillMod --> Engine
    IntentMod --> Classifier
    IntentMod --> Rules
    IntentMod --> Router
    Router --> Classifier
    Rules --> Classifier
    Engine --> Registry
    Registry --> Router
    TestIntegration --> Registry
```

**图表来源**
- [core/src/intent/mod.rs:1-21](file://core/src/intent/mod.rs#L1-L21)
- [core/src/intent/classifier.rs:1-120](file://core/src/intent/classifier.rs#L1-L120)
- [core/src/intent/rules.rs:1-120](file://core/src/intent/rules.rs#L1-L120)
- [core/src/intent/router.rs:1-100](file://core/src/intent/router.rs#L1-L100)
- [core/src/skills/registry.rs:1-115](file://core/src/skills/registry.rs#L1-L115)
- [core/src/skills/mod.rs:17](file://core/src/skills/mod.rs#L17)
- [core/src/skills/engine.rs:93-109](file://core/src/skills/engine.rs#L93-L109)
- [core/tests/third_party_integration.rs:23-170](file://core/tests/third_party_integration.rs#L23-L170)

### 入口导出

`core/src/intent/mod.rs` 统一暴露以下对外类型：

- `ClassificationRule`
- `Classifier`
- `ClassificationResult`
- `IntentType`
- `Rule`
- `RuleAction`
- `RuleCondition`
- `RuleContext`
- `RuleMode`
- `RulesEngine`
- `IntentContext`
- `IntentOutput`

旧版 `IntentRouter`、`IntentHandler` 仅在测试路径下可见；生产侧使用 `router.rs` 中的同名结构体与函数指针处理器注册表。

**章节来源**
- [core/src/intent/mod.rs:1-21](file://core/src/intent/mod.rs#L1-L21)

## 核心组件

### 分类器：`Classifier`

`Classifier` 是无状态的策略对象，包含：

- `rules: Vec<ClassificationRule>`
- `confidence_threshold: f64`

默认阈值由环境变量 `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` 决定：解析为 `f64` 并限制在 `[0.0, 1.0]`，非法值回退到 `0.6`。

#### 主要数据结构

| 类型 | 关键字段 | 用途 |
|---|---|---|
| `IntentType` | `Explain`、`Refactor`、`Build`、`Fix`、`Test`、`Doc`、`Commit`、`Search`、`Question`、`Unknown` | 本地意图类别，同时提供面向用户的 `task_label()` |
| `ClassificationRule` | `intent`、`keywords`、`patterns`、`weight` | 一条分类规则 |
| `ClassificationResult` | `intent`、`confidence`、`needs_llm` | 单条指令的分类结果 |

#### 分类算法

`classify(text)` 的处理顺序如下：

1. 将输入转小写。
2. 对每条规则分别计算 `intent_scores`：
   - 关键词命中数量除以词表长度得到 `keyword_ratio`。
   - 得分初始值为 `keyword_ratio × weight`。
   - 若该规则的正则列表非空且存在任一匹配，则额外加上 `weight × 0.3`，但不超过 `rule.weight`。
3. 合并相同 `intent` 的分数，取最高分作为最优意图。
4. 置信度截断为不超过 `1.0`。
5. 当置信度低于阈值，或最优意图为 `Unknown` 时，设置 `needs_llm = true`。

该设计把高频意图放在固定词表中，并用正则补偿英文自然序或更复杂的表述形式。创建类意图还特别保留领域名词，使单纯出现“游戏”“fps”的句子仍保持 `needs_llm = true`，从而交由 LLM 判断，而不是错误归入 `Unknown`。

#### 调用入口

分类入口是公共方法：

- `Classifier::new()`：加载内置规则，并使用阈值解析函数。
- `Classifier::with_rules(rules, confidence_threshold)`：完全自定义分类器。
- `Classifier::classify(&self, text: &str)`：返回 `ClassificationResult`。
- `Classifier::confidence_threshold()`：读取当前阈值。
- `Classifier::rules()`：用于调试时查看当前生效规则。

构造函数的源码路径见 [core/src/intent/classifier.rs:92-108](file://core/src/intent/classifier.rs#L92-L108)；主分类逻辑见 [core/src/intent/classifier.rs:114-197](file://core/src/intent/classifier.rs#L114-L197)。

```mermaid
flowchart TD
    Start(["进入 classify"]) --> Lower["把输入转为小写"]
    Lower --> Loop{"遍历 ClassificationRule"}
    Loop --> KeywordRatio["统计关键词命中数并计算 keyword_ratio"]
    KeywordRatio --> ScoreBase["score = keyword_ratio × weight"]
    ScoreBase --> RegexCheck{"正则是空<br/>且是否存在匹配？"}
    RegexCheck -->|"是"| AddRegex["score += weight × 0.3<br/>上限为 rule.weight"]
    RegexCheck -->|"否"| NextRule["记录 score"]
    AddRegex --> NextRule
    NextRule --> MoreRules{"还有规则？"}
    MoreRules -->|"是|Loop
    MoreRules -->|"否"| MaxIntent["按 intent 分组求最大分数"]
    MaxIntent --> Truncate["置信度截断为 1.0"]
    Truncate --> LlmCheck{"置信度小于阈值<br/>或意图是 Unknown？"}
    LlmCheck -->|"是|SetLLM["needs_llm = true"]
    LlmCheck -->|"否|Keep["保持 needs_llm = false"]
    SetLLM --> Result(["返回 ClassificationResult"])
    Keep --> Result
```

**图表来源**
- [core/src/intent/classifier.rs:114-197](file://core/src/intent/classifier.rs#L114-L197)

### 规则引擎：`RulesEngine`

`RulesEngine` 管理一组用户声明的 `Rule`，支持：

- `add_rule(rule)`
- `evaluate(ctx)`：评估所有 `Always` 与 `Requested` 规则
- `trigger(ctx)`：仅评估 `Manual` 规则
- `load(path)`：从 YAML 文件反序列化规则列表
- `save(path)`：持久化当前规则列表
- `rules()`：导出内部规则引用

#### 条件语法

`RuleCondition` 支持五类条件：

| 条件 | 字段含义 | 匹配行为 |
|---|---|---|
| `IntentMatch(IntentType)` | 检查当前意图是否与规则定义的意图相等 | 精确比较 |
| `FilePattern(String)` | 使用文件路径进行匹配 | 含 `*` 时转换为正则；否则做大小写不敏感子串匹配 |
| `KeywordMatch(Vec<String>)` | 检查用户输入是否包含任一关键词 | 全部按小写比较 |
| `And(Box, Box)` | 两个条件都必须满足 | 短路求值 |
| `Or(Box, Box)` | 至少一个条件满足 | 短路求值 |

`FilePattern` 中的 glob 转换由辅助函数完成，会把 `*` 变成 `.*`、`?` 变成单个字符、`.` 和 `\` 转义，并以 `^...$` 锚定整行，避免前缀误匹配。

#### 规则编译与缓存

当前 `RulesEngine` 不做编译期缓存：每次 `evaluate` 或 `trigger` 都会完整遍历规则列表，并对匹配的规则逐条评估 `RuleCondition`。文件路径的正则在匹配发生时才调用 `Regex::new`，因此频繁评估包含 glob 的文件模式会重复编译同一模式。这是值得后续优化的点。

#### 冲突消解策略

`RulesEngine` 不会自动删除冲突规则；它返回所有匹配动作，并按 `Vec<Rule>` 中的插入顺序产生结果。也就是说，多规则同匹配时的实际顺序取决于添加顺序。若上层需要确定性的优先级，应在添加阶段显式控制顺序，或在上游对 `Vec<RuleAction>` 再做排序。

这与 `IntentType` 名称优先、正则次之、通配符再次的设计不在同一个层面：

- `IntentType` 分类结果是单一枚举，不存在同类别内的两条不同表达式。
- 规则引擎的“冲突”表现为多个 `RuleAction` 被收集；当前接口没有提供“只保留最高优先级一条”的选择器。

**章节来源**
- [core/src/intent/rules.rs:1-120](file://core/src/intent/rules.rs#L1-L120)
- [core/src/intent/rules.rs:121-200](file://core/src/intent/rules.rs#L121-L200)
- [core/src/intent/rules.rs:201-255](file://core/src/intent/rules.rs#L201-L255)

### 路由与上下文

#### `IntentContext`

这是上游传给处理器的数据载体，包含：

- `text: String`
- `files: Vec<PathBuf>`
- `args: Args`
- `config: Config`

构造函数 `IntentContext::new(text, args, config)` 允许外部初始化；`files` 默认为空集合，供处理器根据关联文件调整提示词或工具链。

#### `IntentOutput`

处理器返回值，包含：

- `intent: IntentType`
- `result: String`
- `metadata: HashMap<String, String>`

#### 路由流程

`IntentRouter::route(result, ctx)`：

1. 如果 `result.needs_llm == true`，立即执行兜底处理器。
2. 按 `result.intent` 从 `mappings` 取出处理器列表。
3. 如果列表非空，按 `priority` 降序选出最高值处理器。
4. 如果没有可用处理器，回退到兜底处理器。
5. 兜底处理器未注册时，返回意图为 `Unknown`、结果为“没有注册的处理器”的成功响应。

```mermaid
sequenceDiagram
    participant Caller as "上游调用者"
    participant Classifier as "Classifier"
    participant Router as "IntentRouter"
    participant Handler as "已注册处理器"

    Caller->>Classifier: "classify(user_text)"
    Classifier-->>Caller: "ClassificationResult"
    Caller->>Router: "route(result, IntentContext)"
    Router->>Router: "检查 needs_llm"
    alt "需要 LLM 消歧"
        Router->>Router: "execute_fallback"
        Router-->>Caller: "IntentOutput"
    else "不需要 LLM 消歧"
        Router->>Router: "按 intent 取处理器列表"
        alt "存在处理器"
            Router->>Router: "按 priority 选出最高项"
            Router->>Handler: "执行 handler(ctx)"
            Handler-->>Router: "IntentOutput"
        else "无处理器"
            Router->>Router: "execute_fallback"
        end
        Router-->>Caller: "IntentOutput"
    end
```

**图表来源**
- [core/src/intent/router.rs:82-160](file://core/src/intent/router.rs#L82-L160)
- [core/src/intent/router.rs:161-200](file://core/src/intent/router.rs#L161-L200)

**章节来源**
- [core/src/intent/router.rs:1-100](file://core/src/intent/router.rs#L1-L100)
- [core/src/intent/router.rs:161-492](file://core/src/intent/router.rs#L161-L492)

## 架构总览

意图识别的前半段由三层协作构成：

1. **本地意图分类层**：`Classifier` 对文本做关键词、正则与权重的快速打分，得到唯一 `IntentType` 及置信度。
2. **用户规则引擎层**：`RulesEngine` 根据 `RuleCondition` 生成配置变更、技能调用、提示注入或警告日志等 `RuleAction`。
3. **路由层**：`IntentRouter` 把 `ClassificationResult` 转换为 `IntentOutput`，并在 `needs_llm` 或无处理器时进入兜底。

```mermaid
classDiagram
    class IntentType {
        "Explain"
        "Refactor"
        "Build"
        "Fix"
        "Test"
        "Doc"
        "Commit"
        "Search"
        "Question"
        "Unknown"
        "+task_label() string"
    }

    class ClassificationRule {
        "intent : IntentType"
        "keywords : Vec~String~"
        "patterns : Vec~Regex~"
        "weight : f64"
    }

    class ClassificationResult {
        "intent : IntentType"
        "confidence : f64"
        "needs_llm : bool"
    }

    class Classifier {
        "rules : Vec~ClassificationRule~"
        "confidence_threshold : f64"
        "+new() Self"
        "+with_rules(rules, threshold) Self"
        "+classify(text) ClassificationResult"
        "+confidence_threshold() f64"
        "+rules() ~[ClassificationRule]"
    }

    class Rule {
        "name : String"
        "description : String"
        "mode : RuleMode"
        "condition : RuleCondition"
        "action : RuleAction"
    }

    class RuleCondition {
        "IntentMatch"
        "FilePattern"
        "KeywordMatch"
        "And"
        "Or"
    }

    class RuleAction {
        "SetConfig"
        "RunSkill"
        "InjectPrompt"
        "LogWarning"
    }

    class RulesEngine {
        "rules : Vec~Rule~"
        "+add_rule(rule) void"
        "+evaluate(ctx) Vec~RuleAction~"
        "+trigger(ctx) Vec~RuleAction~"
        "+load(path) Result"
        "+save(path) Result"
        "+rules() ~[Rule]"
    }

    class IntentContext {
        "text : String"
        "files : Vec~PathBuf~"
        "args : Args"
        "config : Config"
    }

    class IntentOutput {
        "intent : IntentType"
        "result : String"
        "metadata : HashMap"
    }

    class IntentRouter {
        "mappings"
        "fallback"
        "+register(handler) void"
        "+set_fallback(handler) void"
        "+route(result, ctx) Result"
        "+load(path) Result"
        "+save(path) Result"
    }

    Classifier --> ClassificationRule : "使用"
    Classifier --> ClassificationResult : "返回"
    RulesEngine --> Rule : "管理"
    Rule --> RuleCondition : "引用"
    Rule --> RuleAction : "触发"
    IntentRouter --> ClassificationResult : "消费"
    IntentRouter --> IntentContext : "消费"
    IntentRouter --> IntentOutput : "返回"
```

**图表来源**
- [core/src/intent/classifier.rs:12-60](file://core/src/intent/classifier.rs#L12-L60)
- [core/src/intent/classifier.rs:62-108](file://core/src/intent/classifier.rs#L62-L108)
- [core/src/intent/rules.rs:15-120](file://core/src/intent/rules.rs#L15-L120)
- [core/src/intent/router.rs:20-100](file://core/src/intent/router.rs#L20-L100)

## 详细组件分析

### classifier.rs：意图分类实现

#### 类别与显示标签

`IntentType` 提供 `task_label()`，把底层意图映射为前端徽章使用的中文标签，例如 `Explain`、`Build`、`Refactor` 对应“代码讲解”或“编码”，`Search` 对应“检索”，`Question`、`Unknown` 对应“对话”。

#### 置信度阈值策略

默认阈值 `0.6` 由环境变量驱动。调低阈值可以让更模糊的指令继续走默认任务计划流程，减少不必要的 LLM 消歧；但也会增加误判风险。这是排查“总是掉进 LLM 消歧”的第一检查点。

#### 规则构建细节

内置规则集中在 `default_rules()` 中。需要注意：

- `Build` 规则的关键词注释说明，由于 `contains` 是子串匹配，不能放入太宽泛的短动词；否则会误判 `Test`、`Commit`、`Search`。
- 英文创建语句主要靠正则补位，英文句的 `needs_llm` 可能仍然为 `true`，属于有意设计而非缺陷。
- `Doc` 规则在 v3.3 扩入了“方案”“设计”“规划”“架构”“实施步骤”，因此仅含单个关键词的短句置信度下降明显，更多依赖阈值控制而非误分类。

#### 嵌入模型与语义向量

在当前仓库版本中，`Classifier` 本身不依赖任何 `EmbeddingProvider`，也没有语义向量参与打分。分类只依赖：

- 预置关键词列表
- 预编译正则
- `weight` 权重
- `confidence_threshold`

因此“意图误判 — 检查嵌入模型配置”这一排查维度在当前实现中不适用；相关语义扩展应放在上游意图选举模块。

**章节来源**
- [core/src/intent/classifier.rs:12-60](file://core/src/intent/classifier.rs#L12-L60)
- [core/src/intent/classifier.rs:62-120](file://core/src/intent/classifier.rs#L62-L120)
- [core/src/intent/classifier.rs:201-330](file://core/src/intent/classifier.rs#L201-L330)

### rules.rs：规则匹配与决策流水线

#### 规则生命周期

```mermaid
flowchart LR
    Load["load 读取 YAML"] --> Parse["serde_yaml 反序列化为 Vec~Rule~"]
    Parse --> Store["写入 rules 字段"]
    Store --> Evaluate["evaluate"]
    Store --> Trigger["trigger"]
    Evaluate --> FilterMode["过滤 Always 与 Requested"]
    Evaluate --> FilterCond["递归评估 RuleCondition"]
    FilterCond --> MapAction["映射为 RuleAction"]
    MapAction --> Actions(["返回 Vec~RuleAction~"])
```

**图表来源**
- [core/src/intent/rules.rs:95-160](file://core/src/intent/rules.rs#L95-L160)
- [core/src/intent/rules.rs:161-200](file://core/src/intent/rules.rs#L161-L200)
- [core/src/intent/rules.rs:201-255](file://core/src/intent/rules.rs#L201-L255)

#### 条件求值优先级

求值过程是先过滤 `mode`，再对 `condition` 递归求值，没有全局优先级字段。因此：

- 同一 `Vec<Rule>` 中，靠前添加的规则先出现在结果中。
- 多规则匹配不会产生“覆盖”效果，而是合并出多条 `RuleAction`。
- 若希望规则之间具备严格优先级，应在应用层维护有序列表，或对结果做一次排序后再消费。

#### FilePattern 的 glob 与正则

`pattern_for_glob` 将 glob 转为带起止锚点的正则，再配合 `Regex::is_match` 使用。由于每次匹配都可能重新构造正则，对于固定文件模式的重复调用存在重复编译成本。当前没有内存级缓存。

#### 示例验证点

`rules.rs` 的测试覆盖了以下路径：

- 基于 `IntentMatch(Fix)` 的动作产出。
- `FilePattern("*.rs")` 匹配 `.rs` 文件。
- `KeywordMatch` 匹配输入文本。
- `And` 与 `Or` 组合条件。
- `Always`、`Requested`、`Manual` 三种模式的行为差异。
- 保存与加载后的规则列表一致性。
- glob 转正则结果的边界。

**章节来源**
- [core/src/intent/rules.rs:1-120](file://core/src/intent/rules.rs#L1-L120)
- [core/src/intent/rules.rs:121-200](file://core/src/intent/rules.rs#L121-L200)
- [core/src/intent/rules.rs:201-472](file://core/src/intent/rules.rs#L201-L472)

### router.rs：结果聚合与兜底路径

路由器的关键契约如下：

| 场景 | 行为 |
|---|---|
| `needs_llm == true` | 直接调用 `execute_fallback` |
| 存在对应 `IntentType` 的处理器 | 按 `priority` 选最大值 |
| 没有处理器 | 调用 `execute_fallback` |
| 没有注册兜底处理器 | 返回 `IntentOutput{IntentType::Unknown, "没有注册的处理器"}` |

热加载逻辑通过 `last_path` 记住最后一次 `load` 的路径，`reload()` 可直接重载。值得注意的是，`load` 只恢复元数据，处理器函数指针必须重新 `register`，否则会调用“处理器未注册，请先调用 register”占位函数。

**章节来源**
- [core/src/intent/router.rs:20-100](file://core/src/intent/router.rs#L20-L100)
- [core/src/intent/router.rs:100-200](file://core/src/intent/router.rs#L100-L200)
- [core/src/intent/router.rs:201-492](file://core/src/intent/router.rs#L201-L492)

### skills 目录的技能清单与规则表关联

技能清单通过 `skill.rs` 对应的 manifest 结构注册，其中 `intent: Vec<String>` 是关键匹配字段。`SkillRegistry` 内部维护：

- `skills: HashMap<String, Arc<Skill>>`
- `intent_index: HashMap<String, Vec<String>>`

注册流程由 `register_batch_ranked` 主导，核心策略包括：

1. 批内名重复检测。
2. 按 `rank` 分组升序处理。
3. 组内按名字稳定排序。
4. 组内依赖做 Kahn 拓扑排序。
5. 跨 rank 时，更低 rank 必须先注入。
6. 失败时对已提交条目执行 `unregister` 回滚。

最终 `find_by_intent` 的结果按 `rank 升序 → rating 降序 → uses 降序` 排列，保证下游拿到的 JIT 候选优先级正确。

#### 技能关键词与意图匹配顺序

技能关键词不是由 `Classifier` 直接判断 `IntentType`；它们主要用于技能发现、索引与推荐排序：

- 每个技能的 `intent` 字段是一个关键词列表。
- 注册时会建立 `intent → skill name list` 的逆索引。
- `find_by_intent` 会根据这些关键词检索候选技能，然后按 `rank`、`rating`、`uses` 排序。

若上游想用技能关键词影响意图分类结果，需要在 `IntentContext` 上携带关键词或技能名，或在 `rules.rs` 中使用 `KeywordMatch` / `IntentMatch`。当前 `Classifier::classify` 只接受纯文本。

```mermaid
sequenceDiagram
    participant Loader as "技能加载器"
    participant Registry as "SkillRegistry"
    participant Index as "intent_index"
    participant Upstream as "上游意图选举"

    Loader->>Registry: "register_skill(skill)"
    Registry->>Index: "按 intent 关键词写入"
    Registry->>Registry: "写入 skills map"
    Loader->>Registry: "register_batch_ranked(batch)"
    Registry->>Registry: "按 rank 分组并拓扑排序"
    Registry-->>Loader: "实际注入顺序"
    Upstream->>Registry: "find_by_intent(query)"
    Registry-->>Upstream: "按 rank、rating、uses 排序的候选技能"
```

**图表来源**
- [core/src/skills/registry.rs:11-115](file://core/src/skills/registry.rs#L11-L115)
- [core/src/skills/registry.rs:116-220](file://core/src/skills/registry.rs#L116-L220)
- [core/src/skills/registry.rs:221-400](file://core/src/skills/registry.rs#L221-L400)

**章节来源**
- [core/src/skills/registry.rs:1-220](file://core/src/skills/registry.rs#L1-L220)
- [core/src/skills/registry.rs:221-400](file://core/src/skills/registry.rs#L221-L400)
- [core/src/skills/mod.rs:17](file://core/src/skills/mod.rs#L17)

### 完整数据流：从输入到候选意图序列

```mermaid
flowchart LR
    Input["用户指令文本"] --> Classify["Classifier.classify"]
    Classify --> Result["ClassificationResult"]
    Result --> Route["IntentRouter.route"]
    Route -->|needs_llm=true| Fallback["兜底处理器"]
    Route -->|已注册处理器| Handler["按 priority 最高的处理器"]
    Fallback --> Output["IntentOutput"]
    Handler --> Output
    Skills["SkillRegistry.find_by_intent"] --> Hint["技能候选列表"]
    Hint --> Context["IntentContext"]
    Context --> Route
    Context --> Handler
```

**图表来源**
- [core/src/intent/classifier.rs:114-197](file://core/src/intent/classifier.rs#L114-L197)
- [core/src/intent/router.rs:82-160](file://core/src/intent/router.rs#L82-L160)
- [core/src/skills/registry.rs:87-115](file://core/src/skills/registry.rs#L87-L115)

## 依赖关系分析

### 模块依赖方向

- `intent/mod.rs` 聚合三类实现。
- `classifier.rs` 只依赖正则与序列化基础类型。
- `rules.rs` 依赖 `classifier::IntentType`，实现规则与意图的交叉。
- `router.rs` 依赖 `classifier::{ClassificationResult, IntentType}` 以及上层 `Args`、`Config`。
- `skills/registry.rs` 独立管理技能与 intent 关键词索引，不直接依赖分类器。
- `skills/engine.rs` 依赖 `SkillRegistry` 和 `router::IntentContext`，用技能执行上下文渲染 prompt。

```mermaid
graph LR
    IntentMod --> Classifier
    IntentMod --> Rules
    IntentMod --> Router
    Rules --> Classifier
    Router --> Classifier
    Engine --> Registry
    Engine --> Router
    Registry -.->|"intent 关键词索引"| Router
```

**图表来源**
- [core/src/intent/mod.rs:10-21](file://core/src/intent/mod.rs#L10-L21)
- [core/src/intent/rules.rs:8](file://core/src/intent/rules.rs#L8)
- [core/src/intent/router.rs:10](file://core/src/intent/router.rs#L10)
- [core/src/skills/engine.rs:13](file://core/src/skills/engine.rs#L13)
- [core/src/skills/engine.rs:16](file://core/src/skills/engine.rs#L16)

**章节来源**
- [core/src/intent/mod.rs:1-21](file://core/src/intent/mod.rs#L1-L21)
- [core/src/intent/classifier.rs:1-12](file://core/src/intent/classifier.rs#L1-L12)
- [core/src/intent/rules.rs:1-12](file://core/src/intent/rules.rs#L1-L12)
- [core/src/intent/router.rs:1-20](file://core/src/intent/router.rs#L1-L20)
- [core/src/skills/engine.rs:1-20](file://core/src/skills/engine.rs#L1-L20)

## 性能考量

| 环节 | 复杂度特征 | 优化建议 |
|---|---|---|
| `Classifier::classify` | `O(R × K + R × M)`，`R` 为规则数，`K` 为平均关键词数，`M` 为正则数量 | 规则较少时成本可忽略；高频服务可在进程启动时预编译所有 `patterns`，当前已在 `ClassificationRule` 中持有 `Vec<Regex>` |
| 阈值解析 | 仅在构造时读取环境变量一次 | 无需进一步优化 |
| `RulesEngine::evaluate` | `O(N × C)`，`N` 为规则数，`C` 为条件求值代价 | 对静态 `FilePattern` 引入内存缓存；对高频规则做命中缓存 |
| `FilePattern` glob | 每次匹配可能新建 `regex::Regex` | 对稳定 glob 模式加 `HashMap<pattern, CompiledRegex>` |
| `SkillRegistry::register_batch_ranked` | 批内重名 O(1)、group 拓扑 O(V+E)、排序 O(G log G) | 批量注册时尽量避免重复创建大技能描述；失败路径已有 `rollback` |
| `SkillRegistry::find_by_intent` | 按 `rank`、`rating`、`uses` 三元排序 | 对热点查询可建立二次索引，如 `intent_query -> sorted candidate ids` |

当前分类器没有引入 LLM 调用，也不存在网络请求开销；真正可能成为瓶颈的是上游 LLM 消歧和技能 prompt 渲染，不在本节的代码范围内。

**章节来源**
- [core/src/intent/classifier.rs:92-120](file://core/src/intent/classifier.rs#L92-L120)
- [core/src/intent/classifier.rs:201-330](file://core/src/intent/classifier.rs#L201-L330)
- [core/src/intent/rules.rs:161-255](file://core/src/intent/rules.rs#L161-L255)
- [core/src/skills/registry.rs:116-220](file://core/src/skills/registry.rs#L116-L220)

## 故障排查指南

### 一、规则未命中

常见原因及处理：

| 现象 | 检查项 | 处理方法 |
|---|---|---|
| 规则完全不触发 | `trigger_word` 拼写与 `KeywordMatch` 中的关键词不一致 | 对比 YAML 中的 `condition.KeywordMatch` 与真实输入的小写形式 |
| 规则命中但没有动作 | `Rule.mode` 不是 `Always` 或 `Requested` | 确认 `evaluate` 不会执行 `Manual` 规则 |
| 文件规则不匹配 | `FilePattern` 缺少 `*`，导致走了子串匹配分支 | glob 模式需显式使用 `*`，如 `*.rs` |
| 动态规则修改后未生效 | 只修改了磁盘文件，未 `load` 或 `reload` | 调用 `RulesEngine::load` 或对应宿主的重载接口 |
| 规则生效顺序异常 | 期望第一条规则拦截，却执行了第二条 | 控制 `add_rule` 顺序，或在上游对 `Vec<RuleAction>` 排序 |

### 二、意图误判

| 现象 | 检查项 | 处理方法 |
|---|---|---|
| 创建型请求被误判为文档 | `Doc` 规则新增“设计”“规划”“架构”后稀释严重 | 提升 `Build` 规则权重或补充正则，降低关键词总量 |
| 普通英文创建句落入 `Unknown` | 中文命中关键词较多，英文只命中正则 | 保持当前“英文进入 `needs_llm=true` 交由 LLM 判断”的设计；不要盲目下调阈值 |
| 总是强制进入 LLM 消歧 | `confidence_threshold` 过低 | 调整环境变量 `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` |
| 分类结果与预期一致但下游走兜底 | `IntentRouter` 没有为该 `IntentType` 注册处理器 | 通过 `IntentRouter::register` 补齐处理器 |
| 认为嵌入模型影响了分类 | 当前 `Classifier` 不使用 `EmbeddingProvider` | 检查上游意图选举；本层只接收文本 |

### 三、常见问题定位路径

1. **先看分类结果**：打印 `ClassificationResult.intent` 和 `confidence`。
2. **再看 `needs_llm`**：为 `true` 时一定是阈值或 `Unknown` 分支。
3. **再看路由器**：`route` 首先判断 `needs_llm`，然后查找 `mappings[result.intent]`。
4. **最后看兜底**：没有处理器时会返回 `IntentOutput{IntentType::Unknown, "没有注册的处理器"}`。
5. **检查技能索引**：若希望技能参与候选，确认 `SkillRegistry::intent_index` 中有对应关键词。

### 四、调试信息

仓库当前代码没有在本文件中定义专用的 tracing 事件名；可观察的关键调试点包括：

- `Classifier::classify` 中 `intent_scores` 的键值增长。
- `Classifier::confidence_threshold()` 的实际解析值。
- `RulesEngine::evaluate` 返回的 `Vec<RuleAction>` 长度与顺序。
- `RulesEngine::load` 返回的错误消息，常用于诊断 YAML 结构不正确。
- `RulesEngine::trigger` 是否遗漏了 `Manual` 模式的规则。
- `IntentRouter::route` 是否进入了兜底分支。
- `SkillRegistry::register_batch_ranked` 的报错信息，常用于诊断依赖缺失、环、重复注册或 rank 倒置。

排查示例参考 `core/tests/third_party_integration.rs` 中构造 `SkillRegistry` 并检查注册行为的写法，便于在不跑全量测试的前提下验证技能注册顺序。

**章节来源**
- [core/src/intent/classifier.rs:92-120](file://core/src/intent/classifier.rs#L92-L120)
- [core/src/intent/classifier.rs:114-197](file://core/src/intent/classifier.rs#L114-L197)
- [core/src/intent/classifier.rs:201-330](file://core/src/intent/classifier.rs#L201-L330)
- [core/src/intent/rules.rs:161-200](file://core/src/intent/rules.rs#L161-L200)
- [core/src/intent/router.rs:100-200](file://core/src/intent/router.rs#L100-L200)
- [core/tests/third_party_integration.rs:23-170](file://core/tests/third_party_integration.rs#L23-L170)

## 结论

意图识别的前半段采用“轻量本地规则 + 可扩展用户规则 + 确定性路由”的组合方式。分类器负责快速、无 LLM 依赖的高频意图判断；规则引擎负责在上下文中附加策略动作；路由器负责把分类结果转换为处理器调用，并在需要时回退到兜底。

对于未来增强，值得重点关注三点：

1. **嵌入能力接入**：当前分类器不消费语义向量。若上层需要语义特征，建议先在 `IntentContext` 中增加可选的语义描述，再决定是在 `classify` 内加权，还是放在 upstream 意图选举中合并。
2. **规则优先级缓存**：`FilePattern` 的 glob 正则、规则评估顺序和冲突消解都尚未形成稳定的强约束；如需强优先级，应在 `Rule` 上引入显式字段，并增加编译期校验。
3. **技能意图索引扩展**：技能关键词目前主要用于技能发现与排序；若要直接影响分类结果，需在上游把 `SkillRegistry::intent_index` 的搜索结果转化为分类打分因子，而不是绕过 `Classifier` 的直接文本匹配。