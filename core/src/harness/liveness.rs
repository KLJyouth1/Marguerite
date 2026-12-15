//! 子代理/后台任务**监管协议**（工单 #33 · 设计册 §⑧）
//!
//! # 它解决的那件产品事故
//!
//! 桌面端出现过「说在跑 / 看不到动静 / 实际卡死」：运行状态只存在于事件流里，
//! 进程重启即归零（[`crate::gateway::run_registry`] 是只读投影），而子代理与后台
//! 任务**没有**主回合卡死看门狗（`gateway/chat.rs` 的 `TURN_STALLED`）的对应物。
//! 本模块把 §⑧ 的契约落成代码：
//!
//! | § | 契约 | 落点 |
//!|---|---|---|
//!| 8.1 | 六态状态机 + `harness_runs` 增列 | [`RunState`] + `ledger` v3 列 + [`run_card`] |
//!| 8.2 | 活性证据四件套 | [`LivenessEvidence`] / [`observe`] |
//!| 8.3 | 心跳与卡住判定（阈值 + 可查询依据） | [`StallThresholds`] / [`classify`] / [`StallReport`] |
//!| 8.4 | 重试 / 改派 / 终止（真取消 + 回执） | [`retry_gate`] / [`reassign_run`] / [`terminate_run`] |
//!| 8.5 | 脱离托管 / 断点续跑 / 重启恢复 | [`detach_run`] / [`save_run_checkpoint`] / [`plan_resume`] / [`hydrate_after_restart`] |
//!| 8.6 | 进度实时冒泡 | [`Envelope::run_liveness`]（线名 `run_liveness`） |
//!| 8.7 | 主智能体定期自检 | [`tick`] / [`sweep_once`] / [`ensure_supervisor_started`] / [`selfcheck_report`] |
//!
//! # 三条不可让的纪律
//!
//! 1. **状态轴 ≠ 结论轴**：`state` 只回答「还在不在动」，`verdict` 只回答「做没做对」。
//!    「跑完了」永远不等于「做对了」。
//! 2. **没有证据就说没有证据**：四件观测全缺时判红并标 `RUN_NO_EVIDENCE`，
//!    **不得**继续显示 `running`（与 `run_registry` 的「读不到投影必须显示未知」同源）。
//! 3. **不新造第二套监督**：主回合仍由 `gateway/chat.rs` 的看门狗收口，
//!    本模块只接管它覆盖不到的子代理/后台/计划步；看门狗的两条经验原样继承——
//!    「等待用户不是卡死」（2026-11-25 教训）与「看门狗跑在独立 OS 线程，
//!    tokio 运行时被饿死时仍要能醒来收口」。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use crate::events::envelope::Envelope;
use crate::events::EventBus;

use super::ledger::{
    self, is_valid_run_state, ActivityRecord, HarnessLedger, LivenessRow, LivenessUpdate,
    RunRegistration, UNFINISHED_RUN_STATES,
};

// MAGIC-NUMBERS：监管阈值起点值集中在此（§8.3 阈值表），全部 env 可覆盖，
// 由 #27 在本机实测校准；散进判定式的裸数字一律具名。
/// 无心跳时的默认心跳间隔。
pub const DEFAULT_HEARTBEAT_SECS: u64 = 15;
/// 模型流式无增量的判红起点。与 `gateway::chat.rs` 的 `DEFAULT_TURN_STALL_SECS` 同值：
/// 那个常量是私有的，这里刻意不复用，两处同值由 `chat_turn_threshold_matches_turn_watchdog`
/// 单测钉住，谁改谁红。
pub const DEFAULT_MODEL_STREAM_SECS: u64 = 90;
/// 工具执行中的静态兜底阈值（learned 超时取 `max(此值, learned)`，只增不减）。
pub const DEFAULT_TOOL_SECS: u64 = 300;
/// 后台 shell / 长命令的 stdout 静默阈值。
pub const DEFAULT_SHELL_SECS: u64 = 120;
/// 黄→红的倍数（§8.3 的 `k≥2`）。
pub const DEFAULT_CONFIRMED_FACTOR: f64 = 2.0;
/// 判定卡住所需的「无进展」证据件数（§8.3 的 `静默证据数 ≥ 3`）。
/// 件数口径由 [`LivenessEvidence::stale_count`] 定义（工具件没查过不计，防门槛被凭空凑齐）。
pub const DEFAULT_STALE_PIECES_REQUIRED: usize = 3;
/// 自检循环默认扫描间隔（§8.7「idle 或每 30min」）。
pub const DEFAULT_SUPERVISOR_SECS: u64 = 1800;
/// 扫描间隔下限：低于此值就是拿台账当轮询器打，不是监管。
const MIN_SUPERVISOR_SECS: u64 = 5;
/// 单次扫描的 run 上限（有界，防止台账增长把自检拖成扫描风暴）。
pub const SWEEP_LIMIT: usize = 200;
/// 状态卡列表上限。
pub const CARD_LIMIT: usize = 60;
/// 执行体「不在登记表」的宽限窗口：run 刚登记、执行体还没建探针的竞态。
const GONE_GRACE_MS: i64 = 5_000;

/// §8.1b 六态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// 已分发未开跑（拿到 run_id、没拿到并发许可）
    Queued,
    /// 在跑且有活动证据
    Running,
    /// 疑似卡住（黄）/ 判定卡住（红），由 `stall_code` 区分
    Stalled,
    /// 等待用户 / 依赖 / 审批 —— **不是故障**
    Blocked,
    /// 未达成（子因走 `error_code`：timeout/cancelled/crashed/orphaned/superseded）
    Failed,
    /// 正常跑完（终态）；达成与否仍由 `verdict` 表达
    Succeeded,
}

impl RunState {
    pub const ALL: [RunState; 6] = [
        RunState::Queued,
        RunState::Running,
        RunState::Stalled,
        RunState::Blocked,
        RunState::Failed,
        RunState::Succeeded,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RunState::Queued => "queued",
            RunState::Running => "running",
            RunState::Stalled => "stalled",
            RunState::Blocked => "blocked",
            RunState::Failed => "failed",
            RunState::Succeeded => "succeeded",
        }
    }

    pub fn parse(raw: &str) -> Option<RunState> {
        match raw.trim() {
            "queued" => Some(RunState::Queued),
            "running" => Some(RunState::Running),
            "stalled" => Some(RunState::Stalled),
            "blocked" => Some(RunState::Blocked),
            "failed" => Some(RunState::Failed),
            "succeeded" => Some(RunState::Succeeded),
            _ => None,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, RunState::Failed | RunState::Succeeded)
    }

    /// UI 徽章档位（稳定枚举，供 #28 选色；前端不得自行推断颜色语义）。
    pub fn badge(self) -> &'static str {
        match self {
            RunState::Queued => "idle",
            RunState::Running => "live",
            RunState::Stalled => "warn",
            RunState::Blocked => "wait",
            RunState::Failed => "fail",
            RunState::Succeeded => "pass",
        }
    }
}

/// 六态字符串全集（与 `ledger::RUN_STATES` 同一事实源，一致性由单测钉住）。
pub const RUN_STATE_NAMES: [&str; 6] = [
    "queued",
    "running",
    "stalled",
    "blocked",
    "failed",
    "succeeded",
];

/// 事件与台账里出现的**稳定码**（唯一允许进 payload 的判定文本：前端按码查六语言文案，
/// 后端不把中文塞进事件载荷 —— 与 `orchestration::task_state::BlockedCode` 同纪律）。
pub mod codes {
    pub const RUN_STALL_SUSPECTED: &str = "RUN_STALL_SUSPECTED";
    pub const RUN_STALLED: &str = "RUN_STALLED";
    pub const RUN_NO_EVIDENCE: &str = "RUN_NO_EVIDENCE";
    pub const RUN_RECOVERED: &str = "RUN_RECOVERED";
    pub const RUN_BLOCKED: &str = "RUN_BLOCKED";
    pub const RUN_DETACHED: &str = "RUN_DETACHED";
    pub const RUN_TERMINATED: &str = "RUN_TERMINATED";
    pub const RUN_RETRIED: &str = "RUN_RETRIED";
    pub const RUN_RETRY_BLOCKED: &str = "RUN_RETRY_BLOCKED";
    pub const RUN_REASSIGNED: &str = "RUN_REASSIGNED";
    pub const RUN_ORPHANED: &str = "RUN_ORPHANED";
    pub const RUN_RESUMED: &str = "RUN_RESUMED";
    pub const RUN_REAPED: &str = "RUN_REAPED";
    pub const RUN_HEARTBEAT: &str = "RUN_HEARTBEAT";
    /// 执行体自己收尾（终态，但**达成与否看 verdict**）
    pub const RUN_COMPLETED: &str = "RUN_COMPLETED";
    pub const RUN_FAILED: &str = "RUN_FAILED";
    pub const DISPATCH_REJECTED: &str = "DISPATCH_REJECTED";
    pub const DISPATCH_AUDITED: &str = "DISPATCH_AUDITED";
}

/// 证据件名（稳定枚举）。
pub mod pieces {
    pub const PROC: &str = "proc";
    pub const LOG: &str = "log";
    pub const FILES: &str = "files";
    pub const TOOL: &str = "tool";
    pub const ALL: [&str; 4] = [PROC, LOG, FILES, TOOL];
}

/// 被监管的 run 类型（§8.3 阈值表的行）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// 主对话回合（由 `gateway/chat.rs` 看门狗收口，本模块不重复判）
    ChatTurn,
    /// 子代理
    Subagent,
    /// 后台 shell / 长命令 / 外部 CLI
    Background,
    /// 计划步骤
    PlanStep,
}

impl RunKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RunKind::ChatTurn => "chat_turn",
            RunKind::Subagent => "subagent",
            RunKind::Background => "background",
            RunKind::PlanStep => "plan_step",
        }
    }

    pub fn parse(raw: &str) -> Option<RunKind> {
        match raw.trim() {
            "chat_turn" => Some(RunKind::ChatTurn),
            "subagent" => Some(RunKind::Subagent),
            "background" => Some(RunKind::Background),
            "plan_step" => Some(RunKind::PlanStep),
            _ => None,
        }
    }
}

/// E1 —— 进程 / 执行体存活。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcEvidence {
    /// 活着（pid 探测为真，或执行体仍挂在本进程活跃登记表上）
    Alive,
    /// 已不在（pid 探测为假，或执行体从登记表消失）
    Gone,
    /// 无从判定 —— 计入「缺失证据」，不计入「静默」
    Unknown,
}

impl ProcEvidence {
    pub fn as_str(self) -> &'static str {
        match self {
            ProcEvidence::Alive => "alive",
            ProcEvidence::Gone => "gone",
            ProcEvidence::Unknown => "unknown",
        }
    }
}

