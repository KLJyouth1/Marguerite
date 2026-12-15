# 01 · 整体架构

## 1. 一句话定位

Marguerite 是**终端优先、本地优先的智能体工作台**：一个 Rust 引擎（`marguerite-core`）驱动四个入口（CLI / ratatui TUI / Tauri 桌面壳 / Vue3 Web 控制台），外加一个以子进程方式共存的 Python 侧车（`pyengine`）。网关与 ACP 服务只监听 `127.0.0.1`。

来源：`AGENTS.md:3-5`、`README.md:5-9`、`core/src/gateway/mod.rs:1-11`。

## 2. 顶层组件与职责

| 组件 | 位置 | 语言/技术 | 职责 |
|---|---|---|---|
| 核心引擎 | `core/`（lib + bin `marguerite-core`） | Rust 2021 | CLI 路由、Agent 运行时、模型路由、工具循环、MCP、记忆、护栏、治理、网关、ACP、TUI 引擎 |
| 终端工作台 | `tui/`（bin `marguerite-tui`） | Rust（ratatui 0.28 / crossterm 0.28） | 薄入口：复用 `marguerite_core::tui::{App, WorkbenchApp}`（`tui/src/main.rs:11-37`） |
| 桌面壳 | `gui/src-tauri/`（bin `marguerite-gui`） | Tauri 2 | 纯壳：托盘、悬浮窗、许可、更新、侧车启停；**前端不含源码**（`gui/package.json:12` 的 `verify:no-frontend` 守卫） |
| Web 控制台 | `webui/` | Vue 3.5 + Vite 8 + Pinia + vue-i18n | 唯一前端实现；构建产物 `webui/dist` 由网关同源托管在 `/control/` |
| Python 侧车 | `pyengine/`（包名 `opensquilla` 0.5.2） | Python ≥3.12（Starlette） | 微内核能力（渠道、路由、onboarding、产物验收、迁移等），由 Rust 网关按方法前缀代理 |
| 工作台子项目 | `workbench/`（VERSION 1.1.0） | Python FastAPI + React SPA | 文件智能 + LLM 实验台 + Agent 循环；独立端口 8011；**不是** Rust 引擎的第五个前端 |
| 授权/多租户服务 | `server/`（VERSION 1.0.0） | Python FastAPI | 账号、授权签名（Ed25519）、多租户、计费、ERP MVP、网关中继 |
| 门禁与打包 | `scripts/`、`installer/`、`.github/workflows/` | bash / Python / Node / cmd | 统一闸门 `verify.sh`、打包链、CI |

## 3. 分层（自上而下）

```
入口层    CLI(argv/program) · TUI(ratatui) · Tauri 壳 · Web 控制台(Vue)
            │  CLI/TUI 直接调库；桌面壳与 Web 控制台经网关
接入层    统一网关 core/src/gateway（HTTP 静态托管 + WS JSON-RPC，仅 127.0.0.1:18790）
            │  ACP 薄壳 core/src/serve/acp（仅 127.0.0.1）
编排层    意图 intent → 编排 orchestration → 计划 plan → 目标循环 goal
            │  模式系统 mode（Plan/Agent/Ensemble/Bloom/OmniTranscend）+ Bloom 三段锚定
执行层    Agent 运行时 agent（stream_loop / tool_cycle / subagent / team / turn_checkpoint）
            │  模型层 model（LLMClient / ModelRouter / dual / byok / preflight）
能力层    工具 tools（69 个 .rs）· MCP mcp · 技能 skills · 插件 plugins · 桌面自动化 · 浏览器 CDP · 视觉
质量层    护栏 guard（语法/语义/事实/契约 + repair）· 治理 governance（PlanGate + CompletionGate）
状态层    记忆 memory（9 层开关）· 上下文 context（分页/预算/压缩）· 缓存 cache（三层）· 持久化 persistence
横切      事件总线 events · 可观测 observability · 安全 security/sandbox · 审计 audit_store · 用量 usage
```

## 4. 主数据流（一次 `chat.send`）

1. 前端 `RpcClient`（`webui/src/lib/rpc.ts:205`）经 `ws://<host>/ws` 发 `req` 帧。
2. 网关 `ws_handler`（`core/src/gateway/server.rs:632`）→ `handle_ws`（`:688`）握手校验 token 与 Origin，并 `install_current_ctx`（`:160`）。
3. 方法分派 `dispatch`（`core/src/gateway/methods.rs:935`）→ `dispatch_inner`（`:944`）→ `dispatch_rust`（`:2830`）或代理到 Python 侧车。
4. `chat.send` 落到 `core/src/gateway/chat.rs:480` 的 `send()`：后台 spawn `RealEngine::run_turn_reply`（`core/src/tui/workbench/mod.rs:255`）。
5. 记忆注入：`memory_stable_prefix_with_layers`（`chat.rs:2560`）按 9 层开关并行召回；`session_history_messages`（`chat.rs:3290`）提供感知层。
6. Agent 回合：`run_tool_loop_streaming`（`core/src/agent/stream_loop.rs:314`）产出 `AgentEvent`（`:93`）；工具批次经 `ToolCycle::execute*`（`core/src/agent/tool_cycle.rs:734/741/782`）执行。
7. 工具副作用经 `ToolReliability`（`core/src/tools/reliability.rs:2143`）记账；非幂等写结果未知时返回 `TOOL_OUTCOME_UNKNOWN`（`:68`）。
8. 事件经私有 `EventBus` → 网关总线 → `envelope_to_frame`（`core/src/gateway/events.rs:93`）转成 `session.event.*` 帧，携带递增 `seq`。
9. 回合结束由网关发布唯一一条富 `session.event.done` 收据（`chat.rs:1-13` 的模块头说明）。

