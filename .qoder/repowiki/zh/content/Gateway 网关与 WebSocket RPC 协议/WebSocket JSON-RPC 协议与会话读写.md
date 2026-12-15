# WebSocket JSON-RPC 协议与会话读写

<cite>
**本文档引用的文件**
- [protocol.rs](file://core/src/gateway/protocol.rs)
- [methods.rs](file://core/src/gateway/methods.rs)
- [server.rs](file://core/src/gateway/server.rs)
- [envelope.rs](file://core/src/events/envelope.rs)
- [stream_loop.rs](file://core/src/agent/stream_loop.rs)
- [sessions.rs](file://core/src/gateway/sessions.rs)
- [session_changes.rs](file://core/src/gateway/session_changes.rs)
- [checkpoint_rpc.rs](file://core/src/gateway/checkpoint_rpc.rs)
- [assistant.rs](file://core/src/gateway/assistant.rs)
- [code-wiki/04-gateway-rpc.md](file://code-wiki/04-gateway-rpc.md)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构与协议位置](#项目结构与协议位置)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 简介
本文件为 Marguerite Gateway 的 WebSocket JSON-RPC 协议与会话读写 API 的参考文档。内容覆盖：WS 握手三步（`connect.challenge` → `connect` → `HelloOk`）、消息类型与字段（`req`/`res`/`event`/`ping`/`pong`，含 `seq`、`method`、`params`、`error`、`id`）、`SUPPORTED_METHODS` 分类与命名约定、`SUPPORTED_EVENTS` 事件族、会话与读写方法族（`sessions.load/search/changes`、`chat`、`checkpoint_rpc`、`queue_rpc`、`session_refs/*`）、流式输出机制（`StreamAggregator` 推送序列与正文增量合并），以及抓包与 `seq` 不连续重连策略等调试建议。

## 项目结构与协议位置
Gateway 相关代码集中在 Rust 模块中：
- 协议层（JSON-RPC 帧、握手、错误体、常量清单）位于 `core/src/gateway/protocol.rs`
- 方法路由分派与 Python 侧车前缀判定位于 `core/src/gateway/methods.rs`
- WS HTTP 入口与握手流程位于 `core/src/gateway/server.rs`
- 事件枚举与信封映射位于 `core/src/events/envelope.rs`
- 流式聚合器位于 `core/src/agent/stream_loop.rs`
- 会话方法族位于 `core/src/gateway/sessions.rs` 及变化追踪 `core/src/gateway/session_changes.rs`
- 检查点 / 队列 RPC 位于 `core/src/gateway/checkpoint_rpc.rs`、`core/src/gateway/assistant.rs`

```mermaid
graph TB
    subgraph "客户端"
        UI["WebUI<br/>websocket 客户端"]
    end
    subgraph "Rust Gateway"
        WS["WS 处理<br/>server.rs"]
        PROTO["协议层<br/>protocol.rs"]
        DISPATCH["方法路由<br/>methods.rs"]
        SSEV["事件枚举<br/>envelope.rs"]
        STREAM["流式聚合<br/>stream_loop.rs"]
        SESS["会话方法<br/>sessions.rs"]
        CHKP["检查点 RPC<br/>checkpoint_rpc.rs"]
    end
    subgraph "Python 侧车"
        PY["pyengine gateway client"]
    end

    UI --> WS
    WS --> PROTO
    WS --> DISPATCH
    DISPATCH --> SESS
    DISPATCH --> CHKP
    DISPATCH --> PY
    SESS --> SSEV
    STREAM --> SSEV
    PROTO --> SESSV["SUPPORTED_EVENTS"]
```

**图表来源**
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)
- [protocol.rs:1-30](file://core/src/gateway/protocol.rs#L1-L30)
- [methods.rs:1-60](file://core/src/gateway/methods.rs#L1-L60)

**章节来源**
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)
- [protocol.rs:1-30](file://core/src/gateway/protocol.rs#L1-L30)

## 核心组件
- **协议常量与清单**：`PROTOCOL_VERSION`、`TICK_INTERVAL_MS`、`SUPPORTED_METHODS`、`SUPPORTED_EVENTS`
- **握手与保活**：`challenge_frame`、`hello_frame`、`tick_frame`、`pong_frame`
- **请求解析**：`InboundFrame`、`parse_inbound`、`parse_connect_params`
- **响应构造**：`ok_frame`、`err_frame`
- **错误体**：`RpcError`（`unauthorized`、`not_implemented`、`timeout`、`aborted`、`cancelled`）
- **方法路由**：Rust 优先 + `PY_ENGINE_PREFIXES` 前缀代理 + `RUST_OWNED_METHODS` 白名单
- **事件广播**：`EventType` 枚举、`event_frame` 推送到 WS

**章节来源**
- [protocol.rs:1-100](file://core/src/gateway/protocol.rs#L1-L100)
- [protocol.rs:900-1020](file://core/src/gateway/protocol.rs#L900-L1020)
- [methods.rs:1-180](file://core/src/gateway/methods.rs#L1-L180)
- [envelope.rs:42-122](file://core/src/events/envelope.rs#L42-L122)

## 架构总览
Gateway 在回环地址上同时提供 `/ws`（WebSocket JSON-RPC）与 REST 健康探测接口；WS 建立后进入三步握手，随后走常规 `req`→`res` 与事件广播通路；`seq` 递增由服务端维护，客户端在断档时触发重连；方法调用在 Rust 内实现或通过 `PY_ENGINE_PREFIXES` 转发至 Python 侧车，失败返回结构化 `RpcError`。

```mermaid
sequenceDiagram
    participant C as "客户端"
    participant W as "server.rs WS"
    participant P as "protocol.rs"
    participant D as "methods.rs 分发"
    participant S as "sessions.rs / checkpoint_rpc.rs"
    participant PY as "Python 侧车"

    C->>W: "HTTP GET /ws (带 Origin)"
    W-->>C: "event: connect.challenge(nonce)"
    C->>W: "req: connect(minProtocol, maxProtocol, auth.token)"
    W->>P: "parse_connect_params / hello_frame"
    P-->>C: "res HelloOk(protocol, features.methods/events, policy.tick_interval_ms)"
    Note over C,P: "握手完成，client 开始按 seq=1 顺序收 event/tick/ping/pong"

    C->>W: "req: sessions.messages.snapshot(params)"
    W->>D: "dispatch(method)"
    alt "Rust 原生或 RUST_OWNED"
        D->>S: "执行会话/检查点逻辑"
        S-->>W: "payload / ok=false 业务错误"
        W-->>C: "res ok=true|false + payload/error"
    else "命中 PY_ENGINE_PREFIXES"
        D->>PY: "转发到 pyengine"
        PY-->>D: "结果 / NOT_IMPLEMENTED"
        D-->>W: "结果或 RpcError::not_implemented"
        W-->>C: "res error={code,message}"
    end
```

**图表来源**
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)
- [protocol.rs:1000-1180](file://core/src/gateway/protocol.rs#L1000-L1180)
- [methods.rs:120-180](file://core/src/gateway/methods.rs#L120-L180)

## 详细组件分析

### 1) WebSocket 连接建立与握手
WS 端点 `/ws` 由 axum 注册于 `/ws`；握手阶段服务端先发 `connect.challenge` 事件（无 `seq`），携带随机 `nonce`；客户端以 `type=req`、`method="connect"`、`params={ minProtocol, maxProtocol, auth:{ token }, guestSessionKey }` 应答；服务端校验协议边界与 token，通过后返回 `HelloOk` 类型的 `res`，内含 `protocol`、`policy.tick_interval_ms`、`auth.principal.isOwner=local`、`features.methods`、`features.events`。未通过时返回 `UNAUTHORIZED` 错误并附带不可重试的语义。

**关键契约**
- `minProtocol` 默认 1，`maxProtocol` 默认当前版本；非法值（非整数、溢出、负数）直接拒绝
- 本地回环 owner 的 `principal.kind="local"`、`isOwner=true`
- `policy.max_frame_bytes = 16MB`
- `events` 包含 tick、`sessions.changed`、`artifact.updated`、`desktop.action_done`、通配 `session.event.*`

**章节来源**
- [protocol.rs:1-30](file://core/src/gateway/protocol.rs#L1-L30)
- [protocol.rs:1000-1080](file://core/src/gateway/protocol.rs#L1000-L1080)
- [protocol.rs:1080-1180](file://core/src/gateway/protocol.rs#L1080-L1180)
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)

#### 端到端握手消息样例
正常分支：
- 入站：`{"type":"event","event":"connect.challenge","nonce":"..."}`
- 入站：`{"type":"req","id":"1","method":"connect","params":{"minProtocol":3,"maxProtocol":3,"auth":{"token":"t1"}}}`
- 出站：`{"type":"res","id":"1","ok":true,"protocol":3,"policy":{"tick_interval_ms":30000,"max_frame_bytes":16777216},"auth":{"principal":{"isOwner":true,"kind":"local"}},"features":{"methods":[...],"events":["tick","sessions.changed",...]}}`

错误分支（令牌缺失/过期）：
- 出站：`{"type":"res","id":"1","ok":false,"error":{"code":"UNAUTHORIZED","message":"本地网关 token 校验失败…","retryable":false,"retry_after_ms":30000}}`

**章节来源**
- [protocol.rs:1040-1080](file://core/src/gateway/protocol.rs#L1040-L1080)
- [protocol.rs:900-970](file://core/src/gateway/protocol.rs#L900-L970)

### 2) 消息类型与字段
三类主通道：
- `req`：客户端请求，字段 `type="req"`、`id`、`method`、`params`（可选）
- `res`：服务端响应，`type="res"`、`id`、`ok`；`ok=true` 时携带 `payload`，`ok=false` 时携带 `error={code,message}`；若内层 `payload.ok==false`，外层也会被提升为失败并保留原始 `payload`
- `event`：服务器主动推送，`type="event"`、`event`、`payload`、`meta`、`seq`（从 1 递增）

保活与心跳：
- `tick` 事件（每 `TICK_INTERVAL_MS` = 30000ms），字段 `{ts}`，仍带 `seq`
- `ping` / `pong`：`{"type":"ping"}` 入站，出站 `{"type":"pong"}`

`seq` 连续性：客户端对收到的每个 `event` 校验 `seq == prev + 1`；一旦断档则视为连接失效，重新发起握手并重连。

**章节来源**
- [protocol.rs:1180-1390](file://core/src/gateway/protocol.rs#L1180-L1390)
- [protocol.rs:1080-1180](file://core/src/gateway/protocol.rs#L1080-L1180)

#### 端到端消息样例（成功与失败）
- 请求/成功：入 `{"type":"req","id":"2","method":"health","params":{}}`，出 `{"type":"res","id":"2","ok":true,"payload":{"ok":true,"status":"healthy"}}`
- 请求/业务失败：入同上但内层 `payload.ok=false`，出外层 `ok=false`，携带 `error.code`、`error.message` 与原始 `payload`（含如 `skipped` 等业务字段）
- 请求/未实现：出 `{"type":"res","id":"3","ok":false,"error":{"code":"NOT_IMPLEMENTED","message":"方法 `xxx` 尚未在 Rust 网关实现…"}}`

**章节来源**
- [protocol.rs:1100-1180](file://core/src/gateway/protocol.rs#L1100-L1180)

### 3) SUPPORTED_METHODS 599 条方法与命名约定
`SUPPORTED_METHODS` 按功能域分组声明，注释标明领域前缀与数据源归属：
- **状态/只读**：`health`、`status`、`system.status`、`doctor.status`、`ops.*`
- **会话**：`sessions.create/delete/export/import/get/list`、`sessions.fileChanges`、`sessions.insights`、`sessions.timeline`、`sessions.timeline.revert`、`sessions.get`、`sessions.messages.subscribe/snapshot/hydrate`
- **聊天**：`chat.send`、`chat.history`、`chat.retry`、`chat.abort`
- **工具**：`tools.catalog`、`tools.patch.get/set`、`tools.ledger.list/resolve`
- **治理/编队**：`governance.events`、`blueprint.*`、`review.*`、`guard.permission_matrix.status`、`guard.approval.policy`
- **能力/路由**：`capability.router.report/usage`、`router.decision`、`router.selflearning.status`
- **计划/编排**：`plans.*`、`goal.*`、`line.*`
- **技能/记忆/KB**：`skills.*`、`memory.*`、`kb.*`、`codeintel.*`
- **沙箱/工作区**：`sandbox.*`、`workspace.*`、`workspaces.*`
- **模型/本地模型**：`models.*`、`models.local.*`、`models.profiles.*`、`model.deepseek.*`、`model.tokenizer.status`
- **桌面自动化**：`desktop.*`
- **浏览器**：`browser.*`
- **产物/附件**：`artifacts.*`、`artifact.acceptance.*`、`media.edit.*`
- **MCP/插件/专家团/团队**：`mcp.*`、`agents.*`、`experts.*`、`team.*`
- **其他**：`onboarding.*`、`registry.*`、`selfevolve.*`、`harness.*`、`taskBall.*`、`rules.*`、`context.*`、`budget.energy.report`、`collab.ssh.*`

前缀命名规则：
- session/chat/tool/capability/governance 等语义前缀用于可读性与测试归类；内部还定义了 Python 侧车代理前缀（`channels.`、`router.`、`search.`、`artifacts.`、`plugins.approval.` 等）与 `RUST_OWNED_METHODS` 列表以避免误代理导致读写不同源。

**章节来源**
- [protocol.rs:30-858](file://core/src/gateway/protocol.rs#L30-L858)
- [methods.rs:120-180](file://core/src/gateway/methods.rs#L120-L180)

### 4) SUPPORTED_EVENTS 事件族用途
`SUPPORTED_EVENTS` 声明客户端可订阅的事件名：`tick`、`sessions.changed`、`artifact.updated`、`desktop.action_done`，以及通配符 `session.event.*`（允许 `session.event.<domain>` 系列）。`EventType` 枚举中的变体经信封映射后，部分作为顶层事件发布（如 `SessionsChanged`→`sessions.changed`、`ArtifactUpdated`→`artifact.updated`、`DesktopActionDone`→`desktop.action_done`），其余统一归入 `session.event.*` 通道，例如 `Thinking`、`ToolCall`、`ToolResult`、`StepStart`、`StepFinish`、`TextDelta`、`Approval`、`Progress`、`Usage`、`Compaction`、`PlanRevision`、`PlanRun`、`EnsembleProgress`、`RouterDecision`、`Escalation`、`MemoryRecall`、`RunHeartbeat`、`RunCounters`、`ReviewDone`、`AgentStarted`/`AgentStopped`、`MouseCluster`、`BriefUpdated` 等。

```mermaid
stateDiagram-v2
    [*] --> Idle : "握手 HelloOk"
    Idle --> Active : "接收 tick(保持连接)"
    Active --> Active : "event: session.event.*"
    Active --> Reconnecting : "seq 不连续"
    Reconnecting --> Idle : "重新 connect + HelloOk"
    Idle --> Error : "UNAUTHORIZED(token 无效)"
```

**图表来源**
- [protocol.rs:858-870](file://core/src/gateway/protocol.rs#L858-L870)
- [envelope.rs:42-122](file://core/src/events/envelope.rs#L42-L122)

**章节来源**
- [protocol.rs:858-870](file://core/src/gateway/protocol.rs#L858-L870)
- [envelope.rs:42-122](file://core/src/events/envelope.rs#L42-L122)

### 5) 会话与读写 API 族

#### sessions 方法族
主要方法（方法名均以 `sessions.` 开头）：
- `sessions.list`：列出会话条目，关键字段含 `key/sessionKey/session`、`title/summary`、`messageCount`、`updatedAt/createdAt`、`status/runStatus`、`projectPath`、`archivedAt/deletedAt`；运行态使用进程内集合判断。闲置时长由“最后一条消息时间戳”与是否运行决定（运行中恒为 0），避免被标题更新污染。
- `sessions.search` / `sessions.get`：搜索与按 key 取会话元信息。
- `sessions.fileChanges` / `sessions.timeline` / `sessions.timeline.revert`：基于同一份文件变更台账（Rust 独占）生成 diff 与时间轴，支持范围回退。
- `sessions.insights`：对会话的只读复盘，聚合并输出任务类型、工具调度、思考正文等。
- `sessions.export` / `sessions.import`：导出 json/markdown 分享，导入不覆盖既有会话。
- `sessions.create` / `sessions.delete`：创建与删除会话。
- `sessions.messages.subscribe` / `sessions.messages.snapshot` / `sessions.messages.hydrate`：订阅事件、获取快照、水合历史。

返回结构要点：
- 列表项使用轻量行（仅 title/count/timestamp），运行中与失败归因不再下发到回收站视图
- 回合尝试通过 `turn_view` 归一化为活跃任务、上次任务、上次尝试、终态、失败原因、起止毫秒；`terminalStatus` 对 `failed/timeout/cancelled/partial` 给出确定终态；若 DB 中标记 running 但会话已不在运行集合且超过 60s 容差，标记为 `interrupted` 并产生 `TURN_NOT_CLOSED` 失败项

**章节来源**
- [sessions.rs:1-200](file://core/src/gateway/sessions.rs#L1-L200)

#### sessions 变化追踪
`sessions.changes`（对应模块 `session_changes.rs`）以 `changes` 数组形式输出差异变更项；当无变更时返回空数组。该结构用于增量刷新，避免全量对比。

**章节来源**
- [session_changes.rs:148-187](file://core/src/gateway/session_changes.rs#L148-L187)

#### chat 方法族
- `chat.send`：异步启动一轮对话，驱动引擎流式产出事件并推进会话
- `chat.history`：拉取会话历史
- `chat.retry`：真正“重试”，重新执行失败的 round（attempt 递增、不新增 user 行），前端显示「重试」入口
- `chat.abort`：中止进行中轮次

**章节来源**
- [protocol.rs:800-860](file://core/src/gateway/protocol.rs#L800-L860)

#### checkpoint_rpc 与 queue_rpc
- 检查点（checkpoint）RPC 暴露 `checkpoint` 字段作为视图对象，支持恢复与查询
- `assistant.rs` 中读取 checkpoint 字段并进行续跑决策（如 `checkpoint == "latest"` 表示沿用最新检查点）
- 队列（queue）与检查点共同构成“断点续跑/重放”能力，配合 `chat.retry` 与 `plans.resume` 实现幂等续跑

**章节来源**
- [checkpoint_rpc.rs:82](file://core/src/gateway/checkpoint_rpc.rs#L82)
- [assistant.rs:466](file://core/src/gateway/assistant.rs#L466)
- [assistant.rs:897](file://core/src/gateway/assistant.rs#L897)

#### session_refs 引用解析
`session_refs.*` 系列提供外部会话包/引用包的导入、读取（raw/redacted）、授权、物化与解析，并配套格式/验证/扫描/渲染方法；写操作要求 expected revision/hash，保证可审计回滚路径。

**章节来源**
- [protocol.rs:600-800](file://core/src/gateway/protocol.rs#L600-L800)

#### 方法参数 Schema 与错误契约
- 参数 Schema 随具体方法而变；通用请求为 `{type:"req", id, method, params:{...}}`
- 成功响应为 `{type:"res", id, ok:true, payload:{...}}`
- 失败响应为 `{type:"res", id, ok:false, error:{code,message[,details]?[retryable][,retry_after_ms]?}}`
- 常见 `code`：`NOT_IMPLEMENTED`、`UNAUTHORIZED`、`TIMEOUT`、`ABORTED`、`CANCELLED`、`INTERNAL_ERROR`；业务失败通过 `payload.ok=false` 并提升到外层，保留原始 `payload`（包括 `code`、`message`、`error`、`skipped` 等）

**章节来源**
- [protocol.rs:900-1180](file://core/src/gateway/protocol.rs#L900-L1180)

### 6) 流式输出机制
`StreamAggregator` 是流式聚合器，负责边收边分离思考链与正文、检测退化重复并抑制，再逐块输出正文增量。其职责边界明确：
- **思考链分离**：thinking chunk 仅进 thinking 字段，绝不混入正文（去冗余第一层）
- **正文增量原样外发**：`push` 返回应实际发出的正文增量，不攒批、不改写；CLI 渲染即真实时序
- **退化重复抑制**：连续整行完全相同达到阈值时进入抑制态，停止外发，但仍完整累积以便审计
- **兜底**：默认阈值来自 `DEFAULT_REPEAT_THRESHOLD`，可通过构造器传入

伴随流式工具回路，事件序列的典型走向为：
`StepStart` → 多次 `TextDelta`（正文增量）/ `Thinking`（思考片段） → `ToolCall` → `ToolResult` → 可能的再次 `StepStart` → `Done` 或 `Error`

```mermaid
flowchart TD
    Start(["收到 LLMChunk"]) --> Think{"是否 thinking?"}
    Think -->|是| StoreThink["追加到 thinking"]
    Think -->|否| BodyCheck{"content 是否为空?"}
    StoreThink --> BodyCheck
    BodyCheck -->|是| ExitNone(["返回 None"])
    BodyCheck -->|否| ScanLines["逐字符扫描行<br/>统计 last_line/repeat_run"]
    ScanLines --> Suppress{"是否达阈值且未抑制?"}
    Suppress -->|是| SetSuppressed["进入 suppressed 状态"]
    Suppress -->|否| KeepContent["保持 normal 状态"]
    SetSuppressed --> Accumulate["完整累积 content"]
    KeepContent --> Accumulate
    Accumulate --> CheckSuppress{"是否抑制?"}
    CheckSuppress -->|是| ExitNone
    CheckSuppress -->|否| EmitDelta(["返回 content 增量字符串"])
```

**图表来源**
- [stream_loop.rs:164-264](file://core/src/agent/stream_loop.rs#L164-L264)

**章节来源**
- [stream_loop.rs:164-264](file://core/src/agent/stream_loop.rs#L164-L264)
- [stream_loop.rs:893-930](file://core/src/agent/stream_loop.rs#L893-L930)
- [stream_loop.rs:2191-2236](file://core/src/agent/stream_loop.rs#L2191-L2236)

### 7) seq 连续性校验与重连策略
服务端对所有 `event` 帧分配严格递增的 `seq`（从 1 起），`tick` 同样带 `seq`。客户端需要记录上一次 `seq`，收到新帧时判断 `seq == prev + 1`；一旦发现不连续（丢失帧或乱序），即认为链路不可信，立即断开并重连：
1. 关闭 WS
2. 重新发送 `connect` req（携带 token 与协议上下界）
3. 等待 `HelloOk`，成功后按 `seq=1` 重新开始累计

该策略在握手与协议层有完备支撑：`CONNECT` 请求会校验协议边界（非法值直接拒绝），`HelloOk` 内 `features.methods/events` 告知客户端可用清单，保活靠 `tick` 与 `ping/pong`。

**章节来源**
- [protocol.rs:1080-1180](file://core/src/gateway/protocol.rs#L1080-L1180)

### 8) Python 侧车前缀与“同源”原则
为避免读链路与写链路取自不同副本造成不一致，代码采用：
- `PY_ENGINE_PREFIXES`：命中这些前缀的方法（如 `sessions.`、`artifacts.`、`exec.proposals.`、`providers.*` 等）被转发到 Python 侧车
- `RUST_OWNED_METHODS`：白名单强制走 Rust（如 `artifacts.list`、`models.config_path`、`models.config_drift*`、`models.access.*`、`models.access.probe`、`chat.clarify*`、`chat.retry`、`review.diff` 等），确保与写端同源

此外，Rust 内还有 ASYNC_ONLY_METHODS 与 `SidecarPhase`（Starting/Ready/Failed）来区分启动期与就绪期，避免侧车冷启动期间把“初始化中”展示为错误。

**章节来源**
- [methods.rs:120-180](file://core/src/gateway/methods.rs#L120-L180)
- [server.rs:60-160](file://core/src/gateway/server.rs#L60-L160)

## 依赖关系分析
协议层被 server（WS 处理）、methods（路由）、envelope（事件映射）共同消费；会话方法族依赖 persistence 与 EventBus；流式聚合依赖 ToolRegistry 与事件通道。

```mermaid
graph LR
    PROTO["protocol.rs"] --> SERVER["server.rs"]
    PROTO --> METHODS["methods.rs"]
    ENVELOPE["envelope.rs"] --> SERVER
    METHODS --> SESSIONS["sessions.rs"]
    METHODS --> CHKP["checkpoint_rpc.rs"]
    METHODS --> PROTO
    STREAM["stream_loop.rs"] --> ENVELOPE
    STREAM --> METHODS
    SESSIONS --> ENVELOPE
```

**图表来源**
- [protocol.rs:1-60](file://core/src/gateway/protocol.rs#L1-L60)
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)
- [methods.rs:1-60](file://core/src/gateway/methods.rs#L1-L60)

**章节来源**
- [protocol.rs:1-60](file://core/src/gateway/protocol.rs#L1-L60)
- [server.rs:1-60](file://core/src/gateway/server.rs#L1-L60)
- [methods.rs:1-60](file://core/src/gateway/methods.rs#L1-L60)

## 性能考量
- `TICK_INTERVAL_MS = 30000`：长连接保活间隔；客户端应在该间隔内收到 tick，否则需考虑超时断开
- `max_frame_bytes = 16MB`：单帧大小上限
- 会话闲置判定与终端状态归一化在 Rust 侧计算，避免额外网络往返
- 流式聚合只做确定性行级重复抑制，不做语义去重，既控制退化输出又保证真实时序
- `sidecar_phase` 的 Starting 阶段返回专用提示而非错误，降低冷启动抖动带来的“假错误”噪音

[本节为一般性指导，不直接分析具体文件]

## 故障排查指南
- 抓包观察 WS 流量：使用 probe 脚本抓取一次完整握手与一次会话拉取的交互，确认是否出现 `connect.challenge` → `connect` → `HelloOk` 三段；观察后续是否有乱序或重复帧
- 验证 `seq` 不连续行为：在抓包结果里找 `event.seq` 序列，若发现跳号，应确认客户端是否立即重连（重连后 `seq` 应从 1 开始）
- 认证失败排查：若拿到 `UNAUTHORIZED`，应刷新页面使新 token 注入后重试；该错误标注了 `retryable=false`，不要盲目重试
- 未实现方法排查：出现 `NOT_IMPLEMENTED` 说明方法命中 Python 侧车前缀但侧车不可用或未实现；检查侧车状态与日志
- 业务失败：查看 `error.code` 与 `payload`，部分方法（如 import）会以 `payload.ok=false` + 外层失败的形式上报，业务码可能在 `payload.code`

**章节来源**
- [protocol.rs:900-1180](file://core/src/gateway/protocol.rs#L900-L1180)

## 结论
Marguerite Gateway 的 WS JSON-RPC 协议以严格的三步握手、稳定的 `seq` 递增、明确的保活/心跳、细粒度的错误体，以及清晰的 `SUPPORTED_METHODS/SUPPORTED_EVENTS` 契约构成了健壮的远程控制面；会话与读写方法族提供从列表、快照、订阅到变化追踪与检查点续跑的完整闭环；流式聚合器在保证真实时序的同时抑制退化重复输出。调试时应重点观察握手三段、`seq` 连续性与认证失败的错误码，结合 Python 侧车前缀与 Rust 独占白名单定位“未实现/同源不一致”问题。