/// §8.2 活性证据四件套。
///
/// 序列化为设计册规定的形状：
/// `{"proc":"alive|gone|unknown","log":{"mtime_ms":..,"bytes":..,"delta":..},
///   "files":{"changed":..},"tool":{"ledger_rows":..,"last_state":".."},"observed_at":..}`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivenessEvidence {
    pub proc: ProcEvidence,
    /// 存活判定的**依据**（`pid:4321` / `registry:live`），卡片可核对而不是自说自话
    pub proc_detail: Option<String>,
    /// E2 转录推进
    pub log: Option<LogEvidence>,
    /// E3 产物变化
    pub files: Option<FilesEvidence>,
    /// E4 工具回执
    pub tool: Option<ToolEvidence>,
    pub observed_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogEvidence {
    pub mtime_ms: i64,
    pub bytes: i64,
    /// 与上一次观测的字节差（首次观测记 0，不谎报「推进了多少」）
    pub delta: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FilesEvidence {
    /// 本轮新增/变更的产物条数
    pub changed: i64,
    /// 当前存在的产物条数
    pub present: i64,
    pub max_mtime_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolEvidence {
    pub ledger_rows: i64,
    pub delta: i64,
    pub last_state: Option<String>,
}

impl LivenessEvidence {
    /// 「什么都没有」——四件全 `Unknown`，触发 §8.2 的无证据判红。
    pub fn unknown(now_ms: i64) -> Self {
        Self {
            proc: ProcEvidence::Unknown,
            proc_detail: None,
            log: None,
            files: None,
            tool: None,
            observed_at_ms: now_ms,
        }
    }

    /// 观测到了、但**没有推进**的件（静默）。
    pub fn silent_pieces(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.proc == ProcEvidence::Gone {
            out.push(pieces::PROC);
        }
        if self.log.is_some_and(|l| l.delta <= 0) {
            out.push(pieces::LOG);
        }
        if self.files.is_some_and(|f| f.changed <= 0) {
            out.push(pieces::FILES);
        }
        if self.tool.as_ref().is_some_and(|t| t.delta <= 0) {
            out.push(pieces::TOOL);
        }
        out
    }

    /// 压根没被观测到的件（缺失）。
    pub fn unknown_pieces(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.proc == ProcEvidence::Unknown {
            out.push(pieces::PROC);
        }
        if self.log.is_none() {
            out.push(pieces::LOG);
        }
        if self.files.is_none() {
            out.push(pieces::FILES);
        }
        if self.tool.is_none() {
            out.push(pieces::TOOL);
        }
        out
    }

    /// 「没有进展」的件数 = 观测到静默 + 该观测却缺失。
    ///
    /// 缺失为什么算一件：拿不到证据本身就是问题（§8.2「没有证据就说没有证据」）。
    /// **唯一例外是 `tool` 件**：E4 的台账在 §7.1「动作类工具必须写台账」落地前
    /// 合法地是空的（§8.2 现状证据：`tool_ledger` 实测 0 行），把「这个 run 没有工具回执」
    /// 记成一件无进展，会让每个正常 run 凭空多一件、把 §8.3 的「静默证据数 ≥3」
    /// 门槛悄悄降成「两件缺 + 一件静默」。工具件只在**真查过**且 `delta ≤ 0` 时计入。
    ///
    /// 这条口子不会放过真卡死：四件全缺仍由 [`Self::all_unknown`] 走
    /// `RUN_NO_EVIDENCE` 判红分支，与件数无关。
    pub fn stale_count(&self) -> usize {
        self.silent_pieces().len()
            + self
                .unknown_pieces()
                .iter()
                .filter(|piece| **piece != pieces::TOOL)
                .count()
    }

    /// 四件全无观测 —— 卡片显示「无证据」并判红。
    pub fn all_unknown(&self) -> bool {
        self.unknown_pieces().len() == pieces::ALL.len()
    }

    /// 正在动的件（卡片「凭什么叫它在跑」的证据摘要）。
    pub fn moving_pieces(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.proc == ProcEvidence::Alive {
            out.push(pieces::PROC);
        }
        if self.log.is_some_and(|l| l.delta > 0) {
            out.push(pieces::LOG);
        }
        if self.files.is_some_and(|f| f.changed > 0) {
            out.push(pieces::FILES);
        }
        if self.tool.as_ref().is_some_and(|t| t.delta > 0) {
            out.push(pieces::TOOL);
        }
        out
    }

    /// 一行摘要（进心跳 payload 与日志，回答「凭什么叫它在跑」而不搬整份 JSON）。
    pub fn digest(&self) -> String {
        let log = match self.log {
            Some(l) => format!("+{}/{}", l.delta, l.bytes),
            None => "none".to_string(),
        };
        let files = match self.files {
            Some(f) => format!("{}of{}", f.changed, f.present),
            None => "none".to_string(),
        };
        let tool = match &self.tool {
            Some(t) => format!("+{}/{}", t.delta, t.ledger_rows),
            None => "none".to_string(),
        };
        format!(
            "proc:{}|log:{}|files:{}|tool:{}",
            self.proc.as_str(),
            log,
            files,
            tool
        )
    }

    pub fn to_json(&self) -> Value {
        json!({
            "proc": self.proc.as_str(),
            "procDetail": self.proc_detail,
            "log": self.log.map(|l| json!({
                "mtime_ms": l.mtime_ms, "bytes": l.bytes, "delta": l.delta
            })),
            "files": self.files.map(|f| json!({
                "changed": f.changed, "present": f.present, "max_mtime_ms": f.max_mtime_ms
            })),
            "tool": self.tool.as_ref().map(|t| json!({
                "ledger_rows": t.ledger_rows, "delta": t.delta, "last_state": t.last_state
            })),
            "observed_at": self.observed_at_ms,
        })
    }

    /// 从台账 `evidence` 列读回。解析失败按「无观测」处理（不猜一个默认值）。
    pub fn from_json(raw: &str, fallback_at_ms: i64) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            return Self::unknown(fallback_at_ms);
        };
        let proc = match value.get("proc").and_then(Value::as_str) {
            Some("alive") => ProcEvidence::Alive,
            Some("gone") => ProcEvidence::Gone,
            _ => ProcEvidence::Unknown,
        };
        let num = |obj: Option<&Value>, key: &str| -> Option<i64> {
            obj.and_then(|v| v.get(key)).and_then(Value::as_i64)
        };
        let log = value.get("log");
        let files = value.get("files");
        let tool = value.get("tool");
        Self {
            proc,
            proc_detail: value
                .get("procDetail")
                .and_then(Value::as_str)
                .map(str::to_string),
            log: log.map(|_| LogEvidence {
                mtime_ms: num(log, "mtime_ms").unwrap_or(0),
                bytes: num(log, "bytes").unwrap_or(0),
                delta: num(log, "delta").unwrap_or(0),
            }),
            files: files.map(|_| FilesEvidence {
                changed: num(files, "changed").unwrap_or(0),
                present: num(files, "present").unwrap_or(0),
                max_mtime_ms: num(files, "max_mtime_ms").unwrap_or(0),
            }),
            tool: tool.map(|_| ToolEvidence {
                ledger_rows: num(tool, "ledger_rows").unwrap_or(0),
                delta: num(tool, "delta").unwrap_or(0),
                last_state: tool
                    .and_then(|t| t.get("last_state"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
            }),
            observed_at_ms: num(Some(&value), "observed_at").unwrap_or(fallback_at_ms),
        }
    }
}

/// §8.3 阈值表（起点值，全部 env 可覆盖）。
#[derive(Debug, Clone)]
pub struct StallThresholds {
    pub model_stream: Duration,
    pub tool: Duration,
    pub subagent: Duration,
    pub shell: Duration,
    pub confirmed_factor: f64,
    pub stale_pieces_required: usize,
}

impl Default for StallThresholds {
    fn default() -> Self {
        Self::standard()
    }
}

impl StallThresholds {
    fn standard() -> Self {
        Self {
            model_stream: Duration::from_secs(DEFAULT_MODEL_STREAM_SECS),
            tool: Duration::from_secs(DEFAULT_TOOL_SECS),
            // 子代理整体阈值复用现成配置位（`SubAgentConfig::default_timeout`），
            // 不另造一个「看起来像超时」的数：两处不同值会让状态卡与执行体互相打脸。
            subagent: crate::agent::subagent::subagent_timeout(),
            shell: Duration::from_secs(DEFAULT_SHELL_SECS),
            confirmed_factor: DEFAULT_CONFIRMED_FACTOR,
            stale_pieces_required: DEFAULT_STALE_PIECES_REQUIRED,
        }
    }

    /// 进程级缓存：扫描循环里每轮重读 env 会让「阈值」变成随调用点漂移的量。
    pub fn from_env() -> Self {
        static CACHE: OnceLock<StallThresholds> = OnceLock::new();
        CACHE.get_or_init(Self::from_env_uncached).clone()
    }

    fn from_env_uncached() -> Self {
        let mut base = Self::standard();
        // 主回合与 `chat.rs` 看门狗共用同一个 env 名：两处判据必须同步，
        // 否则会出现「看门狗已 abort、状态卡还在 running」的自相矛盾。
        if let Some(v) = env_secs("MARGUERITE_TURN_STALL_TIMEOUT_SECS") {
            base.model_stream = v;
        }
        if let Some(v) = env_secs("MARGUERITE_RUN_STALL_TOOL_SECS") {
            base.tool = v;
        }
        if let Some(v) = env_secs("MARGUERITE_RUN_STALL_SUBAGENT_SECS") {
            base.subagent = v;
        }
        if let Some(v) = env_secs("MARGUERITE_RUN_STALL_SHELL_SECS") {
            base.shell = v;
        }
        if let Ok(raw) = std::env::var("MARGUERITE_RUN_STALL_CONFIRMED_FACTOR") {
            if let Ok(v) = raw.trim().parse::<f64>() {
                if v.is_finite() && v >= 1.0 {
                    base.confirmed_factor = v;
                }
            }
        }
        if let Ok(raw) = std::env::var("MARGUERITE_RUN_STALL_STALE_PIECES") {
            if let Ok(v) = raw.trim().parse::<usize>() {
                // 夹在 1..=件数：要求「5 件静默」在四件套下永远不成立，等于悄悄关掉判红。
                if v > 0 {
                    base.stale_pieces_required = v.min(pieces::ALL.len());
                }
            }
        }
        base
    }

    pub fn for_kind(&self, kind: RunKind) -> Duration {
        match kind {
            RunKind::ChatTurn => self.model_stream,
            RunKind::Subagent => self.subagent,
            RunKind::Background => self.shell,
            RunKind::PlanStep => self.tool,
        }
    }

    /// 工具执行中的阈值：`max(静态兜底, learned)`，**只增不减**（§8.3 工具行）。
    ///
    /// learned 值直接取既有 [`crate::agent::timeout_learning`]（样本不足时它自己返回
    /// `None`，符合「超时不是样本 / 样本不足不用分位数」两条红线），本模块不另造估算器。
    pub fn tool_threshold_for(&self, current_tool: Option<&str>) -> Duration {
        let static_default = self.tool;
        let Some(tool) = current_tool.map(str::trim).filter(|t| !t.is_empty()) else {
            return static_default;
        };
        let ceiling = static_default * 4;
        match crate::agent::timeout_learning::global().suggest(tool, static_default, ceiling) {
            Some(learned) => learned.max(static_default),
            None => static_default,
        }
    }
}

fn env_secs(name: &str) -> Option<Duration> {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .map(Duration::from_secs)
}

/// 判定等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StallLevel {
    Healthy,
    /// 黄：超阈值但不足以断定卡死
    Suspected,
    /// 红：判定卡住（或彻底没有证据）
    Confirmed,
}

/// 一次活性判定的完整依据（**可查询**：结论 + 阈值读数 + 最后证据一起给）。
#[derive(Debug, Clone)]
pub struct StallReport {
    pub level: StallLevel,
    /// 稳定码（`None` = 健康）
    pub code: Option<&'static str>,
    /// ASCII 结构化依据（进台账与事件；不含中文，前端按 code 查表）
    pub reason: String,
    pub idle_ms: i64,
    pub heartbeat_idle_ms: Option<i64>,
    pub threshold_ms: u64,
    pub factor: f64,
    pub stale_pieces: usize,
    pub silent: Vec<String>,
    pub unknowns: Vec<String>,
    pub evidence: LivenessEvidence,
    pub waiting_on_user: bool,
}

impl StallReport {
    /// 事件 `transition` 用的短名（UI 合流点按它切卡状态）。
    pub fn transition(&self) -> &'static str {
        if self.waiting_on_user {
            "blocked"
        } else {
            match self.level {
                StallLevel::Healthy => "healthy",
                StallLevel::Suspected => "suspected",
                StallLevel::Confirmed => "stalled",
            }
        }
    }
}

/// 活性判定（§8.3 判定算法；确定性、可单测）。
///
/// ```text
/// blocked     := waiting_on_user                         → 不判卡死（2026-11-25 教训）
/// no_evidence := 四件全部无观测                            → confirmed(RUN_NO_EVIDENCE)
/// suspected   := idle ≥ threshold
/// confirmed   := idle ≥ threshold×factor ∧ 心跳也静默 ≥ threshold ∧ 无进展件数 ≥ required
/// ```
///
/// `idle` 只按「有产出」的观测计 —— 心跳不刷新它（`run_registry` 的
/// 「心跳只证明进程活着，不代表有产出」同一条纪律）。但**判红**额外要求心跳也静默：
/// 「循环还在跳、就是没输出」属于黄区（长命令真的在跑），
/// 「跳都没跳 + 四件全无进展」才是产品意义上必须标红的卡死。
///
/// 「无进展件数」的口径见 [`LivenessEvidence::stale_count`]：工具件**没查过**不计件
/// （E4 台账现在合法为空），查了且没推进才计件。
#[allow(clippy::too_many_arguments)]
pub fn classify(
    kind: RunKind,
    now_ms: i64,
    last_activity_ms: Option<i64>,
    last_heartbeat_ms: Option<i64>,
    waiting_on_user: bool,
    current_tool: Option<&str>,
    evidence: LivenessEvidence,
    thresholds: &StallThresholds,
) -> StallReport {
    let base = match current_tool.map(str::trim).filter(|t| !t.is_empty()) {
        // 正在等某个工具的回合（后台 shell / 计划步）：阈值取该工具的 learned 值
        Some(_) if !matches!(kind, RunKind::Subagent) => {
            thresholds.tool_threshold_for(current_tool)
        }
        _ => thresholds.for_kind(kind),
    };
    let threshold_ms = base.as_millis() as u64;
    let idle_ms = last_activity_ms
        .map(|ts| (now_ms - ts).max(0))
        // 从未有过活动：按「至少静默了一个阈值」处理（宁可多看一眼，不虚报具体秒数）
        .unwrap_or(threshold_ms as i64);
    let heartbeat_idle_ms = last_heartbeat_ms.map(|ts| (now_ms - ts).max(0));
    let silent: Vec<String> = evidence
        .silent_pieces()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let unknowns: Vec<String> = evidence
        .unknown_pieces()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let stale = evidence.stale_count();
    let factor = if threshold_ms == 0 {
        0.0
    } else {
        idle_ms as f64 / threshold_ms as f64
    };

    macro_rules! verdict {
        ($level:expr, $code:expr, $reason:expr) => {
            StallReport {
                level: $level,
                code: $code,
                reason: $reason,
                idle_ms,
                heartbeat_idle_ms,
                threshold_ms,
                factor: round2(factor),
                stale_pieces: stale,
                silent: silent.clone(),
                unknowns: unknowns.clone(),
                evidence: evidence.clone(),
                waiting_on_user,
            }
        };
    }

    if waiting_on_user {
        return verdict!(
            StallLevel::Healthy,
            None,
            format!("blocked_on_user idle={idle_ms}ms threshold={threshold_ms}ms")
        );
    }
    if evidence.all_unknown() {
        return verdict!(
            StallLevel::Confirmed,
            Some(codes::RUN_NO_EVIDENCE),
            format!(
                "no_evidence idle={idle_ms}ms threshold={threshold_ms}ms missing={}",
                pieces::ALL.join("|")
            )
        );
    }
    if (idle_ms as u64) < threshold_ms {
        return verdict!(StallLevel::Healthy, None, String::new());
    }
    let heartbeat_silent = match heartbeat_idle_ms {
        // 从没发过心跳：等价于「心跳也静默」——这正是「说在跑但没动静」的形态
        None => true,
        Some(age) => (age as u64) >= threshold_ms,
    };
    let confirmed = (idle_ms as f64) >= threshold_ms as f64 * thresholds.confirmed_factor
        && heartbeat_silent
        && stale >= thresholds.stale_pieces_required;
    if confirmed {
        return verdict!(
            StallLevel::Confirmed,
            Some(codes::RUN_STALLED),
            format!(
                "activity_idle={idle_ms}ms threshold={threshold_ms}ms factor={:.2} heartbeat_idle={}ms stale={stale} silent={} unknown={}",
                factor,
                heartbeat_idle_ms.unwrap_or(-1),
                silent.join("|"),
                unknowns.join("|"),
            )
        );
    }
    verdict!(
        StallLevel::Suspected,
        Some(codes::RUN_STALL_SUSPECTED),
        format!(
            "activity_idle={idle_ms}ms threshold={threshold_ms}ms factor={:.2} heartbeat_idle={}ms stale={stale} need={} confirmed_needs_factor={:.2}",
            factor,
            heartbeat_idle_ms.unwrap_or(-1),
            thresholds.stale_pieces_required,
            thresholds.confirmed_factor,
        )
    )
}

fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

// ==================== 进程内活跃登记表（E1 的真实依据）====================

/// 一个在飞 run 的观测规格。
#[derive(Debug, Clone)]
pub struct RunSpec {
    pub run_id: String,
    pub session_id: String,
    pub kind: RunKind,
    pub target: String,
    pub parent_run_id: Option<String>,
    /// 外部子进程 pid（`harness::dispatch` 的 CLI 运行）；进程内任务留 `None`
    pub pid: Option<u32>,
    /// E2 转录文件
    pub transcript_path: Option<PathBuf>,
    /// E3 期望产物（路径或单层 glob）
    pub expected_artifacts: Vec<String>,
    pub lease_owner: Option<String>,
    pub contract_hash: Option<String>,
}

impl RunSpec {
    /// 最小规格（子代理 / 后台任务的常用构造）。
    pub fn new(run_id: impl Into<String>, session_id: impl Into<String>, kind: RunKind) -> Self {
        Self {
            run_id: run_id.into(),
            session_id: session_id.into(),
            kind,
            target: String::new(),
            parent_run_id: None,
            pid: None,
            transcript_path: None,
            expected_artifacts: Vec::new(),
            lease_owner: Some("turn".to_string()),
            contract_hash: None,
        }
    }
}

