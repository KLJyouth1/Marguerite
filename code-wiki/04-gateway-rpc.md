# 04 · 统一网关与 RPC（`core/src/gateway/`）

> 截至 2026-12-05 工作树：`core/src/gateway` 顶层 **104 个 `.rs`**（含 5 个未跟踪：`brief_rpc` `group` `liveness_rpc` `persona_rpc` `phone`），另有 `session_refs/`（9）与 `market_install/`（1），递归共 **114 个 `.rs`**（约 3.9 MB）；`mod.rs` 声明 **95 个 `pub mod`**。HEAD（`55c28b78`）跟踪：顶层 99 个 `.rs` / 89 个 `pub mod`。最大的两个文件：`methods.rs` 5937 行、`chat.rs` 9376 行（HEAD 为 5778 / 9225 行）。
>
> ⚠️ **行号快照**：本文所有 `路径:行号` 引用只对 2026-12-04/05 工作树有效；截至 2026-12-05 已漂移（如 `protocol.rs` 的 `SUPPORTED_EVENTS`/`RpcError` 由 823/837 下移到 851/865），以符号名为准。

## 1. 端口与监听（单一事实源）

| 项 | 值 | 位置 |
|---|---|---|
| 默认端口 | `18_790` | `core/src/gateway/mod.rs:130` `pub const DEFAULT_PORT: u16 = 18_790;` |
| 绑定地址 | `("127.0.0.1", port)` | `core/src/gateway/server.rs:480` 附近（模块头 `:7` 声明仅回环） |
| 协议版本 | `PROTOCOL_VERSION = 3` | `core/src/gateway/protocol.rs:15` |
| tick 心跳 | `TICK_INTERVAL_MS = 30_000` | `protocol.rs:18` |

`DEFAULT_PORT` 是编译期常量不变量（`mod.rs:121-129` 注释）：改动必须同步 `gui/src-tauri/tauri.conf.json` 的 `app.windows[0].url`（由 `gui/src-tauri/build.rs` 构建期强制校验，不一致即 panic）、`webui/vite.config.ts` 的 `CONVENTIONAL_GATEWAY_PORT`、`scripts/verify_first_run.ps1` 的 `-Port`。

## 2. HTTP 路由表（`server.rs:279-360` `build_router`）

| 路由 | 处理 | 说明 |
|---|---|---|
| `GET /ws` | `ws_handler`（`:632`）→ `handle_ws`（`:688`） | WebSocket JSON-RPC（Marguerite 协议） |
| `GET /api/health` | `api_health`（`:522`） | REST 健康探测（限流豁免） |
| `GET /api/approvals` | `gateway::approvals::approvals_list` | 审批快照（WebUI 审批卡片只走 REST） |
| `POST /api/approvals/resolve` | `gateway::approvals::approvals_resolve` | 审批裁决 |
| `POST /api/elevated-mode` | `gateway::elevated::elevated_mode` | 会话级提权开关 |
| `GET /api/v1/artifacts/{id}` | `gateway::artifacts::artifact_download` | 产物取字节 |
| `GET /api/system/update` | `api_system_update` | 更新横幅探测 |
| `POST /api/phone/redeem` `/progress` `/revoke` | `gateway::phone::*` | 手机配对 REST 面（凭据是配对码/逐设备令牌，**不是**网关主令牌） |
| `GET /phone` | `control_root` | 手机 `probe()` 只断言 200 可达 |
| `ANY /api/{*path}` | `gateway::sidecar_proxy::api_proxy` | 其余 `/api/*` 转发侧车；侧车离线回 501 JSON |
| `GET /control` `/control/` | `control_root` | 控制台入口 |
| `GET /control/{*path}` | `control_spa_assets` | WebUI 静态产物 + SPA history fallback + index 注入 |
| `GET /control/static/{*path}` | `control_static_assets` | 后端静态资源（品牌图、分享图） |
| fallback | `fallback` | |

三层中间件（`:349-359`）：

1. `api_rate_limit_layer` —— 只限 `/api/*` REST（`/api/health` 与 WS/静态豁免），超限回 HTTP 429 + JSON-RPC 错误体。
2. `control_ui_security_headers_layer` —— CSP / X-Frame-Options / nosniff / Referrer-Policy。
3. `control_traversal_guard_layer` —— 在路由匹配前按**解码后**路径拒绝 `..` 穿越。

### 2.1 index 注入

`maybe_inject_index`（`server.rs:1743`）在响应体是未被注入过的 `index.html` 时插入：

```html
<div id="Marguerite-data" data-base-path="{CONTROL_BASE_PATH}" data-config-path="{config_path}" data-locale="{locale}" data-ws-token="{ws_token}"></div>
```

