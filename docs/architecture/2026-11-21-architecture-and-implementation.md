# Marguerite 架构与实现总纲（工作树版）

日期：2026-11-21  
范围：`D:\Downloads\Marguerite` 当前工作树的静态架构与实现链路；不含产品代码改动。  
方法：只读调查。每个结论都回链到 `path:line`；文档/注释只作线索，不作事实；未读到的写 `unknown`。  
配套：[2026-11-08-eleven-layer-architecture.md](./2026-11-08-eleven-layer-architecture.md) 给出目标分层与逐层定级，本文给**当前代码如何跑起来**与**功能落在哪**；两份不互相替代。

## 0. 阅读口径

### 0.1 仓库身份

| 项 | 值 |
|---|---|
| 分支 / HEAD | `master` / `2101092`（工作树有未提交改动，行号随编辑漂移） |
| 核心版本 | `marguerite-core 0.2.25`（`Cargo.lock:3228`）；`webui/package.json`、`gui/package.json`、`gui/src-tauri/tauri.conf.json` 同为 0.2.25 |
| 工具链 | `rust-toolchain.toml` 锁 `1.95.0-x86_64-pc-windows-msvc` |
| Workspace | `core` / `gui/src-tauri` / `tui`（`Cargo.toml` workspace members） |
| 规模 | 11,788 个已跟踪文件；`core/src` 680 个 `.rs`、`pyengine` 2,959 个 `.py`、`webui/src` 377 个 `.vue` |

### 0.2 证据分级

本文只用三档，不给第四档：

- **confirmed**：我读过该行源码/配置，或本轮命令输出直接证明。
- **inferred**：由多个 confirmed 点拼出的结构判断，但没有单一直接证据。
- **unknown**：没读到、读不到、或需要运行时才能判定（如真实 provider 行为、安装包内运行时）。

### 0.3 未覆盖边界

- 没有逐行读完 11,788 个已跟踪文件；`pyengine/engine/agent.py`（18,939 行）、`core/src/orchestration/mod.rs`（8,417 行）、`gateway/chat.rs`（8,376 行）只读了入口与关键分支。
- 没有跑全量门禁（`scripts/verify.sh --clean --all` 61 项），本文不把任何历史测试计数当作当前绿证。
- `third_party/`（13.2 GB 参考层）只做目录与 manifest 级核对，未读实现。

## 1. 全景：七个可执行面，三条协议

Marguerite 不是"一个 App"，而是**一套引擎 + 多个宿主**。同一个 `marguerite_core` 库被 CLI、TUI、Tauri 壳、网关共用；Python 侧车与 workbench 是两套独立运行时，通过回环 WS 或 SQLite 物理桥接。

| # | 可执行面 | 产物 / 入口 | 传输 | 数据落点 | 状态 |
|---|---|---|---|---|---|
| 1 | CLI | `marguerite-core` 二进制 → `cli::Program` | stdout/stderr + 退出码 | `~/.marguerite/` | confirmed |
| 2 | TUI | `marguerite-tui` 二进制 + `core/src/tui` | 终端 | 同一数据目录 | confirmed |
| 3 | Web 控制台 | `webui/dist`，由网关挂在 `/control/` | HTTP + WS `/ws` | 浏览器 + 网关 | confirmed |
| 4 | 桌面壳 | `gui/src-tauri`（Tauri 2） | WebView 加载 `127.0.0.1:18790/control/` | 同一数据目录 | confirmed |
| 5 | Python 侧车 | `opensquilla`，由 core spawn | 回环 WS（独立端口） | `<data_dir>/pyengine-home` | confirmed |
| 6 | Workbench | FastAPI（8011）+ React SPA | HTTP | 工作台库 / 核心 SQLite 桥 | confirmed |
| 7 | 商业服务端 | `server/app`（FastAPI，多租户） | HTTP | `mt_*` 表 + 许可/计费 | inferred（部署端口未读） |

```mermaid
graph TB
  subgraph Host["Windows 桌面宿主"]
    GUI["Tauri 壳<br/>gui/src-tauri<br/>99 commands"]
    MAIN["main 窗口<br/>先 splash.html"]
    OVL["覆盖窗<br/>agent-layer / agent-dock<br/>pet / task / conversation-float"]
  end

  subgraph Rust["Rust 引擎：marguerite_core 0.2.25"]
    GW["网关 127.0.0.1:18790<br/>/ws + /control/ + /api"]
    ORCH["Orchestrator<br/>analyze → dispatch"]
    RT["AgentRuntime<br/>工具回路"]
    TOOLS["工具面<br/>builtin + MCP + skills"]
    MEM["记忆 8 层<br/>SQLite WAL"]
    DB[("sessions.db<br/>plans/ · audit.db<br/>usage")]
  end

  subgraph PY["Python 侧车"]
    PYG["opensquilla.gateway<br/>app.py + websocket.py"]
    PYA["engine.agent.Agent"]
  end

  subgraph WB["Workbench 1.1.0"]
    WAPI["FastAPI :8011"]
    WUI["React SPA"]
    WBR["core_bridge<br/>7 层记忆"]
  end

  CLI["CLI 22 路由"] --> ORCH
  TUI["TUI"] --> RT
  MAIN -->|"WebView"| GW
  OVL -->|"WebView"| GW
  WUI --> WAPI
  WAPI --> WBR
  WBR -.->|"同一 SQLite"| DB
  GW --> ORCH
  ORCH --> RT
  RT --> TOOLS
  RT --> MEM
  MEM --> DB
  GW -->|"代理未接管方法"| PYG
  PYG --> PYA
  GUI -->|"spawn / 健康探测"| PYG

  classDef rust fill:#eef4ff,stroke:#4a6fa5
  classDef py fill:#fff4e6,stroke:#b7791f
  class GW,ORCH,RT,TOOLS,MEM,DB rust
  class PYG,PYA,WAPI,WUI,WBR py
```

### 1.1 三条协议，不要混用

| 协议 | 载体 | 契约定义 | 典型消费者 |
|---|---|---|---|
| CLI argv / 输出 | 进程参数 + stdout/stderr | `cli/argv.rs` + `cli/output.rs`；`--json {ok,data,meta}` | 脚本、CI、`dispatch` |
| 网关 JSON-RPC | `/ws` 上的 `req/res/event` 帧 | `gateway/protocol.rs`（PROTOCOL_VERSION 3） | WebUI、Tauri 壳、外部客户端 |
| 侧车 RPC | 侧车自己的 WS | `opensquilla/gateway/rpc_*` | 仅 core 网关代理，不直连前端 |