struct ProbeEntry {
    spec: RunSpec,
    /// `note_activity` 推的内存时钟（原子：工具回调里也要推它）
    last_activity_ms: Arc<AtomicI64>,
    current_tool: Option<String>,
    waiting_on_user: bool,
    registered_at_ms: i64,
    last_log_bytes: i64,
    last_file_mtime_ms: i64,
    last_tool_rows: i64,
    last_transition: &'static str,
    last_code: Option<&'static str>,
}

impl ProbeEntry {
    fn snapshot(&self) -> ProbeSnapshot {
        ProbeSnapshot {
            spec: self.spec.clone(),
            last_activity_ms: self.last_activity_ms.load(Ordering::Relaxed),
            current_tool: self.current_tool.clone(),
            waiting_on_user: self.waiting_on_user,
            registered_at_ms: self.registered_at_ms,
            last_transition: self.last_transition,
            last_code: self.last_code,
        }
    }
}

/// 一次探针读取的快照（读锁内不碰台账/事件，避免持锁跨 IO）。
struct ProbeSnapshot {
    spec: RunSpec,
    last_activity_ms: i64,
    current_tool: Option<String>,
    waiting_on_user: bool,
    registered_at_ms: i64,
    last_transition: &'static str,
    last_code: Option<&'static str>,
}

fn probes() -> &'static Mutex<HashMap<String, ProbeEntry>> {
    static P: OnceLock<Mutex<HashMap<String, ProbeEntry>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 登记一个在飞 run（同时写台账的 `queued`/`running` 行）。
///
/// 幂等：同一 `run_id` 重复登记只刷新规格，不重置活动时钟与开始时间
/// （`ledger::register_run` 的 upsert 也不回卷 `started_at_ms`）。
pub fn register(spec: RunSpec, initial: RunState, ledger: Option<&HarnessLedger>) {
    let initial = if initial.is_terminal() {
        RunState::Queued
    } else {
        initial
    };
    if let Some(l) = ledger {
        let _ = l.register_run(&RunRegistration {
            run_id: &spec.run_id,
            session_id: &spec.session_id,
            target: &spec.target,
            run_kind: spec.kind.as_str(),
            parent_run_id: spec.parent_run_id.as_deref(),
            lease_owner: spec.lease_owner.as_deref().or(Some("turn")),
            state: initial.as_str(),
            model: "",
            policy: "",
            contract_hash: spec.contract_hash.as_deref(),
        });
    }
    let mut map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.entry(spec.run_id.clone())
        .and_modify(|entry| {
            // 已存在：只换规格，保留时钟与基线（重复登记不得把「在跑」打回「刚排队」）
            entry.spec = spec.clone();
        })
        .or_insert_with(|| ProbeEntry {
            spec: spec.clone(),
            last_activity_ms: Arc::new(AtomicI64::new(if initial == RunState::Running {
                now_ms()
            } else {
                0
            })),
            current_tool: None,
            waiting_on_user: false,
            registered_at_ms: now_ms(),
            last_log_bytes: -1,
            last_file_mtime_ms: 0,
            last_tool_rows: -1,
            last_transition: "healthy",
            last_code: None,
        });
}

/// 执行体真的开跑（拿到并发许可）→ 台账 `running` + 活动时钟起算。
pub fn mark_running(run_id: &str, ledger: Option<&HarnessLedger>) -> bool {
    let at = now_ms();
    if let Some(entry) = probes()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(run_id)
    {
        entry.last_activity_ms.store(at, Ordering::Relaxed);
    }
    let mut wrote = false;
    if let Some(l) = ledger {
        wrote = l.mark_run_running(run_id).unwrap_or(false);
        if wrote {
            let _ = l.append_activity(&ActivityRecord {
                run_id: run_id.to_string(),
                session_id: session_of(run_id),
                kind: "state_change".to_string(),
                state: RunState::Running.as_str().to_string(),
                actor: "turn".to_string(),
                reason: Some("concurrency_permit_acquired".to_string()),
                evidence_json: json!({ "atMs": at }).to_string(),
                at_ms: at,
            });
        }
    }
    wrote
}

/// 记录一次「有产出」的活动（工具回执 / 转录推进 / 产物落盘）。
///
/// 这是心跳**之外**的另一条时钟：只证明活着的心跳不能刷新它（§8.3）。
/// 未登记的 run 直接忽略（不凭空造观测条目）。
pub fn note_activity(run_id: &str) {
    if run_id.trim().is_empty() {
        return;
    }
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = map.get(run_id) {
        entry.last_activity_ms.store(now_ms(), Ordering::Relaxed);
    }
}

/// 工具回执到账：推进活动时钟 + 记一次已完成步骤（§8.5-2 的断点明细）。
///
/// 只对**已登记**的 run 生效：未接监管的调用点（run 级上报器）直接跳过，
/// 不给它写盘、也不凭空造一条活性记录。
pub fn note_tool_result(run_id: &str, tool: &str, ok: bool, elapsed_ms: u64) {
    if !is_live(run_id) {
        return;
    }
    note_activity(run_id);
    note_current_tool(run_id, None);
    append_run_step(
        run_id,
        json!({
            "kind": "tool_result",
            "tool": tool,
            "ok": ok,
            "elapsed_ms": elapsed_ms,
            "at": now_ms(),
        }),
    );
}

/// 当前在等的工具名（`tool_threshold_for` 取 learned 阈值用）。
pub fn note_current_tool(run_id: &str, tool: Option<&str>) {
    let mut map = probes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = map.get_mut(run_id) {
        entry.current_tool = tool.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    }
}

/// 等待用户 / 审批 / 上游：置位后判定转 `blocked`，**不再判卡死**。
pub fn set_waiting_on_user(run_id: &str, waiting: bool) {
    let mut map = probes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = map.get_mut(run_id) {
        entry.waiting_on_user = waiting;
    }
}

/// 该 run 当前在等的工具名（心跳 payload 的 `last_tool`）。
pub fn current_tool(run_id: &str) -> Option<String> {
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.get(run_id).and_then(|e| e.current_tool.clone())
}

/// 执行体结束（终态）→ 摘出活跃登记表。摘出后自检才把它当「gone」看。
pub fn unregister(run_id: &str) {
    let mut map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.remove(run_id);
    clear_detached(run_id);
}

/// 执行体是否挂在本进程活跃登记表上（E1 的进程内依据）。
pub fn is_live(run_id: &str) -> bool {
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.contains_key(run_id)
}

/// 当前登记在飞的 run id（有界）。
pub fn live_run_ids() -> Vec<String> {
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    let mut ids: Vec<String> = map.keys().cloned().collect();
    ids.sort();
    ids.truncate(SWEEP_LIMIT);
    ids
}

fn snapshot_of(run_id: &str) -> Option<ProbeSnapshot> {
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.get(run_id).map(|e| e.snapshot())
}

fn session_of(run_id: &str) -> String {
    let map = probes().lock().unwrap_or_else(|e| e.into_inner());
    map.get(run_id)
        .map(|e| e.spec.session_id.clone())
        .unwrap_or_default()
}

/// 采集一次证据四件套（E1–E4）。未登记的 run 返回 `None` = 无从判定。
pub fn observe(
    run_id: &str,
    at_ms: i64,
    ledger: Option<&HarnessLedger>,
) -> Option<LivenessEvidence> {
    let (spec, base) = {
        let mut map = probes().lock().unwrap_or_else(|e| e.into_inner());
        let entry = map.get_mut(run_id)?;
        let spec = entry.spec.clone();
        let base = ObserveBase {
            last_log_bytes: entry.last_log_bytes,
            last_file_mtime_ms: entry.last_file_mtime_ms,
            last_tool_rows: entry.last_tool_rows,
        };
        (spec, base)
    };
    let evidence = collect_evidence(&spec, at_ms, ledger, base);
    // 基线回写（另一线程可能已摘除该探针，那就没必要回写）
    if let Some(entry) = probes()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(run_id)
    {
        if let Some(log) = evidence.log {
            entry.last_log_bytes = log.bytes;
        }
        if let Some(files) = evidence.files {
            if files.max_mtime_ms > entry.last_file_mtime_ms {
                entry.last_file_mtime_ms = files.max_mtime_ms;
            }
        }
        if let Some(tool) = &evidence.tool {
            entry.last_tool_rows = tool.ledger_rows;
        }
    }
    Some(evidence)
}

/// 证据采集的对比基线（来自探针上一轮观测；新登记的探针是 `-1` 哨兵 =
/// 「第一次观测，差值按 0 记」，绝不把「首次看到的文件大小」谎报成「本轮推进了这么多」）。
#[derive(Debug, Clone, Copy)]
struct ObserveBase {
    last_log_bytes: i64,
    last_file_mtime_ms: i64,
    last_tool_rows: i64,
}

fn collect_evidence(
    spec: &RunSpec,
    at_ms: i64,
    ledger: Option<&HarnessLedger>,
    base: ObserveBase,
) -> LivenessEvidence {
    // E1 进程：外部 pid 走真判活，进程内任务走活跃登记表（本函数被调用即说明探针还在）
    let (proc, proc_detail) = match spec.pid {
        Some(pid) => (
            if crate::gateway::auth::process_alive(pid) {
                ProcEvidence::Alive
            } else {
                ProcEvidence::Gone
            },
            Some(format!("pid:{pid}")),
        ),
        None => (ProcEvidence::Alive, Some("registry:live".to_string())),
    };

    // E2 转录：字节数与 mtime 是否推进
    let log = spec.transcript_path.as_deref().and_then(|path| {
        let meta = std::fs::metadata(path).ok()?;
        let bytes = meta.len() as i64;
        let mtime_ms = mtime_ms_of(&meta);
        let delta = if base.last_log_bytes < 0 {
            0
        } else {
            bytes - base.last_log_bytes
        };
        Some(LogEvidence {
            mtime_ms,
            bytes,
            delta,
        })
    });

    // E3 产物：声明了期望才有意义；没声明留 `None`（= 缺失证据，不是「没问题」）
    let files = if spec.expected_artifacts.is_empty() {
        None
    } else {
        let mut present = 0i64;
        let mut changed = 0i64;
        let mut max_mtime = 0i64;
        for pattern in &spec.expected_artifacts {
            for path in expand_artifact_pattern(pattern) {
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                present += 1;
                let mtime = mtime_ms_of(&meta);
                if mtime > max_mtime {
                    max_mtime = mtime;
                }
                if mtime > base.last_file_mtime_ms {
                    changed += 1;
                }
            }
        }
        Some(FilesEvidence {
            changed,
            present,
            max_mtime_ms: max_mtime,
        })
    };

    // E4 工具回执：台账 items 的增量与最后一条状态
    let tool = ledger.and_then(|l| {
        let rows = l.count_run_items(Some(&spec.run_id), None).ok()?;
        let delta = if base.last_tool_rows < 0 {
            0
        } else {
            rows - base.last_tool_rows
        };
        let last_state = l.latest_run_item_state(&spec.run_id).ok().flatten();
        Some(ToolEvidence {
            ledger_rows: rows,
            delta,
            last_state,
        })
    });

    LivenessEvidence {
        proc,
        proc_detail,
        log,
        files,
        tool,
        observed_at_ms: at_ms,
    }
}

fn mtime_ms_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 产物声明的展开：精确路径直接用，含 `*` 的按目录 + 后缀做**单层**匹配。
///
/// 只支持这两种形态并如实说明边界：本仓没有通用 glob 运行时，与其静默漏文件，
/// 不如把能力面写小（目录读不到返回空集 → 记为「无变化」而不是「有产物」）。
fn expand_artifact_pattern(pattern: &str) -> Vec<PathBuf> {
    let raw = pattern.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    if !raw.contains('*') {
        return vec![PathBuf::from(raw)];
    }
    let (dir, suffix) = match raw.rsplit_once(['/', '\\']) {
        Some((head, tail)) => (
            PathBuf::from(head),
            tail.trim_start_matches('*').to_string(),
        ),
        None => (PathBuf::from("."), raw.trim_start_matches('*').to_string()),
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            !suffix.is_empty()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(&suffix))
        })
        .collect()
}

// ==================== 心跳/扫描的落库与冒泡 ====================

/// 一次活性观测的落点结果（单测与 RPC 直接读它，不再重复解析事件）。
#[derive(Debug, Clone)]
pub struct LivenessTick {
    pub run_id: String,
    pub state: RunState,
    pub report: StallReport,
    /// 本轮是否真的冒泡了事件（去抖：同一状态/同一码不重复发）
    pub published: bool,
    pub activity_id: Option<i64>,
    pub ledger_written: bool,
}

/// 观测 + 判定 + 落库 + 冒泡。心跳间隔调用它；`agent/subagent.rs` 与自检循环共用同一条路。
pub fn tick(
    run_id: &str,
    bus: Option<&Arc<EventBus>>,
    ledger: Option<&HarnessLedger>,
    thresholds: &StallThresholds,
    at_ms: i64,
) -> Option<LivenessTick> {
    let snap = snapshot_of(run_id)?;
    let evidence = observe(run_id, at_ms, ledger)?;
    let persisted = ledger.and_then(|l| l.get_run_liveness(run_id).ok().flatten());
    let noted = snap.last_activity_ms;
    let last_activity = if noted > 0 {
        Some(noted)
    } else {
        // 登记表没有时钟（hydrate 进来的历史行、还排在队列里的 run）→ 先退回台账事实，
        // 再退回**本进程登记时刻**：那是唯一能证明的活动下界。少了这一层，`classify`
        // 会把「刚登记 200ms 的 queued run」按「已静默整整一个阈值」处理，
        // 状态卡对一条还没起跑的 run 亮黄灯——正违反本模块第 2 条纪律。
        persisted
            .as_ref()
            .and_then(|r| r.last_activity_at)
            .or(Some(snap.registered_at_ms))
    };
    let last_heartbeat = persisted.as_ref().and_then(|r| r.last_heartbeat_at);
    let report = classify(
        snap.spec.kind,
        at_ms,
        last_activity,
        last_heartbeat,
        snap.waiting_on_user,
        snap.current_tool.as_deref(),
        evidence.clone(),
        thresholds,
    );

    let state = if report.waiting_on_user {
        RunState::Blocked
    } else {
        match report.level {
            StallLevel::Healthy => RunState::Running,
            StallLevel::Suspected | StallLevel::Confirmed => RunState::Stalled,
        }
    };

    // 去抖：同一 transition + 同一码不重复发帧（黄/红各冒泡一次，恢复再冒一次）。
    let changed = snap.last_transition != report.transition()
        || snap.last_code.map(str::to_string) != report.code.map(str::to_string);
    let was_unhealthy = snap.last_transition != "healthy";

    let mut activity_id = None;
    let mut ledger_written = false;
    if let Some(l) = ledger {
        ledger_written = l
            .set_run_liveness(&LivenessUpdate {
                run_id,
                state: Some(state.as_str()),
                heartbeat_at_ms: Some(at_ms),
                // 活动时钟只落「有产出」的那次观测值（心跳不刷它）
                activity_at_ms: last_activity,
                evidence_json: Some(&evidence.to_json().to_string()),
                stall_reason: if report.level == StallLevel::Healthy {
                    None
                } else {
                    Some(report.reason.as_str())
                },
                stall_code: report.code,
                clear_stall: report.level == StallLevel::Healthy,
                ..Default::default()
            })
            .unwrap_or(false);
        if changed && (report.level != StallLevel::Healthy || was_unhealthy) {
            activity_id = l
                .append_activity(&ActivityRecord {
                    run_id: run_id.to_string(),
                    session_id: snap.spec.session_id.clone(),
                    kind: match report.level {
                        StallLevel::Healthy => "recovered",
                        StallLevel::Suspected => "stall_suspected",
                        StallLevel::Confirmed => "stalled",
                    }
                    .to_string(),
                    state: state.as_str().to_string(),
                    actor: "supervisor".to_string(),
                    reason: Some(report.reason.clone()),
                    evidence_json: evidence.to_json().to_string(),
                    at_ms,
                })
                .ok();
        }
    }
    // 推进去抖基线（无台账时本进程内的重复冒泡同样要停）
    if let Some(entry) = probes()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(run_id)
    {
        entry.last_transition = report.transition();
        entry.last_code = report.code;
    }

    let transition = if report.level == StallLevel::Healthy && was_unhealthy {
        // 恢复帧单独给 RUN_RECOVERED 码，UI 才能把红/黄标撤下来
        publish_recovered(bus, &snap.spec, run_id, state, &report, &evidence, at_ms)
    } else {
        changed
            && publish_liveness(
                bus,
                &snap.spec.session_id,
                run_id,
                snap.spec.kind,
                state,
                report.transition(),
                &report,
                &evidence,
                at_ms,
            )
    };

    Some(LivenessTick {
        run_id: run_id.to_string(),
        state,
        report,
        published: transition,
        activity_id,
        ledger_written,
    })
}

