# 模型适配与选路（LLMProvider / router / selector / failover）

<cite>
**本文档引用的文件**   
- [core/src/model/llm.rs](file://core/src/model/llm.rs)
- [core/src/model/mod.rs](file://core/src/model/mod.rs)
- [core/src/model/router.rs](file://core/src/model/router.rs)
- [core/src/model/selector.rs](file://core/src/model/selector.rs)
- [core/src/model/failover.rs](file://core/src/model/failover.rs)
- [core/src/model/tokenizer.rs](file://core/src/model/tokenizer.rs)
- [core/src/model/provider_protocol.rs](file://core/src/model/provider_protocol.rs)
- [core/src/model/error_taxonomy.rs](file://core/src/model/error_taxonomy.rs)
- [core/Cargo.toml](file://core/Cargo.toml)
- [config.yaml](file://config.yaml)
- [pyengine/opensquilla.toml.example](file://pyengine/opensquilla.toml.example)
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

## 简介

模型适配与选路子系统负责把「上层业务意图」翻译成一次稳定的 LLM 调用，并在 Provider、模型、成本、可靠性之间做权衡。它由以下五部分组成：

- **抽象层**：`LLMProvider` 枚举 + `LLMConfig` / `LLMClient` 统一 Chat、Embed、Tokenizer、Streaming 等接口，并把 OpenAI/DeepSeek/Anthropic/AnthropicCompatible/Custom 五种形态收敛到同一请求体构造逻辑。
- **路由层**：`router.rs` 依据任务复杂度、模型档案能力、预算档位把调用映射到具体 provider；`provider_protocol.rs` 负责 provider id → 协议语义的唯一事实源映射。
- **选路层**：`selector.rs` 基于 tier 定价档位、性能/成本权衡以及 `multi_strategy` 候选池决定最终命中哪个 provider 的哪个 model，失败时按回退顺序降级。
- **容错层**：`failover.rs` + `error_taxonomy.rs` 把连接失败、限流（429）、服务器错误（5xx）、超时归入可重试性判断，并驱动多 provider 切换。
- **计量层**：`tokenizer.rs` 负责 token 计数，与 `TokenUsage` 一起写入进程级台账，直接决定预算消耗与计费。

用户侧只需维护 `config.yaml` 中的 `[model]` 段（`provider`、`base_url`、`api_key`、`model_name`、`timeout_secs`、`wire_api`），以及可选的 opensquilla.toml；运行时通过 `LLMConfig::from_model_config` 注入 Bloom、双模型编排、Agent 等多条链路。

## 项目结构

该子系统全部位于 Rust 核心仓库的 `core/src/model/` 目录，以“职责单文件 + 模块聚合导出”的方式组织：

```mermaid
graph TB
    subgraph "入口与配置"
        Config["Config<br/>config.yaml"]
        LLMConfig["LLMConfig"]
    end

    subgraph "抽象与实现"
        Provider["LLMProvider<br/>OpenAI / DeepSeek / Anthropic / AnthropicCompatible / Custom"]
        Client["LLMClient"]
        Token["tokenizer.rs"]
    end

    subgraph "选路与协议"
        Router["router.rs"]
        Selector["selector.rs"]
        Proto["provider_protocol.rs"]
        Wire["wire.rs<br/>Chat / Responses"]
    end

    subgraph "容错与协议结构"
        Failover["failover.rs"]
        Error["error_taxonomy.rs"]
        Protocol["protocol.rs<br/>Message / Role / ContentPart / ToolCall / ToolResponse"]
    end

    subgraph "顶层聚合"
        Mod["model/mod.rs<br/>pub use ..."]
    end

    Config --> LLMConfig
    LLMConfig --> Provider
    LLMConfig --> Client
    Provider --> Proto
    Router --> Selector
    Router --> Provider
    Selector --> Failover
    Client --> Token
    Client --> Wire
    Failover --> Error
    Mod --> Router
    Mod --> Selector
    Mod --> Failover
    Mod --> Client
    Protocol --> Client
```

**图源说明**
- [core/src/model/mod.rs:1-80](file://core/src/model/mod.rs#L1-L80)
- [core/src/model/llm.rs:1-200](file://core/src/model/llm.rs#L1-L200)
- [core/src/model/router.rs](file://core/src/model/router.rs)
- [core/src/model/selector.rs](file://core/src/model/selector.rs)
- [core/src/model/failover.rs](file://core/src/model/failover.rs)
- [core/src/model/provider_protocol.rs](file://core/src/model/provider_protocol.rs)

**本节数据来源**
- [core/src/model/mod.rs:1-80](file://core/src/model/mod.rs#L1-L80)
- [config.yaml:1-36](file://config.yaml#L1-L36)

## 核心组件

### LLMProvider 抽象与默认装配

`LLMProvider` 是一个轻量枚举，承担两件事：**协议路由**和**鉴权头约定**。其默认值为 `DeepSeek`，默认基础 URL 为 `https://api.deepseek.com`，默认模型为 `deepseek-v4-pro`。

| 枚举变体 | 协议端点 | 鉴权头来源 | 备注 |
|---|---|---|---|
| `OpenAI` | `/v1/chat/completions` | `Authorization: Bearer <api_key>` | 标准 OpenAI 兼容 |
| `DeepSeek`（默认） | `/v1/chat/completions` | `Authorization: Bearer <api_key>` | 含 `reasoning_content` 回显约束 |
| `Anthropic` | `/v1/messages` | `x-api-key: <key>` | 原生 content blocks + tool_use |
| `AnthropicCompatible` | `/v1/messages` | `Authorization: Bearer <key>` | MiniMax / Kimi / 腾讯 Token 计划等网关 |
| `Custom { base_url }` | 由 `base_url` 决定 | 自定义 transport headers | 支持本地 llama.cpp/Ollama |

`LLMProvider` 对外暴露两个稳定门面：`speaks_anthropic_messages()` 判定是否走 Anthropic Messages 协议，`anthropic_auth()` 返回 `XApiKey` 或 `Bearer`。非 Anthropic 端点即使返回 `XApiKey` 也不被使用，因为调用方必须先判 `speaks_anthropic_messages()` —— 这一“先判后取”的顺序是防止 AnthropicCompatible 误发 `x-api-key` 的关键。

提供者常量的**唯一事实源**不在枚举本身，而在 `provider_protocol.rs` 的 `provider_for_id(provider_id, base_url)`：id 到协议语义的解析必须保持与 ModelRouter 一致，否则会出现“配置是 deepseek 却走了别的协议”这类隐式漂移。

**本节数据来源**
- [core/src/model/llm.rs:57-117](file://core/src/model/llm.rs#L57-L117)
- [core/src/model/llm.rs:160-199](file://core/src/model/llm.rs#L160-L199)
- [core/src/model/provider_protocol.rs](file://core/src/model/provider_protocol.rs)

### LLMConfig：从配置到客户端的装配

`LLMConfig` 是「生效三要素」+ 行为参数的载体：

| 字段 | 含义 | 默认值 | 数据来源 |
|---|---|---|---|
| `provider` | 提供商枚举 | `DeepSeek` | `config.model.provider` → `provider_for_id` |
| `model` | 模型名 | `deepseek-v4-pro` | `config.model.model_name` |
| `api_key` | API 密钥 | `""` | `config.model.api_key` |
| `base_url` | 基础 URL | `https://api.deepseek.com` | `config.model.base_url` |
| `max_tokens` | 最大生成 token | `4096` | 自适应 profile 覆盖 |
| `temperature` | 采样温度 | `0.7` | 受 `[0.0, 2.0]` 钳制 |
| `timeout_secs` | 读超时秒数 | 自适应 Standard 档 | `config.model.timeout_secs`（>0 才覆盖） |
| `thinking` | 思考深度档位 | `Off` | `TaskKind` 自适应或显式 `with_thinking` |
| `context_window` | 上下文窗口 | 256K（Bloom 路径） | 模型声明能力决定 |
| `wire_api` | 协议版本 | `Chat` | `config.model.wire_api` |
| `capability` | 声明的能力契约 | 空 | 由 `declared_capability(provider, model, base_url)` 解析 |

`from_model_config(&Config, fallback_effort)` 是主装配入口，供 Bloom 并行编排等复用同一后端。关键细节：

- provider 通过 `provider_for_id(&m.provider, &m.base_url)` 重新解析，保证 id 与 `base_url` 组合出正确的协议。
- `timeout_secs` 仅在配置 > 0 时才覆盖，否则回落到 `default_timeout_secs()` —— 旧默认 60s 对长思考模型过紧，现已对齐自适应预算 Standard 档。
- `context_window` 硬置为 `256 * 1024`（Bloom 场景），其他路径由 `with_context_expansion` 按模型声明能力计算。
- `capability` 必须通过 `declared_capability` 解析，不能写 `Default::default()`；端点字符串失配时会再按 `provider + model` 兜底一次，否则 `apply_declared_thinking` 判 unsupported 导致一个思考字段都不发。

副模型由 `copilot_from_config` 构建：未配置或 `model_name` 为空时返回 `None`，调用方退化为“同模型审校”或单模型编排；其余字段继承主模型。

**本节数据来源**
- [core/src/model/llm.rs:160-199](file://core/src/model/llm.rs#L160-L199)
- [core/src/model/llm.rs:200-360](file://core/src/model/llm.rs#L200-L360)

### LLMClient：请求构造、URL 拼接、头部与响应解析

`LLMClient` 是真正发起 HTTP 请求的对象，内部持有共享 `reqwest::Client`（按 `(base_url, timeout_secs)` 复用）。主要行为：

1. **URL 拼接**：`build_chat_url(base_url, is_anthropic)` 先 trim 空白与尾部 `/`，若 base 已以 `/v1` 结尾（Ollama 的 `http://localhost:11434/v1`、OpenRouter 的 `https://openrouter.ai/api/v1` 都满足）则只追加 `chat` 或 `messages`，否则补 `/v1`。这解决了旧代码恒拼 `/v1/chat/completions` 导致 `/v1/v1/...` 404 的历史缺陷。
2. **WireApi 分派**：`Chat` 走 `/v1/chat/completions`（Anthropic 走 `/v1/messages`），`Responses` 走 `/v1/responses`；缺省必须是 `Chat`，否则存量用户的全部内置档案和本地端点都会 404。
3. **Header 构造**：按 Anthropic/OpenAI 区分鉴权头；若自定义 transport 中已有 `Authorization` 或 `x-api-key`，则**不再叠加默认鉴权**；随后插入 `anthropic-version: 2023-06-01`、`content-type: application/json`、上下文激活 header，最后合并自定义 transport 的所有 headers。
4. **消息编码**：`messages_to_api` 把内部 `Message` 序列化为 API 格式，并处理 Tool 段的连续合成——要求工具结果消息前必须有携带 `tool_calls` 的 assistant 消息，且每条 tool 有匹配的 `tool_call_id`；同时补齐 DeepSeek V4 系列要求的 `reasoning_content` 回显键。
5. **请求体**：`build_body(messages, stream, tools)` 组装 model/messages/max_tokens/temperature/stream，流式时附加 `stream_options.include_usage = true`，并按 `ThinkingEffort` 与 capability 注入 thinking 字段与工具定义。
6. **响应解析**：`parse_response(text)` 先看 `choices[]`（Chat 形态）还是 `output[]`（Responses 形态）再选择解析器——线上某些 `/v1/responses` 在非流式下返回 Chat Completions，只认 `output[]` 会产出空 content 全零 usage 的最坏失败形态。

**本节数据来源**
- [core/src/model/llm.rs:800-1000](file://core/src/model/llm.rs#L800-L1000)
- [core/src/model/llm.rs:1000-1133](file://core/src/model/llm.rs#L1000-L1133)
- [core/src/model/llm.rs:1133-1450](file://core/src/model/llm.rs#L1133-L1450)
- [core/src/model/llm.rs:1700-1797](file://core/src/model/llm.rs#L1700-L1797)

### TokenUsage 与工具调用桥接

`TokenUsage` 字段不仅用于统计，还与预算、计费强相关：

| 字段 | 用途 |
|---|---|
| `prompt_tokens` | 提示 token，影响输入侧预算扣减 |
| `completion_tokens` | 补全 token，影响输出侧预算扣减 |
| `total_tokens` | 总 token |
| `cache_read_input_tokens` | 服务端 KV 缓存命中 token（仅 DeepSeek 返回该字段时非零） |
| `cache_creation_input_tokens` | 首次建立缓存的计费部分 token |
| `cache_reported` | provider 是否真的返回了 cache 字段；缺失不可视为 0% 命中率 |
| `reasoning_tokens` | 思考 token，单独列出，不与正文输出重复相加 |

`ToolCall` 是函数调用规范：包含可选 `id`、`name` 与 JSON 字符串形式的 `arguments`。`bridge_content_action(content)` 提供 P2-B 兼容层，把“动作写在 content 里”的模型输出桥接成标准 `tool_calls`，识别 `<tool_call>` 块、`{tool, args}`、`{name, arguments}` 三种写法，含 `final` 的视为正常答复不合成。测试覆盖 Qwen 工具块、历史协议、纯自然语言与 `final` 均不被当成动作。

**本节数据来源**
- [core/src/model/llm.rs:360-460](file://core/src/model/llm.rs#L360-L460)
- [core/src/model/llm.rs:460-750](file://core/src/model/llm.rs#L460-L750)

## 架构总览

下图展示一次 `LLMClient::chat_complete` 调用的完整时序，涵盖缓存命中、retry 回环、用量记账与 failover 分支。

```mermaid
sequenceDiagram
    participant Caller as "上层调用方"
    participant Client as "LLMClient"
    participant Cache as "PrefixCache / SemanticLayer"
    participant Net as "reqwest::Client"
    participant Provider as "远端 Provider"
    participant Usage as "usage 台账"

    Caller->>Client: chat_complete([Message...])
    Client->>Cache: 检查前缀缓存 key
    alt 缓存命中
        Cache-->>Client: 命中内容 + completion_tokens
        Client->>Usage: record_attributed_with_trace_latency(...)
        Client-->>Caller: Ok(LLMResponse)
    else 缓存未命中
        Client->>Client: build_request_body()
        loop 最多 max_retries 次
            Client->>Net: POST url(headers + request_id)
            alt 成功且状态码 2xx
                Net-->>Client: Response
                Client->>Client: parse_response(text)
                Client->>Usage: record_with_trace(model, usage, trace)
                Client->>Cache: record_server_cache(...)
                Client-->>Caller: Ok(LLMResponse)
            else 429 / 502 / 503 / 504
                Client->>Client: is_retryable_error(status)
                Client->>Client: last_error += provider_http_error(...)
                Client->>Client: sleep(BASE_DELAY_MS * 2^(attempt-1))
            else decode/parse 失败
                Client->>Client: last_error += provider_transport_error(...)
                Client->>Client: 继续下一次 attempt
            else 网络层错误
                Client->>Client: provider_network_error(...)
                alt 超时且可重试
                    Client->>Client: continue
                else 非超时网络错误
                    Client-->>Caller: Err(network_error)
                end
            end
        end
        Client-->>Caller: Err(last_error)
    end
```

**图源说明**
- [core/src/model/llm.rs:2000-2350](file://core/src/model/llm.rs#L2000-L2350)
- [core/src/model/llm.rs:2350-2560](file://core/src/model/llm.rs#L2350-L2560)
- [core/src/model/llm.rs:1133-1450](file://core/src/model/llm.rs#L1133-L1450)

## 详细组件分析

### 组件一：LLMProvider 与请求封装

#### 类图

```mermaid
classDiagram
    class LLMProvider {
        +OpenAI
        +DeepSeek
        +Anthropic
        +AnthropicCompatible
        +Custom
        +speaks_anthropic_messages() bool
        +anthropic_auth() AnthropicAuth
    }

    class AnthropicAuth {
        +XApiKey
        +Bearer
    }

    class LLMConfig {
        +provider LLMProvider
        +model String
        +api_key String
        +base_url String
        +max_tokens u32
        +temperature f32
        +timeout_secs u64
        +thinking ThinkingEffort
        +context_window u32
        +wire_api WireApi
        +capability ModelCapabilityContract
        +from_model_config(config, fallback) LLMConfig
        +copilot_from_config(config) Option~LLMConfig~
    }

    class LLMClient {
        -config LLMConfig
        -client reqwest::Client
        -cache PrefixCache
        +new(config) LLMClient
        +with_cache(cache) LLMClient
        +with_adaptive_profile(kind) LLMClient
        +with_timeout_secs(secs) LLMClient
        +chat_complete(messages) Result~LLMResponse~
        +chat_stream_with_tools(messages, tools) Result~StreamReceiver~
        +build_chat_url(base_url, is_anthropic) String
        +headers() HeaderMap
        +messages_to_api(messages) Vec
        +parse_response(text) Result~LLMResponse~
    }

    class LLMResponse {
        +content String
        +thinking Option~String~
        +model String
        +usage TokenUsage
        +tool_calls Vec~ToolCall~
    }

    class TokenUsage {
        +prompt_tokens u32
        +completion_tokens u32
        +total_tokens u32
        +cache_read_input_tokens u32
        +cache_creation_input_tokens u32
        +cache_reported bool
        +reasoning_tokens u32
    }

    class ToolCall {
        +id Option~String~
        +name String
        +arguments String
    }

    LLMClient --> LLMConfig : "持有"
    LLMConfig --> LLMProvider : "包含"
    LLMClient --> TokenUsage : "消费"
    LLMClient --> ToolCall : "产生"
    LLMResponse --> TokenUsage : "包含"
    LLMResponse --> ToolCall : "包含"
```

**图源说明**
- [core/src/model/llm.rs:57-117](file://core/src/model/llm.rs#L57-L117)
- [core/src/model/llm.rs:160-199](file://core/src/model/llm.rs#L160-L199)
- [core/src/model/llm.rs:360-460](file://core/src/model/llm.rs#L360-L460)
- [core/src/model/llm.rs:800-1133](file://core/src/model/llm.rs#L800-L1133)
- [core/src/model/llm.rs:1133-1450](file://core/src/model/llm.rs#L1133-L1450)

#### 超时与重试决策流程

```mermaid
flowchart TD
    Start(["进入 chat_complete"]) --> BuildURL["构建 URL + Headers + Body"]
    BuildURL --> LoopCheck{"尝试次数上限？"}
    LoopCheck -->|否| SendReq["POST 发送请求"]
    LoopCheck -->|是| ReturnErr["返回最后一次错误"]
    SendReq --> RespOk{"HTTP 2xx？"}
    RespOk -->|是| Decode["resp.text() 解码"]
    Decode --> DecodeOk{"解码成功？"}
    DecodeOk -->|否| SaveErr["保存 provider_transport_error"]
    DecodeOk -->|是| Parse["parse_response(text)"]
    Parse --> ParseOk{"解析成功？"}
    ParseOk -->|否| SaveParseErr["保存 parse error"]
    ParseOk -->|是| RecordUsage["usage.record_with_trace(...)"]
    RecordUsage --> CacheRec["PrefixCache.record_server_cache(...)"]
    CacheRec --> Done(["返回 Ok(LLMResponse)"])
    RespOk -->|否| IsRetry{"429/502/503/504 ?"}
    IsRetry -->|是| SaveHttpErr["保存 provider_http_error"]
    IsRetry -->|否| ReturnErr2(["返回非可重试 HTTP 错误"])
    SaveErr --> Delay["sleep BASE_DELAY_MS * 2^(attempt-1)"]
    SaveParseErr --> Delay
    SaveHttpErr --> Delay
    Delay --> LoopCheck
    SendReq --> NetworkErr{"网络层错误？"}
    NetworkErr -->|超时| TimeoutErr["保存 provider_timeout_error"]
    NetworkErr -->|非超时| ReturnNetErr(["返回 provider_network_error"])
    TimeoutErr --> Delay
```

**图源说明**
- [core/src/model/llm.rs:2000-2350](file://core/src/model/llm.rs#L2000-L2350)
- [core/src/model/llm.rs:2560-2692](file://core/src/model/llm.rs#L2560-L2692)

**本节数据来源**
- [core/src/model/llm.rs:57-117](file://core/src/model/llm.rs#L57-L117)
- [core/src/model/llm.rs:800-1133](file://core/src/model/llm.rs#L800-L1133)
- [core/src/model/llm.rs:1133-1450](file://core/src/model/llm.rs#L1133-L1450)
- [core/src/model/llm.rs:2000-2350](file://core/src/model/llm.rs#L2000-L2350)

### 组件二：router.rs 的请求路由与协议封装

`router.rs` 提供 `ModelRouter` 与 `ModelRoutingRule`，上游按 `Complexity` 与 `IntentType` 把调用映射到 provider。配合 `capability_contract.rs` 中按 model 声明的能力做二次约束，最终由 `LLMConfig::from_model_config` 实例化出带协议语义的客户端。

协议封装的核心在于 `build_chat_url` 的三个规则：

1. 先 `trim().trim_end_matches('/')`；
2. 以 `/v1` 结尾的直接追加 `chat` 或 `messages`；
3. 否则补 `/v1/chat/completions`（Anthropic 用 `/v1/messages`）。

因此本地 Ollama（默认 `http://localhost:11434/v1`）与 OpenRouter（`https://openrouter.ai/api/v1`）都能在选中 `base_url` 后正确工作，而不会拼出 `/v1/v1/...`。

**本节数据来源**
- [core/src/model/llm.rs:800-830](file://core/src/model/llm.rs#L800-L830)
- [core/src/model/router.rs](file://core/src/model/router.rs)

### 组件三：selector.rs 的模型选择策略

`selector.rs` 暴露 `ModelSelector`、`profile_from_flags`、`models_path` 等入口，承担三类职责：

1. **tier 定价档位映射**：不同 tier 对应不同的成本阈值与允许调用的模型族，避免低权限通道访问高端付费模型。
2. **性能/成本权衡**：结合 `ThinkingEffort`、`max_tokens`、`context_window` 与实际声明能力做取舍，例如 MAX 档优先保障推理质量但可能触发更大输出预算。
3. **multi_strategy 候选池与回退顺序**：当主策略命中失败（网络/限流/认证）时，按候选池预定义的降级顺序依次尝试。回退不是随机重选，而是严格按优先级队列逐位降级。

**本节数据来源**
- [core/src/model/selector.rs](file://core/src/model/selector.rs)

### 组件四：failover.rs 的多 provider 故障转移

`failover.rs` 与 `bloom_failover.rs` 共同实现多 provider 故障转移。`bloom_failover.rs` 在 `model/mod.rs` 中通过 `pub use` 暴露 `CandidateCredential`、`ExecutionResult`、`FailoverDecision`、`FailoverError`、`FailoverPolicy`、`SkipReason`，供 Bloom 编排使用。

可重试性判定集中在 `is_retryable_error(status)`：

| HTTP 状态码 | 是否可重试 | 原因分类 |
|---|---:|---|
| `429` | 是 | 限流 |
| `502` | 是 | 上游不可用 |
| `503` | 是 | 服务暂时不可用 |
| `504` | 是 | 网关超时 |
| `None`（网络错误无状态码） | 是 | 连接失败/超时/中途断开 |

错误对象通过 `error_taxonomy.rs` 的统一构造函数生成，携带 `code`、`semantic_class`、`provider_code`、`model`、`provider`、`request_id`、`detail`。注意原始响应正文（如 API Key 无效提示）**只进 `detail`**，不进入用户可见文案；前端再通过错误码本地化。

重试延迟采用固定退避：第 N 次尝试等待 `BASE_DELAY_MS * 2^(N-1)`，其中 `BASE_DELAY_MS = 1000`。`max_retries()` 来自自适应预算 Standard 档（3 次），可由 `MARGUERITE_LLM_MAX_RETRIES` 覆盖，并受 `budget_policy::MAX_RETRIES` 硬上限约束。

**本节数据来源**
- [core/src/model/failover.rs](file://core/src/model/failover.rs)
- [core/src/model/bloom_failover.rs](file://core/src/model/bloom_failover.rs)
- [core/src/model/error_taxonomy.rs](file://core/src/model/error_taxonomy.rs)
- [core/src/model/llm.rs:1450-1797](file://core/src/model/llm.rs#L1450-L1797)

### 组件五：tokenizer.rs 的文本分词与计费关联

`tokenizer.rs` 负责按模型族估算 token 数量，并与 `TokenUsage` 联动：

- 流式路径中，`completion_tokens` 来自首块或流末的 `usage`，`prompt_tokens` 为 0（缓存命中路径下明确记 0，与服务端缓存计量口径一致）。
- `record_with_trace` / `record_attributed_with_trace_latency` 把模型名、`TokenUsage`、trace attribution 写入进程级台账，因此缓存命中省下的 token 也必须落账，否则历史用量与成本会少记。
- `cache_reported` 字段区分“字段缺失”与“命中为 0”，报告层据此给出诚实的服务端 KV 缓存命中率。

**本节数据来源**
- [core/src/model/tokenizer.rs](file://core/src/model/tokenizer.rs)
- [core/src/model/llm.rs:360-460](file://core/src/model/llm.rs#L360-L460)
- [core/src/model/llm.rs:2350-2700](file://core/src/model/llm.rs#L2350-L2700)

### 组件六：provider.rs 中的提供者常量注册表与命名约定

提供者常量与命名约定在 `provider_protocol.rs` 中集中维护：id 到协议语义的映射是“唯一事实源”，`LLMProvider` 枚举本身只承载协议语义。新增 Provider 时应在此处补充映射项，而不是在多处散落硬编码。

命名约定要点：

- `provider.id`（config.yaml 中 `model.provider`）应小写、短横线风格，便于持久化与对比。
- `base_url` 必须以协议头与尾 `/` 规范化后再比较，避免大小写与斜杠差异导致精确匹配失败。
- Anthropic 与 AnthropicCompatible 虽协议相同，但鉴权头不同，必须作为独立项注册，否则会有一半网关 401。

**本节数据来源**
- [core/src/model/provider_protocol.rs](file://core/src/model/provider_protocol.rs)

## 依赖关系分析

```mermaid
graph LR
    Cargo["core/Cargo.toml"]
    Cfg["config.yaml<br/>[model] 段"]
    Oq["opensquilla.toml<br/>示例"]
    Mod["model/mod.rs"]
    LLM["model/llm.rs"]
    Router["model/router.rs"]
    Sel["model/selector.rs"]
    Fov["model/failover.rs"]
    Tok["model/tokenizer.rs"]
    Prov["model/provider_protocol.rs"]
    Etax["model/error_taxonomy.rs"]

    Cargo --> LLM
    Cargo --> Router
    Cargo --> Sel
    Cargo --> Fov
    Cargo --> Tok
    Cfg --> LLM
    Oq --> LLM
    Mod --> LLM
    Mod --> Router
    Mod --> Sel
    Mod --> Fov
    LLM --> Tok
    LLM --> Prov
    LLM --> Etax
    Router --> Sel
    Router --> LLM
    Sel --> Fov
```

**图源说明**
- [core/src/model/mod.rs:1-80](file://core/src/model/mod.rs#L1-L80)
- [core/Cargo.toml](file://core/Cargo.toml)
- [config.yaml:1-36](file://config.yaml#L1-L36)
- [pyengine/opensquilla.toml.example](file://pyengine/opensquilla.toml.example)

**本节数据来源**
- [core/src/model/mod.rs:1-80](file://core/src/model/mod.rs#L1-L80)
- [core/Cargo.toml](file://core/Cargo.toml)

## 性能考虑

- **超时默认值已由 60s 提升到自适应 Standard 档（约 180s）**，避免长思考模型在 reasoning 阶段被误判为“请求超时”。调用方可通过 `with_timeout_secs(secs)` 只上调不缩短用户显式配置。
- **共享 reqwest::Client 按 `(base_url, timeout_secs)` 复用**，重建不会泄漏连接池；`with_timeout_secs` 只在传入值大于当前值时重建。
- **前缀缓存**：非流式通过 `PrefixCache` 做键匹配；流式路径在 A1 分支使用 `semantic_layer.exact_arc()`，与 `chat_complete_with_tools_cached` 使用同一个 key 口径（稳定前缀重排 + 完整请求体 + 工具定义），否则 `client_hit_rate` 结构性恒为 0。
- **流式首 token 时延**：以请求真正发出的时刻为基准，而非解析或回调时刻。
- **decode/parse 失败走 retry 而非直接报错**（v3.2 起），避免真实 LLM 长推理时偶发连接中断/分块损坏造成外层重试机会浪费。
- **重试退避幂等增长**，避免瞬时抖动引发风暴；回环端点 + 1s 超时场景下固定 `attempts = 1`，不让已确定的失败被拖长。

## 故障排查指南

| 现象 | 可能原因 | 排查思路 |
|---|---|---|
| 证书校验失败 | 自建 HTTPS 端点缺少可信 CA | 检查 `base_url` 是否为 `https`，必要时在自定义 transport 中注入证书；查看日志中 `network failure` 的 `detail` |
| `base_url` 拼写错误 | 漏写 `https://`、大小写不一致、遗漏 `/v1` | `build_chat_url` 只补 `/v1` 不补协议头，请确认输入；观察最终 URL 是否拼出 `/v1/v1/...` |
| 请求 404 | `base_url` 末尾 `/` 残留、`/v1` 重复拼接、`wire_api` 设置错误 | 核对 `model.base_url` 与 `model.wire_api`；本地 Ollama 默认已含 `/v1` |
| 401 Unauthorized | `api_key` 为空或非法头字符、AnthropicCompatible 误发 `x-api-key` | 日志中会 warn “API key 含非法请求头字符，未发送默认鉴权头”；确认 `provider` 与 `base_url` 组合是否落在 AnthropicCompatible 分支 |
| `model name` 不匹配 | 本地权重或网关期望的别名不同（如 `deepseek-flash`） | 检查 `model.model_name` 与模型档案中的 alias；V4 系列需回显 `reasoning_content` |
| 工具调用不生效 | 未注入 `tools`、assistant.tool_calls 缺失、Qwen 模板未被 Ollama 识别 | 确认请求体含 `tools` 数组；`bridge_content_action` 可作为 fallback 解析 `{tool,args}` 形式 |
| 用量为 0 或暴涨 | `cache_reported` 误判、流式 usage 归属 session 为空 | 检查 `parse_response` 分支是否命中 Chat/Responses 形态；流式路径在 `tokio::spawn` 前取出 `usage_session` |
| 限流后持续失败 | 重试退避未生效、超出 `MAX_RETRIES` 硬上限 | 查看 `last_error` 中记录的 `provider_code`；可通过 `MARGUERITE_LLM_MAX_RETRIES` 调整 |

关键调试开关：

- `MARGUERITE_DEBUG_PROBE=1` 开启探针输出，打印 `[CACHE-OBS]`、`[PROBE-cc]` 行（进程级原子开关，默认完全静默）。
- `tracing` target `marguerite.model.llm` debug 级别可看到 `chat request message shape`，用于核对 role/`reasoning_content`/`tool_calls` 实际注入情况。
- `marguerite/model/llm.rs` 中的 `probe_line_count()` 可在单测中验证默认零输出。

**本节数据来源**
- [core/src/model/llm.rs:1450-1797](file://core/src/model/llm.rs#L1450-L1797)
- [core/src/model/llm.rs:2000-2350](file://core/src/model/llm.rs#L2000-L2350)
- [core/src/model/error_taxonomy.rs](file://core/src/model/error_taxonomy.rs)

## 结论

模型适配与选路子系统通过 `LLMProvider` 抽象 + `LLMConfig::from_model_config` 装配 + `LLMClient` 请求封装，把五类 Provider 收敛到同一套 URL、Header、Body、Response 解析流水线；`router.rs` 与 `selector.rs` 负责按 tier、复杂度、能力契约做路由与降级；`failover.rs` + `error_taxonomy.rs` 把 429/502/503/504/超时归入可重试语义；`tokenizer.rs` + `TokenUsage` 把 token 计数与预算台账打通。配置侧由 `config.yaml` 的 `[model]` 段驱动，`core/Cargo.toml` 声明依赖，opensquilla.toml 作为 Python 侧参考；三者通过 `from_model_config` 与 `provider_for_id` 串成一条清晰的数据链，新增 Provider 只需在 `provider_protocol.rs` 补充事实源即可。