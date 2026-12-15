//! 网关方法路由与首批实现
//!
//! 方法名对齐 Marguerite 协议（HelloOk `features.methods` 只暴露已实现者）。
//! Phase 2 交付「状态 / 只读」方法族（健康、配置、沙箱、会话、工具目录）；
//! Phase 3 交付「§5.2 Python 方法代理」（channels/router/meta/onboarding/wizard/secrets/memory/search/artifacts 等）：
//! - 若 Python 侧车可用（[`server::py_client`] 返回 Some），转发调用
//! - 否则返回 `NOT_IMPLEMENTED`，UI 层据此 `markMethodUnavailable`
//!
//! 本文件为方法路由分派中心，具体实现分散到各方法族模块（system/config/mode/sandbox/cache/...）。

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use serde_json::{json, Value};

use crate::aris_brain;
use crate::events::{EventBus, EventType};
use crate::gateway::artifacts;
use crate::gateway::assistant;
use crate::gateway::baota;
use crate::gateway::cache;
use crate::gateway::chat;
use crate::gateway::collab;
use crate::gateway::config as gateway_config;
use crate::gateway::desktop;
use crate::gateway::escalation_rpc;
use crate::gateway::fleet;
use crate::gateway::harness_rpc;
use crate::gateway::kb;
use crate::gateway::line as line_rpc;
use crate::gateway::liveness_rpc;
use crate::gateway::llm_profile;
use crate::gateway::local_models;
use crate::gateway::long_running;
use crate::gateway::market;
use crate::gateway::mcp;
use crate::gateway::memory as gateway_memory;
use crate::gateway::mode as gateway_mode;
use crate::gateway::models;
use crate::gateway::native;
use crate::gateway::onboarding;
use crate::gateway::pet as gateway_pet;
use crate::gateway::plugin_status;
use crate::gateway::plugins_rpc;
use crate::gateway::protocol::RpcError;
use crate::gateway::router as gateway_router;
use crate::gateway::sandbox;
use crate::gateway::sandbox_paths;
use crate::gateway::selfevolve;
use crate::gateway::server;
use crate::gateway::sessions;
use crate::gateway::shipped_gate;
use crate::gateway::skills;
use crate::gateway::system;
use crate::gateway::tactics_rpc;
use crate::gateway::team;
use crate::gateway::update;
use crate::gateway::vision;
use crate::gateway::workspace;
use crate::memory::behavior;
use crate::memory::cross_project;

use crate::persistence::config::Config;
use crate::plan;
use crate::pyengine::client::PyGatewayClient;
use crate::sandbox::policy_store;

// 桌面自动化（Epic C）：启动 / 动作 / 录制 / 闸门。仅类型导入，COM 实现隔离在
// `desktop_automation::com`（cfg(windows)），非 Windows 下 AppRegistry 不注册 WpsPpt。
// 注：desktop:: 模块已接管方法实现，这里仅保留少量辅助类型给其余方法族复用。

/// AI 最近一次活动时间戳（毫秒）：chat.send 时标记，供 `pet.status` 判定「工作中」态
static LAST_AGENT_ACTIVITY_MS: AtomicI64 = AtomicI64::new(0);

/// 毫秒时间戳 → RFC3339（`cron.list` 的 `next_run` 主字段）。
fn ms_to_rfc3339(ms: i64) -> Value {
    match chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms) {
        Some(dt) => Value::String(dt.to_rfc3339()),
        None => Value::Null,
    }
}

fn now_ms_i64() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn mark_agent_active() {
    LAST_AGENT_ACTIVITY_MS.store(now_ms_i64(), Ordering::Relaxed);
}

/// 最近 60 秒内是否有 AI 活动（桌宠据此切「工作中」态）
fn agent_is_running() -> bool {
    now_ms_i64() - LAST_AGENT_ACTIVITY_MS.load(Ordering::Relaxed) < 60_000
}

/// §5.2 Python 方法前缀（命中任一前缀，转发到 py_client 调用）
static PY_ENGINE_PREFIXES: &[&str] = &[
    "channels.",
    "router.",
    "routing.",
    "models.routing.",
    "meta.",
    "onboarding.",
    "wizard.",
    "secrets.",
    "memory.dream",
    "memory.import.",
    "memory.repair.",
    "search.",
    // PY-01：会话流方法（`sessions.messages.unsubscribe` 等）在 Python 侧车有真实
    // 处理器；前缀必须列入 → 否则侧车离线时退订落到 NOT_IMPLEMENTED，重连后消息重复。
    // 只补前缀；Rust 已有实现的 `sessions.*` 必须同时进 RUST_FIRST_METHODS，
    // 否则会被整体路由到侧车，离线时反而更不可用。
    "sessions.",
    "artifacts.",
    // 产物验收与回炉：检查器与报告都在 Python 侧车（Playwright / python-pptx 都在那边），
    // 必须整组代理，否则前端拿到 METHOD_NOT_FOUND 就只能显示空白面板。
    "artifact.acceptance.",
    "migration.",
    "models.list",
    "models.",
    "approvals.",
    "exec.approval.",
    // 复数族只有 pyengine 处理器、没有前缀（单数/复数差一个 s 就是死路）。
    // Rust 侧 `plugin.approval.status` 在 dispatch_rust 内优先命中，不受影响。
    "exec.approvals.",
    "plugin.approval.",
    "proposals.",
    "uploads.",
    "diagnostics.",
    "logs.",
    "commands.",
    "bundle.",
    // P0 契约补齐：exec.proposals.* / chat.clarify_* / providers.* 转发到 Python 侧车
    "exec.proposals.",
    "chat.clarify",
    "providers.",
];

fn is_python_method(method: &str) -> bool {
    // Rust 独占的方法优先判定，见 [`RUST_OWNED_METHODS`] 的说明。
    if RUST_OWNED_METHODS.contains(&method) {
        return false;
    }
    PY_ENGINE_PREFIXES.iter().any(|pre| method.starts_with(pre))
}

/// **Rust 独占**（禁止代理到 Python 侧车）的方法。
///
/// # 为什么需要（实测根因，2026-10-09）
///
/// `PY_ENGINE_PREFIXES` 含 `"artifacts."`，于是 `artifacts.list` 会被**代理到 Python 侧车**；
/// 而产物实际登记在 **Rust** 侧（`write_file` → `tools::file_change::record_artifact`）。
/// 两侧各有一份产物库 ⇒ **写入与读取不同源**：
/// - Rust 日志明确「登记产物 session=<会话键>」（键正确）；
/// - `artifacts.get` 走 Rust（Python 未实现该动作 → 回落）→ **查得到**；
/// - `artifacts.list` 被 Python 抢先应答 → 返回它自己的**空列表**，字段形状也不同
///   （`page_size`/`total_count`/`newest_cursor` 而非 Rust 的 `next_cursor`）。
///
/// 结果：**磁盘已有产物、右栏永远空态**。
///
/// 这与 `config.*` 的既有教训同源（注释见上）：**读链路必须与写链路同源**。
/// 同步分派路径早已是 Rust 实现（见 `dispatch` 内 `artifacts.list` 的注释），
/// 异步路径却仍先代理 —— 两条路径数据源不一致本身就是缺陷。
///
/// 只列**当前确认由 Rust 独占**的动作；`artifacts.edit_inline` / `open_in_system` /
/// `register` 等仍按原样走前缀判定，不在本表内。
static RUST_OWNED_METHODS: &[&str] = &[
    // 产物列表：读写必须同源（登记在 Rust）。见上方说明。
    "artifacts.list",
    // 模型配置文件路径：Rust 独占（无 Python 侧实现）。它命中 `models.` 前缀，若不登记会
    // 被 check-rpc-contract 的双实现守卫判为"新增双实现"——而它本就只该由 Rust 回答，
    // 因为路径真值来自 Rust 的 Config::config_dir()。
    "models.config_path",
    "models.config_drift",
    "models.config_drift.resolve",
    "models.access.validate",
    "models.access.save",
    // 接入探针：真实发一次最小请求（含模态/工具/缓存/思考档矩阵），
    // 必须只由 Rust 回答，禁止代理到 Python 侧车。
    "models.access.probe",
    // 澄清问卷：RPC 面由 Rust 独占（`gateway/clarify.rs`）。它命中 `chat.` 前缀，不登记会
    // 被双实现守卫判为「新增双实现」。注意：独占的是**RPC 面**——模块内部在「本地无队列」
    // 时仍会显式转发侧车（forward-on-miss），那是实现细节，不经过通用代理。
    "chat.clarify",
    "chat.clarify_submit",
    // 重试真正重新执行失败轮次：语义与 chat.send 的「按 clientRequestId 重放」相反，
    // 侧车没有对应实现；不登记会被 `chat.` 前缀判成双实现并代理到侧车。
    "chat.retry",
    // ── 线 A / 线 C（2026-11-01 增量）────────────────────────────────────
    // 这批方法由 Rust **独占**：数据源分别是 Rust 进程内的文件变更台账
    // （`tools::file_change`）与会话运行态（`gateway/chat::running_sessions`），
    // 侧车没有、也不该有第二份 —— 登记在此是为了让「新增双实现」守卫显式看到
    // 我们的选择是「同源」而不是「委托」。
    "review.diff",
    "review.applyFix",
    // base-branch 审查：Rust 独占（git 是唯一数据源，侧车没有第二份）。
    "review.baseBranch",
    // 会话时间轴 / 范围回退：数据源在 Rust 进程内（sessions.db + 台账 + 事件总线），
    // 侧车没有第二份；登记为 Rust 独占，避免双实现守卫误判。
    "sessions.timeline",
    "sessions.timeline.revert",
    // 运行中插话：真实活动 turn 的运行态在 **Rust 进程内**（`chat.rs::runtimes()` 的
    // tasks / steered_seen，`chat.send` 在 Rust 侧起 turn）。Python 侧车虽有同名
    // 处理器（`rpc_sessions.py`），但它排的是另一个进程的队列；代理过去会把插话投给
    // 没有活动 turn 的进程。故登记为 Rust 独占（禁止代理）。
    "sessions.steer.v2",
    "taskBall.status",
    "taskBall.show",
    "taskBall.hide",
    "taskBall.focusConversation",
    "taskBall.createTask",
    "taskBall.openResult",
    // M2 五段契约诊断：数据源是 Rust 进程内灰度状态（`gateway::prompt_experiment`），
    // 侧车没有第二份；登记为 Rust 独占，避免双实现守卫误判。
    "prompt.contract.report",
    // 统一能量预算台账：数据源是 Rust 进程内 `agent::energy_budget`，
    // token/工具/步数/时长与固定、边际、后台分类只此一份。
    "budget.energy.report",
    // ── 自定义服务商（多实例）+ 真实连接验证 ─────────────────────────────
    // 数据源是 Rust 的 `custom_providers.json` / models.json，侧车没有第二份；
    // `providers.` 命中 Python 代理前缀，必须显式登记为 Rust 独占，否则
    // check-rpc-contract 会判「新增双实现」，运行时也会被代理到侧车。
    "providers.custom.list",
    "providers.custom.upsert",
    "providers.custom.remove",
    "providers.custom.setEnabled",
    "providers.validate",
    "providers.validate.cancel",
    // 对话式剪辑：状态与回退都读同一个工作区项目文件；没有 Python 侧实现，
    // 登记为 Rust 独占以免被通用代理抢答出第二份状态。
    "media.edit.state",
    "media.edit.rollback",
];

/// Python 优先的方法（读写对称）：双引擎（侧车在线）模式下先代理 Python，
/// 侧车离线时回退 Rust 实现（config.get 精简实现）或 NOT_IMPLEMENTED（config.patch.*）。
///
/// 背景（修复：设置页开关保存后自动回弹）：
/// webui 设置页保存走 `config.patch.safe`（Rust 未实现 → 代理 Python，写入
/// Marguerite 完整配置），保存后 `loadData()` 读 `config.get`。若 `config.get`
/// 由 Rust 精简实现拦截（只返回 model/mcp/memory/skills/log），则
/// `privacy` / `naming` / `memory.auto_capture_enabled` 等字段全部缺失，
/// 表单被默认值重建 → 开关视觉上自动回弹。因此 `config.*` 读链路必须与写链路
/// 走同一数据源（侧车在线时都代理 Python）。
static PY_FIRST_METHODS: &[&str] = &[
    "config.get",
    "config.effective",
    "config.patch",
    "config.patch.safe",
    // 以下 3 个若只列入 RUST_FIRST_METHODS，Rust 的降级实现会**恒抢答**，
    // Python 侧更完整的真实现永不执行，用户看到「恒空」等确定缺陷。
    // 它们同在 PY_ENGINE_PREFIXES 内，故必须列 PY_FIRST：在线走 Python（真源），
    // 离线自动落回 RUST_FIRST 的 Rust 实现（语义自然降级，离线行为保持不变）。
    //
    // ⚠️ 刻意**不含** `onboarding.status`（虽同属被遮蔽族）：A/B 变异实测证明
    // 把它改列 PY_FIRST 会让隔离环境（全新 config）的引导遮罩重现并遮挡全部交互，
    // 导致 webui e2e 从 95 passed 掉到 46 passed（-49）。该方法的 Python 与 Rust
    // 应答形状存在差异（`sectionDetails`/`sections` 等），**需要先做形状对齐与产品
    // 意图确认**，不能简单翻转优先级 —— 见文档 §13。它保持 RUST_FIRST 不变。
    "onboarding.catalog",
    // 路由 / 融合配置：Python 侧车写的是它真正消费的 `squilla_router.*` /
    // `llm_ensemble.*`（TOML），Rust 的 `onboarding_*_configure` 只写 YAML 镜像。
    // 在线时必须让真实现应答，否则「保存成功」而侧车回合永远读到旧值。
    // 离线自动落回下方 RUST_FIRST 的镜像实现（离线行为保持不变）。
    "onboarding.router.configure",
    "onboarding.ensemble.configure",
    "router.selflearning.status",
    "providers.status",
];

/// 解析前端 cron.create/update params 中的 trigger 字段。
///
/// 支持三种格式（对齐 schedule::ReminderTrigger）：
/// - `{ "trigger": { "kind": "after", "seconds": 600 } }`
/// - `{ "trigger": { "kind": "at", "ts_ms": 1234567890000 } }`
/// - `{ "trigger": { "kind": "every", "interval_seconds": 3600 } }`
fn parse_cron_trigger(params: &Value) -> Result<crate::schedule::ReminderTrigger, String> {
    let trigger = params.get("trigger").ok_or("missing trigger field")?;
    let kind = trigger.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "after" => {
            let seconds = trigger
                .get("seconds")
                .and_then(Value::as_u64)
                .ok_or("missing seconds for after trigger")?;
            Ok(crate::schedule::ReminderTrigger::After { seconds })
        }
        "at" => {
            let ts_ms = trigger
                .get("ts_ms")
                .and_then(Value::as_i64)
                .ok_or("missing ts_ms for at trigger")?;
            Ok(crate::schedule::ReminderTrigger::At { ts_ms })
        }
        "every" => {
            let interval_seconds = trigger
                .get("interval_seconds")
                .and_then(Value::as_u64)
                .ok_or("missing interval_seconds for every trigger")?;
            Ok(crate::schedule::ReminderTrigger::Every { interval_seconds })
        }
        _ => Err(format!("unknown trigger kind: {kind}")),
    }
}

/// 网关上下文（每个网关进程一份，跨连接共享）
///
/// `Clone` 是断连修复的基础：WS 循环把慢方法的 dispatch 丢到独立任务执行，
/// 每个任务需要自己一份上下文（详见 `gateway::server::handle_ws`）。
#[derive(Clone)]
pub struct GatewayContext {
    pub config: Config,
    pub token: String,
    pub started_at: Instant,
    /// 网关共享事件总线（Bloom 会话事件经它回流所有 WS 客户端）
    pub bus: Arc<EventBus>,
}

/// 进程级"当前网关上下文"：只给**工具面**转调既有 RPC 处理函数用。
///
/// 为什么需要：`dispatch` 的签名要求 `&GatewayContext`，而工具在网关进程内执行
/// （chat 回合、cron 触发、后台 run）。没有这个入口，每个工具都得自己读配置、
/// 另造一份上下文，那就成了第二套业务逻辑——正是本次改造要避免的事。
///
/// 安装点在 `server::handle_ws` 握手拿到 token 之后；测试与离线场景没安装时，
/// 工具必须如实返回 `NO_GATEWAY_CONTEXT`，不得假装成功。
static CURRENT_CTX: std::sync::RwLock<Option<GatewayContext>> = std::sync::RwLock::new(None);

/// 安装当前网关上下文（幂等，后装覆盖先装；网关重启不会留下旧配置）。
pub fn install_current_ctx(ctx: &GatewayContext) {
    if let Ok(mut slot) = CURRENT_CTX.write() {
        *slot = Some(ctx.clone());
    }
}

/// 取当前网关上下文；未安装时返回 `None`（调用方须如实报错）。
pub fn current_ctx() -> Option<GatewayContext> {
    CURRENT_CTX.read().ok().and_then(|slot| slot.clone())
}

/// 仅异步分派的方法（`dispatch_sync` 与 SUPPORTED_METHODS 子集测试需跳过）
pub(crate) const ASYNC_ONLY_METHODS: &[&str] = &[
    // 能力包执行：起 ffmpeg / python 子进程（阻塞 IO，最长 300s），
    // 同步 dispatch 无阻塞线程池，故只在异步分支（spawn_blocking）实现。
    "packs.execute",
    "chat.send",
    // 重试执行体需要后台任务 + 事件流（与 chat.send 同源），只能走异步分派。
    "chat.retry",
    "chat.abort",
    // 知识卡云端编译要等待模型响应；同步路径明确返回 ASYNC_ONLY。
    "kb.cards.compile",
    "skills.install",
    "sandbox.policy.update",
    "context.compact",
    // 停用 MCP 服务器要 await 子进程回收 / 宿主关闭，同步分派无法完成。
    "mcp.servers.setEnabled",
    "plans.implement",
    // 断点续跑会在后台继续打模型（步骤执行），必须走异步分支。
    "plans.resume",
    // 并行子任务 v19 真执行化：有 LLM Key 时后台有界并发真执行（Orchestrator），
    // 离线回退确定性标记（simulated=true 如实声明）；IO/LLM 均走 async 分支。
    "plans.parallel.run",
    "agents.create",
    "agents.update",
    "agents.delete",
    // 编队真实执行会等待模型与节点审批，只能异步。
    "formation.run",
    // 编队编译与 run 共用同一组参数解析（且不做同步 dispatch 的重复实现）。
    "formation.compile",
    // 群聊四方法只由异步 dispatch 提供一份实现（确定性调度，无模型往返），
    // 同步路径诚实回 ASYNC_ONLY，避免两处实现漂移。
    "group.create",
    "group.list",
    "group.turn",
    "group.close",
    "mode.switch",
    // 引导服务商连通性探测：真实 HTTP 请求（onboarding_provider_probe，
    // 带 15s 超时），只能由异步 dispatch 提供；dispatch_sync 无网络 I/O 能力，
    // 故归入 async-only，由 test_supported_methods_subset_of_dispatch 跳过同步校验。
    // 该能力已在异步 dispatch（RUST_FIRST_METHODS 分支）中实现并对外可达。
    "onboarding.provider.probe",
    // 内置浏览器 RPC 直通（browser.open 等为 IO 操作，走 async 分支；status 为同步）
    "browser.open",
    "browser.navigate",
    "browser.evaluate",
    "browser.screenshot",
    "browser.a11y",
    "browser.click",
    "browser.close",
    // MCP 服务器探测：真实 HTTP 连接 + 工具拉取（async-only）
    "mcp.servers.probe",
    // MCP 工具清单聚合：需真实连接各服务器拉取工具（async-only）
    "mcp.tools.list",
    // SSH 连接探测 / 远程执行：真实 ssh CLI（async-only）
    "collab.ssh.probe",
    "collab.ssh.exec",
    // 目录浏览 / 选择 / 新建（pick 为 async 子进程对话框；list/create-directory
    // 虽为 std::fs 同步操作，但统一在 async dispatch 中提供，避免 sync/async 双份实现）
    "sandbox.path.pick",
    "sandbox.path.list",
    "sandbox.path.create-directory",
    // 文件名搜索（Ctrl+P 快速打开）：有界遍历 + spawn_blocking，仅异步 dispatch 可达
    "sandbox.path.search",
    // 电脑操控（W6.5）：控件树 / 动作 / 窗口枚举都是**阻塞** COM/UIA 调用
    // （单次最长 UIA_CALL_TIMEOUT=10s）。留在 dispatch_rust（同步路径）会占住
    // tokio worker 线程、卡住同一运行时的其它 WS RPC；故统一走异步 dispatch +
    // spawn_blocking（与 sandbox.path.search 同一范式），sync 路径明确回 ASYNC_ONLY。
    "desktop.a11y",
    "desktop.action",
    "desktop.windows",
    // 电脑操控：computer_use.action 是 async-only（await 真实屏幕感知/键鼠控制），
    // 仅异步 dispatch 可达；dispatch_sync 无 async 能力，故归入 async-only，
    // 由 test_supported_methods_subset_of_dispatch 跳过同步校验（客户端走 WS 异步 RPC）。
    "computer_use.action",
    // 插件原生加载（MCP 子进程）：spawn/管道读写必须 await，sync 路径不可用
    "plugins.mcp.start",
    "plugins.mcp.stop",
    "plugins.mcp.list",
    "plugins.mcp.call",
    // modlens 视觉取证为 async（await 视觉模型），仅异步 dispatch 可达
    "modlens.analyze",
    // 专家团队并行 spawn（Team::run，真实成员产出 + lead 综合；async-only）
    "team.run",
    // 蜂群后台化（long_running 台账挂载，async-only）
    "team.run.background",
    // 模型路由读写：仅在异步 dispatch 注册（set 需 await 持久化；get 与之成对，
    // 不做 sync/async 双份实现），dispatch_sync 不可达 → async-only。
    "models.routing.get",
    "models.routing.set",
    // 沙箱终端 PTY：spawn/input/kill 需 await 子进程 IO（read/list 为同步，
    // 已在 dispatch_rust 提供，故不在此列）。
    "sandbox.terminal.spawn",
    "sandbox.terminal.input",
    "sandbox.terminal.kill",
    // 工作区快照 / 恢复：tar+zstd 是阻塞 IO，provider 用 spawn_blocking；
    // 只在异步 dispatch 提供，避免 sync 路径自建 runtime / block_on。
    "sandbox.snapshot.create",
    "sandbox.snapshot.restore",
    // 实时 Ollama 枚举 / 部署：真实 HTTP（GET /api/tags，3s 超时），只能由异步
    // dispatch 提供；dispatch_sync 无网络 I/O 能力。deploy 的档案写入/激活走同步路径，
    // 但因前置枚举是 async，整个方法归 async-only。
    "models.local.deploy",
    "models.local.ollama",
    "models.local.ollama.deploy",
    // 接入探针：真实 HTTP（可能多轮：文本 → 工具/缓存/思考档/各模态），
    // 必须走异步 dispatch；同步路径返回 ASYNC_ONLY。
    "models.access.probe",
    // 对话编排统一入口（P2·E）：single/subagent/team/expert/swarm 分发走 async
    // （subagent spawn、team.run、team.run.background 均需 async 上下文）
    "orchestrate.run",
    // 对话产线派单：阶段串行执行、每阶段打模型，与 orchestrate.run 同一族；
    // 其余 `line.*` 都是只读预演，走同步分派。
    "line.run",
    // 编排终态对账：返回每会话最后一条进度帧（断线/丢帧后由前端拉取纠正状态）
    "orchestration.status",
    // 会话实时快照 / 延迟水合：在线走侧车（Rust 无流缓冲），离线返回诚实降级；
    // 二者都需要 read py_client()，只在异步 dispatch 提供，单点实现（W2.1）。
    "sessions.messages.snapshot",
    "sessions.messages.hydrate",
    // 侧车专属写能力（daemon-pause 清除 / operator.admin 依赖安装）：Rust 侧
    // 已删除假成功实现，只经异步代理可达；离线时 NOT_IMPLEMENTED（W2.2/W2.3）。
    "sandbox.resume",
    "skills.deps.install",
    // 自定义服务商读写 + 真实 HTTP 连接验证：只在异步 dispatch 实现，
    // sync 路径返回 ASYNC_ONLY（与 onboarding.provider.probe 同款）。
    "providers.custom.list",
    "providers.custom.upsert",
    "providers.custom.remove",
    "providers.custom.setEnabled",
    "providers.validate",
    "providers.validate.cancel",
    // 对话式剪辑回退：要跑真实 ffmpeg（concat copy / 缺失段重渲），必须
    // spawn_blocking，放在异步 dispatch；状态查询是纯读盘，留在同步路径。
    "media.edit.rollback",
    // 插件市场真实安装（P1-05）：索引拉取 + 工件下载 + sha256 校验都是网络 IO，
    // 只能由异步 dispatch 提供；sync 路径明确回 ASYNC_ONLY。
    "market.install",
    "market.install.batch",
    // 任务简报（#19）：distill 要跑一次模型往返、confirmRun 要派生计划链长任务，
    // 同步路径没有这个能力；同族七个方法统一 async-only 单实现（见 gateway/brief_rpc），
    // 同步路径诚实回 ASYNC_ONLY，不留第二份实现制造漂移。
    "brief.distill",
    "brief.get",
    "brief.update",
    "brief.confirmRun",
    "briefProfile.list",
    "briefProfile.save",
    "briefProfile.remove",
    // 记忆生命周期维护：`run_once` 打开 memory.db 并扫全表，是阻塞 IO，必须
    // spawn_blocking 离开 tokio worker；同步 dispatch 无阻塞线程池，故只在异步分支实现。
    "memory.lifecycle.maintain",
];

/// Rust 实现优先的方法：即使命中 Python 前缀，也先走 Rust 实现。
///
/// ⚠️ `channels.status / pairings` **不在此表**：渠道适配器只有 Python 侧车持有，
/// 列在这里会让 Rust 的空台账桩恒抢答（审计 AUD-02，2026-11-02 运行时实测：
/// 侧车已连上仍回 `degradedReason: sidecar_unavailable`）。它们改由异步 dispatch
/// 的「侧车优先、真不可用才回降级台账」分支处理。
static RUST_FIRST_METHODS: &[&str] = &[
    // 用户规则：文件在本地 config_dir，侧车没有对应实现；走 Rust 才不会「读到 A 改到 B」。
    "rules.list",
    "rules.get",
    "rules.save",
    "rules.delete",
    // 引用候选依赖会话绑定的项目根与本地 sessions.db，侧车无此语义。
    "context.references",
    // 外部会话引用包与 raw/redacted 授权只由 Rust 内容寻址存储裁决。
    "session_refs.import",
    "session_refs.get",
    "session_refs.list",
    "session_refs.update",
    "session_refs.redact",
    "session_refs.authorize",
    "session_refs.materialize",
    "session_refs.parse",
    "session_refs.importContent",
    "session_refs.formats",
    "session_refs.validate",
    "session_refs.scan",
    "session_refs.render",
    // 计划执行配置（写 `~/.marguerite/config.yaml`）：必须 Rust-first —— 否则侧车在线时
    // 设置页的「计划审批」开关会写进 Python 的 config.toml，而 Rust 计划执行器读的是
    // config.yaml，用户看到「已开启」但执行时根本没有闸门（静默失效）。
    "config.plan.get",
    "config.plan.set",
    "router.decision",
    // 自学习状态（Rust 离线基线：显示 enabled/gate/样本占位；真训练由
    // Python 侧车 + dream cadence 推进；Rust 版本不报 NOT_IMPLEMENTED，
    // 让「高级选项 › 记忆与自学习」组 UI 可用）
    "router.selflearning.status",
    // 模型档案（Rust models.json / ModelSelector）：即使命中 models 前缀也先走 Rust，
    // 让 WebUI 在侧车离线时也能列出/切换 Anthropic/OpenAI/DeepSeek 种子与用户档案。
    "models.profiles.list",
    "models.config_drift",
    "models.config_drift.resolve",
    "models.profiles.set_active",
    "models.profiles.set_copilot",
    "models.profiles.add",
    "models.profiles.probe",
    "models.profiles.remove",
    // 多模态能力声明（用户勾选/自定义端点/输入输出参数）
    "models.profiles.set_capabilities",
    "models.access.validate",
    "models.access.save",
    "models.access.probe",
    "model.deepseek.render",
    "model.deepseek.parse",
    "model.tokenizer.status",
    // 本地模型中心（Rust 原生：聚合目录 + 智能推荐 + 部署/启停台账），同样命中 models. 前缀
    "models.local.catalog",
    "models.local.recommend",
    "models.local.download",
    "models.local.deploy",
    "models.local.start",
    "models.local.stop",
    "models.local.remove",
    "models.local.status",
    "models.local.system",
    "models.local.finetune",
    "models.local.finetune.list",
    "models.local.finetune.cancel",
    // 实时 Ollama 枚举 / 一键部署：Rust 原生（打 localhost:11434/api/tags + 写 models.json），
    // 命中 models. 前缀时先走 Rust，不被代理到侧车（侧车无此方法会 NOT_IMPLEMENTED）。
    "models.local.ollama",
    "models.local.ollama.deploy",
    // shipped gate 六要素校验（开源权重「宣布 ≠ 可部署」）
    "models.gate.check",
    "mcp.servers.list",
    // 宿主运行态（pid / initializeCount / ready / lastError）：只读宿主内存，纯同步。
    "mcp.servers.status",
    "mcp.servers.add",
    "mcp.servers.update",
    "mcp.servers.remove",
    // 启停要真正停进程/关宿主（async），必须由 Rust 独占处理
    "mcp.servers.setEnabled",
    // MCP 工具清单：命中 mcp. 前缀时也先走 Rust（Python 侧车无此方法，代理过去会
    // 得 NOT_IMPLEMENTED，前端的工具来源徽标就永远亮不起来）
    "mcp.tools.list",
    // 插件覆盖率 / 热启停：Rust 原生（plugins. 非 Python 代理前缀；显式列入防未来前缀扩张）
    "plugins.coverage",
    "plugins.setEnabled",
    "plugins.reload",
    // 插件原生加载（MCP 子进程）：长驻进程 + 超时，必须由 Rust 原生处理
    "plugins.mcp.start",
    "plugins.mcp.stop",
    "plugins.mcp.list",
    "plugins.mcp.call",
    // 工具面 patch 层（热启停）：命中 tools. 前缀时也必须先走 Rust——Python 侧车
    // 没有工具补丁概念，代理过去会得到 NOT_IMPLEMENTED，前端开关就变成摆设。
    "tools.patch.get",
    "tools.patch.set",
    // 沙箱策略：Rust 确定性实现，避免 Python 侧车慢响应阻塞 WS 事件循环。
    // `sessions.messages.snapshot/hydrate` 不在此列：Rust 没有实时流缓冲，
    // 只提供「离线诚实降级」，在线时必须由侧车的真实实现应答（见 async dispatch）。
    "sandbox.policy.get",
    "sandbox.policy.defaults",
    "sandbox.policy.update",
    "sandbox.run_mode.preference.get",
    "sandbox.run_mode.preference.set",
    "sandbox.capability.status",
    "sandbox.provider.capabilities",
    // 快照 / 恢复生产入口：命中 sandbox. 前缀时也必须走 Rust（Python 侧车没有
    // 这套 provider/快照语义），否则前端/CLI 调用会被代理成 NOT_IMPLEMENTED。
    "sandbox.snapshot.create",
    "sandbox.snapshot.restore",
    "sandbox.setup.status",
    // 项目树上下文菜单：重命名 / 删除 / 在文件管理器中定位必须走 Rust
    // （Python 侧车没有这些实现，代理过去只会 NOT_IMPLEMENTED）
    "workspace.file.rename",
    "workspace.file.delete",
    "workspace.file.reveal",
    // 上下文管理 / 压缩（Rust 确定性实现，离线可用；compact 走 async LLM 分支）
    "context.status",
    "context.rollback",
    // 跨项目会话记忆（检索本机 AI 工具记忆目录；B3 升级：向量语义 + 渐进披露 + 行为捕获）
    "memory.cross_project.search",
    "memory.cross_project.expand",
    "memory.behavior.list",
    "memory.behavior.summary",
    // 元智能体自迭代闭环（selfevolve.*）：监控 / 诊断 / 规划 / 沙箱裁决 / 版本闭环。
    // 与既有 `meta.*`（Python 侧车方法族）语义不同，故不复用该前缀。
    "selfevolve.status",
    "selfevolve.signals",
    "selfevolve.analyze",
    "selfevolve.history",
    "selfevolve.sweep",
    "selfevolve.cycle",
    "selfevolve.approve",
    "selfevolve.reject",
    "selfevolve.promote",
    "selfevolve.rollback",
    // 联想记忆网络（突触图）状态：真实计数 + 隐私安全的 top 边（哈希 id + 权重）
    "memory.synapse.status",
    // 记忆楼层开关（8 层）：输入框旁弹窗的读写面，必须走 Rust 侧（配置在 config.yaml）
    "memory.layers.switches.get",
    "memory.layers.switches.set",
    // 任务拆解规划（长难复杂任务自动拆解）
    "plans.analyze",
    "plans.create",
    "plans.list",
    "plans.run",
    "plans.cancel",
    "plans.implement",
    "plans.revise",
    "plans.setMode",
    // 规划升级（B4）：执行前清单 / 动态重规划（并行子任务 plans.parallel.run
    // v19 真执行化后走 async 分支，见 ASYNC_ONLY_METHODS）
    "plans.checklist",
    "plans.run.advance",
    "plans.replan",
    // 断点续跑：从步骤检查点恢复已中断的 run（plans.implement 会自动复用可续跑 run）
    "plans.resume",
    // 回滚到上一修订（不物理删除；当前修订标 superseded）
    "plans.rollback",
    // 长时任务（Bloom 长续航：心跳 / 检查点 / 暂停 / 续跑）
    "long_running.list",
    "long_running.pause",
    "long_running.resume",
    "long_running.checkpoint",
    // 沙箱交互式终端（常驻 shell：spawn / input / read / kill / list）
    "sandbox.terminal.spawn",
    "sandbox.terminal.input",
    "sandbox.terminal.read",
    "sandbox.terminal.kill",
    "sandbox.terminal.list",
    // P1 补齐：以下方法在 Python 侧车离线时必须有 Rust 回退（否则前端模型选择器/
    // MCP 面板空白、无法建删/查会话）。Rust 回退实现与在线路径数据源一致。
    "models.list",
    "sessions.create",
    "sessions.delete",
    "sessions.get",
    // 会话可移植性：导出/分享/导入必须走 Rust（Python 侧车无此实现）
    "sessions.export",
    "sessions.import",
    // 任务复盘：Python 侧车没有 sessions.db 聚合实现
    "sessions.insights",
    // 文件改动 + 可渲染 diff（代码评审视图数据源；侧车无此台账）
    "sessions.fileChanges",
    // 会话执行时间轴与范围回退：数据源是 sessions.db / 文件台账 / 事件总线，
    // 侧车没有第二份，且范围回退必须由持有真实 before 正文的进程执行。
    "sessions.timeline",
    "sessions.timeline.revert",
    // PY-01：`sessions.` 前缀启用后，以下 Rust 已有实现的方法必须显式 Rust-first，
    // 否则在线会被代理到侧车（数据源不同），离线会退化成 SIDECAR_UNAVAILABLE。
    "sessions.list",
    "sessions.messages.subscribe",
    "sessions.fork",
    "sessions.forkThroughTurn",
    "sessions.resume",
    "sessions.replay",
    // 团队成员实时动向（团队看板数据源；纯 Rust 编排投影）
    "team.members",
    // 治理/编队事件台账（纯 Rust 进程内，侧车无此数据）
    "governance.events",
    // 交付回执：跨 sessions.db / 文件改动台账 / 产物台账 / harness 台账聚合，侧车无实现
    "task.receipt",
    // P0-5 项目现状总览：Rust 原生实现（文件层），侧车无实现
    "bigPicture.get",
    "bigPicture.apply",
    "bigPicture.ensure",
    // v3：设置页服务商档案保存/激活/移除（缺实现会让
    // webui「无法保存模型及路由配置」）
    "onboarding.llmProfile.upsert",
    "onboarding.llmProfile.activate",
    "onboarding.llmProfile.active.remove",
    // 引导目录 / 状态（Rust 离线回退：侧车不可用时返回内置 provider 目录与最小状态，
    // 让设置页 / 渠道编辑器在无 Python 侧车时仍可渲染）
    "onboarding.catalog",
    "onboarding.status",
    // 在线时由 PY_FIRST 交给侧车真实现；这里保留离线镜像写入（YAML 供 Rust 引擎读）。
    "onboarding.router.configure",
    "onboarding.ensemble.configure",
    "onboarding.provider.probe",
    "onboarding.provider.configure",
    "agent.profile.auto",
    // 主智能体能力自检：读的是本进程的真实注册表与编译期内联的人设，
    // 侧车没有对应语义 —— 必须 Rust-first，否则侧车在线时会回 NOT_IMPLEMENTED。
    "agent.selfcheck",
    // 稀疏激活能力路由（Rust 进程内决策台账；侧车没有对应语义）
    "capability.router.report",
    "capability.router.usage",
    // 智能体与专家中心（agents.list / experts.list / mode.spec 真实数据）
    "agents.list",
    "experts.list",
    // 产物台账（Epic A）：artifacts.get/register/open_in_system/edit_inline 由 Rust 实现，
    // 不代理 Python 侧车（侧车未实现这些方法，会被误判 NOT_IMPLEMENTED）。
    "artifacts.get",
    "artifacts.register",
    "artifacts.open_in_system",
    "artifacts.edit_inline",
    // ── 原生功能（Game Hall / 知识图谱 / 鲸鱼娘 / 用量日聚合）──
    "usage.daily",
    "kb.graph.view",
    "kb.graph.related",
    // 混合检索（BM25 + 向量 RRF；向量后端按需启用，engine 字段诚实回报）
    "kb.search.hybrid",
    // Repo Wiki 生成（纯 Rust：codeintel + PageStore；侧车无对应语义，必须 Rust-first）
    "kb.wiki.generate",
    // 证据回读与 L1 编译卡：与 BM25 索引同一份 Rust 存储，禁止侧车另建第二真相源。
    "kb.evidence.get",
    "kb.cards.list",
    "kb.cards.lint",
    "kb.cards.compile",
    // 专家团队一键启动（Team::run 真实并行 spawn）+ 蜂群后台化 + 团队持久化组合
    "team.run",
    "team.run.background",
    "team.compositions.list",
    "team.compositions.save",
    "team.compositions.remove",
    // 交付团队契约（机器可读定义；与执行名册同源）
    "teams.contracts.list",
    // 项目级关系图谱（一项目一图：项目文件夹唯一图谱 + 离线静态分析）
    "graph.project.list",
    "graph.project.view",
    "graph.project.save",
    "graph.project.delete",
    "graph.project.analyze",
    "pet.status",
    "pet.list",
    "pet.setSkin",
    "pet.setMood",
    "pet.triggerAction",
    "pet.action",
    "poker.create",
    "poker.join",
    "poker.start",
    "poker.action",
    "poker.state",
    "poker.auto",
    // DSH 插件市场（本地 16 清单 + 技能市场）
    "market.list",
    "pages.list",
    "pages.add",
    "pages.search",
    "market.search",
    "market.install",
    "market.upgrade",
    // 远程插件源（DSH 开源生态）：索引检索 + 清单直链安装（Rust 侧联网，不经 Python 侧车）
    "market.remote.search",
    "market.install_url",
    // 插件市场安全审计 / 导入 / 导出（本地清单 + 红线扫描）
    "market.audit",
    "market.import",
    "market.export",
    // 企业协同 SSH 执行 + 运行时模式规格（蜂群上限等）
    "collab.ssh.list",
    "collab.ssh.add",
    "collab.ssh.remove",
    "collab.ssh.exec",
    "mode.spec",
    // Bloom 三段锚定权威阶段（V2.2：ControlCenter 显示阶段的后端权威值）
    "mode.stage",
    // 蜂群控制（数量上限设置）/ 插件批量安装与下载源 / 前缀缓存状态
    "mode.swarm.get",
    "mode.swarm.set",
    "market.install.batch",
    "market.sources",
    // deepseek harness 生态浏览（蒸馏表目录 + 分类 facet）
    "market.harness",
    "market.categories",
    "cache.status",
    // #27d 新增 RPC 面：对账台账 / 冻结前缀检查器 / KB 漂移重建 / run 活性监督
    // （全部是 Rust 原生实现，侧车没有同源数据，登记在此防止任何前缀规则把它们抢走）
    "cache.stats",
    "context.inspect",
    "kb.rebuild",
    "kb.rebuild.status",
    "run.liveness.list",
    "run.liveness.get",
    "run.control",
    "run.selfcheck",
    // P0 契约补齐：cron.* / sessions.* 扩展 / providers.status
    // `sandbox.resume` / `skills.deps.install` **不在此列**：它们是 Python 侧车的能力
    // （denial-pause 清除 / 真实依赖安装），Rust 不得原生冒充 —— 只返回 {ok:true} 是假成功。
    // 在线时走通用代理，离线时诚实回 NOT_IMPLEMENTED。
    "cron.list",
    "cron.create",
    "cron.update",
    "cron.remove",
    "cron.run",
    "cron.runs",
    "sessions.search",
    "sessions.abort",
    "sessions.patch",
    "sessions.preview",
    "sessions.reset",
    "sessions.archive",
    "sessions.restore",
    "sessions.subscribe",
    "sessions.unsubscribe",
    "providers.status",
    // 技能覆盖报告（递归 `.yaml` + 目录型 `SKILL.md`）与 Harness 运行台账：
    // 全部 Rust 原生实现，绝不能被代理到 Python 侧车（`harness.` 是新前缀，
    // 侧车没有同名方法，代理过去只会 NOT_IMPLEMENTED）。
    "skills.coverage",
    "harness.ledger.status",
    "harness.ledger.query",
    "harness.ledger.replay",
    "harness.ledger.verdict",
    "harness.status",
    "harness.working_ledger",
    // 机制档位解析：fast/full/loop 与该档实际开启的机制（Rust 原生，只读）
    "harness.profile",
    // 三档模型分层 + 会话预算（5c，Rust 原生；持久化 session_state.json）
    "model.tier.get",
    "model.tier.set",
    "model.ledger",
    "session.budget.get",
    "session.budget.set",
    // 会话推理等级（输入框拖动条的数据源；与 chat.send 的 effort 参数同源）
    "session.thinking.get",
    "session.thinking.set",
    "session.thinking.clear",
    // 会话级动态人格覆盖（按 sessionKey 持久化，Rust 原生）
    "session.persona.get",
    "session.persona.set",
    "session.persona.clear",
    // 人格覆盖必须 Rust-first，不能被 `session.` 前缀代理到 Python 侧车。
    // 人工「接受（未验证）」（Q2）：会话终态字段 + 动作，Rust 原生落盘。
    // 读路径已并入 `task.receipt`（内嵌 acceptance 字段），独立读方法于 2026-11-10 摘除。
    "session.acceptance.set",
    "session.acceptance.clear",
    "session.acceptance.stats",
    // 上一次请求实际发出的思考参数：进程内快照（`model/llm.rs` 的 effort_wire_slot），
    // 侧车没有同名实现 —— 必须 Rust-first，否则侧车在线时前端永远读到 NOT_IMPLEMENTED，
    // 「推理档位到底发没发出去」这件事就又变成不可自查。
    "model.effort.last",
    // 多指针轨迹（只读帧）：agent-layer 覆盖层回放真实轨迹；网关永不注入硬件指针。
    "mouse.cluster",
];