fn publish_recovered(
    bus: Option<&Arc<EventBus>>,
    spec: &RunSpec,
    run_id: &str,
    state: RunState,
    report: &StallReport,
    evidence: &LivenessEvidence,
    at_ms: i64,
) -> bool {
    if spec.session_id.trim().is_empty() || bus.is_none() {
        return false;
    }
    let mut restored = report.clone();
    restored.code = Some(codes::RUN_RECOVERED);
    restored.reason = format!("recovered idle={}ms", report.idle_ms);
    publish_liveness(
        bus,
        &spec.session_id,
        run_id,
        spec.kind,
        state,
        "recovered",
        &restored,
        evidence,
        at_ms,
    )
}

/// 发一帧 `run_liveness`（§8.6 冒泡通路）。无会话键时不发，避免造出没人订阅的孤儿帧
/// （`audit_rpc_surface2` 的 [D] 类孤儿订阅红线同样适用于后端自造路由）。
#[allow(clippy::too_many_arguments)] // 一帧事件的全部频道字段，拆结构体反而让发布点更难核对
fn publish_liveness(
    bus: Option<&Arc<EventBus>>,
    session: &str,
    run_id: &str,
    kind: RunKind,
    state: RunState,
    transition: &str,
    report: &StallReport,
    evidence: &LivenessEvidence,
    at_ms: i64,
) -> bool {
    let session = session.trim();
    if session.is_empty() {
        return false;
    }
    let Some(bus) = bus else {
        return false;
    };
    bus.publish(Envelope::run_liveness(
        session,
        json!({
            "run_id": run_id,
            "kind": kind.as_str(),
            "state": state.as_str(),
            "badge": state.badge(),
            "transition": transition,
            "code": report.code,
            "reason": report.reason,
            "idle_ms": report.idle_ms,
            "heartbeat_idle_ms": report.heartbeat_idle_ms,
            "threshold_ms": report.threshold_ms,
            "factor": report.factor,
            "stale_pieces": report.stale_pieces,
            "silent_pieces": report.silent,
            "unknown_pieces": report.unknowns,
            "evidence": evidence.to_json(),
            "at_ms": at_ms,
        }),
    ));
    true
}

/// 处置动作冒泡（终止 / 改派 / 续跑 / 脱离托管 / 孤儿收口）。
#[allow(clippy::too_many_arguments)]
fn publish_disposition(
    bus: Option<&Arc<EventBus>>,
    session: &str,
    run_id: &str,
    state: RunState,
    transition: &'static str,
    code: &'static str,
    reason: &str,
    evidence: Value,
    at_ms: i64,
) {
    let Some(bus) = bus.filter(|_| !session.trim().is_empty()) else {
        return;
    };
    bus.publish(Envelope::run_liveness(
        session,
        json!({
            "run_id": run_id,
            "state": state.as_str(),
            "badge": state.badge(),
            "transition": transition,
            "code": code,
            "reason": reason,
            "evidence": evidence,
            "at_ms": at_ms,
        }),
    ));
}

// ==================== §8.4 处置 ====================

/// 重试裁决（§8.4 副作用红线）。
///
/// 判据不新造：整回合重发是否安全仍由 [`crate::agent::retry_guard::model_round_retry`]
/// 回答。本模块的增量是把「**无从证明**」也变成一种明确裁决 —— 台账打不开时
/// 不许当作「没有副作用」放行（那正是「伪完成」的镜像：伪可重试）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryGate {
    pub allowed: bool,
    /// 稳定码：`no_side_effects_yet` / `tool_calls_parsed` / `tool_results_executed` /
    /// `LEDGER_UNAVAILABLE`
    pub code: String,
    pub reason: String,
    /// 不允许整回合重发时，是否可改走断点续跑
    pub resume_only: bool,
}

pub fn retry_gate(ledger: Option<&HarnessLedger>, run_id: &str) -> RetryGate {
    // 「能不能改走续跑」读台账的 `resumable` 列（写断点时同步置位），
    // 不在这里打文件系统：状态卡是批量渲染的，每张卡一次磁盘探测就是扫描风暴。
    let resumable = ledger
        .and_then(|l| l.get_run_liveness(run_id).ok().flatten())
        .map(|r| r.resumable)
        .unwrap_or(false);
    let Some(l) = ledger else {
        return RetryGate {
            allowed: false,
            code: "LEDGER_UNAVAILABLE".to_string(),
            reason: format!("retry_blocked: ledger_unavailable run_id={run_id}"),
            resume_only: resumable,
        };
    };
    let parsed = l
        .count_run_items(Some(run_id), Some("tool_call"))
        .unwrap_or(0)
        .max(0) as usize;
    let executed = l
        .count_run_items(Some(run_id), Some("tool_result"))
        .unwrap_or(0)
        .max(0) as usize;
    let verdict = crate::agent::retry_guard::model_round_retry(parsed, executed);
    RetryGate {
        allowed: verdict.is_allowed(),
        code: verdict.reason().to_string(),
        reason: format!(
            "retry_{}: parsed={parsed} executed={executed} run_id={run_id}",
            if verdict.is_allowed() {
                "allowed"
            } else {
                "blocked"
            }
        ),
        resume_only: !verdict.is_allowed() && resumable,
    }
}

/// 终止回执（§8.4「先取终态位再 kill」+ 可核对的证据）。
#[derive(Debug, Clone)]
pub struct TerminateReceipt {
    pub run_id: String,
    /// 是否抢到终态位（`false` = 已收口过，本次不动它、也不重复 kill）
    pub claimed: bool,
    /// kill 动作的证据摘要（真取消 / 真 kill 的回执，不是「我打算终止」）
    pub kill_evidence: String,
    pub activity_id: Option<i64>,
    pub at_ms: i64,
}

/// 终止一条 run：先占终态位（单发布者），再执行调用方给的**真取消**闭包，最后记账冒泡。
///
/// `kill` 的错误不外抛 —— 收口优先，失败如实写进回执（`kill_failed: …`），
/// 让卡片显示「已标终态，但子进程没收回」而不是假装干净。
pub fn terminate_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    run_id: &str,
    actor: &str,
    kill: &mut dyn FnMut() -> Result<String, String>,
) -> TerminateReceipt {
    let at = now_ms();
    let session = session_of(run_id);
    let claimed = ledger
        .and_then(|l| l.claim_terminal_run(run_id, "cancelled").ok())
        .unwrap_or(false);
    if !claimed {
        // 台账不可用 / 行不存在 / 已收口：三种情况都不得谎称「已终止」。
        return TerminateReceipt {
            run_id: run_id.to_string(),
            claimed: false,
            kill_evidence: if ledger.is_none() {
                "ledger_unavailable".to_string()
            } else {
                "already_terminal_or_absent".to_string()
            },
            activity_id: None,
            at_ms: at,
        };
    }
    let kill_evidence = match kill() {
        Ok(detail) => detail,
        Err(e) => format!("kill_failed: {e}"),
    };
    unregister(run_id);
    let activity_id = ledger.and_then(|l| {
        l.append_activity(&ActivityRecord {
            run_id: run_id.to_string(),
            session_id: session.clone(),
            kind: "terminated".to_string(),
            state: RunState::Failed.as_str().to_string(),
            actor: actor.to_string(),
            reason: Some(kill_evidence.clone()),
            evidence_json: json!({ "kill": kill_evidence }).to_string(),
            at_ms: at,
        })
        .ok()
    });
    publish_disposition(
        bus,
        &session,
        run_id,
        RunState::Failed,
        "terminated",
        codes::RUN_TERMINATED,
        &format!("terminated_by={actor} kill={kill_evidence}"),
        json!({ "actor": actor, "kill": kill_evidence }),
        at,
    );
    TerminateReceipt {
        run_id: run_id.to_string(),
        claimed: true,
        kill_evidence,
        activity_id,
        at_ms: at,
    }
}

/// 改派回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReassignReceipt {
    pub old_run_id: String,
    pub new_run_id: String,
    /// 台账是否真的把旧行收成 superseded（`false` = 旧行不存在或早已终态）
    pub superseded: bool,
    pub activity_id: Option<i64>,
}

/// 改派：旧 run 记 `superseded_by_run` 并收口，新 run 继承同一份分发契约。
///
/// **换执行体由调用方完成**（席位的重新分配、worktree 的复用/释放属于编排层既有路径，
/// 这里不越权复制一套）：本函数只负责监督面的记账与冒泡。
pub fn reassign_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    old_run_id: &str,
    new_run_id: &str,
    actor: &str,
) -> ReassignReceipt {
    let at = now_ms();
    let session = session_of(old_run_id);
    let superseded = ledger
        .and_then(|l| l.supersede_run(old_run_id, new_run_id).ok())
        .unwrap_or(false);
    let activity_id = ledger.and_then(|l| {
        l.append_activity(&ActivityRecord {
            run_id: old_run_id.to_string(),
            session_id: session.clone(),
            kind: "reassigned".to_string(),
            state: RunState::Failed.as_str().to_string(),
            actor: actor.to_string(),
            reason: Some(format!("superseded_by={new_run_id}")),
            evidence_json: json!({ "superseded_by": new_run_id }).to_string(),
            at_ms: at,
        })
        .ok()
    });
    unregister(old_run_id);
    publish_disposition(
        bus,
        &session,
        old_run_id,
        RunState::Failed,
        "reassigned",
        codes::RUN_REASSIGNED,
        &format!("reassigned_by={actor} superseded_by={new_run_id}"),
        json!({ "supersededByRun": new_run_id, "actor": actor }),
        at,
    );
    ReassignReceipt {
        old_run_id: old_run_id.to_string(),
        new_run_id: new_run_id.to_string(),
        superseded,
        activity_id,
    }
}

/// 执行体收尾（正常跑完 / 失败 / 超时 / 被取消）。
///
/// 只写「活性轴」的终态并把探针摘掉；**达成与否仍由 `verdict` 表达**
/// （`ledger::record_run_finish` 把 `status=ok` 落成 `unverified`，绝不自评通过）。
/// 返回 `false` = 台账里没有这条 run（例如未接监管的旧调用点），调用方无需报错。
pub fn finish_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    run_id: &str,
    ok: bool,
    error_code: Option<&str>,
    summary: &str,
) -> bool {
    let at = now_ms();
    let session = session_of(run_id);
    let Some(l) = ledger else {
        unregister(run_id);
        return false;
    };
    let already_done = l
        .get_run_liveness(run_id)
        .ok()
        .flatten()
        .map(|r| r.ended_at_ms.is_some())
        .unwrap_or(true);
    if already_done {
        unregister(run_id);
        return false;
    }
    let status = if ok { "ok" } else { "failed" };
    // 真实用量回填：`usage_events` 里以本 run 归因的调用总量（桌面端复盘
    // 2026-12-11 发现成员行 tokens/model 恒 0——原先这里写死 0/""）。
    // 查不到（台账未初始化 / 无调用）时如实写 0/""，不编造。
    let (prompt_tokens, output_tokens, model) = match crate::usage::run_totals(run_id) {
        Some(t) => (t.prompt_tokens, t.completion_tokens, t.model),
        None => (0, 0, String::new()),
    };
    if l.record_run_finish(
        run_id,
        status,
        prompt_tokens,
        output_tokens,
        &model,
        error_code,
    )
    .is_err()
    {
        unregister(run_id);
        return false;
    }
    let state = if ok {
        RunState::Succeeded
    } else {
        RunState::Failed
    };
    let _ = l.append_activity(&ActivityRecord {
        run_id: run_id.to_string(),
        session_id: session.clone(),
        kind: if ok {
            "completed".into()
        } else {
            "failed".into()
        },
        state: state.as_str().to_string(),
        actor: "turn".to_string(),
        reason: Some(clamp_reason(summary)),
        evidence_json: json!({ "errorCode": error_code }).to_string(),
        at_ms: at,
    });
    unregister(run_id);
    publish_disposition(
        bus,
        &session,
        run_id,
        state,
        if ok { "completed" } else { "failed" },
        if ok {
            codes::RUN_COMPLETED
        } else {
            codes::RUN_FAILED
        },
        &clamp_reason(summary),
        json!({ "errorCode": error_code }),
        at,
    );
    true
}

/// 判红依据列只存 ASCII 结构化文本，长度夹住（台账里塞整段错误正文没意义）。
fn clamp_reason(raw: &str) -> String {
    let one_line: String = raw
        .chars()
        .filter(|c| *c != '\n' && *c != '\r')
        .take(240)
        .collect();
    if one_line.trim().is_empty() {
        "no_summary".to_string()
    } else {
        one_line.trim().to_string()
    }
}