**关键边界**：真实业务方法全部走 `/ws` JSON-RPC；`/api/*` 只是 REST 误用面与少量确有 REST 语义的端点（审批、更新检查、健康）。未实现的 `/api/*` 明确回 **501 + JSON**，而不是掉进 SPA 回退（`core/src/gateway/server.rs:583-606`）。

## 2. 启动与装配

### 2.1 core 进程启动（9 个有序阶段）

```mermaid
flowchart TD
  A["进程启动"] --> B["parse_args"]
  B --> C{"version / help / usage error<br/>unknown flag / unknown subcommand"}
  C -->|是| D["Program::new().run()<br/>只打印并退出"]
  C -->|否| E{"--safe-mode?"}
  E -->|是| F["activate 隔离目录<br/>失败直接 exit 2"]
  E -->|否| G["warn_half_isolation_once"]
  F --> G
  G --> H{"该命令跳过预检?"}
  H -->|是| I["跳过启动快照<br/>只读命令省约 40s"]
  H -->|否| J["startup_preflight<br/>备份 + 校验<br/>失败 exit 2"]
  I --> K["restore_global<br/>信任授予 + 任务队列"]
  J --> K
  K --> L{"无参数?"}
  L -->|是| M["TUI<br/>LEGACY_UI=1 走旧界面"]
  L -->|否| N["Program::run()<br/>22 条路由"]
```

阶段与定位：

| # | 阶段 | 作用 | 证据 |
|---|---|---|---|
| 1 | `parse_args` | 纯词法解析，不读配置 | `core/src/cli/argv.rs:21-66` |
| 2 | 元信息早退 | help/version/用法错误不触发预检与写链 | `core/src/main.rs:36-46` |
| 3 | Safe Mode | 必须在任何 `Config::load()` 之前换三个目录 | `core/src/main.rs:48-66` |
| 4 | 半隔离告警 | 只设了数据目录、漏了 state 目录的机器要喊出来 | `core/src/main.rs:72-74` |
| 5 | 升级预检 | 备份 + 验证；失败拒绝启动（不覆写原件） | `core/src/main.rs:86-106` |
| 6 | 启动恢复 | 信任授予、跨会话队列回到内存 | `core/src/main.rs:112-116` |
| 7 | 入口分叉 | 无参数 TUI，有参数 Program | `core/src/main.rs:118-141` |
| 8 | 退出码分层 | 库层返回 `CliExit`，只有 bin 落实退出码 | `core/src/main.rs:19-30` |
| 9 | TUI 模型叠加 | `models.json` active 档案叠加到 `config.model` | `core/src/main.rs:126-128` |

### 2.2 CLI：22 条路由，三处同步

`Program::new()` 一次性注册 22 条：

```
doctor model ledger mcp skills session exec sandbox subagent team
mouse browser deploy serve chat gateway goal capabilities cache
dispatch games export-diagnostics
```

- 真源一：`core/src/cli/argv.rs:96-119` 的 `SUBCOMMANDS`（22 项）。
- 真源二：`core/src/cli/program.rs:66-103` 的 `route_table.register(...)`（22 项）。
- 真源三：`print_top_help()` 的"资源（子命令）"区块，必须与上表同序同数（`core/src/cli/program.rs:716`，断言在 `:4802-4828`）。

**为什么值得单列**：任何新增子命令漏掉第三处，`--help` 就会少一条；漏掉第一处，一个未登记的裸词会被当成未知子命令直接拒绝。三者是同一份契约的三个物理副本。

**退出纪律**：`Program::run()` 内部仍有 7 处 `process::exit`，只允许 bin 调用；库内（TUI/GUI/RPC/测试）必须走返回 `Result<_, CliExit>` 的 handler（`core/src/cli/program.rs:120-126`）。

### 2.3 网关启动：先自检，再侧车，最后绑定

`gateway::run(state, port)` 的顺序不是随便排的（`core/src/gateway/server.rs:347-462`）：

| 顺序 | 动作 | 失败语义 |
|---|---|---|
| 1 | 从 `config.yaml` 恢复运行时模式（Bloom） | 无失败 |
| 2 | 注入审批超时、无人值守白名单 | 必须在任何 ApprovalGate 构造前 |
| 3 | 离线模型预检（不联网、不耗 token） | 只记 error 日志，不阻断 |
| 4 | 后台 spawn Python 侧车 | 失败降级纯 Rust，不阻断 |
| 5 | 插件装配 warm_assembly | 只展示状态 |
| 6 | `usage::init()` | 让用量页首轮之前就有数 |
| 7 | 启动调度器 `schedule::runner` | 与对话解耦，停机期间提醒补跑 |
| 8 | 回合断点诊断 | 只报告，不自动重放 |
| 9 | 工具可靠性账本初始化 | 开关关闭时不创建 |
| 10 | KB 来源自检（2s 超时） | 超时即放弃 |
| 11 | `TcpListener::bind(("127.0.0.1", port))` | **硬失败**，端口占用直接返回错误 |
| 12 | 清理陈旧实例指针并写新指针 | 指针只含定位信息，不含 token |

`DEFAULT_PORT = 18_790` 是编译期常量，改动必须同步四处：`tauri.conf.json` 的窗口 URL、`webui/vite.config.ts` 的 dev 代理、`scripts/verify_first_run.ps1`、`.tmp/` 探针（`core/src/gateway/mod.rs:115-124`）。

### 2.4 网关 HTTP 面只有一张小表

`build_router`（`core/src/gateway/server.rs:280-325`）：

| 路径 | 处理器 | 说明 |
|---|---|---|
| `/ws` | `ws_handler` | 唯一业务入口 |
| `/api/health` | `api_health` | 探活 |
| `/api/approvals*` | 审批端点 | 缺了它，前端点"允许"会拿 501，链式执行器只能等超时 |
| `/api/system/update` | 更新检查 | 侧车离线时如实回"无更新通道" |
| `/api/*` | `sidecar_proxy` | 其余一律代理侧车；侧车离线才 501 |
| `/control` `/control/` | `control_root` | 控制台根 |
| `/control/{*path}` | `control_spa_assets` | SPA + history fallback |
| `/control/static/{*path}` | `control_static_assets` | 后端资产面，缺失一律 404 |
| `/` | 308 → `/control/` | 唯一重定向 |

