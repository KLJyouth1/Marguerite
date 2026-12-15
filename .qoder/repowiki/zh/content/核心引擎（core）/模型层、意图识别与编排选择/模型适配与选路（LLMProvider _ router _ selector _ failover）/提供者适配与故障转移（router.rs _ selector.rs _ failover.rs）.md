# 提供者适配与故障转移（router.rs / selector.rs / failover.rs）

<cite>
**本文档引用的文件**
- [router.rs](file://core/src/model/router.rs)
- [selector.rs](file://core/src/model/selector.rs)
- [failover.rs](file://core/src/model/failover.rs)
- [tier.rs](file://core/src/model/tier.rs)
- [failure_policy.rs](file://core/src/model/failure_policy.rs)
- [error_taxonomy.rs](file://core/src/model/error_taxonomy.rs)
- [provider_protocol.rs](file://core/src/model/provider_protocol.rs)
- [registry.rs](file://core/src/model/registry.rs)
- [byok.rs](file://core/src/model/byok.rs)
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
10. [附录](#附录)

## 引言
本技术文档聚焦 Marguerite 核心中的“模型提供者选路与故障转移”子层，围绕四个 Rust 源模块展开：`router.rs`（请求路由与候选链构建）、`selector.rs`（提供者常量注册表、models.json 选择器与生效三要素）、`failover.rs`（多 provider 失败后的可观测转移）以及 `tier.rs` + `failure_policy.rs`（档位准入线与失败处置计划）。文档同时覆盖 budget 扣减时机、配置传递一致性校验，并给出“multi_strategy + failover 的一次 429 → 切换备选 → Done/BudgetExhausted”的时序图与常见问题定位方法。

## 项目结构
该子层位于 `core/src/model/` 下，主要文件职责如下：

| 文件 | 职责 |
| --- | --- |
| `router.rs` | 根据意图/复杂度做路由；构造候选链（主客户端 + fallback_client + failover_chain）；按档位治理接入准入结果；封装 `chat/chat_with_tools` 等调用入口并调用故障转移循环。 |
| `selector.rs` | models.json 选择器：active/copilot 档案叠加、生效字段解析、能力声明归一化匹配（含 base_url 归一化）、BYOK 密钥回退链。 |
| `failover.rs` | 失败后可观测记录：`FailoverSink`、veto 判定、attempt_cap 上限推导、尝试/成功记录结构体。 |
| `tier.rs` | 三档（Flagship/Balanced/Turbo）能力向量、`TierChain` 过滤、会话预算状态机与档位自动判定。 |
| `failure_policy.rs` | 失败信号到处置计划的纯函数映射（五类失败、重试/上报/补工具等动作），观测值→计划分类。 |
| `error_taxonomy.rs` | Provider 错误稳定码分类（AuthFailed/RateLimited/Quota/Timeout/Network/SandboxBlocked/Server/RefusedByPolicy/Other），语义类别与安全文案。 |
| `provider_protocol.rs` | provider id → 协议映射的唯一事实源（OpenAI/DeepSeek/Anthropic/Ant-compatible/Custom），鉴权头风格对齐 pyengine 侧车。 |
| `registry.rs` | 模型注册表：档案表、active/copilot、`tier_chain` 数据驱动入档、种子版本迁移与审计。 |

```mermaid
graph TB
    subgraph "模型路由层"
        R["router.rs<br/>ModelRouter"]
        S["selector.rs<br/>ModelSelector"]
        F["failover.rs<br/>FailoverSink"]
    end
    subgraph "选档与失败策略"
        T["tier.rs<br/>ModelTier / TierChain / SessionBudget"]
        FP["failure_policy.rs<br/>classify / classify_observation"]
        ET["error_taxonomy.rs<br/>ProviderErrorClass"]
    end
    subgraph "提供者与注册表"
        PP["provider_protocol.rs<br/>provider_for_id"]
        RG["registry.rs<br/>ModelRegistry / tier_chain"]
    end

    R --> S
    R --> F
    R --> T
    F --> FP
    FP --> ET
    R --> PP
    R --> RG
    T --> RG
    S --> PP
```

**图示来源**
- [router.rs:1-200](file://core/src/model/router.rs#L1-L200)
- [selector.rs:1-200](file://core/src/model/selector.rs#L1-L200)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:1-250](file://core/src/model/tier.rs#L1-L250)
- [failure_policy.rs:1-250](file://core/src/model/failure_policy.rs#L1-L250)
- [error_taxonomy.rs:1-120](file://core/src/model/error_taxonomy.rs#L1-L120)
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)
- [registry.rs:435-470](file://core/src/model/registry.rs#L435-L470)

**本节来源**
- [router.rs:1-200](file://core/src/model/router.rs#L1-L200)
- [selector.rs:1-200](file://core/src/model/selector.rs#L1-L200)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:1-250](file://core/src/model/tier.rs#L1-L250)

## 核心组件
- **ModelRouter**：从 `Config` 构造，内置默认 LLM 客户端与默认故障转移链（按 provider 派生同提供商全档位备用模型，sibling 优先）。提供 `select_model`、`chat_for`、`chat_with_tools` 等入口，内部统一经 `chain_for_call` 选择候选链，再经 `try_failover_chain` 执行。
- **ModelSelector**：读取 `~/.marguerite/models.json`，解析 active/copilot 档案，叠加为最终 `LLMConfig`，并通过 BYOK 链解析 key。
- **FailoverSink**：回合级任务本地接收器，收集失败后成功切换到备选的完整尝试链，由网关回合 `drain()` 写回 `router_decision.failover`。
- **TierGovernance / TierChain / SessionBudget**：把档位准入真正接到路由候选链上；预算剩余比例驱动降档建议；`TierDecision` 携带理由链。
- **FailurePlan / ProviderErrorClass**：失败信号 → 处置计划（是否自动重试、最大次数、必须上报），HTTP 状态/provider 码/finish_reason 归类。

**本节来源**
- [router.rs:1-532](file://core/src/model/router.rs#L1-L532)
- [selector.rs:200-599](file://core/src/model/selector.rs#L200-L599)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:251-650](file://core/src/model/tier.rs#L251-L650)
- [failure_policy.rs:250-638](file://core/src/model/failure_policy.rs#L250-L638)

## 架构总览
下图展示一次“主 provider 被限流（429）→ 切备选 → 成功或耗尽”的典型流转，体现 routing → candidate chain → failover sink → tier/governance/budget 的全链路：

```mermaid
sequenceDiagram
    participant Caller as "上层调用方"
    participant Router as "ModelRouter"
    participant Chain as "候选链(主+fallback+failover)"
    participant Sink as "FailoverSink"
    participant Tier as "TierGovernance / TierChain"
    participant Budget as "SessionBudget"
    participant Provider as "Provider A/B 后端"

    Caller->>Router: chat_for(intent, complexity, messages)
    Router->>Router: select_model() + chain_for_call()
    Router->>Tier: 若开启则取档位准入 backends
    Tier-->>Router: (backends, reason)
    Router->>Chain: 去重 [(base_url,model)]
    Loop 对每个候选
        Router->>Sink: scope(...) 作用域登记
        Router->>Provider: chat_complete_cached(messages)
        alt HTTP 429 限流
            Provider-->>Router: RateLimited
            Router->>Sink: veto / attempt_cap 决策
            Sink->>Sink: record(FailoverAttempt)
            Router->>Provider: 下一个备选 chat
            Provider-->>Router: OK / 再次失败
        else 成功
            Provider-->>Router: LLMResponse
            Sink->>Sink: drain 写入 router_decision.failover
            Router-->>Caller: Done
        end
    end
    Note over Router,Budget: 成功时按用量 record_usage 扣减 tokens/usd，触发耗尽时 Depleted
    Budget-->>Caller: 若耗尽则 BudgetExhausted
```

**图示来源**
- [router.rs:532-895](file://core/src/model/router.rs#L532-L895)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:251-650](file://core/src/model/tier.rs#L251-L650)
- [failure_policy.rs:250-638](file://core/src/model/failure_policy.rs#L250-L638)

## 详细组件分析

### 组件 A：router.rs — 请求路由机制
`ModelRouter` 的核心流程是“按意图/复杂度选中主模型 → 组装候选链 → 按序尝试直到成功或耗尽”。关键设计点包括：

- **model name 解析**：`resolve_model` 逐条扫描 `routing_rules`，命中条件（intent_pattern / complexity）按 priority 严格更高替换；相同 priority 保留表首项以保证确定性。无命中时回落到 `default_client.config.model`。当 `pin_active_model=true`（active 端点为本地回环）时直接返回默认客户端，不再扫内置路由表。
- **改写闸门 guard_model_rewrite**：只有在预检探测得到的上游模型清单里允许把目标模型改写到上游，否则保持原模型并写 `model.rewrite.rejected` 日志，避免把不存在 id 发给上游。
- **多 provider 名称歧义消解**：provider 标识经 `provider_protocol::provider_for_id` 转为单一 `LLMProvider` 语义（OpenAI/DeepSeek/Anthropic/Ant-compatible/Custom），确保同一 id 在不同路径不会走错协议。
- **provider registry 查找**：默认故障转移链由 `default_failover_chain` 基于当前 model_name 查 `provider_tiers`，得到 sibling 与其他档位；再由 `tier_clients` 从 `ModelRegistry::tier_chain(tier)` 拉出档内准入候选，按 `(base_url, model)` 去重。`candidate_chain` 还会合并用户显式 `fallback_client`。

```mermaid
flowchart TD
    Start(["select_model(intent, complexity)"]) --> Resolve["resolve_model()<br/>扫描 routing_rules"]
    Resolve --> Pin{"pin_active_model ?"}
    Pin -->|是| ReturnDefault["返回 default_client 模型"]
    Pin -->|否| Best{"是否命中规则？"}
    Best -->|否| Fallback["回落到 default_client 模型"]
    Best -->|是| Guard["guard_model_rewrite()"]
    Guard --> Client["client_for(model) 懒创建缓存"]
    ReturnDefault --> Client
    Fallback --> Client
    Client --> Exit(["Arc<LLMClient>"])
```

**图示来源**
- [router.rs:532-690](file://core/src/model/router.rs#L532-L690)
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)

**本节来源**
- [router.rs:532-895](file://core/src/model/router.rs#L532-L895)
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)

### 组件 B：provider.rs / provider_protocol.rs — 提供者常量注册表
实际“提供者常量注册表”在仓库中收口于两个位置：

- `provider_protocol.rs` 是 provider id → 协议的唯一事实源。识别规则为：`openai` → OpenAI；`deepseek` → DeepSeek；以 `_anthropic` 结尾或等于 `anthropic` 走 Anthropic Messages（其中 `anthropic`、`tencent_tokenhub_anthropic` 用 `x-api-key`，其余兼容网关沿用 `Authorization: Bearer`）；其余落进 `LLMProvider::Custom`（携带 base_url）。新增第三方 provider 只需在此处增加分支（或通过 `Custom` 透传 base_url），并与 `pyengine/src/opensquilla/provider/registry.py` 的 `auth_header_style` 逐条对齐（见 `X_API_KEY_PROVIDER_IDS` 及测试名单）。
- 运行时可用的 provider 枚举来源于 `ModelProfile.provider` 与各 Provider 在 `provider_protocol` 的判定，配合 `registry.rs` 的 `profiles` 档案表（`HashMap<String, ModelProfile>`）完成命名空间查找。

命名约定（大小写与别名）：
- provider id 比较均采用 `.trim().to_ascii_lowercase()`，因此大小写与多余空格不影响判定。
- `_anthropic` 后缀构成家族别名，无需为每个自定义网关单独维护分支。

```mermaid
classDiagram
    class ModelRegistry {
        +profiles: HashMap
        +active: String
        +copilot: Option
        +seed_revision: u32
        +tier_chain(tier) TierChain
    }
    class ModelProfile {
        +id: String
        +provider: String
        +model: String
        +base_url: String
        +tier: ModelTier
        +tier_caps_declared: bool
        +to_llm_config() LLMConfig
    }
    class ModelSelector {
        +use_active(id)
        +use_copilot(id)
        +active_config() LLMConfig
    }
    ModelSelector --> ModelRegistry : "加载/持久化"
    ModelRegistry --> ModelProfile : "持有"
```

**图示来源**
- [registry.rs:505-560](file://core/src/model/registry.rs#L505-L560)
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)

**本节来源**
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)
- [registry.rs:435-560](file://core/src/model/registry.rs#L435-L560)

### 组件 C：selector.rs — 模型选择策略与生效三要素
`selector.rs` 的核心是“生效模型三要素（provider + model + base_url）”的解析与覆盖：

- **effective_model_fields / apply_effective_model**：优先读 `models.json` 的 active 档案；若文件不存在、损坏或 active 悬空，则静默回落到 `config.yaml` 的 `model.*` 三段。密钥会跟随档案身份（provider + base_url）重新解析（`byok::resolve_api_key_checked`），且跨端点绝不沿用旧 key。
- **base_url 归一化**：`normalize_base_url` 只做强一致性的等价化（去空白、缺 scheme 补 `https://`、scheme/host 小写、去尾部 `/`），不做 `/v1` 等语义猜测。
- **两级匹配 resolve_declared_capability**：先按 `provider+model+归一化 base_url` 精确匹配并优先取已显式声明思考协议的档案；失配后降级到仅按 `provider+model` 匹配（能力应由“哪一家哪个模型”决定，而不是端点字符串形式），二者都未命中则返回 `None`。这一设计修复了“UI 选了档位但模型没收到思考字段”的缺陷。
- **副模型（copilot）**：`effective_copilot_at` 把 `models.json.copilot` id 翻成请求链认识的 `SecondaryModelConfig`；跨 provider 必换 key，同 provider 仅在解析非空时才覆盖。

关于“tier 定价档位与可用模型池”的对应关系，实际上由 `tier.rs` 与 `registry.rs` 共同实现：`ModelRegistry::tier_chain(tier)` 从内嵌 `tier_rules.json` 的链序出发，经 `tier::filter_chain` 得到 `TierChain`（candidates / rejected / unverified / missing），从而把“某档位有哪些可用模型”暴露给路由。

**本节来源**
- [selector.rs:1-599](file://core/src/model/selector.rs#L1-L599)
- [registry.rs:435-470](file://core/src/model/registry.rs#L435-L470)

### 组件 D：failover.rs — 多 provider 故障转移
`failover.rs` 的职责是“失败后的可观测转移”，不改变控制流：

- **veto(class, http_status)**：只有确定性且换一个模型也不会改判的错误才提前终止后续候选（`PolicyRefused`、`InvalidRequest` 即 400/422）。明确 404 **不终止**——因为模型名不存在正是“换候选”的正解。
- **attempt_cap(class)**：根据失败类型推导本次最多尝试次数。传输类（429/超时/网络/5xx）= `first_attempt + failure_policy.max_retries`（后者来自 `FailureSignal::Transport(class)` 的 `plan.allows_automatic_retry()` 与 `max_retries`）；确定性错误（鉴权/额度等）只给一次换 provider 的机会（共 2 次）；未知归类走默认重试预算上限。
- **记录模型**：`FailoverAttempt`（模型 + 安全原因 + 原因类），`FailoverRecord`（from / to / provider / reason_class / reason / attempts），以及人类可读摘要 `summary()`。
- **回合级接收器**：`FailoverSink` 使用 `tokio::task_local!` 隔离回合，`record`/`drain`/`is_empty`，并限制单回合最多 16 条防止异常刷体积。`scope(sink, fut)` 负责装箱 future 避免栈溢出（实测 `test_chat_retry_*` 场景）。

```mermaid
flowchart TD
    Entry(["进入候选链"]) --> TryNext["尝试当前候选"]
    TryNext --> Ok{"成功？"}
    Ok -->|是| Done(["Done：记录 FailoverRecord.to"])
    Ok -->|否| Classify["classify_observation → FailurePlan"]
    Classify --> Veto{"veto(class, status) ?"}
    Veto -->|是| Abort["提前终止：policy/invalid_request"]
    Veto -->|否| Cap{"attempt_cap 剩余尝试数 > 0 ?"}
    Cap -->|否| Exhausted["耗尽：回传错误"]
    Cap -->|是| Next["切换到下一候选"]
    Next --> TryNext
```

**图示来源**
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [failure_policy.rs:250-638](file://core/src/model/failure_policy.rs#L250-L638)

**本节来源**
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [failure_policy.rs:250-638](file://core/src/model/failure_policy.rs#L250-L638)

### 组件 E：tier.rs — 档位定价档位、可用模型池与评分权衡
- **ModelTier 三档**：Flagship（旗舰·全模态·长上下文）、Balanced（均衡·高智能低成本，默认）、Turbo（极速·强实时）。档位是**路由层概念**，不改动 `ModelProfile` 的接入语义。
- **TierCaps 准入线**：上下文窗口、TTFT 预算、输入/输出单价、推理强度、流式稳定性、多模态能力。`accepts()` 六项全查，缺一不可；`reject_reasons()` 逐项列出不满足原因，供控制中心回显。
- **TierChain 过滤**：`filter_chain(chain, tier, lookup)` 产生四类结果 —— admitted / rejected / unverified（信任档位声明但 caps 未声明） / missing（档案缺失）。
- **会话预算状态机**：`BudgetState`（Healthy ≥20% / Degraded <20% / Emergency <8% / Depleted ≤0%）。`SessionBudget::downgrade_for_ratio` 给出降档建议（Emergency→Turbo，Degraded 且当前 Flagship→Balanced），保证“不因预算而升级”。
- **档位自动判定**：`resolve_tier(req)` 优先级（用户锁定 > 强实时延迟要求 > 模式/任务类型 > 兜底均衡），最后统一施加预算降档。

```mermaid
stateDiagram-v2
    [*] --> Healthy
    Healthy --> Degraded : "剩余 < 20%"
    Degraded --> Emergency : "剩余 < 8%"
    Emergency --> Depleted : "剩余 ≤ 0%"
    Depleted --> Degraded : "充值或消耗回落"
```

**图示来源**
- [tier.rs:251-650](file://core/src/model/tier.rs#L251-L650)

**本节来源**
- [tier.rs:1-650](file://core/src/model/tier.rs#L1-L650)

## 依赖关系分析
- `router.rs` 依赖 `provider_protocol.rs`（provider→协议）、`registry.rs`（`tier_chain`/profiles）、`tier.rs`（档位治理/准入）、`failover.rs`（可观测转移）与 `failure_policy.rs`（attempt_cap 推导来源）。
- `selector.rs` 依赖 `byok.rs`（密钥解析）、`registry.rs`（档案加载/持久化/热更新种子）、`provider_protocol.rs`（provider→协议）与 `tier.rs`（ModelTier/TierCaps）。
- `failover.rs` 依赖 `error_taxonomy.rs`（错误类）与 `failure_policy.rs`（失败计划）。

```mermaid
graph LR
    A["router.rs"] --> B["provider_protocol.rs"]
    A --> C["registry.rs"]
    A --> D["tier.rs"]
    A --> E["failover.rs"]
    A --> F["failure_policy.rs"]
    G["selector.rs"] --> H["byok.rs"]
    G --> C
    G --> B
    I["failover.rs"] --> J["error_taxonomy.rs"]
    I --> F
```

**图示来源**
- [router.rs:1-200](file://core/src/model/router.rs#L1-L200)
- [selector.rs:1-200](file://core/src/model/selector.rs#L1-L200)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)

**本节来源**
- [router.rs:1-200](file://core/src/model/router.rs#L1-L200)
- [selector.rs:1-200](file://core/src/model/selector.rs#L1-L200)

## 性能考量
- **前缀缓存共享**：`ModelRouter::new_with_cache` 使用进程内共享的 `PrefixCache`，使网关/长任务跨轮重复请求可命中，冷上下文通过 `load_cache_from` 并入也可跨进程重启命中。
- **客户端缓存**：`clients` 互斥哈希表按模型名懒创建 `LLMClient`，命中默认客户端直接短路，减少锁竞争。
- **候选链去重**：`candidate_chain` / `tier_candidate_chain` 均按 `(base_url, model)` 去重，杜绝对完全相同的后端重复请求。
- **接收器容量上限**：`FailoverSink` 单回合限制 16 条，防止异常重试刷爆事件体积。
- **异步堆栈保护**：`FailoverSink::scope` 主动装箱 future，避免 `chat_send` 大状态机导致的栈溢出（实测 `test_chat_retry_*`）。

[本节提供一般性指导，不涉及具体行号引用]

## 故障排查指南
- **provider 未配置时的报错**：`provider_for_id` 对未知 id 落入 `LLMProvider::Custom`，其 base_url 透传到请求端点；若该端点不可达，将归为 `ProviderErrorClass::Network`/`Server` 而非静默走错协议。检查 `logs/marguerite.log` 中 `model.rewrite.rejected`、`provider_unreachable` 语义类别。
- **模型不存在时的回退行为**：`veto(...)` 对 404 **刻意不终止**，因为模型名不存在时换一个候选正是正确动作；随后 `attempt_cap` 按失败类别决定是否继续切换下游备选。
- **如何追踪一次选路决策**：在网关回合入口使用 `FailoverSink::scope` 包裹请求 future；调用成功后 `drain()` 得到 `FailoverRecord`，其 `summary()` 形如 `primary [rate_limit] → backup`；`reason_class` 带 `RATE_LIMITED` 等稳定码，`attempts` 列出每跳尝试与原因。若需确认路由是否真的应用了档位准入，可读 `router.tier_governance()` 是否 Some，并观察 `TierChain.rejected`/`unverified`/`missing` 明细。
- **budget 扣减时机与耗尽事件**：预算对象位于 `tier.rs` 的 `SessionBudget`，通过 `record_usage(tokens, usd)` 饱和累加（不允许负用量），`remaining_ratio()` 结合双上限取更紧者并 clamp 到 [0,1]；`for_ratio` 给出状态机阈值。当剩余 ≤0 进入 `Depleted`，上层据此下发 `BudgetExhausted` 提示（降档/换更低档/切换本地模型）。注意：生产真实用量只存在于 `usage` 台账，`with_measured_snapshot` 用于用台账快照覆盖上限与已用；若不调用，`remaining_ratio()` 恒为 1.0 会导致降档永不触发与假读数。

**本节来源**
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:251-650](file://core/src/model/tier.rs#L251-L650)
- [error_taxonomy.rs:1-120](file://core/src/model/error_taxonomy.rs#L1-L120)

## 结论
`router.rs` / `selector.rs` / `failover.rs` 共同构成了一个“可配置、可观测、可回退”的模型选路层：`selector` 保证“生效三要素”与 BYOK 密钥的正确叠加，`router` 负责把意图/复杂度映射到主模型并按档位治理装配候选链，`failover` 提供确定性的转移判断与完整尝试记录，`tier` 与 `failure_policy` 则把“定价档位—可用模型池—失败处置”三者打通，使降级与重试都有明确边界与理由链。

## 附录

### multi_strategy + failover 的一次失败重试时序图
主 provider 返回 429 → 切备选 → 最终 Done 或 BudgetExhausted：

```mermaid
sequenceDiagram
    participant U as "上层调度"
    participant M as "ModelRouter"
    participant C as "候选链"
    participant P as "Provider A"
    participant Q as "Provider B"
    participant S as "FailoverSink"
    participant B as "SessionBudget"

    U->>M: chat_for(IntentType, Complexity, msgs)
    M->>C: chain_for_call(primary)
    C->>P: chat_complete_cached()
    P-->>C: 429 RateLimited
    C->>S: record(FailoverAttempt primary)
    C->>Q: 下一个候选 chat
    Q-->>C: OK
    C-->>M: LLMResponse
    M->>B: record_usage(tokens, usd)
    B-->>U: Depleted? 是则 BudgetExhausted
    M-->>U: Done
```

**图示来源**
- [router.rs:532-895](file://core/src/model/router.rs#L532-L895)
- [failover.rs:1-200](file://core/src/model/failover.rs#L1-L200)
- [tier.rs:251-650](file://core/src/model/tier.rs#L251-L650)

### 配置项 model.provider/base_url/tier 在 core/Cargo.toml 与 opensquilla.toml 之间的传递关系与一致性校验
- `core/Cargo.toml` 中的依赖声明决定了 Rust 侧能使用哪些 crate（如 `persistence/config`、`credentials`、`registry`）；`opensquilla.toml` 是 Python 侧边车的运行配置。两者之间的一致性体现在：
  - 协议选择唯一事实源 `provider_protocol.rs` 中，Anthropic 家族的鉴权头风格与 `pyengine/src/opensquilla/provider/registry.py` 的 `auth_header_style="x-api-key"` 逐条对齐（`X_API_KEY_PROVIDER_IDS`），保证两侧对同一 id 使用一致的认证头。
  - provider id 的大小写与家族别名规则（`_anthropic` 后缀、`trim` + `to_ascii_lowercase()`）在两边必须保持一致，才能避免“用户自建兼容网关误走 OpenAI 协议”的历史问题。
- 建议在上线前比对 `provider_protocol.rs` 的 family 列表与 pyengine registry 条目；任何新增 provider 都必须同步修改两处，并通过单元测试（如“every_anthropic_family_id_speaks_anthropic_messages”）确保两端口径一致。

**本节来源**
- [provider_protocol.rs:1-171](file://core/src/model/provider_protocol.rs#L1-L171)