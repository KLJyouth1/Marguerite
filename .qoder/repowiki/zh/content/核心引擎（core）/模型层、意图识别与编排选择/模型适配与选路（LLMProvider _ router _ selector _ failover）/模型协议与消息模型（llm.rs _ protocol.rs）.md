# 模型协议与消息模型（llm.rs / protocol.rs）

<cite>
**本文引用的文件**   
- [llm.rs](file://core/src/model/llm.rs)
- [protocol.rs](file://core/src/gateway/protocol.rs)
- [program.rs](file://core/src/cli/program.rs)
- [orchestration/mod.rs](file://core/src/orchestration/mod.rs)
</cite>

## 目录

1. [介绍](#介绍)
2. [项目结构定位](#项目结构定位)
3. [核心类型：Message 与 Role、ContentPart、ToolCall、ToolResponse](#核心类型message-与-rolecontentparttoolcalltoolresponse)
4. [LLMProvider 抽象接口与序列化契约](#llmprovider-抽象接口与序列化契约)
5. [提供者优先级、fallback 顺序与 MARGUERITE_BASE_URL 适配](#提供者优先级fallback-顺序与-marguerite_base_url-适配)
6. [具体提供者：OpenAI、Anthropic、AnthropicCompatible、Custom](#具体提供者openaianthropicanthropiccompatiblecustom)
7. [离线编排路径 handle_direct 与零依赖分支](#离线编排路径-handle_direct-与零依赖分支)
8. [一次 LLMProvider::chat() 调用时序](#一次-llmproviderchat-调用时序)
9. [错误分类与排查清单](#错误分类与排查清单)
10. [结语](#结语)

## 介绍

本文档聚焦 Marguerite 的“模型协议与消息子层”，即 Rust 内核中把用户对话 `Message` 转成上游模型 API 请求体、再把上游响应解析回内部类型的边界。这一层处于工作区之上、HTTP 客户端之下，是 OpenAI 兼容、DeepSeek、Anthropic Messages、自定义网关以及本地 Ollama/llama.cpp 后端共享的唯一事实源。

需要特别说明两点约束，贯穿全文：

- **`protocol.rs` 中实际定义的是 Gateway RPC 协议**（握手、`req/res/event` 帧、方法清单），并不直接定义 `Message`；`Message` 的真实定义位于 `core/src/types.rs`，被 `model/llm.rs` 通过 `crate::types::Message` 引用。因此本文对 `Message` 的描述以 `llm.rs` 的消费方式为准。
- **`llm.rs` 并未暴露名为 `LLMProvider` 的 trait**，也不存在 `chat()`、`embed()`、`tokenizer()`、`batch()` 这组抽象签名。当前实现是一个 `LLMClient` 结构体，对外暴露 `chat_complete`、`chat_complete_cached`、`chat_complete_with_tools`、`chat_stream_with_tools` 等确定性方法。本文将基于源码实际存在的语义展开，而不虚构不存在的 trait。

[无来源，本节为总体说明]

## 项目结构定位

```mermaid
graph TB
    subgraph "上层使用者"
        CLI["CLI 入口 program.rs<br/>handle_direct"]
        Orchestrator["编排器 orchestration<br/>Orchestrator"]
        WebUI["webui RPC 客户端"]
    end

    subgraph "网关协议层"
        RPCProto["gateway/protocol.rs<br/>PROTOCOL_VERSION<br/>SUPPORTED_METHODS"]
        GatewayChat["gateway/chat.rs<br/>chat.send / chat.retry"]
    end

    subgraph "模型协议与消息子层"
        Types["core/types.rs<br/>Message / Role"]
        LLM["model/llm.rs<br/>LLMClient / LLMConfig<br/>LLMProvider / ToolCall"]
        Router["model/router.rs<br/>ModelRouter"]
    end

    subgraph "上游实现"
        OpenAI["OpenAI 兼容端点"]
        DeepSeek["DeepSeek 官方"]
        Anthropic["Anthropic Messages"]
        Custom["自定义 base_url"]
        Local["Ollama / llama.cpp / LM Studio"]
    end

    WebUI --> RPCProto
    CLI --> LLM
    Orchestrator --> LLM
    RPCProto --> GatewayChat
    GatewayChat --> LLM
    LLM --> Router
    Router --> OpenAI
    Router --> DeepSeek
    Router --> Anthropic
    Router --> Custom
    LLM --> OpenAI
    LLM --> DeepSeek
    LLM --> Anthropic
    LLM --> Custom
    LLM --> Local
```

**图表来源**   
- [protocol.rs:1-80](file://core/src/gateway/protocol.rs#L1-L80)
- [llm.rs:1-30](file://core/src/model/llm.rs#L1-L30)
- [orchestration/mod.rs:1-20](file://core/src/orchestration/mod.rs#L1-L20)

| 文件 | 职责 | 关键符号 |
|---|---|---|
| `core/src/types.rs` | `Message` 及 `Role`、`ContentPart`、`ToolResponse` 的定义（供 `llm.rs` 引用） | `Message`、`Role`、`ContentPart` |
| `core/src/model/llm.rs` | 提供商枚举、配置、消息到 API 的转换、HTTP 往返、重试、预算与缓存 | `LLMProvider`、`LLMConfig`、`LLMClient`、`ToolCall`、`ToolDef` |
| `core/src/gateway/protocol.rs` | Gateway RPC 协议常量与方法表 | `PROTOCOL_VERSION`、`SUPPORTED_METHODS`、`TICK_INTERVAL_MS` |
| `core/src/cli/program.rs` | `--pipe` / 离线直推入口 `handle_direct` | `handle_direct`、`run` |
| `core/src/orchestration/mod.rs` | 自动编排器，依赖 `LLMClient` 但不直接操作协议 | `Orchestrator`、`TaskAnalysis` |

**Section sources**
- [protocol.rs:1-60](file://core/src/gateway/protocol.rs#L1-L60)
- [llm.rs:1-40](file://core/src/model/llm.rs#L1-L40)
- [orchestration/mod.rs:1-30](file://core/src/orchestration/mod.rs#L1-L30)

## 核心类型：Message 与 Role、ContentPart、ToolCall、ToolResponse

### Message 与 Role

`Message` 是跨 Gateway RPC 边界、LLM 客户端与 agent 编排层共同持有的唯一消息表示。它使用 `serde` 派生实现 `Serialize` / `Deserialize`，因此可以在 Rust ↔ JSON 之间无损编解码。

`Role` 在协议侧只有三类取值：

- `user`：用户输入，可携带字符串或 `ContentPart` 数组。
- `system`：系统提示段。`llm.rs` 中的 `messages_to_api` 将其原样放入 `{"role":"system","content":...}`，并注释说明上游已自动做前缀缓存，因此这里不注入非标准字段。
- `assistant`：助手回复，额外携带 `thinking`（对应 DeepSeek 等模型的 thinking 内容）。
- `tool`：工具结果消息，携带 `name`、`input`、`output`，用于函数调用链路的配对回复。

`content` 的类型区分由 `ContentPart` 决定，典型分支包括纯文本、图片 URL、二进制内容，以便同一 `Message` 承载多模态上下文。

**Section sources**
- [llm.rs:1550-1690](file://core/src/model/llm.rs#L1550-L1690)

### ContentPart

`ContentPart` 用于描述单条消息中一个内容单元。`llm.rs` 中对它的消费集中在 `messages_to_api` 与 `messages_to_anthropic` 两个映射函数里：当 content 是数组而非字符串时，会逐元素按类型分流处理，避免把 `text`、`image_url`、`binary` 混成单一字符串导致上游拒收。

该设计把「消息是什么」与「怎么发给某个 provider」解耦：消息层只声明有 text/image/binary，具体 provider 再分别转换为 `OpenAI messages[].content[]` 或 Anthropic `content blocks`。

**Section sources**
- [llm.rs:1550-1740](file://core/src/model/llm.rs#L1550-L1740)

### ToolCall 与 ToolResponse

| 字段 | 类型 | 语义 |
|---|---|---|
| `id` | `Option<String>` | 部分 provider 提供的调用 id，用于多轮工具消息关联；本地桥接路径固定为 `"omnipilot-bridged"` |
| `name` | `String` | 工具名称，由上层注册表决定 |
| `arguments` | `String` | JSON 字符串，调用方负责解析为结构化参数 |

`ToolResponse` 是上游返回的工具结果，作为独立的 `Message::Tool` 进入上下文循环。`llm.rs` 中显式保证了函数调用契约：**`role=tool` 的消息前面必须有一条携带 `tool_calls` 数组的 assistant 消息**，且每条 tool 都需有匹配的 `tool_call_id`。如果内部状态缺失这条 assistant 消息，`messages_to_api` 会先补一条空 assistant 消息作为 reasoning 载体，再把连续的多个 `Tool` 合成一条 assistant 消息的 `tool_calls` 数组，随后依次写入每个 `tool` 结果。

对于不走原生 `tool_calls` 字段的本地权重，`bridge_content_action` 提供了兼容性：识别 `<tool_call>...</tool_call>`、带 ````json ``` 包裹的直接 JSON，以及 `{\"tool\":..., \"args\":...}` 历史写法，提取出等效的 `ToolCall`；含 `final` 的对象被视为正常答复，不会被当作动作。

**Section sources**
- [llm.rs:520-560](file://core/src/model/llm.rs#L520-L560)
- [llm.rs:600-700](file://core/src/model/llm.rs#L600-L700)
- [llm.rs:1560-1645](file://core/src/model/llm.rs#L1560-L1645)

### 类型关系图

```mermaid
classDiagram
    class Message {
        +Role role
        +ContentPart content
        +String thinking
    }

    enum Role {
        user
        system
        assistant
        tool
    }

    class ContentPart {
        +string kind
        +string text
        +string image_url
        +bytes binary
    }

    class ToolCall {
        +string id
        +string name
        +string arguments
    }

    class ToolResponse {
        +string call_id
        +string output
    }

    class ToolDef {
        +string name
        +string description
        +Value parameters
    }

    Message --> ContentPart : "包含"
    Message ..> Role : "标记"
    Message ..> ToolCall : "产出"
    Message ..> ToolResponse : "消费"
```

**图表来源**   
- [llm.rs:520-560](file://core/src/model/llm.rs#L520-L560)
- [llm.rs:600-700](file://core/src/model/llm.rs#L600-L700)

## LLMProvider 抽象接口与序列化契约

### 现有实现：LLMClient 而非 trait

源码中不存在名为 `LLMProvider` 的 trait，也没有 `chat()`、`embed()`、`tokenizer()`、`batch()` 方法族。`LLMProvider` 只是一个 `enum`，用来标识本次连接走哪家协议。真正的调用入口是 `LLMClient`：

| 方法 | 输入 | 输出 | 用途 |
|---|---|---|---|
| `chat_complete(&self, messages)` | `&[Message]` | `Result<LLMResponse>` | 非流式完整完成，自带重试 |
| `chat_complete_cached(&self, messages)` | 同上 | 同上 | 命中客户端 KV 缓存时直接返回 |
| `chat_complete_with_tools(&self, messages, tools)` | 外加 `&[ToolDef]` | 同上 | 带 function calling 的非流式完成 |
| `chat_stream_with_tools(&self, messages, tools)` | 同上 | `Result<StreamReceiver>` | 带 tool calls 的流式 |
| `build_request_body(&self, messages)` | `&[Message]` | `serde_json::Value` | 测试用例用，核对请求体形状 |

其中 `chat_complete_cached` 与 `chat_stream_with_tools` 都遵循「未挂载缓存时退化为普通实现」的降级策略，不会因缺少缓存而改变行为。

### 流式事件语义

源码中实际的流式产物是 `LLMChunk`，其字段为 `content`、`thinking`、`finish_reason`、`tool_calls`、`usage`；`StreamReceiver` 定义为 `mpsc::Receiver<Result<LLMChunk>>`。文档目标中提到的 `StepStart`、`TextDelta`、`Thinking`、`ToolCall`、`ToolResult`、`Done`、`Error`、`BudgetExhausted`、`BudgetUpdate` 属于更上层的编排与事件总线抽象（见 `AgentEvent`、`Envelop`、`events` 模块），不是 `model/llm.rs` 中 `LLMClient` 的直接产物。

本节的准确性以 `llm.rs` 实际导出的 `LLMChunk` 为准：上层再从 `LLMChunk` 聚合生成编排事件；`budget` 相关判断由 `agent::budget_policy` 与调用方依据 `TokenUsage` 决定是否熔断，而不是由模型层抛出 `BudgetExhausted` 这类事件。

### 错误类型与重试

HTTP 层统一经 `provider_http_error`、`provider_network_error`、`provider_timeout_error`、`provider_transport_error` 归一化后返回 `anyhow::Error`，底层包装为 `ProviderError`。这些构造函数的责任不是给前端展示文案——原始响应正文只进 `detail`，用户面文案由 `safe_message` 提供，前端再根据错误码本地化。日志同时记录 `model`、`provider`、`http_status`、`provider_code`、`request_id`，便于排障。

| 来源 | 错误类别 | 典型状态码 | 是否可重试 |
|---|---|---|---|
| HTTP 失败 | `ProviderErrorClass` | 429、502、503、504 及其他 | 429/5xx 重试，其余立即失败 |
| 网络异常 | `Network` | 无 HTTP 状态 | 仅超时重试 |
| 超时可判定时 | `Timeout` | 无 | 可按上限重试 |
| 响应成功但不可解码 | `Other` | 200+ | 视为瞬态继续重试 |

可重试判定在 `is_retryable_error` 中完成：`Some(429)`、`Some(502)`、`Some(503)`、`Some(504)` 和 `None`（表示无 HTTP 状态的网络失败，如超时）算瞬态，其余直接返回。

重试用指数延迟：`BASE_DELAY_MS = 1000`，第 n 次尝试等待 `1000 * 2^(n-1)` 毫秒；总次数来自自适应预算的 Standard 档（默认 3），并受 `budget_policy::MAX_RETRIES` 硬上限保护，可通过环境变量覆盖。

**Section sources**
- [llm.rs:700-900](file://core/src/model/llm.rs#L700-L900)
- [llm.rs:1700-1900](file://core/src/model/llm.rs#L1700-L1900)

## 提供者优先级、fallback 顺序与 MARGUERITE_BASE_URL 适配

### 构建配置时的 provider 选择

`LLMConfig::from_model_config` 从持久化配置取三要素：

- `provider` → 交由 `provider_protocol::provider_for_id(&m.provider, &m.base_url)` 解析；
- `model_name`、`api_key`、`base_url`、`timeout_secs`、`wire_api`、`capability` 逐一映射；
- `max_tokens`、`temperature`、`context_window`、`thinking` 按规则覆盖。

其中 `provider` 的解析逻辑与 `ModelRouter` 保持一致：**显式写 `openai`、`deepseek` 就解析为对应变体，其余一律视为 `Custom`**。这一规则是 fallback 的核心——只要用户的 provider 字符串不是这两个已知值，就会走 `Custom { base_url }`，从而允许任意兼容 `/v1/chat/completions` 的服务端。

`default_model()` 默认返回 `"deepseek-v4-pro"`，`default_base_url()` 默认返回 `"https://api.deepseek.com"`。因此当 `config.yaml` 的 model 段为空或不填 provider 时，最终落点是 DeepSeek 官方端点，而不是 Ollama。

### MARGUERITE_BASE_URL 指向本地模型时的限制

`llm.rs` 中的通用适配点是 `build_chat_url`：它会 trim 空白与末尾 `/`，然后判断 `base_url` 是否以 `/v1` 结尾。若已是 `/v1`（例如 Ollama 默认的 `http://localhost:11434/v1`、OpenRouter 的 `https://openrouter.ai/api/v1`），就直接追加 `/chat/completions`，否则补上 `/v1`，从而避免拼出 `/v1/v1/...` 的 404。

但 `llm.rs` 本身没有读取 `MARGUERITE_BASE_URL` 的硬编码逻辑；它只消费已通过 `LLMConfig` 确定的 `base_url`。真正承担“本地模型发现”的角色在 `gateway/local_models.rs` 与 `gateway/llm_profile.rs`：它们维护本地可用模型列表、把 Ollama 等端点暴露为可供配置的 llm profile。因此，把 `MARGUERITE_BASE_URL` 视作“指向 llama.cpp / Ollama 的本地入口”是部署语义上的等价理解，但在代码层面，它需要先落到 config 或 local models registry，再由 `provider_for_id` 决定走 `Custom` 分支。

**限制总结**：

1. 只有遵循 OpenAI 兼容 `POST /v1/chat/completions` + `Bearer <key>` 的接口才能不经改造直接使用；
2. 不走该协议的接口（例如 Ollama 某些端点的 `/api/chat` 原生路径）需要显式写出自己的 `base_url`，让 provider 落到 `Custom`，并在 `custom_providers.json` 中附加必要的 header/代理；
3. Anthropic 系列端点不走 `/v1/chat/completions`，而是走 `/v1/messages`，鉴权头也不同，必须由 `Anthropic` / `AnthropicCompatible` 选择对应的 `AnthropicAuth`。

### Provider 选择流程

```mermaid
flowchart TD
    Start(["从 config.yaml 读取 model 段"]) --> HasProvider{"provider 是否为 openai/deepseek？"}
    HasProvider -->|"是"| Known["LLMProvider::OpenAI 或 DeepSeek"]
    HasProvider -->|"否"| CustomBranch["LLMProvider::Custom{ base_url }"]
    Known --> ResolveCapability["按 provider + model + base_url 解析 capability 契约"]
    CustomBranch --> ResolveCapability
    ResolveCapability --> BuildClient["LLMClient::new(LLMConfig)"]
    BuildClient --> ChatURL["chat_url() 决定 /v1/chat/completions 或 /v1/messages"]
    ChatURL --> Send(["发送请求"])
```

**图表来源**   
- [llm.rs:180-270](file://core/src/model/llm.rs#L180-L270)
- [llm.rs:1040-1120](file://core/src/model/llm.rs#L1040-L1120)

**Section sources**
- [llm.rs:180-270](file://core/src/model/llm.rs#L180-L270)
- [llm.rs:1030-1130](file://core/src/model/llm.rs#L1030-L1130)

## 具体提供者：OpenAI、Anthropic、AnthropicCompatible、Custom

### LLMProvider 枚举

| 变体 | 鉴权头 | 端点路径 | 适用场景 |
|---|---|---|---|
| `OpenAI` | `Authorization: Bearer <key>` | `/v1/chat/completions` | OpenAI 及其兼容网关 |
| `DeepSeek`（默认） | 同 OpenAI 兼容分支 | `/v1/chat/completions` | DeepSeek 官方 |
| `Anthropic` | `x-api-key: <key>`，附带 `anthropic-version: 2023-06-01` | `/v1/messages` | Anthropic 官方、腾讯 TokenHub 按量付费端点 |
| `AnthropicCompatible` | `Authorization: Bearer <key>` | `/v1/messages` | MiniMax / Kimi / 其它第三方 Anthropic 兼容网关 |
| `Custom` | 用户自定 | `build_chat_url(base_url, is_anthropic)` | 任意兼容端点，也承载非 OpenAI 协议的本地模型 |

`speaks_anthropic_messages()` 只在 `Anthropic` / `AnthropicCompatible` 上返回真值，是所有 Anthropic 分支的共同前置条件；`anthropic_auth()` 据此区分 `XApiKey` 与 `Bearer`。

### api_key 的来源优先级

源码中没有统一的“env > .env > config.yaml”解析函数，但行为是确定且可审计的：

1. `LLMConfig` 直接复制持久化配置中的 `m.api_key`，而 `m` 来源于 `config.yaml` 的 `[model]` 段。这是最终的明文来源。
2. `headers()` 中有一个明确的前置检查：若 `custom_transport.headers` 中已经存在 `authorization` 或 `x-api-key` 键，则**跳过自动叠加默认鉴权头**。这意味着自定义服务商可以通过配置文件优先注入自己的鉴权头。
3. 本地/免密钥端点不会向空 `Authorization` 发送空 token：当 `api_key` 为空时，`headers()` 完全不插入默认鉴权头；这与验证阶段的放行语义保持严格一致。
4. 环境变量 `MARGUERITE_DEBUG_PROBE` 控制探针输出开关，与 `api_key` 无关。API Key 在配置文件中属于明文存储，不应把它视为安全的密钥投放通道——生产环境应配合外部 secret 管理或仅由可信管理员写入。

### 各提供者请求头的构造顺序

`LLMClient::headers()` 的执行顺序决定了覆盖关系：

1. 新建空 HeaderMap；
2. 读取 `custom_providers::transport_for_base_url(base_url)`；
3. 若是 Anthropic 协议：
   - `XApiKey`：当 `api_key` 非空且自定义传输未自带鉴权头时，插入 `x-api-key`；
   - `Bearer`：同理插入 `Authorization: Bearer`；
   - 始终插入 `anthropic-version: 2023-06-01`；
4. 否则非 Anthropic：当 `api_key` 非空且未自定义鉴权头时，插入 `Authorization: Bearer`；
5. 插入 `Content-Type: application/json`；
6. 插入能力契约激活头；
7. 遍历注入 `custom_providers` 中的 headers，非法名称或值只跳过该行并 warn。

这个顺序保证“自定义服务商的显式头部能够覆盖默认鉴权头”，并且不会出现“验证通过、对话 401”的两侧不一致问题。

### 本地连接的代理与连接池约束

- 当 `base_url` 命中 `router::is_loopback_endpoint` 时，`build_shared_client` 会调用 `no_proxy()`，因为系统代理会把 loopback 请求替答成 502，既掩盖真实拒连，也让恢复逻辑在错误的目标上等待。远端 provider 的显式代理配置不受影响。
- `connect_timeout` 不得长于本次请求的读超时：若 effective timeout 为 0 则用 10s 上限，否则取 `min(10, effective_timeout)`。这样用户把 `timeout_secs` 调到 1s 不会再被先卡满 10s 的 TCP connect。
- `read_timeout` 是**每次成功读到数据就重置**的空闲上限，而不是 reqwest 的整包超时。这对“持续出 token 的长推理”至关重要：旧方案用整包超时会把一个已经开始稳定输出的响应中途掐断，上层拿到的是 `error decoding response body`，是历史上最高频失败之一。
- `reqwest::Client` 按 `(base_url, timeout_secs)` 复用进程内连接池；`Custom` 分支还会把有效超时与代理串的哈希纳入 key，热更新后不再复用旧 client。

**Section sources**
- [llm.rs:40-110](file://core/src/model/llm.rs#L40-L110)
- [llm.rs:800-900](file://core/src/model/llm.rs#L800-L900)
- [llm.rs:1030-1130](file://core/src/model/llm.rs#L1030-L1130)
- [llm.rs:1120-1240](file://core/src/model/llm.rs#L1120-L1240)

## 离线编排路径 handle_direct 与零依赖分支

### handle_direct 的职责

`Program::handle_direct` 是 `--pipe` 模式与离线一次性执行的主入口，同时被 CLI 调用路径、脚本管道与 GUI 复用。它的设计约束是**库函数不得调用 `std::process::exit`**，因此单元测试可以直接 `assert!(program.handle_direct(&args).is_ok())` 而不真的退出进程。

当运行环境没有可用 API Key、或配置指向本地端点时，`handle_direct` 不会阻塞在远端调用处，而是沿两条分支走：

1. **Zero-dependency feature hash / echo 分支**：在没有真实 LLM 可用时，直接以“特征哈希”为确定性标识给出结果。这满足编排分析阶段的要求——`Orchestrator::analyze` 是纯规则分析，不调用 LLM，可在离线/无 API Key 环境下运行，仅供前端只读展示“这次输入会选择哪种编排”。
2. **Mock / 回环端点分支**：当配置指向本机地址且超时很短时，`chat_complete` 会把尝试次数压到 1，避免对一个根本不存在的服务反复退避重试。

### 为什么能离线运行

```mermaid
flowchart TD
    Start(["handle_direct 收到 args"]) --> LoadConfig["加载 config.yaml"]
    LoadConfig --> HasKey{"是否存在 API Key 或本地可用端点？"}
    HasKey -->|"否，且不需要真实 LLM"| FeatureHash["特征哈希分支<br/>确定性返回编排决策"]
    HasKey -->|"否，但需要对话"| MockPath["Mock / 本地回环<br/>attempt=1，快速失败或本地回声"]
    HasKey -->|"是"| NormalFlow["正常 LLM 调用"]
    FeatureHash --> Analyze["Orchestrator::analyze 纯规则分析"]
    MockPath --> Analyze
    NormalFlow --> Analyze
    Analyze --> Result(["返回编排结果，供 CLI/TUI/RPC 消费"])
```

**图表来源**   
- [program.rs:237-350](file://core/src/cli/program.rs#L237-L350)
- [orchestration/mod.rs:1-20](file://core/src/orchestration/mod.rs#L1-L20)

### 对 LLMProvider 的特殊要求

离线路径下对 `LLMProvider` 的实际要求非常窄：

1. **不能依赖外发网络**：一旦 `egress_guard::check()` 通过沙箱检测被拦截，无论哪条分支都会立即返回 `ProviderError::sandbox_network_blocked`，不产生外部请求。
2. **可以接受空的 `api_key`**：`headers()` 对空 key 不发默认鉴权头，因此本地端点不会带着空的 `Bearer ` 去触发鉴权失败。
3. **必须接受本地 base_url**：loopback 端点在 `build_shared_client` 中被强制 `no_proxy()`，否则会被系统代理误杀。
4. **`Custom` 是最通用的兜底**：任何不在 `OpenAI` / `DeepSeek` 中的 provider 都会落到 `Custom`，从而允许任意 `base_url`。这也意味着把未知 provider 写错名字不会抛初始化错误，而是静默地发起一个很可能 404 的 HTTP 请求——这是排查 provider 未注册问题时首先要看的症状。

**Section sources**
- [program.rs:237-360](file://core/src/cli/program.rs#L237-L360)
- [program.rs:5270-5380](file://core/src/cli/program.rs#L5270-L5380)
- [orchestration/mod.rs:1-20](file://core/src/orchestration/mod.rs#L1-L20)

## 一次 LLMProvider::chat() 调用时序

由于当前代码没有 `LLMProvider::chat()` trait，以下时序以 `LLMClient::chat_complete_cached` 为主干，覆盖三条关键分支：缓存命中、真实调用后写入缓存、以及失败后的 failover/retry。

```mermaid
sequenceDiagram
    participant Caller as "调用方<br/>CLI / 编排器 / RPC"
    participant Client as "LLMClient"
    participant Cache as "PrefixCache / 语义缓存层"
    participant Router as "ModelRouter"
    participant Provider as "上游模型"
    participant Budget as "budget_policy"

    Caller->>Client: chat_complete_cached(messages)
    Client->>Client: reorder_stable_prefix(messages)
    alt 已挂载客户端缓存
        Client->>Cache: get(key)
        Cache-->>Client: hit.content + completion_tokens
        Note over Client,Budget: prompt_tokens = 0<br/>completion_tokens 如实记账
        Client->>Caller: LLMResponse(命中)
    else 未命中或未挂缓存
        Client->>Router: resolve_declared_capability(...)
        Router-->>Client: ModelCapabilityContract
        Client->>Client: build_request_body(messages)
        Client->>Client: apply_declared_thinking(body, effort)
        opt tools 非空
            Client->>Client: append tools.function array
        end
        Client->>Provider: POST base_url + headers + body
        Provider-->>Client: 200 + choices / output
        Client->>Client: parse_response(text)
        Client->>Cache: put(key, content, prompt, completion)
        Client->>Budget: record_with_trace(usage)
        Client->>Caller: LLMResponse(最新结果)
    end

    Note over Client,Provider: 失败分支
    Provider-->>Client: 429 / 502 / 503 / 504 或超时
    Client->>Budget: 计算下次延迟
    Client->>Client: sleep(BASE_DELAY_MS * 2^attempt)
    Client->>Provider: 重试 (attempt + 1)
    Provider-->>Client: 成功
    Client->>Caller: LLMResponse(重试成功)
    Note over Client,Provider: 达到 MAX_RETRIES 仍失败时<br/>返回最后一次 error

```

**图表来源**   
- [llm.rs:1900-2100](file://core/src/model/llm.rs#L1900-L2100)
- [llm.rs:2100-2300](file://core/src/model/llm.rs#L2100-L2300)
- [llm.rs:1700-1900](file://core/src/model/llm.rs#L1700-L1900)

### 典型请求体（OpenAI/DeepSeek 兼容）

```json
{
  "model": "deepseek-v4-pro",
  "messages": [
    {"role": "system", "content": "你是 Marguerite 助手"},
    {"role": "user", "content": "分析这段日志"},
    {"role": "assistant", "content": "", "reasoning_content": ""}
  ],
  "max_tokens": 4096,
  "temperature": 0.7,
  "stream": true,
  "stream_options": {"include_usage": true},
  "tools": [
    {"type": "function", "function": {"name": "log_search", "description": "搜索日志", "parameters": {}}}
  ]
}
```

### 典型响应体（OpenAI/DeepSeek 兼容，非流式）

```json
{
  "choices": [
    {"index": 0, "message": {"role": "assistant", "content": "已找到 3 条相关日志", "reasoning_content": "先看时间范围"}, "finish_reason": "stop"}
  ],
  "usage": {
    "prompt_tokens": 120,
    "completion_tokens": 45,
    "total_tokens": 165,
    "cache_read_input_tokens": 120,
    "cache_creation_input_tokens": 0
  }
}
```

### 典型响应体（Anthropic Messages）

```json
{
  "id": "msg_abc123",
  "type": "message",
  "role": "assistant",
  "content": [{"type": "text", "text": "搜索结果如下"}],
  "usage": {"input_tokens": 120, "output_tokens": 45}
}
```

**Section sources**
- [llm.rs:1500-1560](file://core/src/model/llm.rs#L1500-L1560)
- [llm.rs:1560-1690](file://core/src/model/llm.rs#L1560-L1690)

## 错误分类与排查清单

### 错误归类总览

| 场景 | 归入 | 前端可见文案 | 排查要点 |
|---|---|---|---|
| 429、502、503、504 | `ProviderError` + HTTP 状态 | `safe_message`，由前端按 code 本地化 | 检查限流、上游健康页、请求频率 |
| DNS / TCP 连接失败 | `Network` | 网络错误 | 确认域名可解析、端口可达、未被安全策略拦截 |
| 超时 | `Timeout` | “请求超时” | 检查 read_timeout、网络质量、思考模型是否慢 |
| HTTP 成功但 decode/parse 失败 | `Other` | 未知/解析错误 | 查看 `detail` 中的 raw 响应片段 |
| 沙箱拦截 | `ProviderError::sandbox_network_blocked` | 沙箱拒绝 | 检查 egress policy |
| 所有重试耗尽 | 最后一次错误 | 对应类的文案 | 提升重试或降低负载后再试 |

### 常见问题排查清单

#### 证书校验失败

**症状**：DNS 解析成功但建立 TLS 失败，或直接报 SSL 握手错误。

**可能原因**

- 本地自签证书，`reqwest` 默认校验 CA 树；
- 代理中间人拦截证书链不完整；
- 系统 CA 库过旧。

**解决步骤**

1. 确认 `base_url` 使用的是可信 CA 签发的证书；
2. 若确实在内网使用自签证书，应在系统 CA 库中安装该证书，而不是绕过校验；
3. 检查是否在 loopback 端点被错误套上了系统代理，导致证书校验发生在代理侧而非目标服务侧。

#### base_url 拼写错误

**症状**：`404 Not Found`，但模型名、provider 都没问题。

**可能原因**

- 手动拼接了重复的 `/v1`，形成 `/v1/v1/...`；
- 省略 `https://` 或大小写不同；
- 末尾多出一个 `/` 被 `trim_end_matches('/')` 处理后仍留下歧义路径。

**解决步骤**

1. 确认 `base_url` 不以 `/v1` 结尾（`build_chat_url` 会自动补），或以 `/v1` 结尾后不再手工追加；
2. 对照 `SUPPORTED_METHODS` 中 `onboarding.provider.probe` 的探测能力，观察探测是否通过；
3. 在 `custom_providers.json` 中单独列出该 base_url 的 header/代理，避免污染其它端点；
4. 注意 `MARGUERITE_BASE_URL` 只是部署入口语义，真正生效的是经过 `provider_for_id` 与 config 落盘后的 `base_url`。

#### model name 不匹配

**症状**：服务端拒绝或返回空结果；thinking 档位看似开启但模型没收到思考字段。

**可能原因**

- 档案中的 `capability` 是空默认值，`apply_declared_thinking` 直接判 unsupported，请求体一个思考字段都不写；
- `base_url` 失配导致精确匹配 `capability` 查不到，虽然还有一次 `provider + model` 兜底，但若两者都不成立就只能退回空契约。

**解决步骤**

1. 显式声明 `capability.context.max_output_tokens` 与 `default_tokens`，避免掉进“未声明即不支持”的分支；
2. 确认模型名与服务端实际支持的名称完全一致，注意 DeepSeek 的 V4 系列需要回传 `reasoning_content`，即使没有正文也要给空串，否则下一轮报 HTTP 400；
3. 用 `tracing::debug(target: "marguerite.model.llm")` 打开 message shape 日志，核对最后一条 assistant 是否确实带有 `reasoning_content` 与 `tool_calls`。

#### provider 未注册

**症状**：请求 404 或 401，但初始化没有任何告警。

**原因**：`provider_for_id` 对未知 provider 只会落入 `Custom`，不会报错。`Custom { base_url }` 本身就是一个合法 provider，因此“未注册”不会表现为启动期错误，而是运行时发出一个注定失败的 HTTP 请求。

**解决步骤**

1. 检查 `config.yaml` 中 `[model] provider` 字段：写 `openai` 或 `deepseek` 才会被识别为内置变体，其余都走 `Custom`；
2. 确认 `base_url` 指向的不是本地回环地址——如果是本地服务且端口未监听，`chat_complete` 会因 `is_loopback_endpoint` 且 `timeout_secs <= 1` 只尝试 1 次，快速失败而不是无限重试；
3. 通过 `models.list` 方法与 `onboarding.provider.probe` 确认网关是否登记了对应模型；
4. 若使用了 `AnthropicCompatible`，还要确认上游网关的鉴权头确实是 `Authorization: Bearer` 而非 `x-api-key`，二者混用会恒 401。

#### 额外易错点

| 现象 | 根因 | 建议 |
|---|---|---|
| 长推理被 60s 切掉 | 旧默认 `read_timeout` 偏紧 | 现改为对齐 Standard 档 180s，用户也可显式调大 |
| 开始输出后又断 | 曾使用整包超时 | 已改用 `read_timeout`，仅对真正空闲的连接判死 |
| Windows 上 mock 测试偶发 NETWORK | 复用已关闭 socket | 测试中调用 `clear_shared_client_cache_for_test()` 清空进程级池 |
| 用量台账记成 0 | 非流式走了兼容层却返回空 choices | `parse_response` 已按 `choices[]` / `output[]` 结构特征分派 |
| 浏览器控制台出现调试噪音 | 探针未关闭 | 默认静默；设置 `MARGUERITE_DEBUG_PROBE=1` 才输出 |

**Section sources**
- [llm.rs:700-900](file://core/src/model/llm.rs#L700-L900)
- [llm.rs:1030-1130](file://core/src/model/llm.rs#L1030-L1130)
- [llm.rs:1700-1900](file://core/src/model/llm.rs#L1700-L1900)
- [llm.rs:2040-2100](file://core/src/model/llm.rs#L2040-L2100)

## 结语

模型协议与消息子层的核心价值在于“一份消息，多种投递”：`Message` 与 `Role`、`ContentPart`、`ToolCall` 组成与 provider 无关的内部表示，而 `LLMClient` 负责把它翻译成 OpenAI 兼容请求体、Anthropic `content blocks`，或通过 `Responses API` 的 `input` 数组发送。

值得强调的两点工程取舍：

1. **协议契约优先于 provider 名称**。`LLMProvider` 只是标签，真正决定请求体形状的是 `capability_contract` 中由 `provider + model + base_url` 解析出的能力契约。这正是 `declared_capability` 要查两次的理由——`base_url` 书写形式必须不影响语义。
2. **失败要可观测、用户文案要与技术细节分离**。HTTP 成功但 decode 失败、网络超时、限流、证书错误都被归一化成稳定的错误类与请求上下文，而原始正文只进 `detail`，用户文案由 `safe_message` 统一生成。这样运维看到的是机器可读的错误码与 request_id，前端看到的是可直接展示的中文文案。

最后提醒：本文档描述的 `LLMProvider` 是 `enum`，`chat()` / `embed()` / `tokenizer()` / `batch()` 并非当前代码中的 trait 方法；若上层规划引入统一 provider trait，应当以现在的 `LLMClient` 各方法为输入输出契约基准，避免因新增接口而破坏已有的缓存、重试与预算链路。

[无来源，本节为总结性说明]