两个容易被忽略的守卫：

- `/control*` 在路由前做路径穿越判定（`server.rs:1341-1350`），因为 `..` 可能被归一成合法路径。
- 注入 `<base href="/control/">`（`server.rs:1748-1790`），否则 `/control/settings/connection` 会去请求 `/control/settings/assets/...` 并命中 SPA 回退，模块脚本因 MIME 校验失败——实测白屏。

## 3. 一次对话的端到端

这是全文最重要的一节。下面这条链是**所有入口共用**的：CLI `chat`、TUI、WebUI `chat.send` 最终都落到 `AgentRuntime` 与同一套工具面。

```mermaid
sequenceDiagram
  autonumber
  participant U as 用户
  participant C as ChatComposer
  participant R as RpcClient (rpc.ts)
  participant G as 网关 /ws
  participant S as chat::send
  participant T as run_turn
  participant O as Orchestrator
  participant A as AgentRuntime
  participant M as 模型
  participant X as 工具
  participant D as sessions.db
  participant E as EventBus

  U->>C: 输入 + 附件 + dispatch
  C->>R: chat.send
  R->>G: req 帧
  G->>S: methods::dispatch
  S->>S: 会话闸 + 幂等键 + 能力引用校验
  S->>D: persist_session 占位
  S->>D: begin_turn_attempt
  S-->>R: res accepted + taskId
  S->>T: tokio::spawn(run_turn)
  T->>T: 工作区 + 上下文预算 + effort
  T->>O: 规则路由 / 计划 / 并行 / 单轮
  O->>A: dispatch_core
  loop 工具回路（有界）
    A->>M: chat_with_tools
    M-->>A: 文本或 tool_calls
    A->>X: ToolCycle 执行（审批 / 熔断）
    X-->>A: ToolResult
  end
  A-->>O: lead_reply + verdict
  O-->>T: OrchestrationOutcome
  T->>D: 落 assistant / 工具行 / 投影
  T->>E: Done / RouterDecision / Status
  E-->>R: event 帧
  R-->>U: 渲染终态
```

### 3.1 前端发送链（只负责"发出去"和"接回来"）

- 入口组件：`webui/src/components/chat/ChatComposer.vue`，实际发送逻辑在 `webui/src/composables/chat/useChatSend.ts`。
- 幂等身份：发送前生成 `clientRequestId` / `clientMessageId`（`useChatSend.ts:49` 引入 `createClientMessageId`），服务端据此去重。
- 传输：`webui/src/lib/rpc.ts` 的 `RpcClient`。断线时读型调用进 outbox 重放，写型调用默认立即 reject（`rpc.ts:44-55`）。
- token 来源：网关注入的 `#Marguerite-data[data-ws-token]` 优先，`?token=` 深链其次（`webui/src/stores/rpc.ts:21-37`）。

### 3.2 网关接受：先锁会话，再落盘，最后才 spawn

`chat::send`（`core/src/gateway/chat.rs:480`）在真正执行前做了 8 件事：

| 顺序 | 动作 | 为什么必须在这里 |
|---|---|---|
| 1 | 重读生效配置（不是 `ctx.config` 快照） | 保存供应商后不重启也生效（`:481-489`） |
| 2 | 解析 `capabilityRefs` 并核验目录 | 失效引用直接报错，前端保留草稿（`:501-520`） |
| 3 | 校验 `contextRefs` | 同上，禁止静默丢引用（`:521`） |
| 4 | 计算 `sessionKey` | 缺省 `ws.<uuid>`（`:522-527`） |
| 5 | **每会话异步锁** `send_gate` | 必须在任何副作用之前，并持有到句柄登记完成（`:589-595`） |
| 6 | 幂等重放优先于 `SESSION_BUSY` | 同一请求重放返回原 task，不重复执行（`:627-639`） |
| 7 | `SESSION_BUSY` 拒绝不同请求 | 同会话只允许一个在途回合（`:641-658`） |
| 8 | 用户消息立即落盘 + 尝试审计 | 防"有对话但会话列表查不到"（`:833-835`、`:780-794`） |

接受后返回 `accepted + taskId`，真正执行在 `tokio::spawn`（`:966`），并同时起回合心跳（`:986`）。**这是"发送成功"与"回答成功"分离的地方**：前端拿到的是 accepted，不是 answer。

### 3.3 回合执行：三条路径，一个出口

`run_turn`（`chat.rs:4123-4151`）先做三件事，再进 `run_turn_inner`：

1. `ensure_default_session_workspace`：未绑定项目的会话显式分配 `data_dir/workspaces/<session>`，边界校验不放松（`:4131-4134`）。
2. `prepare_auto_context`：按模型真实窗口决定是否自动扩容，provider 已报真实用量时不再乘保守系数（`:4153-4211`）。
3. 思考档位 scope：请求级 > `thinking` 开关 > 会话持久档位 > 自适应（`:4140-4150`）。

`run_turn_inner_events`（`:4317`）再按规则分流：

```mermaid
flowchart TD
  A["run_turn_inner_events"] --> B["router::classify<br/>零 LLM 规则路由"]
  B --> C{"复杂任务<br/>should_auto_decompose?"}
  C -->|是| P["plan::runner::run_autonomous<br/>自动拆解 + 分步执行"]
  C -->|否| D{"bloom.parallel_enabled<br/>或模式走 Bloom 入口?"}
  D -->|是| E["Orchestrator::dispatch_bloom<br/>Captain + Copilot 并行"]
  D -->|否| F["Orchestrator::dispatch<br/>单轮 / 团队内核"]
  P --> Z["统一收尾<br/>记忆 / 投影 / 落盘 / Done"]
  E --> Z
  F --> Z
```

| 路径 | 触发条件 | 入口 | 产出 |
|---|---|---|---|
| 计划驱动 | `should_auto_decompose(config, text)` 且本轮无显式能力引用 | `core/src/plan/runner.rs`，调用点 `chat.rs:4483-4563` | `PlanRevision` / `PlanRun` 事件 + lead 综合 |
| 并行 Bloom | `config.bloom.parallel_enabled` 或运行时模式 `uses_bloom_entry()` | `chat.rs:4618-4658` → `orchestration/mod.rs:2366` | 双模型并行，事件经私总线桥接 |
| 单轮 / 团队 | 其余 | `chat.rs` 后续 → `Orchestrator::dispatch` | `OrchestrationOutcome` |

