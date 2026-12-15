# HTTP REST API 端点参考

<cite>
**本文档引用的文件**   
- [gateway/mod.rs](file://core/src/gateway/mod.rs)
- [gateway/protocol.rs](file://core/src/gateway/protocol.rs)
- [gateway/server.rs](file://core/src/gateway/server.rs)
- [gateway/methods.rs](file://core/src/gateway/methods.rs)
- [gateway/approvals.rs](file://core/src/gateway/approvals.rs)
- [gateway/sidecar_proxy.rs](file://core/src/gateway/sidecar_proxy.rs)
- [gateway/rate_limit.rs](file://core/src/gateway/rate_limit.rs)
- [gateway/elevated.rs](file://core/src/gateway/elevated.rs)
- [gateway/phone.rs](file://core/src/gateway/phone.rs)
- [gateway/artifacts.rs](file://core/src/gateway/artifacts.rs)
</cite>

## 目录

1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [端点详细参考](#端点详细参考)
6. [依赖关系分析](#依赖关系分析)
7. [性能与限流](#性能与限流)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 简介

本接口参考描述 Marguerite Rust 统一网关对外暴露的 HTTP REST 面。该网关运行在进程内，默认监听回环地址 `127.0.0.1:18790`，承载三类能力：

- WebSocket JSON-RPC 会话（`/ws`），由协议层定义 `PROTOCOL_VERSION = 3`、心跳 `TICK_INTERVAL_MS = 30000`。
- WebUI 静态资源（`/control/{*path}` 与 `/control/static/{*path}`），包含 HTML 历史回退与 CSP 安全头。
- 有限的 REST 控制面（`/api/*`），用于健康探测、审批裁决、产物下载、更新横幅探针和手机端配对。

除个别已实现的 `/api/*` 路由外，其余未实现路径都会尝试原样转发到 Python 侧车；侧车离线时按契约返回结构化 501 JSON。所有面向浏览器的控制面都启用同源校验、CSP、`X-Frame-Options`、`nosniff` 与 `Referrer-Policy`，且对非本地来源拒绝跨源写操作。

## 项目结构

Gateway 模块以 `core/src/gateway` 为根组织：

- `mod.rs` 是门面，导出服务启动函数、全局常量与子模块索引。
- `server.rs` 承担路由组装、监听绑定、中间件装配与安全头注入。
- `methods.rs` 是 WS JSON-RPC 方法分派中心，并维护「哪些方法可代理到侧车」的白名单。
- `sidecar_proxy.rs` 是通用 `/api/{*path}` 反向代理，负责请求头裁剪、超时分层与离线降级。
- `approvals.rs` 提供审批快照与裁决的 REST 面。
- `rate_limit.rs` 提供全局 + 每 host 令牌桶。
- `elevated.rs`、`phone.rs`、`artifacts.rs` 提供特定 REST 语义。
- `protocol.rs` 定义协议版本、心跳间隔与受支持方法清单。

```mermaid
graph TB
    Client["调用方<br/>浏览器 / Tauri / Android"]
    Gateway["Rust 网关<br/>build_router()"]
    Health["/api/health"]
    Approvals["/api/approvals<br/>approve_resolve"]
    Mode["/api/elevated-mode"]
    Artifacts["/api/v1/artifacts/:id"]
    Update["/api/system/update"]
    Phone["/api/phone/redeem|progress|revoke"]
    Proxy["/api/{*path}<br/>sidecar_proxy::api_proxy"]
    Sidecar["Python 侧车 REST"]
    Control["/control/{*path}"]
    Static["/control/static/{*path}"]

    Client --> Gateway
    Gateway --> Health
    Gateway --> Approvals
    Gateway --> Mode
    Gateway --> Artifacts
    Gateway --> Update
    Gateway --> Phone
    Gateway --> Proxy
    Proxy --> Sidecar
    Gateway --> Control
    Gateway --> Static
```

**图示来源**
- [gateway/server.rs:280-362](file://core/src/gateway/server.rs#L280-L362)
- [gateway/sidecar_proxy.rs:1-60](file://core/src/gateway/sidecar_proxy.rs#L1-L60)

**章节来源**
- [gateway/mod.rs:1-134](file://core/src/gateway/mod.rs#L1-L134)
- [gateway/server.rs:280-362](file://core/src/gateway/server.rs#L280-L362)

## 核心组件

### 基本事实常量

| 名称 | 值 | 声明位置 | 作用范围 |
|---|---|---|---|
| `DEFAULT_PORT` | `18_790` | `gateway/mod.rs` | 网关默认端口；桌面构建配置与 dev 代理同步此单一事实源 |
| `PROTOCOL_VERSION` | `3` | `gateway/protocol.rs` | Hello/握手协议版本，客户端 `minProtocol/maxProtocol` 使用该值 |
| `TICK_INTERVAL_MS` | `30_000` | `gateway/protocol.rs` | tick 心跳间隔毫秒数，`HelloOk.policy.tick_interval_ms` 与此共用 |
| 回环绑定 | `127.0.0.1` | `gateway/server.rs::run()` | 实际监听地址，除非 `decide_bind()` 满足 opt-in 三重条件才允许局域网地址 |

`DEFAULT_PORT` 是编译期常量不变量；文档注释指出修改它需要同步 GUI 窗口 URL、Vite 开发代理以及 `.tmp/` 中的 ad-hoc 探针脚本，任何不一致都会由构建期校验或约定打破。`PROTOCOL_VERSION` 与 `TICK_INTERVAL_MS` 同时服务于握手帧与 WS 事件循环的保活行为；心跳缺失会在连接端触发断链重连逻辑。

`GatewayState` 把 `GatewayState::new()` 中构造的 `Config`、`EventBus`、本地 token、`started_at`、WebUI 目录、限流器与是否启用限流标志集中起来。token 优先从数据目录加载或生成；读取失败时会告警并退回内存 token，重启后需要重新认证。

**章节来源**
- [gateway/mod.rs:120-134](file://core/src/gateway/mod.rs#L120-L134)
- [gateway/protocol.rs:17-27](file://core/src/gateway/protocol.rs#L17-L27)
- [gateway/server.rs:108-165](file://core/src/gateway/server.rs#L108-L165)
- [gateway/server.rs:400-570](file://core/src/gateway/server.rs#L400-L570)

## 架构总览

网关通过 Axum 构建单个 `Router`，注册顺序决定匹配优先级；随后依次挂上三层中间件：

1. **API 限流中间件**：只作用于 `/api/*` REST；超限返回 HTTP 429 及限流错误体。
2. **Control UI 安全响应头中间件**：向控制面写入 CSP、`X-Frame-Options`、`Content-Type: nosniff` 与 `Referrer-Policy`。
3. **遍历守卫中间件**：在路由匹配前检测解码后的 `/control` 路径是否存在 `..` 或反斜杠穿越；命中即返回 404。

`build_router()` 内部先注册 `/ws`、`/api/health`、`/api/approvals*`、`/api/elevated-mode`、`/api/v1/artifacts/{id}`、`/api/system/update`、`/api/phone/*`、`/phone`，再注册通配 `/api/{*path}` 交给 `sidecar_proxy::api_proxy`，最后注册 `/control`、`/control/`、`/control/{*path}`、`/control/static/{*path}` 与兜底 `fallback`。具体端点在 axum 中总是优先于通配。

```mermaid
sequenceDiagram
    participant Browser as "浏览器或本机进程"
    participant Router as "Axum build_router()"
    middleware as "中间件栈"
    Handler as "REST 处理器"
    Proxy as "sidecar_proxy"
    Sidecar as "Python 侧车"

    Browser->>Router: 任意 HTTP 请求
    Router->>middleware: 按注册顺序进入
    middleware-->>Router: 可选 429 / 404 / 响应头
    Router->>Handler: 精确路由优先匹配
    alt 精确端点
        Handler-->>Browser: 直接响应
    else 落 /api/{*path}
        Router->>Proxy: 原样转发
        alt 侧车在线
            Proxy->>Sidecar: 裁剪后的请求
            Sidecar-->>Proxy: 真实状态码与体
            Proxy-->>Browser: 透传
        else 侧车离线
            Proxy-->>Browser: 501 not_implemented JSON
        end
    end
```

**图示来源**
- [gateway/server.rs:280-362](file://core/src/gateway/server.rs#L280-L362)
- [gateway/sidecar_proxy.rs:180-260](file://core/src/gateway/sidecar_proxy.rs#L180-L260)

**章节来源**
- [gateway/server.rs:280-362](file://core/src/gateway/server.rs#L280-L362)
- [gateway/server.rs:1730-1740](file://core/src/gateway/server.rs#L1730-L1740)

## 端点详细参考

### 基本健康探测

| 项目 | 内容 |
|---|---|
| 方法 | `GET` |
| URL | `/api/health` |
| 认证 | 不要求 |
| 成功状态码 | `200` |
| 成功响应体字段 | `status`、`engine`、`version`、`uptime_ms`、`data_dir` |
| 限制 | 不进入 `/api/*` 生产限流门 |

期望响应示例：

```json
{
  "status": "ok",
  "engine": "rust",
  "version": "<构建版本号>",
  "uptime_ms": <启动耗时毫秒>,
  "data_dir": "<数据目录路径>"
}
```

响应说明：

- `status` 固定为 `ok`。
- `engine` 标识当前运行后端，此处为 `rust`。
- `version` 来自构建信息，用于让上层判断是否连接到旧版实例。
- `uptime_ms` 基于 `GatewayState.started_at` 计算。
- `data_dir` 直接报告运行时数据目录，便于诊断多实例、Safe Mode 或 `MARGUERITE_DATA_DIR` 改写后的凭据位置问题。

**章节来源**
- [gateway/server.rs:598-613](file://core/src/gateway/server.rs#L598-L613)

### 审批列表

| 项目 | 内容 |
|---|---|
| 方法 | `GET` |
| URL | `/api/approvals` |
| 认证 | 必需本地网关 token |
| 成功状态码 | `200` |
| 失败状态码 | `401`、`403` |
| 成功响应体字段 | `pending`、`mode`、`allowPatterns`、`denyPatterns`、`sidecarOffline`、`pending_sidecar_offline` |

请求只需携带有效的 `Authorization: Bearer <token>`。

期望成功响应示例：

```json
{
  "pending": [],
  "mode": "prompt",
  "allowPatterns": [],
  "denyPatterns": [],
  "sidecarOffline": false,
  "pending_sidecar_offline": 0
}
```

关键行为：

- 列表由进程内审批注册表快照合并而来；模式与规则从审批策略存储中如实读取，而不是恒等于常量。
- 若 Python 侧车在线，模块会拉取侧车队列并合并 `pending`，并对两端的允许/拒绝规则做去重并集。
- 即使侧车离线，仍会从侧车持久化的 `approval_queue.sqlite` 中读取未裁决计数，使前端能提示「N 条审批待同步」，而不是静默报空队列。
- 无有效 token 返回 `401 UNAUTHORIZED`；跨源写请求不适用该 GET 接口，但同源策略由更上层的 REST 鉴权门保障。

**章节来源**
- [gateway/server.rs:288-301](file://core/src/gateway/server.rs#L288-L301)
- [gateway/approvals.rs:96-180](file://core/src/gateway/approvals.rs#L96-L180)

### 审批裁决

| 项目 | 内容 |
|---|---|
| 方法 | `POST` |
| URL | `/api/approvals/resolve` |
| 认证 | 必需本地网关 token |
| 同源 | 必须通过 `origin_allowed` 检查 |
| 成功状态码 | `200` |
| 参数缺失 | `400` |
| 未知 id | `404` |
| 跨源写 | `403` |
| 成功响应体字段 | `resolved`、`approved`、`remembered` |

请求体 Schema：

```json
{
  "id": "<审批 ID>",
  "approved": true,
  "namespace": "<可选，不参与定位>",
  "choice": "<可选；\"allow_same_type\" 表示记住同类>"
}
```

期望成功响应示例：

```json
{
  "resolved": true,
  "approved": true,
  "remembered": false
}
```

关键行为：

1. 先校验网关 token。
2. 再校验同源 `Origin` / `Host`；失败返回 `403 FORBIDDEN_ORIGIN`。
3. 解析 JSON 后提取 `id`；缺值返回 `400 id is required`。
4. 在进程内审批注册表中查找并决策。
5. 若 `approved` 且 `choice == "allow_same_type"`，批准成功后再把该审批的工具与精确参数落成精确规则。
6. 若本进程没找到 `id`，则原样转发给侧车 `/api/approvals/resolve`；侧车本身保证幂等。
7. 两侧都无法识别的 `id` 返回 `404 approval is missing or does not match`。

```mermaid
flowchart TD
    Start(["POST /api/approvals/resolve"]) --> Token{"有有效网关 token？"}
    Token -- "否" --> Unauthorized["返回 401"]
    Token -- "是" --> Origin{"Origin 合法？"}
    Origin -- "否" --> Forbidden["返回 403"]
    Origin -- "是" --> Parse{"JSON 与 id 有效？"}
    Parse -- "否" --> BadRequest["返回 400"]
    Parse -- "是" --> LocalFind{"本地审批存在？"}
    LocalFind -- "是" --> Decide["执行裁决"]
    Decide --> Remember{"批准且 choice 为 remember？"}
    Remember -- "是" --> RecordRule["记录精确规则"]
    Remember -- "否" --> ReplyLocal["返回 200"]
    RecordRule --> ReplyLocal
    LocalFind -- "否" --> SidecarResolve{"侧车能否处理？"}
    SidecarResolve -- "能" --> Forward["原样转发侧车裁决"]
    SidecarResolve -- "不能" --> NotFound["返回 404"]
```

**图示来源**
- [gateway/approvals.rs:182-320](file://core/src/gateway/approvals.rs#L182-L320)

**章节来源**
- [gateway/server.rs:288-301](file://core/src/gateway/server.rs#L288-L301)
- [gateway/approvals.rs:182-320](file://core/src/gateway/approvals.rs#L182-L320)

### 会话级提权模式

| 项目 | 内容 |
|---|---|
| 方法 | `POST` |
| URL | `/api/elevated-mode` |
| 认证 | 必需本地网关 token |
| 同源 | 必须通过 `origin_allowed` 检查 |
| 成功状态码 | `200` |
| 参数无效 | `400` |
| 跨源写 | `403` |
| 持久化失败 | `500` |
| 成功响应体字段 | `sessionKey`、`mode` |

请求体 Schema：

```json
{
  "sessionKey": "<会话键>",
  "mode": "<off \| on \| bypass \| full>"
}
```

期望成功响应示例：

```json
{
  "sessionKey": "<会话键>",
  "mode": "bypass"
}
```

关键行为：

- `mode` 经过 `parse_mode()` 校验；非法值返回 `400`，消息来自解析器。
- `sessionKey` 兼容 `sessionKey` 与 `session_key` 两种键名。
- 这是可关闭人工审批的写接口，因此拒绝未经认证的跨源请求，与审批裁决同口径。
- 提权台账落盘失败必须向上汇报；完整系统错误文本只进服务端日志，避免泄露路径细节。

**章节来源**
- [gateway/server.rs:302-313](file://core/src/gateway/server.rs#L302-L313)
- [gateway/elevated.rs:20-106](file://core/src/gateway/elevated.rs#L20-L106)

### 产物字节下载

| 项目 | 内容 |
|---|---|
| 方法 | `GET` |
| URL | `/api/v1/artifacts/{id}` |
| 认证 | 由产物访问策略决定 |
| 成功状态码 | `200` 或底层存储返回的状态 |
| 缺失产物 | `404` |
| 无法下载 | `403` 或对应下游状态 |
| 成功响应体 | 原始字节 |

URL 参数：

| 参数 | 含义 |
|---|---|
| `id` | 产物 ID |

典型场景：控制台下载按钮对「有 id 但没有 `download_url`」的产物拼接此路径；附件上传与预览租约走侧车 REST 代理，不会落到这里。

产物实现的主要分支包括：

- 解析产物元数据。
- 按当前上下文决定是否允许下载。
- 尝试从 Rust 内部存储取得内容。
- 若是外部引用，则根据权限选择直接返回、403 放行还是继续回退。
- 找不到产物时返回 404。
- 找到时设置合适的 `Content-Type` 并返回原始字节。

**章节来源**
- [gateway/server.rs:314-321](file://core/src/gateway/server.rs#L314-L321)
- [gateway/artifacts.rs:291-385](file://core/src/gateway/artifacts.rs#L291-L385)

### 更新横幅探测

| 项目 | 内容 |
|---|---|
| 方法 | `GET` |
| URL | `/api/system/update` |
| 认证 | 必需本地网关 token |
| 成功状态码 | `200`、`502`、`401` |
| 成功响应体字段 | `current`、`latest`、`available`、`url`、`checkedAt` |

成功时的期望响应示例：

```json
{
  "current": "<构建版本号>",
  "latest": null,
  "available": false,
  "url": null,
  "checkedAt": null
}
```

关键行为：

- 此路由独立于通配代理，自带 token 校验，防止本机任意进程无凭据触发侧车更新检查。
- 侧车在线时先尝试转发电流式 GET；仅 404 或 501 被视为「该部署无更新通道」。
- 其他非 2xx 响应视为传输失败，返回 502 及 `update_check_unavailable`，前端据此保留已有更新提示。
- 侧车完全未注册，或以 404 / 501 明确拒绝能力，则返回稳定的 `available: false` 结果，避免每次页面加载产生一条 501。

**章节来源**
- [gateway/server.rs:615-690](file://core/src/gateway/server.rs#L615-L690)
- [gateway/server.rs:710-760](file://core/src/gateway/server.rs#L710-L760)

### 手机端配对端点

三端点全部使用 `Authorization: Bearer <凭据>`，凭据类型不是主网关 token，而是由桌面端签发的配对码或设备令牌。模块使用进程内互斥锁保护「读 → 改 → 写」台账，防止并发破坏一次性配对与不可逆撤销。

#### redeem

| 项目 | 内容 |
|---|---|
| 方法 | `POST` |
| URL | `/api/phone/redeem` |
| 凭据 | `Authorization: Bearer <配对码>` |
| 成功状态码 | `200` |
| 配对码无效/过期/时钟异常 | `401` |
| 配对码已被使用 | `409` |
| 设备名额已满 | `403` |
| 台账落盘失败 | `500` |
| 成功响应体字段 | `token`、`device_id`、`label`、`scopes` |

请求体可选，可从 `label`、`device_name` 或 `deviceName` 中取设备标签；没有标签则采用签发时的默认语义。

期望成功响应示例：

```json
{
  "token": "<设备令牌>",
  "device_id": "<设备 ID>",
  "label": "<设备标签>",
  "scopes": ["scope_1", "scope_2"]
}
```

失败时的常见响应示例：

```json
{
  "error": "pairing_denied",
  "code": "Unknown",
  "message": "<拒绝原因>"
}
```

#### progress

| 项目 | 内容 |
|---|---|
| 方法 | `POST` |
| URL | `/api/phone/progress` |
| 凭据 | `Authorization: Bearer <设备令牌>` |
| 成功状态码 | `200`、`401`、`403` |
| 成功响应体字段 | `progress`、`device_id`、`label` |

期望成功响应示例：

```json
{
  "progress": {
    "state": "已完成",
    "step": 2,
    "total": 3,
    "percent": 67,
    "phase": "executing",
    "detail": "<可选详情>",
    "session": "<可选会话键>",
    "updatedAtMs": <时间戳>
  },
  "device_id": "<设备 ID>",
  "label": "<设备标签>"
}
```

如果桌面侧还没有产出事件，`progress` 可为 `null`。

#### revoke

| 项目 | 内容 |
|---|---|
| 方法 | `POST` |
| URL | `/api/phone/revoke` |
| 凭据 | `Authorization: Bearer <设备令牌>` |
| 成功状态码 | `200`、`401` |
| 成功响应体字段 | `revoked` |

期望成功响应示例：

```json
{
  "revoked": true
}
```

关键约束：

- 三次调用的凭据都不走通用的 token 提取入口，只接受显式 `Bearer` 前缀，避免配对码或设备令牌被写进通用日志路径。
- `redeem` 返回的设备令牌供后续 `progress` 与 `revoke` 复用。
- `revoke` 是幂等终态语义：同一令牌二次撤销仍返回成功；未知令牌返回 401。
- 账户访问拒绝映射为 `401` 或 `403` 取决于失败原因是「令牌失效」还是「缺少作用域」。
- 配对码耗尽、设备配额满与令牌已作废使用不同的 HTTP 语义，以便 Android 端区分「换码」与「清令牌」。

```mermaid
flowchart LR
    Code["配对码"] --> Redeem["redeem"]
    Redeem --> DeviceToken["设备令牌"]
    DeviceToken --> Progress["progress"]
    DeviceToken --> Revoke["revoke"]
    Redeem --> Ledger["节点台账"]
    Progress --> Ledger
    Revoke --> Ledger
```

**图示来源**
- [gateway/phone.rs:218-368](file://core/src/gateway/phone.rs#L218-L368)

**章节来源**
- [gateway/server.rs:322-334](file://core/src/gateway/server.rs#L322-L334)
- [gateway/phone.rs:218-368](file://core/src/gateway/phone.rs#L218-L368)

### 未实现 REST 端点的代理行为

对未在 `build_router()` 中显式注册的 `/api/{*path}`，网关交由 `sidecar_proxy::api_proxy` 处理。其契约如下：

1. **同源校验**：与审批面共用 `origin_allowed`，阻止浏览器跨源 CSRF 与 DNS rebinding；没有 `Origin` 的本机客户端放行。
2. **认证校验**：除能力令牌预览之外的请求都必须通过网关 token 校验。
3. **侧车可达性**：
   - 侧车未注册：返回 501。
   - 侧车注册但请求失败：返回 502，错误码为 `sidecar_unreachable`。
4. **请求头裁剪**：不转发 `host`、`origin`、`referer`、`authorization`、`content-length`、`connection`、`keep-alive`、`proxy-*`、`te`、`trailer`、`transfer-encoding`、`upgrade`、`expect`。
5. **响应头裁剪**：逐跳响应头被移除，其余如 `content-type`、`content-disposition`、`x-*` 原样透传。
6. **能力令牌预览豁免**：形如 `/api/v1/artifact-preview/<32 字符 capability token>/…` 的只读 URL 不做网关 token 校验，由侧车用 URL 内的一次性令牌鉴权。
7. **流式超时分层**：普通 JSON 请求超时 30 秒；涉及文件传输或诊断包的路径与二进制请求体升级为 5 分钟超时。
8. **状态码契约**：侧车 404 或 501 表示没有该能力，上游保持该状态而非伪装成成功。

未实现的具体 JSON 形态为：

```json
{
  "ok": false,
  "error": "not_implemented",
  "message": "该 REST 端点未实现；Marguerite 的业务方法走 /ws 上的 JSON-RPC。",
  "transport": "/ws"
}
```

需要注意，侧车真正离线时由 `api_proxy` 的 `None` 分支返回这一结构；当侧车存在却不可用时，会返回 502 与 `sidecar_unreachable`，两者不应混用。

**章节来源**
- [gateway/sidecar_proxy.rs:1-180](file://core/src/gateway/sidecar_proxy.rs#L1-L180)
- [gateway/sidecar_proxy.rs:180-260](file://core/src/gateway/sidecar_proxy.rs#L180-L260)
- [gateway/server.rs:710-760](file://core/src/gateway/server.rs#L710-L760)

### 安全相关影响

| 机制 | 影响范围 | 典型效果 |
|---|---|---|
| 回环绑定 | `gateway/server.rs::run()` | 默认仅绑定 `127.0.0.1`，除非 LAN opt-in 三元组同时成立 |
| 静态资源遍历守卫 | `/control` 前缀 | 解码后含 `..` 或反斜杠穿越的请求返回 404，且发生在路由匹配之前 |
| Control UI CSP | `/control` 与静态资源 | 写入内置 CSP，禁止控制页被 iframe 随意嵌入，并使用 `nosniff` |
| REST 鉴权 | `/api/approvals*`、`/api/elevated-mode`、`/api/system/update`、侧车代理 | 缺少有效网关 token 返回 `401 UNAUTHORIZED` |
| 同源写保护 | `/api/approvals/resolve`、`/api/elevated-mode`、侧车代理 | 浏览器跨源写请求返回 `403 FORBIDDEN_ORIGIN` |
| WS Origin 白名单 | `/ws` | 不在白名单的 Origin 在升级前直接 403 |
| 生产限流 | `/api/*` REST | 超限时返回 429 与 `RATE_LIMITED` 错误体 |
| 审计 | WS 拒绝、安全判定 | 拒绝次数归并落盘，避免噪声淹没真实事件 |

`api_health` 与 WebSocket 不在生产限流范围内；静态资源同样不受 `/api/*` 限流中间件约束，但其自身仍有遍历守卫与文件存在性校验。

**章节来源**
- [gateway/server.rs:347-362](file://core/src/gateway/server.rs#L347-L362)
- [gateway/server.rs:1730-1740](file://core/src/gateway/server.rs#L1730-L1740)
- [gateway/server.rs:2170-2255](file://core/src/gateway/server.rs#L2170-L2255)
- [gateway/server.rs:2259-2280](file://core/src/gateway/server.rs#L2259-L2280)

## 依赖关系分析

### 端点与服务模块关系

```mermaid
classDiagram
    class GatewayState {
        +config
        +bus
        +token
        +started_at
        +webui_dir
        +rate_limiter
        +rate_limit_enabled
    }

    class Router {
        +route(path, handler)
        +layer(middleware)
    }

    class Server {
        +build_router(state)
        +run(state, port)
        +api_health()
        +api_system_update()
        +api_unimplemented()
    }

    class SidecarProxy {
        +api_proxy()
        +forward_request_header()
        +forward_response_header()
        +proxy_timeout_tier()
    }

    class Approvals {
        +approvals_list()
        +approvals_resolve()
        +sidecar_client()
    }

    class Elevated {
        +elevated_mode()
    }

    class Phone {
        +redeem()
        +progress()
        +revoke()
    }

    class Artifacts {
        +artifact_download()
    }

    Router --> Server : "build_router()"
    Server --> GatewayState : "持有"
    Server --> SidecarProxy : "通配 /api/*"
    Server --> Approvals : "路由级联"
    Server --> Elevated : "路由级联"
    Server --> Phone : "路由级联"
    Server --> Artifacts : "路由级联"
    SidecarProxy --> GatewayState : "base_url 与 token"
    Approvals --> GatewayState : "合并侧车快照"
```

**图示来源**
- [gateway/server.rs:280-362](file://core/src/gateway/server.rs#L280-L362)
- [gateway/server.rs:108-165](file://core/src/gateway/server.rs#L108-L165)
- [gateway/sidecar_proxy.rs:180-260](file://core/src/gateway/sidecar_proxy.rs#L180-L260)

### RPC 方法与侧车转发边界

`gateway/methods.rs` 维护两条关键清单：

1. `PY_ENGINE_PREFIXES`：命中这些前缀的方法会被路由到 Python 侧车。
2. `RUST_OWNED_METHODS`：明确禁止代理到侧车的方法，保证读写链路同源。

`is_python_method()` 优先检查 `RUST_OWNED_METHODS`，再进行前缀匹配。这避免了例如 `artifacts.list` 因命中 `artifacts.` 前缀而被发给侧车，导致磁盘登记在 Rust 而查询读到侧车空列表的「双真相」问题。`channels.`、`router.`、`onboarding.`、`approvals.`、`exec.approval.*`、`exec.approvals.*`、`plugin.approval.*`、`sessions.*`、`models.*` 等都在转发前缀中；而 `chat.retry`、`chat.clarify*`、`review.diff` 等通过独占表强制回到 Rust。

```mermaid
flowchart TD
    Method["WS JSON-RPC method"] --> Owned{"在 RUST_OWNED_METHODS？"}
    Owned -- "是" --> RustDirect["Rust 直跑"]
    Owned -- "否" --> Prefix{"命中 PY_ENGINE_PREFIXES？"}
    Prefix -- "是" --> SidecarRPC["转发到 Python 侧车"]
    Prefix -- "否" --> NotImplemented["返回 NOT_IMPLEMENTED"]
```

**图示来源**
- [gateway/methods.rs:115-200](file://core/src/gateway/methods.rs#L115-L200)

**章节来源**
- [gateway/methods.rs:115-200](file://core/src/gateway/methods.rs#L115-L200)
- [gateway/methods.rs:900-960](file://core/src/gateway/methods.rs#L900-L960)

## 性能与限流

### 限流模型

`gateway/rate_limit.rs` 实现两级令牌桶：

| 层级 | 配置 | 行为 |
|---|---|---|
| 全局 | `global_config` | 按全局容量和每秒补充速率发放令牌 |
| 每 host | `hosts` 哈希表 | 每个主机名各自一个令牌桶，按相同容量/补充速率运行 |

关键行为：

- `BucketConfig` 强制容量为正数、补充速率为非负有限数。
- `RateLimiter::check()` 先预检两个桶，仅在二者都通过后才各扣除一个令牌，避免竞态下的超额。
- 超限返回 `RateLimitError`，错误码为 `RATE_LIMITED`，并通过 `retry_after_ms()` 告知大约还需要等待多久。
- `retry_after_ms()` 在补充速率为零时返回最大整数值，防止除零。
- `TokenBucket` 支持按指定时间戳消费，方便测试覆盖不同补满节奏。
- 生产中间件只在 `state.rate_limit_enabled == true` 且路径属于 `/api/*` 时才拦截。

### 应用位置

| 中间件 | 应用目标 | 超限效果 |
|---|---|---|
| `api_rate_limit_layer` | `/api/*` REST | HTTP 429 + `RATE_LIMITED` 错误体 |
| `control_traversal_guard_layer` | `/control` | 早于路由匹配的 404 |
| `control_ui_security_headers_layer` | `/control` 与静态资源 | 附加 CSP 与同源安全头 |
| 批审代理 | 通配 `/api/{*path}` | 离线回 501，超时或不可达回 502 |

测试覆盖了 `/api/config`、`/api/v1/files/upload`、`/api/approvals` 应受限，而 `/api/health`、`/ws`、`/control/`、`/control/static/*.js` 不受限。WS 使用独立的 `TokenBucket`，由单独的容量与每秒补充率常量驱动，不在 REST 限流门以内。

**章节来源**
- [gateway/rate_limit.rs:1-130](file://core/src/gateway/rate_limit.rs#L1-L130)
- [gateway/rate_limit.rs:130-210](file://core/src/gateway/rate_limit.rs#L130-L210)
- [gateway/server.rs:347-362](file://core/src/gateway/server.rs#L347-L362)
- [gateway/server.rs:2259-2280](file://core/src/gateway/server.rs#L2259-L2280)
- [gateway/server.rs:4538-4555](file://core/src/gateway/server.rs#L4538-L4555)

## 故障排查指南

### 端口占用

现象：网关启动时 `TcpListener::bind((bind_host, port))` 失败。

诊断步骤：

1. 确认 `DEFAULT_PORT = 18_790`，以及 CLI 传入的 `--port` 是否与预期一致。
2. 使用 `GET http://127.0.0.1:18790/api/health` 验证是否已有同名网关实例存活。
3. 若已有实例存活，健康响应中的 `uptime_ms` 与 `data_dir` 有助于确认是否为旧进程残留。
4. 启动阶段会调用 `auth::sweep_stale_instance_pointers()` 清理陈旧实例指针；若上次被强杀，可能留下指向已死进程的指针，清理后重新启动即可。
5. 如果希望复用现有网关，上层宿主需要根据 `engine` 与 `version` 决定复用还是拒绝新进程，不能仅凭端口是否被占用下结论。

**章节来源**
- [gateway/mod.rs:120-134](file://core/src/gateway/mod.rs#L120-L134)
- [gateway/server.rs:570-598](file://core/src/gateway/server.rs#L570-L598)

### 权限不足

`UNAUTHORIZED` 与 `FORBIDDEN_ORIGIN` 是最常见的两类拒绝：

| 情形 | 特征 | 处理方式 |
|---|---|---|
| 缺少网关 token | REST 请求没有 `Authorization: Bearer` | 检查本地 token 是否存在，并确认读取 `~/.marguerite/gateway-token` 或实例指针是否正确 |
| 主 token 误用于手机配对 | `GET /phone` 或 `/api/phone/*` | 这三条必须使用配对码或设备令牌，不使用主网关 token |
| 浏览器跨源写 | `Origin` 不属于白名单 | 浏览器同源调用正常；curl 等无 Origin 的调用走 token 兜底 |
| 产品更新探测未加 token | `GET /api/system/update` | 需随请求带上本地网关 token，否则直接 401 |
| 审批或提权被拒绝 | 写入类端点无 token 或跨源 | 审批裁决必须带 token；提权模式开关与审批裁决采用相同鉴权口径 |

WebSocket 额外受 Origin 白名单保护：不在白名单的请求会在协议升级前返回 403，并在同一拒绝窗口内进行审计归并。

**章节来源**
- [gateway/sidecar_proxy.rs:180-260](file://core/src/gateway/sidecar_proxy.rs#L180-L260)
- [gateway/approvals.rs:96-118](file://core/src/gateway/approvals.rs#L96-L118)
- [gateway/elevated.rs:40-80](file://core/src/gateway/elevated.rs#L40-L80)
- [gateway/server.rs:760-820](file://core/src/gateway/server.rs#L760-L820)

### 会话不存在

`/api/approvals/resolve` 对不在本地注册表也不在侧车的 `id` 返回 `404 approval is missing or does not match`。常见原因包括：

1. 审批卡片已被其它用户、刷新或重试提前裁决。
2. `id` 来自不同会话或已过期快照。
3. Rust 与侧车各有独立队列，转发后侧车也认为已裁决。
4. 审批属于侧车生命周期内的渠道或自动化流程，但此时侧车已退出。

诊断建议：

- 先调用 `GET /api/approvals` 查看真实 `pending` 列表。
- 若返回 `sidecarOffline` 为真，说明部分队列在另一进程；`pending_sidecar_offline` 会给出尚未同步的数量。
- 若 `pending` 为空但业务提示仍有任务，检查上游异步执行器是否已将挂起项标记为完成。
- 对于产品更新探测，注意 502 不代表「没有新版本」，代表更新通道本身未能完成检查。

**章节来源**
- [gateway/approvals.rs:240-320](file://core/src/gateway/approvals.rs#L240-L320)
- [gateway/server.rs:615-690](file://core/src/gateway/server.rs#L615-L690)

### 侧车离线或请求超时

| 症状 | 可能原因 | 判定方式 |
|---|---|---|
| 通配 `/api/*` 全部返回 501 `not_implemented` | Python 侧车未注册或探测失败 | 健康探测仍然返回 `200 ok`，仅 REST 能力退化 |
| 随机 POST 返回 502 `sidecar_unreachable` | 侧车注册了但网络、代理或响应超时 | 通常发生在安装系统代理的机器上 |
| 浏览器控制台出现大量 501 | 某 REST 端点只走侧车、没有被 Rust 实现 | 检查是否遗漏 `/api/{*path}` 路由，或使用通配代理 |
| 大附件上传超时 | 普通 JSON 超时档位过短 | 通配代理对 `/api/v1/files/*`、`/api/v1/artifacts*`、`/api/v1/attachments*`、`/api/v1/diagnostics/bundle` 使用 5 分钟超时档位 |
| 点击审批无反应 | Rust 网关对 `/api/approvals*` 已返回 501 | 确认 `approvals_list` 与 `approvals_resolve` 已注册为 Rust 路由 |

代理还会关闭系统代理对回环请求的干扰：`approvals` 模块中的侧车 HTTP 客户端显式调用 `no_proxy()`，否则 Windows 上的系统代理可能返回 502，症状与侧车离线难以区分。

**章节来源**
- [gateway/sidecar_proxy.rs:1-180](file://core/src/gateway/sidecar_proxy.rs#L1-L180)
- [gateway/approvals.rs:345-380](file://core/src/gateway/approvals.rs#L345-L380)

## 结论

Gateway 的 HTTP REST 面规模有限，但每条端点都有明确的归属与副作用约束：

- `/api/health` 是最安全的健康入口，可用于端口复用、版本检查与数据目录定位。
- `/api/approvals` 与 `/api/approvals/resolve` 是审批卡片的 REST 真实通路，不再退化为 501。
- `/api/elevated-mode` 是关闭人工审批的高风险写接口，严格遵循 token 与同源策略。
- `/api/v1/artifacts/{id}` 提供产物字节下载，适用于控制台下载按钮。
- `/api/system/update` 为更新横幅提供稳定探测，避免每次导航产生 501。
- `/api/phone/{redeem|progress|revoke}` 是 Android 到桌面的专用通道，使用配对码与设备令牌，不与主网关 token 互通。
- 其它 `/api/*` 由 `sidecar_proxy` 按契约转发或返回结构化 501/502。
- 限流、CSP、`X-Frame-Options`、`nosniff`、`Referrer-Policy` 与路径穿越守卫共同构成网关表层防线。

在设计新 REST 端点时应遵循既有三条纪律：**写接口必须验证网关 token 与同源**；**跨进程或跨引擎的读写链路必须同源，不能通过 `py_engine_prefixes` 把 Rust 数据写成另一个侧车库**；**REST 只适合少数字节、状态与裁决型通道，长期活跃的对话与事件仍应通过 `/ws` 上的 JSON-RPC**。