/// 从 RPC 参数里取会话键（兼容 `sessionKey` / `session_key`），空值响亮拒绝。
///
/// 为什么单独抽出来：`session.thinking.*` 两个方法都要取同一个键，而历史 RPC 里
/// 两种命名并存（camelCase 来自 WebUI，snake_case 来自侧车/CLI）。缺键时若静默
/// 用空串去读盘，会写出一条 `thinking/.json` 垃圾文件 —— 必须拒绝。
pub(crate) fn session_key_param(params: &Value) -> Result<String, RpcError> {
    params
        .get("sessionKey")
        .or_else(|| params.get("session_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "sessionKey 不可为空"))
}

/// 只有可判定为「只读」的方法才允许携带 `retryable`。
///
/// 背景：`py_call_timeout` / `clarify::forward_to_sidecar` / `PyGatewayClient::call`
/// 在超时时都会置 `retryable:true`，而 webui `useRpcCall` 只看该标记就退避重放一次
/// （它不判断方法是否幂等）。对创建/提交/发送类方法，重放就是第二次真实副作用。
///
/// 白名单而非黑名单：`dispatch` 末尾会代理任何 Rust 未实现的方法，未来新增写方法
/// 的名字不可能提前枚举。黑名单漏一个 = 一次重复创建/重复提交；白名单漏一个 =
/// 少一次自动重试。代价不对称，故**未知方法默认不可重试**。
///
/// 2026-12-16（CRT-05）：`render` / `export` / `load` / `preview` / `probe` /
/// `subscribe` / `unsubscribe` 已从动词表移除——它们可能对应 >60s 的重活
/// （`ffmpeg.render`、`sessions.export`、`models.access.probe` 等）或订阅副作用，
/// 超时后自动重放会重复消耗/重复订阅。`sessions.messages.hydrate` 是明确的
/// 只读水合（有正控测试），按**方法名**单独保留，不再按 `hydrate` 动词放行。
/// 少一次自动重试是可接受代价（白名单设计原则）。
fn is_read_only_method(method: &str) -> bool {
    // 只读水合：方法级白名单，不按 `hydrate` 动词泛化。
    if method == "sessions.messages.hydrate" {
        return true;
    }
    const READ_VERBS: &[&str] = &[
        "get",
        "list",
        "status",
        "info",
        "describe",
        "snapshot",
        "read",
        "search",
        "query",
        "check",
        "stats",
        "statistics",
        "history",
        "logs",
        "tail",
        "diff",
        "explain",
        "health",
        "ping",
        "version",
        "effective",
        "catalog",
        "plan",
        "estimate",
        "count",
        "find",
        "peek",
        "inspect",
        "show",
        "report",
        "validate",
        "runs",
        "daily",
        "cost",
        "recommend",
        "coverage",
        "diagnose",
        "state",
        "path",
        "models",
        "tree",
    ];
    let last = method.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    READ_VERBS.iter().any(|verb| last.starts_with(verb))
}

/// 错误出口收口：非只读方法（含全部非幂等写）把 `retryable:true` 改为显式
/// `false` 并清掉退避建议，保证前端不会自动重放写请求。
fn guard_retryable(method: &str, result: Result<Value, RpcError>) -> Result<Value, RpcError> {
    match result {
        Err(mut err) => {
            if err.retryable == Some(true) && !is_read_only_method(method) {
                err.retryable = Some(false);
                err.retry_after_ms = None;
            }
            Err(err)
        }
        ok => ok,
    }
}

/// 方法分派入口（异步）：按方法名路由到 Rust 实现或 Python 侧车代理
///
/// 唯一公开入口，错误统一经 [`guard_retryable`] 收口：非幂等写永远不带可重试标记。
pub async fn dispatch(
    ctx: &GatewayContext,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    guard_retryable(method, dispatch_inner(ctx, method, params).await)
}

/// `dispatch` 的实现体：保留原有大量 early return，不在每个出口重复收口。
async fn dispatch_inner(
    ctx: &GatewayContext,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    // SessionRefPackage：同步文件 IO，但有严格体积上限；直接在异步入口返回结构化 RPC 错误。
    if method.starts_with("session_refs.") {
        return crate::gateway::session_refs::dispatch(method, &params);
    }
    // 记忆生命周期维护（CST-02）：`run_once` 打开 memory.db 并扫全表，是阻塞 IO，
    // 必须离开 tokio worker（与 sandbox.path.search / desktop.* 同一范式）。
    // 库不存在时如实回 `skipped`：既不报错，也不让维护动作成为「凭空建出空记忆库」的副作用。
    if method == "memory.lifecycle.maintain" {
        let path = crate::memory::memstore::default_db_path();
        let outcome =
            tokio::task::spawn_blocking(move || crate::memory::maintenance::run_once(&path))
                .await
                .map_err(|e| RpcError::new("INTERNAL_ERROR", format!("记忆维护任务异常：{e}")))?;
        return match outcome {
            Ok(Some(report)) => Ok(serde_json::json!({
                "skipped": false,
                "capacity": report.capacity,
                "sweep": report.sweep,
            })),
            Ok(None) => Ok(serde_json::json!({ "skipped": true })),
            Err(e) => Err(RpcError::new("MEMORY_MAINTENANCE_FAILED", e)),
        };
    }
    // 运维只读 ops.*：经 transport-neutral adapter 注入 executor，不执行命令。
    if let Some(result) =
        crate::gateway::ops_dispatch::dispatch_with_config(method, &params, &ctx.config)
    {
        return result;
    }
    // ── 能力包执行（packs.execute）──
    // 会起 ffmpeg / python 子进程（最长 300s），必须在阻塞线程池里跑：
    // 直接在 async dispatch 内执行会卡住同一运行时的其它 WS RPC。
    if method == "packs.execute" {
        let params = params.clone();
        return tokio::task::spawn_blocking(move || crate::gateway::packs::packs_execute(&params))
            .await
            .map_err(|err| RpcError::new("PACK_JOIN_FAILED", err.to_string()));
    }
    // 模型档案联网预检：preflight 自建 runtime 并阻塞发真实请求（GET /models +
    // 一次 1-token），秒级阻塞 —— 与 packs.execute 同一纪律，必须在阻塞线程池跑，
    // 否则会卡住同一运行时的其它 WS RPC。
    if method == "models.profiles.probe" {
        return tokio::task::spawn_blocking(move || models::models_profiles_probe(&params))
            .await
            .map_err(|err| RpcError::new("MODEL_PROBE_JOIN_FAILED", err.to_string()));
    }
    // 本地模型存在性校验：在**写盘之前**拦下"配了一个 Ollama 里不存在的模型"。
    //
    // 背景（2026-10-22 实测）：用户把 `qwen3.8:27b` 加进路由候选并保存成功，
    // 但该模型在 Ollama 里根本不存在 —— 应用照收不误，用户以为配好了，
    // 之后怎么都"接不上"。这类"静默假成功"比直接报错更伤人。
    //
    // 只对 Ollama 类 provider 生效；Ollama 不可达时放行（见 precheck_local_model 的三态判据）。
    if matches!(method, "models.profiles.add" | "models.profiles.set_active") {
        if let Some(reject) = models::precheck_local_model(method, &params).await {
            return Ok(reject);
        }
    }
    // 画像导入 8 RPC（闭环 INFO/START/STATUS/CANCEL/RETRY/APPLY/UNDO/DISCARD）
    // 放最顶部：Result<Value, (code,msg)> 统一转换为 RpcError
    match method {
        "memory.import.info" => return Ok(crate::gateway::memory_import::info(&params)),
        "memory.import.status" => {
            return crate::gateway::memory_import::status(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.cancel" => {
            return crate::gateway::memory_import::cancel(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.start" => {
            return crate::gateway::memory_import::start(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.retry" => {
            return crate::gateway::memory_import::retry(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.apply" => {
            return crate::gateway::memory_import::apply(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.undo" => {
            return crate::gateway::memory_import::undo(&params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.discard" => return Ok(crate::gateway::memory_import::discard(&params)),
        // 会话推理档位（输入框拖动条）：需要 RpcError 语义（非法档位响亮拒绝），
        // 故与 memory.import 一样在同步/异步两处显式分派，实现只在 sessions 模块一份。
        "session.thinking.get" => return crate::gateway::sessions::thinking_get(&params),
        "session.thinking.set" => return crate::gateway::sessions::thinking_set(&params),
        "session.thinking.clear" => return crate::gateway::sessions::thinking_clear(&params),
        "session.persona.get" => return crate::gateway::persona_rpc::get(&params),
        "session.persona.set" => return crate::gateway::persona_rpc::set(&params),
        "session.persona.clear" => return crate::gateway::persona_rpc::clear(&params),
        // 人工接受「未验证」：与回执同一回合键（since/until 经 parse_bound 归一化），
        // 故与 thinking 一样必须 Rust-first + 显式分派。
        "session.acceptance.set" => return crate::gateway::sessions::acceptance_set(&params),
        "session.acceptance.clear" => return crate::gateway::sessions::acceptance_clear(&params),
        "session.acceptance.stats" => return crate::gateway::sessions::acceptance_stats(&params),
        // P3 单一事实源：能力注册表（capabilities_groups）经 RPC 下发给所有消费
        // 方（对话编排能力面板 / CapabilitiesHubView / 舰队页能力探测），前端不再维护镜像。
        "capabilities.groups" => {
            let groups = crate::domain::capabilities::by_group()
                .into_iter()
                .map(|(g, caps)| {
                    serde_json::json!({
                        "id": g,
                        "label": g.label(),
                        "capabilities": caps,
                    })
                })
                .collect::<Vec<_>>();
            return Ok(serde_json::json!({ "ok": true, "groups": groups }));
        }
        // 自定义服务商（多实例）+ 真实连接验证：数据源是 Rust 的
        // `custom_providers.json` 与 models.json；网络验证必须走异步分支。
        // `providers.` 命中 Python 代理前缀，故这五个方法同时登记进
        // `RUST_OWNED_METHODS`（禁止代理）与 `ASYNC_ONLY_METHODS`。
        "providers.custom.list" => return Ok(crate::gateway::custom_providers::custom_list()),
        "providers.custom.upsert" => {
            return crate::gateway::custom_providers::custom_upsert(ctx, &params)
        }
        "providers.custom.remove" => {
            return crate::gateway::custom_providers::custom_remove(ctx, &params)
        }
        "providers.custom.setEnabled" => {
            return crate::gateway::custom_providers::custom_set_enabled(ctx, &params)
        }
        "providers.validate" => {
            return Ok(crate::gateway::custom_providers::custom_validate(&params).await)
        }
        "providers.validate.cancel" => {
            let request_id = params
                .get("requestId")
                .or_else(|| params.get("request_id"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            return Ok(serde_json::json!({
                "ok": true,
                "cancelled": crate::gateway::custom_providers::cancel_validate(request_id),
            }));
        }
        // 对话式剪辑回退：ffmpeg 是阻塞子进程，必须 spawn_blocking；状态查询
        // 是纯读盘，直接在同步 dispatch_rust 里回答（见其 match 臂）。
        "media.edit.rollback" => {
            let payload = params.clone();
            return tokio::task::spawn_blocking(move || {
                crate::gateway::media_edit::rollback(&payload)
            })
            .await
            .map_err(|e| RpcError::new("INTERNAL_ERROR", format!("剪辑回退任务失败：{e}")));
        }
        // 会话实时快照 / 延迟水合：Rust 没有可回放的流缓冲，在线时必须由侧车
        // 应答（真实 live_turn 事件 + run_mode_lock 等元数据）；离线时返回
        // **空事件 + degraded** 的诚实降级，绝不冒充「已完整水合」（W2.1）。
        "sessions.messages.snapshot" => {
            if let Some(c) = server::py_client() {
                match py_call_timeout(c, method.to_string(), params.clone()).await {
                    Ok(sidecar) => return Ok(sidecar),
                    // 侧车重连期间代理会失败；前端的 bootstrap 把非 METHOD_NOT_FOUND
                    // 当致命错误，所以这里必须退回**诚实降级**（空事件 + degraded），
                    // 不能让一次快照失败把整条订阅判死。
                    Err(err) => tracing::warn!(
                        method = "sessions.messages.snapshot",
                        error = %err.message,
                        "侧车快照失败，退回 Rust 诚实降级"
                    ),
                }
            }
            return Ok(crate::gateway::sessions::messages_snapshot_degraded(
                &params,
            ));
        }
        "sessions.messages.hydrate" => {
            let rust = crate::gateway::sessions::messages_hydrate_rust(&params);
            if let Some(c) = server::py_client() {
                match py_call_timeout(c, method.to_string(), params.clone()).await {
                    Ok(sidecar) => {
                        return Ok(crate::gateway::sessions::merge_hydration(rust, sidecar))
                    }
                    Err(err) => tracing::warn!(
                        method = "sessions.messages.hydrate",
                        error = %err.message,
                        "侧车水合失败，退回 Rust 元数据子集（degraded）"
                    ),
                }
            }
            return Ok(rust);
        }
        _ => {}
    }
    // W9.1：cron.* 在线时**一律**代理到 Python 侧车（真正的调度器 + agent turn 执行器）；
    // Rust 的 ScheduleStore 只是离线兜底。cron.* 若被 Rust 抢先应答，
    // 控制台看到的是 Rust 的空提醒表，而侧车真实任务从不显示（前端 App.vue 还按
    // 数组读，拿到 {items} 导致「受影响定时任务数」恒为 0）。
    if method.starts_with("cron.") {
        if let Some(c) = server::py_client() {
            return py_call_timeout(c, method.to_string(), params.clone()).await;
        }
    }
    // Goal Round Driver：通过独立 adapter 共享全局 GoalRegistry，保持路由层薄。
    if method.starts_with("goal.") {
        return crate::gateway::goal::dispatch(method, params);
    }
    // WP1 设备总线（devices.*）：list/call 走 async（可能打 LAN HA），status 为同步只读快照。
    // L2/L3 call 在 handler 内经 approval_registry 抬升审批，未批不执行（fail-closed）。
    if method.starts_with("devices.") {
        return match method {
            "devices.list" => crate::gateway::devices::devices_list(ctx, &params).await,
            "devices.call" => crate::gateway::devices::devices_call(ctx, &params).await,
            "devices.status" => Ok(crate::gateway::devices::devices_status(ctx)),
            _ => Err(RpcError::not_implemented(method)),
        };
    }
    // 手机配对台账桌面侧（node.*）：签发/查看/撤销配对设备。纯本地文件操作，无网络。
    // 手机端自身走 REST 面 `/api/phone/*`（见 `gateway/phone.rs` 模块头）；这里是
    // **桌面端**产生配对码的唯一 RPC 入口——没有它，`/api/phone/redeem` 永远无码可兑。
    if method.starts_with("node.") {
        return match method {
            "node.pairing.issue" => crate::gateway::phone::rpc_issue_pairing(&params),
            "node.devices.list" => Ok(crate::gateway::phone::rpc_devices_list()),
            "node.device.revoke" => crate::gateway::phone::rpc_revoke_device(&params),
            "node.device.upgrade" => crate::gateway::phone::rpc_upgrade_device(&params),
            _ => Err(RpcError::not_implemented(method)),
        };
    }
    // 异步方法族：需后台任务 / 网络，直接在异步上下文实现
    match method {
        // 云端整理可能等待模型；deterministic 模式也走同一入口，保持 RPC 契约一致。
        "kb.cards.compile" => return Ok(crate::kb::gateway::cards_compile(&params).await),
        "chat.send" => {
            mark_agent_active();
            return chat::send(ctx, &params).await;
        }
        // 重试：真正重新执行失败轮次（复用 chat.send 执行体，但 attempt 递增、
        // 不落第二条用户消息、不受 chat.send 的 clientRequestId 重放语义影响）。
        "chat.retry" => {
            mark_agent_active();
            return chat::retry(ctx, &params).await;
        }
        // v3.4 PSI 意识引擎（Aris Brain）：状态/循环/节律/交互情感
        "brain.status" => return Ok(aris_brain::brain_status(&params)),
        "brain.psi_cycle" => return Ok(aris_brain::brain_psi_cycle(&params)),
        "brain.set_circadian" => return Ok(aris_brain::brain_set_circadian(&params)),
        "brain.interact" => return Ok(aris_brain::brain_interact(&params)),
        // v3.3 运行中插话：入队注入而非中断（对齐 WebUI steer 状态机契约）
        "sessions.steer.v2" => return chat::steer_v2(ctx, &params).await,
        "chat.abort" => return chat::abort(ctx, &params).await,
        // doctor.status 必须走 async 分支：其第 7 项是真实网络探针。若留在
        // 同步表里自建 runtime + block_on，会在 tokio worker 线程上二次进入
        // runtime 而 panic（Cannot start a runtime from within a runtime，
        // 实测真机出现 2 次）。async 版全程无 block_on，安全。
        "doctor.status" => return Ok(system::doctor_status(ctx, &params).await),
        "skills.install" => return skills_install(ctx, &params).await,
        // 远程插件源（DSH 开源生态）：索引检索 + 清单直链安装。都要联网，
        // 必须在 async 分支（同步表里 block_on 会触发 runtime 嵌套 panic）。
        "market.remote.search" => {
            return crate::gateway::market_remote::remote_search(&params).await
        }
        "market.install_url" => return crate::gateway::market_remote::install_url(&params).await,
        // 真实安装链路（P1-05）：索引解析 → 下载 → 强制 sha256 → 落盘 → 注册 → 启用。
        // 联网下载必须走 async 分支（同步表里 block_on 会触发 runtime 嵌套 panic）。
        "market.install" => {
            let target = crate::gateway::market_install::InstallTarget::from_defaults();
            return Ok(crate::gateway::market_install::install_by_name(&params, &target).await);
        }
        "market.install.batch" => {
            let target = crate::gateway::market_install::InstallTarget::from_defaults();
            return Ok(crate::gateway::market_install::install_batch(&params, &target).await);
        }
        // modlens 视觉取证（图片 base64 → 结构化 JSON；无视觉模型降级元数据兜底）
        "modlens.analyze" => return Ok(vision::modlens_analyze(&params).await),
        // 版本化策略更新：冲突需返回结构化 details，走 async 分支
        "sandbox.policy.update" => return sandbox_policy_update(&params).await,
        // 上下文压缩（B2）：LLM 语义摘要优先、确定性回退，走 async 分支
        "context.compact" => {
            let session = params
                .get("sessionKey")
                .or_else(|| params.get("session"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            // `mode=deterministic` 供对照实验/离线环境使用：不调 LLM，直接走确定性摘要。
            // 默认仍走 LLM 优先 + 确定性回退（生产行为不变）。
            if params.get("mode").and_then(Value::as_str) == Some("deterministic") {
                return Ok(crate::context::session::context_compact(
                    session,
                    Some(&ctx.bus),
                ));
            }
            return Ok(
                crate::context::session::context_compact_async(session, Some(&ctx.bus)).await,
            );
        }
        // 沙箱交互式终端（常驻 shell：spawn/input 为 IO 操作，走 async 分支）
        "sandbox.terminal.spawn" => {
            // 前端可能传 session / sessionKey；未传时保持旧的单根行为。
            // 有会话绑定时，spawn 的允许根取该会话的项目集合（P2-9），
            // 这样终端面板默认 cwd 落在项目主根，而不是应用数据目录。
            let session = params
                .get("session")
                .or_else(|| params.get("sessionKey"))
                .and_then(Value::as_str);
            return Ok(crate::tools::terminal::terminal_spawn_for_session(&params, session).await);
        }
        "sandbox.terminal.input" => {
            return Ok(crate::tools::terminal::terminal_input(&params).await);
        }
        "sandbox.terminal.kill" => {
            return Ok(crate::tools::terminal::terminal_kill(&params).await);
        }
        // 工作区快照 / 恢复（生产入口）：provider.snapshot / provider.restore
        // 在此真实调用；不是仅供单测的 API。
        "sandbox.snapshot.create" => {
            return Ok(crate::gateway::sandbox::sandbox_snapshot_create(&params).await);
        }
        "sandbox.snapshot.restore" => {
            return Ok(crate::gateway::sandbox::sandbox_snapshot_restore(&params).await);
        }
        // 目录选择器：Rust 本地原生对话框，不走 Python 侧车（其 tkinter 子进程
        // 在 CREATE_NO_WINDOW 下永久挂起 → WS 代理超时，目录选择器无法打开）
        "sandbox.path.pick" => return sandbox_path_pick(&params).await,
        // 目录浏览 / 新建目录：Rust 本地文件系统实现（项目工作区选择器依赖）。
        // 缺失会让 dispatch 回退到 NOT_IMPLEMENTED，UI 报「无法加载平台目录」。
        "sandbox.path.list" => return sandbox_path_list(&params).await,
        "sandbox.path.create-directory" => return sandbox_path_create_directory(&params).await,
        // 文件名搜索（Ctrl+P 快速打开）：有界、不跟随链接，结果只在 basePath 之内。
        "sandbox.path.search" => return sandbox_path_search(&params).await,
        // 电脑操控（W6.5）：UIA / 窗口枚举是阻塞 COM 调用，必须离开 async worker
        // （spawn_blocking），否则一次读树/点击会卡住整个 WS 通道（见 ASYNC_ONLY_METHODS）。
        "desktop.a11y" => return desktop_a11y_rpc(params).await,
        "desktop.action" => return desktop_action_rpc((*ctx).clone(), params).await,
        "desktop.windows" => return desktop_windows_rpc().await,
        // 方案实施：既有修订按步骤真实执行（前端「实施计划」按钮）。数据源为
        // Rust 计划系统 plans.json，而非 Python 侧车 plan_revisions 表。
        "plans.implement" => return plans_implement(ctx, &params).await,
        // 断点续跑：从步骤检查点重新打开运行，并在后台继续逐步执行（一次点击即续跑）。
        "plans.resume" => return plans_resume_dispatch(ctx, &params).await,
        // 并行子任务（v19 真执行化）：配置 LLM Key 时后台有界并发真执行；
        // 离线回退确定性标记（simulated=true 如实声明，绝不冒充已执行）。
        "plans.parallel.run" => return plans_parallel_run_dispatch(ctx, &params).await,
        // 智能体写操作：Rust 台账（agents.json）真实 CRUD，业务错误以 RpcError
        // 返回（客户端依 `data.ok=false` + `error.code` 识别 agent.exists 等码）。
        "agents.create" => {
            return crate::agent::store::create(&params).map_err(agent_rpc_err);
        }
        "agents.update" => {
            return crate::agent::store::update(&params).map_err(agent_rpc_err);
        }
        "agents.delete" => {
            let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
            return crate::agent::store::delete(id).map_err(agent_rpc_err);
        }
        // 运行时模式切换：更新进程级模式 + 持久化 config.yaml + 广播 mode.changed
        "mode.switch" => return gateway_mode::mode_switch(ctx, &params).await,
        // ── 网关层联网检索（tools.web_search / tools.web_research）：
        //    必须与 tools.catalog 宣称对齐（目录有、方法无 → 前端调用必 NOT_IMPLEMENTED）。
        //    复用 agent 工具层同一套 cn.bing + DDG 搜索实现。
        // 模型路由模式切换：Rust 原生实现（direct/router/ensemble/bloom）。
        "models.routing.set" => return gateway_mode::models_routing_set(ctx, &params).await,
        "models.routing.get" => return Ok(gateway_mode::models_routing_get(ctx)),
        // 内置浏览器 RPC 直通（browser.*）：把真实 Chromium/CDP 桥暴露给前端
        "browser.status" => return Ok(crate::browser::gateway::status()),
        "browser.open" => {
            let bridge = crate::browser::BrowserBridge::new();
            return crate::browser::gateway::open(&params, &bridge).await;
        }
        "browser.navigate" => return crate::browser::gateway::navigate(&params).await,
        "browser.evaluate" => return crate::browser::gateway::evaluate(&params).await,
        "browser.screenshot" => return crate::browser::gateway::screenshot(&params).await,
        "browser.a11y" => return crate::browser::gateway::a11y(&params).await,
        "browser.click" => return crate::browser::gateway::click(&params).await,
        "browser.close" => return crate::browser::gateway::close(&params).await,
        // 控制权租约（用户接管 / 交还）：接管期间 tool.browser 被硬拦截，
        // 前端据 owner 决定面板是「只读镜像」还是「可操作」。
        "browser.control.get" => return Ok(crate::browser::control::snapshot()),
        "browser.control.set" => {
            return match crate::browser::control::set_owner(&params) {
                Ok(v) => Ok(v),
                Err(msg) => Err(RpcError::new("INVALID_REQUEST", msg)),
            };
        }
        // ── 插件原生加载（MCP 子进程）：真启动/停止/列工具/调用 ──
        "plugins.mcp.start" => return Ok(crate::gateway::plugins_mcp_rpc::start(&params).await),
        "plugins.mcp.stop" => return Ok(crate::gateway::plugins_mcp_rpc::stop(&params).await),
        "plugins.mcp.list" => return Ok(crate::gateway::plugins_mcp_rpc::list()),
        "plugins.mcp.call" => return Ok(crate::gateway::plugins_mcp_rpc::call(&params).await),
        // ── 电脑操控（computer_use：三层架构屏幕感知/键鼠控制/GUI定位）──
        "computer_use.action" => {
            let mut args: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            if let Some(obj) = params.as_object() {
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        args.insert(k.clone(), s.to_string());
                    } else {
                        args.insert(k.clone(), v.to_string());
                    }
                }
            }
            // 视觉 grounding 闭环：请求携带 vision/grounding=true 时按配置注入真实视觉传输。
            // 未配置视觉模型 key → 诚实软失败（VISION_UNAVAILABLE），绝不静默当作普通截图。
            let vision = if crate::gateway::vision::wants_vision_grounding(&params) {
                match crate::gateway::vision::computer_use_vision(&ctx.config) {
                    Some(v) => Some(v),
                    None => {
                        return Ok(json!({
                            "ok": false,
                            "error": "请求了视觉 grounding，但当前未配置可用视觉模型（需视觉模型名 + API Key）",
                            "code": "VISION_UNAVAILABLE",
                        }))
                    }
                }
            } else {
                None
            };
            return match crate::tools::computer_use::dispatch(args, vision).await {
                Ok(crate::agent::tool_cycle::ToolResult::Success { data, metadata }) => {
                    let mut out = json!({ "ok": true, "data": data });
                    // 透出 grounding 结果（坐标/置信度，字段名与 GuiGrounding 既有返回一致）
                    if let (Some(x), Some(y)) =
                        (metadata.get("grounding.x"), metadata.get("grounding.y"))
                    {
                        let mut grounding = json!({ "x": x, "y": y });
                        if let Some(c) = metadata.get("grounding.confidence") {
                            grounding["confidence"] = json!(c);
                        }
                        if let Some(d) = metadata.get("grounding.description") {
                            grounding["description"] = json!(d);
                        }
                        out["grounding"] = grounding;
                    }
                    Ok(out)
                }
                Ok(crate::agent::tool_cycle::ToolResult::Error { message, code }) => {
                    Ok(json!({ "ok": false, "error": message, "code": code }))
                }
                Ok(crate::agent::tool_cycle::ToolResult::Timeout {
                    tool_name,
                    duration,
                }) => Ok(
                    json!({ "ok": false, "error": format!("{} 超时 ({:?})", tool_name, duration), "code": "timeout" }),
                ),
                Err(e) => Ok(json!({ "ok": false, "error": e.to_string() })),
            };
        }
        // MCP 服务器探测：真实连接 URL MCP 服务器并拉取工具目录（busy IO，走异步分支）
        "mcp.servers.probe" => {
            return mcp_servers_probe(&params).await;
        }
        // MCP 工具清单（全服务器聚合 + 60s 缓存）：前端据此显示工具来源徽标。
        // `cachedOnly: true` 只读缓存不探测（渲染路径用），避免渲染时产生网络副作用。
        "mcp.tools.list" => {
            let cached_only = params
                .get("cachedOnly")
                .or_else(|| params.get("cached_only"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            return mcp::mcp_tools_list(cached_only).await;
        }
        // SSH 主机探测 / 远程执行：真实 ssh CLI（BatchMode 非交互，busy IO，走异步分支）
        "collab.ssh.probe" => {
            return Ok(collab::collab_ssh_probe(&params).await);
        }
        "collab.ssh.exec" => {
            return Ok(collab::collab_ssh_exec(&params).await);
        }
        // 专家团队一键启动（真实并行 spawn，未配 Key 时如实失败）
        "team.run" => {
            // 必须带总线：否则成员 / 工具进度无处发布，对话页泳道永远空白。
            return Ok(team::team_run_with(&params, Some(ctx.bus.clone())).await);
        }
        // 编队真实执行（execute_team 路径）：同步等待整轮结束，期间可经
        // /api/approvals 裁决节点审批。必须走异步分支。
        "formation.run" => {
            return crate::gateway::formation::run(ctx, &params).await;
        }
        // 编队编译（确定性、无模型调用）：与 run 同属编队族，统一走异步分派。
        "formation.compile" => {
            return crate::gateway::formation::compile(&params);
        }
        // 多 Agent 群聊（星型 + 中心 manager）：建群先确定性匹配，仅低置信度且
        // 模型已配置时做一次 LLM 复核；逐轮走确定性调度，本层不代打模型。
        "group.create" => {
            return crate::gateway::group::create_with_llm(&params, &ctx.config).await;
        }
        "group.list" => {
            return crate::gateway::group::list(&params);
        }
        "group.turn" => {
            return crate::gateway::group::turn(&params);
        }
        "group.close" => {
            return crate::gateway::group::close(&params);
        }
        // 蜂群后台化：注册 long_running 台账后异步执行
        "team.run.background" => {
            return Ok(team::team_run_background_with(&params, Some(ctx.bus.clone())).await);
        }
        // 对话编排统一入口（P2·E）：按 form 分发 single/subagent/team/expert/swarm，
        // 过 P2·D 权限矩阵，统一上报 agent.started/progress/stopped 事件
        "orchestrate.run" => {
            return crate::gateway::orchestrate::run(ctx, &params).await;
        }
        // 编排终态对账（只读）：前端重连/长时间无进展时拉一次，避免卡片永久「运行中」
        "orchestration.status" => {
            return crate::gateway::orchestrate::status(ctx, &params).await;
        }
        // 对话产线派单：阶段串行、每阶段打模型，只能异步（见 ASYNC_ONLY_METHODS）。
        "line.run" => return crate::gateway::line::line_run(ctx, &params).await,
        // 澄清问卷由 Rust 网关自己服务（见 gateway/clarify.rs）：必须在下方
        // is_python_method 代理之前拦截，否则纯 Rust 模式整条澄清链只剩 NOT_IMPLEMENTED。
        // 澄清卡的提交口与开卡口都由 Rust 独占；开卡（chat.clarify）的 RPC 面由 clarify.rs
        // 提供（approvals 同款 forward-on-miss），同步路径（dispatch_sync）口径不变。
        //
        // 写成**显式 match 臂**而不是 match 之后的 `if method == …`：后者功能等价，但
        // `check-rpc-contract.mjs` 是按臂识别的，会把两条声明判成「幽灵」—— 守卫看不见的
        // 接线等于没有接线（CI 的 pyengine 作业正是这样红过一次）。
        "chat.clarify" => return crate::gateway::clarify::dispatch(ctx, method, &params).await,
        "chat.clarify_submit" => {
            return crate::gateway::clarify::dispatch(ctx, method, &params).await;
        }
        // 任务简报（#19）：显式 match 臂（臂扫描守卫只认这种写法），业务在
        // `crate::brief`，这里是薄接线。全部列入 ASYNC_ONLY_METHODS（见其定义处）。
        "brief.distill" => return crate::gateway::brief_rpc::distill(ctx, &params).await,
        "brief.get" => return crate::gateway::brief_rpc::get(&params),
        "brief.update" => return crate::gateway::brief_rpc::update(ctx, &params).await,
        "brief.confirmRun" => return crate::gateway::brief_rpc::confirm_run(ctx, &params).await,
        "briefProfile.list" => return crate::gateway::brief_rpc::profile_list(),
        "briefProfile.save" => return crate::gateway::brief_rpc::profile_save(&params),
        "briefProfile.remove" => return crate::gateway::brief_rpc::profile_remove(&params),
        _ => {}
    }
    // 审批状态查询：`exec.approval.` 在 PY_ENGINE_PREFIXES 里，但两侧是**两套队列**
    // （见 gateway/approvals.rs 模块头）。Rust 抬起的审批只存在于本进程注册表，直接
    // 代理会让侧车答 `found:false` —— 前端把缺省结果判成终态 `unavailable`，重连恢复时
    // 仍挂起的卡片自己折叠成「审批已不可用」，用户再也点不了「允许」。故先问本进程，
    // 未命中再按 forward-on-miss 转发侧车（与上方 clarify 同款顺序），两侧都无则如实回缺省。
    if method == "exec.approval.status" || method == "plugin.approval.status" {
        if let Some(status) = crate::gateway::approvals::registry_status(
            crate::guard::approval_registry::global_registry(),
            method,
            &params,
        ) {
            return Ok(status);
        }
        if let Some(c) = server::py_client() {
            return py_call_timeout(c, method.to_string(), params.clone()).await;
        }
        return Ok(crate::gateway::approvals::missing_status(method, &params));
    }
    // 渠道 RPC：**Python 侧车是渠道适配器的唯一持有者**。
    //
    // 审计 AUD-02（2026-11-02 运行时实测）：这三条列在 `RUST_FIRST_METHODS` 时，
    // 侧车明明已连上，Rust 的空台账桩仍然抢答，还回 `degradedReason: sidecar_unavailable`
    // —— 理由与事实相反，用户以为渠道配置丢了。
    //
    // 现在的顺序：侧车在线 → 直接问它（真实现逐实例返回 name/type/status/enabled/
    // capabilities/diagnostics/bootId）；侧车不可用或调用失败 → 才回 Rust 自描述降级台账，
    // 且 reason 按**真实原因**生成（见 [`channels_degraded_reason`]）。
    if matches!(method, "channels.status" | "channels.pairings") {
        let sidecar = server::py_client();
        if let Some(c) = sidecar {
            match py_call_timeout(c, method.to_string(), params.clone()).await {
                Ok(sidecar) => return Ok(sidecar),
                Err(err) => {
                    tracing::warn!(
                        method,
                        error = %err.message,
                        "渠道 RPC 侧车调用失败，回退 Rust 自描述降级台账"
                    );
                    return Ok(channels_degraded_with(
                        method,
                        &format!(
                            "sidecar_call_failed: {}（{method} 由 Python 侧车提供，调用失败）",
                            err.message
                        ),
                    ));
                }
            }
        }
        return Ok(channels_degraded(method));
    }
    // 沙箱安装（`sandbox.setup.ensure`）：真实现只在 Python 侧车（UAC 提权 → 离线本地账户
    // + 防火墙/WFP 规则 + 工作区 ACL）。它可能停在 UAC 弹窗上数分钟，绝不能套 3s 的
    // `py_call_timeout`（那会把「正在装」误报成「装不了」）；侧车离线时同样给可判定的原因，
    // 而不是假装已安装。无需联网、无需重启。
    if method == "sandbox.setup.ensure" {
        let Some(c) = server::py_client() else {
            return Ok(crate::gateway::sandbox::sandbox_setup_ensure_fallback(
                "sidecar_offline",
            ));
        };
        return match tokio::time::timeout(
            std::time::Duration::from_secs(IDLE_TIMEOUT_SECS),
            c.call(method, params.clone()),
        )
        .await
        {
            Ok(Ok(v)) => Ok(v),
            // 侧车在安装途中断开（崩溃 / 被杀 / 正在重连）：这是**传输层失败**，不是安装结论。
            // 直接抛 Err 会让前端只看到 `INTERNAL_ERROR`，落不到可判定的 `sidecar_offline`；
            // 也不能重试等满 900s——安装根本没开始。按事实降级，并留原始错误供排障。
            Ok(Err(e)) => {
                tracing::warn!(
                    error = %e.message,
                    "sandbox.setup.ensure 侧车调用失败（连接断开/重连中），按 sidecar_offline 降级"
                );
                Ok(crate::gateway::sandbox::sandbox_setup_ensure_fallback(
                    "sidecar_offline",
                ))
            }
            Err(_) => Ok(crate::gateway::sandbox::sandbox_setup_ensure_fallback(
                "sidecar_timeout",
            )),
        };
    }
    // Python 优先（读写对称）：config.* 全量读写由 Python 侧车提供完整字段。
    // 侧车在线时先代理，保证 config.patch.safe（写）与 config.get（读）同源，
    // 修复设置页开关保存后自动回弹；离线时回退下方 Rust 精简实现 / NOT_IMPLEMENTED。
    if PY_FIRST_METHODS.contains(&method) {
        if let Some(c) = server::py_client() {
            let py_res = py_call_timeout(c, method.to_string(), params.clone()).await;
            // `config.patch*` 双写桥：Python 落盘的是 `config.toml`（WebUI 的读源），
            // Rust 执行侧只认 `config.yaml`。只代理不镜像 = 设置页保存成功、引擎无变化。
            if method == "config.patch" || method == "config.patch.safe" {
                return mirror_config_write(ctx, py_res, &params);
            }
            // 路由 / 融合配置的双写桥：Python 写它真正消费的 `squilla_router.*` /
            // `llm_ensemble.*`，Rust 镜像 `model_routing.*` / `bloom.*` 供本引擎读。
            // 只代理不镜像 = Rust 对话路径永远进不了 Bloom（`bloom.parallel_enabled` 未同步）。
            if method == "onboarding.router.configure" || method == "onboarding.ensemble.configure"
            {
                return mirror_onboarding_configure(ctx, py_res, method, &params);
            }
            // R72：`config.get` / `config.effective` **读侧覆盖**。
            //
            // 双源实测：侧车 `config.toml` 里**没有** `model` / `model_routing` /
            // `bloom` 段（这三个段是 Rust 引擎消费的），而 `onboarding.provider.configure`
            // 与 `llmProfile.*` 写的是 Rust 侧（config.yaml / models.json）。
            // 于是设置页读到的是 Python 的残缺视图 → 「模型路由不显示」「添加模型
            // 保存了却看不见」。这里把 Rust 磁盘配置的这三个引擎自有段覆盖回响应，
            // 让设置页如实反映引擎的真实状态（写侧镜像 + 读侧覆盖 = 单源语义）。
            if method == "config.get" || method == "config.effective" {
                return overlay_engine_owned_sections(ctx, py_res);
            }
            // `onboarding.status` 的 LLM 就绪度同样必须由 Rust 判定。
            //
            // 真机实测（2026-10-22）：引擎正在用 ollama/llama3.2:1b，而该 RPC 回
            // `hasConfig:false`、`llmConfigured:false` → 状态栏显示「需配置」，
            // 用户以为没配好。根因与 `config.get` 同源：Python 的 config.toml 里
            // 没有 `model` 段（那段是 Rust 引擎自有的），它的 `llm_section_status`
            // 于是判 MISSING。执行侧既然归 Rust，就绪度就该问 Rust。
            if method == "onboarding.status" {
                return overlay_onboarding_llm_truth(ctx, py_res);
            }
            return py_res;
        }
    }
    // Rust 实现优先（channels.* 与 Python 前缀重叠）
    if RUST_FIRST_METHODS.contains(&method) {
        // onboarding.provider.probe 是 async（HTTP 探测），在 async 上下文中直接调用
        if method == "onboarding.provider.probe" {
            return Ok(onboarding::onboarding_provider_probe(&params).await);
        }
        // 接入探针：真实 HTTP（顺序探测：文本先行，失败即停）。只能在此异步分派。
        if method == "models.access.probe" {
            return Ok(crate::gateway::model_access::model_access_probe(&params).await);
        }
        // 服务商档案（v3.1）：upsert 校验失败返回结构化 RpcError（带 code），
        // activate/remove 返回 Value。dispatch_rust 的同步映射用 _value 版本兜底。
        if method == "onboarding.llmProfile.upsert" {
            return llm_profile::llm_profile_upsert(&params);
        }
        if method == "onboarding.llmProfile.activate" {
            // 激活现在会落到 `models.json`（执行侧的唯一真相源）并在档案缺失时
            // 返回结构化错误 —— 不能再 `Ok(...)` 吞掉错误当成功。
            return llm_profile::llm_profile_activate(ctx, &params);
        }
        if method == "onboarding.llmProfile.active.remove" {
            return Ok(llm_profile::llm_profile_active_remove(ctx, &params));
        }
        // 目录模型部署同样先打 GET /api/tags，再事务式写档案/激活/候选/ready。
        if method == "models.local.deploy" {
            return Ok(local_models::local_deploy(ctx, &params).await);
        }
        // 实时 Ollama 枚举（GET /api/tags，3s 超时）：async HTTP，直接 await。
        if method == "models.local.ollama" {
            return Ok(local_models::local_ollama_list(&params).await);
        }
        // 部署任意 live Ollama tag 为 kind=Local 档案，可选立即激活。
        if method == "models.local.ollama.deploy" {
            return Ok(local_models::local_ollama_deploy(ctx, &params).await);
        }
        // 元智能体自迭代闭环（监控→诊断→规划→沙箱裁决→版本闭环）：
        // 全部为 Rust 原生确定性实现，且 `selfevolve.` 不是 Python 前缀，
        // 绝不会被代理到侧车（避免「离线即不可用」）。
        if method.starts_with("selfevolve.") {
            return selfevolve::dispatch(method, &params);
        }
        // 停用 MCP 服务器要真的停进程/关宿主，必须走 async 分支。
        if method == "mcp.servers.setEnabled" {
            return Ok(mcp::mcp_servers_set_enabled(&params).await);
        }
        let res = dispatch_rust(ctx, method, &params);
        if !res.is_null() {
            return Ok(res);
        }
    }
    if is_python_method(method) {
        if let Some(c) = server::py_client() {
            return py_call_timeout(c, method.to_string(), params).await;
        }
        return Err(py_unavailable(method));
    }
    let res = dispatch_rust(ctx, method, &params);
    if res.is_null() {
        // Rust 未实现但 Python 侧车在线 → 自动全量代理。
        // 这打通 skills./memory./agents./sandbox./usage./cron./chat./tools.* 等
        // webui 依赖但未显式列入 PY_ENGINE_PREFIXES 的全部 Python 方法组。
        if let Some(c) = server::py_client() {
            return py_call_timeout(c, method.to_string(), params).await;
        }
        return Err(py_unavailable(method));
    }
    Ok(res)
}

/// `plans.implement`：把既有修订按步骤真实执行（前端「实施计划」按钮）。
///
/// 背景：webui 方案卡片由 Rust 计划系统（`plans.analyze/create` → plans.json）
/// 生成，「实施」按钮不能路由到 Python 侧车的 `plans.implement`：其
/// `plan_revisions` 表从不包含 Rust 创建的修订 → 永远报「Plan revision not found」。
/// 必须由 Rust 原生执行：校验修订 → 启动运行 → 立即返回运行中卡片（并广播
/// plan_revision/plan_run 事件，新任务实施时前端切换会话也能渲染）→ 后台
/// 逐步执行（复用 [`crate::plan::runner::run_plan_revision_steps`]），进度实时回流。
async fn plans_implement(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let session_key = params
        .get("sessionKey")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("ws.{}", uuid::Uuid::new_v4()));
    let revision_id = params
        .get("revisionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "revisionId 不可为空"))?
        .to_string();
    let rev = plan::get_revision_view(&revision_id).ok_or_else(|| {
        RpcError::new(
            "PLAN_REVISION_NOT_FOUND",
            format!("Plan revision not found: {revision_id}"),
        )
    })?;
    if plan::has_active_run(&revision_id) {
        return Err(RpcError::new(
            "PLAN_RUN_ACTIVE",
            "该方案已有实施任务在进行中",
        ));
    }
    // 断点续跑：上次崩溃/失败留下的可续跑 run 直接复用（从步骤检查点接着跑），
    // 不再重复创建一条新 run —— 已完成的步骤不会重复执行副作用。
    let resumed_run = plan::find_resumable_run(&revision_id, Some(&session_key));
    // 新任务实施：把入口登记为新会话（sessions.list / chat.history 可见）
    if params.get("intent").and_then(Value::as_str) == Some("new_chat") {
        crate::gateway::chat::record_turn_persisted(
            &session_key,
            "user",
            &format!(
                "【新任务】实施计划「{}」{}",
                rev["title"].as_str().unwrap_or(""),
                if resumed_run.is_some() {
                    "（从上次中断处续跑）"
                } else {
                    ""
                }
            ),
        );
        chat::persist_session(&session_key);
    }
    // 启动运行实例并立即返回（后台执行逐步任务）
    let mut resume_info: Option<Value> = None;
    let started = if let Some(existing) = resumed_run {
        let resumed =
            plan::plans_resume(&json!({ "runId": existing.run_id, "sessionKey": session_key }));
        resume_info = resumed.get("resume").cloned();
        json!({ "run": resumed["run"].clone() })
    } else {
        plan::plans_run(&json!({ "revisionId": revision_id, "sessionKey": session_key }))
    };
    let run = started.get("run").cloned().unwrap_or_default();
    if run.is_null() {
        return Err(RpcError::new(
            "PLAN_RUN_START_FAILED",
            started
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("计划运行启动失败"),
        ));
    }
    // 广播卡片 + 运行事件：新任务实施时前端切换会话后据此渲染（applyPlanRun 依赖 currentPlan）
    // 续跑的 run 可能已被自动重规划切到子修订：必须用 run 自己的 revisionId 发布/执行，
    // 否则方案卡显示旧修订而 run 指向新修订，前端 `applyPlanRun` 会丢弃该运行。
    let execution_revision_id = run
        .get("planRevisionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(revision_id.as_str())
        .to_string();
    let publish_rev =
        plan::get_revision_view(&execution_revision_id).unwrap_or_else(|| rev.clone());
    crate::plan::runner::publish_plan(
        &ctx.bus,
        &session_key,
        EventType::PlanRevision,
        json!({ "plan_revision": publish_rev.clone() }),
    );
    crate::plan::runner::publish_plan(
        &ctx.bus,
        &session_key,
        EventType::PlanRun,
        json!({ "plan_run": run.clone() }),
    );
    // 结构化续跑事件：恢复步数 / 跳过步数 / 起点（前端据此提示「从第 N 步续跑」）。
    if let Some(info) = resume_info {
        let mut payload = info;
        payload["kind"] = json!("plan_resume");
        crate::plan::runner::publish_plan(&ctx.bus, &session_key, EventType::Progress, payload);
    }
    let run_id = run["runId"].as_str().unwrap_or("").to_string();
    let bus = ctx.bus.clone();
    let config = ctx.config.clone();
    let sk = session_key.clone();
    let rid = execution_revision_id;
    tokio::spawn(async move {
        let _ = crate::plan::runner::run_plan_revision_steps(
            config,
            rid,
            run_id,
            sk.clone(),
            bus.clone(),
            String::new(),
        )
        .await;
    });
    Ok(json!({
        "sessionKey": session_key,
        "planRevision": publish_rev,
        "planRun": run,
    }))
}

/// `plans.resume` 网关入口：从步骤检查点续跑，并**在后台继续执行**。
///
/// 与 `plans.implement` 的区别：这里不新建运行、不改修订，只把 `paused` /
/// `partial` / `failed` 的 run 从最后成功步骤重新打开，然后交给同一执行体。
/// 一次点击即续跑，不让用户再手动触发第二个动作。
async fn plans_resume_dispatch(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let run_id = params
        .get("runId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "runId 不可为空"))?
        .to_string();
    let view = plan::plans_resume(params);
    let run = view.get("run").cloned().unwrap_or(Value::Null);
    if run.is_null() {
        return Err(RpcError::new(
            "PLAN_RUN_NOT_RESUMABLE",
            view.get("error")
                .and_then(Value::as_str)
                .unwrap_or("运行不可续跑"),
        ));
    }
    let session_key = params
        .get("sessionKey")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            run.get("sessionId")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "default".to_string());
    let revision_id = run
        .get("planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if let Some(rev) = plan::get_revision_view(&revision_id) {
        crate::plan::runner::publish_plan(
            &ctx.bus,
            &session_key,
            EventType::PlanRevision,
            json!({ "plan_revision": rev }),
        );
    }
    crate::plan::runner::publish_plan(
        &ctx.bus,
        &session_key,
        EventType::PlanRun,
        json!({ "plan_run": run.clone() }),
    );
    let resume_info = view.get("resume").cloned();
    if let Some(info) = resume_info.as_ref() {
        let mut payload = info.clone();
        payload["kind"] = json!("plan_resume");
        crate::plan::runner::publish_plan(&ctx.bus, &session_key, EventType::Progress, payload);
    }
    let bus = ctx.bus.clone();
    let config = ctx.config.clone();
    let sk = session_key.clone();
    tokio::spawn(async move {
        let _ = crate::plan::runner::run_plan_revision_steps(
            config,
            revision_id,
            run_id,
            sk,
            bus,
            String::new(),
        )
        .await;
    });
    Ok(json!({
        "sessionKey": session_key,
        "run": run,
        "resume": resume_info,
    }))
}

/// `plans.rollback` 的同步事件壳：改 store 后广播
/// `plan_revision`（目标修订恢复 current / 旧修订标 superseded）、`plan_run` 与
/// 结构化 `kind=plan_rollback` 事件。
fn plans_rollback_value(ctx: &GatewayContext, params: &Value) -> Value {
    let res = plan::plans_rollback(params);
    let Some(run) = res.get("run") else {
        return res;
    };
    let session_key = params
        .get("sessionKey")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            run.get("sessionId")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "default".to_string());
    crate::plan::runner::publish_plan(
        &ctx.bus,
        &session_key,
        EventType::PlanRun,
        json!({ "plan_run": run.clone() }),
    );
    if let Some(info) = res.get("rollback") {
        let to_revision_id = info
            .get("toRevisionId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if let Some(rev) = plan::get_revision_view(&to_revision_id) {
            crate::plan::runner::publish_plan(
                &ctx.bus,
                &session_key,
                EventType::PlanRevision,
                json!({ "plan_revision": rev, "rolledBack": true }),
            );
        }
        crate::plan::runner::publish_plan(
            &ctx.bus,
            &session_key,
            EventType::Progress,
            info.clone(),
        );
    }
    res
}

/// 从后台执行错误中保留稳定计划错误码；非结构化错误使用通用失败码。
fn parallel_run_error_code(error: &anyhow::Error) -> String {
    let detail = error.to_string();
    serde_json::from_str::<Value>(&detail)
        .ok()
        .and_then(|value| {
            value
                .get("code")
                .or_else(|| value.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|code| code.starts_with("PLAN_"))
        .unwrap_or_else(|| "PLAN_PARALLEL_EXECUTION_FAILED".to_string())
}

/// `plans.parallel.run` 网关入口（v19 真执行化）。
///
/// 配置了 `model.api_key` 时：后台 spawn [`run_plan_steps_parallel`] 有界并发
/// 真执行，立即返回当前运行视图（`accepted=true`，进度经事件回流）。
/// 离线（无 Key）时：回退确定性扇出标记（`simulated=true`），如实声明未真正执行。
async fn plans_parallel_run_dispatch(
    ctx: &GatewayContext,
    params: &Value,
) -> Result<Value, RpcError> {
    let run_id = params
        .get("runId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "runId 不可为空"))?
        .to_string();
    let step_ids: Vec<String> = params
        .get("stepIds")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let session_key = params
        .get("sessionKey")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("ws.{}", uuid::Uuid::new_v4()));

    // 在线（有 LLM Key）：先同步回读运行快照取证，再后台真执行，立即返回 accepted
    if !ctx.config.model.api_key.is_empty() {
        let view = plan::plans_checklist(&json!({ "runId": run_id }));
        let Some(run) = view.get("run").cloned() else {
            return Err(RpcError::new(
                "PLAN_RUN_NOT_FOUND",
                format!("运行不存在：{run_id}"),
            ));
        };
        let step_count = run
            .get("steps")
            .and_then(Value::as_array)
            .map(|steps| steps.len())
            .unwrap_or(0);
        let config = ctx.config.clone();
        let bus = ctx.bus.clone();
        let rid = run_id.clone();
        let sk = session_key.clone();
        // 思考档位：`TURN_EFFORT` 是 task-local，spawn 出来的执行体不继承。
        // 入口解析一次并记录来源（用户持久值 / 本轮显式值 / 默认回落 Normal）。
        let (effort, effort_source) = crate::gateway::team::entry_effort(&sk);
        tracing::info!(
            session = %sk,
            effort = effort.as_key(),
            source = effort_source,
            "plans.parallel.run 入口思考档位"
        );
        tokio::spawn(async move {
            if let Err(e) = crate::model::thinking::scoped_effort(
                Some(effort),
                crate::plan::runner::run_plan_steps_parallel(
                    config,
                    rid.clone(),
                    sk.clone(),
                    bus.clone(),
                    step_ids,
                ),
            )
            .await
            {
                let code = parallel_run_error_code(&e);
                if plan::fail_run_after_runner_error(&rid, &code).is_some() {
                    if let Some(run) = plan::plans_checklist(&json!({ "runId": rid })).get("run") {
                        crate::plan::runner::publish_plan(
                            &bus,
                            &sk,
                            EventType::PlanRun,
                            json!({ "plan_run": run.clone() }),
                        );
                    }
                }
                bus.publish(crate::events::Envelope::error_structured(
                    &sk,
                    &code,
                    "Parallel plan execution failed.",
                    json!({
                        "source": "plan_parallel_runner",
                        "run_id": rid,
                        "detail": e.to_string(),
                    }),
                ));
                tracing::warn!(run_id = %rid, err = %e, "并行子任务真执行失败");
            }
        });
        // accepted 仅表示已派发；附 run 标识 + 同步回读的步数 + 可回读执行证据入口
        return Ok(json!({
            "run": run,
            "accepted": true,
            "runId": run_id,
            "stepCount": step_count,
            "evidence": { "poll": "plans.checklist", "runId": run_id },
        }));
    }

    // 离线回退：确定性扇出标记（simulated=true，绝不冒充）
    let res = plan::plans_parallel_run(params);
    if res.get("error").is_some() {
        return Err(RpcError::new(
            "PLAN_RUN_NOT_FOUND",
            res["error"].as_str().unwrap_or("运行不存在"),
        ));
    }
    Ok(json!({ "run": res["run"], "simulated": true }))
}

#[cfg(test)]
mod plan_parallel_terminal_tests {
    use super::*;
    use crate::tests::test_serialization::{self, EnvVarGuard};

    /// 刻意不可达的回环地址（端口 1 无服务）：让"在线"网关上下文的模型调用快速失败，
    /// 从而在无网络环境下驱动终端态投影。
    const UNREACHABLE_MODEL_BASE_URL: &str = "http://127.0.0.1:1";
    /// 等待派发后的 plan run 进入终端态时的轮询间隔（毫秒）。
    const TERMINAL_STATUS_POLL_INTERVAL_MS: u64 = 20;

    fn start_multi_step_run(session: &str) -> String {
        let created = plan::plans_create(&json!({
            "prompt": "帮我做一个完整的 FPS 射击游戏",
            "session": session,
        }));
        let revision_id = created["revision"]["revisionId"]
            .as_str()
            .expect("应产出规划修订");
        let started = plan::plans_run(&json!({
            "revisionId": revision_id,
            "sessionKey": session,
        }));
        let run = &started["run"];
        assert!(
            run["steps"].as_array().is_some_and(|steps| steps.len() > 1),
            "本用例至少需要两个步骤：{run}"
        );
        run["runId"].as_str().expect("应产出 runId").to_string()
    }

    fn online_ctx() -> (GatewayContext, Arc<EventBus>) {
        let mut config = Config::default();
        config.model.provider = "custom".to_string();
        config.model.model_name = "offline-test".to_string();
        config.model.api_key = "offline-test".to_string();
        config.model.base_url = UNREACHABLE_MODEL_BASE_URL.to_string();
        let bus = Arc::new(EventBus::default());
        (
            GatewayContext {
                config,
                token: "test".to_string(),
                started_at: Instant::now(),
                bus: bus.clone(),
            },
            bus,
        )
    }

    async fn terminal_status_after_dispatch(run_id: &str) -> Option<String> {
        for _ in 0..50 {
            let status = plan::run_status(run_id);
            if status.as_deref() != Some("running") {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(
                TERMINAL_STATUS_POLL_INTERVAL_MS,
            ))
            .await;
        }
        plan::run_status(run_id)
    }

    fn assert_terminal_event(
        rx: &mut tokio::sync::mpsc::Receiver<crate::events::Envelope>,
        run_id: &str,
        expected_status: &str,
    ) {
        let mut saw_terminal = false;
        let mut saw_error = false;
        while let Ok(env) = rx.try_recv() {
            if env.r#type == EventType::PlanRun
                && env.payload["plan_run"]["runId"] == run_id
                && env.payload["plan_run"]["status"] == expected_status
            {
                saw_terminal = true;
                assert_eq!(
                    env.payload["plan_run"]["terminalReason"],
                    "PLAN_STEP_NOT_FOUND"
                );
            }
            if env.r#type == EventType::Error && env.payload["code"] == "PLAN_STEP_NOT_FOUND" {
                saw_error = true;
            }
        }
        assert!(saw_terminal, "应广播 {expected_status} 终态");
        assert!(saw_error, "应保留 PLAN_STEP_NOT_FOUND 错误帧");
    }

    #[tokio::test]
    async fn parallel_unknown_step_settles_run_as_failed() {
        let _singleton = test_serialization::lock().await;
        let root = test_serialization::unique_temp_path("parallel-unknown-failed");
        let _config = EnvVarGuard::set("MARGUERITE_CONFIG_DIR", root.join("config"));
        let _data = EnvVarGuard::set("MARGUERITE_DATA_DIR", root.join("data"));
        let session = format!("ws.parallel-unknown-{}", uuid::Uuid::new_v4());
        let run_id = start_multi_step_run(&session);
        let (ctx, bus) = online_ctx();
        let mut rx = bus.subscribe("**");

        plans_parallel_run_dispatch(
            &ctx,
            &json!({"runId": run_id, "sessionKey": session, "stepIds": ["ghost"]}),
        )
        .await
        .expect("未知步骤的后台失败不应撤销已接受响应");

        let status = terminal_status_after_dispatch(&run_id).await;
        assert_eq!(status.as_deref(), Some("failed"), "未知步骤必须收口 run");
        let view = plan::plans_checklist(&json!({"runId": run_id}));
        assert_eq!(view["run"]["terminalReason"], "PLAN_STEP_NOT_FOUND");
        assert!(view["run"]["steps"].as_array().is_some_and(|steps| {
            steps
                .iter()
                .all(|step| !matches!(step["status"].as_str(), Some("pending" | "in_progress")))
        }));
        assert_terminal_event(&mut rx, &run_id, "failed");
    }

    #[tokio::test]
    async fn parallel_unknown_step_with_completed_step_settles_run_as_partial() {
        let _singleton = test_serialization::lock().await;
        let root = test_serialization::unique_temp_path("parallel-unknown-partial");
        let _config = EnvVarGuard::set("MARGUERITE_CONFIG_DIR", root.join("config"));
        let _data = EnvVarGuard::set("MARGUERITE_DATA_DIR", root.join("data"));
        let session = format!("ws.parallel-partial-{}", uuid::Uuid::new_v4());
        let run_id = start_multi_step_run(&session);
        let advanced = plan::plans_run_advance(&json!({"runId": run_id, "advance": true}));
        assert_eq!(advanced["run"]["status"], "running");
        let (ctx, bus) = online_ctx();
        let mut rx = bus.subscribe("**");

        plans_parallel_run_dispatch(
            &ctx,
            &json!({"runId": run_id, "sessionKey": session, "stepIds": ["ghost"]}),
        )
        .await
        .expect("未知步骤的后台失败不应撤销已接受响应");

        let status = terminal_status_after_dispatch(&run_id).await;
        assert_eq!(
            status.as_deref(),
            Some("partial"),
            "已有真实完成步骤时不得一律写成 failed"
        );
        let view = plan::plans_checklist(&json!({"runId": run_id}));
        assert!(view["run"]["steps"]
            .as_array()
            .is_some_and(|steps| { steps.iter().any(|step| step["status"] == "completed") }));
        assert_terminal_event(&mut rx, &run_id, "partial");
    }

    #[tokio::test]
    async fn parallel_run_immediate_response_is_acceptance_not_execution() {
        let _singleton = test_serialization::lock().await;
        let root = test_serialization::unique_temp_path("parallel-accepted");
        let _config = EnvVarGuard::set("MARGUERITE_CONFIG_DIR", root.join("config"));
        let _data = EnvVarGuard::set("MARGUERITE_DATA_DIR", root.join("data"));
        let session = format!("ws.parallel-accepted-{}", uuid::Uuid::new_v4());
        let run_id = start_multi_step_run(&session);
        let (ctx, _bus) = online_ctx();

        let response = plans_parallel_run_dispatch(
            &ctx,
            &json!({"runId": run_id, "sessionKey": session, "stepIds": ["ghost"]}),
        )
        .await
        .expect("后台任务已接受");

        assert_eq!(response["accepted"], true, "立即响应只能表示已接受");
        assert!(
            response.get("executed").is_none(),
            "立即响应不得冒充执行完成：{response}"
        );
        let _ = terminal_status_after_dispatch(&run_id).await;
    }
}

/// `config.get` / `config.effective` 的**读侧覆盖**（R72，与 `mirror_config_write`
/// 构成同源读写对的另一半）。
///
/// 只覆盖 **Rust 引擎自有**的三个段：`model`（对话执行）、`model_routing`（档位路由）、
/// `bloom`（候选融合）。其余段（naming / privacy / memory / squilla_router / control_ui…）
/// 是侧车消费的，保持 Python 视图不动 —— 「谁消费、谁提供同源读写」的边界。
fn overlay_engine_owned_sections(
    ctx: &GatewayContext,
    py_res: Result<Value, RpcError>,
) -> Result<Value, RpcError> {
    // Python 失败时**原样透传错误**（绝不能吞成空成功——那是另一种假成功）。
    let mut py = py_res?;
    let rust = crate::persistence::config::Config::load().unwrap_or_else(|_| ctx.config.clone());
    let Some(obj) = py.as_object_mut() else {
        return Ok(py);
    };
    // 顶层扁平形态（config.get 可能返回扁平键）
    obj.insert(
        "model".to_string(),
        serde_json::to_value(&rust.model).unwrap_or_default(),
    );
    obj.insert(
        "model_routing".to_string(),
        serde_json::to_value(&rust.model_routing).unwrap_or_default(),
    );
    obj.insert(
        "modelRouting".to_string(),
        serde_json::to_value(&rust.model_routing).unwrap_or_default(),
    );
    obj.insert(
        "bloom".to_string(),
        serde_json::to_value(&rust.bloom).unwrap_or_default(),
    );
    // 嵌套形态（config.effective 返回 { config: {...} }）
    if let Some(inner) = obj.get_mut("config").and_then(|v| v.as_object_mut()) {
        inner.insert(
            "model".to_string(),
            serde_json::to_value(&rust.model).unwrap_or_default(),
        );
        inner.insert(
            "model_routing".to_string(),
            serde_json::to_value(&rust.model_routing).unwrap_or_default(),
        );
        inner.insert(
            "modelRouting".to_string(),
            serde_json::to_value(&rust.model_routing).unwrap_or_default(),
        );
        inner.insert(
            "bloom".to_string(),
            serde_json::to_value(&rust.bloom).unwrap_or_default(),
        );
    }
    // 执行侧模型视图同样以 Rust 为准（`llm` / `llm_profiles` / `llm_profile_rows` / 超时）。
    //
    // 为什么必须覆盖：Python 的 `config.toml` 里没有 `models.json` 的 active 档案，
    // 它答 `config.get` 会把「引擎实际正在用的模型」报成 Python 侧默认值。
    // 本机实测：引擎已切到本地 Ollama（`models.json.active=ollama-llama3-2-1b`、
    // `config.yaml` 同步），而 `config.get` 仍返回 `provider=deepseek`、
    // `timeout=120`、且没有 `llm_profile_rows` —— 于是：
    //   · 设置页显示"当前模型 deepseek"，与引擎真实状态不符（用户反复报的"没保存"）；
    //   · 输入框模型选择器拿不到带 `kind` 的档案行，三档分组退化成 provider 覆盖后的单条。
    // 复用 `config_get` 的同一份计算（不另写一套，避免两处漂移），只取这四个键。
    {
        let rust_view = crate::gateway::config::config_get(ctx);
        let keys = [
            "llm",
            "llm_profiles",
            "llm_profile_rows",
            "llm_request_timeout_seconds",
        ];
        for key in keys {
            if let Some(value) = rust_view.get(key).cloned() {
                obj.insert(key.to_string(), value.clone());
                if let Some(inner) = obj.get_mut("config").and_then(|v| v.as_object_mut()) {
                    inner.insert(key.to_string(), value);
                }
            }
        }
    }
    Ok(py)
}

/// `onboarding.status` 的**读侧覆盖**：用 Rust 的执行事实回答「模型是否配好」。
///
/// 只改四个语义明确的键，其余（渠道/搜索/图像/语音…）仍由侧车回答 ——
/// 「谁消费、谁提供」的同源边界与 [`overlay_engine_owned_sections`] 一致。
///
/// 判据（全部来自执行侧，不猜）：
///   · `hasConfig`：`config.yaml` 真实存在，或 `Config::load()` 能读出主模型；
///   · `llmConfigured`：`effective_model_fields` 解析出非空 provider + model，
///     且不处于 `action_required` 状态；
///   · `llmSource`：有 active 档案时记 `config`，否则保留侧车结论；
///   · `llmEnvKey`：仅在 provider 要求密钥时才保留侧车的环境变量名。
fn overlay_onboarding_llm_truth(
    ctx: &GatewayContext,
    py_res: Result<Value, RpcError>,
) -> Result<Value, RpcError> {
    let mut py = py_res?;
    let cfg = crate::persistence::config::Config::load().unwrap_or_else(|_| ctx.config.clone());
    let Some(obj) = py.as_object_mut() else {
        return Ok(py);
    };
    let (provider, model, _base_url) = crate::model::selector::effective_model_fields(&cfg);
    let configured = !provider.trim().is_empty() && !model.trim().is_empty();
    let config_on_disk = crate::persistence::config::Config::config_path().exists();
    obj.insert(
        "hasConfig".to_string(),
        Value::Bool(config_on_disk || configured),
    );
    obj.insert("llmConfigured".to_string(), Value::Bool(configured));
    if configured {
        obj.insert("llmSource".to_string(), Value::String("config".to_string()));
    }
    Ok(py)
}

/// `config.patch` / `config.patch.safe` 的**双写桥**（Phase 2 根因修复）。
///
/// 侧车在线时这两个方法由 Python 处理（`PY_FIRST_METHODS`），写的是
/// `%LOCALAPPDATA%\Marguerite\pyengine-home\default\config.toml`；而 Rust 执行侧
/// （计划执行器 / 记忆 / 命名 / Bloom / 自学习 / 路由）读的是
/// `~/.marguerite/config.yaml`。只代理不镜像 → 设置页显示保存成功，引擎行为毫无变化
/// （用户口径的「开了没生效」）。
///
/// 语义约定：
/// - **仅在 Python 成功返回后**镜像（Python 校验失败 = 什么都不写，fail-closed）；
/// - Rust 未识别的键由 `config_patch_local` 静默忽略，不需要维护第二份键表；
/// - `restartRequired` 取并集、`linked` 合并去重（Rust 的进程级缓存只有它自己知道）；
/// - 镜像失败如实回 `mirrored:false` + `mirrorError`，绝不伪装成成功。
fn mirror_config_write(
    ctx: &GatewayContext,
    py_res: Result<Value, RpcError>,
    params: &Value,
) -> Result<Value, RpcError> {
    let mut py = py_res?;
    let mirror = gateway_config::config_patch_local(ctx, params);
    let mirror_ok = mirror.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let Some(obj) = py.as_object_mut() else {
        return Ok(py);
    };
    obj.insert("mirrored".to_string(), json!(mirror_ok));
    // Python 是真正落盘 `config.toml`（WebUI 读源）的一方，它回的 ignoredKeys /
    // ignoredDetails 覆盖 Python 认识而 Rust 不认识的键，信息更完整。
    // 只在 Python 缺字段时回退 Rust 镜像结果，绝不反向覆盖：旧逻辑用
    // `mirror.changed == false` 覆盖，会把 Python 已应用的键（如 skills.filter_enabled）
    // 误报成「被忽略」，与本轮「回包不许撒谎」的修法相反。
    if obj.get("ignoredKeys").is_none() {
        if let Some(keys) = mirror.get("ignoredKeys") {
            obj.insert("ignoredKeys".to_string(), keys.clone());
        }
    }
    if obj.get("ignoredDetails").is_none() {
        if let Some(details) = mirror.get("ignoredDetails") {
            obj.insert("ignoredDetails".to_string(), details.clone());
        }
    }
    if !mirror_ok {
        obj.insert(
            "mirrorError".to_string(),
            mirror
                .get("error")
                .cloned()
                .unwrap_or_else(|| json!("config.yaml 镜像写入失败")),
        );
        return Ok(py);
    }
    if mirror
        .get("restartRequired")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        obj.insert("restartRequired".to_string(), json!(true));
    }
    let mut linked: Vec<String> = obj
        .get("linked")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(extra) = mirror.get("linked").and_then(Value::as_array) {
        for v in extra.iter().filter_map(Value::as_str) {
            if !linked.iter().any(|x| x == v) {
                linked.push(v.to_string());
            }
        }
    }
    if !linked.is_empty() {
        obj.insert("linked".to_string(), json!(linked));
    }
    Ok(py)
}

/// `onboarding.router.configure` / `onboarding.ensemble.configure` 的双写桥。
///
/// 在线时 Python 负责它真正消费的 `squilla_router.*` / `llm_ensemble.*`；
/// Rust 同时把同一份参数镜像到 `model_routing.*` / `bloom.*`，否则：
/// - 设置页下一轮 `config.get` 读不到 Python 的写入（旧的 RUST_FIRST 恒抢答）；
/// - Rust 对话路径读不到 `bloom.parallel_enabled`，开了融合也进不了 Bloom。
///
/// fail-closed：Python 失败时原样透传错误，不做镜像；镜像失败如实回
/// `mirrored:false` + `mirrorError`，绝不复述成成功。
fn mirror_onboarding_configure(
    ctx: &GatewayContext,
    py_res: Result<Value, RpcError>,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    let mut py = py_res?;
    // Python 用结构化 `ok:false` 表达业务失败时也不镜像：只镜像真正成功的写入。
    if py.get("ok").and_then(Value::as_bool) == Some(false) {
        return Ok(py);
    }
    let mirror = if method == "onboarding.router.configure" {
        onboarding::mirror_router_configure(ctx, params)
    } else {
        onboarding::mirror_ensemble_configure(ctx, params)
    };
    let mirror_ok = mirror.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let Some(obj) = py.as_object_mut() else {
        return Ok(py);
    };
    obj.insert("mirrored".to_string(), json!(mirror_ok));
    if !mirror_ok {
        obj.insert(
            "mirrorError".to_string(),
            mirror
                .get("error")
                .cloned()
                .unwrap_or_else(|| json!("config.yaml 镜像写入失败")),
        );
        return Ok(py);
    }
    if mirror
        .get("restart_required")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        obj.insert("restartRequired".to_string(), json!(true));
    }
    Ok(py)
}

/// Python 侧车代理调用（带分档超时）：侧车慢/挂起时快速失败，避免长时间占用
/// 资源。审计 CRT-05：3s 曾是**所有**代理调用的预算，任何 >3s 的侧车方法
/// （大库检索、日志 tail、迁移预览、模型发现、Playwright 验收）都会假超时，
/// 而超时错误又带 `retryable` → 前端自动重放同一份重活。现在只有显式探测 /
/// 状态类方法用 3s，其余用默认预算；非探测超时不再宣称可重试（上游可能仍在跑）。
async fn py_call_timeout(
    c: &'static Arc<PyGatewayClient>,
    method: String,
    params: Value,
) -> Result<Value, RpcError> {
    use std::time::Duration;
    let timeout_secs = py_proxy_timeout_secs(&method);
    match tokio::time::timeout(Duration::from_secs(timeout_secs), c.call(&method, params)).await {
        Ok(res) => res,
        Err(_) => {
            let probe = timeout_secs == PY_PROXY_PROBE_BUDGET_SECS;
            let message = if probe {
                format!("Python 侧车响应超时（{method}，{timeout_secs}s 探测预算）")
            } else {
                format!(
                    "Python 侧车响应超时（{method}，{timeout_secs}s）；上游可能仍在执行，\
                     请先确认结果再决定是否重试"
                )
            };
            let err = RpcError::internal(&message);
            Err(if probe {
                err.with_retryable(true, Some(RETRY_AFTER_MS))
            } else {
                err.with_retryable(false, None)
            })
        }
    }
}

/// 代理超时按方法族分档（审计 CRT-05）。
///
/// 末段是探测 / 状态类动词才用 3s，外加唯一精确放行的 `config.get`；其余一律给
/// 默认预算。判定不做「前缀白名单」——前缀白名单正是把
/// `render/export/load/preview` 误判成只读的根因。
fn py_proxy_timeout_secs(method: &str) -> u64 {
    let verb = method.rsplit('.').next().unwrap_or(method);
    // `config.get` 在上游是同步读内存配置字典（rpc/registry.py `_config_get`），
    // 但末段 `get` 也可能属于重方法，故只对这一个已核实的轻量方法精确放行。
    let fast_read =
        matches!(verb, "ping" | "probe" | "status" | "health" | "whoami") || method == "config.get";
    if fast_read {
        PY_PROXY_PROBE_BUDGET_SECS
    } else {
        PY_PROXY_DEFAULT_BUDGET_SECS
    }
}

/// `sandbox.policy.update`（Rust-first）：basePolicyVersion 冲突返回 POLICY_VERSION_CONFLICT + currentPolicy
async fn sandbox_policy_update(params: &Value) -> Result<Value, RpcError> {
    let base_version = params
        .get("basePolicyVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let policy = params.get("policy").cloned().unwrap_or_default();
    match policy_store::policy_update(base_version, policy) {
        Ok(p) => Ok(p),
        Err(e) if e.starts_with(policy_store::POLICY_VERSION_CONFLICT) => {
            let current: Value = e
                .split_once('|')
                .and_then(|(_, rest)| serde_json::from_str(rest).ok())
                .unwrap_or_else(|| json!({}));
            Err(RpcError::new(
                policy_store::POLICY_VERSION_CONFLICT,
                "沙箱策略版本冲突（页面已刷新为最新策略，请重试）",
            )
            .with_details(json!({ "currentPolicy": current })))
        }
        Err(e) => Err(RpcError::internal(&e)),
    }
}

/// `sandbox.path.pick` → 代理到 sandbox_paths 模块。
async fn sandbox_path_pick(params: &Value) -> Result<Value, RpcError> {
    sandbox_paths::sandbox_path_pick(params).await
}

/// `sandbox.path.list` → 代理到 sandbox_paths 模块。
async fn sandbox_path_list(params: &Value) -> Result<Value, RpcError> {
    sandbox_paths::sandbox_path_list(params).await
}

/// `sandbox.path.create-directory` → 代理到 sandbox_paths 模块。
async fn sandbox_path_create_directory(params: &Value) -> Result<Value, RpcError> {
    sandbox_paths::sandbox_path_create_directory(params).await
}

/// `sandbox.path.search` → 代理到 sandbox_paths 模块。
async fn sandbox_path_search(params: &Value) -> Result<Value, RpcError> {
    sandbox_paths::sandbox_path_search(params).await
}

// ── 电脑操控 RPC（W6.5）：阻塞 UIA 调用的异步外壳 ─────────────────────────
//
// 三个方法都必须用 `spawn_blocking`：UIA 单次调用最长 10s（`UIA_CALL_TIMEOUT`），
// 在 tokio worker 上直接跑会把同一运行时的其它 WS RPC 一起卡住。desktop 模块
// 返回的是 `{code,message,data}` 业务信封（不是 `RpcError`），故此处只透传成功值；
// 仅 blocking 任务本身 panic/取消时才降级为 `INTERNAL_ERROR`（绝不假装成功）。

/// `desktop.a11y` → 控件树（阻塞 UIA 读树）。
async fn desktop_a11y_rpc(params: Value) -> Result<Value, RpcError> {
    match tokio::task::spawn_blocking(move || desktop::desktop_a11y(&params)).await {
        Ok(v) => Ok(v),
        Err(e) => Err(RpcError::internal(&format!(
            "desktop.a11y 的 blocking 任务未完成: {e}"
        ))),
    }
}

/// `desktop.action` → UI 动作回执（阻塞 UIA/COM，含 observe→act→verify）。
async fn desktop_action_rpc(ctx: GatewayContext, params: Value) -> Result<Value, RpcError> {
    match tokio::task::spawn_blocking(move || desktop::desktop_action(&ctx, &params)).await {
        Ok(v) => Ok(v),
        Err(e) => Err(RpcError::internal(&format!(
            "desktop.action 的 blocking 任务未完成: {e}"
        ))),
    }
}

/// `desktop.windows` → 可见顶层窗口列表（阻塞 `EnumWindows`）。
async fn desktop_windows_rpc() -> Result<Value, RpcError> {
    match tokio::task::spawn_blocking(desktop::desktop_windows).await {
        Ok(v) => Ok(v),
        Err(e) => Err(RpcError::internal(&format!(
            "desktop.windows 的 blocking 任务未完成: {e}"
        ))),
    }
}

/// 智能体写操作错误码 → 语义化消息（agents.create/update/delete 业务错误映射）
fn agent_rpc_err(code: String) -> RpcError {
    let msg = match code.as_str() {
        "agent.exists" => "Agent already exists",
        "agent.not_found" => "Agent not found",
        "agent.builtin_immutable" => "Builtin agent is immutable",
        _ => &code,
    };
    RpcError::new(&code, msg)
}

/// 台账实测预算的剩余比例（未配置预算 → `None`，退回会话态口径）。
///
/// 为什么必须走台账：`SessionState.budget.tokens_used/usd_used` 全仓无人写入（恒 0），
/// 直接读会让预算降档永不触发；真实用量与用户设的阈值都在 `usage` 台账。
fn budget_snapshot_ratio() -> Option<f64> {
    crate::usage::tightest_budget_snapshot().map(|b| b.remaining_ratio)
}

/// 会话预算视图：**有实测快照（用户配过预算）时以台账为准**，否则回退会话态。
///
/// 返回的 `budget_source` 如实标注口径来自哪一侧，避免「改了会话态却看不到变化」
/// 这类困惑（两侧都存在时展示的是真正生效的那一侧）。
fn budget_json(
    s: &crate::model::tier::SessionState,
    snap: Option<&crate::usage::BudgetSnapshot>,
) -> Value {
    match snap {
        Some(b) => {
            let budget = s.budget.clone().with_measured_snapshot(
                b.tokens_cap,
                b.usd_cap,
                b.tokens_used,
                b.usd_used,
            );
            json!({
                "tokens_cap": budget.tokens_cap,
                "usd_cap": budget.usd_cap,
                "tokens_used": budget.tokens_used,
                "usd_used": budget.usd_used,
                "remaining_ratio": budget.remaining_ratio(),
                "state": budget.state().as_str(),
                "budget_source": "usage_ledger",
                "budget_session": b.session,
                "since_ms": b.since_ms,
            })
        }
        None => json!({
            "tokens_cap": s.budget.tokens_cap,
            "usd_cap": s.budget.usd_cap,
            "tokens_used": s.budget.tokens_used,
            "usd_used": s.budget.usd_used,
            "remaining_ratio": s.budget.remaining_ratio(),
            "state": s.budget.state().as_str(),
            "budget_source": "session_state",
        }),
    }
}

/// Rust 端方法同步实现（Phase 2 状态方法 + Phase 3 空台账占位 + 融合：技能/记忆/渠道）
/// Python 方法在"没有客户端可转发"时的错误。
///
/// 关键区别（2026-10-22）：侧车**正在启动**（约 6 秒窗口）时，前端应显示
/// "初始化中"并自动重试，**而不是弹错误** —— 否则用户看到的就是
/// "一启动先报错，点重试才连上"。只有 `Ready`/`Failed` 才是真的不可用，
/// 那时必须如实回 `NOT_IMPLEMENTED`。
/// 侧车**真的不可用**（已失败 / 已就绪但客户端缺失）时的专用错误码。
///
/// 这里不能回落 `NOT_IMPLEMENTED`，那会把「引擎没启动」说成「方法没实现」：
/// UI 层 `markMethodUnavailable` 会据此把方法标记为**永久不可用**，侧车恢复后
/// 也不会再试。这是状态语义错误，不是能力缺失。`retryable=true` +
/// `retry_after_ms` 让调用方可以退避重试，`details` 带真实方法名与原因。
const SIDECAR_UNAVAILABLE: &str = "SIDECAR_UNAVAILABLE";

/// 侧车不可用的建议重试间隔（毫秒）。
const SIDECAR_UNAVAILABLE_RETRY_AFTER_MS: u64 = 2000;

fn py_unavailable(method: &str) -> RpcError {
    match server::sidecar_phase() {
        server::SidecarPhase::Starting => RpcError::new(
            "SIDECAR_STARTING",
            format!("`{method}` 依赖 Python 引擎，它仍在启动中（通常 3–10 秒），请稍候"),
        ),
        phase => sidecar_unavailable_error(method, phase),
    }
}

/// 构造「侧车已不可用」错误（纯函数，便于行为测试；不读全局阶段）。
fn sidecar_unavailable_error(method: &str, phase: server::SidecarPhase) -> RpcError {
    let reason = match phase {
        server::SidecarPhase::Failed => "sidecar_failed",
        server::SidecarPhase::Ready => "sidecar_offline",
        server::SidecarPhase::Starting => "sidecar_starting",
    };
    RpcError {
        code: SIDECAR_UNAVAILABLE.to_string(),
        message: format!("`{method}` 依赖 Python 引擎，侧车当前不可用（{reason}），恢复后可重试"),
        details: Some(Box::new(json!({ "method": method, "reason": reason }))),
        retryable: Some(true),
        retry_after_ms: Some(SIDECAR_UNAVAILABLE_RETRY_AFTER_MS),
        accepted: None,
    }
}

/// 渠道 RPC 的降级台账（**自描述**：`degraded: true` + 真实 `degradedReason`）。
///
/// 形状保持既有字段（`channels` / `pairings` / `boot_id`），前端可无感；
/// 新增的只有 reason 的语义 —— 它不再把「Rust 只是桩」说成「侧车不可用」。
fn channels_degraded(method: &str) -> Value {
    channels_degraded_with(method, &channels_degraded_reason(method))
}

/// 用**指定原因**构造渠道降级台账（侧车调用失败时由调用方传入真实错误）。
fn channels_degraded_with(method: &str, reason: &str) -> Value {
    match method {
        "channels.status" => json!({
            "channels": [],
            "boot_id": uuid::Uuid::new_v4().to_string(),
            "degraded": true,
            "degradedReason": reason,
        }),
        "channels.pairings" => json!({
            "pairings": [],
            "degraded": true,
            "degradedReason": reason,
        }),
        _ => json!({
            "channels": [],
            "degraded": true,
            "degradedReason": reason,
        }),
    }
}

/// 渠道降级的**真实原因**（审计 AUD-02 的核心：reason 不得撒谎）。
///
/// - 两条渠道 RPC 都按侧车阶段区分「仍在启动 / 启动失败 / 标记就绪但客户端缺失」。
fn channels_degraded_reason(method: &str) -> String {
    match server::sidecar_phase() {
        server::SidecarPhase::Starting => format!(
            "sidecar_starting: {method} 依赖 Python 侧车，它仍在启动中（通常 3–10 秒），请稍候重试"
        ),
        server::SidecarPhase::Failed => format!(
            "sidecar_unavailable: {method} 依赖 Python 侧车，但侧车启动/握手失败，当前为纯 Rust 降级模式"
        ),
        server::SidecarPhase::Ready => format!(
            "sidecar_client_missing: {method} 侧车已标记就绪但 WS 客户端未注册（网关可能刚重连，请重试）"
        ),
    }
}

/// 解析并校验 routine 的 bot 归属。
///
/// routine 在本 RPC 族里**仅是带 bot 归属的提醒**，`message` 不作为 agent 提示词执行，
/// 到点不会创建模型回合；真正的 agent_turn 定时任务属于另一套侧车 cron 契约。
///
/// - 显式 `agentId` 优先，其次按会话 key `agent:<id>:` 推导；
/// - 有归属时校验 id 合法性，并拒绝「目标会话已属于另一个 bot」；
/// - 显式 `agentId` 可把无归属会话绑定给该 bot；仅 key 推导时只对不存在的会话建行，
///   已存在的旧会话保持 NULL（不硬塞归属）。
fn cron_owner(params: &Value, session: &str) -> Result<Option<String>, (String, String)> {
    let explicit = params
        .get("agentId")
        .or_else(|| params.get("agent_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let explicit_owner = explicit.is_some();
    let Some(owner) =
        explicit.or_else(|| crate::bot::agent_id_from_session_key(session).map(str::to_string))
    else {
        return Ok(None);
    };
    crate::bot::workspace::validate_bot_id(&owner)
        .map_err(|e| ("cron.invalid_agent".to_string(), e))?;
    let db_path = crate::persistence::config::Config::config_dir().join("sessions.db");
    let mut manager = crate::persistence::session::SessionManager::new(&db_path);
    manager.init().map_err(|e| {
        (
            "cron.db_error".to_string(),
            format!("sessions.db 初始化失败: {e}"),
        )
    })?;
    match manager.agent_id_of(session) {
        Ok(Some(existing)) if existing != owner => Err((
            "cron.agent_scope_conflict".to_string(),
            format!("会话 {session} 已属于 bot {existing}，不能注册 bot {owner} 的 routine"),
        )),
        Ok(Some(_)) => Ok(Some(owner)),
        Ok(None) => {
            // 显式 agentId = 用户明确把该会话交给这个 bot，允许绑定；
            // 仅按 key 推导时只对「尚不存在」的会话建行，旧会话保持 NULL（不硬塞归属）。
            let should_bind =
                explicit_owner || manager.get_session(session).ok().flatten().is_none();
            if should_bind {
                manager.bind_agent(session, &owner).map_err(|e| {
                    (
                        "cron.db_error".to_string(),
                        format!("绑定 routine 目标会话失败: {e}"),
                    )
                })?;
            }
            Ok(Some(owner))
        }
        Err(e) => Err((
            "cron.db_error".to_string(),
            format!("读取会话归属失败: {e}"),
        )),
    }
}

/// 提醒归属校验：`cron.run` / `cron.update` / `cron.remove` / `cron_set_enabled` 共用。
///
/// 调用方用显式 `agentId` / `agent_id` 声明当前上下文（本 RPC 族既有的口径：
/// 服务端没有会话主体，身份由请求声明）。`RecallScope` 的矩阵是：NULL 行
/// （旧共享提醒）对两种上下文都可见；声明了 bot 的上下文只看得到自己那一行。
fn cron_scope_denied(params: &Value, reminder_agent: Option<&str>) -> bool {
    let explicit_owner = params
        .get("agentId")
        .or_else(|| params.get("agent_id"))
        .and_then(Value::as_str);
    !crate::bot::RecallScope::from_owner(explicit_owner).includes(reminder_agent)
}

/// `cron.update {id, enabled}`：UI 暂停 / 恢复按钮的真实语义。
///
/// Rust 离线调度没有 "paused" 列：**暂停 = 删除**（`cancel`），恢复 = 用同一
/// `message` / `trigger` 重新注册（`register_for_agent`，会拿到新 id）。不得把
/// `enabled` 当普通更新参数走：`parse_cron_trigger` 会先失败 → 回 `invalid_trigger`，
/// 而前端无条件弹「已暂停 / 已恢复」：参数被静默丢弃、界面报成功。
fn cron_set_enabled(params: &Value, id: &str, enabled: bool) -> Value {
    let mut store = match crate::schedule::ScheduleStore::open_default() {
        Ok(store) => store,
        Err(e) => return json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } }),
    };
    let Some(reminder) = store.all().into_iter().find(|r| r.id == id) else {
        // 暂停态在 Rust 侧就是「行已删」：恢复只能重建，不能假装成功。
        return if enabled {
            json!({
                "ok": false,
                "error": {
                    "code": "cron.resume_unavailable",
                    "message": "该提醒不存在（暂停即删除），无法恢复，请重新创建"
                }
            })
        } else {
            json!({ "ok": false, "error": { "code": "cron.not_found", "message": "提醒不存在" } })
        };
    };
    if cron_scope_denied(params, reminder.agent_id.as_deref()) {
        return json!({
            "ok": false,
            "error": { "code": "cron.agent_scope_conflict", "message": "该提醒归属其他 bot，当前上下文不能修改" }
        });
    }
    if enabled != reminder.fired {
        // 已经是目标状态：幂等 no-op（最终状态与请求一致，不是假成功）。
        return json!({ "ok": true, "id": reminder.id, "enabled": enabled, "changed": false });
    }
    if !store.cancel(id) {
        return json!({
            "ok": false,
            "error": { "code": "cron.cancel_failed", "message": "删除提醒失败（数据库写入错误），状态未变" }
        });
    }
    if !enabled {
        return json!({ "ok": true, "id": id, "enabled": false, "changed": true, "removed": true });
    }
    match store.register_for_agent(
        &reminder.session,
        &reminder.message,
        reminder.trigger,
        now_ms_i64(),
        reminder.agent_id.as_deref(),
    ) {
        Ok(re) => json!({
            "ok": true,
            "id": re.id,
            "enabled": true,
            "changed": true,
            "item": {
                "id": re.id,
                "session": re.session,
                "message": re.message,
                "next_fire_ms": re.next_fire_ms,
            }
        }),
        Err(e) => {
            json!({ "ok": false, "error": { "code": "cron.invalid_rule", "message": e.to_string() } })
        }
    }
}

/// `events.health`（台账 LS-01，审计 R16/R1 量具）：事件总线 + 网关响应回流的只读健康快照。
///
/// 回答的是「丢帧到底发生了没有、界面为什么停在流式中」：
/// - 总线侧字段逐字取自 [`crate::events::bus::EventBus::observability_snapshot`]
///   （丢帧 / 终态丢失 / 待补送队列 / 订阅者与回放缓冲水位）；
/// - `respChannel` 取自 [`crate::gateway::server::resp_overflow_snapshot`]
///   （LS-02 有界通道容量与累计溢出计数）。
///
/// 全部是进程内原子读，不落盘、不联网、无副作用；刻意**不**新造指标——
/// 读数源与 `doctor.status` 内嵌的 `event_bus` 段是同一函数，两处永不漂移。
fn events_health(ctx: &GatewayContext) -> Value {
    let mut v = ctx.bus.observability_snapshot();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ok".to_string(), Value::Bool(true));
        obj.insert(
            "respChannel".to_string(),
            crate::gateway::server::resp_overflow_snapshot(),
        );
    }
    v
}

fn dispatch_rust(ctx: &GatewayContext, method: &str, params: &Value) -> Value {
    match method {
        "health" => system::health(ctx),
        "status" => system::system_status(ctx),
        // 台账 LS-01：长稳量具轨的读数口。见 `events_health` 的语义说明。
        "events.health" => events_health(ctx),
        // S5：宿主（Python 侧车）退出证据。刻意放在 `dispatch_rust` 的最前面，
        // 因为它的语义要求是「**永不**代理到侧车」——侧车本身就是可能已经死掉的那个，
        // 把它代理过去等于向尸体问遗言。
        "host.exit_evidence" => system::host_exit_evidence(),
        // P1-6：侧车资源采样（RSS）。同样永不代理到侧车——它是本机观测值。
        "host.metrics" => system::host_metrics(),
        // BUG-6：`system.status` 与 `status` 同义（webui 设置页调用名），必须真实应答
        "system.status" => system::system_status(ctx),
        "config.get" => gateway_config::config_get(ctx),
        // M2 五段契约诊断：按会话查最近 N 次组装 / 回退原因。
        "prompt.contract.report" => crate::gateway::prompt_experiment::report(params),
        // 统一能量预算：按会话查「本轮固定 / 边际 / 后台开销」与降级、并发数据。
        "budget.energy.report" => crate::agent::energy_budget::report(params),
        "config.plan.get" => gateway_config::config_plan_get(ctx),
        "config.plan.set" => gateway_config::config_plan_set(ctx, params),
        "config.patch.safe" => gateway_config::config_patch_local(ctx, params),
        "config.patch" => gateway_config::config_patch_local(ctx, params),
        "config.effective" => gateway_config::config_get(ctx),
        // ── 内容更新源（Rust 原生：GitHub Release 检查 + update-manifest.json 同步）──
        // 不进入 PY_ENGINE_PREFIXES：内容源与本地 data_dir 只有 Rust 侧知道。
        "update.config.get" => update::update_config_get(),
        "update.config.set" => update::update_config_set(params),
        "update.check" => update::update_check(),
        "update.syncContent" => update::update_sync_content(ctx, params),
        // ── 运行时模式（`mode.switch` 由异步分支处理；这里只读）──
        "mode.get" => gateway_mode::mode_get(),
        // 能力画像：只读投影，不改变运行时门控（见 mode::capability_profile）。
        "mode.capabilities" => crate::mode::capability_profile::rpc_mode_capabilities(params),
        "mode.spec" => gateway_mode::mode_spec(),
        "mode.stage" => gateway_mode::mode_stage(params),
        "mode.swarm.get" => gateway_mode::mode_swarm_get(),
        "mode.swarm.set" => gateway_mode::mode_swarm_set(params),

        // ── 模型档案（models.json / ModelSelector）：WebUI 可视可切换 ──
        "models.config_path" => models::models_config_path(),
        "models.config_drift" => models::models_config_drift(),
        "models.config_drift.resolve" => models::models_config_drift_resolve(params),
        "models.profiles.list" => models::models_profiles_list(),
        "models.profiles.set_active" => models::models_profiles_set_active(params),
        "models.profiles.set_copilot" => models::models_profiles_set_copilot(params),
        "models.profiles.add" => models::models_profiles_add(params),
        "models.profiles.remove" => models::models_profiles_remove(params),
        "models.profiles.set_capabilities" => models::models_profiles_set_capabilities(params),
        "models.access.validate" => models::models_access_validate(params),
        "models.access.save" => models::models_access_save(params),
        "model.deepseek.render" => models::deepseek_render_prompt(params),
        "model.deepseek.parse" => models::deepseek_parse_response(params),
        "model.tokenizer.status" => crate::model::tokenizer::status(),
        // 上一次请求实际发出的思考参数（只读、进程级快照）。前端用它回答
        // 「我切了档位，请求体里到底变了什么」——没有这个口子，档位就只能靠感觉。
        "model.effort.last" => crate::model::llm::last_effort_wire(),
        // 多指针轨迹帧（只读）：同一载荷经总线发布为 agent.cluster_frame。
        "mouse.cluster" => crate::gateway::mouse_cluster_rpc::mouse_cluster_rpc(params),
        // DeepSeek 原始输出解析（诊断 / 评测用；不参与正常对话链路）
        // ── 本地模型中心（聚合下载源 + 智能推荐 + 一键部署/启停）──
        "models.local.catalog" => local_models::local_catalog_rpc(params),
        "models.local.recommend" => local_models::local_recommend(params),
        "models.local.download" => local_models::local_download(params),
        "models.local.start" => local_models::local_set_started(params, true),
        "models.local.stop" => local_models::local_set_started(params, false),
        "models.local.remove" => local_models::local_remove(params),
        "models.local.status" => local_models::local_status(params),
        "models.local.system" => local_models::local_system(params),
        "models.local.finetune" => local_models::local_finetune(params),
        "models.local.finetune.list" => local_models::local_finetune_list(params),
        "models.local.finetune.cancel" => local_models::local_finetune_cancel(params),
        "models.gate.check" => shipped_gate::gate_check(params),
        // P1 补齐：模型目录 Rust 回退（侧车离线时前端模型选择器不再空白）
        "models.list" => models::models_list(),
        // ── MCP 服务器管理（Rust config.yaml 持久化；probe 走异步分支）──
        "mcp.servers.list" => mcp::mcp_servers_list(),
        "mcp.servers.status" => mcp::mcp_servers_status(),
        "mcp.servers.add" => mcp::mcp_servers_add(params),
        "mcp.servers.update" => mcp::mcp_servers_update(params),
        "mcp.servers.remove" => mcp::mcp_servers_remove(params),
        // `mcp.servers.setEnabled` 在 async 分支处理（停用要真正停进程/关宿主）。
        // 内置浏览器能力探测（同步，探测 Chromium 可执行文件）
        "browser.status" => crate::browser::gateway::status(),
        "sandbox.status" => sandbox::sandbox_status(ctx),
        "sessions.list" => sessions::sessions_list(ctx, params),
        // 会话可移植性：导出/分享/导入（纯本地文件与 DB 操作，不经侧车）
        "sessions.export" => crate::gateway::sessions_portability::export(params),
        "sessions.import" => crate::gateway::sessions_portability::import(params),
        // 任务复盘：只读 sessions.db 的聚合视图
        "sessions.insights" => crate::gateway::sessions_insights::insights(params),
        // 文件改动：把台账正文算成 unified diff（前端做增绿/删红/改黄渲染）
        "sessions.fileChanges" => crate::gateway::session_changes::file_changes(params),
        // 会话执行时间轴：真实来源聚合 + 后端按时间窗裁剪（范围不是前端过滤）。
        "sessions.timeline" => crate::gateway::session_timeline::timeline(params, &ctx.bus),
        // 范围回退：只回退时间窗内的文件改动，窗外的改动不进入执行集合。
        "sessions.timeline.revert" => crate::gateway::session_timeline::revert_range(params),
        // 团队成员动向：ProgressReporter 进度帧的内存投影
        "team.members" => crate::orchestration::member_registry::snapshot(
            params.get("session").and_then(Value::as_str),
        ),
        // 编队编译（确定性、无模型调用）：与 formation.run 同走异步分派
        // （`ASYNC_ONLY_METHODS`），同步 dispatch 不再重复实现一份。
        // 治理/编队事件按会话查询（`team.dispatch.decided` / `governance.quality_metrics`
        // 等）。数据源是进程内有界台账，不依赖侧车、不读盘。
        "governance.events" => {
            let kinds: Vec<String> = match params.get("kinds") {
                Some(Value::String(single)) => vec![single.clone()],
                Some(Value::Array(items)) => items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect(),
                _ => Vec::new(),
            };
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_LIMIT) as usize;
            crate::governance::settlement::query(
                params.get("session").and_then(Value::as_str),
                &kinds,
                limit,
            )
        }
        // 交付回执：一回合的改动 / 产物 / 验证 / 用量（只读既有台账）
        "task.receipt" => crate::gateway::task_receipt::task_receipt(params),
        // P0-5 项目现状总览：get 只读；apply 是正式文件唯一写入口；ensure 只建骨架
        "bigPicture.get" => crate::gateway::big_picture_rpc::big_picture_get(params),
        "bigPicture.apply" => crate::gateway::big_picture_rpc::big_picture_apply(params),
        "bigPicture.ensure" => crate::gateway::big_picture_rpc::big_picture_ensure(params),
        // ── 线 A · 代码审查报告 ────────────────────────────────────────────
        // 数据源唯一：`sessions.fileChanges`（`core/src/review/mod.rs` 内部复用同一
        // 函数，绝不另读一遍 git）。`fix_patch` 已在此处先验过 `git apply --check`。
        "review.diff" => crate::review::review_diff(params),
        // 逐条修复：applied / skipped / failed 三分；不存在的 id → 整体 NOT_FOUND 且零写盘。
        "review.applyFix" => crate::review::apply::apply_fixes(params),
        // base-branch 审查：解析 base 的 upstream（若领先）→ `git merge-base` →
        // 只审「实际会合入的改动」。直接 `git diff main` 会把上游提交算成你删的。
        "review.baseBranch" => crate::review::base_branch::review_base_branch(params),
        // ── W1 红队盲审（`governance::critic`；进程内台账，离线确定性盲审预检）──
        "review.start" => crate::governance::critic::rpc_start(params),
        "review.get" => crate::governance::critic::rpc_get(params),
        "review.list" => crate::governance::critic::rpc_list(params),
        "review.resolve" => crate::governance::critic::rpc_resolve(params),
        // ── W2 蓝图门（`governance::blueprint`；复杂/创意任务先审批后执行）──
        "blueprint.analyze" => crate::governance::blueprint::rpc_analyze(params),
        "blueprint.draft" => crate::governance::blueprint::rpc_draft(params),
        "blueprint.get" => crate::governance::blueprint::rpc_get(params),
        "blueprint.list" => crate::governance::blueprint::rpc_list(params),
        "blueprint.approve" => crate::governance::blueprint::rpc_approve(params),
        "blueprint.reject" => crate::governance::blueprint::rpc_reject(params),
        "blueprint.revise" => crate::governance::blueprint::rpc_revise(params),
        // ── 线 B · 小程序工程生成器 ──────────────────────────────────────────
        // 三平台（wechat/douyin/alipay）模板经 include_str! 编译期内嵌，scaffold
        // 重跑同 root 恒不覆盖（overwritten 恒空）；diagnose/fix 走确定性规则集，
        // fix 之后同一 root 再 diagnose，issues.len() 必须严格减少（单测钉死）。
        "miniapp.scaffold" => crate::miniapp::scaffold::scaffold(params),
        "miniapp.diagnose" => crate::miniapp::diagnose::diagnose(params),
        "miniapp.fix" => crate::miniapp::diagnose::fix(params),
        // 线 D：注册表（ctx 用于取 exe 路径与版本）
        "registry.register" => crate::platform::registry::register(ctx),
        "registry.status" => crate::platform::registry::status(ctx),
        "registry.unregister" => crate::platform::registry::unregister(ctx),
        // ── 线 C · 任务悬浮球 ─────────────────────────────────────────────
        // 核心侧只出「状态 + 事件」；窗口（label=task-ball / conversation-float）
        // 在桌面壳 `gui/src-tauri` 里由 `taskBall.*` RPC 触发创建。
        "taskBall.status" => {
            // 懒订阅点：任一次 status 调用把「任务终态 → 提醒」的总线订阅装上
            // （安装点本应在网关 boot 的 `server.rs`，那不属于本工作包的文件集；
            //  幂等 + 无运行时时静默跳过，见 `task_ball::install_bus_subscription`）。
            crate::gateway::task_ball::install_bus_subscription(&ctx.bus);
            crate::gateway::task_ball::status(ctx)
        }
        "taskBall.show" => crate::gateway::task_ball::show(params),
        "taskBall.hide" => crate::gateway::task_ball::hide(params),
        "taskBall.focusConversation" => crate::gateway::task_ball::focus_conversation(params),
        // 复用既有 `sessions.create` 链路（同一条落库 + 台账 + 刷新事件），不另写一份。
        "taskBall.createTask" => crate::gateway::task_ball::create_task(ctx, params),
        // 直达回执页：把该会话的未读提醒标记已读，再次 status 不再返回。
        "taskBall.openResult" => crate::gateway::task_ball::open_result(params),
        // ── 桌面窗口编排（多屏 / 多窗口）───────────────────────────────────
        // 宿主由桌面壳注入（`window_host::install_host`）；CLI / TUI / 纯网关下
        // 五个方法一律如实回 UNAVAILABLE + reason:"HOST_UNAVAILABLE"。
        "window.monitors" => crate::gateway::window_host::monitors(params),
        "window.list" => crate::gateway::window_host::list(params),
        "window.open" => crate::gateway::window_host::open_view(params),
        "window.place" => crate::gateway::window_host::place(params),
        "window.close" => crate::gateway::window_host::close(params),
        // 用户规则：本地 Markdown 读写（Python 侧车无实现）
        "rules.list" => crate::rules::rules_list(params),
        "rules.get" => crate::rules::rules_get(params),
        "rules.save" => crate::rules::rules_save(params),
        "rules.delete" => crate::rules::rules_delete(params),
        // `@` 上下文引用：候选搜索（文件/目录/规则/历史会话），渲染在 user 消息尾部
        "context.references" => crate::gateway::context_refs::references(params),
        method if method.starts_with("session_refs.") => {
            match crate::gateway::session_refs::dispatch(method, params) {
                Ok(value) => value,
                Err(error) => json!({
                    "ok": false,
                    "error": {
                        "code": error.code,
                        "message": error.message,
                        "details": error.details,
                    }
                }),
            }
        }
        // P1 补齐：会话增删查 Rust 回退（侧车离线时前端无法建删会话）
        "sessions.create" => sessions::sessions_create(ctx, params),
        "sessions.delete" => sessions::sessions_delete(ctx, params),
        "sessions.get" => sessions::sessions_get(ctx, params),
        // 会话订阅 fast ack：真实项目根 + 诚实降级（Rust 没有实时流缓冲）。
        "sessions.messages.subscribe" => sessions::messages_subscribe(params),
        // snapshot / hydrate 只在 async dispatch 提供（在线代理侧车、离线诚实降级），
        // 见 ASYNC_ONLY_METHODS —— 不保留第二份同步实现：同步路径固定回
        // `hydration_complete:true` + 空事件，等于对前端谎报「已完整水合」。
        "chat.history" => sessions::chat_history(ctx, params),
        // 工具目录：必须来自**真实注册表**（`workspace::tools_catalog`），不得派发到
        // `tools::tools_catalog` 的硬编码 23 条列表——那里面 `file_read` / `terminal_exec`
        // / `kb_search` 等名字在真实工具面上根本不存在，前端「工具与能力」展示的是编造的
        // 工具名，且因缺 `source` 字段导致 MCP 来源徽标恒不显示。只允许这一个实现。
        "tools.catalog" => workspace::tools_catalog(),
        // 工具面 patch 层（热启停）：补丁写盘后**下一轮**新建的编排器即生效，无需重启。
        "tools.patch.get" => workspace::tools_patch_get(),
        "tools.patch.set" => workspace::tools_patch_set(params),
        // 工具副作用账本运维面（P1）：查看未核验条目 + 显式 resolve。
        "tools.ledger.list" => crate::gateway::ledger::ledger_list(params),
        "tools.ledger.resolve" => crate::gateway::ledger::ledger_resolve(params),
        // 工作区根 / 绑定状态（P0-1b）：未绑定时把「文件会落到哪、怎么绑定」
        // 如实告诉用户，而不是只丢一个泛泛失败。
        "workspace.status" => workspace::workspace_status(params),
        // ── 宝塔面板凭据（baota_login 的落盘目标；btpanel-mcp 启动/调用时自动读取）──
        "baota.credentials.set" => baota::baota_credentials_set(params),
        "baota.credentials.get" => baota::baota_credentials_get(),
        "baota.credentials.clear" => baota::baota_credentials_clear(),
        // ── 智能体（真实台账：agents.json 持久化，替换硬编码空数组）──
        "agents.list" => crate::agent::store::list(),
        "agents.get" => {
            let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
            match crate::agent::store::get(id) {
                Some(v) => v,
                None => json!({ "error": "Agent not found", "code": "agent.not_found" }),
            }
        }
        // ── 一句话许愿解析（R68）──
        // 纯规则、零 LLM：把一句口语翻成六要素契约 + 任务 DAG。
        // 前端可用它在发送前「预览我要干什么」，也可用于诊断「为什么模型理解偏了」。

        // ── 专家团队（行业领军人经验蒸馏的专家档案库 + 用户画像抽取）──
        "experts.list" => team::experts_list(params),
        "agent.profile.analyze" => team::agent_profile_analyze(params),
        "agent.profile.auto" => team::agent_profile_auto(),
        // 主智能体能力自检：真实工具/MCP/技能/内置面/人设来源。
        // 存在的理由：用户问「你知道自己能操控浏览器/终端/编辑器吗」「到底有没有
        // 加载我的智能体定义」时，答案必须是可核对的数字，而不是模型的记忆。
        "agent.selfcheck" => crate::agent::capability::selfcheck(params),
        // 稀疏激活能力路由：按会话查决策 + 30 天使用分布（只读进程内/DB 台账）
        "capability.router.report" => crate::agent::sparse_activation::rpc_report(params),
        "capability.router.usage" => crate::agent::sparse_activation::rpc_usage(params),
        // ── 定时任务（cron.*）：连接 schedule 模块真实 CRUD ────────────────
        // R5/R1：cron.list 不得返回硬编码空数组 { items: [] }（假性完成），
        // 必须调用 schedule 模块的完整 Reminder CRUD。
        // 借鉴 wemux「server 不执行代码，只做 orchestration」原则：
        // 网关层做 dispatch + 序列化，schedule 模块持有状态。
        "cron.list" => {
            // 离线兜底（侧车在线时已被上面的代理拦走）。**返回数组**：前端
            // `useCronJobs` 与 App.vue 的「受影响定时任务数」都按数组读；
            // 时间主字段是 ISO `next_run`（`next_fire_ms` 保留兼容）。
            match crate::schedule::ScheduleStore::open_default() {
                Ok(store) => {
                    let items: Vec<Value> = store
                        .all()
                        .iter()
                        .map(|r| {
                            let next_run = ms_to_rfc3339(r.next_fire_ms);
                            let (schedule_kind, schedule_raw) = match &r.trigger {
                                crate::schedule::ReminderTrigger::After { seconds } => {
                                    ("after", json!(seconds))
                                }
                                crate::schedule::ReminderTrigger::At { ts_ms } => {
                                    ("at", json!(ts_ms))
                                }
                                crate::schedule::ReminderTrigger::Every { interval_seconds } => {
                                    ("every", json!(interval_seconds))
                                }
                            };
                            json!({
                                "id": r.id,
                                "name": r.message,
                                "enabled": !r.fired,
                                "session": r.session,
                                "message": r.message,
                                "agentId": r.agent_id,
                                "agent_id": r.agent_id,
                                "next_run": next_run,
                                // 本地时区可读值：存储/传输始终是 UTC epoch，展示按用户真实时区。
                                "next_run_local": crate::schedule::runner::local_time(r.next_fire_ms),
                                // 启动补跑语义（UI 可直接展示，不是静默行为）。
                                "catch_up_policy": crate::schedule::MISSED_CATCH_UP_POLICY,
                                "last_run": if r.fired { next_run.clone() } else { Value::Null },
                                "lastStatus": if r.fired { json!("ok") } else { Value::Null },
                                "payloadKind": "reminder",
                                "payload_kind": "reminder",
                                "scheduleKind": schedule_kind,
                                "schedule_kind": schedule_kind,
                                "scheduleRaw": schedule_raw.to_string(),
                                "schedule_raw": schedule_raw.to_string(),
                                "trigger": {
                                    "kind": r.trigger.kind(),
                                    "value": schedule_raw,
                                },
                                "created_at_ms": r.created_at_ms,
                                "next_fire_ms": r.next_fire_ms,
                                "fired": r.fired,
                                "source": "rust_schedule_store",
                            })
                        })
                        .collect();
                    Value::Array(items)
                }
                Err(e) => {
                    json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                }
            }
        }
        "cron.create" => {
            let session = params
                .get("session")
                .and_then(Value::as_str)
                .unwrap_or("default");
            let message = params.get("message").and_then(Value::as_str).unwrap_or("");
            let trigger = parse_cron_trigger(params);
            let owner = match cron_owner(params, session) {
                Ok(owner) => owner,
                Err((code, message)) => {
                    return json!({ "ok": false, "error": { "code": code, "message": message } })
                }
            };
            match trigger {
                Ok(t) => match crate::schedule::ScheduleStore::open_default() {
                    Ok(mut store) => match store.register_for_agent(
                        session,
                        message,
                        t,
                        now_ms_i64(),
                        owner.as_deref(),
                    ) {
                        Ok(reminder) => json!({ "ok": true, "item": {
                            "id": reminder.id,
                            "session": reminder.session,
                            "message": reminder.message,
                            "agentId": reminder.agent_id,
                            "agent_id": reminder.agent_id,
                            "payloadKind": "reminder",
                            "payload_kind": "reminder",
                            "trigger": { "kind": reminder.trigger.kind() },
                            "created_at_ms": reminder.created_at_ms,
                            "next_fire_ms": reminder.next_fire_ms,
                            "fired": reminder.fired,
                        }}),
                        Err(e) => {
                            json!({ "ok": false, "error": { "code": "cron.invalid_rule", "message": e.to_string() } })
                        }
                    },
                    Err(e) => {
                        json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                    }
                },
                Err(msg) => {
                    json!({ "ok": false, "error": { "code": "cron.invalid_trigger", "message": msg } })
                }
            }
        }
        "cron.update" => {
            // 更新提醒：先删后建（schedule 模块无 update，cancel + register 组合）
            let id = params.get("id").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() {
                json!({ "ok": false, "error": { "code": "cron.missing_id", "message": "id required" } })
            } else if let Some(enabled) = params.get("enabled").and_then(Value::as_bool) {
                // UI 的暂停 / 恢复按钮只发 `{id, enabled}`，不能当普通更新走：
                // `parse_cron_trigger` 会先失败 → 回 `invalid_trigger`，前端却无条件弹
                // 「已暂停 / 已恢复」—— 参数被静默丢弃、界面报成功。
                cron_set_enabled(params, id, enabled)
            } else {
                let message = params.get("message").and_then(Value::as_str).unwrap_or("");
                let trigger = parse_cron_trigger(params);
                match crate::schedule::ScheduleStore::open_default() {
                    Ok(mut store) => {
                        // `cancel` 返回 `false` 有两种成因：id 不存在 / 写库失败。
                        // 不得直接丢掉返回值、接着 register 一条新的 —— 那会让
                        // 「更新一个不存在的提醒」静默变成「创建」，调用方拿到
                        // `ok:true` 和一个完全不同的新 id（操作型假成功）。
                        let Some(existing) = store.all().into_iter().find(|r| r.id == id) else {
                            return json!({
                                "ok": false,
                                "error": { "code": "cron.not_found", "message": format!("提醒 {id} 不存在") }
                            });
                        };
                        // 归属校验必须**排在 `cron_owner` 之前**：`cron_owner` 会
                        // `bind_agent`（写库副作用），被拒的请求不该顺手把目标会话
                        // 绑给请求方 bot。口径与 `cron.run` / `cron.remove` 同一个。
                        if cron_scope_denied(params, existing.agent_id.as_deref()) {
                            return json!({
                                "ok": false,
                                "error": { "code": "cron.agent_scope_conflict", "message": "该提醒归属其他 bot，当前上下文不能修改" }
                            });
                        }
                        let session = params
                            .get("session")
                            .and_then(Value::as_str)
                            .unwrap_or("default");
                        let owner = match cron_owner(params, session) {
                            Ok(owner) => owner,
                            Err((code, message)) => {
                                return json!({ "ok": false, "error": { "code": code, "message": message } })
                            }
                        };
                        match trigger {
                            Ok(t) => {
                                if !store.cancel(id) {
                                    json!({
                                        "ok": false,
                                        "error": { "code": "cron.cancel_failed", "message": "删除旧提醒失败（数据库写入错误），本次未更新" }
                                    })
                                } else {
                                    match store.register_for_agent(
                                        session,
                                        message,
                                        t,
                                        now_ms_i64(),
                                        owner.as_deref(),
                                    ) {
                                        Ok(reminder) => {
                                            json!({ "ok": true, "item": { "id": reminder.id, "session": reminder.session, "agentId": reminder.agent_id, "agent_id": reminder.agent_id } })
                                        }
                                        Err(e) => {
                                            json!({ "ok": false, "error": { "code": "cron.invalid_rule", "message": e.to_string() } })
                                        }
                                    }
                                }
                            }
                            Err(msg) => {
                                json!({ "ok": false, "error": { "code": "cron.invalid_trigger", "message": msg } })
                            }
                        }
                    }
                    Err(e) => {
                        json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                    }
                }
            }
        }
        "cron.remove" => {
            let id = params.get("id").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() {
                json!({ "ok": false, "error": { "code": "cron.missing_id", "message": "id required" } })
            } else {
                match crate::schedule::ScheduleStore::open_default() {
                    Ok(mut store) => match store.all().into_iter().find(|r| r.id == id) {
                        None => json!({
                            "ok": false,
                            "error": { "code": "cron.not_found", "message": format!("提醒 {id} 不存在") }
                        }),
                        Some(reminder) => {
                            // 与 `cron.run` / `cron_set_enabled` 同一归属口径：
                            // 猜中 id 不能删掉别的 bot 的提醒。
                            if cron_scope_denied(params, reminder.agent_id.as_deref()) {
                                json!({
                                    "ok": false,
                                    "error": { "code": "cron.agent_scope_conflict", "message": "该提醒归属其他 bot，当前上下文不能删除" }
                                })
                            } else if !store.cancel(id) {
                                json!({
                                    "ok": false,
                                    "error": { "code": "cron.cancel_failed", "message": "删除提醒失败（数据库写入错误），本次未删除" }
                                })
                            } else {
                                json!({ "ok": true, "id": id, "removed": true })
                            }
                        }
                    },
                    Err(e) => {
                        json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                    }
                }
            }
        }
        "cron.run" => {
            // 手动触发一条提醒：**真投递**（与调度器到点触发同一条通路 ——
            // 写会话历史 + 发总线事件），并返回真实 `runId`。
            //
            // 不得只读 `session`、**忽略 `id`** 查一遍「此刻已到期」的项就回
            // `ok:true`：提醒还没到期时数组恒空，前端 `useCronJobs.runJob` 却照弹
            // 「任务已触发」—— 调用方要的效果没发生，是典型的操作型假成功。
            let id = params.get("id").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() {
                json!({ "ok": false, "error": { "code": "cron.missing_id", "message": "id required" } })
            } else {
                match crate::schedule::ScheduleStore::open_default() {
                    Ok(store) => match store.all().into_iter().find(|r| r.id == id) {
                        None => json!({
                            "ok": false,
                            "error": { "code": "cron.not_found", "message": format!("提醒 {id} 不存在") }
                        }),
                        Some(reminder) => {
                            // 归属校验与到点扫描同一口径：只有本 bot 上下文（或旧共享提醒）
                            // 才能手动触发，避免借用 A 的 id 触发 B 的 routine。
                            if cron_scope_denied(params, reminder.agent_id.as_deref()) {
                                json!({
                                    "ok": false,
                                    "error": { "code": "cron.agent_scope_conflict", "message": "该提醒归属其他 bot，当前上下文不能触发" }
                                })
                            } else {
                                let now = now_ms_i64();
                                // 手动触发不复用 `{id}@{next_fire}`：原定时刻的调度照常保留，
                                // 这次只是「额外立刻执行一次」，两者用不同幂等键落库。
                                let delivery_key = format!("{}@manual@{}", reminder.id, now);
                                let delivery = crate::schedule::DueDelivery {
                                    reminder: reminder.clone(),
                                    delivery_key: delivery_key.clone(),
                                    due_at_ms: reminder.next_fire_ms,
                                    fired_at_ms: now,
                                    missed: false,
                                    next_fire_ms: match reminder.trigger {
                                        crate::schedule::ReminderTrigger::Every { .. } => {
                                            Some(reminder.next_fire_ms)
                                        }
                                        _ => None,
                                    },
                                };
                                let db_path = Config::config_dir().join("sessions.db");
                                let mut sessions =
                                    crate::persistence::session::SessionManager::new(&db_path);
                                match sessions.init() {
                                    Err(e) => json!({
                                        "ok": false,
                                        "error": { "code": "cron.db_error", "message": format!("sessions.db 初始化失败: {e}") }
                                    }),
                                    Ok(()) => {
                                        if crate::schedule::runner::publish_delivery(
                                            &ctx.bus, &sessions, &delivery,
                                        ) {
                                            json!({
                                                "ok": true,
                                                "runId": delivery_key,
                                                "delivered": true,
                                                "item": {
                                                    "id": reminder.id,
                                                    "session": reminder.session,
                                                    "message": reminder.message,
                                                    "agentId": reminder.agent_id,
                                                    "agent_id": reminder.agent_id,
                                                    "dueAt": ms_to_rfc3339(reminder.next_fire_ms),
                                                    "firedAt": ms_to_rfc3339(now),
                                                }
                                            })
                                        } else {
                                            json!({
                                                "ok": false,
                                                "error": { "code": "cron.delivery_failed", "message": "提醒未能写入会话历史，本次未触发" }
                                            })
                                        }
                                    }
                                }
                            }
                        }
                    },
                    Err(e) => {
                        json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                    }
                }
            }
        }
        "cron.runs" => {
            // 运行历史：列出已触发的提醒
            match crate::schedule::ScheduleStore::open_default() {
                Ok(store) => {
                    let fired: Vec<Value> = store.all().iter()
                        .filter(|r| r.fired)
                        .map(|r| json!({ "id": r.id, "session": r.session, "message": r.message, "agentId": r.agent_id, "agent_id": r.agent_id, "fired_at_ms": r.next_fire_ms }))
                        .collect();
                    json!({ "items": fired })
                }
                Err(e) => {
                    json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                }
            }
        }
        // ── sessions 扩展（P0 补齐：必须可达）──
        // 借鉴 wemux「shared 契约 + server orchestration」模式：dispatch 调用
        // sessions 模块，sessions 模块调用 persistence 层，职责分层清晰。
        "sessions.search" => sessions::sessions_search(ctx, params),
        "sessions.abort" => sessions::sessions_abort(ctx, params),
        "sessions.patch" => sessions::sessions_patch(ctx, params),
        "sessions.preview" => sessions::sessions_preview(ctx, params),
        "sessions.reset" => sessions::sessions_reset(ctx, params),
        "sessions.archive" => sessions::sessions_archive(ctx, params),
        "sessions.restore" => sessions::sessions_restore(ctx, params),
        "sessions.subscribe" => sessions::sessions_subscribe(ctx, params),
        "sessions.unsubscribe" => sessions::sessions_unsubscribe(ctx, params),
        // ── 会话分支 / 恢复 / 回放（M2 / P0-2：纯 Rust，读写 sessions.db + 本地台账）──
        "sessions.fork" => assistant::sessions_fork(ctx, params),
        "sessions.forkThroughTurn" => assistant::sessions_fork_through_turn(ctx, params),
        "sessions.resume" => assistant::sessions_resume(ctx, params),
        "sessions.replay" => assistant::sessions_replay(ctx, params),
        // ── 两层助理（L1 全局 / L2 项目）：作用域 / 简报 / 钉住偏好 ──
        // 纯本地文件（assistant_scope.json / assistant_pins.json / user_profile.md），
        // 不经 Python 侧车 —— 侧车离线时助理仍可用。
        "assistant.scope.get" => assistant::scope_get(ctx, params),
        "assistant.scope.set" => assistant::scope_set(ctx, params),
        "assistant.brief.get" => assistant::brief_get(ctx, params),
        "assistant.prefs.list" => assistant::prefs_list(ctx, params),
        "assistant.prefs.pin" => assistant::prefs_pin(ctx, params),
        "assistant.prefs.unpin" => assistant::prefs_unpin(ctx, params),
        // R-02：写回事实的真删除（外部工具的 Markdown 记忆不在此列，见 fn 文档）
        "assistant.facts.delete" => assistant::facts_delete(ctx, params),
        // 本地主动关注（Linger 借鉴）：收件箱、判断、送达记账、回复学习、每日复盘、策略。
        // 全部读写本地 JSON，不新增页面，也不主动弹窗。
        "assistant.proactive.status" => assistant::proactive_status(ctx, params),
        "assistant.proactive.inbox" => assistant::proactive_inbox(ctx, params),
        "assistant.proactive.enqueue" => assistant::proactive_enqueue(ctx, params),
        "assistant.proactive.decide" => assistant::proactive_decide(ctx, params),
        "assistant.proactive.settle" => assistant::proactive_settle(ctx, params),
        "assistant.proactive.reply" => assistant::proactive_reply(ctx, params),
        "assistant.proactive.review" => assistant::proactive_review(ctx, params),
        "assistant.proactive.policy.set" => assistant::proactive_policy_set(ctx, params),
        "providers.status" => {
            // ⚠️ 形状契约：消费方 webui/src/views/OverviewView.vue:629 用
            // `Array.isArray(data?.providers)` 判别，返回**对象**会被直接丢弃 ⇒ 服务商表恒空。
            // 此处为**离线降级**（在线时由 PY_FIRST 走 Python 的 rpc_tools.py 真实现），
            // 因此返回空数组 + degraded 标记，而非形状不符的对象。
            json!({
                "ok": true,
                "providers": [],
                "degraded": true,
                "degradedReason": "sidecar_unavailable: 服务商状态由 Python 侧车提供",
            })
        }
        // `sandbox.resume` / `skills.deps.install` 的 Rust 假实现已删除（W2）：
        // 它们只有 Python 侧车实现（denial-pause 清除 / operator.admin 依赖安装），
        // Rust 不得回 {ok:true} 而没有任何副作用。在线走通用代理，
        // 离线由分派尾部诚实回 NOT_IMPLEMENTED（绝不假装成功）。
        // ── Onboarding 路由/集成配置（设置页模型路由保存）──
        "onboarding.router.configure" => onboarding::onboarding_router_configure(ctx, params),
        "onboarding.ensemble.configure" => onboarding::onboarding_ensemble_configure(ctx, params),
        // v3.1：legacy provider.configure 现在同时接受 webui 发送的 camelCase
        // `model` 字段（只认 modelName/model_name 会导致「保存了但没生效」）
        "onboarding.provider.configure" => onboarding::onboarding_provider_configure(ctx, params),
        // ── 服务商档案（v3：webui 设置页保存主路径）──
        // dispatch_rust 返回 Value；upsert 校验失败时返回 ok:false 结构而非 RpcError，
        // 与 onboarding.provider.configure 的错误语义保持一致。
        "onboarding.llmProfile.upsert" => llm_profile::llm_profile_upsert_value(params),
        "onboarding.llmProfile.activate" => llm_profile::llm_profile_activate_value(ctx, params),
        "onboarding.llmProfile.active.remove" => {
            llm_profile::llm_profile_active_remove(ctx, params)
        }
        // ── 用量（真实台账：每次 LLM 调用经 usage::record 落库，status/query 聚合返回）──
        "usage.status" => crate::usage::status(params),
        // ── 成本估算 + peak/off-peak 时段（成本策略变化启示）──
        "usage.cost" => crate::usage::cost(params),
        // ── 前缀缓存状态（命中率/复用率，供对话页计量条）──
        "cache.status" => cache::cache_status(),
        // 对账台账（§⑤.3：未命中三桶归因 + 能力行 + 冻结前缀读数）
        "cache.stats" => cache::cache_stats(),
        // 冻结前缀计划检查器（请求侧 plan/observe；无参时回 tracker 实测读数）
        "context.inspect" => cache::context_inspect(params),
        "usage.query" => crate::usage::query(params),
        "usage.daily" => {
            crate::usage::daily(params.get("days").and_then(Value::as_u64).unwrap_or(28) as u32)
        }
        // ── M3-D2 FinOps：任务成本卡片 + 会话预算阈值（超限触发升级）──
        "usage.taskCost" => crate::usage::task_cost(params),
        "usage.budget.get" => crate::usage::budget_get(params),
        "usage.budget.set" => crate::usage::budget_set(params),
        // ── W4 长任务实时看板：run 级实时计数器快照（事件走 session.event.run_counters）──
        "usage.runLive" => crate::usage::live_counters::rpc_run_live(params),
        // ── W3 角色路由配置面（config.agent.roles + 进程内覆盖表）──
        "agent.roles.get" => gateway_config::agent_roles_get(ctx),
        "agent.roles.set" => gateway_config::agent_roles_set(ctx, params),
        // ── 三档模型分层 + 会话预算（5c；Rust 原生，持久化 ~/.marguerite/session_state.json）──
        // 与任务 2（会话级思考强度持久化）同生命周期、共用同一 SessionBudget 口径。
        "model.tier.get" => {
            use crate::model::tier::{ModelTier, SessionState, TierRequest, TierRules};
            let s = SessionState::load();
            let rules = TierRules::from_embedded();
            // 本次请求的档位信号（均可选）。给出后 effective_tier 才反映模式/复杂度/延迟；
            // 不给出时退化为"锁定档 + 预算"的保守结论（与旧行为一致，兼容既有调用方）。
            //
            // 为什么必须把请求信号接进来：仅靠会话态算档，会让**每个未锁定的请求都落到均衡档**
            // —— 长程科研与桌宠闲聊享受同一档位，档位分层形同虚设。
            let req = TierRequest {
                mode_hint: params
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .filter(|m| !m.is_empty())
                    .map(str::to_string),
                complex: params
                    .get("complex")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                latency_slo_ms: params
                    .get("latency_slo_ms")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32),
                ..Default::default()
            };
            let decision = s.resolve_tier_with(req, budget_snapshot_ratio());
            json!({
                "locked_tier": s.locked_tier.map(|t| t.as_str()),
                "thinking_effort": s.thinking_effort.reasoning_effort(),
                "effective_tier": decision.tier.as_str(),
                // 可解释选档：为什么落到这一档（设计稿 §3.1 ⑥ 的 RouteDecision.why）
                "tier_reasons": decision.why,
                "budget": budget_json(&s, crate::usage::tightest_budget_snapshot().as_ref()),
                "tiers": {
                    "flagship": rules.chain_for(ModelTier::Flagship),
                    "balanced": rules.chain_for(ModelTier::Balanced),
                    "turbo": rules.chain_for(ModelTier::Turbo),
                }
            })
        }
        "model.tier.set" => {
            use crate::model::thinking::ThinkingEffort;
            use crate::model::tier::{ModelTier, SessionState};
            let mut s = SessionState::load();
            if let Some(t) = params.get("tier").and_then(|v| v.as_str()) {
                s.locked_tier = match t.trim() {
                    "" | "auto" | "none" => None,
                    other => Some(ModelTier::parse(other)),
                };
            }
            if let Some(e) = params.get("thinking_effort").and_then(|v| v.as_str()) {
                s.thinking_effort = ThinkingEffort::from_spec_str(e);
            }
            if let Err(e) = s.save() {
                return json!({
                    "ok": false,
                    "code": "SESSION_STATE_SAVE_FAILED",
                    "error": format!("保存会话状态失败：{e}"),
                });
            }
            json!({
                "ok": true,
                "locked_tier": s.locked_tier.map(|t| t.as_str()),
                "thinking_effort": s.thinking_effort.reasoning_effort(),
                "effective_tier": s.effective_tier().as_str(),
            })
        }
        // 用量台账（会话预算四要素：时间/用量/余额/状态；消灭「积分对不上」）
        "model.ledger" => {
            use crate::model::tier::SessionState;
            let s = SessionState::load();
            let snap = crate::usage::tightest_budget_snapshot();
            budget_json(&s, snap.as_ref())
        }
        "session.budget.get" => {
            use crate::model::tier::SessionState;
            let s = SessionState::load();
            let snap = crate::usage::tightest_budget_snapshot();
            budget_json(&s, snap.as_ref())
        }
        "session.budget.set" => {
            use crate::model::tier::SessionState;
            let mut s = SessionState::load();
            if let Some(tc) = params.get("tokens_cap").and_then(Value::as_u64) {
                s.budget.tokens_cap = tc;
            }
            if let Some(uc) = params.get("usd_cap").and_then(Value::as_f64) {
                s.budget.usd_cap = uc;
            }
            if let Some(tu) = params.get("tokens_used").and_then(Value::as_u64) {
                s.budget.tokens_used = tu;
            }
            if let Some(uu) = params.get("usd_used").and_then(Value::as_f64) {
                s.budget.usd_used = uu.max(0.0);
            }
            if let Err(e) = s.save() {
                return json!({
                    "ok": false,
                    "code": "SESSION_STATE_SAVE_FAILED",
                    "error": format!("保存会话状态失败：{e}"),
                });
            }
            json!({
                "ok": true,
                "remaining_ratio": s.budget.remaining_ratio(),
                "state": s.budget.state().as_str(),
            })
        }
        // ── M3-D1 行为事件：最近活动时间线（审计日志同源，WebUI 时间线视图数据源）──
        "activity.recent" => crate::events::product::recent(
            params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_SEARCH_LIMIT) as usize,
        ),
        // ── 知识图谱（kb.graph.*，全局图单例：实体-关系可视化）──
        "kb.graph.view" => kb::kb_graph_view(),
        "kb.graph.related" => kb::kb_graph_related(params),
        // ── 项目级关系图谱（graph.project.*，一项目一图）──
        "graph.project.list" => kb::graph_project_list(),
        "graph.project.view" => kb::graph_project_view(params),
        "graph.project.save" => kb::graph_project_save(params),
        "graph.project.delete" => kb::graph_project_delete(params),
        "graph.project.analyze" => kb::graph_project_analyze(params),
        // ── 鲸鱼娘桌宠（pet.*，持久化 data_dir/pet_state.json · V2.1 5 方法补齐）──
        "pet.status" => {
            let stored = crate::workbench::pet::status();
            let skin = gateway_pet::get_skin();
            let mood = if agent_is_running() {
                gateway_pet::PetMood::Working
            } else {
                gateway_pet::get_mood()
            };
            let status = gateway_pet::PetStatus {
                skin: skin.as_str().to_string(),
                kind: skin.kind(),
                mood: mood.as_str().to_string(),
                energy: stored.energy,
                affection: stored.affection,
                running: agent_is_running(),
                accent_hex: format!("#{:06x}", skin.accent_hex()),
            };
            serde_json::to_value(status).unwrap_or(json!({}))
        }
        "pet.list" => {
            let list: Vec<gateway_pet::PetSkinEntry> = gateway_pet::SKIN_CATALOG
                .iter()
                .map(|id| gateway_pet::PetSkinEntry::from(*id))
                .collect();
            json!({ "ok": true, "skins": list })
        }
        "pet.setSkin" => {
            let req: gateway_pet::SetSkinReq = match serde_json::from_value(params.clone()) {
                Ok(r) => r,
                Err(e) => return json!({ "ok": false, "error": e.to_string() }),
            };
            let skin = gateway_pet::PetSkinId::parse(&req.skin);
            gateway_pet::set_skin(skin);
            json!({ "ok": true, "skin": skin.as_str() })
        }
        "pet.setMood" => {
            let req: gateway_pet::SetMoodReq = match serde_json::from_value(params.clone()) {
                Ok(r) => r,
                Err(e) => return json!({ "ok": false, "error": e.to_string() }),
            };
            let mood = gateway_pet::PetMood::parse(&req.mood);
            gateway_pet::set_mood(mood);
            json!({ "ok": true, "mood": mood.as_str() })
        }
        "pet.triggerAction" => {
            let req: gateway_pet::TriggerActionReq = match serde_json::from_value(params.clone()) {
                Ok(r) => r,
                Err(e) => return json!({ "ok": false, "error": e.to_string() }),
            };
            let action = match gateway_pet::PetAction::parse(&req.action) {
                Some(a) => a,
                None => {
                    return json!({ "ok": false, "error": format!("未知 pet action: {}", req.action) })
                }
            };
            // 动作 → 情绪映射（单调扩展：允许后续与 workbench::pet 结合推进能量）
            match action {
                gateway_pet::PetAction::Pet | gateway_pet::PetAction::Feed => {
                    // 走原有 workbench::pet 交互链（能量/好感度持久化）；保留兼容入口：
                    // 把 action 字符串喂给 interact（仅接受 pet/feed，对其余返回 Err）
                    let res = crate::workbench::pet::interact(action.as_str());
                    return match res {
                        Ok(v) => {
                            gateway_pet::set_mood(gateway_pet::PetMood::Happy);
                            // R5 契约三同步：前端 `trigger` 以 res.ok 判定成败。
                            // interact 返回的 PetView 无 ok 字段 → 此处统一补齐 ok:true，
                            // 保证 pet.triggerAction 响应 = { ok, mood, energy, affection }。
                            let mut out = serde_json::to_value(v).unwrap_or(json!({}));
                            if let Some(obj) = out.as_object_mut() {
                                obj.insert("ok".to_string(), json!(true));
                            }
                            out
                        }
                        Err(msg) => json!({ "ok": false, "error": msg }),
                    };
                }
                gateway_pet::PetAction::Celebrate => {
                    gateway_pet::set_mood(gateway_pet::PetMood::Excited);
                }
                gateway_pet::PetAction::Wake => {
                    gateway_pet::set_mood(gateway_pet::PetMood::Normal);
                }
                gateway_pet::PetAction::Doze => {
                    gateway_pet::set_mood(gateway_pet::PetMood::Sleepy);
                }
            }
            json!({ "ok": true, "action": action.as_str(), "mood": gateway_pet::get_mood().as_str() })
        }
        "pet.action" => native::pet_action(params),
        // ── 德州扑克游戏大厅（poker.*，全局大厅单例）──
        "poker.state" => native::poker_state(params),
        "poker.create" => native::poker_create(params),
        "poker.join" => native::poker_join(params),
        "poker.start" => native::poker_start(params),
        "poker.action" => native::poker_do_action(params),
        "poker.auto" => native::poker_auto(params),
        // ── 内置小游戏（games.*，Rust 引擎，WebUI/脚本可直接游玩）──
        "games.list" => native::games_list(),
        "games.play" => native::games_play(params),
        // ── 重型运行时（ASR/本地模型）诚实状态：下载源 + 选型指引，不预下载 ──
        "runtime.status" => system::runtime_status(),
        // ── 技能（SkillLoader 枚举本地技能目录，映射 WebUI Skill 契约）──
        "skills.list" => skills::skills_list(ctx),
        "skills.get" => skills::skills_get(ctx, params),
        "skills.reload" => skills::skills_reload(ctx),
        "skills.search" => skills::skills_search(ctx, params),
        "skills.uninstall" => skills::skills_uninstall(ctx, params),
        "skills.create" => skills::skills_create(ctx, params),
        "skills.update" => skills::skills_update(ctx, params),
        "skills.setEnabled" => skills::skills_set_enabled(ctx, params),
        // 技能覆盖：递归扫 `SKILL.md`，如实回报 loaded / skipped
        "skills.coverage" => skills::skills_coverage(ctx),
        // ── Harness 运行台账（SQLite `harness.db` 只读观测面）──
        // 数据源是 `harness::ledger` 的真实表，不做内存假数据；
        // `harness.` 是新前缀，必须走 Rust 分支，绝不代理到 Python 侧车。
        "harness.ledger.status" => harness_rpc::harness_ledger_status(),
        "harness.ledger.query" => harness_rpc::harness_ledger_query(params),
        "harness.ledger.replay" => harness_rpc::harness_ledger_replay(params),
        "harness.ledger.verdict" => harness_rpc::harness_ledger_verdict(params),
        // harness 运行面快照（只读；不构造模型、不落盘写业务数据）
        "harness.status" => harness_rpc::harness_status(),
        // 工作账本快照（认知控制面 P1）：读进程内按会话保留的最近一个回合投影
        "harness.working_ledger" => harness_rpc::harness_working_ledger(params),
        // 机制档位（认知控制面 P0）：按任务/档位解析实际开启的机制，供 A/B 记录分组键
        "harness.profile" => harness_rpc::harness_profile(params),
        // ── 子代理/后台任务活性（产品硬要求：状态卡 / 卡住判定 / 恢复动作 / 自检）──
        // 数据源是 harness run 台账 + 进程内探针表；台账不可用时如实回 LEDGER_UNAVAILABLE。
        "run.liveness.list" => liveness_rpc::run_liveness_list(params),
        "run.liveness.get" => liveness_rpc::run_liveness_get(params),
        "run.control" => liveness_rpc::run_control(ctx, params),
        "run.selfcheck" => liveness_rpc::run_selfcheck(),
        // ── 战术推演（协作战术的确定性蒙特卡洛 + 可推翻的裁决）──
        // `tactics.` 是新前缀，必须走 Rust 分支，绝不代理到 Python 侧车。
        "tactics.catalog" => tactics_rpc::tactics_catalog(),
        "tactics.simulate" => tactics_rpc::tactics_simulate(params),
        // 回放要读 harness 台账；台账不可用时如实报 LEDGER_UNAVAILABLE，不编造场景。
        "tactics.replay" => tactics_rpc::tactics_replay(params),
        // ── 对话产线（形状规格 → 预演 → 计划 → 复盘）──
        // `line.` 是新前缀，必须走 Rust 分支，绝不代理到 Python 侧车。
        // 四个同步方法全是只读预演；唯一会真正派单的 `line.run` 只在异步分派注册
        // （见 ASYNC_ONLY_METHODS）—— 阶段串行执行会打模型，同步路径没有这个能力。
        "line.catalog" => line_rpc::line_catalog(),
        "line.compile" => line_rpc::line_compile(params),
        "line.preflight" => line_rpc::line_preflight(params),
        "line.plan" => line_rpc::line_plan(params),
        "line.retro" => line_rpc::line_retro(params),
        // ── 项目工作区（新建任务引导打开/创建项目文件夹；会话绑定项目根目录）──
        "workspaces.list" => crate::gateway::workspaces::list(params),
        "workspaces.open" => crate::gateway::workspaces::open(params),
        "workspaces.create" => crate::gateway::workspaces::create(params),
        // 文件变更台账（前端「文件更改卡片」数据源：Agent 最近真实改动）
        "workspace.file_changes.list" => workspace::file_changes_list(params),
        "artifacts.list" => artifacts::artifacts_list(params),
        // ── 产物台账（Epic A）：Rust 原生实现，不代理 Python 侧车 ──
        "artifacts.get" => artifacts::artifacts_get(params),
        "artifacts.register" => artifacts::artifacts_register(params),
        "artifacts.open_in_system" => artifacts::artifacts_open_in_system(params),
        "artifacts.edit_inline" => artifacts::artifacts_edit_inline(params),
        // 对话式剪辑：项目状态只读工作区 `.marguerite/media-edit`，与产物台账同源；
        // 回退（有 ffmpeg）在异步分支，见 ASYNC_ONLY_METHODS。
        "media.edit.state" => crate::gateway::media_edit::state(params),
        // ── 桌面自动化（Epic C）：Rust 原生实现（不代理 Python 侧车）──
        // ⚠️ W6.5 的 desktop.a11y / desktop.action / desktop.windows **不在这里**：
        // 它们是阻塞 UIA 调用，只在异步 dispatch 注册（spawn_blocking），
        // 并列入 ASYNC_ONLY_METHODS —— 同步路径不得再留第二份实现。
        "desktop.list_apps" => desktop::desktop_list_apps(),
        "desktop.launch" => desktop::desktop_launch(params),
        // W6.2：附着已打开的应用（handle 可选化后的统一入口），返回可复用句柄
        "desktop.attach" => desktop::desktop_attach(params),
        "desktop.snapshots" => desktop::desktop_snapshots(params),
        "desktop.stop" => desktop::desktop_stop(params),
        // 全局 kill-switch 的开关（没有它，desktop.stop 就是个单向阀）
        "desktop.automation.set" => desktop::desktop_automation_set(params),
        // 文件变更回滚（前端「文件更改卡片」的拒绝操作：恢复 before 快照）
        "workspace.file_changes.revert" => workspace::file_changes_revert(params),
        // ── 内置工作区编辑器（多文件）：读取 / 写入文本文件 ──
        "workspace.file.read" => workspace::workspace_file_read(params),
        "workspace.file.write" => workspace::workspace_file_write(params),
        // 项目树右键菜单：重命名 / 删除 / 在系统文件管理器中定位
        "workspace.file.rename" => workspace::workspace_file_rename(params),
        "workspace.file.delete" => workspace::workspace_file_delete(params),
        "workspace.file.reveal" => workspace::workspace_file_reveal(params),
        // ── 企业协同与 SSH：主机台账（list/add/remove；probe 走 async）──
        "collab.ssh.list" => collab::collab_ssh_list(),
        "collab.ssh.add" => collab::collab_ssh_add(params),
        "collab.ssh.remove" => collab::collab_ssh_remove(params),
        "workspaces.update" => crate::gateway::workspaces::update(params),
        "workspaces.pin" => crate::gateway::workspaces::pin(params),
        "workspaces.remove" => crate::gateway::workspaces::remove(params),
        "workspaces.history.delete" => crate::gateway::workspaces::history_delete(params),
        // ── 记忆层（ExperienceLedger 直连，替代空台账占位）──
        "memory.search" => gateway_memory::memory_search(params),
        "memory.save" => gateway_memory::memory_save(params),
        "memory.list" => gateway_memory::memory_list(params),
        // 记忆治理：验证 / 真删 / 管理面分页（前端设置页「记忆条目」区块）
        "memory.validate" => gateway_memory::memory_validate(params),
        "memory.delete" => gateway_memory::memory_delete(params),
        "memory.entries" => gateway_memory::memory_entries(params),
        // 记忆管控概览（各层真实计数 + 待验证 + 已软删）
        "memory.stats" => gateway_memory::memory_stats(params),
        // 7 层记忆其余四层（sensory/short_term/long_term/recall）真实 RPC
        "memory.sensory.search" => crate::memory::gateway::sensory_search(params),
        "memory.short_term.search" => crate::memory::gateway::short_term_search(params),
        "memory.long_term.search" => crate::memory::gateway::long_term_search(params),
        "memory.recall.search" => crate::memory::gateway::recall_search(params),
        // 7 层记忆端到端审计视图（真实计数 + RPC 可达性）
        "memory.layers.status" => crate::memory::gateway::layers_status(params),
        // 记忆楼层开关（7 层记忆 + 经验 = 8 层）：输入框旁的「楼层」弹窗读写这里
        "memory.layers.switches.get" => crate::memory::layers::switches_get(params),
        "memory.layers.switches.set" => crate::memory::layers::switches_set(params),
        // 联想记忆网络（突触图）状态（隐私安全：仅计数 + 哈希 id + 权重）
        "memory.synapse.status" => crate::memory::gateway::synapse_status(params),
        // 分层稀疏记忆（flyhash + tiered）只读观测面（W-O3：执行侧在用，必须有观测入口）
        "memory.tiered.status" => crate::memory::gateway::tiered_status(params),
        // 上一轮记忆注入快照：命中几条 / 各层贡献 / 实际注入 token / 是否被预算裁掉。
        // 「记忆到底有没有进模型上下文」必须可核对，不能是黑箱让用户凭感觉猜。
        "memory.inject.last" => crate::gateway::chat::inject_last_snapshot(),
        // 3×3 权限矩阵只读观测面（W-O3：档位 × 工具自主档位的放行/确认/拒绝全表）
        "guard.permission_matrix.status" => crate::guard::permission_matrix::matrix_status(),
        // 审批策略矩阵：列出三层规则；带 tool/args/unattended 时返回单次裁决解释。
        "guard.approval.policy" => crate::guard::approval_policy::policy_status(params),
        // ── 渠道降级台账（**仅**在侧车真不可用/未实现时由上层分支调用）──
        //
        // 异步 dispatch 已在最前面按「侧车优先」截获 channels.*（见 [`dispatch`]）；
        // 这里保留实现是为了：① 同步 dispatch 没有 async 代理能力，仍要给出自描述台账，
        // 不能退化成 NOT_IMPLEMENTED；② 契约对账脚本仍能看见可达点。
        // `degradedReason` 一律由 [`channels_degraded_reason`] 按真实原因生成。
        "channels.status" => channels_degraded("channels.status"),
        "channels.pairings" => channels_degraded("channels.pairings"),
        // ── 沙箱策略（Rust-first：侧车不可用时确定性可用，对齐 webui SandboxPolicy 契约）──
        "sandbox.policy.get" => policy_store::policy_get(),
        "sandbox.policy.defaults" => policy_store::policy_defaults(),
        "sandbox.run_mode.preference.get" => policy_store::run_mode_get(),
        "sandbox.run_mode.preference.set" => policy_store::run_mode_set(
            params
                .get("runMode")
                .and_then(Value::as_str)
                .unwrap_or("full"),
        ),
        "sandbox.capability.status" => sandbox::sandbox_capability_status(),
        "sandbox.provider.capabilities" => sandbox::sandbox_provider_capabilities(params),
        "sandbox.setup.status" => sandbox::sandbox_setup_status(params),
        // `sandbox.setup.ensure`：真正的安装（离线账户 + 防火墙/WFP + ACL）在 pyengine，
        // 需要 UAC 提权、耗时可达数分钟，3s 的 py_call_timeout 必然误判超时；因此该方法的
        // 侧车代理在 `dispatch` 里单列（900s 预算），这里只保留「侧车离线」时的诚实降级。
        "sandbox.setup.ensure" => sandbox::sandbox_setup_ensure_fallback("sidecar_offline"),
        // `sandbox.run_context.set`：webui 会话级运行模式持久化（useChatRunModePreference）。
        // 复用 run_mode 落盘逻辑（safe/full 二态），与 preference.set 一致；不代理 Python。
        "sandbox.run_context.set" => {
            let mode = params
                .get("runMode")
                .and_then(Value::as_str)
                .unwrap_or("full");
            let mut v = policy_store::run_mode_set(mode);
            if let Some(s) = params.get("sessionKey").and_then(Value::as_str) {
                v["sessionKey"] = Value::String(s.to_string());
            }
            v
        }
        // ── 上下文管理 / 压缩（确定性实现，发布 session.event.compaction）──
        // 参数名两种都认：`sessionKey` 是网关惯例，`session` 是前端运行态面板实际发的。
        // 只读 `sessionKey` 会让前端传 `session` 时静默回落到 "default"，
        // 运行态面板永远显示「上下文占用 0%（0/128k）」（真机截图复现）。
        "context.handoff" => {
            let key = params
                .get("sessionKey")
                .or_else(|| params.get("session"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            let snapshot_count = crate::context::session::context_status(key)["snapshot_count"]
                .as_u64()
                .unwrap_or(0) as u32;
            match crate::context::handoff::build_and_store(
                key,
                crate::context::session::session_project(key).as_deref(),
                snapshot_count,
                crate::cache::now_ms(),
            ) {
                Ok(pack) => {
                    let path = crate::context::handoff::pack_path(key);
                    json!({
                        "ok": true,
                        "session": key,
                        "path": path.display().to_string(),
                        "goal": pack.goal,
                        "next_step": pack.next_step,
                        "failed_attempts": pack.failed_attempts.len(),
                        "pack": pack,
                    })
                }
                Err(e) => json!({
                    "ok": false,
                    "session": key,
                    "error": e.to_string(),
                }),
            }
        }
        "context.status" => {
            let key = params
                .get("sessionKey")
                .or_else(|| params.get("session"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            let mut view = crate::context::session::context_status(key);
            // 档位与芯片同一个分母、同一份实现（见 pressure::attach_tier）。
            // 阶梯在这里取一次：这条 RPC 只产一个视图，但口径必须与
            // usage.status 行内的那份一致，否则同一个会话在面板上显示两档。
            crate::context::pressure::attach_tier(
                &mut view,
                crate::context::pressure::configured_ladder(),
            );
            view
        }
        "context.rollback" => {
            let key = params
                .get("sessionKey")
                .or_else(|| params.get("session"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            crate::context::session::context_rollback(key)
        }
        // ── 跨项目会话记忆（检索本机 AI 工具记忆目录）──
        "memory.cross_project.search" => cross_project::cross_project_search(params),
        "memory.cross_project.expand" => cross_project::cross_project_expand(params),
        // ── 行为事件捕获（B3：summary/timeline/observation 三层）──
        "memory.behavior.list" => behavior::behavior_list(params),
        "memory.behavior.summary" => behavior::behavior_summary(params),
        // ── 任务拆解规划（长难复杂任务自动拆解）──
        "plans.analyze" => plan::plans_analyze(params),
        "plans.create" => plan::plans_create(params),
        // 会话归属后，列表按 sessionKey 过滤；无参会话参数时保持旧行为（全部）。
        "plans.list" => plan::plans_list_for_session(params),
        "plans.run" => plan::plans_run(params),
        "plans.cancel" => plan::plans_cancel(params),
        "plans.revise" => plan::plans_revise(params),
        // M2-C2：计划卡执行前步骤增删改（派生同 plan 新修订，影响后续执行）
        "plans.step.add" => plan::plans_step_add(params),
        "plans.step.remove" => plan::plans_step_remove(params),
        "plans.step.update" => plan::plans_step_update(params),
        // 编写器 Plan 模式开关：Rust 引擎无独立协作模式，按请求确认模式并递增
        // revision，返回协作快照让前端 UI 正常切换（不再代理 Python 死链路）
        "plans.setMode" => {
            let mode = params
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("default");
            let expected = params
                .get("expectedRevision")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            json!({
                "collaboration": {
                    "mode": if mode == "plan" { "plan" } else { "default" },
                    "revision": expected + 1,
                }
            })
        }
        "plans.capabilities" => cache::plans_capabilities(),
        // ── 规划升级（B4：执行前清单 / 动态重规划）──
        // （plans.parallel.run v19 真执行化后由异步 dispatch 独占，不再走同步映射）
        "plans.checklist" => plan::plans_checklist(params),
        "plans.run.advance" => plan::plans_run_advance(params),
        "plans.replan" => plan::plans_replan(params),
        // 回滚：同步改 store 标记（不触发 LLM），事件由 dispatch_rust 统一发布。
        "plans.rollback" => plans_rollback_value(ctx, params),
        // ── 长时任务（Bloom 长续航：心跳 / 检查点 / 暂停 / 续跑）──
        "long_running.list" => long_running::long_running_list(),
        "long_running.pause" => long_running::long_running_pause(params),
        "long_running.resume" => long_running::long_running_resume(params),
        "long_running.checkpoint" => long_running::long_running_checkpoint(params),
        // ── 信任校准（M2-C5）：三档信任查看/授予/撤销（设置界面）──
        "trust.list" => crate::gateway::trust_rpc::trust_list(),
        "trust.grant" => crate::gateway::trust_rpc::trust_grant(params),
        "trust.revoke" => crate::gateway::trust_rpc::trust_revoke(params),
        "trust.revoke_all" => crate::gateway::trust_rpc::trust_revoke_all(),
        // ── 升级确认（M2-C4）：四场景 escalation 事件两端「需要确认」──
        "escalation.ack" => escalation_rpc::escalation_ack(params),
        "escalation.pending" => escalation_rpc::escalation_pending(),
        // ── 持久任务队列（M2-C6）：跨会话 Backlog 排队/暂停/恢复/取消 ──
        "queue.list" => crate::gateway::queue_rpc::queue_list(),
        "queue.enqueue" => crate::gateway::queue_rpc::queue_enqueue(params),
        "queue.start" => crate::gateway::queue_rpc::queue_start(params),
        "queue.pause" => crate::gateway::queue_rpc::queue_pause(params),
        "queue.resume" => crate::gateway::queue_rpc::queue_resume(params),
        "queue.cancel" => crate::gateway::queue_rpc::queue_cancel(params),
        "queue.move" => crate::gateway::queue_rpc::queue_move(params),
        "queue.reorder" => crate::gateway::queue_rpc::queue_reorder(params),
        // ── P2-11 长任务 checkpoint（Rust 侧本地实现，侧车离线也可用）──
        "tasks.checkpoint.list" => crate::gateway::checkpoint_rpc::checkpoint_list(),
        "tasks.checkpoint.abandon" => crate::gateway::checkpoint_rpc::checkpoint_abandon(params),
        "tasks.checkpoint.replay" => crate::gateway::checkpoint_rpc::checkpoint_replay(params),
        // ── 沙箱交互式终端（真实 PTY：read/key/resize/status/shells 同步读取内存态会话）──
        "sandbox.terminal.read" => crate::tools::terminal::terminal_read(params),
        "sandbox.terminal.list" => crate::tools::terminal::terminal_list(),
        "sandbox.terminal.key" => crate::tools::terminal::terminal_key(params),
        "sandbox.terminal.resize" => crate::tools::terminal::terminal_resize(params),
        "sandbox.terminal.status" => crate::tools::terminal::terminal_status(params),
        "sandbox.terminal.shells" => crate::tools::terminal::terminal_shells(),
        // ── 跨平台终端后端探测与一次性执行（WSL / Docker / Native）──
        "terminal.backends.status" => crate::tools::terminal_backend::backends_status(params),
        "terminal.backend.exec" => crate::tools::terminal_backend::backend_exec(params),
        "terminal.backend.auto" => crate::tools::terminal_backend::backend_auto(params),
        // ── AI 智能融合路由（Bloom：编排形态自动决策，离线纯规则）──
        "router.decision" => gateway_router::router_decision(params),
        "router.selflearning.status" => cache::router_selflearning_status(ctx),
        // ── 知识库（KB 2.0：BM25 检索 / 状态 / 灌入，把 kb/ 引擎暴露给 Web UI）──
        "kb.status" => crate::kb::gateway::status(),
        "kb.search" => crate::kb::gateway::search(params),
        "kb.search.hybrid" => crate::kb::gateway::search_hybrid(params),
        "kb.evidence.get" => crate::kb::gateway::get_evidence(params),
        "kb.ingest" => crate::kb::gateway::ingest(params),
        "kb.list" => crate::kb::gateway::list(),
        "kb.delete" => crate::kb::gateway::delete(params),
        "kb.ingest_file" => crate::kb::gateway::ingest_file(params),
        // 漂移重建（设计册 ⑩ / #27d）：消费标记 → apply_changes → 持久化 → 重对账 → 落报告
        "kb.rebuild" => crate::kb::gateway::rebuild(params),
        "kb.rebuild.status" => crate::kb::gateway::rebuild_status(),
        "kb.wiki.generate" => crate::kb::gateway::wiki_generate(params),
        "kb.cards.list" => crate::kb::gateway::cards_list(params),
        "kb.cards.lint" => crate::kb::gateway::cards_lint(params),
        // ── 代码智能（CodeIntel：项目索引 + 符号/文本混合检索）──
        "codeintel.status" => crate::codeintel::gateway::status(params),
        "codeintel.index" => crate::codeintel::gateway::index(params),
        "codeintel.search" => crate::codeintel::gateway::search(params),
        "codeintel.symbols" => crate::codeintel::gateway::symbols(params),
        "codeintel.repo_map" => crate::codeintel::gateway::repo_map(params),
        // ── 复用清单（UI 生成/新建组件类技能的前置检查）──
        "code.reuse.rebuild" => crate::codeintel::gateway::reuse_rebuild(params),
        "code.reuse.search" => crate::codeintel::gateway::reuse_search(params),
        "code.reuse.stats" => crate::codeintel::gateway::reuse_stats(params),
        "code.reuse.decisions" => crate::codeintel::gateway::reuse_decisions(params),
        // ── 引导目录 / 状态（Rust 离线回退）──
        "onboarding.catalog" => onboarding::onboarding_catalog(),
        "onboarding.status" => onboarding::onboarding_status(ctx),
        // ── 模型舰队（Fleet 多角色路由）──
        "fleet.list" => fleet::fleet_list(),
        "fleet.route" => fleet::fleet_route(params),
        // ── 自进化历史 ──
        "evolve.history" => fleet::evolve_history(),
        // ── 插件槽位 ──
        "plugins.list" => fleet::plugins_list(),
        "plugins.status" => plugin_status::status_json(),
        "plugins.coverage" => plugins_rpc::plugins_coverage(),
        "plugins.setEnabled" => plugins_rpc::plugins_set_enabled(params),
        "plugins.reload" => plugins_rpc::plugins_reload(params),
        "plugins.detail" => plugins_rpc::plugins_detail(params),
        "plugins.delete" => plugins_rpc::plugins_delete(params),
        // ── DSH 插件市场（本地 16 清单 + 技能市场）──
        "market.list" => market::market_list(),
        "pages.list" => fleet::pages_list(params),
        "pages.add" => fleet::pages_add(params),
        "pages.search" => fleet::pages_search(params),
        "market.search" => market::market_search(params),
        "market.upgrade" => market::market_upgrade(params),
        "market.audit" => market::market_audit(params),
        "market.import" => market::market_import(params),
        "market.export" => market::market_export(params),
        "market.sources" => market::market_sources(),
        // deepseek harness 生态浏览目录 + 分类 facet
        "market.harness" => market::market_harness(),
        "market.categories" => market::market_categories(),
        "team.compositions.list" => team::team_compositions_list(),
        "team.compositions.save" => team::team_compositions_save(params),
        "team.compositions.remove" => team::team_compositions_remove(params),
        "teams.contracts.list" => team::team_contracts_list(params),
        // 其余写类方法或未分类方法统一 NOT_IMPLEMENTED
        _ => Value::Null,
    }
}

/// 兼容旧同步调用（如单测直接调用）：同步函数直接调用 Rust 部分
///
/// 与异步入口同一错误收口：非幂等写不得携带 `retryable:true`。
pub fn dispatch_sync(
    ctx: &GatewayContext,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    guard_retryable(method, dispatch_sync_inner(ctx, method, params))
}

fn dispatch_sync_inner(
    ctx: &GatewayContext,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    if method.starts_with("session_refs.") {
        return crate::gateway::session_refs::dispatch(method, params);
    }
    // 运维只读 ops.*：同步路径同样经 transport-neutral adapter。
    if let Some(result) =
        crate::gateway::ops_dispatch::dispatch_with_config(method, params, &ctx.config)
    {
        return result;
    }
    // 画像导入 8 RPC（闭环 INFO/START/STATUS/CANCEL/RETRY/APPLY/UNDO/DISCARD）
    // 同步路径也可调用（测试/CLI），用 match 放到最顶部统一转换 Err(code,msg)。
    match method {
        // 产物列表：同步 Rust 实现（读会话产物目录），同步路径也应可达
        "artifacts.list" => return Ok(artifacts::artifacts_list(params)),
        // 渠道 RPC：同步路径没有 async 代理能力，回自描述降级台账。
        // reason 必须说清「是这条路径不能代理」，而不是把锅甩给侧车（AUD-02 的教训）。
        "channels.status" | "channels.pairings" => {
            return Ok(channels_degraded_with(
                method,
                "sync_path_no_sidecar_proxy: 同步 dispatch 不能 await WS 代理；请改用 WS RPC（异步路径会优先问 Python 侧车）",
            ))
        }

        "memory.import.info" => return Ok(crate::gateway::memory_import::info(params)),
        "memory.import.status" => {
            return crate::gateway::memory_import::status(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.cancel" => {
            return crate::gateway::memory_import::cancel(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.start" => {
            return crate::gateway::memory_import::start(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.retry" => {
            return crate::gateway::memory_import::retry(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.apply" => {
            return crate::gateway::memory_import::apply(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.undo" => {
            return crate::gateway::memory_import::undo(params)
                .map_err(|(c, m)| RpcError::new(&c, &m));
        }
        "memory.import.discard" => return Ok(crate::gateway::memory_import::discard(params)),
        "session.thinking.get" => return crate::gateway::sessions::thinking_get(params),
        "session.thinking.set" => return crate::gateway::sessions::thinking_set(params),
        "session.thinking.clear" => return crate::gateway::sessions::thinking_clear(params),
        "session.persona.get" => return crate::gateway::persona_rpc::get(params),
        "session.persona.set" => return crate::gateway::persona_rpc::set(params),
        "session.persona.clear" => return crate::gateway::persona_rpc::clear(params),
        "session.acceptance.set" => return crate::gateway::sessions::acceptance_set(params),
        "session.acceptance.clear" => return crate::gateway::sessions::acceptance_clear(params),
        "session.acceptance.stats" => return crate::gateway::sessions::acceptance_stats(params),
        _ => {}
    }
    // Goal Round Driver：同步调用同样经独立 adapter，保持错误码一致。
    if method.starts_with("goal.") {
        return crate::gateway::goal::dispatch(method, params.clone());
    }
    // Rust 实现优先（channels.* 与 Python 前缀重叠）
    if RUST_FIRST_METHODS.contains(&method) {
        let v = dispatch_rust(ctx, method, params);
        if !v.is_null() {
            return Ok(v);
        }
    }
    if is_python_method(method) {
        return Err(RpcError::not_implemented(method));
    }
    // 异步方法族（chat.* / 远程安装 / 视觉取证 / 浏览器）仅由异步 dispatch 提供；
    // sync 路径返回结构化 ASYNC_ONLY 错误（而非 NOT_IMPLEMENTED），避免客户端误判「功能缺失」。
    if ASYNC_ONLY_METHODS.contains(&method) {
        return Err(RpcError::new(
            "ASYNC_ONLY",
            format!("方法 {method} 仅由异步 dispatch（WS RPC）提供，sync 路径不可用"),
        ));
    }
    let v = dispatch_rust(ctx, method, params);
    if v.is_null() {
        Err(RpcError::not_implemented(method))
    } else {
        Ok(v)
    }
}

/// `skills.install` 网关入口 → 代理到 skills 模块（分治：审计 / 下载 / 导入 SKILL.md）。
async fn skills_install(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    skills::skills_install(ctx, params).await
}

/// `mcp.servers.probe` 网关入口 → 代理到 mcp 模块（真实连接 URL MCP 服务器并拉取工具目录）。
async fn mcp_servers_probe(params: &Value) -> Result<Value, RpcError> {
    mcp::mcp_servers_probe(params).await
}

/// 运行时/模型/游戏的契约测试（分治后 symbols 已在 models/system/native 模块）。
#[cfg(test)]
mod games_tests {
    use crate::gateway::models::models_profiles_list;
    use crate::gateway::native::{games_list, games_play};
    use crate::gateway::system::runtime_status;
    use serde_json::json;

    #[test]
    fn games_list_contract() {
        let v = games_list();
        assert_eq!(v["total"], 3);
        let games = v["games"].as_array().unwrap();
        assert_eq!(games.len(), 3);
        for g in games {
            assert_eq!(g["status"], "implemented");
            assert!(!g["id"].as_str().unwrap_or("").is_empty());
        }
    }

    #[test]
    fn models_profiles_list_contract() {
        let v = models_profiles_list();
        assert_eq!(v["ok"], true, "模型档案应可读取: {v}");
        let arr = v["profiles"].as_array().unwrap();
        assert!(!arr.is_empty());
        assert!(arr.iter().any(|p| p["provider"] == "deepseek"));
    }

    #[test]
    fn runtime_status_contract() {
        let v = runtime_status();
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 2, "应上报 ASR + 本地量化模型两项");
        for item in arr {
            assert_eq!(item["bundled"], false, "重运行时不得预打包");
            assert_eq!(item["status"], "not_installed", "未安装必须如实上报");
            assert!(item["download"].as_str().unwrap_or("").contains("http"));
            assert!(!item["guidance"].as_str().unwrap_or("").is_empty());
        }
    }

    #[test]
    fn games_play_renders_and_errors() {
        let ok = games_play(&json!({ "game": "tictactoe", "moves": ["0", "3", "1", "4", "2"] }));
        assert_eq!(ok["ok"], true, "合法玩法应成功: {ok}");
        assert!(ok["render"].as_str().unwrap_or("").contains("X 获胜"));
        let bad = games_play(&json!({ "game": "nope", "moves": [] }));
        assert_eq!(bad["ok"], false, "未知游戏应据实失败");
        let missing = games_play(&json!({}));
        assert_eq!(missing["ok"], false);
    }
}

/// 本地模型中心 / 成本观测方法族契约：必须经 `dispatch_sync` 可达（注册于 dispatch_rust 且非空）。
#[cfg(test)]
mod local_hub_contract_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    /// 每个用例调用拿到**独立的**临时配置目录。
    ///
    /// 这里原来是一个 `OnceLock<Mutex<PathBuf>>`，语义是「同一进程内所有用例共用同一个目录」，
    /// 而每个 `ctx()` 都会先删掉该目录下的 `pet_state.json`。于是
    /// `pet_trigger_pet_roundtrip_increments_affection` 在「+1 之后重新读」那一步
    /// （本文件 pet.status 断言处）可能刚好被兄弟用例的删除插进来 → `load_store()` 回落到
    /// 默认值 0 → 断言失败。实测：整套并行跑偶发 1 条失败（2535 passed / 1 failed），
    /// 而 `--exact` 单独跑**必过**（0.00s）——这是共享可变状态的竞态，不是产品缺陷。
    /// 改成按调用递增的唯一目录后，用例之间不再共享任何持久化状态。
    fn ctx() -> GatewayContext {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mgt-lh-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        // Windows 会复用 PID：只删 models.json / pet_state.json 挡不住残留的
        // config.yaml —— 2026-10-30 实测复用 PID 21912 后 memory.dream.auto_schedule
        // 已是 true，镜像用例得不到 false→true 变更，恒假红。整目录重建。
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        // 线程局部覆盖须在**每个**用例线程生效，否则非首个线程会回落到真实 ~/.marguerite，
        // 既造成跨用例串扰，也会把用户的桌宠状态写坏。
        Config::set_config_dir_override(dir.clone());
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    #[test]
    fn offline_cron_list_returns_the_wire_array_with_iso_next_run() {
        let c = ctx();
        let value = dispatch_sync(&c, "cron.list", &json!({})).expect("cron.list");
        let items = value
            .as_array()
            .unwrap_or_else(|| panic!("cron.list 必须是数组（前端按数组读）: {value}"));
        for job in items {
            assert!(job.get("next_run").is_some(), "缺少 ISO next_run: {job}");
            assert!(
                job.get("scheduleKind").is_some(),
                "缺少 scheduleKind: {job}"
            );
            assert_eq!(job["payloadKind"], "reminder");
            assert_eq!(job["source"], "rust_schedule_store");
        }
    }

    /// `cron.run` 必须是**真触发**：用户点「运行」后提醒要真的进入会话历史，
    /// 而不是只查一遍「此刻已到期」的项就回 `ok:true`。
    ///
    /// 修复前此用例是红的：Rust 实现忽略 `id`，对一条「一小时后」的提醒
    /// 返回 `{ok:true, triggered:[]}`（没有 `runId`、历史里没有消息），
    /// 前端 `useCronJobs.runJob` 见到 `ok` 就弹「任务已触发」。
    #[test]
    fn cron_run_delivers_the_reminder_instead_of_faking_ok() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let reminder = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            store
                .register(
                    "agent:main:main",
                    "喝水",
                    ReminderTrigger::After { seconds: 3600 },
                    now_ms_i64(),
                )
                .expect("register reminder")
        };

        let value = dispatch_sync(&c, "cron.run", &json!({ "id": reminder.id })).expect("cron.run");
        assert_eq!(value["ok"], true, "手动触发应成功: {value}");
        let run_id = value["runId"]
            .as_str()
            .unwrap_or_else(|| panic!("必须返回真实 runId: {value}"));
        assert!(!run_id.is_empty());

        // 真实效果：会话历史里必须出现这条提醒（与调度器到点投递同一条通路）。
        let db_path = Config::config_dir().join("sessions.db");
        let mut sessions = crate::persistence::session::SessionManager::new(&db_path);
        sessions.init().expect("init sessions db");
        let snapshot = sessions
            .load_snapshot("agent:main:main")
            .expect("load session snapshot");
        assert_eq!(
            snapshot.messages.len(),
            1,
            "手动触发必须真的写进会话历史，不能只回 ok: {value}"
        );
        match &snapshot.messages[0] {
            crate::types::Message::System { content, .. } => {
                assert!(content.contains("喝水"), "投递内容缺失: {content}")
            }
            other => panic!("提醒必须是系统消息，实际为 {}", other.role()),
        }
        assert!(
            sessions
                .has_client_message("agent:main:main", run_id)
                .expect("has_client_message"),
            "投递必须用 runId 作幂等键落库"
        );
    }

    /// 不存在的提醒必须据实失败，不能继续回 `ok:true`。
    #[test]
    fn cron_run_reports_unknown_id_instead_of_ok() {
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let value = dispatch_sync(&c, "cron.run", &json!({ "id": "rem_does_not_exist" }))
            .expect("cron.run");
        assert_eq!(value["ok"], false, "不存在的任务不得回 ok: {value}");
        assert_eq!(value["error"]["code"], "cron.not_found");
    }

    /// `tasks.checkpoint.replay` 必须诚实：checkpoint 里只有 session/title，
    /// **没有原始 prompt**，`mark_for_replay` 也只是改个状态位、全仓库没有任何
    /// 消费者（0 处 re-issue）。旧实现回 `{ok:true,replay_semantics:...}`，
    /// 用户以为任务重发了，实际什么都没发生。
    #[test]
    fn checkpoint_replay_reports_unsupported_instead_of_marking_a_dead_status() {
        let c = ctx();
        let value = dispatch_sync(
            &c,
            "tasks.checkpoint.replay",
            &json!({ "taskId": "task-1" }),
        )
        .expect("tasks.checkpoint.replay");
        assert_eq!(value["ok"], false, "没有真实重放入口就不能回 ok: {value}");
        assert_eq!(value["error"]["code"], "TASK_REPLAY_UNSUPPORTED", "{value}");
        assert!(
            value["checkpoint"].is_null(),
            "被拒的重放不得回传「已标记」的 checkpoint: {value}"
        );

        // 缺 taskId 仍是参数错误，不要被「不支持」的说法掩盖掉
        let missing = dispatch_sync(&c, "tasks.checkpoint.replay", &json!({}))
            .expect("tasks.checkpoint.replay");
        assert_eq!(missing["ok"], false, "{missing}");
        assert!(missing["error"].is_string(), "{missing}");
    }

    /// `cron.update` 更新一个不存在的提醒必须失败：旧实现把 `store.cancel(id)`
    /// 的返回值丢掉，随后照样 `register` 一条新的 —— 「更新」静默变成「创建」，
    /// 调用方拿到 `ok:true` 和一个完全不同的新 id。
    #[test]
    fn cron_update_refuses_unknown_id_instead_of_creating() {
        use crate::schedule::ScheduleStore;
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let value = dispatch_sync(
            &c,
            "cron.update",
            &json!({
                "id": "rem_does_not_exist",
                "session": "agent:main:main",
                "message": "喝水",
                "trigger": { "kind": "after", "seconds": 60 }
            }),
        )
        .expect("cron.update");
        assert_eq!(value["ok"], false, "更新不存在的提醒不得回 ok: {value}");
        assert_eq!(value["error"]["code"], "cron.not_found");
        let store = ScheduleStore::open_default().expect("open schedule store");
        assert!(
            store.all().is_empty(),
            "不得把「更新」静默做成「创建」: {:?}",
            store.all()
        );
    }

    /// 更新既有提醒仍然要能真正替换（防止上面的守卫把功能改死）。
    #[test]
    fn cron_update_replaces_an_existing_reminder() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let existing = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            store
                .register(
                    "agent:main:main",
                    "旧文案",
                    ReminderTrigger::After { seconds: 60 },
                    now_ms_i64(),
                )
                .expect("register reminder")
        };
        let value = dispatch_sync(
            &c,
            "cron.update",
            &json!({
                "id": existing.id,
                "session": "agent:main:main",
                "message": "新文案",
                "trigger": { "kind": "after", "seconds": 120 }
            }),
        )
        .expect("cron.update");
        assert_eq!(value["ok"], true, "更新既有提醒应成功: {value}");
        let store = ScheduleStore::open_default().expect("open schedule store");
        let all = store.all();
        assert_eq!(all.len(), 1, "旧提醒必须被替换掉: {all:?}");
        assert_eq!(all[0].message, "新文案");
        assert_ne!(all[0].id, existing.id);
    }

    /// 暂停必须真的让提醒不再触发（Rust 离线调度里「暂停 = 删除」），
    /// 而不是只被参数解析拒掉、界面依旧弹「已暂停」。
    #[test]
    fn cron_update_pause_removes_the_reminder() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let existing = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            store
                .register(
                    "agent:main:main",
                    "喝水",
                    ReminderTrigger::After { seconds: 60 },
                    now_ms_i64(),
                )
                .expect("register reminder")
        };
        let value = dispatch_sync(
            &c,
            "cron.update",
            &json!({ "id": existing.id, "enabled": false }),
        )
        .expect("cron.update");
        assert_eq!(value["ok"], true, "暂停应成功: {value}");
        assert_eq!(value["enabled"], false);
        let store = ScheduleStore::open_default().expect("open schedule store");
        assert!(
            store.all().is_empty(),
            "暂停后提醒必须不再存在（否则到点仍会触发）: {:?}",
            store.all()
        );
    }

    /// 恢复一个「不存在」的提醒必须据实失败：暂停即删除，不能假装恢复成功。
    #[test]
    fn cron_update_resume_of_missing_reminder_fails_honestly() {
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let value = dispatch_sync(
            &c,
            "cron.update",
            &json!({ "id": "rem_does_not_exist", "enabled": true }),
        )
        .expect("cron.update");
        assert_eq!(value["ok"], false, "恢复不存在的提醒不得回 ok: {value}");
        assert_eq!(value["error"]["code"], "cron.resume_unavailable");
    }

    /// 恢复一条已触发的一次性提醒 = 用原 message/trigger 重新武装，真效果。
    #[test]
    fn cron_update_resume_rearms_a_fired_reminder() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let fired = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            let r = store
                .register(
                    "agent:main:main",
                    "喝水",
                    ReminderTrigger::After { seconds: 1 },
                    now_ms_i64(),
                )
                .expect("register reminder");
            let later = now_ms_i64() + 2_000;
            let claimed = store.claim_due_at(later, later, false);
            assert_eq!(claimed.len(), 1, "夹具必须真的把提醒置为已触发");
            store
                .all()
                .into_iter()
                .find(|x| x.id == r.id)
                .expect("reminder still present")
        };
        assert!(fired.fired, "夹具前置条件：提醒应已触发");
        let value = dispatch_sync(
            &c,
            "cron.update",
            &json!({ "id": fired.id, "enabled": true }),
        )
        .expect("cron.update");
        assert_eq!(value["ok"], true, "恢复已触发提醒应成功: {value}");
        let store = ScheduleStore::open_default().expect("open schedule store");
        let all = store.all();
        assert_eq!(all.len(), 1, "重新武装后应只有一条提醒: {all:?}");
        assert!(!all[0].fired, "重新武装后必须回到未触发状态: {all:?}");
        assert!(
            all[0].next_fire_ms > now_ms_i64(),
            "必须真的排进未来: {all:?}"
        );
    }

    /// 归属校验必须覆盖「按 id 删除」：旧实现只调 `store.cancel(id)`，
    /// 任何上下文只要猜到 id 就能删掉别的 bot 的提醒（`cron.run` /
    /// `cron_set_enabled` 早已校验归属，这里漏了）。
    #[test]
    fn cron_remove_refuses_a_reminder_owned_by_another_bot() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let reminder = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            store
                .register_for_agent(
                    "agent:bot-a:main",
                    "喝水",
                    ReminderTrigger::After { seconds: 600 },
                    now_ms_i64(),
                    Some("bot-a"),
                )
                .expect("register reminder")
        };

        // 不存在的 id：旧实现只回 `{ok:false,id}`，没有错误码，调用方拿不到原因。
        let missing = dispatch_sync(&c, "cron.remove", &json!({ "id": "rem_does_not_exist" }))
            .expect("cron.remove");
        assert_eq!(missing["ok"], false, "{missing}");
        assert_eq!(missing["error"]["code"], "cron.not_found", "{missing}");

        // 别的 bot 拿同一 id 来删：不得生效。
        let denied = dispatch_sync(
            &c,
            "cron.remove",
            &json!({ "id": reminder.id, "agentId": "bot-b" }),
        )
        .expect("cron.remove");
        assert_eq!(denied["ok"], false, "不得删掉别的 bot 的提醒: {denied}");
        assert_eq!(
            denied["error"]["code"], "cron.agent_scope_conflict",
            "{denied}"
        );
        assert!(
            ScheduleStore::open_default()
                .expect("open schedule store")
                .all()
                .iter()
                .any(|r| r.id == reminder.id),
            "被拒的删除不得改动数据"
        );

        // 归属者自己删：必须真删。
        let allowed = dispatch_sync(
            &c,
            "cron.remove",
            &json!({ "id": reminder.id, "agentId": "bot-a" }),
        )
        .expect("cron.remove");
        assert_eq!(allowed["ok"], true, "归属者应能删除: {allowed}");
        assert!(
            ScheduleStore::open_default()
                .expect("open schedule store")
                .all()
                .is_empty(),
            "删除必须真的落库"
        );
    }

    /// 归属校验必须覆盖 `cron.update` 的 message/trigger 分支：旧实现只查
    /// 「id 是否存在」，别的 bot 猜中 id 就能把文案 / 触发条件 / 归属整条改掉。
    #[test]
    fn cron_update_refuses_a_reminder_owned_by_another_bot() {
        use crate::schedule::{ReminderTrigger, ScheduleStore};
        use crate::tests::test_serialization::{lock_blocking, EnvVarGuard};

        let _gate = lock_blocking();
        let _env = EnvVarGuard::remove("MARGUERITE_SCHEDULE_DB");
        let c = ctx();
        let reminder = {
            let mut store = ScheduleStore::open_default().expect("open schedule store");
            store
                .register_for_agent(
                    "agent:bot-a:main",
                    "原文案",
                    ReminderTrigger::After { seconds: 600 },
                    now_ms_i64(),
                    Some("bot-a"),
                )
                .expect("register reminder")
        };

        let denied = dispatch_sync(
            &c,
            "cron.update",
            &json!({
                "id": reminder.id,
                "session": "agent:bot-b:main",
                "message": "被改掉的文案",
                "trigger": { "kind": "after", "seconds": 60 },
                "agentId": "bot-b"
            }),
        )
        .expect("cron.update");
        assert_eq!(denied["ok"], false, "不得改掉别的 bot 的提醒: {denied}");
        assert_eq!(
            denied["error"]["code"], "cron.agent_scope_conflict",
            "{denied}"
        );

        let store = ScheduleStore::open_default().expect("open schedule store");
        let all = store.all();
        assert_eq!(all.len(), 1, "被拒的更新不得增删数据: {all:?}");
        assert_eq!(all[0].id, reminder.id);
        assert_eq!(
            all[0].message, "原文案",
            "被拒的更新不得改动原提醒: {all:?}"
        );
        assert_eq!(
            all[0].agent_id.as_deref(),
            Some("bot-a"),
            "被拒的更新不得改掉归属: {all:?}"
        );

        // 归属校验必须排在 `cron_owner` 之前：被拒的请求不得顺手把
        // `agent:bot-b:main` 绑给 bot-b（校验不该产生写库副作用）。
        let mut sessions = crate::persistence::session::SessionManager::new(
            &Config::config_dir().join("sessions.db"),
        );
        sessions.init().expect("init sessions db");
        assert_eq!(
            sessions
                .agent_id_of("agent:bot-b:main")
                .expect("agent_id_of"),
            None,
            "被拒的更新不得把目标会话绑定给请求方 bot"
        );

        // 归属者自己改：必须真生效，且归属保持 bot-a。
        let allowed = dispatch_sync(
            &c,
            "cron.update",
            &json!({
                "id": reminder.id,
                "session": "agent:bot-a:main",
                "message": "新文案",
                "trigger": { "kind": "after", "seconds": 120 },
                "agentId": "bot-a"
            }),
        )
        .expect("cron.update");
        assert_eq!(allowed["ok"], true, "归属者应能更新: {allowed}");
        let store = ScheduleStore::open_default().expect("open schedule store");
        let all = store.all();
        assert_eq!(all.len(), 1, "更新后应只有一条提醒: {all:?}");
        assert_eq!(all[0].message, "新文案");
        assert_eq!(all[0].agent_id.as_deref(), Some("bot-a"));
    }

    /// B1：侧车不可用时必须回专用码 `SIDECAR_UNAVAILABLE`（带 retryable），
    /// 不能把「没启动」说成「没实现」。
    #[test]
    fn py_unavailable_reports_sidecar_unavailable_not_not_implemented() {
        for phase in [server::SidecarPhase::Failed, server::SidecarPhase::Ready] {
            let e = sidecar_unavailable_error("sessions.messages.unsubscribe", phase);
            assert_eq!(e.code, "SIDECAR_UNAVAILABLE", "phase={phase:?}");
            assert_ne!(e.code, "NOT_IMPLEMENTED");
            assert_eq!(e.retryable, Some(true));
            assert_eq!(e.retry_after_ms, Some(SIDECAR_UNAVAILABLE_RETRY_AFTER_MS));
            let d = e.details.as_ref().expect("必须带 details");
            assert_eq!(d["method"], "sessions.messages.unsubscribe");
            assert!(
                d["reason"].as_str().unwrap_or("").starts_with("sidecar_"),
                "reason 必须是真实状态: {d}"
            );
        }
    }

    /// B3：`sessions.` 前缀只覆盖侧车**真有处理器**的方法；Rust 已有实现的
    /// `sessions.*` 必须留在 RUST_FIRST，不能被前缀整体路由到侧车。
    #[test]
    fn sessions_prefix_covers_unsubscribe_but_keeps_rust_owned_methods_first() {
        assert!(
            is_python_method("sessions.messages.unsubscribe"),
            "退订必须被会话前缀覆盖（离线时报 SIDECAR_UNAVAILABLE 而不是 NOT_IMPLEMENTED）"
        );
        for method in [
            "sessions.list",
            "sessions.messages.subscribe",
            "sessions.fork",
            "sessions.forkThroughTurn",
            "sessions.resume",
            "sessions.replay",
            "sessions.delete",
            // 归档 / 回收站恢复：同样 Rust 原生（sessions.db + context 台账）。
            "sessions.archive",
            "sessions.restore",
            "sessions.timeline",
            "sessions.timeline.revert",
        ] {
            assert!(
                RUST_FIRST_METHODS.contains(&method),
                "{method} 有 Rust 实现，必须 Rust-first"
            );
        }
    }

    #[test]
    fn sidecar_only_commands_are_no_longer_faked_and_are_not_rust_first() {
        // W2 回归：这两个方法此前在 Rust 侧回 `{ok:true}` 但**没有任何副作用**
        // （sandbox.resume 不清 denial-pause；skills.deps.install 不装依赖）。
        // 现在它们必须：不在 RUST_FIRST、只在异步代理可达、dispatch_rust 返回 Null
        // （→ 在线代理到侧车，离线诚实 NOT_IMPLEMENTED）。
        for method in ["sandbox.resume", "skills.deps.install"] {
            assert!(
                !RUST_FIRST_METHODS.contains(&method),
                "{method} 不应再被 Rust 抢先实现"
            );
            assert!(
                ASYNC_ONLY_METHODS.contains(&method),
                "{method} 必须只经异步代理可达"
            );
            assert!(
                dispatch_rust(&ctx(), method, &json!({})).is_null(),
                "{method} 的 Rust 假实现必须已删除（返回 Null 才会走代理）"
            );
        }
        // 会话订阅仍走 Rust fast ack，但必须如实声明「未完整水合」。
        let sub = dispatch_sync(
            &ctx(),
            "sessions.messages.subscribe",
            &json!({ "key": "agent:main:webchat:w2" }),
        )
        .expect("subscribe");
        assert_eq!(sub["hydration_complete"], false, "{sub}");
        assert_eq!(sub["degraded"], true, "{sub}");
    }

    #[test]
    fn local_hub_and_cost_methods_reachable() {
        let c = ctx();
        for (m, p) in [
            ("models.local.catalog", json!({})),
            (
                "models.local.recommend",
                json!({ "intent": "reasoning", "ramGB": 32, "gpu": true }),
            ),
            ("models.local.status", json!({})),
            ("usage.cost", json!({})),
        ] {
            let v = dispatch_sync(&c, m, &p).expect(m);
            assert!(!v.is_null(), "{m} 返回空");
        }
        // 幂等只读：本地模型中心目录应含 shipped gate
        let cat = dispatch_sync(&c, "models.local.catalog", &json!({})).unwrap();
        assert!(cat["items"].as_array().unwrap().len() >= 8);
        let first = &cat["items"][0];
        assert!(first["shipped_gate"]["weights"] == true);
        assert!(!first["shipped_gate"]["license"]
            .as_str()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn pet_trigger_pet_roundtrip_increments_affection() {
        // V2.2-E2E 后端验证：pet.triggerAction("pet") 应返回 {mood,energy,affection}
        // 且好感度 +1；随后 pet.status 能读到同一持久化状态（前端「顺毛抚摸」往返依赖此契约）。
        let c = ctx();
        let before = dispatch_sync(&c, "pet.status", &json!({})).unwrap();
        let base_affection = before["affection"].as_u64().unwrap_or(0);

        let v = dispatch_sync(&c, "pet.triggerAction", &json!({ "action": "pet" })).unwrap();
        assert_eq!(v["ok"], true, "triggerAction 应 ok，got {v}");
        assert!(v["energy"].as_u64().is_some(), "返回应含 energy");
        assert_eq!(
            v["affection"].as_u64(),
            Some(base_affection + 1),
            "好感度应 +1（持久化），got {v}"
        );

        let after = dispatch_sync(&c, "pet.status", &json!({})).unwrap();
        assert_eq!(
            after["affection"].as_u64(),
            Some(base_affection + 1),
            "pet.status 应读到同一持久化好感度"
        );
    }

    #[test]
    fn pet_trigger_unknown_action_returns_ok_false() {
        let c = ctx();
        let v = dispatch_sync(&c, "pet.triggerAction", &json!({ "action": "fly" })).unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap_or("").contains("未知"));
    }

    /// Phase 2 双写桥回归：侧车在线时 `config.patch` 由 Python 写 `config.toml`，
    /// 必须把同一载荷镜像进 Rust 执行侧的 `config.yaml` —— 否则设置页「保存成功」，
    /// 计划/记忆/命名等引擎行为毫无变化（用户口径的「开了没生效」）。
    #[test]
    fn config_patch_mirrors_python_write_into_config_yaml() {
        let c = ctx();
        // 形状与 pyengine `rpc_config._handle_config_patch` 的成功返回一致
        let py = Ok(json!({
            "patched": ["naming.enabled"],
            "changed": true,
            "restartRequired": false,
        }));
        let params = json!({ "patches": { "naming.enabled": false } });
        let res = mirror_config_write(&c, py, &params).expect("镜像不应失败");
        assert_eq!(res["mirrored"], true, "{res}");
        let cfg = Config::load().expect("config.yaml 应可读");
        assert!(!cfg.naming.enabled, "config.yaml 未镜像: {cfg:?}");
    }

    /// 镜像结果的 `restartRequired` / `linked` 必须与 Python 结果**合并**（取并集），
    /// 因为「需要重启」的进程级缓存只有 Rust 侧知道。
    #[test]
    fn config_patch_mirror_merges_restart_required_and_linked() {
        let c = ctx();
        // 前置隔离：本用例依赖 `false → true` 的真变更才能产生 restartRequired。
        // 用户真实 config.yaml 可能已经是 true（用户或其它用例写过），不复位就会在
        // 这类机器上恒假红（2026-10-25 实测：本机 router.enabled 已是 true）。
        let _ = crate::gateway::config::config_patch_local(
            &c,
            &json!({ "patches": { "squilla_router.self_learning.enabled": false } }),
        );
        // Python 只回自己的联动（memory.dream.enabled），不带 restartRequired
        let py = Ok(json!({
            "patched": ["squilla_router.self_learning.enabled"],
            "linked": ["memory.dream.enabled"],
            "changed": true,
        }));
        let params = json!({ "patches": { "squilla_router.self_learning.enabled": true } });
        let res = mirror_config_write(&c, py, &params).unwrap();
        assert_eq!(res["restartRequired"], true, "{res}");
        let linked: Vec<&str> = res["linked"]
            .as_array()
            .expect("linked 应存在")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(linked.contains(&"memory.dream.enabled"), "{linked:?}");
        assert!(
            linked.contains(&"memory.dream.auto_schedule"),
            "Rust 侧联动缺失: {linked:?}"
        );
        let mut uniq = linked.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), linked.len(), "linked 应去重: {linked:?}");
    }

    /// Python 拒绝（校验失败/超时）时**不得**镜像：两套配置要么一起前进，要么都不动。
    #[test]
    fn config_patch_python_failure_does_not_touch_config_yaml() {
        let c = ctx();
        let params = json!({ "patches": { "naming.enabled": false } });
        let res = mirror_config_write(&c, Err(RpcError::new("BOOM", "python 拒绝")), &params);
        assert!(res.is_err());
        let cfg = Config::load().expect("config.yaml 应可读");
        assert!(cfg.naming.enabled, "Python 失败时不得镜像: {cfg:?}");
    }

    /// 路线级：`usage.status` 挂在 `dispatch_rust` 上的那一条臂，**必须**指向产出行形状的那个函数。
    ///
    /// 为什么要单独一条：`usage::status()` 的函数级用例证明不了路由。把这条臂改回
    /// `Ledger::status`（那个键还是会话计数 —— 数字）时，函数级测试一字不动全绿，
    /// 而前端 `usage?.sessions || []` 对数字调 `.find()` ⇒ TypeError 被空 `catch {}` 吞掉 ⇒
    /// 芯片与脚注仍然全黑。这正是 R54/R56/R61 那一族的形状：**契约在两处不一致**。
    #[test]
    fn dispatch_rust_usage_status_answers_with_rows_the_console_can_find() {
        let c = ctx();
        crate::usage::init();
        let session = format!("mgt-route-{}", std::process::id());
        // 只给上下文、不记用量：这一路必须走「补行」分支 —— 纯 Rust 部署里
        // usage::record 尚未接通的会话正是这种形状，而它恰是芯片最该亮的时刻。
        let _ = crate::context::session::set_budget(&session, 12_000);
        crate::context::session::record_turn(&session, "user", &"话".repeat(500));
        let v = dispatch_rust(
            &c,
            "usage.status",
            &json!({ "sessionKey": session.clone() }),
        );
        let rows = v["sessions"]
            .as_array()
            .unwrap_or_else(|| panic!("路由必须回行数组（前端只会 .find()）: {v}"));
        let row = rows
            .iter()
            .find(|r| r["session"].as_str() == Some(session.as_str()))
            .unwrap_or_else(|| panic!("按 sessionKey 必须带回这一行: {v}"));
        assert_eq!(row["totalTokens"], 0, "没有用量事件就回 0，不编数字");
        assert!(
            row["contextStatus"].is_object(),
            "行内必须带 contextStatus: {row}"
        );
        assert_eq!(
            row["contextStatus"]["contextWindowTokens"].as_u64(),
            Some(12_000),
            "窗口必须是台账里的真值，不是 clamp 之后的预算"
        );
    }

    /// 路线级：`context.status` 那一条臂**必须**自己挂上 `tier` / `ladder`。
    ///
    /// 与上一条同一个理由（Task 1 的教训：键集合测试证明不了挂载位置）：摘掉
    /// `context.status` 臂里的 `attach_tier`，`pressure.rs` 的载荷测试一字不动全绿，
    /// 而运行态面板读不到档位。
    ///
    /// 第二条断言（两条 RPC 的档位必须相等）钉的是**分母**：`context.status` 的
    /// `ratio` 是预算口径，芯片的 `pressure` 是窗口口径，`budget_for_window` 的
    /// `clamp(32_000, …)` 下限会让两者在小窗口上系统性分家。哪一侧改用另一个分母，
    /// 这里就会红。
    #[test]
    fn dispatch_rust_context_status_carries_the_same_tier_the_chip_reads() {
        let c = ctx();
        crate::usage::init();
        let session = format!("mgt-tier-{}", std::process::id());
        let _ = crate::context::session::set_budget(&session, 12_000);
        crate::context::session::record_turn(&session, "user", &"话".repeat(500));

        let v = dispatch_rust(&c, "context.status", &json!({ "session": session.clone() }));
        let tier = v["tier"]
            .as_str()
            .unwrap_or_else(|| panic!("档位必须挂在 RPC 边界上: {v}"));
        assert!(
            matches!(tier, "normal" | "watch" | "advise" | "compact"),
            "档位必须是四档之一: {v}"
        );
        assert_eq!(
            v["ladder"].as_array().map(Vec::len),
            Some(3),
            "载荷要回显**生效**阶梯，否则前端只能自备一份阈值表: {v}"
        );

        let usage = dispatch_rust(
            &c,
            "usage.status",
            &json!({ "sessionKey": session.clone() }),
        );
        let rows = usage["sessions"]
            .as_array()
            .unwrap_or_else(|| panic!("usage.status 必须回行数组: {usage}"));
        let chip = rows
            .iter()
            .find(|r| r["session"].as_str() == Some(session.as_str()))
            .map(|r| r["contextStatus"].clone())
            .filter(Value::is_object)
            .unwrap_or_else(|| panic!("同一会话在行内必须带 contextStatus: {usage}"));
        assert_eq!(
            v["tier"], chip["tier"],
            "同一个会话在两条 RPC 上必须是同一个档位"
        );
        assert_eq!(
            v["ladder"], chip["ladder"],
            "两条 RPC 必须引用同一份生效阶梯"
        );
    }

    /// 负控：非幂等写在错误出口**不得**携带可重试标记。
    ///
    /// 复刻 `py_call_timeout` / `PyGatewayClient::call` 的超时错误体
    /// （`with_retryable(true, Some(RETRY_AFTER_MS))`）；若 `guard_retryable` 被摘掉或白名单
    /// 放行了写方法，这里会红。
    #[test]
    fn non_idempotent_writes_never_advertise_retryable() {
        for method in [
            "cron.create",
            "cron.update",
            "cron.remove",
            "cron.run",
            "config.patch",
            "config.patch.safe",
            "memory.import.start",
            "memory.import.apply",
            "exec.proposals.accept",
            "exec.proposals.reject",
            "skills.install",
            "onboarding.router.configure",
            "chat.clarify_submit",
            "sessions.steer.v2",
            // CRT-05：从只读动词表移除的动词不得再保留 retryable
            "sessions.export",
            "screenplay.export",
            "ffmpeg.render",
            "exec.render",
            "sessions.preview",
            "graph.project.load",
            "channels.probe",
            "models.access.probe",
            "sessions.subscribe",
            "sessions.messages.subscribe",
        ] {
            let err = RpcError::internal("Python 侧车响应超时")
                .with_retryable(true, Some(RETRY_AFTER_MS));
            let out = guard_retryable(method, Err(err)).expect_err(method);
            assert_eq!(out.retryable, Some(false), "{method} 不得带可重试");
            assert_eq!(out.retry_after_ms, None, "{method} 不得带退避建议");
        }
    }

    /// 正控：只读方法（含 `useRpcCall` 当前唯一调用点 `onboarding.status`）保留原语义。
    #[test]
    fn read_only_methods_keep_retryable() {
        for method in [
            "onboarding.status",
            "sessions.messages.hydrate",
            "sessions.messages.snapshot",
            "chat.history",
            "config.get",
        ] {
            let err = RpcError::internal("Python 侧车响应超时")
                .with_retryable(true, Some(RETRY_AFTER_MS));
            let out = guard_retryable(method, Err(err)).expect_err(method);
            assert_eq!(out.retryable, Some(true), "{method} 应保留可重试");
            assert_eq!(
                out.retry_after_ms,
                Some(RETRY_AFTER_MS),
                "{method} 应保留退避建议"
            );
        }
    }

    #[test]
    fn model_tier_set_reports_session_state_save_failure() {
        let c = ctx();
        let state_path = crate::model::tier::SessionState::path();
        std::fs::create_dir_all(&state_path).unwrap();
        let v = dispatch_rust(&c, "model.tier.set", &json!({ "tier": "flagship" }));
        assert_eq!(v["ok"], false, "保存失败不得返回 ok:true：{v}");
        assert_eq!(v["code"], "SESSION_STATE_SAVE_FAILED");
        assert!(v["error"].as_str().unwrap_or("").contains("保存"));
    }

    #[test]
    fn session_budget_set_reports_session_state_save_failure() {
        let c = ctx();
        let state_path = crate::model::tier::SessionState::path();
        std::fs::create_dir_all(&state_path).unwrap();
        let v = dispatch_rust(&c, "session.budget.set", &json!({ "tokens_cap": 12345 }));
        assert_eq!(v["ok"], false, "保存失败不得返回 ok:true：{v}");
        assert_eq!(v["code"], "SESSION_STATE_SAVE_FAILED");
        assert!(v["error"].as_str().unwrap_or("").contains("保存"));
    }
}

#[cfg(test)]
mod r72_config_overlay_tests {
    use super::*;

    /// 双写桥回归：在线 PY_FIRST 的 `onboarding.ensemble.configure` 必须把
    /// `enabled` 镜像进 Rust 的 `bloom.parallel_enabled`，否则 Rust 对话路径
    /// 永远进不了 Bloom（设置页显示开启、引擎行为不变）。
    #[test]
    fn ensemble_mirror_wires_rust_parallel_switch() {
        let dir = std::env::temp_dir().join(format!("marg_ens_mirror_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        std::fs::write(
            dir.join("config.yaml"),
            "bloom:\n  parallel_enabled: false\n",
        )
        .unwrap();

        let ctx = GatewayContext {
            config: crate::persistence::config::Config::load().unwrap(),
            token: "t".into(),
            started_at: std::time::Instant::now(),
            bus: std::sync::Arc::new(crate::events::EventBus::default()),
        };
        let out = onboarding::mirror_ensemble_configure(
            &ctx,
            &json!({ "enabled": true, "selectionMode": "custom_b5" }),
        );
        assert_eq!(out["ok"], true, "镜像写入必须成功: {out}");
        let saved = crate::persistence::config::Config::load().unwrap();
        assert!(
            saved.bloom.parallel_enabled,
            "enabled 必须镜像进 Rust Bloom 开关"
        );
        assert_eq!(saved.bloom.selection_mode, "custom_b5");

        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// R72：`config.get` 读侧必须把 **Rust 引擎自有段**（model / model_routing / bloom）
    /// 覆盖回 Python 视图。双源实测：侧车 config.toml 没有这三段 → 设置页
    /// 「模型路由不显示」「添加模型保存了却看不见」。
    #[test]
    fn config_get_overlays_engine_owned_sections_over_python_view() {
        let dir = std::env::temp_dir().join(format!("marg_overlay_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        // Rust 真源：带 model + model_routing（与侧车 toml 缺失形成对照）
        std::fs::write(
            dir.join("config.yaml"),
            "model:\n  provider: deepseek\n  model_name: test-model-x\nmodel_routing:\n  mode: omni\n",
        )
        .unwrap();

        let ctx = GatewayContext {
            config: crate::persistence::config::Config::load().unwrap(),
            token: "t".into(),
            started_at: std::time::Instant::now(),
            bus: std::sync::Arc::new(crate::events::EventBus::default()),
        };
        // Python 视图：没有 model/model_routing，只有它自己的段
        let py = json!({ "squilla_router": { "enabled": true } });
        let out = overlay_engine_owned_sections(&ctx, Ok(py)).unwrap();
        // 契约：读侧必须与「引擎将加载的配置」自洽（测试进程可能带 .env 注入，
        // 故断言对象是 Config::load() 的结果而非字面量——那才是引擎真正会用的值）。
        let expected = crate::persistence::config::Config::load().unwrap();
        assert_eq!(
            out["model"]["model_name"],
            serde_json::to_value(&expected.model).unwrap_or_default()["model_name"],
            "model 段必须被 Rust 真源覆盖"
        );
        assert_eq!(
            out["model_routing"]["mode"],
            serde_json::to_value(&expected.model_routing).unwrap_or_default()["mode"],
            "model_routing 段必须出现（此前恒缺 → 模型路由不显示）"
        );
        assert!(
            out["modelRouting"].is_object(),
            "camelCase 兼容键必须同步提供"
        );
        // Python 自有段不得被破坏
        assert_eq!(out["squilla_router"]["enabled"], true);

        // 错误透传：Python 失败绝不能被吞成空成功
        let err =
            overlay_engine_owned_sections(&ctx, Err(RpcError::new("PY_DOWN", "sidecar offline")));
        assert_eq!(err.unwrap_err().code, "PY_DOWN");

        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod r5_ledger_guard_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    /// 本次新增的 12 个方法（`skills.coverage` + `harness.ledger.*` + `plugins.*` + `task.receipt`）
    const R5_METHODS: &[&str] = &[
        "skills.coverage",
        "harness.ledger.status",
        "harness.ledger.query",
        "harness.ledger.replay",
        "plugins.coverage",
        "plugins.setEnabled",
        "plugins.reload",
        "plugins.mcp.start",
        "plugins.mcp.stop",
        "plugins.mcp.list",
        "plugins.mcp.call",
        // 交付回执：声明 / Rust 优先 / dispatch 臂三处必须同时存在
        "task.receipt",
        // P0-5 项目现状总览：同样三处必须同时存在
        "bigPicture.get",
        "bigPicture.apply",
        "bigPicture.ensure",
    ];

    /// R5 三同步守卫：① `SUPPORTED_METHODS`（前端可见）② `RUST_FIRST_METHODS`
    /// （不被代理到 Python 侧车）③ `dispatch_rust` 的 match 臂（真正可达）。
    ///
    /// 只查声明不查实现，就会出现「宣称支持但调用返回 NOT_IMPLEMENTED」的假交付。
    #[test]
    fn r5_methods_declared_rust_first_and_reachable() {
        let src = include_str!("methods.rs");
        for method in R5_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(method),
                "{method} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 会判 false）"
            );
            assert!(
                RUST_FIRST_METHODS.contains(method),
                "{method} 未列入 RUST_FIRST_METHODS（会被代理到 Python 侧车）"
            );
            let arm = format!("\"{method}\" =>");
            assert!(
                src.contains(&arm),
                "{method} 在 dispatch_rust 缺少匹配臂（宣称≠可达）"
            );
        }
    }

    /// 守卫自身不得退化成空集。
    ///
    /// 计数随「新增方法并登记进 R5 守卫清单」而变（2026-12-10 P0-5 加入
    /// bigPicture.get / apply / ensure 三个方法，12 → 15）。
    #[test]
    fn r5_guard_covers_all_new_methods() {
        assert_eq!(R5_METHODS.len(), 15);
        assert!(RUST_FIRST_METHODS.len() > R5_METHODS.len());
    }
}

/// 智能体工程 W1/W2/W4 + W3 角色路由配置面的分派契约守卫：
/// ① `SUPPORTED_METHODS` 声明（前端 `supportsMethod` 可见）② `dispatch_rust`
/// 有匹配臂（宣称≠可达）③ 不命中任何 Python 侧车前缀（数据源是 Rust 进程内
/// 台账，代理到侧车只会拿到 NOT_IMPLEMENTED）。
#[cfg(test)]
mod agent_governance_rpc_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    const GOVERNANCE_METHODS: &[&str] = &[
        // W1 红队盲审
        "review.start",
        "review.get",
        "review.list",
        "review.resolve",
        "review.diff",
        // W2 蓝图门
        "blueprint.analyze",
        "blueprint.draft",
        "blueprint.get",
        "blueprint.list",
        "blueprint.approve",
        "blueprint.reject",
        "blueprint.revise",
        // W4 长任务实时看板
        "usage.runLive",
        // W3 角色路由配置面
        "agent.roles.get",
        "agent.roles.set",
    ];

    #[test]
    fn governance_methods_declared_reachable_and_rust_only() {
        let src = include_str!("methods.rs");
        for method in GOVERNANCE_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(method),
                "{method} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 会判 false）"
            );
            let arm = format!("\"{method}\" =>");
            assert!(
                src.contains(&arm),
                "{method} 在 dispatch_rust 缺少匹配臂（宣称≠可达）"
            );
            assert!(
                !is_python_method(method),
                "{method} 数据源是 Rust 进程内台账，不得命中 Python 侧车前缀"
            );
        }
    }

    /// guard 自身不得退化成空集。
    #[test]
    fn governance_guard_covers_all_four_workstreams() {
        assert_eq!(GOVERNANCE_METHODS.len(), 15);
    }
}

/// W6.5 桌面 RPC 的分派契约守卫。
///
/// 三处必须同时成立：① `SUPPORTED_METHODS`（前端 `supportsMethod` 可见）
/// ② `ASYNC_ONLY_METHODS`（sync 路径明确拒绝，而不是阻塞执行 UIA）
/// ③ 异步 dispatch 臂（真正可达）。另外钉住「`dispatch_rust` 不再有同步副本」——
/// UIA 单次最长 10s，留在 tokio worker 上会卡住整条 WS 通道。
#[cfg(test)]
mod desktop_rpc_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    const DESKTOP_ASYNC_METHODS: &[(&str, &str)] = &[
        ("desktop.a11y", "desktop_a11y_rpc"),
        ("desktop.action", "desktop_action_rpc"),
        ("desktop.windows", "desktop_windows_rpc"),
    ];

    fn ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: String::new(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    #[test]
    fn desktop_rpcs_are_declared_async_only_and_wired_to_the_async_dispatch() {
        let src = include_str!("methods.rs");
        for &(method, wrapper) in DESKTOP_ASYNC_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(&method),
                "{method} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 会判 false）"
            );
            assert!(
                ASYNC_ONLY_METHODS.contains(&method),
                "{method} 未列入 ASYNC_ONLY_METHODS（sync 路径会静默执行阻塞 UIA）"
            );
            assert!(
                !RUST_FIRST_METHODS.contains(&method),
                "{method} 不应由 RUST_FIRST 的同步实现抢先应答"
            );
            // 用运行期拼接的针，避免测试源码里的字面量把断言自己喂绿。
            let arm = format!("\"{method}\" => return {wrapper}(");
            assert!(
                src.contains(&arm),
                "{method} 缺少异步 dispatch 臂（应形如 {arm}）"
            );
            assert!(
                dispatch_rust(&ctx(), method, &json!({})).is_null(),
                "{method} 仍在 dispatch_rust 保留同步实现（会阻塞 async worker）"
            );
        }
    }

    #[test]
    fn desktop_rpcs_reject_the_sync_path_with_async_only() {
        for &(method, _) in DESKTOP_ASYNC_METHODS {
            let err = dispatch_sync(&ctx(), method, &json!({})).expect_err("sync 路径必须拒绝");
            assert_eq!(
                err.code, "ASYNC_ONLY",
                "{method} 的 sync 拒绝码不对: {err:?}"
            );
        }
    }
}

/// 对话产线 RPC 的分派契约守卫（设计文档 §4 的三同步口径）。
///
/// 五个只读预演：① `SUPPORTED_METHODS` ② `dispatch_rust` 同步臂 ③ 不落在 async-only。
/// 一个真派单：`line.run` 必须是 async-only 且**没有**同步副本 —— 阶段串行会打模型，
/// 留在同步路径上就是把整条 WS 通道押给一次 LLM 往返。
#[cfg(test)]
mod line_rpc_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    const LINE_SYNC_METHODS: &[&str] = &[
        "line.catalog",
        "line.compile",
        "line.preflight",
        "line.plan",
        "line.retro",
    ];

    fn ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: String::new(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    #[test]
    fn line_read_only_rpcs_are_declared_and_reachable_sync() {
        let src = include_str!("methods.rs");
        for method in LINE_SYNC_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(method),
                "{method} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 会判 false）"
            );
            assert!(
                !ASYNC_ONLY_METHODS.contains(method),
                "{method} 是只读预演，不该被赶进 async-only"
            );
            let arm = format!("\"{method}\" => line_rpc::");
            assert!(
                src.contains(&arm),
                "{method} 在 dispatch_rust 缺少同步臂（宣称≠可达）"
            );
        }
    }

    #[test]
    fn line_run_is_async_only_with_a_single_implementation() {
        let src = include_str!("methods.rs");
        assert!(
            SUPPORTED_METHODS.contains(&"line.run"),
            "line.run 未声明 → 对话页的产线按钮永远是灰的"
        );
        assert!(
            ASYNC_ONLY_METHODS.contains(&"line.run"),
            "line.run 未列入 ASYNC_ONLY_METHODS（同步路径会阻塞在模型往返上）"
        );
        assert!(
            src.contains("\"line.run\" => return crate::gateway::line::line_run("),
            "line.run 缺少异步 dispatch 臂"
        );
        assert!(
            dispatch_rust(&ctx(), "line.run", &json!({})).is_null(),
            "line.run 不得再有同步副本（两处实现必然漂移）"
        );
        let err =
            dispatch_sync(&ctx(), "line.run", &json!({})).expect_err("sync 路径必须拒绝产线派单");
        assert_eq!(err.code, "ASYNC_ONLY");
    }

    /// 六条一个不能少：前端契约里出现但网关没声明的方法 = 幽灵声明。
    #[test]
    fn line_method_surface_is_exactly_six() {
        let declared: Vec<&str> = SUPPORTED_METHODS
            .iter()
            .copied()
            .filter(|m| m.starts_with("line."))
            .collect();
        assert_eq!(
            declared,
            vec![
                "line.catalog",
                "line.compile",
                "line.preflight",
                "line.plan",
                "line.run",
                "line.retro"
            ],
            "产线方法面必须与设计文档 §4 逐字对齐"
        );
    }
}

/// 线 A（代码审查）/ 线 C（任务悬浮球）的 RPC 双写守护。
///
/// 为什么单列一组：契约要求「`SUPPORTED_METHODS` 声明 + `methods.rs` 显式 match 臂」
/// 双写，漏任一处都会被 `check-rpc-contract.mjs` 判成幽灵声明（前端入口静默消失）。
/// 静态守卫只证明「写了」，所以再加一条走 `dispatch_sync` 的**可达性**断言 ——
/// 声明与可达是两件事，本仓库已有过「宣称支持、调用必失败」的病例。
#[cfg(test)]
mod review_taskball_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 本轮新增的方法面：线 A 2 条 + 线 C 6 条 = **8 条**（契约钉版 §2 / §3）。
    const NEW_METHODS: &[&str] = &[
        "review.diff",
        "review.applyFix",
        "taskBall.status",
        "taskBall.show",
        "taskBall.hide",
        "taskBall.focusConversation",
        "taskBall.createTask",
        "taskBall.openResult",
    ];

    /// 串行闸：`task_ball` 的状态是进程级注册表，用例并行会互相打乱
    /// （同 `local_hub_contract_tests` 的教训）。
    fn gate() -> tokio::sync::MutexGuard<'static, ()> {
        crate::tests::test_serialization::lock_blocking()
    }

    /// 隔离上下文：临时配置目录（会话落库 / 台账不写用户库）+ 悬浮球状态复位。
    fn ctx() -> GatewayContext {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mgt-revball-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Config::set_config_dir_override(dir);
        crate::gateway::task_ball::set_enabled(true);
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    #[test]
    fn nine_methods_are_declared_rust_owned_and_have_explicit_arms() {
        let src = include_str!("methods.rs");
        assert_eq!(
            NEW_METHODS.len(),
            8,
            "线 A 2 条 + 线 C 6 条 = 8 条（契约钉版）"
        );
        for m in NEW_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(m),
                "{m} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 判 false）"
            );
            assert!(
                RUST_OWNED_METHODS.contains(m),
                "{m} 未登记 RUST_OWNED_METHODS（会被「新增双实现」守卫拦下）"
            );
            // 运行期拼针，避免测试源码里的字面量把断言自己喂绿
            let arm = format!("\"{m}\" =>");
            assert!(
                src.contains(&arm),
                "{m} 在 dispatch_rust 缺少显式 match 臂（match 之后的 if 不算）"
            );
        }
    }

    #[test]
    fn all_new_methods_are_reachable_through_dispatch_sync() {
        let _g = gate();
        let c = ctx();
        let session = format!("agent:main:webchat:revball-{}", std::process::id());
        let cases: Vec<(&str, Value)> = vec![
            ("review.diff", json!({ "session": session })),
            (
                "review.applyFix",
                json!({ "session": session, "ids": [], "dry_run": true }),
            ),
            ("taskBall.status", json!({})),
            ("taskBall.show", json!({})),
            ("taskBall.focusConversation", json!({ "session": session })),
            ("taskBall.openResult", json!({ "session": session })),
            ("taskBall.hide", json!({})),
            (
                "taskBall.createTask",
                json!({ "title": "契约可达性用例", "prompt": "跑一下" }),
            ),
        ];
        // 窗口类方法的宿主由桌面壳注入；契约用例只验分派可达，装个哑宿主即可
        crate::gateway::task_ball::install_permissive_host();
        for (method, params) in cases {
            let v = dispatch_sync(&c, method, &params)
                .unwrap_or_else(|e| panic!("{method} 经 dispatch_sync 不可达: {e:?}"));
            assert!(!v.is_null(), "{method} 返回空载荷（等同未实现）");
            assert_eq!(v["ok"], true, "{method} 应成功: {v}");
        }
    }

    /// 错误入参的错误码必须是契约里那四个之一（`INVALID_REQUEST` / `NOT_FOUND`）。
    #[test]
    fn new_methods_use_only_contract_error_codes() {
        let _g = gate();
        let c = ctx();
        let allowed = ["INVALID_REQUEST", "NOT_FOUND", "UNAVAILABLE", "INTERNAL"];

        let bad_title = dispatch_sync(&c, "taskBall.createTask", &json!({ "title": "" })).unwrap();
        assert_eq!(bad_title["ok"], false, "{bad_title}");
        assert_eq!(bad_title["code"], "INVALID_REQUEST", "{bad_title}");

        let no_session = dispatch_sync(&c, "review.diff", &json!({})).unwrap();
        assert_eq!(no_session["ok"], false, "{no_session}");
        assert_eq!(no_session["code"], "INVALID_REQUEST", "{no_session}");

        let unknown_id = dispatch_sync(
            &c,
            "review.applyFix",
            &json!({ "session": "agent:main:webchat:none", "ids": ["rev-9999"] }),
        )
        .unwrap();
        assert_eq!(unknown_id["ok"], false, "{unknown_id}");
        assert_eq!(unknown_id["code"], "NOT_FOUND", "{unknown_id}");

        for v in [bad_title, no_session, unknown_id] {
            let code = v["code"].as_str().unwrap_or_default();
            assert!(
                allowed.contains(&code),
                "错误码 {code} 不在契约允许集内: {v}"
            );
        }
    }
}

