# Gateway 网关与 WebSocket RPC 协议

<cite>
**本文引用的文件 **
- [core/src/gateway/mod.rs](file://core/src/gateway/mod.rs)
- [core/src/gateway/server.rs](file://core/src/gateway/server.rs)
- [core/src/gateway/protocol.rs](file://core/src/gateway/protocol.rs)
- [core/src/gateway/methods.rs](file://core/src/gateway/methods.rs)
- [core/src/gateway/sidecar_proxy.rs](file://core/src/gateway/sidecar_proxy.rs)
- [core/src/gateway/approvals.rs](file://core/src/gateway/approvals.rs)
- [core/src/gateway/elevated.rs](file://core/src/gateway/elevated.rs)
- [core/src/gateway/trust_rpc.rs](file://core/src/gateway/trust_rpc.rs)
- [code-wiki/04-gateway-rpc.md](file://code-wiki/04-gateway-rpc.md)
- [scripts/dev/audit-gateway-methods.py](file://scripts/dev/audit-gateway-methods.py)
</cite>

## 目录

1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心常量与服务事实](#核心常量与服务事实)
4. [HTTP REST API 端点](#http-rest-api-端点)
5. [WebSocket JSON-RPC 协议](#websocket-json-rpc-协议)
6. [方法族与安全策略](#方法族与安全策略)
7. [会话与读写 API](#会话与读写-api)
8. [侧车代理与离线行为](#侧车代理与离线行为)
9. [依赖关系分析](#依赖关系分析)
10. [性能注意事项](#性能注意事项)
11. [故障诊断指南](#故障诊断指南)
12. [结论](#结论)

## 简介

Marguerite 的本地 Gateway 是桌面端与应用前端的主要入站接口，同时承担 HTTP REST、WebSocket JSON-RPC 和静态 Web UI 托管三类职责。协议版本 `PROTOCOL_VERSION = 3`，默认端口为 `DEFAULT_PORT = 18_790`，默认仅绑定回环地址 `127.0.0.1`；心跳 tick 周期为 `TICK_INTERVAL_MS = 30_000` 毫秒。它通过 Rust 原生实现一批状态、只读和治理相关的方法，将另一批“Python sidecar 能力”按方法前缀转发给 Python 侧车，并在未识别路由上提供 `ANY /api/*` 通配代理。

本文面向集成方与维护者，逐条给出服务基本事实、REST 路由契约、WS 握手与消息格式、方法声明语义、会话读取与引用、侧车离线降级路径，以及调试建议。代码级依据主要来自 `core/src/gateway` 下的 `mod.rs`、`server.rs`、`protocol.rs`、`methods.rs`、`sidecar_proxy.rs`、`approvals.rs`、`elevated.rs` 与 `trust_rpc.rs`，并对公开方法清单做契约级别说明。

## 项目结构

Gateway 位于 `core/src/gateway/`，顶层以主题模块组织：`auth`、`rate_limit`、`approvals`、`elevated`、`trust_rpc`、`sessions`、`chat`、`memory`、`workspace`、`artifacts`、`phone`、`mcp_router`、`queue_rpc`、`checkpoint_rpc`、`session_refs`、`session_read`、`session_search`、`session_changes`、`sidecar_proxy`、`protocol`、`methods` 等（见 `mod.rs` 顶部 `pub mod` 列表）。其中：

- `mod.rs` 暴露 `DEFAULT_PORT` 与 `run` / `GatewayState`。
- `server.rs` 负责监听、路由装配、WS 升级、REST 处理器、限流与安全头中间件、优雅关闭与侧车生命周期。
- `protocol.rs` 定义帧构造函数、错误类型与声明面常量。
- `methods.rs` 是唯一公开的异步分派入口。
- `sidecar_proxy.rs` 实现 `/api/{*path}` 的通用侧车代理。
- `approvals.rs`、`elevated.rs`、`trust_rpc.rs` 是安全关键写接口的独立实现。

```mermaid
graph TB
    Client["浏览器 / 桌面客户端"] --> Rest["Gateway REST<br/>127.0.0.1:18790"]
    Client --> Ws["Gateway WebSocket /ws"]
    Rest --> Health["/api/health"]
    Rest --> Approvals["/api/approvals*"]
    Rest --> Elevated["/api/elevated-mode"]
    Rest --> Artifacts["/api/v1/artifacts/{id}"]
    Rest --> Update["/api/system/update"]
    Rest --> Phone["/api/phone/*"]
    Rest --> Proxy["/api/{*path}<br/>侧车代理"]
    Proxy --> Sidecar["Python 侧车"]
    Ws --> Rpc["JSON-RPC<br/>req/res/event/ping/pong"]
    Rpc --> Dispatch["methods::dispatch"]
    Dispatch --> RustImpl["Rust 原生实现"]
    Dispatch --> PyProxy["Python 方法前缀代理"]
    RustImpl --> Bus["EventBus"]
    Ws --> Bus
```

**图表来源 **
- [core/src/gateway/mod.rs:110-134](file://core/src/gateway/mod.rs#L110-L134)
- [core/src/gateway/server.rs:280-345](file://core/src/gateway/server.rs#L280-L345)
- [core/src/gateway/methods.rs:90-139](file://core/src/gateway/methods.rs#L90-L139)
- [core/src/gateway/sidecar_proxy.rs:150-183](file://core/src/gateway/sidecar_proxy.rs#L150-L183)

本节不逐行分析具体代码，因此不附加“本节来源”。

## 核心常量与服务事实

| 项 | 值或含义 | 位置 |
|---|---|---|
| 默认端口 | `18_790` | [core/src/gateway/mod.rs:115-129](file://core/src/gateway/mod.rs#L115-L129) |
| 协议版本 | `PROTOCOL_VERSION = 3` | [core/src/gateway/protocol.rs:13-14](file://core/src/gateway/protocol.rs#L13-L14) |
| 心跳周期 | `TICK_INTERVAL_MS = 30_000` | [core/src/gateway/protocol.rs:17-18](file://core/src/gateway/protocol.rs#L17-L18) |
| 支持事件 | `tick`、`sessions.changed`、`artifact.updated`、`desktop.action_done`、`session.event.*` | [core/src/gateway/protocol.rs:859-861](file://core/src/gateway/protocol.rs#L859-L861) |
| 支持方法规模 | `SUPPORTED_METHODS` 约 599 条 | [core/src/gateway/protocol.rs:21-400](file://core/src/gateway/protocol.rs#L21-L400) |
| 认证机制 | WS `connect.params.auth.token` 校验；REST 使用同一网关 token | [core/src/gateway/protocol.rs:1005-1010](file://core/src/gateway/protocol.rs#L1005-L1010)，[core/src/gateway/auth.rs](file://core/src/gateway/auth.rs) |
| 鉴权边界 | 绑定由 `node::decide_bind` 决定，失败回落到 `127.0.0.1` 并告警 | [core/src/gateway/server.rs:510-549](file://core/src/gateway/server.rs#L510-L549) |
| 健康探测 | `GET /api/health`，限流豁免 | [core/src/gateway/server.rs:418-446](file://core/src/gateway/server.rs#L418-L446) |
| 会话活跃判定 | `LAST_AGENT_ACTIVITY_MS` 最近 60 秒判定工具面“工作中”态 | [core/src/gateway/methods.rs:62-89](file://core/src/gateway/methods.rs#L62-L89) |

默认端口是编译期单一事实源：`mod.rs` 明确记录改动需同步 Tauri 配置、WebUI Vite 代理脚本与 `scripts/verify_first_run.ps1`。服务端在启动时还会输出真实监听地址、是否 LAN 监听、侧车是否已注册等信息，便于排查“连不上”与“连到旧实例”。

**本节来源 **
- [core/src/gateway/mod.rs:110-134](file://core/src/gateway/mod.rs#L110-L134)
- [core/src/gateway/protocol.rs:13-18](file://core/src/gateway/protocol.rs#L13-L18)
- [core/src/gateway/protocol.rs:859-861](file://core/src/gateway/protocol.rs#L859-L861)
- [core/src/gateway/server.rs:510-569](file://core/src/gateway/server.rs#L510-L569)
- [core/src/gateway/methods.rs:62-89](file://core/src/gateway/methods.rs#L62-L89)

## HTTP REST API 端点

Gateway 在 `build_router` 中注册路由，并按以下顺序匹配：具体 REST → WebSocket → `/phone` → `/control` → `/control/static` → 通配 `/api/{*path}` → fallback。中间件层先运行限流，再注入安全头，最后执行路径穿越防护。

### REST 路由总览

| 方法 | URL 模式 | 处理 | 鉴权 | 说明 |
|---|---|---|---|---|
| GET | `/ws` | `ws_handler` → `handle_ws` | WS 升级时 Origin 校验 + `connect.params.auth.token` | WebSocket JSON-RPC |
| GET | `/api/health` | `api_health` | 无；限流豁免 | 返回状态、引擎名、版本、uptime、数据目录 |
| GET | `/api/approvals` | `gateway::approvals::approvals_list` | 网关 token + Origin | 审批快照；合并 Rust 与侧车挂起队列 |
| POST | `/api/approvals/resolve` | `gateway::approvals::approvals_resolve` | 网关 token + Origin | 裁决审批；缺 `id` 返回 400 |
| POST | `/api/elevated-mode` | `gateway::elevated::elevated_mode` | 网关 token + Origin | 会话级提权开关 |
| GET | `/api/v1/artifacts/{id}` | `gateway::artifacts::artifact_download` | 网关 token | 下载产物字节 |
| GET | `/api/system/update` | `api_system_update` | 网关 token（本路由内校验） | 更新横幅状态探测 |
| POST | `/api/phone/redeem\|/progress\|/revoke` | `gateway::phone::*` | 手机凭据（非网关主 token） | 配对码与设备令牌 |
| ANY | `/api/{*path}` | `gateway::sidecar_proxy::api_proxy` | Origin + 网关 token（预览路径豁免） | 未知 API 转 Python 侧车 |
| GET | `/phone` | `control_root` | 无 | 探针断言 200 可达 |
| GET | `/control\|/control/\|/control/{*path}` | `control_root` / `control_spa_assets` | 由安全头与穿越守卫保护 | WebUI SPA 与静态资源 |
| 任意 | 其它 | `fallback` | — | 返回诊断页面或 404 |

**本节来源 **
- [core/src/gateway/server.rs:280-345](file://core/src/gateway/server.rs#L280-L345)
- [code-wiki/04-gateway-rpc.md:20-55](file://code-wiki/04-gateway-rpc.md#L20-L55)

### 健康端点

`GET /api/health` 返回稳定结构：`status`、`engine`、`version`、`uptime_ms`、`data_dir`。它不参与限流，也不要求 token，适合被外壳进程轮询；`version` 用于区分占用端口的是否为兼容版本的同产品网关。

请求示例路径：`curl http://127.0.0.1:18790/api/health`。响应不应被误认为健康检查的全部语义——如果连接成功但返回 503，表示网关正在运行而 Web UI 产物缺失。

错误处理：该方法本身不返回结构化业务错误；底层 TCP 或路由失败由 axum 转化为 HTTP 错误码。

**本节来源 **
- [core/src/gateway/server.rs:418-446](file://core/src/gateway/server.rs#L418-L446)
- [code-wiki/04-gateway-rpc.md:22-35](file://code-wiki/04-gateway-rpc.md#L22-L35)

### 审批端点

`GET /api/approvals` 返回 `{ pending, mode, allowPatterns, denyPatterns, sidecarOffline, pending_sidecar_offline }`。`pending_sidecar_offline` 是从侧车持久化队列文件中统计的未裁决数量，目的是让前端显示“侧车离线还有 N 条审批待同步”，而不是假装队列为空。

`POST /api/approvals/resolve` 接受 `{ id, approved }`（命名字段可含下划线变体），若缺少 `id` 返回 400。它在先查本进程审批注册表后未命中时，把裁决请求转发给 Python 侧车对应端点。两侧队列必须合并读取、双向转发裁决，否则会出现“卡片可推送，允许却无效”的问题。

鉴权层面，两个端点都拒绝跨源写请求；没有 `Origin` 的请求放行由 token 兜底，从而允许本机桌面客户端调用。

错误处理要点：

- 缺 token：返回 UNAUTHORIZED。
- 跨源写请求：返回 FORBIDDEN。
- 缺少 `id`：返回 BAD_REQUEST。
- 侧车离线：只报告本进程队列和离线计数；裁决转发失败表现为明确的 5xx 或下游错误。

**本节来源 **
- [core/src/gateway/approvals.rs:1-200](file://core/src/gateway/approvals.rs#L1-L200)
- [code-wiki/04-gateway-rpc.md:136-151](file://code-wiki/04-gateway-rpc.md#L136-L151)

### 提权端点

`POST /api/elevated-mode` 接受 `{ sessionKey | session_key, mode }`，`mode` 经 `guard::elevated::parse_mode` 解析，合法取值包括 `off`、`on`、`bypass`、`full` 等。该端点是能关闭人工审批的高风险写接口，因此同样要求网关 token 且拒绝跨源请求。

持久化失败时不得伪装成功：代码显式记录日志并返回 INTERNAL_SERVER_ERROR。这样前端不会因为“显示已开启”而产生静默权限漂移。

常见参数错误：

- 请求体不是合法 JSON：BAD_REQUEST。
- 缺少可用的 `sessionKey`：BAD_REQUEST。
- `mode` 无法解析：BAD_REQUEST。
- 落盘失败：INTERNAL_SERVER_ERROR，并把原始错误保留在服务端日志。

**本节来源 **
- [core/src/gateway/elevated.rs:1-106](file://core/src/gateway/elevated.rs#L1-L106)
- [code-wiki/04-gateway-rpc.md:152-154](file://code-wiki/04-gateway-rpc.md#L152-L154)

### 产物与更新端点

`GET /api/v1/artifacts/{id}` 是 Rust 中更具体的路由，优先级高于通配 `/api/{*path}`。它直接服务于产物字节下载，避免进入侧车代理流程。

`GET /api/system/update` 在注册了本路由后不再落入通配代理。它对上游返回 404 或 501 视为“此部署无更新通道”，其余状态原样透传。当侧车在线但请求失败时返回 BAD_GATEWAY 及 `update_check_unavailable`，前端会保留最后已知的更新提示，不会把它当成一次成功的“无更新”。

错误分类：

- 未通过网关 token 校验：UNAUTHORIZED。
- 侧车可用但请求失败：502 或 BAD_GATEWAY，带有结构性错误体。
- 未发现更新通道：返回 `available: false` 的稳定体。

**本节来源 **
- [core/src/gateway/server.rs:447-508](file://core/src/gateway/server.rs#L447-L508)
- [core/src/gateway/sidecar_proxy.rs:185-200](file://core/src/gateway/sidecar_proxy.rs#L185-L200)

### 手机号配对 REST 面

`POST /api/phone/redeem`、`/progress`、`/revoke` 由 `gateway::phone` 模块提供。它们使用的凭据是配对码与逐设备令牌，不是网关的主 token。文档注释特别强调该差异，避免测试或自动化脚本复用网关 token 产生误导性结果。

错误处理主要由 phone 模块各自处理；外部观察面应关注其返回的非 2xx 状态及 JSON 错误体，并与 `GET /api/health` 的健康判断分开对待。

**本节来源 **
- [code-wiki/04-gateway-rpc.md:24-43](file://code-wiki/04-gateway-rpc.md#L24-L43)

## WebSocket JSON-RPC 协议

WS 连接只走 `/ws`，由 `ws_handler` 完成升级，再由 `handle_ws` 初始化连接上下文、发送 challenge、建立 seq 与事件分发循环。协议头部描述明确把 handshake、常规调用、事件流、心跳、认证统一约束在一份契约中。

### 握手与帧类型

握手分为三步：

1. 服务端推送 `connect.challenge` 事件。
2. 客户端回 `connect` req，携带 `params.auth.token`。
3. 服务端返回带 `protocol` 字段的 HelloOk res，并同时暴露支持的 `methods` 与 `events`。

```mermaid
sequenceDiagram
    participant Client as "客户端"
    participant Gateway as "Gateway handle_ws"
    participant Protocol as "协议帧函数"
    participant Dispatch as "methods::dispatch"
    participant EventBus as "EventBus"

    Client->>Gateway: 建立 /ws
    Gateway->>Client: event connect.challenge
    Client->>Gateway: req connect with token
    Gateway->>Protocol: hello_frame(id, SUPPORTED_METHODS, SUPPORTED_EVENTS)
    Protocol-->>Client: res HelloOk
    Client->>Gateway: req <method>
    Gateway->>Dispatch: dispatch(method, params)
    alt 正常结果
        Dispatch-->>Client: res ok payload
    else 失败
        Dispatch-->>Client: res error RpcError
    end
    Gateway->>Client: event sessions.changed / tool_use_start ...
    Client->>Gateway: ping
    Gateway->>Client: pong
```

**图表来源 **
- [core/src/gateway/protocol.rs:1005-1010](file://core/src/gateway/protocol.rs#L1005-L1010)
- [core/src/gateway/protocol.rs:1034-1045](file://core/src/gateway/protocol.rs#L1034-L1045)
- [core/src/gateway/protocol.rs:1070-1132](file://core/src/gateway/protocol.rs#L1070-L1132)
- [core/src/gateway/methods.rs:90-139](file://core/src/gateway/methods.rs#L90-L139)

| 类型 | 方向 | 关键字段 | 用途 |
|---|---|---|---|
| `event connect.challenge` | 服务端→客户端 | `event`、`payload` | 触发认证握手 |
| `req connect` | 客户端→服务端 | `type`、`id`、`method`、`params.auth.token` | 提交网关 token |
| `res HelloOk` | 服务端→客户端 | `ok`、`payload.protocol`、`features.methods`、`features.events` | 宣告协议版本与方法集合 |
| `req` | 客户端→服务端 | `type`、`id`、`method`、`params` | 普通方法调用 |
| `res ok` | 服务端→客户端 | `ok`、`payload` | 成功返回体 |
| `res error` | 服务端→客户端 | `ok: false`、`error` | 失败返回体 |
| `event` | 服务端→客户端 | `event`、`payload`、`meta`、`seq` | 事件与 tick 保活 |
| `ping` | 客户端→服务端 | `type` | 心跳 |
| `pong` | 服务端→客户端 | `type` | 心跳应答 |

`seq` 从 1 递增，客户端进行连续性校验；出现断档时应重连。服务端还周期性推送 tick 事件以保持长连接存活。`tick_frame` 的构造与 `SUPPORTED_EVENTS` 中的 `tick`、`sessions.changed`、`artifact.updated`、`desktop.action_done` 共同构成事件面。

错误对象由 `RpcError` 承载，对齐客户端 `RpcErrorDetail`。它的字段语义如下：

| 字段 | 类型语义 | 使用建议 |
|---|---|---|
| `code` | 短码，如 `UNAUTHORIZED`、`TIMEOUT`、`ABORTED` | 供客户端分条件重试或降级 |
| `message` | 面向人类或调试的消息 | 不宜直接拼接到日志敏感位置 |
| `details` | Box<Value> | 结构化详情；序列化时被忽略为空的情况 |
| `retryable` | 布尔 | 幂等读可退让重试；非幂等写应关闭 |
| `retry_after_ms` | 可选超时 | 配合限流或服务端拥塞时使用 |
| `accepted` | 布尔 | 标识已被服务接受而非立即失败，常用于异步任务或已排队的调用 |

**本节来源 **
- [core/src/gateway/protocol.rs:1005-1132](file://core/src/gateway/protocol.rs#L1005-L1132)
- [core/src/gateway/protocol.rs:872-906](file://core/src/gateway/protocol.rs#L872-L906)
- [code-wiki/04-gateway-rpc.md:60-95](file://code-wiki/04-gateway-rpc.md#L60-L95)

### 序列号、心跳与断连恢复

`seq` 是服务端推送有序事件的保证键：

- 初始事件与 tick 都带连续递增 `seq`。
- 客户端收到乱序或缺失 `seq` 时，应视为连接状态不可信。
- 断连后应重建连接，重新完成 challenge→connect→HelloOk，并从新的 seq 继续消费事件。
- ping/pong 由客户端主动发起，作为上层心跳探活，tick 则由服务端周期性推送。

心跳异常的首要症状是 `seq` 长期停滞或跳号，随后触发客户端重连逻辑。`TICK_INTERVAL_MS = 30_000` 既是推送周期，也与 `HelloOk.policy.tick_interval_ms` 口径一致。

**本节来源 **
- [core/src/gateway/protocol.rs:1-18](file://core/src/gateway/protocol.rs#L1-L18)
- [core/src/gateway/protocol.rs:1122-1132](file://core/src/gateway/protocol.rs#L1122-L1132)

### 方法声明与前端契约

`SUPPORTED_METHODS` 是前端 `supportsMethod()` 的依据，也是契约守卫的对象：

- 前端门控的方法必须在清单中，否则界面入口不可见。
- 清单中声明的方法必须有对应实现，否则会报“假能力”。
- 命中 Python 代理前缀却又已有 Rust 实现的方法，需登记进 `RUST_OWNED_METHODS`。
- 未被 `dispatch_sync` 覆盖的方法必须登记到 `ASYNC_ONLY_METHODS`。

`scripts/dev/audit-gateway-methods.py` 在 CI 门禁中检查这三组一致性，可以据此排查“功能静默不可见”和“声明但没有实现”两类问题。

**本节来源 **
- [code-wiki/04-gateway-rpc.md:76-94](file://code-wiki/04-gateway-rpc.md#L76-L94)
- [scripts/dev/audit-gateway-methods.py:1-158](file://scripts/dev/audit-gateway-methods.py#L1-L158)

## 方法族与安全策略

### 方法分派族

Gateway 的公共异步入口是 `methods::dispatch`，所有错误都会统一经过 `guard_retryable` 收口。实际实现散落在各子模块中，例如 `chat`、`sessions`、`config`、`sandbox`、`router`、`models`、`plugins`、`tools`、`governance`、`workspace`、`plan`、`harness`、`tactics`、`line`、`selfevolve`、`memory`、`capacity refs`、`liveness_rpc`、`checkpoint_rpc`、`queue_rpc`、`brief_rpc`、`persona_rpc`、`tactics_rpc`、`mouse_cluster_rpc`、`formation`、`group` 等。

分派优先顺序包含多个层次：

1. `RUST_OWNED_METHODS`：永不代理 Python 侧车。典型包括 `artifacts.list`、`models.config_path`、`models.access.*`、`chat.clarify*`、`chat.retry`、`review.*`、`sessions.timeline*`、`taskBall.*`、`prompt.contract.report`、`budget.energy.report`、`media.edit.*` 等。
2. `PY_FIRST_METHODS`：优先交给 Python 的少量方法，例如若干 `config.*`、`onboarding.*`、`router.selflearning.status` 与 `providers.status`。
3. `RUST_FIRST_METHODS`：优先由 Rust 回答的方法族，例如规则、上下文引用、计划配置、决策路由、模型配置路径、访问校验、本地模型、沙箱策略、上下文管理等。
4. `PY_ENGINE_PREFIXES`：命中即代理 Python 侧车。
5. `ASYNC_ONLY_METHODS`：必须由异步分派发起的阻塞型方法，同步路径会返回 ASYNC_ONLY 错误。

同步路径 `dispatch_sync_inner` 会在早期阶段处理 ops、goal 适配、具名适配器、`RUST_FIRST_METHODS`、Python 前缀、`ASYNC_ONLY_METHODS`，最后才落到 `dispatch_rust`。这种多层判定是为了防止“读写不同源”或“侧车离线导致全部方法退化”的情况扩大化。

**本节来源 **
- [core/src/gateway/methods.rs:1-200](file://core/src/gateway/methods.rs#L1-L200)
- [code-wiki/04-gateway-rpc.md:95-134](file://code-wiki/04-gateway-rpc.md#L95-L134)

### 鉴权与信任通道

鉴权的基本事实是：

- WS 握手在 token 已配置时强制校验；token 缺失与 token 错误走同一路径拒绝。
- 静态路径与 SPA 回退在路由匹配前先做 `..` 穿越防御。
- WS 升级阶段校验 Origin；没有 Origin 的原生客户端放行，由 token 兜底。
- REST token 通过 `auth::rest_authorized` 校验，审批、提权和通用 `/api/*` 代理都复用它。
- 实例指针只记录定位信息，不记录 token；清理过期指针避免旧路径泄露失效凭据。

`trust_rpc.rs` 提供信任校准 RPC：`trust.list`、`trust.grant`、`trust.revoke`、`trust.revoke_all`。授予时可指定 trust level、tool、mode、session、参数指纹和 ttl；撤销时必须显式删除持久化条目。持久化失败时要回滚内存授权并返回可信错误码 `TRUST_PERSIST_FAILED`，避免“半套授权落地”造成后续行为不一致。

**本节来源 **
- [core/src/gateway/protocol.rs:1-18](file://core/src/gateway/protocol.rs#L1-L18)
- [core/src/gateway/server.rs:280-345](file://core/src/gateway/server.rs#L280-L345)
- [core/src/gateway/trust_rpc.rs:1-200](file://core/src/gateway/trust_rpc.rs#L1-L200)
- [code-wiki/04-gateway-rpc.md:155-166](file://code-wiki/04-gateway-rpc.md#L155-L166)

### 限流与安全头

`GatewayState` 持有全局限流器，桶配置来自 `gateway.rate_limit_capacity()` 与 `gateway.rate_limit_refill()`。限流仅作用于 REST `/api/*`；`/api/health`、WS 和 `/control` 静态资源不在限制范围内。超限返回 HTTP 429，并附带 JSON-RPC 风格错误体，以便客户端根据 `retry_after_ms` 退避。

控制面还应用三层中间件：

1. REST 限流层。
2. CSP、X-Frame-Options、nosniff、Referrer-Policy 等安全头层。
3. 路径穿越守卫，在路由匹配前拒绝解码后的 `..` 路径。

限流的实际阈值来自配置与桶容量；调用方应遵循 429 的重试退避策略，而不是自行高频轮询。

**本节来源 **
- [core/src/gateway/server.rs:100-170](file://core/src/gateway/server.rs#L100-L170)
- [code-wiki/04-gateway-rpc.md:100-116](file://code-wiki/04-gateway-rpc.md#L100-L116)

## 会话与读写 API

Gateway 的会话面分布在多个模块中：`sessions`、`chat`、`session_read`、`session_search`、`session_changes`、`session_timeline`、`sessions_insights`、`sessions_portability`、`checkpoint_rpc`、`queue_rpc`、`session_refs`、`memory`、`context_refs`、`attachment*`、`tools.*` 等。

### 会话加载、搜索与变化

会话加载通过 `sessions.load` 类方法族实现，搜索由 `session_search` 提供，变化追踪由 `session_changes` 暴露，`sessions.messages.subscribe`、`sessions.messages.snapshot`、`sessions.messages.hydrate` 则是对消息层变化的查询与订阅入口。

核心纪律包括：

- 每个会话拥有独立 Engine 和私有 EventBus，桥接层只订阅以会话为前缀的事件。
- 一轮对话结束后发布唯一富 `Done` 收据，避免重复收据引发前端状态机错乱。
- 幂等调用通过 `clientRequestId` 去重；重放应返回既有 task_id 而非重复创建副作用。
- `chat.abort` 中止后台任务并发布 reason=aborted 收据。
- 运行态查询由 `running_sessions`、`stop_running_task`、`is_session_running` 提供。
- `chat.history` 返回感知层当前会话历史。

**本节来源 **
- [code-wiki/04-gateway-rpc.md:117-133](file://code-wiki/04-gateway-rpc.md#L117-L133)
- [core/src/gateway/methods.rs:1-60](file://core/src/gateway/methods.rs#L1-L60)

### checkpoint_rpc 与 queue_rpc

`checkpoint_rpc` 提供回合断点相关的读取与诊断；`queue_rpc` 管理后端执行队列与排队状态。两者都属于“调度与运行时可见性”的只读或轻量控制面，通常不应成为高吞吐写路径的核心瓶颈。对这类接口的频繁轮询应在客户端合并为合理的刷新间隔。

**本节来源 **
- [core/src/gateway/mod.rs:85-99](file://core/src/gateway/mod.rs#L85-L99)
- [code-wiki/04-gateway-rpc.md:100-116](file://code-wiki/04-gateway-rpc.md#L100-L116)

### session_refs 引用与授权

`session_refs` 提供 SessionRefPackage v1 的能力，包括导入、raw/redacted 读取、修订授权、物化、内容导入、格式化列表、校验、扫描与渲染。这些操作中，validate、scan、render 是无副作用或只读的；带修订号的写操作需要 expected revision/hash，避免并发写入导致覆盖。

对于外部导入的会话包，前端或客户端应：

- 先执行 `session_refs.validate` 与 `session_refs.scan`。
- 使用 raw/redacted 两套视图展示敏感差异。
- 在写操作时带上预期的 revision。
- 遇到 `accepted` 标识时区分“已接收异步处理”与“立即成功”。

**本节来源 **
- [core/src/gateway/methods.rs:200-240](file://core/src/gateway/methods.rs#L200-L240)

### chat 与 tools 读写链

`chat.send` 是异步入口，真正执行由内部引擎 run turn reply 处理；`chat.retry` 用于对失败轮次执行真正的重新执行，而不新增用户消息行；`chat.abort` 中止运行任务。`chat.history` 属于读取路径，适合用来补全 UI 历史。

工具侧有独立的副作用账本运维接口：`tools.ledger.list` 与 `tools.ledger.resolve` 提供 O(n) 列表与显式核验。`tools.catalog`、`tools.patch.get`、`tools.patch.set` 提供目录与补丁读取/写入。沙箱策略与路径选择方法族则保证工具执行环境处于受控工作空间内。

**本节来源 **
- [code-wiki/04-gateway-rpc.md:95-133](file://code-wiki/04-gateway-rpc.md#L95-L133)

## 侧车代理与离线行为

Python sidecar 通过 `py_client()` 与 `py_sidecar()` 双句柄原子注册。网关在 `maybe_bootstrap_pyengine` 中后台拉起或复用侧车；失败时设置 `SidecarPhase::Failed`，但不阻止 Gateway 主线启动。`SidecarPhase` 的三个状态分别是 Starting、Ready、Failed。

当 `Starting` 时，尚未就绪的 Python 方法会返回 `SIDECAR_STARTING`，让前端显示“初始化中”并自动重试，而不是弹出错误。Ready 之后可正常代理；Failed 则退化为 NOT_IMPLEMENTED。

`/api/{*path}` 的通配代理遵循诚实原则：

- 侧车未注册：沿用既有 501 语义。
- 侧车在线但连不上：返回 502 或 `sidecar_unreachable`。
- 请求体与响应体为 Stream，避免大附件整块进内存。
- 不转发客户端 `authorization`，只带网关共享 token。
- `cookie` 原样转发。
- 逐跳头双向都不转发。
- capability preview 路径使用一次性 URL 能力令牌直载，不走网关 token。

JSON 请求默认 30 秒超时；文件流、附件、产物预览、bundle 导出等走 5 分钟白名单超时。若超时无上限，侧车卡死会导致控制台请求永久挂起。

```mermaid
flowchart TD
    Start["任意 /api/* 请求"] --> Match["是否有 Rust 更具体路由"]
    Match -->|是| Rust["Rust 原生处理"]
    Match -->|否| Proxy["sidecar_proxy"]
    Proxy --> Origin["同源 Origin 校验"]
    Origin -->|拒绝| Forbidden["403 或 401 无凭据"]
    Origin -->|通过| Capability["是否需要网关 token"]
    Capability -->|预览路径| Forward["直载能力令牌 URL"]
    Capability -->|普通 API| Token["rest_authorized 校验"]
    Token -->|失败| Unauthorized["401 UNAUTHORIZED"]
    Token -->|通过| SidecarOnline{"侧车 base 是否存在"}
    SidecarOnline -->|不存在| Unimplemented["501 既有契约"]
    SidecarOnline -->|存在| Timeout["按 JSON 或 Stream 档计时"]
    Timeout --> Upstream["请求 Python 侧车"]
    Upstream --> Response["原样返回 2xx/4xx/5xx"]
```

**图表来源 **
- [core/src/gateway/sidecar_proxy.rs:1-200](file://core/src/gateway/sidecar_proxy.rs#L1-L200)
- [core/src/gateway/server.rs:74-120](file://core/src/gateway/server.rs#L74-L120)

**本节来源 **
- [core/src/gateway/sidecar_proxy.rs:1-200](file://core/src/gateway/sidecar_proxy.rs#L1-L200)
- [core/src/gateway/server.rs:1-120](file://core/src/gateway/server.rs#L1-L120)
- [code-wiki/04-gateway-rpc.md:167-183](file://code-wiki/04-gateway-rpc.md#L167-L183)

## 依赖关系分析

Gateway 的外部依赖可以分为五类：

1. 基础设施：axum、tokio、futures_util、serde_json、rusqlite。
2. 事件总线：`events::bus::EventBus` 向已连接 WS 客户端推送 `session.event.*`。
3. Python 侧车：`pyengine::sidecar` 与 `PyGatewayClient`，用 OnceLock 成对注册，避免“半注册”状态。
4. 安全与权限：`gateway::auth`、`gateway::approvals`、`gateway::elevated`、`gateway::trust_rpc`、`guard`、`node::decide_bind`。
5. 前端契约：`SUPPORTED_METHODS`、`SUPPORTED_EVENTS`、webui 契约校验脚本。

```mermaid
graph LR
    Server["gateway::server"] --> Methods["gateway::methods"]
    Server --> Protocol["gateway::protocol"]
    Server --> Sidecar["gateway::sidecar_proxy"]
    Server --> Auth["gateway::auth"]
    Server --> Rate["gateway::rate_limit"]
    Methods --> Sessions["gateway::sessions"]
    Methods --> Chat["gateway::chat"]
    Methods --> Guards["guard 与 elevated"]
    Methods --> Sidecar
    Methods --> EventBus["events::bus"]
    Proxy["sidecar_proxy"] --> Auth
    Proxy --> Sidecar["pyengine client"]
```

**图表来源 **
- [core/src/gateway/server.rs:280-345](file://core/src/gateway/server.rs#L280-L345)
- [core/src/gateway/methods.rs:1-60](file://core/src/gateway/methods.rs#L1-L60)
- [core/src/gateway/sidecar_proxy.rs:1-60](file://core/src/gateway/sidecar_proxy.rs#L1-L60)

**本节来源 **
- [core/src/gateway/mod.rs:1-134](file://core/src/gateway/mod.rs#L1-L134)
- [core/src/gateway/server.rs:280-345](file://core/src/gateway/server.rs#L280-L345)
- [core/src/gateway/methods.rs:100-200](file://core/src/gateway/methods.rs#L100-L200)
- [core/src/gateway/sidecar_proxy.rs:1-60](file://core/src/gateway/sidecar_proxy.rs#L1-L60)

## 性能注意事项

Gateway 的运行时设计已经做出多处显式的性能取舍，集成方应与之保持一致：

1. **心跳不能代替健康。** WS 心跳可能因网络抖动而延迟，`GET /api/health` 更适合轮询；心跳主要用于检测 seq 停滞和长连接丢失。
2. **`seq` 断连应快速重连。** 客户端不应在单条心跳丢失后立即放弃整个会话；应以 seq 连续性为最终判据，重连后重新拿 HelloOk 的方法与事件声明。
3. **禁止高频轮询 REST。** `/api/approvals` 会被进入会话、可选 2 秒轮询等场景频繁触发，快照拉取对侧车设有超时；过高频率只会放大启动期等待。
4. **严格区分 JSON 与流超时。** 上传、附件、产物预览和 bundle 导出走流超时；普通 JSON 走 30 秒超时。不要把文件传输混入 JSON 超时档。
5. **不自行缓存方法列表。** `SUPPORTED_METHODS` 只在 HelloOk 中变更版本时变化，前端可在会话周期内缓存，但不要硬编码到构建产物中。
6. **限流后退避。** 收到 429 后用 `retry_after_ms` 退避；不要原地指数增长到服务器承受范围以外。
7. **注意阻塞型方法。** `packs.execute` 与部分桌面自动化方法通过 blocking 任务调度执行，避免把这些调用放在同步路径或高频轮询中。
8. **侧车冷启动期间不要弹错误。** `SidecarPhase::Starting` 应显示“初始化中”，否则用户看到的第一批 `NOT_IMPLEMENTED` 会被当作失败。
9. **日志注意脱敏。** `RpcError.message` 可能包含终端或路径信息；`elevated` 持久化失败、trust 持久化失败等详细原因只能留在服务端日志。
10. **优雅关闭要留时间。** 网关退出时会尝试停止插件 MCP 子进程，最多等 2 秒；长时间运行的 chat 或 packs 执行应尽早响应 abort 信号。

本节为通用指导，不直接分析具体源码行，因此不附加“本节来源”。

## 故障诊断指南

### 如何观察 WebSocket 流量

推荐步骤：

1. 确认服务健康：`GET http://127.0.0.1:18790/api/health`。
2. 在浏览器 Network 面板筛选 WS，打开 `/ws` 连接。
3. 确认第一条服务端事件是 `connect.challenge`。
4. 客户端回复 `connect` req，携带 token。
5. 检查 HelloOk res 中的 `protocol`、`features.methods`、`features.events`。
6. 查看事件 `seq` 是否连续；首次连接应接近 `sessions.changed`、`tick` 这类系统事件。
7. 对可疑方法使用 WebSocket 的 inspector 抓一次 req/res；不要修改请求体中的 `id` 去猜测实现，应先看 HelloOk 方法列表。
8. 如果方法不可见，先检查它是否在 `SUPPORTED_METHODS` 中，再看它是 RUST_FIRST、PY_FIRST、RUST_OWNED 还是 PY_ENGINE_PREFIX 命中。
9. 对 REST，额外抓取 Origin 和 Authorization 头，确认 UNAUTHORIZED 与 FORBIDDEN_ORIGIN 的区别。

### 常见问题

| 现象 | 可能原因 | 处理方式 |
|---|---|---|
| 刚启动就报错，重试后正常 | 侧车尚未 Ready，Rust 方法返回 SIDECAR_STARTING 或 NOT_IMPLEMENTED | 前端按 Starting 显示“初始化中”，不弹错误 |
| WS 一直无 seq | 连接未完成握手，或事件总线未桥接 | 检查 challenge→connect→HelloOk 三段是否完整 |
| `seq` 断开后不再恢复 | 客户端未实现断档重连 | 在断档时主动重建 WS，并重新读取 HelloOk |
| 审批卡片存在但点击无效 | 裁决只查 Rust 队列，未转发到侧车 | 确认 `/api/approvals/resolve` 转发链路有效 |
| `/api/system/update` 每页刷出 501 | 更新路由之前未注册，落入通配代理 | 确认已由本路由拦截，并在缺失能力时返回稳定体 |
| 侧车在线但仍 501 | 通配路由优先级低于 Rust 具体路由，但该路径确无 Rust 实现 | 这是预期“未实现”语义，不是 Bug |
| 502 或 sidecar_unreachable | 侧车注册存在但请求失败/超时 | 查看 upstream 超时、HTTP 状态和日志 |
| 429 后重试仍被打回 | 未按 `retry_after_ms` 退避或超出桶上限 | 增加随机抖动并降低刷新频率 |
| 提权开关看起来成功但重启失效 | 持久化失败但错误被吞掉 | 检查 INTERNAL_SERVER_ERROR 与服务端日志 |
| trust 授予后仍然生效 | 持久化失败但内存授权未完全回滚 | 检查 TRUST_PERSIST_FAILED 和 `memory_rolled_back` |
| 浏览器跨源请求被拒 | Origin 被转发到侧车或与网关 host/port 不一致 | 依赖网关同源判定，不要让侧车再用浏览器的 Origin |
| 局域网连接失败 | `bind_host` 未通过 opt-in 与设备三重与 | 按日志的 `lan=false` 与 decide_bind 原因修复配置 |

### 推荐的诊断命令与日志目标

- REST：`curl http://127.0.0.1:18790/api/health`。
- WS：使用浏览器开发者工具或专用 probe 脚本抓取 `/ws`。
- 更新探测：`GET /api/system/update`，观察是否由本路由返回 `available:false`。
- 网关启用日志 target：`marguerite.model_prefixed`、`marguerite.turn_checkpoint`、`marguerite.tool_reliability`、`marguerite.gateway` 等模块前缀。
- 方法契约问题：运行 `python scripts/dev/audit-gateway-methods.py`，或在 CI 加 `--strict`。

**本节来源 **
- [code-wiki/04-gateway-rpc.md:20-95](file://code-wiki/04-gateway-rpc.md#L20-L95)
- [core/src/gateway/server.rs:447-508](file://core/src/gateway/server.rs#L447-L508)
- [core/src/gateway/sidecar_proxy.rs:1-200](file://core/src/gateway/sidecar_proxy.rs#L1-L200)
- [scripts/dev/audit-gateway-methods.py:1-158](file://scripts/dev/audit-gateway-methods.py#L1-L158)

## 结论

Gateway 网关是一个回环本地、基于 token 认证的混合协议服务：它既提供稳定的 REST 探测、审批与提权入口，也提供版本化的 WS JSON-RPC 面；它用 `SUPPORTED_METHODS` 与 `SUPPORTED_EVENTS` 对外公布能力，并用四层分派表保证 Rust 原生方法与 Python 侧车能力之间不发生读写异源或降级黑洞。`DEFAULT_PORT = 18_790`、`PROTOCOL_VERSION = 3`、`TICK_INTERVAL_MS = 30_000`、`seq` 连续性与 `SidcarPhase` 是理解它行为最关键的五个不变量。

维护 API 文档和客户端代码时，建议把以下内容作为契约边界：

1. 不假定 WS 始终在线，始终以 health 与 HelloOk 为准。
2. 不假设所有 `/api/*` 都由 Rust 实现，应按通配代理的 501/502 语义降级。
3. 对所有 401、403、429、501、502 分别建模，不要统一当成临时网络错误。
4. 对 `seq` 断档采用重连而不是局部恢复。
5. 对限流和超时应采用指数退避或退避窗口。
6. 对 `SUPPORTED_METHODS` 变化保持前端探测，不固化方法名。
7. 对审批、提权和信任授予这三条高风险写链路，始终校验 token、Origin 与持久化结果。