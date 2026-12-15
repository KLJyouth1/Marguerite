# MCP 客户端与服务端协议

<cite>
**本文档引用的文件**
- [client.rs](file://core/src/mcp/client.rs)
- [server.rs](file://core/src/mcp/server.rs)
- [registry.rs](file://core/src/mcp/registry.rs)
- [mod.rs](file://core/src/mcp/mod.rs)
- [activation.rs](file://core/src/mcp/activation.rs)
- [host.rs](file://core/src/mcp/host.rs)
- [catalog.rs](file://core/src/mcp/catalog.rs)
- [mcp_btpanel_smoke.py](file://scripts/mcp_btpanel_smoke.py)
- [smoke_stdio.py](file://btpanel-mcp/smoke_stdio.py)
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
10. [附录：注册表与清单交互](#附录注册表与清单交互)

## 简介

本模块实现 Model Context Protocol（MCP）的**客户端**实现，用于连接外部 MCP Server 并发现与调用其工具。代码位于 `core/src/mcp/`，提供以下能力：

- **双传输通道**：HTTP JSON-RPC 与 stdio（子进程 stdin/stdout 上的 JSON-RPC）。
- **会话管理**：通过 HTTP 发起 `initialize` 握手、维持连接状态、在传输失败时自动重连一次。
- **工具注册与发现**：本地工具通过 `ToolExecutor` trait 注册；远程 MCP 工具经客户端 `tools/list` 动态发现后包装为统一执行器。
- **能力声明与版本兼容**：`initialize` 请求中携带协议版本号 `2024-11-05`，服务端据此协商兼容性。

> 注意：`McpServer` 当前仅作为测试夹具存在，文档明确说明“生产路径尚未实例化/启动”，不可宣称应用本身可作为 MCP 服务器被外部接入。

**节来源**
- [mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [server.rs:1-30](file://core/src/mcp/server.rs#L1-L30)

## 项目结构

```mermaid
graph TB
    subgraph "MCP 模块 (core/src/mcp)"
        MOD["mod.rs<br/>模块导出与 client_from_config"]
        CLIENT["client.rs<br/>McpClient：HTTP/stdio 双通道"]
        SERVER["server.rs<br/>McpServer（测试夹具）"]
        REGISTRY["registry.rs<br/>ToolRegistry + McpToolExecutor"]
        HOST["host.rs<br/>HostManager：stdio 宿主复用"]
        CATALOG["catalog.rs<br/>工具目录聚合"]
        ACTIVATION["activation.rs<br/>激活编排"]
    end

    subgraph "外部侧"
        EXT_SERVER["外部 MCP Server<br/>HTTP JSON-RPC / stdio 子进程"]
    end

    MOD --> CLIENT
    MOD --> REGISTRY
    MOD --> SERVER
    CLIENT --> HOST
    REGISTRY --> CLIENT
    REGISTRY --> SERVER
    CATALOG --> REGISTRY
    ACTIVATION --> REGISTRY
    CLIENT --> EXT_SERVER
    HOST --> EXT_SERVER
```

**图表来源**
- [mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [client.rs:1-40](file://core/src/mcp/client.rs#L1-L40)
- [server.rs:1-30](file://core/src/mcp/server.rs#L1-L30)
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)

**节来源**
- [mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)

## 核心组件

### McpClient（MCP 客户端）

MCP 客户端是模块的核心对外类型，负责：

- 构造 HTTP 或 stdio 客户端；
- 解析 Bearer Token（环境变量 / 加密台账）；
- 维护工具列表缓存及其 TTL；
- 管理连接状态 `connected`；
- 执行 `list_tools` 与 `call_tool`，并在传输失败时自动重连一次。

关键字段与行为：

| 成员 | 类型 | 说明 |
| --- | --- | --- |
| `server_url` | `String` | HTTP 模式下的服务地址 |
| `bearer_token` | `Option<BearerToken>` | 可选的 Bearer Token，脱敏包装 |
| `stdio` | `Option<McpStdioSpec>` | stdio 模式规格（命令、参数、环境变量） |
| `tools_cache` | `RwLock<Vec<McpTool>>` | 工具列表缓存 |
| `cache_ttl` | `Duration` | 缓存有效期，默认 300 秒 |
| `connected` | `Arc<AtomicBool>` | 连接状态（已完成的 `initialize`） |

`BearerToken` 对 `Debug` 做了特殊实现，只输出 `configured` 标记，避免 Secret 进入日志。

**节来源**
- [client.rs:1-40](file://core/src/mcp/client.rs#L1-L40)
- [client.rs:200-280](file://core/src/mcp/client.rs#L200-L280)

### ToolRegistry 与 McpToolExecutor（注册表）

`ToolRegistry` 是所有可用工具的注册中心，支持本地工具与远程 MCP 工具的统一管理。`McpToolExecutor` 将 MCP 工具包装为 `ToolExecutor`，使远程工具可经由注册表统一调用，内部完成参数契约校验、可靠性策略执行与响应映射。

**节来源**
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)

### McpServer（MCP 服务器，测试夹具）

`McpServer` 暴露 HTTP JSON-RPC 接口（`tools/list`、`tools/call`、`resources/list`、`resources/read`），绑定端口、监听连接、按 JSON-RPC 方法分派。它带有请求体大小上限（8 MiB）与读取超时（30s）以防范 DoS 与慢速攻击。

**节来源**
- [server.rs:1-30](file://core/src/mcp/server.rs#L1-L30)
- [server.rs:30-120](file://core/src/mcp/server.rs#L30-L120)

## 架构总览

MCP 的典型调用链路如下：上层通过注册表获取 `ToolExecutor`，本地工具直接执行；MCP 工具则包装 `McpClient`，走 HTTP 或 stdio 向外部 server 发送 JSON-RPC 请求。

```mermaid
sequenceDiagram
    participant Caller as "上层调用方"
    participant Registry as "ToolRegistry"
    participant Exec as "McpToolExecutor"
    participant Client as "McpClient"
    participant Host as "HostManager (stdio)"
    participant Server as "外部 MCP Server"

    Caller->>Registry: 按名查找工具
    Registry-->>Caller: ToolExecutor
    Caller->>Exec: execute(args)
    Exec->>Client: call_tool(name, args)
    alt HTTP 通道
        Client->>Server: POST tools/call (JSON-RPC)
        Server-->>Client: result {content, isError}
        Client-->>Exec: McpToolResult
    else stdio 通道
        Client->>Host: call_tool(endpoint, spec, name, args, timeout)
        Host->>Server: 子进程 JSON-RPC (stdin/stdout)
        Server-->>Host: result
        Host-->>Client: JsonValue
    end
    Exec->>Exec: 校验 required/enum/type
    Exec->>Exec: 可靠性策略执行
    Exec-->>Caller: ToolResult
```

**图表来源**
- [registry.rs:40-140](file://core/src/mcp/registry.rs#L40-L140)
- [client.rs:700-900](file://core/src/mcp/client.rs#L700-L900)
- [server.rs:140-280](file://core/src/mcp/server.rs#L140-L280)

## 详细组件分析

### MCP 客户端实现

#### 外部 MCP Server 的启动方式（stdio / SSE 两种通道）

当前实现支持**两种传输通道**：

- **HTTP JSON-RPC**：客户端持有一个 `reqwest::Client`，所有 GET / JSON-RPC POST 都经过 `http_request` 注入认证头（Bearer Token）。URL 末尾的 `/` 会被剥离。
- **stdio（子进程）**：通过 `new_stdio` 或 `new_stdio_scoped` 创建，命令、参数与环境变量保存在 `McpStdioSpec` 中，实际 I/O 由进程级 `HostManager` 持有与管理，`McpClient` 不再自行持有子进程句柄。

> 关于 SSE：仓库中的 MCP 客户端实现未包含 SSE 连接建立逻辑；`probe()` 使用 HTTP GET 探测根路径可达性，而 `open_session()` 发送 `initialize` 并完成 JSON-RPC 结果校验。SSE 相关的服务器能力（如 `notifications`）不在当前客户端握手范围内。

**节来源**
- [client.rs:230-330](file://core/src/mcp/client.rs#L230-L330)
- [client.rs:430-560](file://core/src/mcp/client.rs#L430-L560)

#### initialize 握手流程

HTTP 分支下，客户端会构建如下 JSON-RPC 请求并 POST：

| 字段 | 值 |
| --- | --- |
| `jsonrpc` | `"2.0"` |
| `method` | `"initialize"` |
| `id` | `1` |
| `params.protocolVersion` | `"2024-11-05"` |
| `params.capabilities` | `{}` |
| `params.clientInfo.name` | `"marguerite"` |
| `params.clientInfo.version` | `CARGO_PKG_VERSION` |

服务端若返回 `error` 对象则直接报错；仅当返回值为 JSON-RPC 成功且 `result` 是对象时，才置 `connected=true`。非 2xx/5xx 的状态码一律失败；即使根路径返回 HTML（nginx 首页）也视为「可达但不是 MCP 服务」。

**节来源**
- [client.rs:500-560](file://core/src/mcp/client.rs#L500-L560)

#### 消息帧格式（Initialize / ListTools / CallTool / Response / Error）

| 方向 | method | 关键内容 |
| --- | --- | --- |
| 客户端 → 服务端 | `initialize` | `{ protocolVersion, capabilities, clientInfo }` |
| 客户端 → 服务端 | `tools/list` | `{ params: {} }` |
| 客户端 → 服务端 | `tools/call` | `{ name, arguments: Map<String,String> }` |
| 服务端 → 客户端 | response | `{ jsonrpc, result: { tools }, id }` 或 `{ jsonrpc, error: { code, message }, id }` |
| 工具结果 | result.content | `[{ type, text/data/uri, mimeType }], isError` |

`ListToolsRequest` / `CreateSessionRequest` 等命名在当前实现中以直写字面量 `initialize`、`tools/list`、`tools/call` 出现，未被封装为独立结构体；错误通过 JSON-RPC `error.code` 上报（例如 `-32601 Method not found`、`-32602 Invalid params`、`-32603 Tool execution error`、`-32700 Parse error`）。

**节来源**
- [client.rs:500-560](file://core/src/mcp/client.rs#L500-L560)
- [client.rs:600-700](file://core/src/mcp/client.rs#L600-L700)
- [server.rs:230-300](file://core/src/mcp/server.rs#L230-L300)

#### 会话生命周期管理（session_id、keepalive、超时）

- **会话标识**：当前实现不生成独立的 `session_id`；连接身份由 `endpoint_identity()` 确定——stdio 模式下为 `stdio:<key>|<command> <args>` 或旧式 `stdio:<command> <args>`，HTTP 模式为完整 URL。配置键相同时跨轮复用同一宿主进程，不同 id 则各自独立。
- **keepalive**：没有主动心跳保活；连通性由 `probe()` 判定，连接标志由 `initialize` 成功后置位。
- **超时**：各阶段有独立超时链（env > 配置 > 静态默认 + 硬上限钳制）：
  - 控制平面（握手 / `tools/list`）：默认 10s，覆盖变量 `MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CONNECT`（`mcp_connect`）、`MARGUERITE_TOOL_TIMEOUT_SECS_MCP_LIST_TOOLS`（`mcp_list_tools`）。
  - `tools/call`：HTTP 默认 60s，覆盖变量 `MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CALL_TOOL`（`mcp_call_tool`）；读超时默认取自适配预算的 Standard 档单步超时，范围钳制在 30s..30 分钟，覆盖变量 `MARGUERITE_MCP_TOOL_TIMEOUT_SECS`。
  - stdio 单次读取超时：`STDIO_READ_TIMEOUT = 30s`。

**节来源**
- [client.rs:40-120](file://core/src/mcp/client.rs#L40-L120)
- [client.rs:380-460](file://core/src/mcp/client.rs#L380-L460)

#### 错误重试与 backoff 策略

错误分为两类 `McpCallError::Transport` 与 `McpCallError::Protocol`：只有 `Transport` 类错误（连接/发送/接收/响应体失败或 HTTP 非 2xx）才值得重连，`Protocol` 类错误（服务器正常应答但内容畸形）直接上报。

重连策略要点：

- **有界重连**：每次失败最多退避一次，不做指数退避——重连本身只允许一次。
- **退避时长**：常量 `RECONNECT_BACKOFF_MS = 250`，可通过环境变量 `MARGUERITE_MCP_RECONNECT_BACKOFF_MS` 覆盖；设为 `0` 表示不退避（供测试场景）。
- **触发入口**：`list_tools` 与 `call_tool` 在外层捕获首次失败，清连接状态、清空缓存、退避、`open_session()` 后重试一次。
- **真话原则**：二次失败后将 `connected` 置为 false，确保对外报告的连接状态真实（D2/D4）。

```mermaid
flowchart TD
    Start(["调用 list_tools / call_tool"]) --> Fetch{"首次尝试"}
    Fetch --> Ok{"成功?"}
    Ok -->|是| ReturnOk["返回结果"]
    Ok -->|否| ErrType{"是否 Transport 错误?"}
    ErrType -->|否| ReturnErr["直接上报错误"]
    ErrType -->|是| IsConn{"is_connected()?"}
    IsConn -->|否| ReturnErr
    IsConn -->|是| MarkDown["mark_disconnected() + 清缓存"]
    MarkDown --> Backoff["reconnect_backoff()"]
    Backoff --> Reopen["open_session()"]
    Reopen --> ReopenOk{"成功?"}
    ReopenOk -->|否| ReturnReconnectFail["报告重连失败"]
    ReopenOk -->|是| Retry["再次 fetch / call_once"]
    Retry --> RetryOk{"成功?"}
    RetryOk -->|是| ReturnOk
    RetryOk -->|否| MarkDownAgain["mark_disconnected() + 清缓存"] --> ReturnSecondErr["上报第二次错误"]
```

**图表来源**
- [client.rs:560-700](file://core/src/mcp/client.rs#L560-L700)
- [client.rs:700-900](file://core/src/mcp/client.rs#L700-L900)

**节来源**
- [client.rs:560-700](file://core/src/mcp/client.rs#L560-L700)

#### gateway methods.rs 到 client 的调用路径

当前仓库中并未提供 `gateway methods.rs` 文件。MCP 相关 RPC 方法的调用路径在本实现中体现为：**上层通过 `ToolRegistry` 的 `describe_local_tools` / `execute_local_tool` 或直接持有 `McpClient`**，再由 `McpClient` 发出 HTTP JSON-RPC 或经由 `HostManager` 调用 stdio 通道。因此本节所描述的调用边界以 `registry.rs` 与 `client.rs` 为准。

**节来源**
- [registry.rs:40-140](file://core/src/mcp/registry.rs#L40-L140)

### MCP 服务端导出

#### 能力声明（capabilities）

`initialize` 客户端声明 `capabilities: {}`。当前服务端实现返回的能力集合来自 `registry.describe_local_tools()`，即**无显式能力枚举**，仅通过暴露的方法集（`tools/list`、`tools/call`、`resources/list`、`resources/read`）体现能力边界；其中 `resources/read` 返回 `-32601 Method not found`，属占位实现。

#### 工具定义结构

服务端侧的工具结构直接使用 `super::client::McpTool`（`name` / `description` / `input_schema`），从 `ToolRegistry::describe_local_tools()` 转换而来。`tools/call` 的参数解析把 `arguments` 的每个键值转换为 `HashMap<String, String>`，再交由 `ToolRegistry::execute_local_tool` 执行。

#### 与核心侧 tool_registry 或 gateway RPC 桥接

服务端侧的桥接点是 `ToolRegistry`：

- `handle_tools_list` 调用 `registry.describe_local_tools()` 构造工具列表；
- `handle_tools_call` 调用 `registry.execute_local_tool(name, &args)`，并把 `ToolResult` 映射为 `{ content, isError }`。

`ToolResult` 的三个变体（`Success` / `Error` / `Timeout`）分别对应文本数据、错误信息与超时信息，最终序列化为 MCP 结果内容。

**节来源**
- [server.rs:230-360](file://core/src/mcp/server.rs#L230-L360)
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)

### 注册表

#### 扫描发现逻辑（manifest 目录、动态加载）

当前 `registry.rs` 未实现 manifest 目录扫描与动态加载逻辑；注册表通过 `register_local`（本地工具）与 `McpToolExecutor`（远程 MCP 工具包装）两条路径增长。注册表的 init/discover/register/use 语义在本实现中体现为：

- **init**：`ToolRegistry::new()` 创建空注册表；
- **discover**：`describe_local_tools()` 遍历本地工具，或经 `McpClient::list_tools()` 拉取远程工具；
- **register**：`register_local` 注册本地执行器；
- **use**：`execute_local_tool` 分发并执行。

#### manifest 字段解析

仓库中存在 `plugins/manifests/` 目录以及用于校验脚本 `scripts/check-skill-manifest.py`；但 `registry.rs` 本身不直接解析 manifest 字段。manifest 的发现与加载在本模块之外由其他模块（如插件系统）承担，此处不做延伸断言。

**节来源**
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)
- [registry.rs:140-220](file://core/src/mcp/registry.rs#L140-L220)

### 协议版本与兼容性

- **受支持的协议版本**：客户端在 `initialize` 中声明 `protocolVersion = "2024-11-05"`；该值作为向后兼容的基准。
- **向后兼容字段丢弃策略**：服务端对未知字段采取宽松处理（仅要求 `method` 存在，其余按需取值），未知方法返回 `-32601`；客户端在解析 `tools/list` 的 `result.tools` 与 `tools/call` 的 `result.content` 时做必要校验，缺失 `content` 数组即视为协议错误。

**节来源**
- [client.rs:500-560](file://core/src/mcp/client.rs#L500-L560)
- [server.rs:230-300](file://core/src/mcp/server.rs#L230-L300)

### 实际代码示例（从 manifest 声明到注册再到调用的 Rust 代码片段）

以下为代码路径指引，不包含具体正文：

- 声明并包装 `ToolExecutor`（本地 echo 工具样例）：见 `server.rs` 的 `#[cfg(test)] mod tests` 中 `EchoTool` 的实现与 `setup_registry()`。
- 注册到 `ToolRegistry`：同文件的 `Test` 用例中 `registry.register_local(Box::new(EchoTool))` 及后续 HTTP 调起。
- 客户端侧的构造与连接：见 `client.rs` 的 `test_mcp_client_new`、`test_stdio_client_ctor`、`test_mcp_connect_success` 等测试用例。

**节来源**
- [server.rs:360-450](file://core/src/mcp/server.rs#L360-L450)
- [client.rs:900-1000](file://core/src/mcp/client.rs#L900-L1000)

### 常见错误与健壮性设计

| 场景 | 表现 | 处理方式 |
| --- | --- | --- |
| 缺少 `result` 对象 | 报「缺失 result 对象」 | `open_session` 内显式判断 |
| 缺少 `content` 数组 | 报「缺少 'content' 数组」 | `parse_mcp_result` 显式校验 |
| `content` 为空数组 | 仍是有效空结果 | 不过滤，长度为零即可 |
| HTTP 200 但 `content` 缺失 | 报「畸形响应」 | D4 严格校验 |
| `required` 缺失必填参数 | 返回 `INVALID_PARAMS` 错误 | `validate_tool_args` |
| 参数 enum 不合法 | 返回 `INVALID_PARAMS` 错误 | `validate_tool_args` |
| 参数类型不匹配 | 返回 `INVALID_PARAMS` 错误 | `schema_type_matches` |

**节来源**
- [client.rs:900-960](file://core/src/mcp/client.rs#L900-L960)
- [registry.rs:140-220](file://core/src/mcp/registry.rs#L140-L220)

## 依赖关系分析

```mermaid
graph LR
    CLIENT["client.rs<br/>McpClient"] --> HOST["host.rs<br/>HostManager"]
    CLIENT --> CRED["credentials"]
    CLIENT --> TIMEOUT["agent::timeout_resolver"]
    CLIENT --> BUDGET["agent::budget_policy"]
    REGISTRY["registry.rs<br/>ToolRegistry"] --> CLIENT
    REGISTRY --> EXECSCOPE["tools::reliability"]
    SERVER["server.rs<br/>McpServer"] --> REGISTRY
    SERVER --> TOOLRESULT["agent::tool_cycle"]
    MOD["mod.rs"] --> CLIENT
    MOD --> REGISTRY
    MOD --> SERVER
```

**图表来源**
- [client.rs:1-40](file://core/src/mcp/client.rs#L1-L40)
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)
- [server.rs:1-30](file://core/src/mcp/server.rs#L1-L30)
- [mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)

**节来源**
- [mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)

## 性能考量

- **stdio 非阻塞化**：所有宿主操作通过 `tokio::task::spawn_blocking` 执行，避免占用 tokio worker；`HostManager` 按 endpoint 串行化，天然保证一次一条请求。
- **请求体上限防护**：服务端侧 `MAX_BODY_BYTES = 8 MiB`，在分配前校验 `Content-Length`，防止超大分配导致的 OOM/DoS。
- **慢速攻击防护**：读写均有 `MCP_READ_TIMEOUT = 30s`，超时会写 `408 Request Timeout`。
- **工具调用读超时**：`call_tool_http_timeout` 与 `tool_call_read_timeout` 分离，前者限制 HTTP 连接/请求整体时间，后者控制长任务的数据流读取时间，避免把正常长任务误判超时。
- **工具列表缓存**：`tools/list` 结果缓存 `cache_ttl = 300s`，有效期内直接命中，降低频繁网络开销。
- **重连退避**：250ms 固定退避，避免在 server 刚重启或连接池回收未完成时的反复瞬时失败。

[本节为通用性能指导，无需源码逐行引用]

## 故障排查指南

| 问题 | 排查方法 |
| --- | --- |
| server 启动超时 | 检查 `control_plane_timeout()` / `list_tools_timeout()` / `call_tool_http_timeout()` 对应的环境变量覆盖是否合理；确认 `probe()` 与 `open_session()` 的差异——`probe()` 成功只代表主机可达，不代表 MCP 会话可用 |
| 消息序列号不匹配 | 当前客户端固定 `id: 1`，未做单调递增守卫；若服务端期望自增，需在上层补齐序列号对齐逻辑 |
| SSE 连接断开后的重连 | 当前客户端实现未包含 SSE 连接建立与断开重连逻辑；如遇 SSE 相关需求，需先补齐握手与重连实现 |
| offline 场景下的行为差异 | 离线时 `probe()` 可能失败；`connect()` / `open_session()` 将抛出错误且不置 `connected`。离线场景应使用兜底本地工具或通过 `clear_cache()` / `replace_cached_tools()` 注入已知工具集合 |
| 工具找不到（静默失败） | 检查工具名是否经过 `sanitize_mcp_tool_name` 清洗；`get_tool` 会优先原始名再按清洗名查找，若两端不一致会出现「被广告却无法派发」 |
| 连接状态与实际不符 | `disconnect()` 会同时清除连接状态与工具缓存；`mark_disconnected()` 仅在需要保持缓存的场景下使用。生产调用者应在 `list_tools` 的「传输失败 → 一次重连后仍失败」路径上调用 `disconnect()` |
| Bearer Token 泄露 | 确认使用的是 `new_with_bearer` 而非旧版匿名构造；`BearerToken` 的 Debug 输出不含令牌，但仍应避免把整个 `McpClient` 直接打印进日志 |
| 凭证解析失败 | `resolve_bearer_token` 会按 env → credentials store → 无认证 的优先级解析；任一显式配置缺失都会 fail-closed 报错，不会退化为匿名请求 |

**节来源**
- [client.rs:40-120](file://core/src/mcp/client.rs#L40-L120)
- [client.rs:280-360](file://core/src/mcp/client.rs#L280-L360)
- [client.rs:560-700](file://core/src/mcp/client.rs#L560-L700)
- [server.rs:200-260](file://core/src/mcp/server.rs#L200-L260)

## 结论

`core/src/mcp` 提供了一套轻量、健壮的外部 MCP 客户端实现，覆盖了 HTTP 与 stdio 两种通道、`initialize` 握手、工具列表缓存、工具调用与严格的错误分类与有界重连。服务端 `McpServer` 目前仅作为测试夹具暴露标准 JSON-RPC 接口，暂未集成到生产启动流程。注册表通过 `ToolExecutor` trait 与 `McpToolExecutor` 包装实现了本地与远程工具的统一执行视图，并对参数契约做了前置校验以提升模型可用性。未来若需扩展至 SSE 通道与更精细的版本协商，可在现有 `McpClient` 与 `McpServer` 之上补充连接层与能力声明扩展点。

## 附录：注册表与清单交互

当前模块未直接实现 manifest 扫描与动态加载。与之相关的文件包括：

- `plugins/manifests/`：存放 harness 清单文件，由插件系统在其它模块中消费；
- `scripts/check-skill-manifest.py`：用于校验技能清单结构的脚本；
- `scripts/mcp_btpanel_smoke.py`、`btpanel-mcp/smoke_stdio.py`：用于 smoke 验证的 Python 侧 MCP 客户端示例，可配合 stdio 通道观察端到端行为。

这些文件构成「清单 → 插件系统 → 注册表」的上游环节，与本模块的对接点在 `ToolRegistry` 的 `register_local` 与 `McpToolExecutor` 包装处。

**节来源**
- [registry.rs:1-40](file://core/src/mcp/registry.rs#L1-L40)