## 5. 双引擎路由（Rust ↔ Python）

网关按四张表决定一个方法归谁（均在 `core/src/gateway/methods.rs`）：

| 表 | 行 | 语义 |
|---|---|---|
| `RUST_OWNED_METHODS` | `:169` | Rust 独占，**禁止**代理（如 `artifacts.list`、`review.diff`、`sessions.timeline`、`chat.retry`） |
| `PY_FIRST_METHODS` | `:247` | 侧车在线先走 Python，离线回落 Rust（如 `config.get/patch`、`onboarding.router.configure`） |
| `RUST_FIRST_METHODS` | `:491` | 先问 Rust，Rust 返回 `null` 才继续（如 `rules.*`、`config.plan.*`、`models.profiles.*`、`models.local.*`） |
| `PY_ENGINE_PREFIXES` | `:102` | 命中前缀且不在上表 → 代理到侧车（`channels.`、`router.`、`sessions.`、`artifacts.`、`approvals.` 等） |
| `ASYNC_ONLY_METHODS` | `:344` | 仅异步分派可用（`chat.send`、`chat.retry`、`packs.execute` 等）；同步路径回 `ASYNC_ONLY` 错误（`:4161`） |

错误收口统一走 `guard_retryable`（`:919`）：非幂等写永远不带 `retryable: true`。

## 6. 架构不变量（违反即缺陷）

来自 `docs/agents/03-invariants.md`（原 AGENTS.md §3）与代码：

1. **仅回环**：网关与 ACP 只监听 `127.0.0.1`（`core/src/gateway/mod.rs:7`、`core/src/serve/acp/listener.rs:33`）；无 `0.0.0.0` 代码路径。
2. **离线可运行**：无 API Key 时 `Orchestrator::analyze`（`core/src/orchestration/mod.rs:1597`）走纯规则编排并回显，退出码 0，不伪造模型回答（`core/src/cli/program.rs:225-229`）。
3. **内部可变性范式**：跨 `await` 共享状态用 `Arc<Mutex<T>>`，克隆锁再跨 await。
4. **治理双闭环**：执行前 `PlanGate`（`core/src/governance/mod.rs:176`），产出后 `CompletionGate`（`core/src/governance/completion_gate.rs`）。
5. **CLI 输出契约**：结构化错误走 stderr + 退出码；`--json` 输出 `{ok,data,meta}`（`core/src/cli/output.rs:72-139`）；ASCII 标记、禁 emoji。
6. **路由三处同步**：`cli/argv.rs:96` 的 `SUBCOMMANDS`、`cli/program.rs:66-103` 的 `register`、`program.rs` 的路由计数断言必须一致（`docs/agents/03-invariants.md:11`）。
7. **缓存三层诚实性**：`MultiTierCache`（`core/src/cache/semantic.rs:551`）的 Tier 0 与网关共享同一 `Arc<PrefixCache>`（`with_shared_exact`，`:657`）；工具路径永远 `TierPolicy::ExactOnly`（`:539`），因为近似命中会静默丢弃工具调用。
8. **Bloom 单调扩展**：`AnchorStage::{Anchored → Ptc → Full}`（`core/src/mode/anchoring.rs:24`）只加工具不撤回；插件侧 `guarded_provide` 对已注册 `TypeId` 返回 Err（`core/src/plugins/di.rs:777`）。
9. **禁止全上下文重注入**：`PluginLoader::discover` 扫描 `system_prompt` / `full_context` 字段并把插件名记入 `context_leak_suspects()`（`core/src/plugins/di.rs:598`）。

## 7. 关键横切机制

- **回合断点续跑**：`core/src/agent/turn_checkpoint.rs` 落 `turn_checkpoints`（转录 + 待执行批次 + 副作用序号），带单调 `fence` 的 CAS 写入；恢复时不重放非幂等写。
- **网络恢复**：仅对传输层瞬时故障退避重试（`core/src/agent/network_recovery.rs:58` 的 `is_retryable_provider_error`），鉴权/内容策略/额度错误不等待。
- **工具熔断**：`CircuitBreaker`（`core/src/agent/tool_cycle.rs:340`）按连续错误、60 秒错误率、同参重复检测产出 `CircuitVerdict`（`:313`）。
- **独立调度器**：网关启动即起 `core/src/schedule/runner.rs` 常驻循环（默认 30s 上限轮询，`MARGUERITE_SCHEDULE_TICK_MS` 可覆盖，`:54`），不依赖对话触发。
- **统一脱敏**：任何离开本机的文本必经 `observability::redact::scrub_text`（`core/src/observability/mod.rs:1-17`）。

## 8. 未证实 / 边界

- 本文档未运行任何构建或测试；「主数据流」各步骤来自源码读取与模块头注释，未做运行时取证。
- `docs/architecture.md` 自述「内容由AI生成，仅供参考」（该文件末行），其中的模块清单与 `core/src/lib.rs` 的实际 `pub mod` 列表不完全一致（例如未列 `aris_brain`、`poker`、`devices`、`node`、`brief`、`bot` 等）；**以 `core/src/lib.rs` 为准**。
- 记忆层数在两处口径不同：`core/src/memory/layers.rs:1` 写「7 层记忆 + 1 层知识 + 1 层经验 = 9 层」，`docs/architecture.md:133` 写「7 层 + 1 层经验，共 8 层」。代码侧 `FLOOR_ORDER` 为 9 项（`layers.rs:44`）。
