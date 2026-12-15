# 分词器与计费关联（tokenizer.rs）

<cite>
**本文引用的文件**   
- [tokenizer.rs](file://core/src/model/tokenizer.rs)
- [llm.rs](file://core/src/model/llm.rs)
- [session.rs](file://core/src/context/session.rs)
- [budget_ledger.rs](file://core/src/context/budget_ledger.rs)
- [tier.rs](file://core/src/model/tier.rs)
- [protocol.rs](file://core/src/gateway/protocol.rs)
- [program.rs](file://core/src/cli/program.rs)
</cite>

## 目录

1. [概述](#概述)
2. [项目结构定位](#项目结构定位)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 概述

`core/src/model/tokenizer.rs` 是 Marguerite Core 中「文本 → token 数」这条能力链的精确入口。它并不负责把消息拼成模型请求，也不决定调用哪一家 LLM；它的职责只有两件事：

- 在本地找到 DeepSeek 官方 `tokenizer.json`；
- 用 HuggingFace `tokenizers` 对一段已经渲染好的提示词文本做真实 BPE 计数，返回 token 数。

围绕这个入口，系统里还有另一条「估算路径」：按字符分类给 CJK 1.3 或 1.6、ASCII 0.25、空白 0.3 等系数累加并向上取整。两条路径共存是因为精确分词需要外部词表资源，而预算判断、压缩触发、窗口压力显示、KV 缓存评估等路径又不能因为资源缺失而失效——于是形成了「精确可用就精确、不可用就估算」的安全降级设计。

与计费关联的关键点是：token 数被写入会话上下文台账，用作窗口占用、压缩判定和预算剩余比例；Provider 侧每次返回的真实 `prompt_tokens` / `completion_tokens` / `total_tokens` 会被写回会话状态中的“真实观测下界”字段。分层档位（Flagship / Balanced / Turbo）各自带有一个每百万 token 输入/输出的成本上限；当剩余比例降到 20% 以下时，Flagship 会降档到 Balanced，降到 8% 以下时直接切到 Turbo。这些阈值全部集中在 `SessionBudget::downgrade_for_ratio`，调用方不应复制。

## 项目结构定位

```mermaid
graph TB
    A["业务调用<br/>网关 / CLI / 编排"] --> B["LLMClient.count_tokens()"]
    B --> C["model_family() 选择系数"]
    C --> D["token_estimate()"]
    E["上下文台账<br/>ContextLedger / SessionContext"] --> F["used_tokens()"]
    F --> G["pressure_tokens()"]
    H["真实 Provider 用量<br/>usage.prompt/completion/total"] --> I["provider_tokens"]
    G --> J["窗口压力与压缩决策"]
    I --> J
    K["SessionBudget"] --> L["remaining_ratio()"]
    L --> M["downgrade_for_ratio()"]
    M --> N["生效档位 Flagship/Balanced/Turbo"]
    O["tokenizer.rs"] --> P["count_exact()"]
    O --> Q["status()"]
    Q --> R["词表是否可用 + 实际路径"]
```

该图只表达代码模块之间的数据流向，不代表对外 API。

**图表来源**
- [tokenizer.rs:1-200](file://core/src/model/tokenizer.rs#L1-L200)
- [llm.rs:3059-3155](file://core/src/model/llm.rs#L3059-L3155)
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)
- [tier.rs:360-480](file://core/src/model/tier.rs#L360-L480)

**Section sources**
- [tokenizer.rs:1-200](file://core/src/model/tokenizer.rs#L1-L200)
- [llm.rs:3059-3155](file://core/src/model/llm.rs#L3059-L3155)
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)

## 核心组件

| 组件 | 位置 | 职责 |
| --- | --- | --- |
| 精确分词计数 | `core/src/model/tokenizer.rs` | 根据优先级定位 `deepseek-v3.json`，使用 HuggingFace `tokenizers` 返回真实 BPE token 数；失败时返回错误而不是假值 |
| 高精度 token 估算 | `core/src/model/llm.rs` | 按 ASCII、CJK、其他 Unicode 分类累加系数，再以模型族系数微调，向上取整 |
| 会话级 token 统计 | `core/src/context/session.rs` | 累计对话条目 token、工具开销 token，并保存最近一次 Provider 返回的真实 token 总量 |
| 窗口占用的多源合并 | `core/src/context/session.rs` | 返回“本地估算值与 Provider 真值中的较大者”，作为窗口压力唯一真源 |
| 预算对象与档位 | `core/src/model/tier.rs` | 以 token 量与美元量为双重上限，给出剩余比例、健康状态、降档建议 |
| 分层单价上限 | `core/src/model/tier.rs` | 为每个档位设置 `cost_per_m_in` 与 `cost_per_m_out`，用于模型档案准入检查 |
| Gateway 方法清单 | `core/src/gateway/protocol.rs` | 声明 `usage.status`、`usage.query`、`usage.daily`、`usage.cost`、`usage.budget.get/set` 等统计口径相关接口 |
| CLI JSON 输出 | `core/src/cli/program.rs` | 从会话消息中提取 `prompt_tokens`、`completion_tokens`、`total_tokens` 并提供 JSON 形态 |

**Section sources**
- [llm.rs:3059-3155](file://core/src/model/llm.rs#L3059-L3155)
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)
- [tier.rs:60-130](file://core/src/model/tier.rs#L60-L130)
- [protocol.rs:150-160](file://core/src/gateway/protocol.rs#L150-L160)
- [protocol.rs:552-563](file://core/src/gateway/protocol.rs#L552-L563)
- [program.rs:2300-2323](file://core/src/cli/program.rs#L2300-L2323)
- [program.rs:3366-3384](file://core/src/cli/program.rs#L3366-L3384)

## 架构总览

### 分词结果影响计费与控制流的链路

```mermaid
flowchart TD
    Start(["文本进入 Count 流程"]) --> TwoPaths{"是否已加载 DeepSeek 词表"}
    TwoPaths -->|"是"| Exact["count_exact() → BPE 真实分词"]
    TwoPaths -->|"否"| Estimate["token_estimate() 或 estimate_tokens_precise()"]
    Exact --> TokenCount["得到 token 数值"]
    Estimate --> TokenCount
    TokenCount --> SessionAccumulate["写入会话上下文 token 统计"]
    UsageReturn(["Provider 返回 usage"]) --> TrueLower["provider_tokens = total_tokens"]
    SessionAccumulate --> Pressure["pressure_tokens() 取两者最大值"]
    TrueLower --> Pressure
    Pressure --> WindowUsage["窗口占用百分比"]
    WindowUsage --> Budget["SessionBudget.remaining_ratio()"]
    Budget --> State["healthy / degraded / emergency / depleted"]
    State --> TierDowngrade["downgrade_for_ratio() 可能降至更低档"]
    TierDowngrade --> End(["生效档位进入路由选择"])
```

该流程图展示的是本仓库现有实现，不表示未来 API 契约。

**图表来源**
- [tokenizer.rs:98-146](file://core/src/model/tokenizer.rs#L98-L146)
- [llm.rs:3150-3177](file://core/src/model/llm.rs#L3150-L3177)
- [session.rs:209-221](file://core/src/context/session.rs#L209-L221)
- [tier.rs:395-480](file://core/src/model/tier.rs#L395-L480)

### 为什么存在两条 token 计数路径

精确路径由 `tokenizer.rs` 提供：它会依次尝试

1. 环境变量 `MARGUERITE_TOKENIZER`；
2. 托管目录 `%LOCALAPPDATA%\Marguerite\tokenizers\deepseek-v3.json`；
3. 可执行文件同级 `tokenizers/deepseek-v3.json`。

找不到则 `resolve_path()` 返回 `None`，`tokenizer()` 返回错误，`count_exact()` 最终向上传播错误。这种“失败明确”的设计让调用方能如实向外端标注“精确计数不可用”。

估算路径由 `llm.rs` 的 `token_estimate()` 与 `context::session.rs` 的 `estimate_tokens_precise()` 承担。前者面向具体 LLM Client，并对 Claude 家族乘以 0.95；后者面向上下文与压缩子系统，采用 CJK 1.6 token/字、ASCII 约 4 字符/token、空白约 0.3 token 的保守估算。注释明确说明：即使将来接入 tiktoken 风格按模型名查表的精确 tokenizer，当前也不能静默提高预算口径，以免在词表更差的模型上出现上下文溢出。

**Section sources**
- [tokenizer.rs:1-96](file://core/src/model/tokenizer.rs#L1-L96)
- [tokenizer.rs:98-146](file://core/src/model/tokenizer.rs#L98-L146)
- [llm.rs:3069-3155](file://core/src/model/llm.rs#L3069-L3155)
- [session.rs:1129-1176](file://core/src/context/session.rs#L1129-L1176)

## 详细组件分析

### tokenizer.rs：精确分词接口

#### 公开接口签名

| 函数 | 输入 | 返回 | 语义 |
| --- | --- | --- | --- |
| `pick_tokenizer_path` | `Option<&Path>` 环境变量路径、`Option<&Path>` 托管目录、`&Path` 可执行目录 | `Option<PathBuf>` | 纯函数，顺序挑选词表路径，便于单测注入 |
| `resolve_path` | 无 | `Option<PathBuf>` | 按环境变量、托管目录、安装目录三个候选解析出实际文件 |
| `count_exact` | `&str` 文本 | `Result<u64, String>` | 对已渲染提示词做 BPE 分词并返回 token 数 |
| `status` | 无 | `Value` | 暴露 `available`、`path`、`vocabFile`，以及不可用时的 `error` |

`count_exact()` 内部使用了 `add_special_tokens = false`，因为传入文本已经是模板渲染后的整段 prompt。如果在这里再次加入特殊标记，会把起止标记重复计入，造成 token 偏大。这是 CJK 文本与英文混合场景下计数异常的一个常见根因。

`tokenizer()` 是一个进程内静态缓存：`OnceLock<Result<...>>` 保证 7.5 MB 词表只会解析一次，且解析失败的原因也不会随后续请求变化。这样既避免了重复 I/O，也让诊断信息具备稳定性。

#### CJK 分词与 jieba-rs 的关系

需要注意：`core/src/model/tokenizer.rs` 并不直接使用 `jieba-rs`。它对中文、日文、韩文等非 ASCII 字符统一交给 DeepSeek 官方词表的 BPE 分段处理，因此不需要显式配置 CJK 分词词典。真正使用轻量分词逻辑的地方是其他模块：例如 `team::role_match` 的分词、`e::nlp` 的粗略 token、`memory::lexical` 的功能词过滤、以及沙箱命令参数切分。它们属于“规则匹配/安全校验”范畴，不是计费口径。

如果把 CJK 分词视为一个抽象概念，那么：

- **计费口径**：优先走 `count_exact()`，走不通就走估算；
- **检索/匹配口径**：走规则化 token；
- **Shell 安全口径**：走引号感知的命令切分。

三者不能互相代替。

#### 零依赖特征哈希与 fastembed 路径的精度差异

本次文档主要覆盖文本 token 计数与计费。涉及“特征嵌入”的另一组能力位于内存模块，其中既有依赖 fastembed 的嵌入路径，也有仅用本地哈希或索引的轻量路径。这两类路径的差异可以概括为：

| 维度 | FastEmbed 路径 | 零依赖哈希路径 |
| --- | --- | --- |
| 外部资源 | 需要下载并加载嵌入权重/词表 | 不引入额外模型资源 |
| 计算内容 | 将文本映射为向量空间表示 | 通常是对关键词或稳定子串做确定性哈希 |
| 用途 | 语义相似召回、跨语言弱通道 | 去重、索引键、快速判定 |
| 与 token 计数的关系 | 通常不直接影响计费 token；若下游将其视为输入文本再送 LLM，才会产生 token 消耗 | 一般不会产生模型调用，因而不增加 token 消费 |
| 精度含义 | “相似度”取决于词表和向量质量；不同版本权重可能带来漂移 | “相同文本 → 相同 hash”强一致，但相似语义不会相等 |
| 调试重点 | 权重版本、加载成功与否、向量维度、空向量 | 哈希碰撞、盐值变更、前后端 hash 一致性 |

因此，讨论“零依赖与 fastembed 在 token 精度上的差异”时，必须先把“精度”拆清楚：

1. **相似度精度**：FastEmbed 更强，但会受到词表版本、编码、停用词策略影响；
2. **计数精度**：与是否 embedding 无关，真正影响 token 数是文本在模型词表里的 BPE 分段结果；
3. **计费精度**：取决于 Provider 返回的实际 token，而不是前端或中间层自行构造的特征数组长度。

**图表来源**
- [tokenizer.rs:24-96](file://core/src/model/tokenizer.rs#L24-L96)
- [tokenizer.rs:98-146](file://core/src/model/tokenizer.rs#L98-L146)
- [llm.rs:3150-3177](file://core/src/model/llm.rs#L3150-L3177)

**Section sources**
- [tokenizer.rs:1-200](file://core/src/model/tokenizer.rs#L1-L200)

### token 用量如何写入 AgentState / SessionContext

Token 用量并不是单一字段，而是由多条口径共同构成：

| 字段 | 类型 | 更新来源 | 用途 |
| --- | --- | --- | --- |
| `entries[*].tokens` | u64 | 每条用户/助手消息按估算写入 | 对话主体 token |
| `overhead_tokens` | u64 | 工具入参与截断后的工具输出 | 非对话文本 token |
| `provider_tokens` | u64 | 真实 provider 响应中的 `total_tokens` | 窗口压力下界；压缩后清零 |
| `provider_tokens_at_ms` | Option<u64> | 与真实用量同帧 | 核对新鲜度 |
| `context_window` | u64 | 生效模型原始上下文窗口 | 已用除以窗口，得到真实占比 |
| `used_tokens()` | u64 | `sum(entries.tokens) + overhead_tokens` | 历史累计估算 |
| `pressure_tokens()` | u64 | `max(used_tokens(), provider_tokens)` | 压力判断唯一真源 |

特别注意 `overhead_tokens` 的边界：它**不包含**系统提示、工具 schema 或记忆召回文本；这些内容每轮恒定，不适合作为“累计增长项”。同时，工具输出在进入统计前会先经过上下文的 `truncate_for_context` 截断，从而保证统计数据与真正进入历史的字节一致。

**图表来源**
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)
- [session.rs:1129-1176](file://core/src/context/session.rs#L1129-L1176)

**Section sources**
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)

### 预算与计费：SessionBudget 与档位

`ModelTier` 有三个档位，每个档位的 `TierCaps` 都包含输入/输出每百万 token 成本上限：

| 档位 | 上下文窗口 | TTFT 预算 | 输入单价上限 | 输出单价上限 |
| --- | --- | --- | --- | --- |
| Flagship | 1,000,000 | 15,000 ms | 30.0 | 60.0 |
| Balanced | 65,536 | 3,000 ms | 3.5 | 16.0 |
| Turbo | 16,384 | 800 ms | 1.2 | 6.0 |

这里的 `cost_per_m_in` / `cost_per_m_out` 是“模型档案能否归属该档”的准入线，也是按档定价的参考线。一个模型的实际价格只要低于对应档位上限，就能通过 `accepts()`；拒绝时会逐项列出原因，包括上下文不足、TTFT 过慢、输入或输出单价超线、推理强度不够、流式不稳定及模态不支持。

`SessionBudget` 维护四元组：`tokens_cap`、`usd_cap`、`tokens_used`、`usd_used`。默认值是 200k token 与 $2.0，这是一个显式温和的安全预算，不会一上来就熔断。

| 剩余比例 | `BudgetState` | 行为 |
| --- | --- | --- |
| ≥ 20% | `healthy` | 正常 |
| < 20% | `degraded` | Flagship 建议降到 Balanced |
| < 8% | `emergency` | 非 high_value 请求降到 Turbo |
| ≤ 0% | `depleted` | 预算耗尽 |

**no early abort 的安全约束**体现在多处：

- 预算耗尽只能触发降档建议与熔断标记；
- 不得静默改变已选中的模型凭证；
- 损坏或缺字段的 `session_state.json` 必须回退默认安全值，而不是 panic 或继续写坏数据；
- `remaining_ratio()` 饱和累加、禁止负用量；
- `record_usage()` 用 `saturating_add` 与 `max(0.0)` 防止计数器越界。

`with_measured_snapshot()` 的存在非常重要：它明确指出 `tokens_used` / `usd_used` 在本仓库没有常规写入点，真实用量存在于 usage 台账，因此“生效预算”的四个数必须以台账为准。若跳过这一步，`remaining_ratio()` 会恒为 1.0，控制台可能展示“剩余 100%”，而预算降档永不触发。

**Section sources**
- [tier.rs:60-130](file://core/src/model/tier.rs#L60-L130)
- [tier.rs:181-253](file://core/src/model/tier.rs#L181-L253)
- [tier.rs:360-480](file://core/src/model/tier.rs#L360-L480)
- [tier.rs:540-570](file://core/src/model/tier.rs#L540-L570)

### LLMProvider::tokenizer() 与 fallback 逻辑

当前仓库中精确分词集中在 `core/src/model/tokenizer.rs`，而 LLM 客户端的公共 token 估算接口位于 `core/src/model/llm.rs` 的 `LLMClient::count_tokens()`。二者关系可以理解为：

1. 上层调用希望得到“这段消息大概有多少 token”，首选通用估算；
2. 对于 DeepSeek 模型，若本地能找到匹配的 `tokenizer.json`，则可改用 `count_exact()`；
3. 找不到词表时，`count_exact()` 返回错误，调用方应继续走估算；
4. 如果未来某个 provider 自带 tiktoken 风格的模型名字典，可以在 provider 层优先查表；仍然找不到时回退到统一的估算，最终仍不应抛出业务错误。

关键约束是：**fallback 必须保持估算可用性**。不要把“找不到 provider tokenizer”变成“无法估算”，更不能把估算失败当成模型调用失败。这也是为什么 `tokenizer.rs` 中所有失败都被包装成明确的错误字符串，而不是静默返回 0。

### CLI 与 gateway 中的 token 统计读取

CLI 在两种位置读取 token：

- 任务调用账本输出 `prompt_tokens`、`completion_tokens`、`total_tokens`，并在普通输出与 `--json` 形态中逐行打印；
- 会话缓存可读性命令 `cache ratio` 对会话消息重新计算 `total_tokens`，同时返回 `prefix_cacheable_ratio` 与 `stable_tokens`，在 `--json` 中同样返回这三项。

Gateway 协议声明中与计费相关的接口包括：

- `capability.router.usage`
- `usage.status`
- `usage.query`
- `usage.runLive`
- `usage.daily`
- `usage.cost`
- `usage.taskCost`
- `usage.budget.get`
- `usage.budget.set`
- `session.budget.get`
- `session.budget.set`
- `model.tier.get`
- `model.tier.set`
- `model.ledger`

这些方法构成前端与 TUI 获取“本次/每日/累计 token”与“当前预算”的统一通道。CLI 的 `--json` 输出遵循同样的结构化思路：字段完整、类型稳定、缺少时保留空位而不是抛错阻断。

**Section sources**
- [program.rs:2300-2323](file://core/src/cli/program.rs#L2300-L2323)
- [program.rs:3366-3384](file://core/src/cli/program.rs#L3366-L3384)
- [protocol.rs:150-160](file://core/src/gateway/protocol.rs#L150-L160)
- [protocol.rs:552-563](file://core/src/gateway/protocol.rs#L552-L563)

## 依赖关系分析

```mermaid
graph LR
    T["model/tokenizer.rs"] --> TF["HuggingFace tokenizers"]
    L["model/llm.rs"] --> LE["model_family()"]
    S["context/session.rs"] --> SE["entries + overhead_tokens"]
    S --> SV["provider_tokens"]
    SL["context/budget_ledger.rs"] --> PR["ProviderUsage"]
    SL --> RL["UsageReconciliation"]
    TI["model/tier.rs"] --> TB["SessionBudget"]
    TI --> TG["ModelTier + TierCaps"]
    P["gateway/protocol.rs"] --> PM["usage.* 方法清单"]
    CL["cli/program.rs"] --> CP["prompt/completion/total tokens"]
    L --> S
    TI --> CL
    CL --> P
```

该图描述运行时模块间的依赖方向，不表示 cargo 包依赖全貌。

**图表来源**
- [tokenizer.rs:1-200](file://core/src/model/tokenizer.rs#L1-L200)
- [llm.rs:3059-3155](file://core/src/model/llm.rs#L3059-L3155)
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)
- [budget_ledger.rs:15-64](file://core/src/context/budget_ledger.rs#L15-L64)
- [tier.rs:360-570](file://core/src/model/tier.rs#L360-L570)
- [protocol.rs:150-160](file://core/src/gateway/protocol.rs#L150-L160)
- [program.rs:2300-2384](file://core/src/cli/program.rs#L2300-L2384)

### 风险与耦合点

| 耦合面 | 现状 | 风险 | 缓解建议 |
| --- | --- | --- | --- |
| 精确词表与模型版本 | 固定 `deepseek-v3.json` | V3/V4/V5 词表切换后特殊 token 计数可能漂移 | `status()` 回传实际路径；升级时对比同一批测试文本 |
| 估算口径与预算口径 | `estimate_tokens()` 保守估算 | 太紧导致频繁压缩，太松可能压垮上下文 | 报告口径可用校准系数，但不修改预算阈值 |
| 双层 token 计数 | 会话估算 vs Provider 真值 | UI 显示压缩早于真实触发 | 压力读取强制使用 `pressure_tokens()` |
| 预算对象未写盘 | `record_usage()` 零调用者 | 真实用量只在台账 | 使用 `with_measured_snapshot()` 覆盖 |
| 批量并发计数 | 多次估算同一文本 | 计算量线性增长 | 对长 prefix 复用；对高频重复文本加进程内缓存 |

**Section sources**
- [tokenizer.rs:1-30](file://core/src/model/tokenizer.rs#L1-L30)
- [session.rs:1129-1176](file://core/src/context/session.rs#L1129-L1176)
- [tier.rs:469-480](file://core/src/model/tier.rs#L469-L480)

## 性能考虑

| 环节 | 复杂度 | 观察与建议 |
| --- | --- | --- |
| `estimate_tokens` | O(n)，字符级扫描 | 短文本很快；高频调用可考虑对稳定 prefix 做 hash 缓存 |
| `token_estimate` | O(n)，含 Unicode 分类 | 与模型族系数乘法常数很小，瓶颈仍在迭代 |
| `count_exact` | O(n) 外加 tokenizers 解析 | 词表由 `OnceLock` 全局缓存；单次 encode 的成本随文本长度增加 |
| `used_tokens()` | O(m)，遍历对话条目 | m 为消息行数；压缩前增长较快 |
| `pressure_tokens()` | O(m) 求和后比较 | 是唯一真源，应避免绕过 |
| `downgrade_for_ratio` | O(1) | 阈值集中定义，改动成本低 |

由于 `tokenizer.rs` 的词表使用 `OnceLock` 缓存，启动期的词表解析不会被重复触发；但在并发高的服务中，大量长文本同时进行 `count_exact()` 可能造成 CPU 热点。此时更适合把估算值放入前缀缓存，并用 provider 返回的真实 token 校对压力读数，而不是单纯提升词表解析频率。

## 故障排查指南

### token 计数偏大

可能原因包括：

1. `count_exact()` 对已经渲染过的文本再次添加特殊 token；
2. 使用了比模型更旧、词表范围更小的 `tokenizer.json`；
3. 把整个消息列表连同框架字段一起计数，而非逐段消息；
4. 估算路径对 ASCII 的系数过于宽泛，或调大了 CJK 系数；
5. 工具输出未走截断就计入；
6. 前端或脚本按 UTF-8 byte length 估算，而非 token count。

排查步骤：

1. 调用 `tokenizer::status()`，确认 `available` 与 `path`；
2. 在同一份 input 上分别跑 `count_exact()` 和 `estimate_tokens()`，对比差值；
3. 若精确计数失败，记录 error 字符串，不要把它误判为“计数为 0”；
4. 确认使用的是 DeepSeek V3 词表，且与实际模型版本匹配；
5. 检查 `context_window` 是否为 0，避免压力百分比整体偏低。

**Section sources**
- [tokenizer.rs:24-96](file://core/src/model/tokenizer.rs#L24-L96)
- [tokenizer.rs:98-146](file://core/src/model/tokenizer.rs#L98-L146)
- [session.rs:145-180](file://core/src/context/session.rs#L145-L180)

### token 计数偏小

常见原因是走了更便宜的估算方式，或者只统计了 user/assistant 正文，漏掉了 `overhead_tokens`。排查要点：

1. 使用 `SessionContext::used_tokens()` 与 `pressure_tokens()` 对比；
2. 确认工具入参与截断后的输出已被计入；
3. 确认 `provider_tokens` 不为 0；
4. 若是 Provider 返回的 `prompt_tokens` 远大于本地估算，说明系统提示、工具 schema 或记忆召回体量很大，这不属于会话估算口径；
5. 不要把 `estimate_tokens_calibrated()` 当作预算口径。

**Section sources**
- [session.rs:106-221](file://core/src/context/session.rs#L106-L221)
- [session.rs:1156-1176](file://core/src/context/session.rs#L1156-L1176)

### CJK 文本分词异常

若发现中日韩字符分词与预期不一致，优先考虑以下方面：

- 精确路径依赖 `deepseek-v3.json`，更换词表后必须同步更新版本号；
- `tokenizer::status().path` 是诊断第一手证据；
- 不要用团队角色分词、沙箱命令切分或 lexical 功能词剔除来解释计费；
- 估算路径对 CJK 使用 1.6 token/字，Claude 家族估算乘以 0.95；这两个数字是经验值，不代表任何一家厂商的真实 BPE；
- 报告口径中的校准常量只是对齐观测，预算阈值不得随之调整。

**Section sources**
- [tokenizer.rs:24-96](file://core/src/model/tokenizer.rs#L24-L96)
- [llm.rs:3069-3177](file://core/src/model/llm.rs#L3069-L3177)
- [session.rs:1129-1176](file://core/src/context/session.rs#L1129-L1176)

### 高并发会话下 token 用量累积偏差

在高并发下最容易出现的不是单个会话算错，而是多会话共用同一个估算函数、多个线程对 `used_tokens()` 汇总、以及 Provider 真值与估算值的刷新时序不一致。建议按以下步骤定位：

1. 确认每个会话有独立的 `SessionContext`，`pressure_tokens()` 是每个会话的实例方法；
2. 检查是否有人绕过了 `pressure_tokens()` 直接读 `used_tokens()`；
3. 检查 `provider_tokens` 是否与最近一次真实调用时间戳接近；
4. 若 `context_window == 0`，说明尚未拿到可信窗口，压力百分比可能失真；
5. 对高频重复文本启用 prefix 缓存或进程内 token 估计缓存，减少重复扫描；
6. 用 `model.ledger` 与 `usage.query` 对比会话日志中的真实调用 token；
7. 如果怀疑 budget 未按预期生效，优先检查 `SessionBudget::with_measured_snapshot()` 是否在读取预算前被正确调用。

**Section sources**
- [session.rs:209-221](file://core/src/context/session.rs#L209-L221)
- [session.rs:145-180](file://core/src/context/session.rs#L145-L180)
- [tier.rs:469-480](file://core/src/model/tier.rs#L469-L480)
- [protocol.rs:150-160](file://core/src/gateway/protocol.rs#L150-L160)

## 结论

`tokenizer.rs` 在系统中扮演的是一个“诚实降级”的关键节点：它能给出 DeepSeek 模型的真实 BPE token 数，但不能因为找不到词表就去伪造精度。真正的计费真相最终来自两个层面——

1. Core 侧基于消息、工具、记忆与系统提示的 token 统计；
2. Provider 侧返回的 `prompt_tokens`、`completion_tokens`、`total_tokens`。

`SessionBudget` 的剩余比例是预算降档的唯一阈值来源；档位单价上限是模型准入与分组的核心指标。前端和 CLI 通过 `usage.*` 与 `model.ledger` 等方法读取结构化统计，并通过 `--json` 保持稳定契约。

开发或排障时应遵守三条原则：

- 不要把估算值、相似度 hash、UTF-8 字节长度或字符数等同于 token；
- 不要把精确词表缺失当成业务失败，应采用估算并如实告知；
- 不要在多处复制预算阈值，始终通过 `SessionBudget` 与其 `downgrade_for_ratio` 获得一致结论。