三条路径共用同一份 `prompt_contract` 切片机制：稳定前缀（记忆）+ 动态切片（persona / dispatch / project docs），并按优先级裁剪（`chat.rs:4476-4538`、`:4687-4732`）。

### 3.4 编排器：先裁决，再选形态

`Orchestrator::dispatch`（`core/src/orchestration/mod.rs:1567-1599`）的顺序是硬编码的：

1. 记录回合起点（完成门禁的时间压力检测依赖真实耗时）。
2. 本轮 MCP 激活：只连接被任务命中的 catalog server，未命中的连 `initialize` 都不发生（`:1615-1648`）。
3. **宪章硬分支** `charter_intervention_outcome`：命中则直接返回，不进入编队/模型/工具。
4. **团队内核** `try_team_kernel`：命中则团队执行，否则 `dispatch_core`。
5. `settle_reliability`：结算可靠性证据。

`analyze` 是纯规则：分类器 → 复杂度 → 交付物契约检测 → 计划（`mod.rs:1544-1559`）。这意味着**同一句话在 CLI/TUI/Web 三条入口会得到同一个形态判断**，因为分类器不吃入口上下文。

`OrchestrationOutcome` 的字段本身就是对外契约（`mod.rs:236-253`）：`strategy`、`lead_reply`、`subagent_summaries`、`analysis`、`completion_verdict`、`reflect_verdict`、`llm_call_count`、`total_elapsed_ms`。

### 3.5 工具回路：预算是硬的，审批是外置的

```mermaid
flowchart TD
  S["进入回合"] --> B["AdaptiveBudget::record_step"]
  B --> E{"能量预算触发止损?"}
  E -->|是| X1["budget.energy.stop"]
  E -->|否| D{"预算裁决"}
  D -->|Stop| X2["结构化 budget_exhausted"]
  D -->|Warn| W["本轮注入一次收口提示"]
  D -->|Continue / Expanded| T["工具披露 active_tools"]
  W --> T
  T --> M["装配消息<br/>稳定前缀 + 工具指引 + 历史"]
  M --> L["model.chat_with_tools"]
  L --> R{"返回 tool_calls?"}
  R -->|否| F["返回文本，交完成门禁"]
  R -->|是| C["ToolCycle 执行"]
  C --> A{"需要审批?"}
  A -->|是且未批| P["暂停 / 结构化拒绝"]
  A -->|否 / 已批| K{"熔断触发?"}
  K -->|是| X3["CircuitBreaker 收口"]
  K -->|否| B
```

`AgentRuntime::run_tool_loop_with_limits`（`core/src/agent/runtime.rs:1285`）每轮做：

| 步骤 | 机制 | 证据 |
|---|---|---|
| 轮数上限 | 按请求与工具面自适应，硬护栏 64 轮 | `:1314-1317` |
| 预算裁决 | `AdaptiveBudget`：软上限警告、硬上限返回 `budget_exhausted` | `:1326-1373` |
| 能量预算 | 无进展却烧掉 20% 硬顶即止损，返回结构化 `budget.energy.stop` | `:1347-1358` |
| 熔断 | 每条 turn 新建 `CircuitBreaker`，错误计数不跨任务继承 | `:1338-1344` |
| 工具披露 | `SessionToolFace` 按模式收窄可见工具；目录保持全量 | `:1295-1323`、`:1374` |
| 消息装配 | 稳定前缀 → 工具指引 → 经验 → 路由片段 → 历史 | `:1390-1397` |
| 上下文强制 | `enforce_context_budget` 在请求前拦截超预算 | `:1394-1397` |

**审批不在回路内部闭环**：高危操作经 `ApprovalGate`（默认 60s，可由 `guard.approval_timeout_secs` 改），审批结果通过 RPC/WS 回来（`core/src/gateway/server.rs:353-360`）。所以"工具调用成功"与"用户批准"是两个独立边界，不能互相继承。

### 3.6 收尾：终态由完成门禁决定，不由"函数返回"决定

成功分支（`chat.rs:1012-1040`）：

1. 先占终态位 `turn_terminal = true`，防止看门狗把成功回合误判卡死。
2. `completion_verdict.allowed` 决定 `succeeded` 还是 `partial`——**未放行绝不谎报 completed**。
3. 发 `router_decision` 与 `Done` 事件；`Done` 的终态 reason 同样来自完成门禁。
4. `energy_budget::finish_turn` 写质量探针与预算快照。

回合体内部（`chat.rs:4599-4602`）还做四件事：回合边界判定（交接优先）、投影快照、缓存落盘、会话落盘。它们都在 `Done` 之前，但**顺序不等于原子性**：落盘失败目前没有统一事务包裹（`unknown` 是否有补偿路径，本轮未读）。

#### 责任闭合卡（只覆盖跨组件效果主张）

| 主张 | 触发者 | 当前装配 | 实际执行者 | 成功副作用与观察点 | 失败是否返回并被检查 | status |
|---|---|---|---|---|---|---|
| 一轮成功对话会落 `sessions.db` 并推 `Done` | `chat::send`（`chat.rs:966`） | 网关启动时 `usage::init`、`persist_session` 均可用 | `run_turn` → `run_turn_inner_events`；`persist_session`（`chat.rs:4602`）；`bus.publish(Done)`（`:1036`） | 会话表 + 消息表 + `Done` 帧 | `run_turn` 的 `Err` 分支另行发 `Done`/错误帧（`:1050+`，本次未逐行读完 → conditional） | conditional |
| 网关只监听回环 | `gateway::run` | 编译期常量 + 启动参数 | `TcpListener::bind(("127.0.0.1", port))`（`server.rs:462`） | `/api/health` 200；实例指针写 `<data_dir>/instances/<port>.json` | 端口占用 → `run` 返回 Err | confirmed |
| 侧车崩溃会被重启 | `maybe_bootstrap_pyengine` | 网关启动后台任务（`server.rs:395`） | `PyEngineSidecar` 守护任务按指数退避重启 | 侧车健康端点 / `system.health` 预检报告 | 重启失败留在 `PREFLIGHT` 报告里（`pyengine/sidecar.rs:34-83`） | confirmed（限进程内） |

## 4. 分层责任（as-built）

下表只回答"这一层现在由哪些代码承担"，不重新判定目标架构的完成度；定级沿用 [十一层总纲](./2026-11-08-eleven-layer-architecture.md) 的结论。