/// 桌面窗口编排（`window.*`）的 RPC 双写守护：`SUPPORTED_METHODS` 声明 +
/// `dispatch_rust` 显式 match 臂 + 不命中 Python 侧车前缀 + `dispatch_sync` 可达。
///
/// 可达性用例刻意在**无宿主**下跑：桌面壳没注入 `WindowHost` 时五个方法必须如实回
/// `UNAVAILABLE` + `reason:"HOST_UNAVAILABLE"`。声明与可达是两件事，而「没宿主也回
/// ok:true」正是多屏面板会画出一块假第二屏的那类假成功。
#[cfg(test)]
mod window_rpc_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    const WINDOW_METHODS: &[&str] = &[
        "window.monitors",
        "window.list",
        "window.open",
        "window.place",
        "window.close",
    ];

    #[test]
    fn window_methods_are_declared_reachable_and_rust_only() {
        let src = include_str!("methods.rs");
        assert_eq!(WINDOW_METHODS.len(), 5, "窗口编排方法面 = 5 条");
        for m in WINDOW_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(m),
                "{m} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 判 false）"
            );
            let arm = format!("\"{m}\" =>");
            assert!(
                src.contains(&arm),
                "{m} 在 dispatch_rust 缺少显式 match 臂（宣称≠可达）"
            );
            assert!(
                !is_python_method(m),
                "{m} 的宿主在桌面壳，不得命中 Python 侧车前缀"
            );
        }
    }

    #[test]
    fn window_methods_are_reachable_and_honest_without_a_desktop_host() {
        // 宿主槽是进程级单例：与 window_host 自己的用例共用同一把串行闸。
        let _g = crate::tests::test_serialization::lock_blocking();
        let c = GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        };
        crate::gateway::window_host::clear_host();
        for (method, params) in [
            ("window.monitors", json!({})),
            ("window.list", json!({})),
            ("window.open", json!({ "view": "/deck" })),
            ("window.place", json!({ "label": "main", "monitor": 0 })),
            ("window.close", json!({ "label": "view-deck" })),
        ] {
            let v = dispatch_sync(&c, method, &params)
                .unwrap_or_else(|e| panic!("{method} 经 dispatch_sync 不可达: {e:?}"));
            assert_eq!(v["ok"], false, "{method} 无宿主时不得假成功: {v}");
            assert_eq!(v["code"], "UNAVAILABLE", "{method}: {v}");
            assert_eq!(v["reason"], "HOST_UNAVAILABLE", "{method}: {v}");
        }
    }
}