（`server.rs:1784`）。前端 `webui/src/router/index.ts:17-21` 读 `data-base-path`（默认 `/control`），`webui/src/stores/rpc.ts:30-37` 读 `data-ws-token`（桌面 WebView 因此无需用户手工粘贴 token）。

### 2.2 WebUI 产物目录探测

`detect_webui_dir()`（`server.rs:267`）按 `webui/dist` → `../webui/dist` 探测；`GatewayState` 构造时还接受 `MARGUERITE_WEBUI_DIST`（`:134`）。

## 3. WebSocket 协议（`protocol.rs`）

### 3.1 握手与帧

| 步骤 | 帧 | 函数 |
|---|---|---|
| 1 | 服务端发 `connect.challenge` 事件 | `challenge_frame()` `:997` |
| 2 | 客户端回 `connect` req（携带 token） | `parse_connect_params()` `:968` |
| 3 | 服务端回带 `protocol` 字段的 HelloOk res | `hello_frame(id, methods, events)` `:1006` |
| 常规 | 客户端 `req`（id/method/params） | `parse_inbound()` `:950` |
| 响应 | `res`（ok/payload 或 error） | `ok_frame()` `:1033` / `err_frame()` `:1069` |
| 事件 | `event`（event/payload/meta/seq，seq 从 1 递增） | `tick_frame(seq)` `:1085` |
| 心跳 | `ping` → `pong` | `pong_frame()` `:1095` |

客户端按 `seq` 连续性校验，断档触发重连（`protocol.rs:1-9` 模块头；前端实现见 `webui/src/lib/rpc.ts`）。

### 3.2 声明面

| 常量 | 位置 | 规模 |
|---|---|---|
| `SUPPORTED_METHODS` | `protocol.rs:21` | **607 条**（2026-12-12 复核，与 `check-website-claims.py` 同口径：剥行注释后去重；2026-12-05 时为 599） |
| `SUPPORTED_EVENTS` | `protocol.rs:823` | 5 条：`tick` `sessions.changed` `artifact.updated` `desktop.action_done` `session.event.*` |
| `RpcError` | `protocol.rs:837` | 字段 `code` `message` `details`（Box）`retryable` `retry_after_ms` `accepted` |

`SUPPORTED_METHODS` 是前端 `supportsMethod()` 探测的依据，由 `webui/scripts/check-rpc-contract.mjs` 双向守卫：

- 前端 `supportsMethod('X')` 门控的方法必须在 `SUPPORTED_METHODS` 声明（否则 UI 入口不可见）。
- `SUPPORTED_METHODS` 声明的方法必须有实现（`methods.rs` / `goal.rs` / `ops_dispatch.rs`），否则判「幽灵声明」。
- 命中 Python 代理前缀且已有 Rust 臂的方法会被判「新增双实现」，必须登记进 `RUST_OWNED_METHODS`。

### 3.3 事件帧命名

`gateway/events.rs:93` `envelope_to_frame(env, seq)`：内核 `Envelope` → `session.event.<type>`；命名卫生拒绝空尾/空段（`:40-41`）；白名单外的顶层名会被拍平成 `session.event.status`（`:78`）。`tool_call` 映射为 `session.event.tool_use_start`（`:96`）。

## 4. 方法分派（`methods.rs`）

### 4.1 入口

| 函数 | 位置 | 说明 |
|---|---|---|
| `dispatch` | `:935` | **唯一公开异步入口**；错误统一经 `guard_retryable` 收口 |
| `dispatch_inner` | `:944` | 实现体（大量 early return） |
| `dispatch_sync` / `dispatch_sync_inner` | `:4078` / `:4086` | 兼容旧同步调用（单测/CLI） |
| `dispatch_rust` | `:2830` | Rust 实现查表 |
| `guard_retryable` | `:919` | 非幂等写永远不带 `retryable: true` |
| `is_read_only_method` | `:861` | 只读判定 |
| `GatewayContext` | `:313` | `config` `token` `started_at` `bus`；`Clone` 是断连修复的基础 |
| `install_current_ctx` / `current_ctx` | `:332` / `:339` | 进程级上下文，供工具面转调既有 RPC；未安装时工具必须如实返回 `NO_GATEWAY_CONTEXT` |

### 4.2 四张路由表