| 层 | 当前承担者 | 关键路径 | 备注 |
|---|---|---|---|
| 交付 | `gui/src-tauri` + `scripts/package_app.cmd` + `build.rs` | `build.rs:1-16` 复制 `webui/dist`；`:39-50` 同步 `skills/` | 安装包与引擎/侧车/WebUI 无统一兼容性契约 |
| 会话 | `persistence/session.rs` + `gateway/sessions.rs` | `sessions` / `session_messages` / `turn_attempts` 三表（`session.rs:175-212`） | 幂等落盘可用；恢复抽屉未恢复执行现场 |
| 网关与计量 | `gateway/` + `usage/` | `/ws` dispatch；`usage_events` 按 session/model/run | 真实成本仍为估算 |
| 编排 | `orchestration/` + `agent/team.rs` + `harness/` | `dispatch` 五步（`mod.rs:1567-1599`） | 团队/子 Agent 真执行；`harness_evo` provider 仍是假实现 |
| 配对 | `model/pairing.rs` + `capability_contract.rs` | 纯函数求解器 | 生产路由未消费 `Allocation`（空壳） |
| 决策复用 | `harness/edg.rs` + `model/ensemble.rs` | Bloom 文本精确复用 + guard/audit | 校准门未进生产链 |
| 记忆 | `memory/` 8 层 | 默认 7 类开，`tiered` 关 | 三库共用 WAL + busy_timeout（`memory/mod.rs:41-67`） |
| 上下文装配 | `context/` + `agent/runtime.rs` + `gateway/chat.rs` | 稳定前缀 + 动态切片 + 预算 | 跨执行面 schema 未统一 |
| 工具与沙箱 | `tools/` + `sandbox/` | 工具注册 + 审批 + 熔断 | 隔离明确 `not_bundled` |
| 证据与账本 | `audit_store/` + `events/product.rs` + `activity_store` + `task_receipt` | append-only + SHA-256 链 | 局部可复核，非完整合规审计 |
| 评测与赛马 | `agent/multi_strategy.rs` + `harness_evo` | 多策略并行 + LLM selector | 无统一任务分数 |
| 横向治理 | `rbac/` + `session/rollback.rs` + `server/multitenant` | 角色枚举 + 会话回滚 + mt 资源检查 | 权限继承端到端未建 |

## 5. core 模块地图（79 个 `pub mod`，75 个生产）

`core/src/lib.rs` 一次性挂 79 个模块，其中 `dev` / `recovery` / `workflow` / `tests` 是 `cfg(test)`。按责任分 9 组：

| 组 | 模块 | 一句话责任 |
|---|---|---|
| 入口与协议 | `cli` `tui` `serve` `gateway` `node` | 参数、终端、ACP、回环网关、局域网配对闸门 |
| 编排与执行 | `orchestration` `agent` `plan` `line` `goal` `team` `harness` `harness_evo` `workflow` | 形态选择、工具回路、计划状态机、目标续轮、团队 |
| 模型 | `model` `router` `intent` `usage` `cache` `context` | 路由、意图、用量、三级缓存、上下文预算 |
| 记忆与知识 | `memory` `kb` `e` `projection` | 8 层记忆、知识库、研究切片、会话投影 |
| 工具与设备 | `tools` `sandbox` `browser` `desktop_automation` `devices` `computer_use*` | 工具面、沙箱、CDP、设备总线 |
| 安全与治理 | `guard` `rbac` `vault` `security` `credentials` `audit_store` `observability` | 审批、角色、主口令、脱敏、审计链 |
| 业务能力 | `skills` `plugins` `mcp` `market`（在 gateway）`miniapp` `review` `games` `poker` `genui` `workbench` | 技能、插件 DI、MCP、小程序、审查、游戏、生成式 UI |
| 数据与状态 | `persistence` `session` `events` `automation` `schedule` `bot` `workspace` | SQLite、会话、事件总线、定时、bot 归属、工作区 |
| 平台与运维 | `doctor` `deploy` `platform` `proc` `terminal` `ops` `timeouts` `update`（在 gateway） | 体检、部署、注册表、静默子进程、终端、运维 |

三条最容易踩的跨模块约束：

1. **路由三处同步**（见 2.2），新增子命令必须同时改 `argv.rs`、`program.rs`、帮助区块。
2. **网关端口单一事实源**（见 2.3），改 18790 要同步四个消费方。
3. **`#[cfg(test)]` 不等于生产接线**：`dev` / `recovery` / `workflow` 只在测试构建里存在。

## 6. 网关 RPC 面

### 6.1 协议与握手

`PROTOCOL_VERSION = 3`（`core/src/gateway/protocol.rs:15`）。握手是**服务端先发挑战**：

1. 服务端发 `connect.challenge` 事件；
2. 客户端回 `connect` req，携带 token；
3. 服务端回带 `protocol` 字段的 `HelloOk`；
4. 之后 `req/res` 调用、`event` 推送（`seq` 从 1 递增，断档触发重连）、`ping/pong`、`tick` 保活（30s）。

认证只有本地 token：`~/.marguerite/gateway-token`，32 字节随机、base64url，无则生成落盘（`core/src/gateway/auth.rs:13-21`）。实例指针 `<data_dir>/instances/<port>.json` **只写定位信息，绝不写 token**（`auth.rs:54-65`）。

### 6.2 方法清单是"声明面"，不等于"全部已实现"

`SUPPORTED_METHODS` 声明 **526** 条（`protocol.rs:21` 起）。它用于 `HelloOk.features.methods`，前端据此 `supportsMethod` 探测；**声明存在但实现缺失，会表现为前端功能静默消失**。历史上就出现过 `onboarding.llmProfile.upsert` 未声明导致"保存模型配置直接失败"（`protocol.rs:43-45` 的注释即为此修复）。

方法分派（`core/src/gateway/methods.rs:904-910`）：

```
dispatch → guard_retryable(method, dispatch_inner(...))
```

- 非幂等写永远不带 `retryable` 标记，这是重试安全的第一道闸。
- `dispatch_inner` 顶部是大量显式 early return（memory.import 8 个、thinking 3 个、acceptance 3 个、providers.custom 5 个……），然后才进大 match。
- Rust 独占方法**禁止代理**到侧车（`RUST_OWNED_METHODS`），异步方法必须走异步分支（`ASYNC_ONLY_METHODS`）。这两张表是"侧车有同名实现时谁赢"的唯一裁决。

### 6.3 侧车代理边界