/// 重试落账：旧 run 收口为 `retried` 并指向新 run（新执行体由调用方 spawn）。
pub fn retry_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    old_run_id: &str,
    new_run_id: &str,
    actor: &str,
) -> bool {
    let at = now_ms();
    let session = session_of(old_run_id);
    let Some(l) = ledger else { return false };
    let done = l.mark_run_retried(old_run_id, new_run_id).unwrap_or(false);
    let _ = l.append_activity(&ActivityRecord {
        run_id: old_run_id.to_string(),
        session_id: session.clone(),
        kind: "retried".to_string(),
        state: if done {
            RunState::Failed.as_str().to_string()
        } else {
            ledger_state(l, old_run_id)
        },
        actor: actor.to_string(),
        reason: Some(format!("retried_as={new_run_id}")),
        evidence_json: json!({ "retriedAs": new_run_id }).to_string(),
        at_ms: at,
    });
    unregister(old_run_id);
    if done {
        publish_disposition(
            bus,
            &session,
            old_run_id,
            RunState::Failed,
            "retried",
            codes::RUN_RETRIED,
            &format!("retried_by={actor} as={new_run_id}"),
            json!({ "retriedAs": new_run_id }),
            at,
        );
    }
    done
}

/// 脱离托管回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetachReceipt {
    pub run_id: String,
    /// 台账是否真的落了 `detached_at`（`false` = 行不存在/已终态）
    pub recorded: bool,
    pub at_ms: i64,
}

/// 脱离托管（§8.5-1）：`lease_owner='daemon'` + `detached_at`，此后父回合取消不得波及。
///
/// 真正的「不受父 abort 影响」由 `agent/subagent.rs` 的竞速分支执行（它查 [`is_detached`]）；
/// 这里负责监督面的记账与冒泡，两者都必须发生才算 detach 成功。
pub fn detach_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    run_id: &str,
    actor: &str,
) -> DetachReceipt {
    let at = now_ms();
    let session = session_of(run_id);
    let recorded = ledger
        .and_then(|l| {
            l.set_run_liveness(&LivenessUpdate {
                run_id,
                detached_at_ms: Some(at),
                lease_owner: Some("daemon"),
                ..Default::default()
            })
            .ok()
        })
        .unwrap_or(false);
    detached_set()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(run_id.to_string());
    if let Some(l) = ledger {
        let _ = l.append_activity(&ActivityRecord {
            run_id: run_id.to_string(),
            session_id: session.clone(),
            kind: "detached".to_string(),
            state: ledger_state(l, run_id),
            actor: actor.to_string(),
            reason: Some("lease_moved_to_daemon".to_string()),
            evidence_json: json!({ "detachedAt": at }).to_string(),
            at_ms: at,
        });
    }
    publish_disposition(
        bus,
        &session,
        run_id,
        RunState::Running,
        "detached",
        codes::RUN_DETACHED,
        &format!("detached_by={actor} lease_owner=daemon"),
        json!({ "detachedAt": at }),
        at,
    );
    DetachReceipt {
        run_id: run_id.to_string(),
        recorded,
        at_ms: at,
    }
}

fn detached_set() -> &'static Mutex<HashSet<String>> {
    static D: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    D.get_or_init(|| Mutex::new(HashSet::new()))
}

/// 该 run 是否已脱离父回合托管（执行体竞速分支每轮查询）。
pub fn is_detached(run_id: &str) -> bool {
    let set = detached_set().lock().unwrap_or_else(|e| e.into_inner());
    set.contains(run_id)
}

/// 清掉脱离标记（终态收口时调用，避免集合无界增长）。
pub fn clear_detached(run_id: &str) {
    let mut set = detached_set().lock().unwrap_or_else(|e| e.into_inner());
    set.remove(run_id);
}

fn ledger_state(l: &HarnessLedger, run_id: &str) -> String {
    l.get_run_liveness(run_id)
        .ok()
        .flatten()
        .map(|r| r.state)
        .unwrap_or_default()
}

// ==================== §8.5-2 断点续跑载荷 ====================

/// 断点存储：**复用** [`crate::agent::task_checkpoint::CheckpointStore`]（同一套原子写
/// 与状态语义），只是把根目录解析集中到这里，并沿用 `ledger::default_path` 的测试纪律：
/// `cfg(test)` 下重定向到进程级临时目录，单测绝不往用户的 `checkpoints/` 里写东西。
fn checkpoint_store() -> std::io::Result<crate::agent::task_checkpoint::CheckpointStore> {
    #[cfg(test)]
    let root =
        { std::env::temp_dir().join(format!("marguerite-run-checkpoints-{}", std::process::id())) };
    #[cfg(not(test))]
    let root = crate::persistence::config::Config::data_dir().join("checkpoints");
    crate::agent::task_checkpoint::CheckpointStore::open(root)
}

/// 为 run 存一份**可重放**的断点，并把台账的 `resumable` 置位（两件事必须同时成立，
/// 否则会出现「卡片给按钮、续跑时才发现没有载荷」或「有载荷却看不见按钮」）。
pub fn save_run_checkpoint(
    run_id: &str,
    session_id: &str,
    task: &str,
    completed_steps: Vec<Value>,
    total_steps: u64,
    ledger: Option<&HarnessLedger>,
) -> std::io::Result<()> {
    let store = checkpoint_store()?;
    let mut cp = crate::agent::task_checkpoint::TaskCheckpoint::new(
        run_id,
        if session_id.trim().is_empty() {
            "unknown"
        } else {
            session_id
        },
        task,
    );
    cp.completed_steps = completed_steps;
    cp.total_steps = total_steps;
    store.record(cp)?;
    if let Some(l) = ledger {
        let _ = l.set_run_liveness(&LivenessUpdate {
            run_id,
            resumable: Some(true),
            ..Default::default()
        });
    }
    Ok(())
}

/// 追加一次已完成的步骤（工具回执到账即是一个可跳过的步骤）。
pub fn append_run_step(run_id: &str, step: Value) {
    if let Ok(store) = checkpoint_store() {
        store.append_step(run_id, step);
    }
}

fn checkpoint_of(run_id: &str) -> Option<crate::agent::task_checkpoint::TaskCheckpoint> {
    checkpoint_store().ok().and_then(|store| store.get(run_id))
}

/// 读取某 run 的断点载荷（续跑上下文、审计与 RPC 用）。
pub fn run_checkpoint(run_id: &str) -> Option<crate::agent::task_checkpoint::TaskCheckpoint> {
    checkpoint_of(run_id)
}

/// 续跑计划。
///
/// **只有拿到原始输入全文**才叫可续跑；否则如实报不支持（不允许「以为能续、
/// 续了个空的」这种中间态 —— §8.5-2 的红线）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumePlan {
    Resumable {
        run_id: String,
        task: String,
        completed_steps: usize,
        total_steps: u64,
    },
    Unsupported {
        run_id: String,
        reason: String,
    },
}

pub fn plan_resume(ledger: Option<&HarnessLedger>, run_id: &str) -> ResumePlan {
    let resumable = ledger
        .and_then(|l| l.get_run_liveness(run_id).ok().flatten())
        .map(|r| r.resumable)
        .unwrap_or(false);
    match checkpoint_of(run_id) {
        Some(cp) if cp.title.trim().is_empty() => ResumePlan::Unsupported {
            run_id: run_id.to_string(),
            reason: "TASK_REPLAY_UNSUPPORTED: 断点缺原始输入".to_string(),
        },
        Some(cp) if !resumable => ResumePlan::Unsupported {
            run_id: run_id.to_string(),
            reason: format!(
                "TASK_REPLAY_UNSUPPORTED: 台账未标记 resumable（断点已有 {}/{} 步，重跑会整段作废）",
                cp.completed_steps.len(),
                cp.total_steps
            ),
        },
        Some(cp) => ResumePlan::Resumable {
            run_id: run_id.to_string(),
            task: cp.title.clone(),
            completed_steps: cp.completed_steps.len(),
            total_steps: cp.total_steps,
        },
        None => ResumePlan::Unsupported {
            run_id: run_id.to_string(),
            reason: "TASK_REPLAY_UNSUPPORTED: 无断点载荷（原始输入未落盘）".to_string(),
        },
    }
}

/// 续跑记账回执（真正的重新派发由调用方执行）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeReceipt {
    pub old_run_id: String,
    pub completed_steps: usize,
    pub activity_id: Option<i64>,
}

/// 续跑落账：把「从第几步继续」写进活动流水并冒泡；调用方随后 spawn 新 run。
pub fn resume_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    run_id: &str,
    actor: &str,
    plan: &ResumePlan,
) -> Option<ResumeReceipt> {
    let ResumePlan::Resumable {
        completed_steps, ..
    } = plan
    else {
        return None;
    };
    let at = now_ms();
    let session = session_of(run_id);
    let activity_id = ledger.and_then(|l| {
        l.append_activity(&ActivityRecord {
            run_id: run_id.to_string(),
            session_id: session.clone(),
            kind: "resumed".to_string(),
            state: ledger_state(l, run_id),
            actor: actor.to_string(),
            reason: Some(format!("resume_from_checkpoint steps={completed_steps}")),
            evidence_json: json!({ "completedSteps": completed_steps }).to_string(),
            at_ms: at,
        })
        .ok()
    });
    publish_disposition(
        bus,
        &session,
        run_id,
        RunState::Running,
        "resumed",
        codes::RUN_RESUMED,
        &format!("resumed_by={actor} steps={completed_steps}"),
        json!({ "completedSteps": completed_steps }),
        at,
    );
    Some(ResumeReceipt {
        old_run_id: run_id.to_string(),
        completed_steps: *completed_steps,
        activity_id,
    })
}

/// 回收（§8.4 reap）：清投影 + 摘探针 + 记账。**不删台账行**（append-only 纪律），
/// 孤儿进程/worktree 的回收由调用方的既有清理路径负责。
pub fn reap_run(
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    run_id: &str,
    actor: &str,
) {
    let at = now_ms();
    let session = session_of(run_id);
    unregister(run_id);
    crate::gateway::run_registry::forget_run_projection(run_id);
    if let Some(l) = ledger {
        let _ = l.append_activity(&ActivityRecord {
            run_id: run_id.to_string(),
            session_id: session.clone(),
            kind: "reaped".to_string(),
            state: ledger_state(l, run_id),
            actor: actor.to_string(),
            reason: Some("projection_and_probe_cleared".to_string()),
            evidence_json: json!({ "atMs": at }).to_string(),
            at_ms: at,
        });
    }
    publish_disposition(
        bus,
        &session,
        run_id,
        RunState::Failed,
        "reaped",
        codes::RUN_REAPED,
        &format!("reaped_by={actor}"),
        json!({ "actor": actor }),
        at,
    );
}

// ==================== §8.7 主智能体定期自检 ====================

/// 一轮扫描的结论（可查询：[`supervisor_last_report`]）。
#[derive(Debug, Clone, Default)]
pub struct SweepReport {
    pub scanned: usize,
    pub healthy: usize,
    pub suspected: usize,
    pub confirmed: usize,
    pub recovered: usize,
    pub orphaned: usize,
    pub skipped_other_supervisor: usize,
    pub ledger_available: bool,
    pub ledger_error: Option<String>,
}

/// 扫描所有非终态 run 的活性：标红 + 冒泡 + 收口孤儿。
///
/// 只处理本模块负责的三类（子代理 / 后台 / 计划步）；主回合由 `gateway/chat.rs`
/// 的看门狗收口，这里**不重复造**第二套监督，计入 `skipped_other_supervisor`。
pub fn sweep_once(
    at_ms: i64,
    bus: Option<&Arc<EventBus>>,
    ledger: Option<&HarnessLedger>,
    thresholds: &StallThresholds,
) -> SweepReport {
    let mut report = SweepReport {
        ledger_available: ledger.is_some(),
        ..SweepReport::default()
    };
    let Some(l) = ledger else {
        report.ledger_error =
            Some("harness 台账不可用（MARGUERITE_HARNESS_LEDGER=0 或打开失败）".to_string());
        return report;
    };
    let rows = match l.list_runs_by_states(&UNFINISHED_RUN_STATES, None, SWEEP_LIMIT) {
        Ok(rows) => rows,
        Err(e) => {
            report.ledger_error = Some(e.to_string());
            return report;
        }
    };
    for row in rows {
        report.scanned += 1;
        let kind = RunKind::parse(&row.run_kind);
        if kind.is_none() || matches!(kind, Some(RunKind::ChatTurn)) {
            // 主回合与旧库的空 run_kind 都不归本模块判定
            report.skipped_other_supervisor += 1;
            continue;
        }
        if !is_live(&row.run_id) {
            if at_ms - row.started_at_ms < GONE_GRACE_MS {
                // 刚登记、探针还没建：不给假红
                report.healthy += 1;
                continue;
            }
            if l.mark_run_orphaned(&row.run_id, "sweep: no live executor in this process")
                .unwrap_or(false)
            {
                report.orphaned += 1;
                let _ = l.append_activity(&ActivityRecord {
                    run_id: row.run_id.clone(),
                    session_id: row.session_id.clone(),
                    kind: "restart_sweep".to_string(),
                    state: RunState::Failed.as_str().to_string(),
                    actor: "supervisor".to_string(),
                    reason: Some("no_live_executor".to_string()),
                    evidence_json: json!({
                        "state_before": row.state,
                        "last_activity_at": row.last_activity_at,
                        "resumable": row.resumable,
                    })
                    .to_string(),
                    at_ms,
                });
                publish_disposition(
                    bus,
                    &row.session_id,
                    &row.run_id,
                    RunState::Failed,
                    "orphaned",
                    codes::RUN_ORPHANED,
                    "no_live_executor_in_process",
                    json!({ "resumable": row.resumable }),
                    at_ms,
                );
            }
            continue;
        }
        match tick(&row.run_id, bus, Some(l), thresholds, at_ms) {
            Some(t) => match t.report.level {
                StallLevel::Healthy => {
                    if row.state == RunState::Stalled.as_str() {
                        report.recovered += 1;
                    }
                    report.healthy += 1;
                }
                StallLevel::Suspected => report.suspected += 1,
                StallLevel::Confirmed => report.confirmed += 1,
            },
            None => report.skipped_other_supervisor += 1,
        }
    }
    report
}

/// 重启恢复（§8.5-3）：台账里的非终态 run 收口成孤儿，并 hydrate 进运行投影。
///
/// 六态表里没有 `interrupted`，按 §8.1b「终态子因走 error_code」的映射纪律落成
/// `failed + error_code='orphaned'`；「能不能续跑」如实留在 `resumable` 上，
/// 由 UI 决定是否给「断点续跑」按钮。
#[derive(Debug, Clone, Default)]
pub struct HydrateReport {
    pub scanned: usize,
    pub orphaned: usize,
    pub resumed_live: usize,
    pub resume_candidates: Vec<String>,
    pub cards: Vec<Value>,
    pub ledger_available: bool,
    pub ledger_error: Option<String>,
}