| 表 | 位置 | 判定顺序与语义 |
|---|---|---|
| `RUST_OWNED_METHODS` | `:169-235` | 最优先；禁止代理。含 `artifacts.list`（读写必须同源）、`models.config_path`、`models.access.*`、`chat.clarify*`、`chat.retry`、`review.*`、`sessions.timeline*`、`sessions.steer.v2`、`taskBall.*`、`prompt.contract.report`、`budget.energy.report`、`media.edit.*` |
| `PY_FIRST_METHODS` | `:247-271` | 侧车在线先走 Python：`config.get` `config.effective` `config.patch` `config.patch.safe` `onboarding.catalog` `onboarding.router.configure` `onboarding.ensemble.configure` `router.selflearning.status` `providers.status`。**刻意不含 `onboarding.status`**（形状差异，改优先级会让 webui e2e 掉 49 例，见 `:257-261` 注释） |
| `RUST_FIRST_METHODS` | `:491-545+` | 先问 Rust：`rules.*` `context.references` `config.plan.*` `router.decision` `router.selflearning.status` `models.profiles.*` `models.access.*` `models.local.*`（含 ollama / finetune）`models.gate.check` 等 |
| `PY_ENGINE_PREFIXES` | `:102-139` | 命中前缀且不在上表 → 代理：`channels.` `router.` `routing.` `models.routing.` `meta.` `onboarding.` `wizard.` `secrets.` `memory.dream` `memory.import.` `memory.repair.` `search.` `sessions.` `artifacts.` `artifact.acceptance.` `migration.` `models.list` `models.` `approvals.` `exec.approval.` `proposals.` `uploads.` `diagnostics.` `logs.` `commands.` `bundle.` `exec.proposals.` `chat.clarify` `providers.` |
| `ASYNC_ONLY_METHODS` | `:344-480` | 仅异步分派：`packs.execute` `chat.send` `chat.retry` `browser.*` `desktop.*` `plugins.mcp.*` `models.local.*` 等；同步路径回 `ASYNC_ONLY` 错误（`:4161-4166`） |

同步路径判定顺序（`:4086-4172`）：`ops_dispatch` → 具名 match（含 `artifacts.list`、`channels.*` 降级台账、`memory.import.*`、`session.thinking.*`、`session.acceptance.*`）→ `goal.*` adapter → `RUST_FIRST_METHODS` → `is_python_method`（回 `NOT_IMPLEMENTED`）→ `ASYNC_ONLY_METHODS`（回 `ASYNC_ONLY`）→ `dispatch_rust`。

### 4.3 阻塞型方法的处理

`packs.execute` 与 `models.profiles.probe` 走 `tokio::task::spawn_blocking`（`:958-971`），避免卡住同一运行时的其它 WS RPC。`models.profiles.add` / `set_active` 在写盘前做本地模型存在性预检（`:979-983`）。

## 5. 会话运行时（`chat.rs`）

| 符号 | 位置 | 说明 |
|---|---|---|
| `send` | `chat.rs:480` | `chat.send`：后台 spawn `RealEngine::run_turn_reply`（`:3`、`:35` 导入 `crate::tui::workbench::RealEngine`） |
| `retry` | `:1350` | `chat.retry`：真正重新执行失败轮次（与 `chat.send` 的 `clientRequestId` 重放语义相反） |
| `abort` | `:1573` | `chat.abort`：abort 后台任务并发布 `reason=aborted` 收据 |
| `running_sessions` / `stop_running_task` / `is_session_running` | `:1469` / `:1485` / `:1505` | 运行态查询 |
| `memory_stable_prefix_with_layers` | `:2560` | 按 9 层开关注入记忆前缀 |
| `session_history_messages` | `:3290` | 感知层（当前会话历史） |
| 回合停滞超时 | `:3108` | `MARGUERITE_TURN_STALL_TIMEOUT_SECS` |
| 特性开关 | `:4220` | `MARGUERITE_FEATURE_PROMPT_CONTRACT` |

模块头（`:1-13`）声明四条纪律：会话隔离（引擎跑私有 `EventBus`，桥只订阅 `{session}.*`）、单一收据（桥跳过 `Done`，整轮结束后由本模块发布唯一富 `Done`）、幂等（`clientRequestId` 登记后重放返回既有 `task_id`）、中止。

## 6. 审批面（`approvals.rs`）

- `GET /api/approvals` → `{pending, mode, allowPatterns, denyPatterns, sidecarOffline, pending_sidecar_offline}`；`POST /api/approvals/resolve` → `{resolved, approved}`，缺 `id` → 400（`:17-19`）。
- 双引擎下 **Rust 与侧车各有一份审批队列**：快照用 `merge_pending` 合并两侧，裁决先查本进程、未命中再转发侧车（`:23-30`）。
- 写接口按 `origin_allowed` 做同源校验（挡 CSRF 与 DNS rebinding；无 `Origin` 的 curl / 桌面客户端放行）。

## 7. 鉴权（`auth.rs`）