`/api/*` 未命中具体端点时走 `sidecar_proxy`；侧车离线才回 501。WS 方法则按前缀决定是否转发（`PY_ENGINE_PREFIXES`）。**同一个业务名在两侧都有实现时，Rust 侧显式登记为 owned 就不会被代理**——这是避免"两套实现各说各话"的关键。

## 7. 前端架构

### 7.1 启动顺序是被注释钉死的

`webui/src/main.ts:1-81` 的 import 顺序不是风格问题：

1. `desktopBridgeBoot` 必须第一个 import——`router/index.ts` 在模块顶层就 `getPlatform()`，晚了平台会被永久固化成 `web`。
2. `migrateLegacyStorageKeys()` 必须在任何读 storage 的模块之前。
3. `installAppControl(router)` 在 router 就绪后安装，避免循环依赖。
4. `initLocale()` 完成后才 `mount`，避免英文闪屏；`startBootWatchdog()` 兜底"永远不 mount"。

### 7.2 路由 61 条，导航三分类

- `sharedRoutes.ts` 54 条 + `webRoutes.ts` 4 条 + `desktopRoutes.ts` 3 条 = **61** 条路由记录。
- 导航分组 5 个 `NavGroupId`（`Work` / `Operate` / `Observe` / `Settings` / `Extras`），再折叠成 3 个 `NavCategory`（`core` / `governance` / `lab`）（`webui/src/router/nav.ts:22-46`）。
- 新增深链**必须**设 `meta.group`，否则会掉出分组、只能靠 URL 直达（`nav.ts:18-22` 注释即契约）。

### 7.3 状态与传输分层

| 层 | 位置 | 责任 |
|---|---|---|
| 传输 | `lib/rpc.ts` | 连接、重连、帧、outbox、超时/中止 |
| 连接状态 | `stores/rpc.ts` | token 注入、URL、连接设置持久化 |
| 应用状态 | `stores/app.ts` | 主题、语言、外壳布局 |
| 会话发送 | `composables/chat/useChatSend.ts` | 幂等 ID、附件、队列、steer、隐藏控制 |
| 事件渲染 | `composables/chat/useChatRpcEventHandlers.ts` | 把 `session.event.*` 映射成 UI 状态 |

**热点**：`views/ChatView.vue` 6,369 行，是前端最大的单文件；`composables/setup/useSetupCatalog.ts` 156 KB。这两处是后续拆分的第一优先级（见 14.3）。

## 8. 桌面壳与打包

### 8.1 壳是薄的，但不是空的

`gui/src-tauri/src/lib.rs` 有 **99** 个 `#[tauri::command]`。壳层职责（`lib.rs:1-6` 自述）：托盘、全局快捷键、原生菜单、双引擎桥、侧车健康、许可、更新、诊断导出。业务逻辑全在 core。

窗口拓扑（`tauri.conf.json:12-66`）：

| 窗口 | 初始 URL | 说明 |
|---|---|---|
| `main` | `splash.html` | 启动动画，随后由 Rust 侧 `control_url()` 导航到 `http://localhost:18790/control/`（`build.rs:507-514` 注释） |
| `agent-layer` | `agent-layer.html` | 全屏透明覆盖，点击穿透 |
| `agent-dock` | `agent-dock.html` | 右侧毛玻璃卡片坞 |
| `pet-overlay` / `task-overlay` / `conversation-float` | 动态创建 | URL 指向 `/control/<route>`（`lib.rs:831-841`） |

### 8.2 build.rs 是打包链的真正入口

`gui/src-tauri/build.rs` 在**编译期**做三件重活：

1. 复制 `../../webui/dist` → `src-tauri/webui/dist`，因为 `tauri-build` 的 resource glob 不支持 `../`（`build.rs:1-16`）。
2. 同步 `scripts/packs/run_pack.py` 到安装目录候选路径（`:18-37`）。
3. 同步整棵 `skills/` 树，且是**覆盖 + 修剪**而不是"先删后拷"——旧实现与 IDE 的 `cargo check` 并发时会互删，导致打包瞬间资源缺失（`:39-90`）。

**构建顺序因此是硬的**：先 `npm run build`（webui），再 `cargo build --workspace`。跳过第一步，壳里加载的是旧产物或空目录。

## 9. Python 侧车（pyengine）

### 9.1 包名与启动命令（注意文档漂移）

真实包名是 **`opensquilla`**，不是 `Marguerite`：

- 源码根判定要求 `opensquilla/cli/main.py` 存在（`core/src/pyengine/sidecar.rs:283-285`）。
- 真实 spawn：`python -m opensquilla.cli.main gateway run --bind 127.0.0.1 --port <free>`（`sidecar.rs:1625-1632`）。
- 但同文件模块头注释仍写 `python -m Marguerite.cli.main gateway run`（`sidecar.rs:5`），并写 `PYTHONPATH` 确保 `import Marguerite`（`:9`）。**这是注释滞后于实现，不是两套包**。

### 9.2 生命周期

```
detect python / pyengine src / free port
  → spawn（PYTHONPATH=<repo>/pyengine/src, Marguerite_HOME=<data_dir>/pyengine-home）
  → 健康等待（超时）
  → 后台守护：poll /api/health，失败指数退避重启
  → stop / drop：SIGTERM（Windows 无 SIGTERM → kill）
```

预检结论落在进程级 `PREFLIGHT`，经 `system.health` 暴露：`missing` 里出现 `numpy` 时 reason 是 `local_ml_router_disabled`，不是笼统的"依赖缺失"（`sidecar.rs:34-68`）。这是"用户不会看日志"的补偿设计。

### 9.3 Python 网关结构

`pyengine/src/opensquilla/gateway/` 是第二套完整网关：

- 入口：`app.py`（FastAPI/Starlette，`handle_ws_connection` 在 `websocket.py`）。
- 方法实现按域拆成 100+ 个 `rpc_*.py`：`rpc_chat` / `rpc_sessions`（348 KB，最大）/ `rpc_config` / `rpc_memory` / `rpc_sandbox` / `rpc_skills` / `rpc_cron` / `rpc_onboarding`……
- `turn_ingress.py` / `task_runtime.py`（215 KB）/ `session_streams.py` 承担回合与流式。
- `engine/agent.py` 的 `Agent` 类（`:2591`）是 Python 侧工具回路主体，配套 `engine/runtime.py`（10,074 行）。

**边界**：Rust 网关是唯一对前端暴露的面；Python 网关只被 core 代理。两者不是"双活"，是"主 + 侧"。