pub fn hydrate_after_restart(
    at_ms: i64,
    bus: Option<&Arc<EventBus>>,
    ledger: Option<&HarnessLedger>,
) -> HydrateReport {
    let mut out = HydrateReport {
        ledger_available: ledger.is_some(),
        ..HydrateReport::default()
    };
    let Some(l) = ledger else {
        out.ledger_error = Some("harness 台账不可用，恢复状态必须显示为未知".to_string());
        return out;
    };
    let thresholds = StallThresholds::from_env();
    let rows = match l.list_runs_by_states(&UNFINISHED_RUN_STATES, None, SWEEP_LIMIT) {
        Ok(rows) => rows,
        Err(e) => {
            out.ledger_error = Some(e.to_string());
            return out;
        }
    };
    for row in rows {
        out.scanned += 1;
        if is_live(&row.run_id) {
            // 本进程真的还在跑（例如热重载）：hydrate 不得把活着的 run 打死
            out.resumed_live += 1;
            out.cards.push(run_card(&row, at_ms, &thresholds, Some(l)));
            continue;
        }
        let has_checkpoint = checkpoint_of(&row.run_id).is_some();
        if l.mark_run_orphaned(&row.run_id, "restart: engine has no executor for this run")
            .unwrap_or(false)
        {
            out.orphaned += 1;
            if has_checkpoint {
                let _ = l.set_run_liveness(&LivenessUpdate {
                    run_id: &row.run_id,
                    resumable: Some(true),
                    ..Default::default()
                });
                out.resume_candidates.push(row.run_id.clone());
            }
            let _ = l.append_activity(&ActivityRecord {
                run_id: row.run_id.clone(),
                session_id: row.session_id.clone(),
                kind: "restart_sweep".to_string(),
                state: RunState::Failed.as_str().to_string(),
                actor: "daemon".to_string(),
                reason: Some("engine_restart".to_string()),
                evidence_json: json!({
                    "state_before": row.state,
                    "last_activity_at": row.last_activity_at,
                    "resumable": has_checkpoint,
                })
                .to_string(),
                at_ms,
            });
            publish_disposition(
                bus,
                &row.session_id,
                &row.run_id,
                RunState::Failed,
                "orphaned",
                codes::RUN_ORPHANED,
                "engine_restart",
                json!({ "resumable": has_checkpoint }),
                at_ms,
            );
        }
        let refreshed = l
            .get_run_liveness(&row.run_id)
            .ok()
            .flatten()
            .unwrap_or_else(|| row.clone());
        let mut card = run_card(&refreshed, at_ms, &thresholds, Some(l));
        // 重启后的卡片自带「非实时」徽标（§8.5-3）
        card["fromLedger"] = json!(true);
        card["live"] = json!(false);
        crate::gateway::run_registry::hydrate_run(&card);
        out.cards.push(card);
    }
    out
}