/// 线 B（小程序工程生成器）的 RPC 双写守护 —— 与
/// [`review_taskball_contract_tests`] 同款写法，但**只管自己那 3 条**：
/// `SUPPORTED_METHODS` 声明 + `dispatch_rust` 显式 match 臂 + `dispatch_sync` 可达。
/// 刻意另建常量表，不改既有 8 条断言（两条工作包互不踩脚）。
#[cfg(test)]
mod miniapp_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 本工作包（线 B）新增的方法面：3 条（契约钉版 v2 §2）。
    const MINIAPP_METHODS: &[&str] = &["miniapp.scaffold", "miniapp.diagnose", "miniapp.fix"];

    /// 隔离上下文：临时配置目录（模板落盘 / 台账不写用户库）。
    fn ctx() -> GatewayContext {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mgt-miniapp-rpc-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Config::set_config_dir_override(dir);
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    fn temp_project_dir(tag: &str) -> std::path::PathBuf {
        static DIR_SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mgt-miniapp-rpc-root-{tag}-{}-{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn miniapp_methods_are_declared_and_have_explicit_arms() {
        let src = include_str!("methods.rs");
        assert_eq!(MINIAPP_METHODS.len(), 3, "线 B 3 条（契约钉版 v2 §2）");
        for m in MINIAPP_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(m),
                "{m} 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 判 false）"
            );
            // 运行期拼针，避免测试源码里的字面量把断言自己喂绿
            let arm = format!("\"{m}\" =>");
            assert!(
                src.contains(&arm),
                "{m} 在 dispatch_rust 缺少显式 match 臂（match 之后的 if 不算）"
            );
        }
    }

    #[test]
    fn miniapp_methods_are_reachable_through_dispatch_sync() {
        let c = ctx();
        // ① 空入参必须被结构化拒绝（INVALID_REQUEST）—— 证明臂真实命中而不是落空
        let bad = dispatch_sync(&c, "miniapp.scaffold", &json!({}))
            .unwrap_or_else(|e| panic!("miniapp.scaffold 经 dispatch_sync 不可达: {e:?}"));
        assert_eq!(bad["ok"], false, "{bad}");
        assert_eq!(bad["code"], "INVALID_REQUEST", "{bad}");

        // ② 真实生成 → 诊断 → 修复，一条链全部可达且 ok
        let root = temp_project_dir("chain");
        let scaffolded = dispatch_sync(
            &c,
            "miniapp.scaffold",
            &json!({
                "platform": "wechat",
                "brief": "契约可达性用例",
                "root": root.to_string_lossy(),
            }),
        )
        .unwrap_or_else(|e| panic!("miniapp.scaffold 经 dispatch_sync 不可达: {e:?}"));
        assert_eq!(scaffolded["ok"], true, "{scaffolded}");
        assert!(
            !scaffolded["files"].as_array().unwrap().is_empty(),
            "files 必含平台入口三件套: {scaffolded}"
        );
        assert!(scaffolded["overwritten"].as_array().unwrap().is_empty());

        let diagnosed = dispatch_sync(
            &c,
            "miniapp.diagnose",
            &json!({ "root": root.to_string_lossy() }),
        )
        .unwrap_or_else(|e| panic!("miniapp.diagnose 经 dispatch_sync 不可达: {e:?}"));
        assert_eq!(diagnosed["ok"], true, "{diagnosed}");
        assert!(diagnosed["issues"].is_array());

        let fixed = dispatch_sync(
            &c,
            "miniapp.fix",
            &json!({ "root": root.to_string_lossy() }),
        )
        .unwrap_or_else(|e| panic!("miniapp.fix 经 dispatch_sync 不可达: {e:?}"));
        assert_eq!(fixed["ok"], true, "{fixed}");
        assert!(fixed["fixed"].as_u64().is_some(), "{fixed}");
        assert!(fixed["remaining"].as_u64().is_some(), "{fixed}");
    }

    /// 错误入参的错误码必须是契约里那四个之一（`INVALID_REQUEST` / `NOT_FOUND`）。
    #[test]
    fn miniapp_methods_use_only_contract_error_codes() {
        let c = ctx();
        let allowed = ["INVALID_REQUEST", "NOT_FOUND", "UNAVAILABLE", "INTERNAL"];

        // 空 brief / 非法 platform → INVALID_REQUEST
        let empty_brief =
            dispatch_sync(&c, "miniapp.scaffold", &json!({ "platform": "wechat" })).unwrap();
        assert_eq!(empty_brief["ok"], false, "{empty_brief}");
        assert_eq!(empty_brief["code"], "INVALID_REQUEST", "{empty_brief}");

        let bad_platform = dispatch_sync(
            &c,
            "miniapp.scaffold",
            &json!({ "platform": "harmonyos", "brief": "x" }),
        )
        .unwrap();
        assert_eq!(bad_platform["code"], "INVALID_REQUEST", "{bad_platform}");

        // diagnose/fix 缺 root → INVALID_REQUEST；root 不存在 → NOT_FOUND
        let no_root = dispatch_sync(&c, "miniapp.diagnose", &json!({})).unwrap();
        assert_eq!(no_root["ok"], false, "{no_root}");
        assert_eq!(no_root["code"], "INVALID_REQUEST", "{no_root}");

        let ghost_root =
            dispatch_sync(&c, "miniapp.fix", &json!({ "root": "Z:/no/such/dir/mgt" })).unwrap();
        assert_eq!(ghost_root["ok"], false, "{ghost_root}");
        assert_eq!(ghost_root["code"], "NOT_FOUND", "{ghost_root}");

        for v in [empty_brief, bad_platform, no_root, ghost_root] {
            let code = v["code"].as_str().unwrap_or_default();
            assert!(
                allowed.contains(&code),
                "错误码 {code} 不在契约允许集内: {v}"
            );
        }
    }
}