## 10. Workbench（第五入口）

- 后端：FastAPI，端口 **8011**（`workbench/backend/marguerite_workbench/api.py:1-6`），版本 1.1.0。
- 前端：React 18 + Zustand + Vite（`workbench/frontend/package.json`），独立 SPA。
- 桥接：`core_bridge.py` 把工作台 7 层记忆（L1 感官 … L7 元）物理写进核心 SQLite（`core_bridge.py:1-25`），嵌入算法与 Rust `LocalEmbedding` 字节级对齐（256 维 FNV-1a）。
- **与 core 零 Rust 引用**：它不 import `marguerite_core`，只通过 SQLite 与 HTTP 协作。这决定了它可以单独部署，也决定了它无法复用 core 的审批/编排。

## 11. 商业服务端（server）

`server/app` 是第三套 Python 运行时：

- FastAPI 入口 `main.py:15-34`，挂载 `billing` / `commerce` / `marketplace` / `multitenant` / `license_api`。
- 多租户表 `mt_*`：成员关系校验 `require_membership`（`multitenant/resources.py:11-20`），资源 `kind` 只允许 `asset` / `community_edg`，共享范围与类型强绑定（`:35-39`）。
- 许可、计费、商城与桌面端 `licensing` 模块是两条独立实现，**未看到共享契约**（`unknown`）。

## 12. 关键机制（契约 → 代码 → 边界）

### 12.1 计划门与完成门

- `PlanGate` 在 `Orchestrator` 构造时注入（`mod.rs:294-295`），`dispatch` 前做宪章裁决。
- 完成门禁的裁决直接进入 `OrchestrationOutcome.completion_verdict`，并决定 `Done` 的 `succeeded/partial`（`chat.rs:1015-1039`）。
- **边界**：门禁"未放行"只影响终态标签与事件，不撤销已产生的工具副作用；副作用回滚靠 `session/rollback` 与 `task_checkpoint`，两者不是同一机制。

### 12.2 缓存三层：诚实性是契约

| 层 | 默认 | 机制 | 证据 |
|---|---|---|---|
| Tier 0 精确 | 开 | 网关与 `ModelRouter` 共享同一个 `Arc<PrefixCache>` 指针 | `cache/mod.rs:25-47`、`:90-110` |
| Tier 1 规范化精确 | 开 | 规范化后精确匹配，假阳性极低 | `semantic` 模块，`install_semantic_layer` |
| Tier 2 语义近似 | **关** | 需 `MARGUERITE_SEMANTIC_CACHE=on` 显式选入 | `cache/mod.rs:46-67` |

"命中率 100%"是明确禁止的表述：命中率由 `MultiTierStats` 诚实统计，UI 展示三层来源。`default_prefix_cache()` 在测试构建下**刻意不共享**，避免并行用例互相污染（`cache/mod.rs:100-110`）。

### 12.3 插件 DI 两条红线

- 禁止全上下文重注入：`plugins/di.rs` 检 `system_prompt` / `full_context` 字段，并入 `context_leak_suspects()`。
- 禁止中途替换工具面：`guarded_provide::<T>` 对同 `TypeId` 返回 `Err`，只有 `reload_plugin()` 可替换。

这两条不是风格约束，是**安全边界**：前者防提示词泄漏，后者防运行中工具面漂移导致模型调用到已卸载的实现。

### 12.4 记忆：默认 7 层，第 8 层要显式开

默认七项开关为 true，`tiered` 直接读 `cfg.memory.tiered_enabled`，默认 false（详见 [十一层总纲 §7](./2026-11-08-eleven-layer-architecture.md) 的逐层证据表）。三库共用 WAL + 5s busy_timeout（`memory/mod.rs:41-67`），解决的是"跨进程写到一半直接失败"而不是"后写覆盖前写"。

### 12.5 审计与账本

- `audit_store` 是独立 `audit.db`，逐行 `prev_hash/hash`，并有禁 UPDATE/DELETE 触发器。
- `usage_events` 持久化 `run_id/session/model/tokens/cache/latency`；`member_id/call_id` 只在实时 trace，不落表。
- `task.receipt` 按会话/时间窗聚合，是局部复核，不是跨端签名回执。

### 12.6 权限与主口令

- core `Actor` 是调用方自报（`rbac/roles.rs`），server 有 `mt_*` 角色校验；两者**未端到端接线**。
- `vault` 用 PBKDF2-HMAC-SHA256 派生 32 字节主密钥，替换本地随机 `model.key`，首启门禁失败即拒绝启动（`vault` 模块头）。

## 13. 功能实现索引

| 功能 | 入口 | 处理 | 持久化 | 前端 |
|---|---|---|---|---|
| 单轮对话 | `chat.send` | `chat.rs:480` → `run_turn` | `sessions.db` | `ChatView` / `useChatSend` |
| 流式工具调用 | `chat.send` + `--tools` | `runtime.rs:1285` 回路 | `tool` 行 | `useChatRpcEventHandlers` |
| 复杂任务自动拆解 | `chat.send` | `plan/runner.rs`，`chat.rs:4483` | `plans/<session>.json` | `PlanRun` 事件 |
| 并行 Bloom | 模式/配置 | `dispatch_bloom` | 事件总线 | `RouterFxStrip` |
| 专家团队 | `team.run` / 编排 | `agent/team.rs`、`dispatch_team` | 团队台账 | `TeamBoardView` |
| 子代理 DAG | `subagent` CLI / RPC | `orchestration` 子代理管理器 | run 台账 | `HarnessView` |
| 技能 | `skills` CLI / `skills.*` | `skills/loader.rs`（6 层、1200 文件上限） | `skills/` 文件树 | `SkillsChannelsHubView` |
| MCP | `mcp` CLI / `mcp.*` | `mcp` + 本轮激活 | `mcp/activation/<session>.jsonl` | `McpView` |
| 会话恢复 | `session` CLI / `sessions.*` | `persistence/session.rs` | 三表 | `SessionsView` |
| 计划审批 | `plan.*` | `plan/approval.rs` | `plans/` | 审批卡片 |
| 定时任务 | `cron.*` / `schedule` | `schedule::runner` | SQLite 台账 | `CronView` |
| 目标续轮 | `goal` CLI / `goal.*` | `goal` 状态机 | 目标库 | `GoalView`（如有） |
| 记忆管理 | `memory.*` | `memory/` 8 层 | 三个 SQLite | `MemoryView` |
| 用量/成本 | `usage.*` | `usage/mod.rs` | `usage_events` | `UsageView` |
| 审计 | `audit_store` | 哈希链 | `audit.db` | 诊断包 |
| 文件 diff | `sessions.fileChanges` | `session_changes` | 活动台账 | `SessionInspectDrawer` |
| 任务回执 | `task.receipt` | `task_receipt.rs` | 聚合查询 | 回执面板 |
| 代码审查 | `review.*` | `review/` 规则集 | 取 `fileChanges` | `ReviewReportView` |
| 小程序 | `miniapp.*` | `miniapp/` 模板 | 生成工程 | `MiniappView` |
| 浏览器操控 | `browser` CLI / RPC | `browser` CDP | 会话 | `BrowserCockpitView` |
| 电脑操控 | `computer_use` 工具 | `tools/computer_use.rs` | 截图/动作 | `ComputerUseView` |
| 设备总线 | `devices.*` | `devices` adapter | 注册表 | `DeviceTwinStage` |
| 游戏 | `games` CLI | `games/` 纯逻辑 | 进程内 | `GamesView` |
| 生成式 UI | `genui` | `genui::validate` | 事件 | 渲染层 |
| 诊断 | `doctor` / `export-diagnostics` | `doctor.rs` / `observability` | 诊断包 | `EngineHealthView` |
| 部署 | `deploy` CLI | `deploy/ssh.rs` / `baota` | 台账 | `OpsView` |
| 插件 | `plugins.*` | `plugins/di.rs` | `plugins/manifests` | `PluginsView` |
| 模型管理 | `model` CLI / `models.*` | `model/selector.rs` | `models.json` | 设置页 |
| 工作台 | 8011 | FastAPI + core_bridge | 核心 SQLite | React SPA |