| 符号 | 位置 | 说明 |
|---|---|---|
| `generate_token` | `:16` | 32 字节随机，base64url |
| `load_or_create_token` | `:184` | token 存 `~/.marguerite/gateway-token`（相对数据目录，`:13`）；权限收紧失败会重新生成 |
| 实例指针 | `:33` `instance_pointer_dir_for`、`:50` `instance_pointer_path`、`:175` `write_instance_pointer`、`:157` `remove_instance_pointer`、`:120` `sweep_stale_pointers_in`、`:146` `sweep_stale_instance_pointers`、`:99` `pointer_is_stale`、`:68` `process_alive` | 指针**只含定位信息，绝不含 token 本身**（`:54`） |

握手在 token 已配置时**强制**校验（缺失与错误同路拒绝，F-T4-01）；WS 升级阶段做 Origin 白名单校验，无 `Origin` 头的原生客户端放行、由 token 兜底（`server.rs:10-13`）。

## 8. 限流（`rate_limit.rs`）

`BucketConfig`（`:9`）、`RateLimitError`（`:27`，含 `code()` `retry_after_ms()` `json_rpc_error()`）、`TokenBucket`（`:56`，`try_consume` `try_consume_at` `available`）、`RateLimiter`（`:118`，全局 + per-host 双桶原子检查，`check` `:137` / `check_at` `:140`）。

## 9. 侧车代理与生命周期

| 符号 | 位置 | 说明 |
|---|---|---|
| `sidecar_proxy::api_proxy` | `sidecar_proxy.rs` | 通用 `/api/*` 转发：同源校验、**不转发客户端 `authorization`**（只带网关共享 token）、`cookie` 原样转发、逐跳头双向不转发、请求/响应体都是 `Stream`；侧车在线但连不上 → 502 `sidecar_unreachable`，离线 → 501 JSON |
| `SidecarPhase` | `server.rs:74` | `Starting` / `Ready` / `Failed`；`Starting` 时 dispatch 回 `SIDECAR_STARTING`（前端显示「初始化中」自动重试，不弹错误） |
| `py_client()` / `py_sidecar()` | `server.rs:52` / `:55` | `OnceLock<(Arc<PyEngineSidecar>, Arc<PyGatewayClient>)>` 原子成对注册（`:48`） |
| `maybe_bootstrap_pyengine` | `server.rs:178` 起 | 启动侧车（失败降级纯 Rust，不阻塞主线） |

## 10. 网关方法族（95 个 `pub mod`，工作树）

按主题归类（`gateway/mod.rs:12-117`）：

- 会话与对话：`chat` `chat_turn_recovery` `chat_memory_hooks` `sessions` `session_read` `session_search` `session_changes` `session_timeline` `sessions_insights` `sessions_portability` `clarify` `attachments` `context_refs`
- 模型与路由：`models` `model_access` `llm_profile` `custom_providers` `router` `mode` `mode_route` `local_models` `fleet` `capability_scan` `capability_refs`
- 记忆与知识：`memory` `memory_import` `kb`
- 工具与插件：`mcp` `mcp_router` `plugins_rpc` `plugins_mcp_rpc` `plugins_runtime` `plugin_status` `packs` `market` `market_install` `market_remote` `skills` `native`
- 执行与安全：`sandbox` `sandbox_paths` `elevated` `approvals` `security_seam` `trust_rpc` `escalation_rpc` `rate_limit` `auth` `shipped_gate` `run_registry` `long_running` `queue_rpc` `task_ball` `task_receipt`
- 编排与治理：`orchestrate` `team` `formation` `line` `goal` `tactics_rpc` `harness_rpc` `selfevolve` `prompt_experiment` `governance`（`governance.events`）
- 桌面与设备：`desktop` `devices` `phone` `vision` `mouse_cluster_rpc` `open_path` `media_edit` `artifacts`
- 运维与系统：`system` `ops_dispatch` `workspace` `workspaces` `update` `config` `onboarding` `content_moderation` `events` `a2a` `baota` `assistant` `brief_rpc` `liveness_rpc` `checkpoint_rpc` `ledger` `pet`

## 11. 未证实 / 边界

- 未启动网关做端到端握手取证；协议描述来自 `protocol.rs` 模块头与函数签名。
- `SUPPORTED_METHODS` 的 607 条是**块内条目行的去重计数**（2026-12-12 复核），未逐条核对是否与 `dispatch_rust` 的实现臂一一对应（该对应关系由 `webui/scripts/check-rpc-contract.mjs` 守卫；2026-12-12 已运行，结果为幽灵声明 0 条）。
- 各方法族的实际调用量、延迟未测。