/// §8.7 自检循环：独立 OS 线程（沿用 `chat.rs` 看门狗的约束 —— tokio 运行时被同步
/// 阻塞或饿死时，监管必须仍能醒来收口；它兜的正是「运行时里没有任何东西在推进」）。
///
/// 懒安装：网关启动点不在本轨的文件集内，故与 `run_registry::ensure_installed` 同一范式，
/// 由第一次读取活性投影时装上。`MARGUERITE_RUN_SUPERVISOR=0` 关闭，
/// `MARGUERITE_RUN_SUPERVISOR_SECS` 调间隔（下限 5s，见 [`MIN_SUPERVISOR_SECS`]）。
pub fn ensure_supervisor_started() -> bool {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if std::env::var("MARGUERITE_RUN_SUPERVISOR").ok().as_deref() == Some("0") {
        return false;
    }
    if STARTED.swap(true, Ordering::SeqCst) {
        return true;
    }
    let interval = supervisor_interval();
    let spawned = std::thread::Builder::new()
        .name("run-liveness-supervisor".to_string())
        .spawn(move || {
            let bus = crate::events::global_bus();
            // 首跑负责重启恢复报告（§8.5-3 + §8.7「网关启动后首跑一次」）
            let first = hydrate_after_restart(now_ms(), bus.as_ref(), ledger::global());
            set_last_report(json!({
                "kind": "hydrate",
                "atMs": now_ms(),
                "scanned": first.scanned,
                "orphaned": first.orphaned,
                "stillLive": first.resumed_live,
                "resumeCandidates": first.resume_candidates,
                "ledgerAvailable": first.ledger_available,
                "ledgerError": first.ledger_error,
            }));
            loop {
                if STOPPED.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(interval);
                if STOPPED.load(Ordering::SeqCst) {
                    return;
                }
                let report = sweep_once(
                    now_ms(),
                    bus.as_ref(),
                    ledger::global(),
                    &StallThresholds::from_env(),
                );
                set_last_report(json!({
                    "kind": "sweep",
                    "atMs": now_ms(),
                    "intervalSecs": interval.as_secs(),
                    "scanned": report.scanned,
                    "healthy": report.healthy,
                    "suspected": report.suspected,
                    "confirmed": report.confirmed,
                    "recovered": report.recovered,
                    "orphaned": report.orphaned,
                    "skippedOtherSupervisor": report.skipped_other_supervisor,
                    "ledgerAvailable": report.ledger_available,
                    "ledgerError": report.ledger_error,
                }));
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(err = %e, "活性自检线程启动失败：本轮降级为无兜底");
        STARTED.store(false, Ordering::SeqCst);
        return false;
    }
    true
}

fn supervisor_interval() -> Duration {
    env_secs("MARGUERITE_RUN_SUPERVISOR_SECS")
        .unwrap_or_else(|| Duration::from_secs(DEFAULT_SUPERVISOR_SECS))
        .max(Duration::from_secs(MIN_SUPERVISOR_SECS))
}

/// 自检线程的停止位（进程收尾/测试用）。
static STOPPED: AtomicBool = AtomicBool::new(false);

/// 停掉自检线程（幂等）。
pub fn stop_supervisor() {
    STOPPED.store(true, Ordering::SeqCst);
}

/// 自检线程是否已经跑过至少一轮（没跑过 = 没有证据，不得报「自检正常」）。
pub fn supervisor_running() -> bool {
    !STOPPED.load(Ordering::SeqCst) && supervisor_last_report().is_some()
}

fn set_last_report(value: Value) {
    *report_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
}

/// 最近一次自检/扫描结论（`runs.selfcheck.report` 的组成块）。
pub fn supervisor_last_report() -> Option<Value> {
    report_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn report_slot() -> &'static Mutex<Option<Value>> {
    static R: OnceLock<Mutex<Option<Value>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

/// §8.7 自检报告：只报本模块**真能证明**的项，其余显式说明归谁，不编数字。
pub fn selfcheck_report(at_ms: i64) -> Value {
    let global = ledger::global();
    let liveness = match global {
        Some(l) => match l.list_runs_by_states(&UNFINISHED_RUN_STATES, None, SWEEP_LIMIT) {
            Ok(rows) => {
                let mut stalled = 0usize;
                let mut blocked = 0usize;
                let mut running = 0usize;
                let mut queued = 0usize;
                let mut stalled_runs = Vec::new();
                let thresholds = StallThresholds::from_env();
                for row in rows {
                    match row.state.as_str() {
                        "stalled" => {
                            stalled += 1;
                            stalled_runs.push(json!({
                                "runId": row.run_id,
                                "code": row.stall_code,
                                "reason": row.stall_reason,
                                "evidence": LivenessEvidence::from_json(
                                    &row.evidence,
                                    row.last_activity_at.unwrap_or(0),
                                )
                                .to_json(),
                            }));
                        }
                        "blocked" => blocked += 1,
                        "running" => running += 1,
                        _ => queued += 1,
                    }
                }
                json!({
                    "available": true,
                    "unfinished": stalled + blocked + running + queued,
                    "running": running,
                    "queued": queued,
                    "stalled": stalled,
                    "blocked": blocked,
                    "stalledRuns": stalled_runs,
                    "thresholdsMs": {
                        "modelStream": thresholds.model_stream.as_millis(),
                        "tool": thresholds.tool.as_millis(),
                        "subagent": thresholds.subagent.as_millis(),
                        "shell": thresholds.shell.as_millis(),
                        "confirmedFactor": thresholds.confirmed_factor,
                        "stalePiecesRequired": thresholds.stale_pieces_required,
                    },
                    "liveRuns": live_run_ids(),
                })
            }
            Err(e) => json!({ "available": false, "error": e.to_string() }),
        },
        None => json!({ "available": false, "error": "ledger_unavailable" }),
    };
    // 台账一致性（§8.7-③）：回执台账为空意味着 E4 证据永远缺失 —— 必须说出来而不是当作健康。
    let item_rows = global
        .and_then(|l| l.count_run_items(None, None).ok())
        .unwrap_or(0);
    json!({
        "atMs": at_ms,
        "supervisor": {
            "intervalSecs": supervisor_interval().as_secs(),
            "lastReport": supervisor_last_report(),
        },
        "liveness": liveness,
        "toolLedger": {
            "harnessItemRowsTotal": item_rows,
            "e4Available": item_rows > 0,
            "note": if item_rows > 0 {
                "e4_available"
            } else {
                "e4_missing_ledger_empty"
            },
        },
        "scope": {
            "covered": ["subagent", "background", "plan_step"],
            "notCovered": {
                "chatTurn": "由 gateway/chat.rs 的 TURN_STALLED 看门狗收口（不重复造第二套监督）",
                "capabilityInventory": "由 agent/capability.rs 的 agent.selfcheck 负责",
                "memoryLifecycle": "T1 轨负责",
                "cacheIdentity": "T2 轨负责"
            }
        }
    })
}

// ==================== 状态卡（§8.1c，供 #28 消费）====================

/// 把台账活性行渲染成 UI 状态卡。
///
/// 字段全部来自 §8.1a 的列 + 本模块的判定，**UI 不得自行推断**；
/// `actions` 由后端算好（含重试红线裁决），前端不猜能不能点。
pub fn run_card(
    row: &LivenessRow,
    at_ms: i64,
    thresholds: &StallThresholds,
    ledger: Option<&HarnessLedger>,
) -> Value {
    let state = RunState::parse(&row.state).unwrap_or(RunState::Queued);
    let kind = RunKind::parse(&row.run_kind);
    let ended = row.ended_at_ms.unwrap_or(at_ms);
    let elapsed = (ended - row.started_at_ms).max(0);
    let evidence = LivenessEvidence::from_json(&row.evidence, row.last_activity_at.unwrap_or(0));
    let silence_seconds = row.last_activity_at.map(|ts| ((at_ms - ts).max(0)) / 1000);
    let heartbeat_age = row.last_heartbeat_at.map(|ts| ((at_ms - ts).max(0)) / 1000);
    let no_evidence = evidence.all_unknown() && !state.is_terminal();
    let gate = if state.is_terminal() {
        None
    } else {
        Some(retry_gate(ledger, &row.run_id))
    };
    let resume_available = !state.is_terminal() && row.resumable;
    let mut actions: Vec<&'static str> = Vec::new();
    if !state.is_terminal() {
        actions.push("terminate");
        if gate.as_ref().is_some_and(|g| g.allowed) {
            actions.push("retry");
        }
        if resume_available {
            actions.push("resume");
        }
        actions.push("reassign");
        if row.detached_at.is_none() {
            actions.push("detach");
        }
    }
    actions.push("viewTranscript");
    json!({
        "runId": row.run_id,
        "sessionId": row.session_id,
        "kind": if row.run_kind.is_empty() { Value::Null } else { json!(row.run_kind) },
        "parentRunId": row.parent_run_id,
        "target": row.target,
        "state": row.state,
        "badge": state.badge(),
        "isTerminal": state.is_terminal(),
        "verdict": row.verdict,
        "errorCode": row.error_code,
        "startedAtMs": row.started_at_ms,
        "endedAtMs": row.ended_at_ms,
        "elapsedMs": elapsed,
        "step": row.step,
        "stepsTotal": row.steps_total,
        // 分母不真实时不打百分比（沿用 run_registry / UI 的不谎报纪律）
        "percent": match (row.step, row.steps_total) {
            (Some(s), Some(t)) if t > 0 => json!(((s as f64 / t as f64) * 100.0).clamp(0.0, 100.0)),
            _ => Value::Null,
        },
        "lastHeartbeatAtMs": row.last_heartbeat_at,
        "heartbeatAgeSeconds": heartbeat_age,
        "lastActivityAtMs": row.last_activity_at,
        "silenceSeconds": silence_seconds,
        "stallCode": row.stall_code,
        "stallReason": row.stall_reason,
        "thresholdMs": kind.map(|k| thresholds.for_kind(k).as_millis() as u64),
        "evidence": evidence.to_json(),
        "evidenceSummary": evidence.moving_pieces(),
        "noEvidence": no_evidence,
        "detachedAtMs": row.detached_at,
        "leaseOwner": row.lease_owner,
        "resumable": row.resumable,
        "resumeAvailable": resume_available,
        "supersededByRun": row.superseded_by_run,
        "contractHash": row.contract_hash,
        "retryGate": gate.map(|g| json!({
            "allowed": g.allowed,
            "code": g.code,
            "reason": g.reason,
            "resumeOnly": g.resume_only,
        })),
        "fromLedger": false,
        "live": is_live(&row.run_id),
        "actions": actions,
    })
}

/// 状态卡列表（`runs.liveness.list` 的数据源）。
///
/// 台账不可用时返回 `Err`：调用方必须显示「未知」，不得显示空列表冒充「没有在跑的活」。
pub fn list_cards(
    session: Option<&str>,
    states: &[&str],
    limit: usize,
    ledger: Option<&HarnessLedger>,
) -> Result<Vec<Value>, String> {
    let Some(l) = ledger else {
        return Err("ledger_unavailable: 状态卡必须显示未知".to_string());
    };
    let states: Vec<&str> = if states.is_empty() {
        UNFINISHED_RUN_STATES.to_vec()
    } else {
        for s in states {
            if !is_valid_run_state(s) {
                return Err(format!("invalid_state: {s}"));
            }
        }
        states.to_vec()
    };
    let rows = l
        .list_runs_by_states(&states, session, limit.clamp(1, CARD_LIMIT))
        .map_err(|e| e.to_string())?;
    let thresholds = StallThresholds::from_env();
    let at = now_ms();
    Ok(rows
        .iter()
        .map(|r| run_card(r, at, &thresholds, Some(l)))
        .collect())
}

/// 单卡（`runs.liveness.get` 的数据源）。
pub fn get_card(run_id: &str, ledger: Option<&HarnessLedger>) -> Option<Value> {
    let row = ledger?.get_run_liveness(run_id).ok()??;
    Some(run_card(
        &row,
        now_ms(),
        &StallThresholds::from_env(),
        ledger,
    ))
}

/// 心跳间隔（`agent/subagent.rs` 的循环用它；env 名见 §8.3）。
pub fn heartbeat_interval() -> Duration {
    env_secs("MARGUERITE_RUN_HEARTBEAT_SECS")
        .unwrap_or_else(|| Duration::from_secs(DEFAULT_HEARTBEAT_SECS))
        .max(Duration::from_secs(1))
}

/// 产物声明是否至少有一条能落到真实文件系统路径（E3 的可用性前置）。
pub fn has_artifact_declaration(patterns: &[String]) -> bool {
    patterns.iter().any(|p| !p.trim().is_empty())
}

/// 供 E3 复用的路径存在性判定（薄封装，方便单测与调用点统一口径）。
pub fn path_exists(path: &Path) -> bool {
    path.exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_ledger() -> (PathBuf, HarnessLedger) {
        let dir = std::env::temp_dir().join(format!("marguerite_liveness_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let l = HarnessLedger::open(dir.join("harness.db")).unwrap();
        (dir, l)
    }

    fn thresholds(model_secs: u64, factor: f64, stale: usize) -> StallThresholds {
        StallThresholds {
            model_stream: Duration::from_secs(model_secs),
            tool: Duration::from_secs(model_secs),
            subagent: Duration::from_secs(model_secs),
            shell: Duration::from_secs(model_secs),
            confirmed_factor: factor,
            stale_pieces_required: stale,
        }
    }

    /// 四件全缺 → 红（无证据），且不得当作健康。
    #[test]
    fn all_unknown_evidence_is_red_not_running() {
        let at = 1_000_000;
        let evidence = LivenessEvidence::unknown(at);
        assert!(evidence.all_unknown());
        let report = classify(
            RunKind::Subagent,
            at,
            Some(at - 10),
            Some(at - 10),
            false,
            None,
            evidence,
            &thresholds(60, 2.0, 3),
        );
        assert_eq!(report.level, StallLevel::Confirmed);
        assert_eq!(report.code, Some(codes::RUN_NO_EVIDENCE));
        assert!(report.reason.contains("no_evidence"));
    }

    /// 阈值表：未到阈值健康；到阈值黄；到阈值×2 且心跳也静默 + ≥3 件无进展才红。
    #[test]
    fn stall_ladder_follows_threshold_table() {
        let at = 1_000_000_000i64;
        let th = thresholds(100, 2.0, 3);
        let evidence = LivenessEvidence {
            proc: ProcEvidence::Alive,
            proc_detail: Some("registry:live".into()),
            log: Some(LogEvidence {
                mtime_ms: at - 300_000,
                bytes: 10,
                delta: 0,
            }),
            files: Some(FilesEvidence {
                changed: 0,
                present: 0,
                max_mtime_ms: 0,
            }),
            tool: Some(ToolEvidence {
                ledger_rows: 0,
                delta: 0,
                last_state: None,
            }),
            observed_at_ms: at,
        };
        // 静默 50s < 阈值 100s → 健康
        let healthy = classify(
            RunKind::Subagent,
            at,
            Some(at - 50_000),
            Some(at - 50_000),
            false,
            None,
            evidence.clone(),
            &th,
        );
        assert_eq!(healthy.level, StallLevel::Healthy);
        assert_eq!(healthy.code, None);
        assert!(healthy.reason.is_empty());

        // 静默 150s ≥ 阈值、未达 2× → 黄
        let suspected = classify(
            RunKind::Subagent,
            at,
            Some(at - 150_000),
            Some(at - 20_000),
            false,
            None,
            evidence.clone(),
            &th,
        );
        assert_eq!(suspected.level, StallLevel::Suspected);
        assert_eq!(suspected.code, Some(codes::RUN_STALL_SUSPECTED));

        // 静默 250s ≥ 2×，但心跳还在跳（20s < 阈值）→ 仍黄（循环活着 ≠ 卡死）
        let heartbeat_alive = classify(
            RunKind::Subagent,
            at,
            Some(at - 250_000),
            Some(at - 20_000),
            false,
            None,
            evidence.clone(),
            &th,
        );
        assert_eq!(heartbeat_alive.level, StallLevel::Suspected);

        // 静默 250s + 心跳也静默 250s + 三件无进展 → 红
        let confirmed = classify(
            RunKind::Subagent,
            at,
            Some(at - 250_000),
            Some(at - 250_000),
            false,
            None,
            evidence.clone(),
            &th,
        );
        assert_eq!(confirmed.level, StallLevel::Confirmed);
        assert_eq!(confirmed.code, Some(codes::RUN_STALLED));
        assert_eq!(confirmed.stale_pieces, 3);
        assert!(confirmed.reason.contains("activity_idle=250000ms"));
        assert!(confirmed.reason.contains("silent=log|files|tool"));
        // 依据可查询：证据随结论一起回
        assert_eq!(confirmed.evidence.proc, ProcEvidence::Alive);
        assert_eq!(confirmed.threshold_ms, 100_000);
        assert_eq!(confirmed.factor, 2.5);
    }

    /// 等待用户/审批不是卡死（chat.rs 的现成修复必须在子代理侧同样成立）。
    #[test]
    fn waiting_on_user_never_stalls() {
        let at = 900_000i64;
        let report = classify(
            RunKind::Background,
            at,
            Some(0),
            Some(0),
            true,
            None,
            LivenessEvidence::unknown(at),
            &thresholds(30, 2.0, 3),
        );
        assert!(report.waiting_on_user);
        assert_eq!(report.level, StallLevel::Healthy);
        assert_eq!(report.code, None);
        assert_eq!(report.transition(), "blocked");
        assert!(report.reason.contains("blocked_on_user"));
    }

    /// 静默件数不足时不得判红（只有 proc 一件观测到、且无进展）。
    #[test]
    fn insufficient_stale_pieces_cannot_confirm() {
        let at = 1_000_000i64;
        let evidence = LivenessEvidence {
            proc: ProcEvidence::Gone,
            proc_detail: Some("pid:1".into()),
            log: None,
            files: None,
            tool: Some(ToolEvidence {
                ledger_rows: 5,
                delta: 5,
                last_state: Some("ok".into()),
            }),
            observed_at_ms: at,
        };
        let report = classify(
            RunKind::Background,
            at,
            Some(0),
            Some(0),
            false,
            None,
            evidence.clone(),
            &thresholds(10, 2.0, 3),
        );
        // proc 静默(1) + log/files 缺失(2) = 3 → 够格；tool 在推进 → 仍红是「无进展件数」口径
        assert_eq!(report.stale_pieces, 3);
        assert_eq!(report.level, StallLevel::Confirmed);
        // 但若要求 4 件静默，就退到黄
        let stricter = classify(
            RunKind::Background,
            at,
            Some(0),
            Some(0),
            false,
            None,
            LivenessEvidence {
                tool: None,
                ..evidence.clone()
            },
            &thresholds(10, 2.0, 4),
        );
        assert_eq!(stricter.level, StallLevel::Suspected);
    }

    /// 六态表与存储侧合法值必须同源（漏一侧 = 升级即 500）。
    #[test]
    fn run_state_table_agrees_with_ledger() {
        assert_eq!(RUN_STATE_NAMES.to_vec(), ledger::RUN_STATES.to_vec());
        for s in RunState::ALL {
            assert!(is_valid_run_state(s.as_str()), "{}", s.as_str());
            assert_eq!(RunState::parse(s.as_str()), Some(s));
            assert_eq!(
                s.is_terminal(),
                matches!(s, RunState::Failed | RunState::Succeeded)
            );
        }
        assert_eq!(RunState::parse(""), None);
        assert_eq!(
            RunState::parse("interrupted"),
            None,
            "六态之外的名字必须解析失败"
        );
        for k in [
            RunKind::ChatTurn,
            RunKind::Subagent,
            RunKind::Background,
            RunKind::PlanStep,
        ] {
            assert_eq!(RunKind::parse(k.as_str()), Some(k));
        }
    }

    /// 主回合阈值与 `chat.rs` 看门狗同值（两处漂移会做出互相打脸的判定）。
    #[test]
    fn chat_turn_threshold_matches_turn_watchdog() {
        let source = include_str!("../gateway/chat.rs");
        assert!(
            source.contains("const DEFAULT_TURN_STALL_SECS: u64 = 90;"),
            "chat.rs 的看门狗默认值变了，本模块的 DEFAULT_MODEL_STREAM_SECS 必须同步"
        );
        assert_eq!(DEFAULT_MODEL_STREAM_SECS, 90);
        let th = StallThresholds::standard();
        assert_eq!(
            th.for_kind(RunKind::ChatTurn).as_secs(),
            DEFAULT_MODEL_STREAM_SECS
        );
    }

    /// 证据 JSON 形状符合 §8.2 契约，且能原样读回（重启 hydrate 依赖这条）。
    #[test]
    fn evidence_json_shape_roundtrips() {
        let evidence = LivenessEvidence {
            proc: ProcEvidence::Gone,
            proc_detail: Some("pid:4242".into()),
            log: Some(LogEvidence {
                mtime_ms: 111,
                bytes: 2048,
                delta: 12,
            }),
            files: Some(FilesEvidence {
                changed: 1,
                present: 2,
                max_mtime_ms: 333,
            }),
            tool: Some(ToolEvidence {
                ledger_rows: 7,
                delta: -1,
                last_state: Some("error".into()),
            }),
            observed_at_ms: 999,
        };
        let value = evidence.to_json();
        assert_eq!(value["proc"], "gone");
        assert_eq!(value["log"]["delta"], 12);
        assert_eq!(value["files"]["changed"], 1);
        assert_eq!(value["tool"]["last_state"], "error");
        assert_eq!(value["observed_at"], 999);
        let back = LivenessEvidence::from_json(&value.to_string(), 0);
        assert_eq!(back, evidence);
        // 坏 JSON / 空串 = 无观测，不是「一切正常」
        assert!(LivenessEvidence::from_json("", 5).all_unknown());
        assert!(LivenessEvidence::from_json("{not json", 5).all_unknown());
        assert_eq!(LivenessEvidence::from_json("{}", 7).observed_at_ms, 7);
    }

    /// 心跳不刷新活动时钟：`tick` 只把「有产出」的观测写进 `last_activity_at`。
    #[test]
    fn heartbeat_never_moves_activity_clock() {
        let (dir, l) = temp_ledger();
        let run_id = format!("hb-{}", Uuid::new_v4());
        let spec = RunSpec {
            target: "长任务".into(),
            ..RunSpec::new(&run_id, "agent:main:webchat:liveness", RunKind::Subagent)
        };
        register(spec, RunState::Running, Some(&l));
        mark_running(&run_id, Some(&l));
        let first = l.get_run_liveness(&run_id).unwrap().unwrap();
        let activity = first.last_activity_at.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let th = thresholds(3600, 2.0, 3);
        let t = tick(&run_id, None, Some(&l), &th, now_ms()).expect("已登记的 run 必须可观测");
        assert_eq!(t.state, RunState::Running);
        let after = l.get_run_liveness(&run_id).unwrap().unwrap();
        assert!(
            after.last_heartbeat_at.unwrap() > first.last_heartbeat_at.unwrap_or(0),
            "心跳列必须前进"
        );
        assert_eq!(
            after.last_activity_at,
            Some(activity),
            "只跳心跳不得推进活动时钟（否则卡死永远判不出来）"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    /// 标红 → 恢复的去抖与冒泡：同级别不重复发帧，恢复时清 `stall_*`。
    #[test]
    fn stall_then_recovery_clears_reason_and_debounces() {
        let (dir, l) = temp_ledger();
        let run_id = format!("stall-{}", Uuid::new_v4());
        register(
            RunSpec {
                target: "卡住的子代理".into(),
                ..RunSpec::new(&run_id, "agent:main:webchat:stall", RunKind::Subagent)
            },
            RunState::Running,
            Some(&l),
        );
        // 伪造一次「很久以前」的活动：直接写台账，再让 tick 读它
        l.set_run_liveness(&LivenessUpdate {
            run_id: &run_id,
            activity_at_ms: Some(1000),
            heartbeat_at_ms: Some(1000),
            ..Default::default()
        })
        .unwrap();
        // 探针的活动时钟清零 → tick 退回台账值
        if let Some(entry) = probes().lock().unwrap().get(&run_id) {
            entry.last_activity_ms.store(0, Ordering::Relaxed);
        }
        let th = thresholds(1, 2.0, 3);
        let at = 1000 + 60_000;
        let first = tick(&run_id, None, Some(&l), &th, at).unwrap();
        assert_eq!(first.state, RunState::Stalled);
        assert_eq!(first.report.code, Some(codes::RUN_STALLED));
        assert!(first.ledger_written);
        let acts = l.list_activity(&run_id, 10).unwrap();
        assert!(acts.iter().any(|a| a.kind == "stalled"));
        // 同样条件再 tick 一次：不得重复冒泡（去抖），也不得重复写 stalled 流水
        let second = tick(&run_id, None, Some(&l), &th, at + 10_000).unwrap();
        assert_eq!(second.report.code, Some(codes::RUN_STALLED));
        let stalled_rows = l
            .list_activity(&run_id, 20)
            .unwrap()
            .into_iter()
            .filter(|a| a.kind == "stalled")
            .count();
        assert_eq!(stalled_rows, 1, "同一判定不得刷第二条流水");

        // 恢复：真给一次产出活动
        note_activity(&run_id);
        let back = tick(&run_id, None, Some(&l), &th, at + 20_000).unwrap();
        assert_eq!(back.state, RunState::Running);
        assert_eq!(back.report.code, None);
        let row = l.get_run_liveness(&run_id).unwrap().unwrap();
        assert_eq!(row.state, "running");
        assert!(
            row.stall_code.is_none() && row.stall_reason.is_none(),
            "恢复必须清判红依据"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    /// 终止：先占终态位再 kill；第二次终止不会重复 kill；回执带证据。
    #[test]
    fn terminate_claims_terminal_before_kill() {
        let (dir, l) = temp_ledger();
        let run_id = format!("term-{}", Uuid::new_v4());
        register(
            RunSpec {
                target: "要终止的后台任务".into(),
                ..RunSpec::new(&run_id, "agent:main:webchat:term", RunKind::Background)
            },
            RunState::Running,
            Some(&l),
        );
        let mut kills = 0usize;
        let receipt = terminate_run(Some(&l), None, &run_id, "user", &mut || {
            kills += 1;
            Ok("child_reaped pid=1234 status=exit".to_string())
        });
        assert!(receipt.claimed);
        assert_eq!(kills, 1);
        assert!(receipt.kill_evidence.contains("child_reaped"));
        assert!(receipt.activity_id.is_some(), "处置必须留下可回放的台账 id");
        let row = l.get_run_liveness(&run_id).unwrap().unwrap();
        assert_eq!(row.state, "failed");
        assert_eq!(row.error_code.as_deref(), Some("cancelled"));
        assert!(!is_live(&run_id), "终止后必须摘掉活跃探针");

        let again = terminate_run(Some(&l), None, &run_id, "user", &mut || {
            kills += 1;
            Ok("不应该被调用".to_string())
        });
        assert!(!again.claimed, "终态位只有一个发布者");
        assert_eq!(kills, 1, "重复终止不得再 kill 一次");
        assert_eq!(again.kill_evidence, "already_terminal_or_absent");
        std::fs::remove_dir_all(dir).ok();
    }

    /// kill 失败也要收口，并把失败如实写进回执（不伪装成干净终止）。
    #[test]
    fn kill_failure_is_recorded_as_evidence() {
        let (dir, l) = temp_ledger();
        let run_id = format!("killfail-{}", Uuid::new_v4());
        register(
            RunSpec::new(&run_id, "agent:main:webchat:kf", RunKind::Background),
            RunState::Running,
            Some(&l),
        );
        let receipt = terminate_run(Some(&l), None, &run_id, "supervisor", &mut || {
            Err("child already gone".to_string())
        });
        assert!(receipt.claimed);
        assert!(receipt.kill_evidence.starts_with("kill_failed"));
        let acts = l.list_activity(&run_id, 10).unwrap();
        assert!(acts.iter().any(|a| a.kind == "terminated"
            && a.reason
                .as_deref()
                .is_some_and(|r| r.contains("kill_failed"))));
        std::fs::remove_dir_all(dir).ok();
    }

    /// 重试红线：已解析工具调用 / 已执行结果 → 禁止整回合重发，只能断点续跑。
    #[test]
    fn retry_gate_respects_side_effect_redline() {
        let (dir, l) = temp_ledger();
        let run_id = format!("retry-{}", Uuid::new_v4());
        l.register_run(&RunRegistration {
            run_id: &run_id,
            session_id: "s1",
            target: "t",
            run_kind: "subagent",
            parent_run_id: None,
            lease_owner: Some("turn"),
            state: "running",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        // 干净回合：没有任何工具足迹
        let gate = retry_gate(Some(&l), &run_id);
        assert!(gate.allowed, "无副作用才允许整回合重发：{}", gate.reason);
        assert_eq!(gate.code, "no_side_effects_yet");

        l.record_item(ledger::ItemRecord::new("tool_call", "read_file").with_run(&run_id))
            .unwrap();
        let blocked = retry_gate(Some(&l), &run_id);
        assert!(!blocked.allowed);
        assert_eq!(blocked.code, "tool_calls_parsed");

        l.record_item(ledger::ItemRecord::new("tool_result", "read_file").with_run(&run_id))
            .unwrap();
        let blocked = retry_gate(Some(&l), &run_id);
        assert!(!blocked.allowed);
        assert_eq!(blocked.code, "tool_results_executed");

        // 台账不可用 ≠ 没有副作用：必须拒判
        let none = retry_gate(None, &run_id);
        assert!(!none.allowed);
        assert_eq!(none.code, "LEDGER_UNAVAILABLE");
        std::fs::remove_dir_all(dir).ok();
    }

    /// 改派：旧 run 记 superseded_by_run + 流水 + 收口；重复改派不再改行。
    #[test]
    fn reassign_marks_superseded_once() {
        let (dir, l) = temp_ledger();
        let old = format!("old-{}", Uuid::new_v4());
        let new = format!("new-{}", Uuid::new_v4());
        register(
            RunSpec::new(&old, "s1", RunKind::Subagent),
            RunState::Running,
            Some(&l),
        );
        let receipt = reassign_run(Some(&l), None, &old, &new, "lead");
        assert!(receipt.superseded);
        assert_eq!(receipt.new_run_id, new);
        let row = l.get_run_liveness(&old).unwrap().unwrap();
        assert_eq!(row.error_code.as_deref(), Some("superseded"));
        assert_eq!(row.superseded_by_run.as_deref(), Some(new.as_str()));
        assert_eq!(row.verdict, "unknown", "被换人 ≠ 做错了");
        let again = reassign_run(Some(&l), None, &old, &new, "lead");
        assert!(!again.superseded, "已收口的行不再重复改派");
        std::fs::remove_dir_all(dir).ok();
    }

    /// 脱离托管：台账落 detached_at + lease_owner=daemon，且 `is_detached` 为真
    ///（执行体的竞速分支据此不再随父取消）。
    #[test]
    fn detach_moves_lease_to_daemon() {
        let (dir, l) = temp_ledger();
        let run_id = format!("det-{uuid}", uuid = Uuid::new_v4().simple());
        register(
            RunSpec::new(&run_id, "agent:main:webchat:det", RunKind::Background),
            RunState::Running,
            Some(&l),
        );
        assert!(!is_detached(&run_id));
        let receipt = detach_run(Some(&l), None, &run_id, "turn");
        assert!(receipt.recorded);
        assert!(is_detached(&run_id), "竞速分支必须能查到脱离标记");
        let row = l.get_run_liveness(&run_id).unwrap().unwrap();
        assert!(row.detached_at.is_some());
        assert_eq!(row.lease_owner.as_deref(), Some("daemon"));
        // 摘除时同时清脱离标记（不留无界集合）
        unregister(&run_id);
        assert!(!is_detached(&run_id));
        std::fs::remove_dir_all(dir).ok();
    }

    /// 断点续跑：载荷必须带原始输入全文，否则如实报不支持。
    #[test]
    fn resume_plan_requires_full_input() {
        let (dir, l) = temp_ledger();
        let run_id = format!("resume-{}", Uuid::new_v4());
        register(
            RunSpec::new(&run_id, "s1", RunKind::Subagent),
            RunState::Running,
            Some(&l),
        );
        // 没有断点 → 不支持
        assert!(matches!(
            plan_resume(Some(&l), &run_id),
            ResumePlan::Unsupported { .. }
        ));
        // 有载荷 + 台账已标 resumable（save 时同步置位）→ 可续，且给出原始输入全文
        save_run_checkpoint(
            &run_id,
            "s1",
            "把 T5 的实现补完并跑单测",
            vec![json!({"step":"read","ok":true})],
            5,
            Some(&l),
        )
        .unwrap();
        let plan = plan_resume(Some(&l), &run_id);
        match &plan {
            ResumePlan::Resumable {
                task,
                completed_steps,
                total_steps,
                ..
            } => {
                assert_eq!(task, "把 T5 的实现补完并跑单测", "续跑要用原始输入全文");
                assert_eq!(*completed_steps, 1);
                assert_eq!(*total_steps, 5);
            }
            other => panic!("应可续跑，实际 {other:?}"),
        }
        // 台账说 resumable 但载荷不在（被清理 / 跨机迁移）→ 仍不支持，不许空跑
        let ghost = format!("ghost-{}", Uuid::new_v4());
        l.register_run(&RunRegistration {
            run_id: &ghost,
            session_id: "s1",
            target: "t",
            run_kind: "subagent",
            parent_run_id: None,
            lease_owner: Some("turn"),
            state: "running",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        l.set_run_liveness(&LivenessUpdate {
            run_id: &ghost,
            resumable: Some(true),
            ..Default::default()
        })
        .unwrap();
        assert!(matches!(
            plan_resume(Some(&l), &ghost),
            ResumePlan::Unsupported { .. }
        ));
        let receipt = resume_run(Some(&l), None, &run_id, "user", &plan).expect("续跑落账");
        assert_eq!(receipt.completed_steps, 1);
        assert!(receipt.activity_id.is_some());
        assert!(resume_run(
            Some(&l),
            None,
            &run_id,
            "user",
            &ResumePlan::Unsupported {
                run_id: run_id.clone(),
                reason: "x".into(),
            }
        )
        .is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    /// 重启 hydrate：未终态行收口成孤儿、标 `fromLedger`，且投影里读得到。
    #[test]
    fn restart_hydrate_marks_orphans_and_feeds_projection() {
        let (dir, l) = temp_ledger();
        let run_id = format!("orphan-{}", Uuid::new_v4());
        let session = "agent:main:webchat:hydrate";
        l.register_run(&RunRegistration {
            run_id: &run_id,
            session_id: session,
            target: "重启前还在跑的任务",
            run_kind: "subagent",
            parent_run_id: None,
            lease_owner: Some("turn"),
            state: "running",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        save_run_checkpoint(
            &run_id,
            session,
            "重启前还在跑的任务",
            Vec::new(),
            0,
            Some(&l),
        )
        .unwrap();
        let report = hydrate_after_restart(now_ms(), None, Some(&l));
        assert_eq!(report.scanned, 1);
        assert_eq!(report.orphaned, 1);
        assert_eq!(report.resume_candidates, vec![run_id.clone()]);
        let row = l.get_run_liveness(&run_id).unwrap().unwrap();
        assert_eq!(row.state, "failed");
        assert_eq!(row.error_code.as_deref(), Some("orphaned"));
        assert!(row.resumable);
        assert_eq!(report.cards.len(), 1);
        assert_eq!(report.cards[0]["fromLedger"], true);
        assert_eq!(report.cards[0]["live"], false);
        assert_eq!(report.cards[0]["stallCode"], codes::RUN_ORPHANED);
        // 投影里读得到（重启不再归零）
        let snap = crate::gateway::run_registry::snapshot(session).expect("hydrate 后必须有投影");
        assert_eq!(snap["fromLedger"], true);
        assert_eq!(snap["runId"], run_id.as_str());
        // 二次 hydrate 不重复收口
        let again = hydrate_after_restart(now_ms(), None, Some(&l));
        assert_eq!(again.orphaned, 0);
        crate::gateway::run_registry::forget(session);
        std::fs::remove_dir_all(dir).ok();
    }

    /// 台账不可用时：自检报告必须显式说「不可用」，不得报 0 冒充健康。
    #[test]
    fn sweep_without_ledger_reports_unavailable() {
        let report = sweep_once(now_ms(), None, None, &thresholds(60, 2.0, 3));
        assert!(!report.ledger_available);
        assert!(report.ledger_error.is_some());
        assert_eq!(report.scanned, 0);
        assert!(
            list_cards(None, &[], 10, None).is_err(),
            "无台账时状态卡必须报错而不是空列表"
        );
    }

    /// 扫描只收本模块管的三类；主回合与旧库空 run_kind 计入「别的监督者负责」。
    #[test]
    fn sweep_skips_turn_rows_owned_by_chat_watchdog() {
        let (dir, l) = temp_ledger();
        l.register_run(&RunRegistration {
            run_id: "turn-row",
            session_id: "s1",
            target: "主回合",
            run_kind: "chat_turn",
            parent_run_id: None,
            lease_owner: Some("turn"),
            state: "running",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        l.register_run(&RunRegistration {
            run_id: "legacy-row",
            session_id: "s1",
            target: "旧库行",
            run_kind: "",
            parent_run_id: None,
            lease_owner: None,
            state: "running",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        let report = sweep_once(now_ms(), None, Some(&l), &thresholds(60, 2.0, 3));
        assert_eq!(report.scanned, 2);
        assert_eq!(report.skipped_other_supervisor, 2);
        assert_eq!(report.orphaned, 0, "主回合不由本模块打死");
        std::fs::remove_dir_all(dir).ok();
    }

    /// 状态卡形状（#28 契约）：未知字段为 null、无证据时 `noEvidence=true`、
    /// `actions` 随状态变化，卡片自己不说谎。
    #[test]
    fn card_shape_never_fabricates() {
        let (dir, l) = temp_ledger();
        let run_id = format!("card-{}", Uuid::new_v4());
        l.register_run(&RunRegistration {
            run_id: &run_id,
            session_id: "s1",
            target: "看卡片的任务",
            run_kind: "subagent",
            parent_run_id: Some("parent-1"),
            lease_owner: Some("turn"),
            state: "running",
            model: "",
            policy: "",
            contract_hash: Some("abcd"),
        })
        .unwrap();
        let th = thresholds(60, 2.0, 3);
        let row = l.get_run_liveness(&run_id).unwrap().unwrap();
        let card = run_card(&row, now_ms(), &th, Some(&l));
        assert_eq!(card["state"], "running");
        assert_eq!(card["badge"], "live");
        assert_eq!(card["parentRunId"], "parent-1");
        assert_eq!(card["contractHash"], "abcd");
        assert!(card["step"].is_null(), "未知步骤必须是 null，UI 显「—」");
        assert!(card["percent"].is_null(), "分母不真实不得打百分比");
        assert_eq!(card["noEvidence"], true, "四件全缺必须标无证据");
        assert_eq!(card["evidence"]["proc"], "unknown");
        let actions: Vec<&str> = card["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(actions.contains(&"terminate"));
        assert!(actions.contains(&"retry"), "无工具足迹的回合允许重试");
        assert!(!actions.contains(&"resume"), "没有断点就不该有续跑按钮");

        // 落终态后卡片不再给出操作按钮
        l.record_run_finish(&run_id, "ok", 1, 1, "m", None).unwrap();
        let done = run_card(
            &l.get_run_liveness(&run_id).unwrap().unwrap(),
            now_ms(),
            &th,
            Some(&l),
        );
        assert_eq!(done["state"], "succeeded");
        assert_eq!(done["verdict"], "unverified", "跑完 ≠ 做对");
        assert_eq!(done["actions"].as_array().unwrap().len(), 1, "只剩查看转录");
        assert_eq!(done["noEvidence"], false, "终态不需要活性证据");
        std::fs::remove_dir_all(dir).ok();
    }

    /// 窄基准（扫描开销）：200 条在飞行的 sweep + 卡片渲染，只报数不断言墙钟。
    ///
    /// 本仓 `check_wallclock_assertions` 门禁禁止拿墙钟当判据（并发饿死会把量具先打红），
    /// 因此这里**打印**耗时供 #27 校准，断言只放在「扫描条数与产出数量」这些确定性量上。
    #[test]
    fn sweep_scans_bounded_rows() {
        let (dir, l) = temp_ledger();
        let base = format!("bench-{}", Uuid::new_v4().simple());
        for i in 0..SWEEP_LIMIT {
            l.register_run(&RunRegistration {
                run_id: &format!("{base}-{i}"),
                session_id: "bench",
                target: "基准任务",
                run_kind: "subagent",
                parent_run_id: None,
                lease_owner: Some("turn"),
                state: "running",
                model: "",
                policy: "",
                contract_hash: None,
            })
            .unwrap();
        }
        let started = std::time::Instant::now();
        let report = sweep_once(now_ms(), None, Some(&l), &thresholds(60, 2.0, 3));
        let elapsed = started.elapsed();
        assert!(
            report.scanned <= SWEEP_LIMIT,
            "扫描必须有界：{}",
            report.scanned
        );
        // 这些 run 没有活跃探针，但都是刚登记的（宽限窗口内）→ 不得被判孤儿
        assert_eq!(report.orphaned, 0, "建表竞态窗口内不得打死");
        let cards = list_cards(Some("bench"), &[], CARD_LIMIT, Some(&l)).unwrap();
        assert_eq!(cards.len(), CARD_LIMIT, "卡片列表必须按上限截断");
        println!(
            "BENCH sweep+cards rows={} scanned={} took_ms={} (仅记录，不作为断言)",
            SWEEP_LIMIT,
            report.scanned,
            elapsed.as_millis()
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