## 14. 缺口与漂移（只列能复现的）

### 14.1 结构性发布阻塞（沿用 R17）

- 索引严重落后工作树：初始 `git status` 1,528 条未提交改动；导出物缺 Build 意图、网关 501 修复、`activeMode.ts`、pyengine `pythonpath` 等，**clone 必坏**。解除路径仍是"暂存 → 导出验证 → 回退"，不是提交。
- 当前 core 0.2.25，但 `deliverables/installers` 最新只到 0.2.17（10-27），`--strict-installer` 拿不到当前版本证据。

### 14.2 文档与实现漂移（5 处，均可直接改）

| # | 文档写的 | 实际 | 证据 |
|---|---|---|---|
| 1 | `README.md:88` / `:293` "21 subcommands" | **22** | `argv.rs:96-119`、`program.rs:66-103` |
| 2 | `.github/workflows/ci.yml:4` "Five jobs" | **6** 个 job（docs/rust/webui/gui/pyengine/workbench） | ci.yml `jobs:` 段 |
| 3 | `ci.yml:275` "Desktop shell front end (`gui/src`, React + Vite)" | gui 已是**纯壳**，前端在 `webui/` | `gui/src-tauri/lib.rs:1-6` |
| 4 | `docs/agents/07-third-party.md:6` "本机约 121 GB" | 实测 `third_party` **13.2 GB** | 本轮 `Get-ChildItem` 汇总 |
| 5 | `core/src/pyengine/sidecar.rs:5` `-m Marguerite.cli.main` / `:9` `import Marguerite` | 真实是 **`opensquilla`** | 同文件 `:283-285`、`:1625-1632` |

### 14.3 代码热点（不是缺陷，是维护成本）

| 文件 | 行数 | 风险 |
|---|---|---|
| `pyengine/.../engine/agent.py` | 18,939 | 先补 characterization tests 再拆 |
| `core/src/gateway/chat.rs` | 8,376 | 回合状态机与事件桥耦合 |
| `core/src/orchestration/mod.rs` | 8,417 | 形态选择与执行混在一个 impl |
| `gui/src-tauri/src/lib.rs` | 7,167 | 99 个 command 平铺 |
| `core/src/cli/program.rs` | 5,275 | 22 个 handler + 帮助 + 测试同文件 |
| `webui/src/views/ChatView.vue` | 6,369 | 发送/渲染/布局耦合 |
| `pyengine/.../gateway/rpc_sessions.py` | 348 KB | 会话域单文件 |

### 14.4 未决

- `pages.yml` 工作树已删，但 `website/` 与 `--website` 门禁仍在。
- `docs/qa-shots` 被文档称"随仓库发布"，`.gitignore:235` 却整目录忽略。
- `third_party` 里 17 个 `*.plugin.json` + 5 个 `skills/*.yaml` 是本项目产出但不随仓库发布。

## 15. 如何验证这份文档

```powershell
# 1) 路由数与模块数
python -c "import re;s=open('core/src/lib.rs',encoding='utf-8').read();print(len(re.findall(r'^pub mod ',s,re.M)))"
python -c "import re;s=open('core/src/gateway/protocol.rs',encoding='utf-8').read();m=re.search(r'SUPPORTED_METHODS.*?&\[(.*?)\n\];',s,re.S);print(len(re.findall(r'^\s+\"[^\"]+\",',m.group(1),re.M)))"

# 2) 文档门禁（本轮已跑，均 PASS）
python scripts/check-doc-links.py
python scripts/check-doc-cli-drift.py

# 3) 网关与前端
npm --prefix webui run build
cargo build -p marguerite-core
./target/debug/marguerite-core gateway --port 18790
# 浏览器打开 http://127.0.0.1:18790/control/ ，DevTools 观察 /ws 握手

# 4) 权威门禁（本机 PATH 无 bash，需全路径）
& 'C:\Program Files\Git\bin\bash.exe' scripts/verify.sh --pyengine --webui
```

**判定口径**：本文的 `confirmed` 都可以用上面的命令复核；`inferred` / `unknown` 不要当承诺。

---

### 附：一句话总览

Marguerite 当前是**一个 Rust 引擎（79 个模块、22 条 CLI 路由、526 条声明 RPC）+ 四类宿主（CLI/TUI/桌面壳/Web 控制台）+ 两套 Python 运行时（侧车、workbench）+ 一套商业服务端**；所有对话共用 `chat.send → run_turn → Orchestrator → AgentRuntime` 一条主链，所有副作用最终落到 `sessions.db`、`plans/`、`audit.db` 与 `usage_events` 四处；真正的发布阻塞不在功能，而在**索引落后工作树**与**当前版本无安装包**。