/// 渠道 RPC 路由契约（审计 AUD-02）：
///
/// ① 不再登记进 `RUST_FIRST_METHODS`（登记 = Rust 桩在侧车在线时也抢答）；
/// ② 异步 dispatch 里侧车优先分支必须**先于** `PY_FIRST` / `is_python_method`；
/// ③ 桩只在真正不可用时返回，且 reason 不得再声称 `sidecar_unavailable` 来掩盖
///    「Rust 只是没实现」。
#[cfg(test)]
mod channels_routing_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    const CHANNELS_METHODS: &[&str] = &["channels.status", "channels.pairings"];

    fn ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    /// 缺陷根因：这三条曾在 RUST_FIRST 里 ⇒ `if !v.is_null()` 直接落地，侧车真实现永不执行。
    #[test]
    fn channels_are_not_rust_first_so_the_sidecar_can_answer() {
        for m in CHANNELS_METHODS {
            assert!(
                SUPPORTED_METHODS.contains(m),
                "{m} 未在 SUPPORTED_METHODS 声明"
            );
            assert!(
                !RUST_FIRST_METHODS.contains(m),
                "{m} 又回到了 RUST_FIRST_METHODS：侧车在线时桩会再次抢答（AUD-02）"
            );
        }
    }

    /// 异步分派的顺序契约：渠道分支必须在 `PY_FIRST_METHODS` 判定之前。
    /// 顺序反了等价于「侧车优先」失效，而静态阅读很容易漏掉。
    #[test]
    fn channels_forward_branch_precedes_the_python_prefix_proxy() {
        let src = include_str!("methods.rs");
        let forward = src
            .find("\"channels.status\" | \"channels.pairings\"")
            .expect("异步 dispatch 缺少渠道转发分支");
        let py_first = src
            .find("if PY_FIRST_METHODS.contains(&method)")
            .expect("找不到 PY_FIRST 判定点");
        assert!(
            forward < py_first,
            "渠道转发分支必须排在 PY_FIRST 之前（forward={forward}, py_first={py_first}）"
        );
    }

    /// 同步路径没有 async 代理能力：必须回自描述降级台账，而不是 NOT_IMPLEMENTED。
    #[test]
    fn channels_sync_path_returns_an_honest_degraded_ledger() {
        let c = ctx();
        for m in CHANNELS_METHODS {
            let v = dispatch_sync(&c, m, &json!({}))
                .unwrap_or_else(|e| panic!("{m} 的同步路径不可达：{e:?}"));
            assert_eq!(v["degraded"], true, "{m} 应自描述为降级：{v}");
            let reason = v["degradedReason"].as_str().unwrap_or_default();
            assert!(!reason.is_empty(), "{m} 缺少 degradedReason：{v}");
            assert!(
                !reason.contains("sidecar_unavailable: Rust 无渠道适配器"),
                "{m} 的 reason 还在重复 AUD-02 的那句假话：{reason}"
            );
        }
        let status = dispatch_sync(&c, "channels.status", &json!({})).unwrap();
        assert!(
            status["degradedReason"]
                .as_str()
                .unwrap_or_default()
                .starts_with("sync_path_no_sidecar_proxy:"),
            "同步路径必须如实说明「这条路径不能代理」：{status}"
        );
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 长任务的空闲上限、探测超时、代理默认预算、可重试等待与默认返回条数。
const IDLE_TIMEOUT_SECS: u64 = 900;
/// 仅探测 / 状态类代理方法使用的短预算（审计 CRT-05：不得套到全部代理调用）。
const PY_PROXY_PROBE_BUDGET_SECS: u64 = 3;
/// 其余 Python 代理调用的默认预算：覆盖大库检索 / 日志 tail / 迁移预览等。
const PY_PROXY_DEFAULT_BUDGET_SECS: u64 = 120;
const RETRY_AFTER_MS: u64 = 800;
const DEFAULT_LIMIT: u64 = 100;
const DEFAULT_SEARCH_LIMIT: u64 = 50;

/// 台账 LS-01 `events.health` 契约守卫：声明 + dispatch 臂 + 运行期可达读数。
///
/// 为什么单列：LS-01 是后续长稳调参（LS-03~LS-05）的量具，「protocol.rs 声明 /
/// methods.rs 臂 / bus.rs 读数源」三处齐全才不构成幽灵声明。静态断言只证明「写了」，
/// 这里再走 `dispatch_sync` 证明「真可达」，且断言读数来自总线与 server 计数器
/// 本身（与 `doctor.status` 内嵌段同一函数，两处永不漂移）。
#[cfg(test)]
mod events_health_contract_tests {
    use super::*;
    use crate::gateway::protocol::SUPPORTED_METHODS;

    fn ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    #[test]
    fn events_health_is_declared_and_has_an_explicit_arm() {
        assert!(
            SUPPORTED_METHODS.contains(&"events.health"),
            "events.health 未在 SUPPORTED_METHODS 声明（前端 supportsMethod 判 false）"
        );
        let src = include_str!("methods.rs");
        assert!(
            src.contains("\"events.health\" => events_health(ctx)"),
            "events.health 缺少显式 dispatch 臂（声明≠可达，正是幽灵声明的形态）"
        );
    }

    #[test]
    fn events_health_reports_bus_and_resp_channel_readings() {
        let c = ctx();
        // 发布一帧，让 historyLen 是动态读数而非默认常量，证明读数源是真实总线。
        c.bus.publish(crate::events::Envelope::new(
            EventType::Status,
            json!({}),
            "events-health-contract",
        ));
        let v = dispatch_sync(&c, "events.health", &json!({}))
            .unwrap_or_else(|e| panic!("events.health 经 dispatch_sync 不可达: {e:?}"));
        assert_eq!(v["ok"], true, "{v}");
        // 字段以审计底稿 R16（observability_snapshot）为准，一个不能少。
        for key in [
            "droppedEvents",
            "terminalLostEvents",
            "pendingTerminalResends",
            "subscribers",
            "historyLen",
            "historyCapacity",
            "subscriberBufferCapacity",
            "maxTerminalResendsInFlight",
        ] {
            assert!(
                v[key].is_number(),
                "R16 字段 {key} 必须出现在 events.health 应答: {v}"
            );
        }
        assert_eq!(v["historyLen"], 1, "回放缓冲水位应反映刚发布的那一帧");
        // LS-02 溢出计数读取点：必须与 server::resp_overflow_snapshot 逐字一致。
        let snap = server::resp_overflow_snapshot();
        assert_eq!(v["respChannel"]["capacity"], snap["capacity"], "{v}");
        assert_eq!(
            v["respChannel"]["overflowDropped"], snap["overflowDropped"],
            "{v}"
        );
    }
}

#[cfg(test)]
mod proxy_timeout_tests {
    use super::*;

    /// 审计 CRT-05：3s 只用于探测/状态类；读、写、长任务不得共用短预算。
    #[test]
    fn proxy_timeout_is_tiered_by_verb() {
        for method in [
            "onboarding.status",
            "config.get",
            "channels.status",
            "onboarding.provider.probe",
            "health",
        ] {
            assert_eq!(
                py_proxy_timeout_secs(method),
                PY_PROXY_PROBE_BUDGET_SECS,
                "{method} 属于探测/状态类，应使用短预算"
            );
        }
        for method in [
            "sessions.search",
            "logs.tail",
            "migration.sources.preview",
            "onboarding.router.configure",
            "skills.deps.install",
            "cron.run",
        ] {
            assert_eq!(
                py_proxy_timeout_secs(method),
                PY_PROXY_DEFAULT_BUDGET_SECS,
                "{method} 不是探测类，3s 会把它误判成超时"
            );
        }
    }
}
