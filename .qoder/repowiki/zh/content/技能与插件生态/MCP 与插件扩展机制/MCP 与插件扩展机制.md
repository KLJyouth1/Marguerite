# MCP 与插件扩展机制

<cite>
**本文档引用的文件**   
- [core/src/mcp/mod.rs](file://core/src/mcp/mod.rs)
- [core/src/mcp/client.rs](file://core/src/mcp/client.rs)
- [core/src/mcp/host.rs](file://core/src/mcp/host.rs)
- [core/src/mcp/registry.rs](file://core/src/mcp/registry.rs)
- [core/src/mcp/catalog.rs](file://core/src/mcp/catalog.rs)
- [core/src/mcp/server.rs](file://core/src/mcp/server.rs)
- [core/src/plugins/mod.rs](file://core/src/plugins/mod.rs)
- [core/src/plugins/manifest.rs](file://core/src/plugins/manifest.rs)
- [core/src/plugins/mcp_launch.rs](file://core/src/plugins/mcp_launch.rs)
- [plugins/manifests/echo-mcp.plugin.json](file://plugins/manifests/echo-mcp.plugin.json)
- [plugins/manifests/dsh-harness-core.plugin.json](file://plugins/manifests/dsh-harness-core.plugin.json)
- [btpanel-mcp/README.md](file://btpanel-mcp/README.md)
- [btpanel-mcp/pyproject.toml](file://btpanel-mcp/pyproject.toml)
- [btpanel-mcp/btpanel_mcp/cli.py](file://btpanel-mcp/btpanel_mcp/cli.py)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [疑难排查指南](#疑难排查指南)
9. [结论](#结论)
10. [附录：完整示例](#附录完整示例)

## 简介

本仓库中的 **MCP（Model Context Protocol，模型上下文协议）** 能力分为两条主线：

- **客户端侧**：`core/src/mcp/` 提供 MCP 客户端实现，负责启动外部 MCP server、在 `stdio` 与 HTTP(SSE)` 两种通道上完成握手、收发 JSON-RPC 消息帧，并对工具列表做缓存、对传输失败做有界重连。
- **插件侧**：`core/src/plugins/` 提供轻量插件契约 + 声明式清单解析桥接；`plugins/manifests/*.plugin.json` 为外部 harness 的加载描述；`btpanel-mcp` 是一个真实的 Python MCP 服务端实现。

整体设计目标：**用一份数据（manifest / catalog）驱动“有哪些能力”这一事实**，把手工表格变成可机读、可校验的数据；同时把外部进程崩溃、死循环、超时等运行时风险隔离到独立进程中。

[本节不直接分析具体源码，不提供分节来源]

## 项目结构

MCP 与插件子系统的主要代码集中在 `core/src/mcp/` 与 `core/src/plugins/`，外部 manifest 位于 `plugins/manifests/`，Python 侧的实现位于 `btpanel-mcp/`。

```mermaid
graph TB
    subgraph "core/src/mcp"
        MOD["mod.rs<br/>client_from_config 工厂"]
        CLIENT["client.rs<br/>McpClient 客户端"]
        HOST["host.rs<br/>HostManager 进程级宿主"]
        REGISTRY["registry.rs<br/>ToolRegistry 工具注册表"]
        CATALOG["catalog.rs<br/>CatalogEntry 能力面"]
        SERVER["server.rs<br/>McpServer（测试夹具）"]
    end

    subgraph "core/src/plugins"
        PMOD["plugins/mod.rs<br/>Plugin trait 与 PluginRegistry"]
        MANIFEST["plugins/manifest.rs<br/>PluginManifest 清单"]
        ML["plugins/mcp_launch.rs<br/>McpLaunchSpec 子进程后端"]
    end

    subgraph "外部清单"
        ECHO["plugins/manifests/echo-mcp.plugin.json"]
        DSH["plugins/manifests/dsh-harness-core.plugin.json"]
    end

    subgraph "btpanel-mcp"
        CLI["btpanel_mcp/cli.py<br/>stdio/sse 入口"]
        MSDK["btpanel_mcp/mcp_server.py<br/>BtMCP 服务器"]
        BTAPI["btpanel_mcp/bt_api.py<br/>宝塔 API 封装"]
    end

    MOD --> CLIENT
    CLIENT --> HOST
    CLIENT --> REGISTRY
    REGISTRY --> CLIENT
    MANIFEST --> PMOD
    MANIFEST --> ML
    ECHO --> MANIFEST
    DSH --> MANIFEST
    CLIENT --> MOD
    ML --> PMOD
```

**图表来源**
- [core/src/mcp/mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [core/src/mcp/client.rs:1-200](file://core/src/mcp/client.rs#L1-L200)
- [core/src/mcp/host.rs:1-200](file://core/src/mcp/host.rs#L1-L200)
- [core/src/mcp/registry.rs:1-60](file://core/src/mcp/registry.rs#L1-L60)
- [core/src/plugins/mod.rs:1-80](file://core/src/plugins/mod.rs#L1-L80)
- [core/src/plugins/manifest.rs:1-80](file://core/src/plugins/manifest.rs#L1-L80)
- [core/src/plugins/mcp_launch.rs:1-60](file://core/src/plugins/mcp_launch.rs#L1-L60)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)

**分节来源**
- [core/src/mcp/mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [core/src/plugins/mod.rs:1-80](file://core/src/plugins/mod.rs#L1-L80)

## 核心组件

MCP 与插件体系由以下核心构件组成：

| 组件 | 位置 | 职责 |
| --- | --- | --- |
| `McpClient` | `core/src/mcp/client.rs` | MCP 客户端，支持 HTTP JSON-RPC 与 stdio 两种传输，内置工具列表缓存、会话建立、连接状态探测、有界重连 |
| `HostManager` | `core/src/mcp/host.rs` | stdio 模式下的进程级单例，管理子进程生命周期、空闲回收、熔断冷却、工具缓存 |
| `ToolExecutor` / `ToolRegistry` | `core/src/mcp/registry.rs` | 统一工具抽象（本地 + MCP），参数契约校验、可靠性策略包装 |
| `CatalogEntry` | `core/src/mcp/catalog.rs` | 预装 MCP 的机读描述（版本钉、安装层级、启停命令、工具数） |
| `Plugin` / `PluginRegistry` | `core/src/plugins/mod.rs` | 轻量插件 trait 与注册表，按 capability 路由调用 |
| `PluginManifest` | `core/src/plugins/manifest.rs` | 声明式清单数据结构，兼容 v1 kind、展示元数据、钩子、权限、MCP 启动声明 |
| `McpLaunchSpec` | `core/src/plugins/mcp_launch.rs` | 插件 MCP 子进程的命令行、环境变量、工作目录与超时配置 |
| `McpServer` | `core/src/mcp/server.rs` | 仅供测试的 MCP 服务端实现（生产未启用） |
| `BtMCP` / `cli.py` | `btpanel-mcp/` | 宝塔面板 MCP 服务端的 Python 实现与标准输入输出 |

**分节来源**
- [core/src/mcp/client.rs:1-200](file://core/src/mcp/client.rs#L1-L200)
- [core/src/mcp/host.rs:1-200](file://core/src/mcp/host.rs#L1-L200)
- [core/src/mcp/registry.rs:1-60](file://core/src/mcp/registry.rs#L1-L60)
- [core/src/mcp/catalog.rs:1-60](file://core/src/mcp/catalog.rs#L1-L60)
- [core/src/plugins/mod.rs:1-80](file://core/src/plugins/mod.rs#L1-L80)
- [core/src/plugins/manifest.rs:1-80](file://core/src/plugins/manifest.rs#L1-L80)
- [core/src/plugins/mcp_launch.rs:1-60](file://core/src/plugins/mcp_launch.rs#L1-L60)

## 架构总览

下图展示从上层配置到外部 MCP server 的完整调用链路，以及「插件 → 清单 → MCP 子进程」两条并行的扩展路径。

```mermaid
sequenceDiagram
    participant Caller as "上层调用方"
    participant Factory as "client_from_config()"
    participant Client as "McpClient"
    participant Host as "HostManager（stdio）"
    participant Remote as "外部 MCP Server"

    Caller->>Factory: 传入 McpServerConfig
    Factory->>Factory: 优先 url，再 command
    alt 命中 url
        Factory->>Client: new_with_bearer(url, token)
        Client-->>Caller: Ok(McpClient)
    else 命中 command
        Factory->>Client: new_stdio_scoped(name, cmd, args, env)
        Client-->>Caller: Ok(McpClient)
    else 均未配置
        Factory-->>Caller: Err("服务器未配置 url 或 command")
    end

    Caller->>Client: list_tools() / call_tool(name, args)
    alt stdio 模式
        Client->>Host: ensure(endpoint, spec)
        Host->>Remote: spawn(command,args,env)
        Host->>Remote: initialize(JSON-RPC id=seq++)
        Remote-->>Host: result 对象
        Host->>Remote: tools/list
        Remote-->>Host: tools[]
        Host-->>Client: tools[]
        Caller->>Client: call_tool()
        Client->>Host: call_tool()
        Host->>Remote: tools/call
        Remote-->>Host: {content,isError}
        Host-->>Client: 结果
        Client-->>Caller: ToolResult
    else HTTP 模式
        Client->>Remote: POST initialize
        Remote-->>Client: result 对象
        Client->>Remote: POST tools/list
        Remote-->>Client: tools[]
        Client->>Remote: POST tools/call
        Remote-->>Client: {content,isError}
        Client-->>Caller: ToolResult
    end
```

**图表来源**
- [core/src/mcp/mod.rs:20-42](file://core/src/mcp/mod.rs#L20-L42)
- [core/src/mcp/client.rs:500-900](file://core/src/mcp/client.rs#L500-L900)
- [core/src/mcp/host.rs:120-200](file://core/src/mcp/host.rs#L120-L200)

## 详细组件分析

### MCP 客户端协议：`core/src/mcp/client.rs`

`McpClient` 是本体系的核心门面。它统一了 HTTP JSON-RPC 与 stdio 两种传输，对外只暴露三个主方法：`list_tools()`、`call_tool()`、`connect()/open_session()`，以及 `probe()`、`get_tool()`、`clear_cache()` 等辅助能力。

#### 关键数据类型

| 类型 | 字段 | 说明 |
| --- | --- | --- |
| `McpTool` | `name`、`description`、`input_schema` | MCP 工具描述，`inputSchema` 作为别名接受 camelCase |
| `McpContent` | `Text` / `Image` / `Resource` | 工具调用返回的内容联合体 |
| `McpToolResult` | `content`、`is_error` | 统一的工具调用结果 |
| `McpStdioSpec` | `command`、`args`、`env`、`instance_key` | stdio 子进程规格，`instance_key` 用于端点身份去重 |
| `BearerToken` | 内部私有 | 脱敏的 Bearer Token 包装，Debug 打印时不泄露 |

`input_schema` 字段通过 `#[serde(alias = "inputSchema")]` 同时支持规范名 `inputSchema` 与历史名 `input_schema`，保证任何符合规范的实现（含 `scripts/mcp-honesty-fixtures/fake_ready_server.py`）都不会被误判成缺少字段。

#### 握手流程（initialize）

HTTP 分支会构造一个标准的 JSON-RPC 请求，携带 `protocolVersion = "2024-11-05"`、`capabilities = {}` 以及 `clientInfo.name = "marguerite"` 与 `CARGO_PKG_VERSION`。服务端必须返回一个合法的 `result` 对象——若返回 HTML、空对象、纯文本或仅有 `error` 字段，`open_session()` 会报错并保持 `connected = false`。

旧的实现只检查根路径是否 2xx 就认为已连接，导致一个 nginx 首页也能骗过 `is_connected()`；现在可达性（`probe()`）与会话建立（`open_session()`）被明确分开。

#### 传输层失败与错误分类

客户端内部使用 `McpCallError::Transport` 与 `McpCallError::Protocol` 区分两类错误：

- `Transport`：连接 / 发送 / 接收 / 响应体读取失败，或 HTTP 非 2xx。这类错误意味着服务器可能已经死了，重连一次是有意义的。
- `Protocol`：服务器正常应答但内容不合法（JSON-RPC `error` 对象、畸形 `result`）。重连无益，应直接上报。

只有 `Transport` 且当前处于“已连接”状态时才触发一次重连，避免无限重试。

#### 超时可配置项

| 场景 | 默认值 | 覆盖环境变量 |
| --- | --- | --- |
| `initialize` 控制面 | 10s | `MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CONNECT` |
| `tools/list` | 30s | `MARGUERITE_TOOL_TIMEOUT_SECS_MCP_LIST_TOOLS` |
| `tools/call` 写超时 | 60s | `MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CALL_TOOL` |
| `tools/call` 读超时 | 取自 Standard 档单步超时 | `MARGUERITE_MCP_TOOL_TIMEOUT_SECS` |
| stdio 单次读取 | 30s | `STDIO_READ_TIMEOUT` 常量 |
| 重连退避 | 250ms | `MARGUERITE_MCP_RECONNECT_BACKOFF_MS` |

读超时会钳制到 `30s..MAX_STEP_SECS` 区间，防止超长调用被误判为超时。

#### 连接状态与工具缓存

- 工具列表缓存在 `RwLock<Vec<McpTool>>` 中，TTL 为 300 秒。
- `is_connected()` 由 `AtomicBool` 维护，允许 `&self` 路径在传输失败后如实更新状态。
- `clone()` 时克隆共享的 `Arc<AtomicBool>`，因此同一实例的多份克隆会同步连接状态。

#### 工具名清洗

`sanitize_mcp_tool_name()` 是“单一事实源”：把工具名清洗为 LLM function-calling 允许的字符集（字母数字、`_`、`-`）。历史缺陷是对外广告的名字做了清洗、派发时却按原始名查找，导致含 `.` `/` 的工具（如 `fs.read`）会被广告成 `fs_read` 却永远派发失败。现在 `get_tool()` 先按原始名精确匹配，再按清洗后的名字匹配，双路覆盖。

#### 认证优先级

`resolve_bearer_token()` 按「进程环境变量 `bearer_token_env` > 加密台账 `bearer_token_ref` > 无认证」的优先级解析。一旦显式配置了引用但密钥缺失或损坏，返回错误而不是退化成匿名重试。HTTP 请求统一由 `http_request()` 注入 Authorization 头，非法值 fail-closed，绝不退化。

```mermaid
flowchart TD
    Start(["connect() 调用"]) --> CheckStdio{"是否为 stdio?"}
    CheckStdio -->|是| Ensure["HostManager.ensure(endpoint, spec)"]
    CheckStdio -->|否| InitReq["POST initialize<br/>id=1, protocolVersion=2024-11-05"]
    Ensure --> StdioOk{"成功?"}
    StdioOk -->|是| MarkConn["connected = true"]
    StdioOk -->|否| ReturnErr["返回错误，保持 connected=false"]
    InitReq --> Parse["解析 JSON-RPC 响应"]
    Parse --> HasError{"有 error 字段?"}
    HasError -->|是| ReturnErr
    HasError -->|否| HasResult{"result 是对象?"}
    HasResult -->|是| MarkConn
    HasResult -->|否| ReturnErr
    MarkConn --> Done(["完成"])
    ReturnErr --> Done
```

**图表来源**
- [core/src/mcp/client.rs:500-600](file://core/src/mcp/client.rs#L500-L600)
- [core/src/mcp/client.rs:600-650](file://core/src/mcp/client.rs#L600-L650)

**分节来源**
- [core/src/mcp/client.rs:1-200](file://core/src/mcp/client.rs#L1-L200)
- [core/src/mcp/client.rs:200-500](file://core/src/mcp/client.rs#L200-L500)
- [core/src/mcp/client.rs:500-900](file://core/src/mcp/client.rs#L500-L900)

### MCP 服务端导出：`core/src/mcp/server.rs`

该模块实现了 MCP 标准协议的服务器端（HTTP JSON-RPC：`tools/list`、`tools/call`、`resources/list`、`resources/read`），但模块首行注释明确指出这是**仅供测试**的实现——`McpServer::new` 仅出现在 `#[cfg(test)]` 中，生产代码不会启动它，因此**不能宣称本应用可作为 MCP 服务器被外部客户端接入**。

若将来要对外提供，需要先补齐：绑定端口/配置项、网关生命周期接线、外部客户端接入的验收。

#### 安全防护

| 防护项 | 数值 | 目的 |
| --- | --- | --- |
| `MAX_BODY_BYTES` | 8 MiB | 防止超大 `Content-Length` 导致 OOM / DoS |
| `MCP_READ_TIMEOUT` | 30s | 防止 slowloris 客户端逐字节滴流占用连接 |

#### 请求处理要点

- 只处理 POST 请求，其它方法返回 `405 Method Not Allowed`。
- 读写带超时，超时后返回 `408 Request Timeout`。
- 所有响应走 `write_simple_status` 写状态行 + `Content-Length: 0`。

**分节来源**
- [core/src/mcp/server.rs:1-200](file://core/src/mcp/server.rs#L1-L200)

### MCP 注册表：`core/src/mcp/registry.rs`

`ToolRegistry` 是所有可用工具的注册中心，统一管理本地工具与通过 MCP 客户端发现的远程工具。

#### `ToolExecutor` Trait

所有本地工具需实现 `ToolExecutor` 以注册到 `ToolRegistry`：

| 方法 | 作用 |
| --- | --- |
| `name()` | 工具名称 |
| `description()` | 工具描述 |
| `execute(args)` | 执行工具，返回 `ToolResult` |
| `input_schema()` | 输入参数的 JSON Schema |

#### `McpToolExecutor` 包装器

`McpToolExecutor` 将 MCP 客户端发现的工具包装为 `ToolExecutor`，使其可通过注册表统一调用。它的 `execute()` 流程如下：

1. 参数契约校验（`validate_tool_args`），非法则提前返回 `INVALID_PARAMS` 错误，不进入工具主体。
2. 构造 `ToolExecutionScope::ambient()`。
3. 交由 `reliability.execute_with_policy()` 按策略执行。

`call_once()` 会把 MCP 响应映射为统一 `ToolResult`：`isError=true` 转为 `ToolResult::Error{code:"MCP_ERROR", message}`；文本与资源合并拼接。

#### 参数契约校验规则

`validate_tool_args()` 对 schema 做逐项校验：

- `required`：必填参数缺失时报错。
- `enum`：白名单枚举（纯字符串枚举，数字/布尔不在本层校验以免误杀）。
- `type`：按文本可解析性判断——number/integer 必须能解析为对应数字；boolean 接受 `true/false/1/0/yes/no`；object/array 只在文本以 `{` 或 `[` 开头时强制解析（兼容历史工具接受的逗号分隔列表）；string 不做额外约束。

所有失败统一为 `INVALID_PARAMS`，消息点名首个非法字段，减少模型的盲重试。

```mermaid
flowchart TD
    Start(["execute(args)"]) --> Validate["validate_tool_args(schema, args)"]
    Validate --> Valid{"参数合法?"}
    Valid -->|否| ErrInvalid["返回 INVALID_PARAMS 错误"]
    Valid -->|是| Scope["构造 ToolExecutionScope::ambient()"]
    Scope --> Policy["reliability.execute_with_policy(...)"]
    Policy --> CallOnce["call_once(args): client.call_tool()"]
    CallOnce --> IsError{"isError?"}
    IsError -->|是| MapErr["转为 ToolResult::Error{code:MCP_ERROR}"]
    IsError -->|否| Merge["合并 content 为 data"]
    Merge --> Success["返回 ToolResult::Success"]
```

**图表来源**
- [core/src/mcp/registry.rs:1-200](file://core/src/mcp/registry.rs#L1-L200)

**分节来源**
- [core/src/mcp/registry.rs:1-200](file://core/src/mcp/registry.rs#L1-L200)

### 工具目录 Catalog：`core/src/mcp/catalog.rs`

`CatalogEntry` 把「预装哪些 MCP、装哪个版本、有多少工具」从文档里的手工表格变成可机读、可校验的数据。三条硬规则由 `validate_catalog` 机械执行：

1. **禁止 `@latest`**：实测发现 mcp SDK 2.x 删除了 `mcp.server.fastmcp` 与 `Server.list_resources`，ppt/sqlite/postgres 在 `@latest` 下装上就崩；宿主必须钉版本，而非每次启动重新解析 latest。
2. **每条必须有 pin**，且随条目发布 `pinnedWith`（例如 ppt 需要 `mcp<2`），并记录解析时刻的 `resolvedDeps` 作为证据。
3. **`toolsCount` 只许写实测数字**：只有真正跑过 `tools/list` 的条目才能填数字（`count_basis = tools_list`）；没实测的一律 `count_basis = unmeasured` 且 `tools_count = None`，序列化时整个字段不出现。

`CatalogEntry` 还包含 `InstallTier`（Bundled / Managed / OptIn）、`Transport`（Stdio / Http）、`LaunchKind`（Uvx / Npx / Binary）、`PinState`（Pinned / Unmeasured）、`NeedsTarget` 等枚举，并通过 `install_command()` 生成可直接执行的启动 argv（`{pkg}` 占位符按 launch kind 替换）。

**分节来源**
- [core/src/mcp/catalog.rs:1-200](file://core/src/mcp/catalog.rs#L1-L200)

### 插件系统（Plugins）：`core/src/plugins/mod.rs`

插件系统借鉴外部参考 plugins，遵循「轻量契约 + 沙箱执行」的设计哲学：插件为原生 Rust trait 实现（编译时静态加载），支持生命周期钩子、能力注册与热插拔（通过 Arc 注册表）。

#### `Plugin` Trait（轻量契约）

| 方法 | 作用 |
| --- | --- |
| `meta()` | 插件元信息 |
| `on_load(ctx)` | 加载时调用（可选） |
| `on_unload()` | 卸载钩子（可选） |
| `capabilities()` | 声明提供的能力名列表（供注册表路由） |
| `execute(capability, input, ctx)` | 按能力名路由的执行入口 |

#### `PluginRegistry`

- `register(plugin)`：注册插件并重建能力索引。
- `load_all(ctx)`：加载全部插件，调用 on_load。
- `unload_all()`：卸载全部插件。
- `invoke(capability, input, ctx)`：按能力名路由调用插件。
- `list_meta()`：列出所有插件元信息。

#### `PluginContext`

提供运行时可用的核心能力：`config`（配置项）与 `capabilities`（能力注入，如工具调用闭包）。

#### 特性门控（feature-gated）

插件系统还支持 `external-detectorscope` 与 `external-code2video` 等特性门控，按需编译与启用条件由 Cargo feature 控制，仅在启用对应 feature 时才引入相关符号。这避免了不必要的编译开销，也让生产构建可以裁剪掉未使用的扩展点。

**分节来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)

### 插件清单解析：`core/src/plugins/manifest.rs`

`PluginManifest` 是声明式清单的核心数据结构，对齐 `marguerite.harness/v1` 的 `kind`，不做第二套语义。

#### 关键字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `name` | String | 必填 |
| `version` | String | 必填 |
| `description` | String | 必填 |
| `author` | Option<String> | v1 语义为非空字符串，反序列化兼容 `"name"` 与 `{"name":"..."}` |
| `interface` | Option<PluginInterface> | 映射 v1 的 `kind`，缺省 `None` = 未声明（向后兼容） |
| `presentation` | Option<PluginPresentation> | 展示元数据，对齐 Codex `plugin.json` 的 `interface` 对象 |
| `capabilities` | Vec<String> | 能力声明 |
| `hooks` | Vec<HookSpec> | 钩子声明 |
| `slash_commands` | Vec<SlashCommand> | 斜杠命令声明 |
| `subagents` | Vec<SubagentSpec> | 子代理声明 |
| `skills` | Vec<SkillRef> | 技能引用 |
| `dependencies` | Vec<String> | 分层 bundle 依赖 |
| `events` | Vec<String> | 事件路由键名 |
| `capability_models` | HashMap | 能力级模型路由 |
| `entry` | Option<String> | 原生入口（相对 manifest 所在目录） |
| `activation` | Activation | `Restart`（默认）或 `Hot` |
| `dispose` | Option<String> | 卸载入口 |
| `permissions` | Vec<Permission> | 声明的权限 |
| `mcp` | Option<McpLaunchSpec> | MCP 子进程启动声明 |

#### `PluginInterface`

共 8 种合法 v1 `kind` 字面量：`tool`、`skill`、`provider`、`sandbox`、`memory`、`ui`、`interceptor`、`metering`。取值解析**不做大小写/别名宽容**，确保校验器与代码侧得到同一结论。

#### 清单诊断

`ManifestDiagnostic` 与 `ManifestIssue` 提供字段级问题上报：带文件名与项名（如 `interface` / `author` / `author.name` / `$`），供逐份装载器与上层装配路径复用。`from_json_reported` 会在解析失败时逐项上报，而不是整批失败。

**分节来源**
- [core/src/plugins/manifest.rs:1-200](file://core/src/plugins/manifest.rs#L1-L200)
- [core/src/plugins/manifest.rs:200-500](file://core/src/plugins/manifest.rs#L200-L500)

### MCP 子进程后端：`core/src/plugins/mcp_launch.rs`

`McpLaunchSpec` 定义了插件清单里的 `mcp` 启动声明，字段采用 camelCase（与 WebUI/JSON 生态一致），同时接受 snake_case 别名（如 `timeout_ms`）以兼容历史清单。

#### `Proc` 结构

代表一个运行中的 MCP 插件进程，维护：

- `child` / `stdin` / `stdout`：子进程与其标准 IO。
- `seq`：单调递增的请求 ID。
- `tools`：已知的工具列表。
- `timeout`：单次请求最大超时（钳制到 1..=120s）。

`request()` 方法先发一条 JSON-RPC 请求并等待**同 id** 的响应，通知与非本 id 的响应会被跳过。写入路径与读取路径都受超时约束——子进程不读 stdin 时管道会写满，`write_all` 会永久挂住，连读超时都轮不到，因此写入也必须在超时内完成。

#### 安全边界

- **不经过 shell**：`Command` 直接 spawn，`args` 原样传参，无命令注入面。
- **环境隔离**：先清空继承环境，只注入系统运行必需键与清单 `env` 显式声明的键；API token、云凭据、代理 URL 中的凭据等其余宿主变量不会传给第三方进程。
- **超时保护**：每次请求都有超时（默认 20s，钳制到 1..=120s）。
- **进程清理**：进程在 `Drop` 时 `start_kill`，避免退出后残留子进程。

#### 路径解析

`resolve_command()`：含分隔符的相对路径按 base 解析，否则交给 PATH。`resolve_cwd()`：相对清单目录解析工作目录。

`SYSTEM_ENV_KEYS` 是第三方 MCP 进程可继承的宿主系统键的最小集合（如 `PATH`、`PATHEXT` 等），避免进程读到用户配置与缓存。

```mermaid
classDiagram
    class McpLaunchSpec {
        +String command
        +Vec~String~ args
        +HashMap~String,String~ env
        +Option~String~ cwd
        +u64 timeout_ms
        +effective_timeout() Duration
    }

    class Proc {
        -Child child
        -ChildStdin stdin
        -BufReader~ChildStdout~ stdout
        -u64 seq
        -Vec~Value~ tools
        -Duration timeout
        +request(method, params) Result
        +notify(method, params) Result
    }

    class Procs {
        <<HashMap>>
        key: String
        value: Proc
    }

    McpLaunchSpec --> Proc : "创建"
    Procs --> Proc : "持有多个"
```

**图表来源**
- [core/src/plugins/mcp_launch.rs:1-200](file://core/src/plugins/mcp_launch.rs#L1-L200)

**分节来源**
- [core/src/plugins/mcp_launch.rs:1-200](file://core/src/plugins/mcp_launch.rs#L1-L200)

### BTPanel MCP 集成：`btpanel-mcp`

`btpanel-mcp` 是一个零第三方依赖（仅 Python 3.12+ 标准库）的宝塔面板标准 MCP Server，同时支持 `stdio` 与 `sse` 双传输，自实现 MCP 协议（协议版本 `2024-11-05`）。

#### 启动方式

| 传输 | 命令 | 说明 |
| --- | --- | --- |
| stdio | `python -m btpanel_mcp.cli stdio` | MCP 客户端默认模式 |
| sse | `python -m btpanel_mcp.cli sse --host 127.0.0.1 --port 8765` | HTTP+SSE 传输 |

#### 环境变量配置

| 变量 | 必填 | 说明 |
| --- | --- | --- |
| `BAOTA_BASE_URL` | 是 | 面板地址（含安全路径），内部自动剥离安全路径 |
| `BAOTA_SESSION_FILE` | 二选一 | 会话 cookie JSON 文件路径 |
| `BAOTA_REQUEST_TOKEN` | 二选一 | 面板 token（Windows 面板风格，优先级更高） |
| `BAOTA_DRY_RUN` | 否 | 默认 `true`：写操作只模拟不执行 |
| `BAOTA_CONFIRM_EXEC` | 否 | 默认 `true`：exec 工具需该开关且命令在白名单内才执行 |

#### 工具清单

| 工具 | 参数 | 说明 |
| --- | --- | --- |
| `baota_health` | - | 检查配置与面板连通性；无凭据时返回配置状态而非报错 |
| `baota_sites_list` | `page?` `limit?` | 列出站点 |
| `baota_site_create` | `webname` `path` `php_version?` | 创建站点 |
| `baota_site_status` | `site_name` `status(0\|1)` | 启停站点 |
| `baota_databases_list` | `page?` `limit?` | 列出数据库 |
| `baota_database_create` | `name` `password?` `db_user?` | 创建 MySQL 数据库 |
| `baota_ftps_list` | `page?` `limit?` | 列出 FTP 账号 |
| `baota_ftp_create` | `name` `password` `path` | 创建 FTP 账号 |
| `baota_files_list` | `path` | 列出远端目录 |
| `baota_file_read` | `path` | 读取远端文件 |
| `baota_file_write` | `path` `content` `encoding?` | 写入/覆盖远端文件 |
| `baota_file_delete` | `path` | 删除远端文件 |
| `baota_file_upload` | `local_path` `remote_dir` `chunk_size_mb?` | 分片上传 |
| `baota_system_info` | - | 系统概览 |
| `baota_network_info` | - | 网络流量信息 |
| `baota_exec` | `cmd` | 高危：仅只读白名单命令 |

所有工具缺凭据时返回 `isError: true` + 明确提示。

#### 安全特性

- SSE 仅监听 `127.0.0.1`。
- Windows / Linux 面板自动适配 token 探测方式。
- 所有写操作默认 dry-run，需显式关闭。
- exec 高危白名单仅放行 `df -h` / `free -m` / `uptime` / `pwd` / `ls <前缀>` 只读命令，且需 `BAOTA_CONFIRM_EXEC=true`。

**分节来源**
- [btpanel-mcp/README.md:1-132](file://btpanel-mcp/README.md#L1-L132)
- [btpanel-mcp/pyproject.toml:1-18](file://btpanel-mcp/pyproject.toml#L1-L18)
- [btpanel-mcp/btpanel_mcp/cli.py:1-63](file://btpanel-mcp/btpanel_mcp/cli.py#L1-L63)

### 外部 Harness 清单格式

`plugins/manifests/` 下的清单文件（如 `echo-mcp.plugin.json`、`dsh-harness-core.plugin.json`）描述了如何加载外部 harness。

`echo-mcp.plugin.json` 是一个最小示例：声明 `mcp.command`、`mcp.args`、`mcp.cwd`、`mcp.timeoutMs` 与空的 `permissions` 数组。

`dsh-harness-core.plugin.json` 展示了更完整的结构：`capabilities` 能力数组、`slash_commands`、`dependencies`、`events`、`capability_models` 等。

**分节来源**
- [plugins/manifests/echo-mcp.plugin.json:1-13](file://plugins/manifests/echo-mcp.plugin.json#L1-L13)
- [plugins/manifests/dsh-harness-core.plugin.json:1-32](file://plugins/manifests/dsh-harness-core.plugin.json#L1-L32)

## 依赖关系分析

```mermaid
graph TB
    subgraph "MCP 层"
        A["client.rs<br/>McpClient"]
        B["host.rs<br/>HostManager"]
        C["registry.rs<br/>ToolRegistry"]
        D["catalog.rs<br/>CatalogEntry"]
        E["server.rs<br/>McpServer"]
    end

    subgraph "插件层"
        F["plugins/mod.rs<br/>Plugin / PluginRegistry"]
        G["plugins/manifest.rs<br/>PluginManifest"]
        H["plugins/mcp_launch.rs<br/>McpLaunchSpec"]
    end

    subgraph "外部"
        I["plugins/manifests/*.json"]
        J["btpanel-mcp"]
    end

    A --> B
    A --> C
    C --> A
    G --> F
    G --> H
    H --> F
    I --> G
    A --> D
    E --> C
```

**图表来源**
- [core/src/mcp/mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [core/src/plugins/mod.rs:1-80](file://core/src/plugins/mod.rs#L1-L80)
- [core/src/plugins/manifest.rs:1-80](file://core/src/plugins/manifest.rs#L1-L80)

**分节来源**
- [core/src/mcp/mod.rs:1-42](file://core/src/mcp/mod.rs#L1-L42)
- [core/src/plugins/mod.rs:1-80](file://core/src/plugins/mod.rs#L1-L80)

## 性能考量

- **进程复用**：`HostManager` 把 stdio server 的所有权提到进程级，同一 `endpoint`（command + args）只保留一个子进程，`initialize` 只在 spawn 时发生一次。
- **空闲回收**：超过空闲阈值由 `HostManager::reap_idle` 回收（kill + 摘除）。
- **熔断冷却**：连续失败达到阈值即熔断，冷却后下一次 acquire 重新拉起（默认冷却 60 秒，`DEFAULT_BREAKER_FAILURES = 1`）。
- **工具列表缓存**：300 秒 TTL，避免频繁轮询远程 server。
- **阻塞操作 offload**：stdio 传输统一经 `with_host()` 用 `spawn_blocking` 执行，不占用 tokio worker，宿主内部按 endpoint 串行化。
- **超时防护**：所有读取与写入路径都带超时，防止子进程不消费 stdin 导致管道写满而永久挂住。
- **内存上限**：`MAX_BODY_BYTES = 8 MiB` 防止超大 Content-Length 导致的 OOM。

[本节提供通用指导，不直接分析具体源码行]

## 疑难排查指南

### MCP server 启动超时

**现象**：客户端报告 `stdio MCP 读取超时（{}s，等待 {method}）` 或 `写入...请求超时`。

**原因与排查**：

1. 子进程启动后没有立即消费 stdin，导致写入管道填满。检查 `MARGUERITE_MCP_RECONNECT_BACKOFF_MS` 与 `STDIO_READ_TIMEOUT`（默认 30s）的取值。
2. 清单中的 `timeout_ms` 超出范围（钳制到 1..=120s），确认实际生效的超时。
3. 检查工作目录 `cwd` 是否解析正确（相对清单目录解析，不含分隔符时走 PATH）。

**定位手段**：查看 `HostStatus.initialize_count` 与 `HostStatus.tools`，确认进程是否真的完成了一次 `initialize`。

### 消息序列号不匹配

**现象**：工具调用返回错误或结果错位。

**原因**：`Proc::request()` 与 `Server::request()` 都使用自增的 `next_id` / `seq`，并且**只接受同 id 的响应**。如果服务端在同一连接上并发发出多条响应、或者客户端重复使用旧实例，可能出现 id 不匹配。

**排查要点**：

- 确认 `next_id` 每调用一次自增。
- 确认响应体中 `id` 与 `value.get("id").and_then(Value::as_u64)` 的比较逻辑。
- 通知（不带 `id` 的 JSON-RPC 对象）应被跳过。

### Manifest 字段缺失

**现象**：清单解析报 `项 interface` / `项 author` / 等字段级诊断。

**原因**：

- `interface` 未声明（`None`）时默认可加载，但若写了非法值（不在 8 种 v1 kind 中），会报 `manifest.interface_unknown`。
- `author` 必须是字符串或 `{name}` 对象，其他形状会走 `de_author` 解析失败。
- `activation` 若为 `Hot` 但未见 `entry`，诊断码为 `manifest.hot_without_entry`。

**排查手段**：使用 `ManifestLoadReport.is_clean()` 检查是否零问题，遍历 `issues` 获取文件路径与项名。

### Feature gate 未启用导致符号未找到

**现象**：编译期报 `external-detectorscope` 或 `external-code2video` 未定义。

**原因**：这些能力由 Cargo feature gate 控制，未启用对应 feature 时相关模块不被编译。

**解决**：在 Cargo.toml 的 features 中声明对应的 feature，或在构建命令中带上 `--features`。

### 离线场景下 sidecar 返回 501 的行为差异

**现象**：离线环境下某些 MCP 工具返回 501，而非预期的 `ServerNotReady` 或降级。

**原因**：`probe()` 只证明主机活着（GET 根路径 2xx/5xx 视为可达），并不等价于 MCP 会话可用。反向代理 502、静态首页 200 都会让 `probe()` 成功，但 `open_session()` 仍会失败——这正是要区分的两种情况。

**排查要点**：

- 用 `probe()` 区分可达性与会话可用性。
- 关注 `is_connected()` 的状态是否与真实状态一致（`disconnect()` 会同时清除连接状态与工具缓存）。
- 检查 `list_tools()` 和 `call_tool()` 的重连分支是否正确落盘到日志。

### 重连后仍然失败

**现象**：`MCP list_tools 重连失败` 或 `MCP 工具 'X' 重连失败`。

**原因**：第一次传输失败 → 标记断开 → 退避 → 尝试 `open_session()` → 再次失败。此时连接状态被置为不可信（`mark_disconnected()`），工具缓存被清空。

**应对**：检查首次错误的根本原因（网络、鉴权、服务端崩溃），避免依赖“静默重试”掩盖真问题。

```mermaid
stateDiagram-v2
    [*] --> 未连接
    未连接 --> 已连接 : "open_session() 成功"
    已连接 --> 已连接 : "list_tools() 成功"
    已连接 --> 未连接 : "transport 失败后重连仍失败"
    未连接 --> 未连接 : "重连失败"
    已连接 --> 未连接 : "disconnect()"
```

**图表来源**
- [core/src/mcp/client.rs:750-900](file://core/src/mcp/client.rs#L750-L900)
- [core/src/mcp/host.rs:60-120](file://core/src/mcp/host.rs#L60-L120)

[本节结合源码行为给出排查思路，部分定位细节引用源码行]

## 结论

MCP 与插件扩展机制在本仓库中形成了清晰的分层：

- **客户端层**（`client.rs`）负责与外部 MCP server 的协议交互，用 Transport/Protocol 二分错误来指导重连，用 `instance_key` 保证多实例隔离，用脱敏的 `BearerToken` 保障凭据不泄漏。
- **宿主层**（`host.rs`）负责进程级生命周期、空闲回收与熔断，把外部进程崩溃的风险隔离在独立进程中。
- **注册表层**（`registry.rs`）通过 `ToolExecutor` 抽象统一本地工具与 MCP 工具，并在调用前做严格的参数契约校验。
- **清单层**（`manifest.rs`）用声明式数据描述插件，兼容 v1 kind、展示元数据、钩子、权限与 MCP 子进程启动声明，并提供逐项的诊断上报。
- **外部 harness**（`plugins/manifests/*.json`）与 `btpanel-mcp` 提供了实际的集成范例，覆盖了 stdio 与 SSE 两种传输。

这套设计的核心收益是：**把“有什么能力”这个事实从手工文档下沉到可机读的清单与目录中**，同时把外部进程的稳定性、凭据安全、超时与内存占用等运行时风险都收敛到明确的策略点上。

[本节总结前述内容，不直接分析具体源码行]

## 附录：完整示例

### 示例一：新增一个 MCP 客户端消费的完整流程

**步骤 1 — 声明 manifest**

在 `plugins/manifests/` 下新增 `.plugin.json`，至少填写 `name`、`version`、`description`、`author`，以及 `mcp.command` / `mcp.args` / `mcp.cwd` / `mcp.timeoutMs` 与 `permissions`。参考 `echo-mcp.plugin.json` 的最小写法。

**步骤 2 — 注册**

清单通过 `PluginManifest::load_dir_reporting` 加载，成功条目加入 `ManifestLoadReport.manifests`，问题条目加入 `issues`。随后 `ManifestPlugin` 把清单桥接为既有 `Plugin`，可以直接 `register` 进 `PluginRegistry`，与原生编译期插件共存。

**步骤 3 — 调用**

通过 `PluginRegistry::invoke(capability, input, ctx)` 按能力名路由调用。能力名来自清单的 `capabilities` 或从 hooks/skills 推导。

**步骤 4 — 诊断**

检查 `ManifestLoadReport.is_clean()` 是否为真；若为假，遍历 `issues` 拿到 `file`、`item`、`code`、`message`，即可精确定位到出错的清单文件与字段。

**步骤 5 — 调用 MCP 工具**

`McpClient::list_tools()` 拉取工具列表并缓存；`call_tool(name, args)` 发起调用。若需要预热，先调用 `connect()` / `open_session()` 建立会话。调用前参数会经 `validate_tool_args()` 校验，非法参数立刻返回 `INVALID_PARAMS`。

```mermaid
flowchart TD
    S1["声明 manifest"] --> S2["load_dir_reporting 解析"]
    S2 --> S2a{"解析成功?"}
    S2a -->|否| Diag["记录 ManifestIssue<br/>file/item/code/message"]
    S2a -->|是| S3["ManifestPlugin 桥接为 Plugin"]
    S3 --> S4["PluginRegistry.register"]
    S4 --> S5["PluginRegistry.invoke(capability)"]
    S5 --> S6["McpClient.list_tools() / call_tool()"]
    S6 --> S7["validate_tool_args 参数校验"]
    S7 --> S8["返回 ToolResult"]
```

**图表来源**
- [core/src/plugins/manifest.rs:200-500](file://core/src/plugins/manifest.rs#L200-L500)
- [core/src/mcp/client.rs:750-900](file://core/src/mcp/client.rs#L750-L900)
- [core/src/mcp/registry.rs:1-200](file://core/src/mcp/registry.rs#L1-L200)

**分节来源**
- [plugins/manifests/echo-mcp.plugin.json:1-13](file://plugins/manifests/echo-mcp.plugin.json#L1-L13)
- [core/src/plugins/manifest.rs:200-500](file://core/src/plugins/manifest.rs#L200-L500)

### 示例二：新增一个插件 / 扩展

**步骤 1 — 契约声明**

实现 `Plugin` trait，至少提供 `meta()` 与 `on_load()`；可选提供 `on_unload()`、`capabilities()`、`execute()`。在 `capabilities()` 中声明插件提供的能力名（供注册表路由）。

**步骤 2 — Registry 接入**

用 `PluginRegistry::register(Arc::new(MyPlugin))` 注册。`register` 会清理旧索引并重建，之后 `invoke()` 即可按能力名分发。

**步骤 3 — Feature gate 条件编译**

若插件依赖 `external-detectorscope` 或 `external-code2video` 等特性，需要在 Cargo.toml 中声明对应的 feature，并用 `#[cfg(feature = "...")]` 包裹相关模块与入口，保证未启用时这些符号不参与编译。

**步骤 4 — 清单声明 MCP 子进程（如需动态加载）**

在 manifest 的 `mcp` 块中声明 `command`、`args`、`env`、`cwd`、`timeoutMs`。注意：

- `command` 不含路径分隔符时按 PATH 查找；相对路径按清单目录解析。
- `timeout_ms` 会被钳制到 1..=120s（`MAX_TIMEOUT_MS = 120_000`）。
- 环境白名单 `SYSTEM_ENV_KEYS` 之外的宿主变量不会继承，必须显式写在清单 `env` 中。

```mermaid
classDiagram
    class Plugin {
        <<trait>>
        +meta() PluginMeta
        +on_load(ctx) Result
        +on_unload() void
        +capabilities() Vec~String~
        +execute(capability, input, ctx) Result
    }

    class PluginMeta {
        +String name
        +String version
        +String description
        +Option~String~ author
    }

    class PluginRegistry {
        +register(plugin) void
        +load_all(ctx) Vec~(String, Result)~
        +unload_all() void
        +invoke(capability, input, ctx) Result
        +len() usize
        +is_empty() bool
        +list_meta() Vec~PluginMeta~
    }

    class PluginManifest {
        +String name
        +String version
        +Option~PluginInterface~ interface
        +Option~PluginPresentation~ presentation
        +Vec~String~ capabilities
        +Option~McpLaunchSpec~ mcp
    }

    class McpLaunchSpec {
        +String command
        +Vec~String~ args
        +HashMap~String,String~ env
        +Option~String~ cwd
        +u64 timeout_ms
    }

    PluginRegistry --> Plugin : "持有多个"
    Plugin --> PluginMeta : "返回元信息"
    PluginManifest --> McpLaunchSpec : "可选声明"
```

**图表来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/manifest.rs:200-500](file://core/src/plugins/manifest.rs#L200-L500)
- [core/src/plugins/mcp_launch.rs:1-200](file://core/src/plugins/mcp_launch.rs#L1-L200)

**分节来源**
- [core/src/plugins/mod.rs:1-200](file://core/src/plugins/mod.rs#L1-L200)
- [core/src/plugins/mcp_launch.rs:1-200](file://core/src/plugins/mcp_launch.rs#L1-L200)