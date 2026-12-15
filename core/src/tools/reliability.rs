//! 工具失败防线：把 `timeout_policy` / `failure_policy` 接到真实执行段，
//! 并补上工具级重试语义、幂等键与副作用账本。
//!
//! # 接线位置
//!
//! 包装层挂在 [`crate::mcp::registry::ToolRegistry`] 的执行段
//! （`execute_local_tool` 与 MCP 工具 `execute`）。它住在超时/审批闸门之内、
//! 工具主体之外：所有走注册表的入口（智能体工具回路、链式执行器、ACP
//! `tools.invoke`、MCP `tools/call`）共用同一套失败语义。
//!
//! # 默认关闭（flag）
//!
//! - `MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY=1`：启用 [`crate::tools::timeout_policy`]；
//! - `MARGUERITE_FEATURE_FAILURE_POLICY=1`：启用分级重试 + 幂等账本；
//! - `MARGUERITE_TOOL_TIMEOUT_MAX_MS`：可选全局上限（钳制工具声明预算）；
//! - `MARGUERITE_TOOL_RETRY_BACKOFF_MS`：重试退避（默认 200ms）。
//!
//! 两个开关都关时，本层退化为 `exec().await`，与接线前逐字节同义。
//!
//! # 副作用账本（P1 已落地）
//!
//! - 启用 failure policy 时写 `Config::config_dir()/tool-ledger.db`（SQLite WAL）；
//! - 启动把**其他 boot_id** 遗留的 `started` 一律提升为 `unknown`，并写
//!   `ledger_restart_promoted` 事件——消除「重启后查不到账本就静默重放」；
//! - DB 打不开/损坏：非幂等写 **fail-closed**（返回 `TOOL_OUTCOME_UNKNOWN`），
//!   由 doctor 的 `tool_ledger` 项暴露；只读工具不受影响；
//! - 不存参数原文（只存幂等键哈希）；`Completed` 结果超过 64KB 时只留 digest +
//!   产物路径并置 `replayable=0`；
//! - `Started/Unknown` 不自动过期、不参与容量驱逐；超过 30 天只归档到
//!   `<db>.archive.jsonl`（append-only）并写 `ledger_safety_archived` 事件。
//!
//! # 重试红线
//!
//! - 只读 / 幂等操作才允许自动重试；非幂等写操作恒为 0 次重试；
//! - 策略拒绝类（`POLICY_REFUSED` / `MODE_DENIED` / `APPROVAL_DENIED` 等）
//!   **永不**重试（由 [`crate::model::failure_policy`] 的类型级红线兜底）；
//! - 非幂等写在账本里命中「已开始但未完成」时，返回 `TOOL_OUTCOME_UNKNOWN`
//!   并要求先核验外部状态，绝不盲目重放。
//!
//! # 稳定错误码与机器可读标记
//!
//! 返回值统一为 `ToolResult::Error { code, message }`，`code` 取自
//! `TOOL_TIMEOUT` / `ABORTED_BEFORE_DISPATCH` / `TOOL_OUTCOME_UNKNOWN` /
//! `TOOL_NOT_STARTED`（或保留原工具/策略码）；`message` 末尾附
//! `[tool_error code=… retryable=… max_retries=… attempts=… read_only=… idempotent=…]`
//! 供模型直接读取与决策。

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::Result;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

use crate::agent::tool_cycle::{default_timeout_for, ToolResult};
use crate::model::error_taxonomy::ProviderErrorClass;
use crate::model::failure_policy::{classify, FailurePlan, FailureSignal};
use crate::tools::timeout_policy::{
    self, CancellationPoint, TimeoutPolicy, ToolTimeout, TIMEOUT_CODE,
};

/// 写类工具「已开始但结果未知」的稳定码。
pub const OUTCOME_UNKNOWN_CODE: &str = "TOOL_OUTCOME_UNKNOWN";
/// 工具始终未能启动（所有尝试都在派发前被取消）的稳定码。
pub const NOT_STARTED_CODE: &str = "TOOL_NOT_STARTED";

/// 单次执行尝试的结果。
#[derive(Debug)]
enum Attempt {
    /// 工具返回了结构化结果（含工具自身报错）。
    Outcome(Result<ToolResult>),
    /// 声明预算耗尽；`started` 区分「已进入工具主体」与「派发前取消」。
    TimedOut { started: bool, elapsed_ms: u64 },
}

/// 工具副作用等级（决定能否自动重试、是否需要副作用账本）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideEffectClass {
    /// 只读：重放安全，不需要账本。
    ReadOnly,
    /// 幂等写：重复执行得到同一终态，可自动重试，成功后账本可直接复用。
    IdempotentWrite,
    /// 非幂等写（默认）：不自动重试，执行前必须登记副作用账本。
    NonIdempotentWrite,
}

impl SideEffectClass {
    /// 线格式名称（事件/日志用，稳定字符串）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::IdempotentWrite => "idempotent_write",
            Self::NonIdempotentWrite => "non_idempotent_write",
        }
    }
}

/// 工具语义：副作用等级 + 是否允许自动重试。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSemantics {
    pub side_effect: SideEffectClass,
}

impl ToolSemantics {
    /// 只读判定（供标记与事件使用）。
    pub const fn is_read_only(self) -> bool {
        matches!(self.side_effect, SideEffectClass::ReadOnly)
    }

    /// 幂等判定（只读与幂等写都算）。
    pub const fn is_idempotent(self) -> bool {
        matches!(
            self.side_effect,
            SideEffectClass::ReadOnly | SideEffectClass::IdempotentWrite
        )
    }

    /// 是否允许自动重试：只读或幂等写；非幂等写恒否。
    pub const fn allows_retry(self) -> bool {
        self.is_idempotent()
    }

    /// 是否需要副作用账本：写类（含幂等写）需要，只读不需要。
    pub const fn uses_ledger(self) -> bool {
        !self.is_read_only()
    }
}

/// 工具语义分类（**保守默认**：未列出的工具一律按非幂等写处理）。
///
/// 只读工具走显式白名单——把未知工具当成只读会让「重试」变成重放副作用；
/// 漏判的代价只是「少重试一次、多上报一次」，方向安全。
pub fn classify_tool(name: &str) -> ToolSemantics {
    let side_effect = if READ_ONLY_TOOLS.contains(&name) {
        SideEffectClass::ReadOnly
    } else if IDEMPOTENT_WRITE_TOOLS.contains(&name) {
        SideEffectClass::IdempotentWrite
    } else {
        SideEffectClass::NonIdempotentWrite
    };
    ToolSemantics { side_effect }
}

/// 只读工具白名单（重放安全）。
///
/// 与 `agent::tool_cache::default_is_idempotent` 刻意分开：那是**缓存**白名单
/// （`read_file` 因缓存键不含 mtime 被排除），这里回答的是「重试是否安全」——
/// `read_file` 重跑只会读到更新后的正文，属于安全类别。
pub const READ_ONLY_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "grep",
    "find_files",
    "glob_file_search",
    "codebase_search",
    "code_intel",
    "count_lines",
    "file_info",
    "json_query",
    "read_env",
    "diff",
    "git_status",
    "git_diff",
    "git_log",
    "web_fetch",
    "web_search",
    "web_research",
    "http_request",
    "research",
    "vision",
    "doctor",
    "memory_list",
    "memory_search",
    "tool_output_retrieve",
    "search",
];

/// 幂等写工具白名单（同参数重复执行得到同一终态）。
const IDEMPOTENT_WRITE_TOOLS: &[&str] = &["write_file", "make_dir", "todo_write"];

/// 策略拒绝类错误码（绝不自动重试）。
const POLICY_REFUSAL_CODES: &[&str] = &[
    "POLICY_REFUSED",
    "MODE_DENIED",
    "APPROVAL_DENIED",
    "APPROVAL_TIMEOUT",
    "APPROVAL_UNAVAILABLE",
    "APPROVAL_BUSY",
    "CONFIRM",
];

/// 瞬时/传输类工具错误码（有界重试）。
const TRANSIENT_CODES: &[&str] = &["TIMEOUT", "NETWORK", "RATE_LIMITED", "SERVER"];

/// 失败大类（在稳定码之外保留更细的处置语义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FailureKind {
    Timeout,
    AbortedBeforeDispatch,
    NotStarted,
    OutcomeUnknown,
    PolicyRefused,
    ExecutionError,
}

impl FailureKind {
    const fn code(self) -> &'static str {
        match self {
            Self::Timeout => TIMEOUT_CODE,
            Self::AbortedBeforeDispatch => CancellationPoint::BeforeDispatch.code(),
            Self::NotStarted => NOT_STARTED_CODE,
            Self::OutcomeUnknown => OUTCOME_UNKNOWN_CODE,
            Self::PolicyRefused => "POLICY_REFUSED",
            Self::ExecutionError => "EXECUTION_ERROR",
        }
    }

    /// 映射到 `failure_policy` 的观测信号（重试次数与「必须上报」由它裁决）。
    fn signal(self) -> FailureSignal {
        match self {
            Self::Timeout | Self::AbortedBeforeDispatch => {
                FailureSignal::Transport(ProviderErrorClass::Timeout)
            }
            Self::PolicyRefused => FailureSignal::ContentPolicyRefused,
            Self::NotStarted | Self::OutcomeUnknown | Self::ExecutionError => {
                FailureSignal::Transport(ProviderErrorClass::Other)
            }
        }
    }

    fn plan(self) -> FailurePlan {
        classify(&self.signal())
    }
}

/// 由工具结果判定失败大类（成功不在本函数处理）。
fn classify_result(result: &ToolResult) -> FailureKind {
    match result {
        ToolResult::Success { .. } => FailureKind::ExecutionError,
        ToolResult::Timeout { .. } => FailureKind::Timeout,
        ToolResult::Error { code, .. } => {
            let code = code.trim().to_ascii_uppercase();
            if POLICY_REFUSAL_CODES.contains(&code.as_str()) {
                FailureKind::PolicyRefused
            } else if code == OUTCOME_UNKNOWN_CODE {
                FailureKind::OutcomeUnknown
            } else if code == NOT_STARTED_CODE {
                FailureKind::NotStarted
            } else if code == "ABORTED_BEFORE_DISPATCH" {
                FailureKind::AbortedBeforeDispatch
            } else if code == TIMEOUT_CODE || TRANSIENT_CODES.contains(&code.as_str()) {
                FailureKind::Timeout
            } else {
                FailureKind::ExecutionError
            }
        }
    }
}

/// 机器可读失败标记（供模型读取，稳定键名）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureMarkers {
    /// 稳定错误码（保留原工具/策略码或本层统一码）。
    pub code: String,
    /// 当前策略下是否还有自动重试额度。
    pub retryable: bool,
    /// 当前策略允许的最大重试次数（`retryable == false` 时为 0）。
    pub max_retries: u8,
    /// 本次调用已执行的尝试次数。
    pub attempts: u8,
    /// 是否只读工具。
    pub read_only: bool,
    /// 是否幂等操作（只读或幂等写）。
    pub idempotent: bool,
}

impl FailureMarkers {
    /// 模型可见的单行标记（键名稳定，便于模型按值决策）。
    pub fn model_text(&self) -> String {
        format!(
            "[tool_error code={} retryable={} max_retries={} attempts={} read_only={} idempotent={}]",
            self.code,
            self.retryable,
            self.max_retries,
            self.attempts,
            self.read_only,
            self.idempotent
        )
    }
}

/// 外层（`tool_cycle::dispatch_cached` 的 `tokio::time::timeout`）统一超时结果。
///
/// 与内层 [`ToolReliability::execute_with_policy`] 的超时形状一致：稳定码 +
/// 机器可读标记。外层超时发生在内层重试之前，故 `attempts=1`，不伪装成重试过。
/// 标记里的 `retryable` 仍按开关与工具语义计算：关闭时恒为 `false`，开启后只读/
/// 幂等工具为 `true`，非幂等写为 `false`。
pub fn outer_timeout_result(tool: &str, elapsed: Duration) -> ToolResult {
    let semantics = classify_tool(tool);
    let plan = classify(&FailureSignal::Transport(ProviderErrorClass::Timeout));
    let cfg = global();
    let max_retries =
        if cfg.config().enabled && plan.allows_automatic_retry() && semantics.allows_retry() {
            plan.max_retries
        } else {
            0
        };
    let markers = FailureMarkers {
        code: TIMEOUT_CODE.to_string(),
        retryable: max_retries > 0,
        max_retries,
        attempts: 1,
        read_only: semantics.is_read_only(),
        idempotent: semantics.is_idempotent(),
    };
    ToolResult::Error {
        code: TIMEOUT_CODE.to_string(),
        message: format!(
            "{} {}",
            timeout_policy::timeout_message(elapsed.as_millis() as u64),
            markers.model_text()
        ),
    }
}

/// 把任何来源的 `ToolResult::Timeout` 统一成模型可解析的结构化错误。
///
/// 这样无论超时来自外层 `tokio::time::timeout`、工具体自身，还是 MCP 客户端，
/// 模型看到的都是 `TOOL_TIMEOUT + [tool_error …]` 这一种形状。
pub fn normalize_timeout_result(tool: &str, result: ToolResult) -> ToolResult {
    match result {
        ToolResult::Timeout { duration, .. } => outer_timeout_result(tool, duration),
        other => other,
    }
}

/// 工具执行作用域：幂等键的会话/回合隔离维度。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolExecutionScope {
    pub session: Option<String>,
    pub turn: Option<String>,
}

impl ToolExecutionScope {
    /// 取当前回合作用域：优先稳定的 `session + turn` 锚点，缺失时回退到
    /// `usage::SESSION` / `usage::RUN_ID` 的旧行为（并记 debug 日志，不伪造 turn）。
    ///
    /// 回退路径与接线前逐字节一致：聊天路径 turn 仍为 `None`，非幂等写继续按
    /// 「新回合」保守重跑。
    pub fn ambient() -> Self {
        if let Some(anchor) = crate::session::turn_anchor::current() {
            return Self {
                session: Some(anchor.session),
                turn: Some(anchor.turn),
            };
        }
        // 已知限制（2026-11-02）：聊天路径的 turn 锚点依赖 sessions.db 中 user 消息
        // 落盘成功；缺失（DB 写失败 / 非 chat 入口 / 子代理未继承）时 turn=None，
        // 非幂等写的 Completed 命中会被当作新回合重新执行。该降级是**有意的安全行为**
        // （宁重跑不静默复用），不是缺陷；要消除它，必须先有可证明的回合锚点。
        let session = crate::usage::current_session();
        let turn = crate::usage::current_run();
        if session.is_some() && turn.is_none() {
            tracing::debug!(
                session = session.as_deref().unwrap_or(""),
                "缺少回合锚点：工具幂等键降级为会话级（保守行为）"
            );
        }
        Self { session, turn }
    }
}

/// 归一化入参并生成幂等键：`(会话, 回合, 工具名, 排序后的参数)`。
///
/// 长度前缀消除拼接歧义；FNV-1a 保证跨进程稳定（不依赖哈希种子）。
pub fn idempotency_key(
    scope: &ToolExecutionScope,
    tool: &str,
    args: &HashMap<String, String>,
) -> String {
    let mut canonical = String::new();
    push_len_prefixed(&mut canonical, scope.session.as_deref().unwrap_or(""));
    push_len_prefixed(&mut canonical, scope.turn.as_deref().unwrap_or(""));
    push_len_prefixed(&mut canonical, tool);
    let mut pairs: Vec<(&String, &String)> = args.iter().collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in pairs {
        push_len_prefixed(&mut canonical, k);
        push_len_prefixed(&mut canonical, v);
    }
    format!("{:016x}", crate::cache::hash_text(&canonical))
}

fn push_len_prefixed(out: &mut String, piece: &str) {
    out.push_str(&piece.len().to_string());
    out.push(':');
    out.push_str(piece);
    out.push('\u{0}');
}

/// 副作用账本条目。
#[derive(Debug, Clone)]
enum LedgerEntry {
    /// 已登记「开始执行」，尚无终态。
    Started { at_ms: u64, attempts: u8 },
    /// 已成功完成（含可复用的结果与产物路径）。
    Completed {
        at_ms: u64,
        attempts: u8,
        result: ToolResult,
        artifacts: Vec<String>,
        /// `false` = 结果超 64KB 未持久化，命中时只能要求核验，不能伪装成原始结果。
        replayable: bool,
    },
    /// 失败了但不知道外部状态是否已改变。
    Unknown {
        at_ms: u64,
        attempts: u8,
        code: String,
        reason: String,
    },
}

impl LedgerEntry {
    const fn state_str(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Completed { .. } => "completed",
            Self::Unknown { .. } => "unknown",
        }
    }

    const fn at_ms(&self) -> u64 {
        match self {
            Self::Started { at_ms, .. }
            | Self::Completed { at_ms, .. }
            | Self::Unknown { at_ms, .. } => *at_ms,
        }
    }

    const fn attempts(&self) -> u8 {
        match self {
            Self::Started { attempts, .. }
            | Self::Completed { attempts, .. }
            | Self::Unknown { attempts, .. } => *attempts,
        }
    }

    /// 未知结局的可读归因（写入模型可见文案，避免只存不读）。
    fn unknown_detail(&self) -> Option<String> {
        match self {
            Self::Unknown { code, reason, .. } => Some(format!("上次失败：{code}（{reason}）")),
            _ => None,
        }
    }
}

/// 副作用账本：SQLite 持久化（生产）或内存模式（测试/DI）。
struct IdempotencyLedger {
    backend: Mutex<LedgerBackend>,
    mem: Mutex<LedgerInner>,
    ttl_ms: u64,
    capacity: usize,
}

enum LedgerBackend {
    Memory,
    Sqlite(LedgerStore),
    Broken { error: String },
}

struct LedgerInner {
    entries: HashMap<String, LedgerEntry>,
    order: VecDeque<String>,
}

/// 进程内所有内存后端账本的条目总数（`mem_*` 各变更点增量维护，LS-04 / R8）。
///
/// 生产账本走 SQLite，此值应恒为 0；非 0 说明存在内存模式（测试/DI）账本驻留。
static MEMORY_LEDGER_ENTRIES: AtomicI64 = AtomicI64::new(0);

/// 账本长稳快照（并入既有 `doctor.status` 响应，**不新增 RPC**）。
pub fn ledger_observability_snapshot() -> serde_json::Value {
    serde_json::json!({
        "inMemoryEntries": MEMORY_LEDGER_ENTRIES.load(Ordering::Relaxed).max(0),
    })
}

/// 一次账本写操作的上下文：不存参数原文，只存由参数派生的幂等键。
#[derive(Clone, Copy)]
struct LedgerContext<'a> {
    key: &'a str,
    tool: &'a str,
    session: Option<&'a str>,
    turn: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SweepReport {
    deleted_completed: usize,
    archived_safety: usize,
    evicted_completed: usize,
    archive_rotations: usize,
    archive_deleted: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ArchiveOutcome {
    archived: usize,
    rotations: usize,
    deleted: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LedgerStartupReport {
    promoted: usize,
    sweep: SweepReport,
}

const MAX_PERSISTED_RESULT_BYTES: usize = 64 * 1024;
const UNKNOWN_ARCHIVE_AFTER_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// 归档滚动默认阈值（32MB）与保留旧份数（5）；env 可覆盖，便于隔离复现。
const DEFAULT_LEDGER_ARCHIVE_MAX_BYTES: u64 = 32 * 1024 * 1024;
const DEFAULT_LEDGER_ARCHIVE_KEEP: usize = 5;
const LEDGER_ARCHIVE_MAX_ENV: &str = "MARGUERITE_TOOL_LEDGER_ARCHIVE_MAX_BYTES";
const LEDGER_ARCHIVE_KEEP_ENV: &str = "MARGUERITE_TOOL_LEDGER_ARCHIVE_KEEP";
/// owner 心跳活跃窗口（10 分钟）；这是估算，不是精确租约。
const OWNER_ACTIVE_WINDOW_MS: u64 = 10 * 60 * 1000;
/// owner 记录保留时长（24 小时），过期行在启动时清理。
const OWNER_RETENTION_MS: u64 = 24 * 60 * 60 * 1000;
/// 启动时「遗留 started 提升为 unknown」的结构化事件名。
pub const RESTART_PROMOTED_EVENT: &str = "ledger_restart_promoted";

static PROCESS_BOOT_ID: OnceLock<String> = OnceLock::new();

/// 进程级 boot 标识（同进程内只算一次）。
///
/// 运行时账本与 CLI/RPC 运维入口会在同一进程里多次打开同一个 DB；若每次打开都
/// 换一个新 boot_id，运维读取的启动维护会把**本进程正在执行**的 Started 误提升为
/// unknown。因此身份按进程固定：只有别的进程遗留的 Started 才会被提升。
fn process_boot_id() -> &'static str {
    PROCESS_BOOT_ID
        .get_or_init(|| format!("boot-{}-{}", std::process::id(), crate::cache::now_ms()))
}

fn owner_hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".to_string())
}

fn archive_with_suffix(path: &Path, index: usize) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{index}"));
    PathBuf::from(name)
}

const LEDGER_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tool_ledger (
    idem_key TEXT PRIMARY KEY,
    state TEXT NOT NULL,
    session TEXT,
    turn TEXT,
    tool TEXT NOT NULL,
    attempts INTEGER NOT NULL,
    code TEXT,
    reason TEXT,
    result_json TEXT,
    result_digest TEXT,
    artifacts_json TEXT,
    replayable INTEGER NOT NULL DEFAULT 0,
    boot_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    expires_at_ms INTEGER
);
CREATE INDEX IF NOT EXISTS idx_tool_ledger_state_updated ON tool_ledger(state, updated_ms);
CREATE INDEX IF NOT EXISTS idx_tool_ledger_expires ON tool_ledger(expires_at_ms);
CREATE TABLE IF NOT EXISTS tool_ledger_owners (
    owner_id TEXT PRIMARY KEY,
    pid INTEGER NOT NULL,
    hostname TEXT,
    started_ms INTEGER NOT NULL,
    last_seen_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tool_ledger_owners_seen ON tool_ledger_owners(last_seen_ms);
";

/// 显式 resolve（除 30 天归档外，清掉 Started/Unknown 的唯一合法路径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerResolution {
    /// 已人工核验：操作完成（原始结果未保留时写合成结果，防止重复副作用）。
    VerifiedCompleted,
    /// 已人工核验：操作从未发生（可安全重试）。
    VerifiedNotStarted,
    /// 放弃核验：清除条目，后续按新调用处理。
    Abandoned,
}

impl LedgerResolution {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VerifiedCompleted => "verified_completed",
            Self::VerifiedNotStarted => "verified_not_started",
            Self::Abandoned => "abandoned",
        }
    }
}

/// 归档轮转探针（doctor 展示；全部来自账本侧文件系统事实）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveProbe {
    pub path: PathBuf,
    /// 当前 `<db>.archive.jsonl` 大小。
    pub size_bytes: u64,
    /// 滚动阈值（来自 `ReliabilityConfig`，不是前端估算）。
    pub max_bytes: u64,
    /// 保留上限 N。
    pub keep: usize,
    /// 现存 `.1..N` 文件个数。
    pub backups: usize,
    /// 最旧保留份的 mtime（毫秒；没有旧份时为 None）。
    pub oldest_ms: Option<u64>,
}

/// 只读探测归档文件与 `.1..N` 轮转状态；不创建文件。
pub fn probe_archive(path: &Path, max_bytes: u64, keep: usize) -> ArchiveProbe {
    let archive_path = path.with_extension("archive.jsonl");
    let size_bytes = std::fs::metadata(&archive_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let keep = keep.max(1);
    let mut backups = 0usize;
    let mut oldest_ms = None;
    for index in 1..=keep {
        let backup = archive_with_suffix(&archive_path, index);
        if let Ok(meta) = std::fs::metadata(&backup) {
            backups += 1;
            let modified = meta.modified().ok().and_then(|time| {
                time.duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|dur| dur.as_millis() as u64)
            });
            if let Some(ms) = modified {
                oldest_ms = Some(oldest_ms.map_or(ms, |old: u64| old.min(ms)));
            }
        }
    }
    ArchiveProbe {
        path: archive_path,
        size_bytes,
        max_bytes: max_bytes.max(1),
        keep,
        backups,
        oldest_ms,
    }
}

/// 账本探针（doctor / 测试用；只读，不创建文件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerProbe {
    pub path: PathBuf,
    pub initialized: bool,
    pub total: usize,
    pub started: usize,
    pub unknown: usize,
    pub completed: usize,
    /// 最近 10 分钟内有 owner 心跳的实例数（估算，非精确租约）。
    pub owners_active: usize,
    /// 账本里记录过的实例总数（含 24h 内已退出但未清理的）。
    pub owners_total: usize,
    /// 归档文件与 `.1..N` 轮转状态。
    pub archive: ArchiveProbe,
}

/// 账本条目视图（网关 RPC / CLI 输出；不含结果原文）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LedgerEntryView {
    pub idem_key: String,
    pub session: Option<String>,
    pub turn: Option<String>,
    pub tool: String,
    pub state: String,
    pub attempts: u8,
    pub code: Option<String>,
    pub reason: Option<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub artifacts: Vec<String>,
    pub replayable: bool,
}

/// 账本列表过滤条件（均为可选）。
#[derive(Debug, Clone, Default)]
pub struct LedgerFilter {
    pub session: Option<String>,
    pub turn: Option<String>,
    pub state: Option<String>,
}

/// 只读探测账本 DB；文件不存在返回 `initialized=false`。
pub fn probe_ledger_db(path: &Path) -> Result<LedgerProbe, String> {
    probe_ledger_db_with_rotation(
        path,
        DEFAULT_LEDGER_ARCHIVE_MAX_BYTES,
        DEFAULT_LEDGER_ARCHIVE_KEEP,
    )
}

/// 与 [`probe_ledger_db`] 相同，但用调用方给定的轮转阈值/保留数（doctor 与测试用）。
pub fn probe_ledger_db_with_rotation(
    path: &Path,
    archive_max_bytes: u64,
    archive_keep: usize,
) -> Result<LedgerProbe, String> {
    let archive = probe_archive(path, archive_max_bytes, archive_keep);
    let mut probe = LedgerProbe {
        path: path.to_path_buf(),
        initialized: false,
        total: 0,
        started: 0,
        unknown: 0,
        completed: 0,
        owners_active: 0,
        owners_total: 0,
        archive,
    };
    if !path.exists() {
        return Ok(probe);
    }
    let conn = Connection::open(path)
        .map_err(|e| format!("打开 {} 失败（可能损坏）: {e}", path.display()))?;
    let mut stmt = conn
        .prepare("SELECT state, COUNT(*) FROM tool_ledger GROUP BY state")
        .map_err(|e| format!("账本表不可读（可能损坏）: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| format!("账本计数失败: {e}"))?;
    for row in rows {
        let (state, count) = row.map_err(|e| format!("账本行损坏: {e}"))?;
        let count = count.max(0) as usize;
        probe.total += count;
        match state.as_str() {
            "started" => probe.started += count,
            "unknown" => probe.unknown += count,
            "completed" => probe.completed += count,
            _ => {}
        }
    }
    probe.initialized = true;
    let now = crate::cache::now_ms() as i64;
    probe.owners_total = conn
        .query_row("SELECT COUNT(*) FROM tool_ledger_owners", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as usize;
    probe.owners_active = conn
        .query_row(
            "SELECT COUNT(*) FROM tool_ledger_owners WHERE last_seen_ms >= ?1",
            params![now - OWNER_ACTIVE_WINDOW_MS as i64],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    Ok(probe)
}

struct LedgerStore {
    conn: Mutex<Connection>,
    archive_path: PathBuf,
    boot_id: String,
    archive_max_bytes: u64,
    archive_keep: usize,
    /// 只有持有长期账本的实例才登记 owner 心跳；CLI/RPC 运维打开不登记，
    /// 否则每次 `ledger list` 都会让 doctor 的「实例数」虚增一次。
    registers_owner: bool,
}

impl LedgerStore {
    // 保留给 CLI / 运维进程打开账本的入口；当前生产只经 `open_with_identity`
    // （需要注入 boot_id 才能在测试里断言「重启后实例数」）。避免把预留入口删掉。
    #[allow(dead_code)]
    fn open(
        path: &Path,
        archive_max_bytes: u64,
        archive_keep: usize,
        registers_owner: bool,
    ) -> Result<Self, String> {
        Self::open_with_identity(
            path,
            archive_max_bytes,
            archive_keep,
            registers_owner,
            process_boot_id().to_string(),
        )
    }

    fn open_with_identity(
        path: &Path,
        archive_max_bytes: u64,
        archive_keep: usize,
        registers_owner: bool,
        boot_id: String,
    ) -> Result<Self, String> {
        let conn =
            Connection::open(path).map_err(|e| format!("打开 {} 失败: {e}", path.display()))?;
        // WAL：崩溃后可恢复；NORMAL 在本地盘上兼顾安全与延迟。
        let _: String = conn
            .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
            .map_err(|e| format!("启用 WAL 失败（文件可能损坏）: {e}"))?;
        conn.execute_batch("PRAGMA synchronous=NORMAL;")
            .map_err(|e| format!("设置 synchronous 失败: {e}"))?;
        conn.execute_batch(LEDGER_SCHEMA)
            .map_err(|e| format!("创建账本表失败: {e}"))?;
        let _: i64 = conn
            .query_row("SELECT COUNT(*) FROM tool_ledger", [], |row| row.get(0))
            .map_err(|e| format!("账本健康检查失败（数据库损坏）: {e}"))?;
        // 多实例可见性：长期持有账本的实例启动即登记 owner（非精确租约，
        // doctor 按 10min 心跳估算）；运维只读打开不登记，避免虚增实例数。
        let now = crate::cache::now_ms() as i64;
        if registers_owner {
            conn.execute(
                "INSERT INTO tool_ledger_owners \
                 (owner_id, pid, hostname, started_ms, last_seen_ms) VALUES (?1,?2,?3,?4,?4) \
                 ON CONFLICT(owner_id) DO UPDATE SET pid=excluded.pid, hostname=excluded.hostname, \
                 last_seen_ms=excluded.last_seen_ms",
                params![
                    boot_id.as_str(),
                    std::process::id() as i64,
                    owner_hostname(),
                    now
                ],
            )
            .map_err(|e| format!("登记账本 owner 失败: {e}"))?;
        }
        // 24h 前的 owner 行不再可能活跃：清理掉，避免无限增长。
        let _ = conn.execute(
            "DELETE FROM tool_ledger_owners WHERE last_seen_ms < ?1",
            params![now - OWNER_RETENTION_MS as i64],
        );
        Ok(Self {
            conn: Mutex::new(conn),
            archive_path: path.with_extension("archive.jsonl"),
            boot_id,
            archive_max_bytes: archive_max_bytes.max(1),
            archive_keep: archive_keep.max(1),
            registers_owner,
        })
    }

    fn startup_maintenance(&self, capacity: usize) -> Result<LedgerStartupReport, String> {
        // 只有长期持有账本的实例才做「遗留 Started → Unknown」提升。
        // CLI/RPC 运维读取随时可能发生：若它把一个**正在别的进程里执行**的
        // Started 提升为 Unknown，会把在飞写操作误判成结局未知。运维打开只做
        // TTL/归档/容量清理（这些都不会动 Started/Unknown 的安全语义）。
        let promoted = if self.registers_owner {
            self.promote_started()?
        } else {
            0
        };
        let sweep = self.sweep_at(crate::cache::now_ms(), capacity)?;
        Ok(LedgerStartupReport { promoted, sweep })
    }

    /// 其他 boot_id 遗留的 `started` 一律提升为 `unknown`。
    fn promote_started(&self) -> Result<usize, String> {
        let now = crate::cache::now_ms() as i64;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE tool_ledger SET state='unknown', code='PROCESS_RESTART', \
             reason=?1, updated_ms=?2, expires_at_ms=NULL, boot_id=?3 \
             WHERE state='started' AND boot_id <> ?3",
            params![
                "进程重启：上次 Started 未完成，结果未知，需外部核验",
                now,
                self.boot_id.as_str()
            ],
        )
        .map_err(|e| format!("提升遗留 started 失败: {e}"))
    }

    fn sweep_at(&self, now: u64, capacity: usize) -> Result<SweepReport, String> {
        let mut report = SweepReport::default();
        {
            let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
            report.deleted_completed = conn
                .execute(
                    "DELETE FROM tool_ledger WHERE state='completed' \
                     AND expires_at_ms IS NOT NULL AND expires_at_ms <= ?1",
                    params![now as i64],
                )
                .map_err(|e| format!("清理过期 Completed 失败: {e}"))?;
        }
        let archive =
            self.archive_safety_older_than(now.saturating_sub(UNKNOWN_ARCHIVE_AFTER_MS))?;
        report.archived_safety = archive.archived;
        report.archive_rotations = archive.rotations;
        report.archive_deleted = archive.deleted;
        report.evicted_completed = self.trim_capacity(capacity)?;
        Ok(report)
    }

    /// `Started/Unknown` 超过 30 天：先写 append-only JSONL，再从 DB 删除。
    fn archive_safety_older_than(&self, cutoff_ms: u64) -> Result<ArchiveOutcome, String> {
        let rows = {
            let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
            let mut stmt = conn
                .prepare(
                    "SELECT idem_key, state, code, reason, tool, updated_ms \
                     FROM tool_ledger WHERE state IN ('started','unknown') AND updated_ms < ?1",
                )
                .map_err(|e| format!("查询待归档条目失败: {e}"))?;
            let mapped = stmt
                .query_map(params![cutoff_ms as i64], |row| {
                    Ok(serde_json::json!({
                        "idem_key": row.get::<_, String>(0)?,
                        "state": row.get::<_, String>(1)?,
                        "code": row.get::<_, Option<String>>(2)?,
                        "reason": row.get::<_, Option<String>>(3)?,
                        "tool": row.get::<_, String>(4)?,
                        "updated_ms": row.get::<_, i64>(5)?,
                        "archived_ms": crate::cache::now_ms(),
                    }))
                })
                .map_err(|e| format!("读取待归档条目失败: {e}"))?;
            mapped
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| format!("读取待归档行失败: {e}"))?
        };
        if rows.is_empty() {
            return Ok(ArchiveOutcome::default());
        }
        let (rotations, deleted_old) = self.rotate_archive_if_needed()?;
        {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.archive_path)
                .map_err(|e| format!("打开归档文件失败: {e}"))?;
            for row in &rows {
                writeln!(file, "{row}").map_err(|e| format!("写归档文件失败: {e}"))?;
            }
            file.flush().map_err(|e| format!("刷新归档文件失败: {e}"))?;
        }
        let deleted = {
            let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
            conn.execute(
                "DELETE FROM tool_ledger WHERE state IN ('started','unknown') AND updated_ms < ?1",
                params![cutoff_ms as i64],
            )
            .map_err(|e| format!("删除已归档条目失败: {e}"))?
        };
        tracing::warn!(
            target: "marguerite.tool_reliability",
            event = "ledger_safety_archived",
            archived = deleted,
            path = %self.archive_path.display(),
            "Started/Unknown 超过 30 天：已归档到 append-only JSONL 并删除 DB 行"
        );
        Ok(ArchiveOutcome {
            archived: deleted,
            rotations,
            deleted: deleted_old,
        })
    }

    /// 归档文件超过阈值：滚动为 `.1`、`.2`…，保留最近 `archive_keep` 个。
    fn rotate_archive_if_needed(&self) -> Result<(usize, usize), String> {
        let size = std::fs::metadata(&self.archive_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        if size < self.archive_max_bytes {
            return Ok((0, 0));
        }
        let mut rotations = 0usize;
        let mut deleted = 0usize;
        let oldest = archive_with_suffix(&self.archive_path, self.archive_keep);
        if oldest.exists() {
            std::fs::remove_file(&oldest)
                .map_err(|e| format!("删除超保留数归档 {} 失败: {e}", oldest.display()))?;
            deleted += 1;
            tracing::warn!(
                target: "marguerite.tool_reliability",
                event = "ledger_archive_deleted",
                path = %oldest.display(),
                "归档滚动：超出保留数的旧文件已删除"
            );
        }
        for index in (1..self.archive_keep).rev() {
            let from = archive_with_suffix(&self.archive_path, index);
            let to = archive_with_suffix(&self.archive_path, index + 1);
            if from.exists() {
                std::fs::rename(&from, &to).map_err(|e| {
                    format!("归档滚动 {} -> {} 失败: {e}", from.display(), to.display())
                })?;
                rotations += 1;
                tracing::warn!(
                    target: "marguerite.tool_reliability",
                    event = "ledger_archive_rotated",
                    from = %from.display(),
                    to = %to.display(),
                    "归档文件滚动"
                );
            }
        }
        let to_first = archive_with_suffix(&self.archive_path, 1);
        std::fs::rename(&self.archive_path, &to_first).map_err(|e| {
            format!(
                "归档滚动 {} -> {} 失败: {e}",
                self.archive_path.display(),
                to_first.display()
            )
        })?;
        rotations += 1;
        tracing::warn!(
            target: "marguerite.tool_reliability",
            event = "ledger_archive_rotated",
            from = %self.archive_path.display(),
            to = %to_first.display(),
            bytes = size,
            "归档文件滚动（当前文件 → .1）"
        );
        Ok((rotations, deleted))
    }

    fn get(&self, key: &str) -> Result<Option<LedgerEntry>, String> {
        let now = crate::cache::now_ms() as i64;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn.query_row(
            "SELECT state, attempts, code, reason, result_json, result_digest, \
             artifacts_json, replayable, updated_ms, expires_at_ms \
             FROM tool_ledger WHERE idem_key = ?1",
            params![key],
            |row| {
                Ok(StoredRow {
                    state: row.get(0)?,
                    attempts: row.get(1)?,
                    code: row.get(2)?,
                    reason: row.get(3)?,
                    result_json: row.get(4)?,
                    result_digest: row.get(5)?,
                    artifacts_json: row.get(6)?,
                    replayable: row.get(7)?,
                    updated_ms: row.get(8)?,
                    expires_at_ms: row.get(9)?,
                })
            },
        );
        match row {
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(format!("读取账本条目失败: {e}")),
            Ok(stored) => {
                if stored.state == "completed"
                    && stored.expires_at_ms.is_some_and(|expires| expires <= now)
                {
                    conn.execute("DELETE FROM tool_ledger WHERE idem_key = ?1", params![key])
                        .map_err(|e| format!("清理过期 Completed 失败: {e}"))?;
                    return Ok(None);
                }
                let state = stored.state.clone();
                stored.into_entry().map(Some).ok_or_else(|| {
                    format!("账本条目 {key} 含非法 state={state}，无法安全判定是否可重放")
                })
            }
        }
    }

    fn write(&self, write: &LedgerWrite<'_>) -> Result<(), String> {
        let now = crate::cache::now_ms() as i64;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO tool_ledger \
             (idem_key, state, session, turn, tool, attempts, code, reason, result_json, \
              result_digest, artifacts_json, replayable, boot_id, created_ms, updated_ms, expires_at_ms) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14,?15) \
             ON CONFLICT(idem_key) DO UPDATE SET \
              state=excluded.state, session=excluded.session, turn=excluded.turn, tool=excluded.tool, \
              attempts=excluded.attempts, code=excluded.code, reason=excluded.reason, \
              result_json=excluded.result_json, result_digest=excluded.result_digest, \
              artifacts_json=excluded.artifacts_json, replayable=excluded.replayable, \
              boot_id=excluded.boot_id, updated_ms=excluded.updated_ms, expires_at_ms=excluded.expires_at_ms",
            params![
                write.context.key,
                write.state,
                write.context.session,
                write.context.turn,
                write.context.tool,
                write.attempts as i64,
                write.code,
                write.reason,
                write.result_json,
                write.result_digest,
                write.artifacts_json,
                if write.replayable { 1i64 } else { 0i64 },
                self.boot_id.as_str(),
                now,
                write.expires_at_ms,
            ],
        )
        .map_err(|e| format!("写入账本失败: {e}"))?;
        // owner 心跳：只更新当前长期实例；运维只读实例不写心跳。
        if self.registers_owner {
            let _ = conn.execute(
                "UPDATE tool_ledger_owners SET last_seen_ms = ?1 WHERE owner_id = ?2",
                params![now, self.boot_id.as_str()],
            );
        }
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM tool_ledger WHERE idem_key = ?1", params![key])
            .map_err(|e| format!("删除账本条目失败: {e}"))?;
        Ok(())
    }

    fn resolve(
        &self,
        key: &str,
        resolution: LedgerResolution,
        ttl_ms: u64,
        reason: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        match resolution {
            LedgerResolution::VerifiedCompleted => {
                let value = encode_result(&verified_completed_result());
                let json = serde_json::to_string(&value).ok();
                let digest = result_digest(&value);
                let now = crate::cache::now_ms() as i64;
                let expires = now + ttl_ms as i64;
                let updated = conn
                    .execute(
                        "UPDATE tool_ledger SET state='completed', code='RESOLVED_VERIFIED', \
                         reason=?1, result_json=?2, result_digest=?3, artifacts_json='[]', \
                         replayable=1, updated_ms=?4, expires_at_ms=?5 WHERE idem_key=?6",
                        params![reason, json, digest, now, expires, key],
                    )
                    .map_err(|e| format!("resolve 为 completed 失败: {e}"))?;
                if updated == 0 {
                    return Err(format!("账本条目不存在: {key}"));
                }
                tracing::warn!(
                    target: "marguerite.tool_reliability",
                    event = "ledger_resolved",
                    idem_key = %key,
                    resolution = "verified_completed",
                    reason = %reason,
                    "账本条目已显式 resolve 为完成（合成结果阻止重放）"
                );
            }
            LedgerResolution::VerifiedNotStarted | LedgerResolution::Abandoned => {
                let deleted = conn
                    .execute("DELETE FROM tool_ledger WHERE idem_key = ?1", params![key])
                    .map_err(|e| format!("resolve 清除条目失败: {e}"))?;
                if deleted == 0 {
                    return Err(format!("账本条目不存在: {key}"));
                }
                tracing::warn!(
                    target: "marguerite.tool_reliability",
                    event = "ledger_resolved",
                    idem_key = %key,
                    resolution = if matches!(resolution, LedgerResolution::VerifiedNotStarted) {
                        "verified_not_started"
                    } else {
                        "abandoned"
                    },
                    reason = %reason,
                    "账本条目已显式 resolve 并删除"
                );
            }
        }
        Ok(())
    }

    fn list(&self, filter: &LedgerFilter, limit: usize) -> Result<Vec<LedgerEntryView>, String> {
        use rusqlite::types::Value;
        let mut sql = String::from(
            "SELECT idem_key, session, turn, tool, state, attempts, code, reason, \
             created_ms, updated_ms, artifacts_json, replayable \
             FROM tool_ledger WHERE 1=1",
        );
        let mut values: Vec<Value> = Vec::new();
        if let Some(session) = &filter.session {
            sql.push_str(" AND session = ?");
            values.push(Value::Text(session.clone()));
        }
        if let Some(turn) = &filter.turn {
            sql.push_str(" AND turn = ?");
            values.push(Value::Text(turn.clone()));
        }
        if let Some(state) = &filter.state {
            sql.push_str(" AND state = ?");
            values.push(Value::Text(state.clone()));
        }
        sql.push_str(" ORDER BY updated_ms DESC LIMIT ?");
        values.push(Value::Integer(limit as i64));
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("准备账本查询失败: {e}"))?;
        let mapped = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |row| {
                let artifacts: Vec<String> = row
                    .get::<_, Option<String>>(10)?
                    .and_then(|raw| serde_json::from_str(&raw).ok())
                    .unwrap_or_default();
                Ok(LedgerEntryView {
                    idem_key: row.get(0)?,
                    session: row.get(1)?,
                    turn: row.get(2)?,
                    tool: row.get(3)?,
                    state: row.get(4)?,
                    attempts: row
                        .get::<_, i64>(COL_ATTEMPTS)?
                        .clamp(NO_ATTEMPTS, MAX_ATTEMPTS_U8) as u8,
                    code: row.get(COL_CODE)?,
                    reason: row.get(COL_REASON)?,
                    created_ms: row.get::<_, i64>(8)?.max(0) as u64,
                    updated_ms: row.get::<_, i64>(9)?.max(0) as u64,
                    artifacts,
                    replayable: row.get::<_, i64>(11)? != 0,
                })
            })
            .map_err(|e| format!("查询账本条目失败: {e}"))?;
        mapped
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| format!("读取账本条目失败: {e}"))
    }

    /// 容量上限只驱逐最旧 `Completed`；`Started/Unknown` 永不因容量被删。
    fn trim_capacity(&self, capacity: usize) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM tool_ledger", [], |row| row.get(0))
            .map_err(|e| format!("统计账本容量失败: {e}"))?;
        let total = total.max(0) as usize;
        if total <= capacity {
            return Ok(0);
        }
        let excess = total - capacity;
        let deleted = conn
            .execute(
                "DELETE FROM tool_ledger WHERE idem_key IN (\
                 SELECT idem_key FROM tool_ledger WHERE state='completed' \
                 ORDER BY updated_ms ASC LIMIT ?1)",
                params![excess as i64],
            )
            .map_err(|e| format!("驱逐旧 Completed 失败: {e}"))?;
        let remaining = total.saturating_sub(deleted);
        if remaining > capacity {
            tracing::warn!(
                target: "marguerite.tool_reliability",
                total = remaining,
                capacity,
                "账本超过容量但剩余均为 Started/Unknown：不驱逐安全条目（需人工 resolve/归档）"
            );
        }
        Ok(deleted)
    }
}

struct StoredRow {
    state: String,
    attempts: i64,
    code: Option<String>,
    reason: Option<String>,
    result_json: Option<String>,
    result_digest: Option<String>,
    artifacts_json: Option<String>,
    replayable: i64,
    updated_ms: i64,
    expires_at_ms: Option<i64>,
}

impl StoredRow {
    fn into_entry(self) -> Option<LedgerEntry> {
        let attempts = self.attempts.clamp(NO_ATTEMPTS, MAX_ATTEMPTS_U8) as u8;
        let at_ms = self.updated_ms.max(0) as u64;
        match self.state.as_str() {
            "started" => Some(LedgerEntry::Started { at_ms, attempts }),
            "unknown" => Some(LedgerEntry::Unknown {
                at_ms,
                attempts,
                code: self.code.unwrap_or_else(|| "UNKNOWN".to_string()),
                reason: self.reason.unwrap_or_default(),
            }),
            "completed" => {
                let artifacts: Vec<String> = self
                    .artifacts_json
                    .as_deref()
                    .and_then(|raw| serde_json::from_str(raw).ok())
                    .unwrap_or_default();
                let digest = self.result_digest.unwrap_or_default();
                let (result, replayable) = match self.result_json {
                    Some(raw) if self.replayable != 0 => match serde_json::from_str(&raw) {
                        Ok(value) => match decode_result(&value) {
                            Some(result) => (result, true),
                            None => (unreplayable_result(&digest, &artifacts), false),
                        },
                        Err(_) => (unreplayable_result(&digest, &artifacts), false),
                    },
                    _ => (unreplayable_result(&digest, &artifacts), false),
                };
                Some(LedgerEntry::Completed {
                    at_ms,
                    attempts,
                    result,
                    artifacts,
                    replayable,
                })
            }
            _ => None,
        }
    }
}

struct LedgerWrite<'a> {
    context: LedgerContext<'a>,
    state: &'a str,
    attempts: u8,
    code: Option<&'a str>,
    reason: Option<&'a str>,
    result_json: Option<&'a str>,
    result_digest: Option<&'a str>,
    artifacts_json: Option<&'a str>,
    replayable: bool,
    expires_at_ms: Option<i64>,
}

fn encode_result(result: &ToolResult) -> serde_json::Value {
    match result {
        ToolResult::Success { data, metadata } => {
            serde_json::json!({"kind": "success", "data": data, "metadata": metadata})
        }
        ToolResult::Error { message, code } => {
            serde_json::json!({"kind": "error", "message": message, "code": code})
        }
        ToolResult::Timeout {
            tool_name,
            duration,
        } => serde_json::json!({
            "kind": "timeout",
            "tool_name": tool_name,
            "duration_ms": duration.as_millis() as u64,
        }),
    }
}

fn decode_result(value: &serde_json::Value) -> Option<ToolResult> {
    match value.get("kind")?.as_str()? {
        "success" => Some(ToolResult::Success {
            data: value.get("data")?.as_str()?.to_string(),
            metadata: serde_json::from_value(value.get("metadata")?.clone()).ok()?,
        }),
        "error" => Some(ToolResult::Error {
            message: value.get("message")?.as_str()?.to_string(),
            code: value.get("code")?.as_str()?.to_string(),
        }),
        "timeout" => Some(ToolResult::Timeout {
            tool_name: value.get("tool_name")?.as_str()?.to_string(),
            duration: Duration::from_millis(value.get("duration_ms")?.as_u64()?),
        }),
        _ => None,
    }
}

fn result_digest(value: &serde_json::Value) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    format!("{:x}", hasher.finalize())
}

fn persisted_result_parts(result: &ToolResult) -> (Option<String>, String, bool) {
    let value = encode_result(result);
    let json = serde_json::to_string(&value).ok();
    let bytes = json.as_deref().map(str::len).unwrap_or(usize::MAX);
    if bytes <= MAX_PERSISTED_RESULT_BYTES {
        (json, result_digest(&value), true)
    } else {
        (None, result_digest(&value), false)
    }
}

fn verified_completed_result() -> ToolResult {
    ToolResult::Success {
        data: "已人工核验为完成；原始结果未保留（账本 resolve）".to_string(),
        metadata: HashMap::new(),
    }
}

fn unreplayable_result(digest: &str, artifacts: &[String]) -> ToolResult {
    ToolResult::Error {
        code: OUTCOME_UNKNOWN_CODE.to_string(),
        message: format!(
            "账本记录已完成，但结果超过 {MAX_PERSISTED_RESULT_BYTES} 字节未持久化\
             （digest={digest}）；产物: {}；需先核验/重新获取，勿盲目重放",
            artifacts.join(", ")
        ),
    }
}

impl IdempotencyLedger {
    fn new(
        ttl: Duration,
        capacity: usize,
        path: Option<PathBuf>,
        archive_max_bytes: u64,
        archive_keep: usize,
        registers_owner: bool,
    ) -> Self {
        Self::new_with_identity(
            ttl,
            capacity,
            path,
            archive_max_bytes,
            archive_keep,
            registers_owner,
            process_boot_id().to_string(),
        )
    }

    fn new_with_identity(
        ttl: Duration,
        capacity: usize,
        path: Option<PathBuf>,
        archive_max_bytes: u64,
        archive_keep: usize,
        registers_owner: bool,
        boot_id: String,
    ) -> Self {
        let ttl_ms = ttl.as_millis() as u64;
        let capacity = capacity.max(1);
        let backend = match path {
            None => LedgerBackend::Memory,
            Some(path) => match LedgerStore::open_with_identity(
                &path,
                archive_max_bytes,
                archive_keep,
                registers_owner,
                boot_id,
            ) {
                Ok(store) => match store.startup_maintenance(capacity) {
                    Ok(report) => {
                        if report.promoted > 0 {
                            tracing::warn!(
                                target: "marguerite.tool_reliability",
                                event = RESTART_PROMOTED_EVENT,
                                promoted = report.promoted,
                                path = %path.display(),
                                "进程重启：遗留 started 已提升为 unknown；写类重放前需外部核验"
                            );
                        }
                        tracing::info!(
                            target: "marguerite.tool_reliability",
                            path = %path.display(),
                            deleted_completed = report.sweep.deleted_completed,
                            archived_safety = report.sweep.archived_safety,
                            evicted_completed = report.sweep.evicted_completed,
                            "工具副作用账本已打开（SQLite WAL）"
                        );
                        LedgerBackend::Sqlite(store)
                    }
                    Err(error) => {
                        tracing::warn!(
                            target: "marguerite.tool_reliability",
                            path = %path.display(),
                            error = %error,
                            "账本启动维护失败：非幂等写将 fail-closed"
                        );
                        LedgerBackend::Broken { error }
                    }
                },
                Err(error) => {
                    tracing::warn!(
                        target: "marguerite.tool_reliability",
                        path = %path.display(),
                        error = %error,
                        "tool-ledger.db 打不开：非幂等写将 fail-closed"
                    );
                    LedgerBackend::Broken { error }
                }
            },
        };
        Self {
            backend: Mutex::new(backend),
            mem: Mutex::new(LedgerInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
            }),
            ttl_ms,
            capacity,
        }
    }

    fn unavailable(&self) -> Option<String> {
        match &*self.backend.lock().unwrap_or_else(|e| e.into_inner()) {
            LedgerBackend::Broken { error } => Some(error.clone()),
            _ => None,
        }
    }

    fn mark_broken(&self, error: String) {
        let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(&*guard, LedgerBackend::Broken { .. }) {
            tracing::warn!(
                target: "marguerite.tool_reliability",
                error = %error,
                "账本不可用：非幂等写将 fail-closed"
            );
        }
        *guard = LedgerBackend::Broken { error };
    }

    fn lookup(&self, key: &str) -> Option<LedgerEntry> {
        let outcome = {
            let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &mut *guard {
                LedgerBackend::Memory => Ok(self.mem_lookup(key)),
                LedgerBackend::Sqlite(store) => store.get(key),
                LedgerBackend::Broken { .. } => Ok(None),
            }
        };
        match outcome {
            Ok(entry) => entry,
            Err(error) => {
                self.mark_broken(error);
                None
            }
        }
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        let outcome = {
            let guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &*guard {
                LedgerBackend::Memory => {
                    self.mem_remove(key);
                    return Ok(());
                }
                LedgerBackend::Sqlite(store) => store.remove(key),
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        if let Err(error) = &outcome {
            self.mark_broken(error.clone());
        }
        outcome
    }

    fn begin(&self, ctx: &LedgerContext<'_>, attempts: u8) -> Result<(), String> {
        let outcome = {
            let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &mut *guard {
                LedgerBackend::Memory => {
                    self.mem_begin(ctx, attempts);
                    Ok(())
                }
                LedgerBackend::Sqlite(store) => {
                    let write = LedgerWrite {
                        context: *ctx,
                        state: "started",
                        attempts,
                        code: None,
                        reason: None,
                        result_json: None,
                        result_digest: None,
                        artifacts_json: None,
                        replayable: false,
                        expires_at_ms: None,
                    };
                    store
                        .write(&write)
                        .and_then(|()| store.trim_capacity(self.capacity).map(|_| ()))
                }
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        if let Err(error) = &outcome {
            self.mark_broken(error.clone());
        }
        outcome
    }

    fn complete(
        &self,
        ctx: &LedgerContext<'_>,
        attempts: u8,
        result: &ToolResult,
        artifacts: &[String],
    ) -> Result<(), String> {
        let (result_json, digest, replayable) = persisted_result_parts(result);
        let artifacts_json = serde_json::to_string(artifacts).ok();
        let expires_at_ms = Some(crate::cache::now_ms() as i64 + self.ttl_ms as i64);
        let outcome = {
            let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &mut *guard {
                LedgerBackend::Memory => {
                    self.mem_complete(ctx, attempts, result, artifacts);
                    Ok(())
                }
                LedgerBackend::Sqlite(store) => {
                    let write = LedgerWrite {
                        context: *ctx,
                        state: "completed",
                        attempts,
                        code: None,
                        reason: None,
                        result_json: result_json.as_deref(),
                        result_digest: Some(digest.as_str()),
                        artifacts_json: artifacts_json.as_deref(),
                        replayable,
                        expires_at_ms,
                    };
                    store
                        .write(&write)
                        .and_then(|()| store.trim_capacity(self.capacity).map(|_| ()))
                }
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        if let Err(error) = &outcome {
            self.mark_broken(error.clone());
        }
        outcome
    }

    fn unknown(
        &self,
        ctx: &LedgerContext<'_>,
        attempts: u8,
        code: &str,
        reason: &str,
    ) -> Result<(), String> {
        tracing::warn!(
            target: "marguerite.tool_reliability",
            idem_key = %ctx.key,
            attempts,
            code = %code,
            "写类工具结局未知：重启后需外部核验，勿静默重放"
        );
        let outcome = {
            let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &mut *guard {
                LedgerBackend::Memory => {
                    self.mem_unknown(ctx, attempts, code, reason);
                    Ok(())
                }
                LedgerBackend::Sqlite(store) => {
                    let write = LedgerWrite {
                        context: *ctx,
                        state: "unknown",
                        attempts,
                        code: Some(code),
                        reason: Some(reason),
                        result_json: None,
                        result_digest: None,
                        artifacts_json: None,
                        replayable: false,
                        expires_at_ms: None,
                    };
                    store
                        .write(&write)
                        .and_then(|()| store.trim_capacity(self.capacity).map(|_| ()))
                }
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        if let Err(error) = &outcome {
            self.mark_broken(error.clone());
        }
        outcome
    }

    fn resolve(
        &self,
        key: &str,
        resolution: LedgerResolution,
        ttl_ms: u64,
        reason: &str,
    ) -> Result<(), String> {
        let outcome = {
            let mut guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &mut *guard {
                LedgerBackend::Memory => {
                    let exists = self
                        .mem
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .entries
                        .contains_key(key);
                    if !exists {
                        Err(format!("账本条目不存在: {key}"))
                    } else {
                        match resolution {
                            LedgerResolution::VerifiedCompleted => {
                                self.mem_resolve_completed(key, reason)
                            }
                            LedgerResolution::VerifiedNotStarted | LedgerResolution::Abandoned => {
                                self.mem_remove(key);
                            }
                        }
                        tracing::warn!(
                            target: "marguerite.tool_reliability",
                            event = "ledger_resolved",
                            idem_key = %key,
                            reason = %reason,
                            "内存账本条目已显式 resolve"
                        );
                        Ok(())
                    }
                }
                LedgerBackend::Sqlite(store) => store.resolve(key, resolution, ttl_ms, reason),
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        // resolve 的「条目不存在」是业务错误，不是 DB 损坏：绝不能因此把账本
        // 标成 Broken（否则一次误点 key 就会让后续非幂等写全部 fail-closed）。
        outcome
    }

    fn list(&self, filter: &LedgerFilter, limit: usize) -> Result<Vec<LedgerEntryView>, String> {
        let outcome = {
            let guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            match &*guard {
                LedgerBackend::Memory => Ok(self.mem_list(filter, limit)),
                LedgerBackend::Sqlite(store) => store.list(filter, limit),
                LedgerBackend::Broken { error } => Err(error.clone()),
            }
        };
        if let Err(error) = &outcome {
            self.mark_broken(error.clone());
        }
        outcome
    }

    fn mem_list(&self, filter: &LedgerFilter, limit: usize) -> Vec<LedgerEntryView> {
        // 内存模式不保存 session/turn/tool 元数据（仅测试/DI）；带这些过滤条件时诚实返回空。
        if filter.session.is_some() || filter.turn.is_some() {
            return Vec::new();
        }
        let guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<LedgerEntryView> = guard
            .entries
            .iter()
            .filter(|(_, entry)| {
                filter
                    .state
                    .as_deref()
                    .map(|state| state == entry.state_str())
                    .unwrap_or(true)
            })
            .map(|(key, entry)| {
                let (code, reason, artifacts, replayable) = match entry {
                    LedgerEntry::Started { .. } => (None, None, Vec::new(), false),
                    LedgerEntry::Unknown { code, reason, .. } => {
                        (Some(code.clone()), Some(reason.clone()), Vec::new(), false)
                    }
                    LedgerEntry::Completed {
                        artifacts,
                        replayable,
                        ..
                    } => (None, None, artifacts.clone(), *replayable),
                };
                LedgerEntryView {
                    idem_key: key.clone(),
                    session: None,
                    turn: None,
                    tool: String::new(),
                    state: entry.state_str().to_string(),
                    attempts: entry.attempts(),
                    code,
                    reason,
                    created_ms: entry.at_ms(),
                    updated_ms: entry.at_ms(),
                    artifacts,
                    replayable,
                }
            })
            .collect();
        out.sort_by_key(|entry| std::cmp::Reverse(entry.updated_ms));
        out.truncate(limit);
        out
    }

    #[cfg(test)]
    fn sweep_at_for_tests(&self, now: u64) -> Result<SweepReport, String> {
        let guard = self.backend.lock().unwrap_or_else(|e| e.into_inner());
        match &*guard {
            LedgerBackend::Sqlite(store) => store.sweep_at(now, self.capacity),
            _ => Ok(SweepReport::default()),
        }
    }

    fn mem_lookup(&self, key: &str) -> Option<LedgerEntry> {
        let now = crate::cache::now_ms();
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let expired = guard
            .entries
            .get(key)
            .map(|entry| {
                matches!(entry, LedgerEntry::Completed { .. })
                    && self.ttl_ms > 0
                    && now.saturating_sub(entry.at_ms()) > self.ttl_ms
            })
            .unwrap_or(false);
        if expired {
            guard.entries.remove(key);
            MEMORY_LEDGER_ENTRIES.fetch_sub(1, Ordering::Relaxed);
            if let Some(pos) = guard.order.iter().position(|k| k == key) {
                guard.order.remove(pos);
            }
            return None;
        }
        guard.entries.get(key).cloned()
    }

    fn mem_remove(&self, key: &str) {
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        if guard.entries.remove(key).is_some() {
            MEMORY_LEDGER_ENTRIES.fetch_sub(1, Ordering::Relaxed);
        }
        if let Some(pos) = guard.order.iter().position(|k| k == key) {
            guard.order.remove(pos);
        }
    }

    fn mem_begin(&self, ctx: &LedgerContext<'_>, attempts: u8) {
        tracing::debug!(
            target: "marguerite.tool_reliability",
            idem_key = %ctx.key,
            attempts,
            "{PROCESS_LOCAL_LEDGER_NOTICE}"
        );
        let now = crate::cache::now_ms();
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let is_new = !guard.entries.contains_key(ctx.key);
        if is_new {
            guard.order.push_back(ctx.key.to_string());
        }
        guard.entries.insert(
            ctx.key.to_string(),
            LedgerEntry::Started {
                at_ms: now,
                attempts,
            },
        );
        if is_new {
            MEMORY_LEDGER_ENTRIES.fetch_add(1, Ordering::Relaxed);
        }
        self.mem_evict_locked(&mut guard);
    }

    fn mem_complete(
        &self,
        ctx: &LedgerContext<'_>,
        attempts: u8,
        result: &ToolResult,
        artifacts: &[String],
    ) {
        let now = crate::cache::now_ms();
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let is_new = !guard.entries.contains_key(ctx.key);
        if is_new {
            guard.order.push_back(ctx.key.to_string());
        }
        guard.entries.insert(
            ctx.key.to_string(),
            LedgerEntry::Completed {
                at_ms: now,
                attempts,
                result: result.clone(),
                artifacts: artifacts.to_vec(),
                replayable: true,
            },
        );
        if is_new {
            MEMORY_LEDGER_ENTRIES.fetch_add(1, Ordering::Relaxed);
        }
        self.mem_evict_locked(&mut guard);
    }

    fn mem_unknown(&self, ctx: &LedgerContext<'_>, attempts: u8, code: &str, reason: &str) {
        let now = crate::cache::now_ms();
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let is_new = !guard.entries.contains_key(ctx.key);
        if is_new {
            guard.order.push_back(ctx.key.to_string());
        }
        guard.entries.insert(
            ctx.key.to_string(),
            LedgerEntry::Unknown {
                at_ms: now,
                attempts,
                code: code.to_string(),
                reason: reason.to_string(),
            },
        );
        if is_new {
            MEMORY_LEDGER_ENTRIES.fetch_add(1, Ordering::Relaxed);
        }
        self.mem_evict_locked(&mut guard);
    }

    fn mem_resolve_completed(&self, key: &str, reason: &str) {
        let now = crate::cache::now_ms();
        let mut guard = self.mem.lock().unwrap_or_else(|e| e.into_inner());
        let attempts = guard
            .entries
            .get(key)
            .map(LedgerEntry::attempts)
            .unwrap_or(1);
        let is_new = !guard.entries.contains_key(key);
        if is_new {
            guard.order.push_back(key.to_string());
        }
        guard.entries.insert(
            key.to_string(),
            LedgerEntry::Completed {
                at_ms: now,
                attempts,
                result: ToolResult::Success {
                    data: format!("已人工核验为完成：{reason}；原始结果未保留（账本 resolve）"),
                    metadata: HashMap::new(),
                },
                artifacts: Vec::new(),
                replayable: true,
            },
        );
        if is_new {
            MEMORY_LEDGER_ENTRIES.fetch_add(1, Ordering::Relaxed);
        }
        self.mem_evict_locked(&mut guard);
    }

    /// 内存后端当前条目数（LS-04：单测断言条目 ≤ 上限；SQLite 后端恒为 0）。
    /// 仅测试可见：生产计数走 `ledger_observability_snapshot` 的进程级原子量。
    #[cfg(test)]
    pub(crate) fn memory_entry_count(&self) -> usize {
        self.mem
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .len()
    }

    /// 内存模式：只驱逐 `Completed`；`Started/Unknown` 是安全条目，宁可超容也不删。
    fn mem_evict_locked(&self, guard: &mut LedgerInner) {
        while guard.order.len() > self.capacity {
            let completed_pos = guard.order.iter().position(|key| {
                matches!(guard.entries.get(key), Some(LedgerEntry::Completed { .. }))
            });
            match completed_pos {
                Some(pos) => {
                    if let Some(key) = guard.order.remove(pos) {
                        if guard.entries.remove(&key).is_some() {
                            MEMORY_LEDGER_ENTRIES.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                }
                None => {
                    tracing::warn!(
                        target: "marguerite.tool_reliability",
                        capacity = self.capacity,
                        "内存账本超过容量且全部为 Started/Unknown：不驱逐安全条目"
                    );
                    break;
                }
            }
        }
    }
}

/// 账本实例销毁时，把其内存后端仍驻留的条目归还进程级计数（防 doctor 虚报）。
impl Drop for IdempotencyLedger {
    fn drop(&mut self) {
        let remaining = self
            .mem
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .len() as i64;
        if remaining > 0 {
            MEMORY_LEDGER_ENTRIES.fetch_sub(remaining, Ordering::Relaxed);
        }
    }
}

/// 结构化可观测事件类型（重试 / 幂等命中 / 未知结局等行为变化都从这里出来）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReliabilityEventKind {
    RetryScheduled,
    IdempotencyHit,
    OutcomeUnknown,
    PolicyRefusalSuppressed,
    TimedOut,
    AbortedBeforeDispatch,
}

impl ReliabilityEventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RetryScheduled => "retry_scheduled",
            Self::IdempotencyHit => "idempotency_hit",
            Self::OutcomeUnknown => "outcome_unknown",
            Self::PolicyRefusalSuppressed => "policy_refusal_suppressed",
            Self::TimedOut => "tool_timeout",
            Self::AbortedBeforeDispatch => "aborted_before_dispatch",
        }
    }
}

/// 可观测事件（内存环形缓冲 + tracing 同步输出）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReliabilityEvent {
    pub kind: ReliabilityEventKind,
    pub tool: String,
    pub idem_key: String,
    pub session: Option<String>,
    pub turn: Option<String>,
    pub attempt: u8,
    pub code: Option<String>,
    pub retryable: bool,
    pub side_effect: SideEffectClass,
    pub detail: String,
}

impl ReliabilityEvent {
    fn emit(&self) {
        tracing::info!(
            target: "marguerite.tool_reliability",
            event = self.kind.as_str(),
            tool = %self.tool,
            idem_key = %self.idem_key,
            session = self.session.as_deref().unwrap_or(""),
            turn = self.turn.as_deref().unwrap_or(""),
            attempt = self.attempt,
            code = self.code.as_deref().unwrap_or(""),
            retryable = self.retryable,
            side_effect = self.side_effect.as_str(),
            detail = %self.detail,
            "工具失败防线事件"
        );
        // 网关已注册总线时同步广播为结构化状态事件（CLI / 测试无总线则 no-op）。
        if let Some(bus) = crate::events::global_bus() {
            let payload = serde_json::json!({
                "event": "tool.reliability",
                "kind": self.kind.as_str(),
                "tool": self.tool.as_str(),
                "idem_key": self.idem_key.as_str(),
                "attempt": self.attempt,
                "code": self.code.as_deref(),
                "retryable": self.retryable,
                "side_effect": self.side_effect.as_str(),
                "detail": self.detail.as_str(),
                "turn": self.turn.as_deref(),
            });
            bus.publish(crate::events::Envelope::new(
                crate::events::EventType::Status,
                // status-kind: retry_scheduled,idempotency_hit,outcome_unknown,policy_refusal_suppressed,tool_timeout,aborted_before_dispatch
                payload,
                self.session.clone().unwrap_or_default(),
            ));
        }
    }
}

const MAX_EVENTS: usize = 128;

/// 工具失败防线配置。
#[derive(Debug, Clone)]
pub struct ReliabilityConfig {
    /// 分级重试 + 幂等账本总开关（`MARGUERITE_FEATURE_FAILURE_POLICY`）。
    pub enabled: bool,
    /// 超时策略开关（`MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY`）。
    pub timeout_enabled: bool,
    /// 全局超时上限（`None` = 不钳制）。
    pub timeout_policy: TimeoutPolicy,
    /// 工具声明预算（只声明确定性长任务；普通工具原样放行）。
    pub declared_timeouts: HashMap<String, ToolTimeout>,
    /// 重试退避。
    pub retry_backoff: Duration,
    /// `Completed` 的复用窗口（`Started/Unknown` 不受此约束）。
    pub ledger_ttl: Duration,
    /// 账本容量上限（只驱逐 `Completed`，`Started/Unknown` 不参与）。
    pub ledger_capacity: usize,
    /// SQLite 账本路径。`None` = 内存模式（测试/未启用）；生产在启用时使用
    /// `config_dir()/tool-ledger.db`。
    pub ledger_path: Option<PathBuf>,
    /// 归档文件滚动阈值（默认 32MB）。
    pub ledger_archive_max_bytes: u64,
    /// 归档滚动后保留的旧文件个数（默认 5）。
    pub ledger_archive_keep: usize,
}

impl Default for ReliabilityConfig {
    /// 全部关闭的确定性基座（测试与「显式构造」使用；生产走 [`Self::from_env`]）。
    fn default() -> Self {
        Self {
            enabled: false,
            timeout_enabled: false,
            timeout_policy: TimeoutPolicy { max_ms: None },
            declared_timeouts: HashMap::new(),
            retry_backoff: Duration::from_millis(200),
            ledger_ttl: Duration::from_secs(600),
            ledger_capacity: 10_000,
            ledger_path: None,
            ledger_archive_max_bytes: DEFAULT_LEDGER_ARCHIVE_MAX_BYTES,
            ledger_archive_keep: DEFAULT_LEDGER_ARCHIVE_KEEP,
        }
    }
}

impl ReliabilityConfig {
    /// 从环境变量读取（默认全关）。
    pub fn from_env() -> Self {
        let enabled = crate::model::failure_policy::feature_enabled();
        let mut cfg = Self {
            enabled,
            timeout_enabled: timeout_policy::feature_enabled(),
            timeout_policy: TimeoutPolicy {
                max_ms: env_u64("MARGUERITE_TOOL_TIMEOUT_MAX_MS"),
            },
            retry_backoff: Duration::from_millis(
                env_u64("MARGUERITE_TOOL_RETRY_BACKOFF_MS").unwrap_or(200),
            ),
            ledger_ttl: Duration::from_secs(24 * 60 * 60),
            ledger_capacity: 10_000,
            ledger_path: enabled.then(ledger_db_path),
            ledger_archive_max_bytes: env_u64(LEDGER_ARCHIVE_MAX_ENV)
                .unwrap_or(DEFAULT_LEDGER_ARCHIVE_MAX_BYTES),
            ledger_archive_keep: env_u64(LEDGER_ARCHIVE_KEEP_ENV)
                .map(|value| (value as usize).max(1))
                .unwrap_or(DEFAULT_LEDGER_ARCHIVE_KEEP),
            ..Self::default()
        };
        cfg.declared_timeouts = default_declared_timeouts();
        cfg
    }
}

/// 生产账本路径：`config_dir()/tool-ledger.db`。
pub fn ledger_db_path() -> PathBuf {
    crate::persistence::config::Config::config_dir().join("tool-ledger.db")
}

/// 只声明「确定性长任务」的预算；普通工具不声明 → 原样放行
/// （与 [`timeout_policy`] 的「未声明不受策略保护」约定一致）。
fn default_declared_timeouts() -> HashMap<String, ToolTimeout> {
    const LONG_TASKS: &[&str] = &[
        "media",
        "blender",
        "office_automation",
        "image_generate",
        "video_generate",
        "code_video",
        "web_video",
        "manim_video",
        "audio_transcribe",
        "audio_speak",
        "auto_replay",
    ];
    LONG_TASKS
        .iter()
        .map(|name| {
            (
                (*name).to_string(),
                ToolTimeout {
                    declared_ms: Some(default_timeout_for(name).as_millis() as u64),
                },
            )
        })
        .collect()
}

fn env_u64(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
}

/// 内存模式账本的显式告知（生产启用时走 SQLite，不触发本条）。
pub const PROCESS_LOCAL_LEDGER_NOTICE: &str =
    "副作用账本为内存模式：重启后 Started/Unknown 不保留；写类工具重放前必须核验外部状态";

/// 工具失败防线实例（进程级共享或按注册表注入）。
pub struct ToolReliability {
    cfg: ReliabilityConfig,
    ledger: IdempotencyLedger,
    events: Mutex<VecDeque<ReliabilityEvent>>,
}

impl ToolReliability {
    pub fn new(cfg: ReliabilityConfig) -> Self {
        Self::with_owner_registration(cfg, true)
    }

    fn with_owner_registration(cfg: ReliabilityConfig, registers_owner: bool) -> Self {
        Self::with_identity(cfg, registers_owner, None)
    }

    /// `boot_id` 仅供测试模拟「另一个进程」；生产身份一律用 [`process_boot_id`]。
    fn with_identity(
        cfg: ReliabilityConfig,
        registers_owner: bool,
        boot_id: Option<String>,
    ) -> Self {
        let ledger_path = if cfg.enabled {
            cfg.ledger_path.clone()
        } else {
            None
        };
        let ledger = match boot_id {
            Some(boot_id) => IdempotencyLedger::new_with_identity(
                cfg.ledger_ttl,
                cfg.ledger_capacity,
                ledger_path,
                cfg.ledger_archive_max_bytes,
                cfg.ledger_archive_keep,
                registers_owner,
                boot_id,
            ),
            None => IdempotencyLedger::new(
                cfg.ledger_ttl,
                cfg.ledger_capacity,
                ledger_path,
                cfg.ledger_archive_max_bytes,
                cfg.ledger_archive_keep,
                registers_owner,
            ),
        };
        Self {
            cfg,
            ledger,
            events: Mutex::new(VecDeque::new()),
        }
    }

    pub fn from_env() -> Self {
        let rel = Self::new(ReliabilityConfig::from_env());
        if rel.cfg.enabled && rel.cfg.ledger_path.is_none() {
            // 未配置持久化路径（测试/DI）时才会走到这里；生产 `from_env` 总是给路径。
            tracing::warn!(
                target: "marguerite.tool_reliability",
                "{PROCESS_LOCAL_LEDGER_NOTICE}"
            );
        }
        rel
    }

    pub fn config(&self) -> &ReliabilityConfig {
        &self.cfg
    }

    /// 显式 resolve 一条 `Started/Unknown` 账本（除 30 天归档外的唯一清理路径）。
    ///
    /// `VerifiedCompleted` 会写入一个**合成成功结果**（原始结果未保留），
    /// 从而阻止后续同参调用再次产生副作用；`VerifiedNotStarted` / `Abandoned`
    /// 会删除条目，让下一次调用按新调用处理。
    pub fn resolve_ledger_entry(
        &self,
        key: &str,
        resolution: LedgerResolution,
        reason: &str,
    ) -> Result<(), String> {
        if reason.trim().is_empty() {
            return Err("resolve 必须提供非空 reason".to_string());
        }
        self.ledger.resolve(
            key,
            resolution,
            self.cfg.ledger_ttl.as_millis() as u64,
            reason.trim(),
        )
    }

    /// 列表（供网关 `tools.ledger.list` / CLI `ledger list`）。
    pub fn list_ledger_entries(
        &self,
        filter: &LedgerFilter,
        limit: usize,
    ) -> Result<Vec<LedgerEntryView>, String> {
        let invalid_state = filter
            .state
            .as_deref()
            .filter(|state| !matches!(*state, "started" | "unknown" | "completed"));
        if let Some(state) = invalid_state {
            return Err(format!(
                "非法 state: {state}（只允许 started / unknown / completed）"
            ));
        }
        self.ledger.list(filter, limit.clamp(1, 500))
    }

    /// 事件快照（测试与诊断用；不消费缓冲）。
    pub fn events(&self) -> Vec<ReliabilityEvent> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// 取出并清空事件缓冲（可观测性出口）。
    pub fn drain_events(&self) -> Vec<ReliabilityEvent> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect()
    }

    fn emit(&self, event: ReliabilityEvent) {
        event.emit();
        let mut g = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() >= MAX_EVENTS {
            g.pop_front();
        }
        g.push_back(event);
    }

    /// 解析某工具本次调用的 deadline（未启用 / 未声明 → `None`）。
    fn deadline_for(&self, tool: &str) -> Option<Duration> {
        if !self.cfg.timeout_enabled {
            return None;
        }
        let declared = self
            .cfg
            .declared_timeouts
            .get(tool)
            .copied()
            .unwrap_or_default();
        self.cfg
            .timeout_policy
            .resolve(declared)
            .map(|resolved| Duration::from_millis(resolved.effective_ms))
    }

    fn can_retry(&self, plan: &FailurePlan, semantics: ToolSemantics, attempt: u8) -> bool {
        self.cfg.enabled
            && plan.allows_automatic_retry()
            && semantics.allows_retry()
            && attempt <= plan.max_retries
    }

    fn markers(
        &self,
        kind: FailureKind,
        plan: &FailurePlan,
        attempts: u8,
        semantics: ToolSemantics,
        code_override: Option<&str>,
    ) -> FailureMarkers {
        let max_retries =
            if self.cfg.enabled && plan.allows_automatic_retry() && semantics.allows_retry() {
                plan.max_retries
            } else {
                0
            };
        FailureMarkers {
            code: code_override.unwrap_or_else(|| kind.code()).to_string(),
            retryable: max_retries > 0,
            max_retries,
            attempts,
            read_only: semantics.is_read_only(),
            idempotent: semantics.is_idempotent(),
        }
    }

    /// 账本不可用时的非幂等写 fail-closed：**不派发**，返回 TOOL_OUTCOME_UNKNOWN。
    fn fail_closed_result(
        &self,
        tool: &str,
        key: &str,
        scope: &ToolExecutionScope,
        semantics: ToolSemantics,
        attempts: u8,
        error: &str,
    ) -> ToolResult {
        let markers = FailureMarkers {
            code: OUTCOME_UNKNOWN_CODE.to_string(),
            retryable: false,
            max_retries: 0,
            attempts,
            read_only: false,
            idempotent: semantics.is_idempotent(),
        };
        self.emit(ReliabilityEvent {
            kind: ReliabilityEventKind::OutcomeUnknown,
            tool: tool.to_string(),
            idem_key: key.to_string(),
            session: scope.session.clone(),
            turn: scope.turn.clone(),
            attempt: attempts,
            code: Some(OUTCOME_UNKNOWN_CODE.to_string()),
            retryable: false,
            side_effect: semantics.side_effect,
            detail: format!("副作用账本不可用（{error}）；非幂等写 fail-closed，未派发"),
        });
        ToolResult::Error {
            code: OUTCOME_UNKNOWN_CODE.to_string(),
            message: format!(
                "工具 '{tool}' 未执行：副作用账本不可用（{error}）；\
                 非幂等写按 fail-closed 拦截，需修复 tool-ledger.db 或人工核验。{}",
                markers.model_text()
            ),
        }
    }

    /// 内层实际生效的预算（未启用超时策略 / 未声明 → `None`）。
    pub fn effective_inner_budget(&self, tool: &str) -> Option<Duration> {
        if !self.cfg.timeout_enabled {
            return None;
        }
        let declared = self
            .cfg
            .declared_timeouts
            .get(tool)
            .copied()
            .unwrap_or_default();
        self.cfg
            .timeout_policy
            .resolve(declared)
            .map(|resolved| Duration::from_millis(resolved.effective_ms))
    }

    /// 外层兜底预算：`max(调用方预算, 内层预算 + max(10%, 250ms))`。
    ///
    /// 外层 `tokio::time::timeout` 只作为最后一道防挂起，让内层先触发（含重试与退避）。
    /// 若调用方显式给了 timeout（模型 `timeout_sec` / `with_timeout`），原样尊重，
    /// 不额外加余量——那是用户/模型的硬上限。
    pub fn outer_guard_budget(&self, tool: &str, requested: Duration, explicit: bool) -> Duration {
        if explicit {
            return requested;
        }
        let Some(inner) = self.effective_inner_budget(tool) else {
            return requested;
        };
        let margin = std::cmp::max(inner.mul_f64(0.10), Duration::from_millis(250));
        std::cmp::max(requested, inner + margin)
    }

    /// 执行一次工具调用（带超时策略、分级重试、幂等账本与结构化事件）。
    ///
    /// `exec` 会在每一次尝试时重新调用；调用方负责把「查找工具 + 执行」封装进去。
    /// 两个开关都关时只调用一次 `exec`，行为与接线前一致。
    pub async fn execute_with_policy<F, Fut>(
        &self,
        tool: &str,
        args: &HashMap<String, String>,
        scope: &ToolExecutionScope,
        mut exec: F,
    ) -> Result<ToolResult>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<ToolResult>>,
    {
        if !self.cfg.enabled && !self.cfg.timeout_enabled {
            return exec().await;
        }

        let semantics = classify_tool(tool);
        let key = idempotency_key(scope, tool, args);
        let uses_ledger = self.cfg.enabled && semantics.uses_ledger();
        let ledger_ctx = LedgerContext {
            key: &key,
            tool,
            session: scope.session.as_deref(),
            turn: scope.turn.as_deref(),
        };
        // DB 打不开/损坏：非幂等写 fail-closed（宁拦住让人核验，不静默放行）。
        if uses_ledger && !semantics.is_idempotent() {
            if let Some(error) = self.ledger.unavailable() {
                return Ok(self.fail_closed_result(tool, &key, scope, semantics, 0, &error));
            }
        }
        let deadline = self.deadline_for(tool);
        // 重试共享同一个声明预算：退避用完预算后不再派发，避免「每次尝试都重置
        // deadline」把 N 次重试放大成 N 倍超时窗口。
        let overall_deadline = deadline.map(|budget| std::time::Instant::now() + budget);

        // 重试前查账本：命中「已完成」直接复用；命中「已开始/未知」时，
        // 只有只读或幂等操作才允许继续（重放安全），非幂等写一律要求先核验。
        if uses_ledger {
            if let Some(entry) = self.ledger.lookup(&key) {
                if let LedgerEntry::Completed {
                    attempts,
                    result,
                    artifacts,
                    replayable,
                    ..
                } = &entry
                {
                    // 结果超 64KB 未持久化：状态已完成但结果不可复用，只能要求核验。
                    if !*replayable {
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::OutcomeUnknown,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: *attempts,
                            code: Some(OUTCOME_UNKNOWN_CODE.to_string()),
                            retryable: false,
                            side_effect: semantics.side_effect,
                            detail: "账本记录已完成，但结果超 64KB 未持久化；需核验/重新获取"
                                .to_string(),
                        });
                        return Ok(result.clone());
                    }
                    // 非幂等写：只有能证明「同一回合」时才允许复用。
                    // 回合上下文缺失（聊天路径只有 session task-local）时按新回合处理，
                    // 避免把上一回合的命令结果当成这一回合的结果返回。
                    if !semantics.is_idempotent() && scope.turn.is_none() {
                        if let Err(error) = self.ledger.remove(&key) {
                            return Ok(
                                self.fail_closed_result(tool, &key, scope, semantics, 0, &error)
                            );
                        }
                    } else {
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::IdempotencyHit,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: *attempts,
                            code: Some("LEDGER_COMPLETED".to_string()),
                            retryable: false,
                            side_effect: semantics.side_effect,
                            detail: format!(
                                "命中已完成账本，跳过执行；记录产物 {} 个",
                                artifacts.len()
                            ),
                        });
                        return Ok(result.clone());
                    }
                }
                if !semantics.is_idempotent()
                    && matches!(
                        &entry,
                        LedgerEntry::Started { .. } | LedgerEntry::Unknown { .. }
                    )
                {
                    let attempts = entry.attempts();
                    let prior = entry.unknown_detail().unwrap_or_default();
                    let markers = FailureMarkers {
                        code: OUTCOME_UNKNOWN_CODE.to_string(),
                        retryable: false,
                        max_retries: 0,
                        attempts,
                        read_only: false,
                        idempotent: false,
                    };
                    self.emit(ReliabilityEvent {
                        kind: ReliabilityEventKind::OutcomeUnknown,
                        tool: tool.to_string(),
                        idem_key: key.clone(),
                        session: scope.session.clone(),
                        turn: scope.turn.clone(),
                        attempt: attempts,
                        code: Some(OUTCOME_UNKNOWN_CODE.to_string()),
                        retryable: false,
                        side_effect: semantics.side_effect,
                        detail: "账本显示已开始但未完成；拒绝重放，需先核验外部状态".to_string(),
                    });
                    return Ok(ToolResult::Error {
                        code: OUTCOME_UNKNOWN_CODE.to_string(),
                        message: format!(
                            "工具 '{tool}' 上一次执行已开始但结果未知（attempts={attempts}）；\
                             先核验外部状态再决定，勿直接重放。{prior}{}",
                            markers.model_text()
                        ),
                    });
                }
                // 只读/幂等操作：重放安全，继续执行（下一次成功会覆盖账本）。
            }
            // lookup 期间 DB 可能才暴露损坏：非幂等写必须在这里再 fail-closed 一次。
            if !semantics.is_idempotent() {
                if let Some(error) = self.ledger.unavailable() {
                    return Ok(self.fail_closed_result(tool, &key, scope, semantics, 0, &error));
                }
            }
        }

        let mut attempts: u8 = 0;
        let mut ever_dispatched = false;
        loop {
            attempts = attempts.saturating_add(1);
            // 「重试前查账本」：前一次尝试若已落成 Completed（例如并发调用先完成），
            // 直接复用，不再重复执行。
            if attempts > 1 && uses_ledger {
                if let Some(LedgerEntry::Completed {
                    attempts: prev,
                    result,
                    artifacts,
                    replayable,
                    ..
                }) = self.ledger.lookup(&key)
                {
                    if !replayable {
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::OutcomeUnknown,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: prev,
                            code: Some(OUTCOME_UNKNOWN_CODE.to_string()),
                            retryable: false,
                            side_effect: semantics.side_effect,
                            detail: "重试前读到 Completed，但结果超 64KB 未持久化；需核验"
                                .to_string(),
                        });
                        return Ok(result);
                    }
                    self.emit(ReliabilityEvent {
                        kind: ReliabilityEventKind::IdempotencyHit,
                        tool: tool.to_string(),
                        idem_key: key.clone(),
                        session: scope.session.clone(),
                        turn: scope.turn.clone(),
                        attempt: prev,
                        code: Some("LEDGER_COMPLETED".to_string()),
                        retryable: false,
                        side_effect: semantics.side_effect,
                        detail: format!("重试前命中已完成账本；记录产物 {} 个", artifacts.len()),
                    });
                    return Ok(result);
                }
            }
            if uses_ledger {
                if let Err(error) = self.ledger.begin(&ledger_ctx, attempts) {
                    if !semantics.is_idempotent() {
                        return Ok(
                            self.fail_closed_result(tool, &key, scope, semantics, attempts, &error)
                        );
                    }
                }
            }

            let started = Arc::new(AtomicBool::new(false));
            let remaining =
                overall_deadline.map(|at| at.saturating_duration_since(std::time::Instant::now()));
            let outcome = match remaining {
                // 预算已在退避期间耗尽：不派发，明确区分于「已进入工具主体的超时」。
                Some(left) if left.is_zero() => Attempt::TimedOut {
                    started: false,
                    elapsed_ms: 0,
                },
                other => run_attempt(other, Arc::clone(&started), exec()).await,
            };
            ever_dispatched |= started.load(Ordering::SeqCst);

            let (kind, plan, base_result) = match outcome {
                Attempt::Outcome(Ok(result)) if result.is_success() => {
                    if uses_ledger {
                        let artifacts = artifact_paths(tool, args, &result);
                        let _ = self
                            .ledger
                            .complete(&ledger_ctx, attempts, &result, &artifacts);
                    }
                    return Ok(result);
                }
                Attempt::Outcome(Ok(result)) => {
                    let kind = classify_result(&result);
                    let plan = kind.plan();
                    if uses_ledger {
                        let (code, reason) = result_code_message(&result);
                        let _ = self.ledger.unknown(&ledger_ctx, attempts, &code, &reason);
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::OutcomeUnknown,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: attempts,
                            code: Some(code),
                            retryable: self.can_retry(&plan, semantics, attempts),
                            side_effect: semantics.side_effect,
                            detail: "写类工具执行失败，账本已记为未知；重放前需核验外部状态"
                                .to_string(),
                        });
                    }
                    (kind, plan, result)
                }
                Attempt::Outcome(Err(err)) => {
                    // 基础设施错误（跑不到工具主体）：按 Result 语义原样返回，
                    // 不伪装成可重试的工具失败。
                    if uses_ledger {
                        let code = FailureKind::ExecutionError.code();
                        let _ = self
                            .ledger
                            .unknown(&ledger_ctx, attempts, code, &err.to_string());
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::OutcomeUnknown,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: attempts,
                            code: Some(code.to_string()),
                            retryable: false,
                            side_effect: semantics.side_effect,
                            detail: "写类工具执行异常，账本已记为未知".to_string(),
                        });
                    }
                    return Err(err);
                }
                Attempt::TimedOut {
                    started: true,
                    elapsed_ms,
                } => {
                    let kind = FailureKind::Timeout;
                    let plan = kind.plan();
                    if uses_ledger {
                        let _ = self.ledger.unknown(
                            &ledger_ctx,
                            attempts,
                            TIMEOUT_CODE,
                            "超时后工具可能已产生副作用",
                        );
                        self.emit(ReliabilityEvent {
                            kind: ReliabilityEventKind::OutcomeUnknown,
                            tool: tool.to_string(),
                            idem_key: key.clone(),
                            session: scope.session.clone(),
                            turn: scope.turn.clone(),
                            attempt: attempts,
                            code: Some(TIMEOUT_CODE.to_string()),
                            retryable: self.can_retry(&plan, semantics, attempts),
                            side_effect: semantics.side_effect,
                            detail: "超时后账本已记为未知；重放前需核验外部状态".to_string(),
                        });
                    }
                    self.emit(ReliabilityEvent {
                        kind: ReliabilityEventKind::TimedOut,
                        tool: tool.to_string(),
                        idem_key: key.clone(),
                        session: scope.session.clone(),
                        turn: scope.turn.clone(),
                        attempt: attempts,
                        code: Some(TIMEOUT_CODE.to_string()),
                        retryable: self.can_retry(&plan, semantics, attempts),
                        side_effect: semantics.side_effect,
                        detail: format!("{elapsed_ms}ms 预算耗尽"),
                    });
                    (
                        kind,
                        plan,
                        ToolResult::Timeout {
                            tool_name: tool.to_string(),
                            duration: Duration::from_millis(elapsed_ms),
                        },
                    )
                }
                Attempt::TimedOut {
                    started: false,
                    elapsed_ms,
                } => {
                    let kind = if !ever_dispatched && attempts > 1 {
                        FailureKind::NotStarted
                    } else {
                        FailureKind::AbortedBeforeDispatch
                    };
                    let plan = kind.plan();
                    // 从未进入工具主体：账本里的「已开始」是虚的，移除以免下次被误判为未知。
                    // 若之前已有派发（ever_dispatched），则保留 Unknown，禁止抹掉真实副作用线索。
                    if uses_ledger && !ever_dispatched {
                        if let Err(error) = self.ledger.remove(&key) {
                            tracing::warn!(
                                target: "marguerite.tool_reliability",
                                idem_key = %key,
                                error = %error,
                                "派发前取消后清理账本失败"
                            );
                            if !semantics.is_idempotent() {
                                return Ok(self.fail_closed_result(
                                    tool, &key, scope, semantics, attempts, &error,
                                ));
                            }
                        }
                    }
                    self.emit(ReliabilityEvent {
                        kind: ReliabilityEventKind::AbortedBeforeDispatch,
                        tool: tool.to_string(),
                        idem_key: key.clone(),
                        session: scope.session.clone(),
                        turn: scope.turn.clone(),
                        attempt: attempts,
                        code: Some(kind.code().to_string()),
                        retryable: self.can_retry(&plan, semantics, attempts),
                        side_effect: semantics.side_effect,
                        detail: format!("派发前取消（{elapsed_ms}ms 预算已到期）"),
                    });
                    (
                        kind,
                        plan,
                        ToolResult::Error {
                            code: kind.code().to_string(),
                            message: format!(
                                "工具 '{tool}' 在派发前被取消（预算 {elapsed_ms}ms）；\
                                 未进入工具主体，可安全重试"
                            ),
                        },
                    )
                }
            };

            if self.can_retry(&plan, semantics, attempts) {
                let event = ReliabilityEvent {
                    kind: ReliabilityEventKind::RetryScheduled,
                    tool: tool.to_string(),
                    idem_key: key.clone(),
                    session: scope.session.clone(),
                    turn: scope.turn.clone(),
                    attempt: attempts,
                    code: Some(kind.code().to_string()),
                    retryable: true,
                    side_effect: semantics.side_effect,
                    detail: format!(
                        "第 {attempts} 次失败（{}），按 failure_policy 退避 {}ms 后重试",
                        kind.code(),
                        self.cfg.retry_backoff.as_millis()
                    ),
                };
                self.emit(event);
                if !self.cfg.retry_backoff.is_zero() {
                    tokio::time::sleep(self.cfg.retry_backoff).await;
                }
                continue;
            }

            if kind == FailureKind::PolicyRefused {
                self.emit(ReliabilityEvent {
                    kind: ReliabilityEventKind::PolicyRefusalSuppressed,
                    tool: tool.to_string(),
                    idem_key: key.clone(),
                    session: scope.session.clone(),
                    turn: scope.turn.clone(),
                    attempt: attempts,
                    code: Some(kind.code().to_string()),
                    retryable: false,
                    side_effect: semantics.side_effect,
                    detail: "策略拒绝类失败：禁止自动重试，只允许改写/澄清/上报".to_string(),
                });
            }

            let code_override = match &base_result {
                ToolResult::Error { code, .. } if !code.trim().is_empty() => Some(code.as_str()),
                _ => None,
            };
            let markers = self.markers(kind, &plan, attempts, semantics, code_override);
            return Ok(match base_result {
                ToolResult::Error { code, message } => ToolResult::Error {
                    code,
                    message: format!("{message} {}", markers.model_text()),
                },
                ToolResult::Timeout { duration, .. } => ToolResult::Error {
                    code: TIMEOUT_CODE.to_string(),
                    message: format!(
                        "{} {}",
                        timeout_policy::timeout_message(duration.as_millis() as u64),
                        markers.model_text()
                    ),
                },
                ToolResult::Success { .. } => unreachable!("成功路径已提前返回"),
            });
        }
    }
}

/// 执行一次带 deadline 的尝试。
///
/// `biased select` 先轮询 deadline 分支：预算为 0 时可在**首次派发前**取消，
/// 从而区分 `ABORTED_BEFORE_DISPATCH`（未进入工具主体）与 `TOOL_TIMEOUT`（已进入）。
async fn run_attempt<Fut>(deadline: Option<Duration>, started: Arc<AtomicBool>, fut: Fut) -> Attempt
where
    Fut: Future<Output = Result<ToolResult>>,
{
    let flag = Arc::clone(&started);
    let marked = async move {
        flag.store(true, Ordering::SeqCst);
        fut.await
    };
    match deadline {
        None => Attempt::Outcome(marked.await),
        Some(budget) if budget.is_zero() => {
            // 0ms 预算 = 明确「不派发」，不依赖 sleep(0) 的调度时序。
            Attempt::TimedOut {
                started: false,
                elapsed_ms: 0,
            }
        }
        Some(budget) => {
            tokio::pin!(marked);
            tokio::select! {
                biased;
                _ = tokio::time::sleep(budget) => Attempt::TimedOut {
                    started: started.load(Ordering::SeqCst),
                    elapsed_ms: budget.as_millis() as u64,
                },
                out = &mut marked => Attempt::Outcome(out),
            }
        }
    }
}

/// 从结果/参数提取产物路径（成功后写入账本，便于人工核验与复用）。
fn artifact_paths(tool: &str, args: &HashMap<String, String>, result: &ToolResult) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    if let ToolResult::Success { metadata, .. } = result {
        for (key, value) in metadata {
            if key.to_ascii_lowercase().contains("path") && !value.trim().is_empty() {
                paths.push(value.clone());
            }
        }
    }
    for (key, value) in args {
        let key = key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "path" | "file_path" | "output_path" | "output"
        ) && !value.trim().is_empty()
        {
            paths.push(value.clone());
        }
    }
    paths.sort();
    paths.dedup();
    tracing::debug!(tool = %tool, artifacts = paths.len(), "工具已完成，产物路径已记入副作用账本");
    paths
}

fn result_code_message(result: &ToolResult) -> (String, String) {
    match result {
        ToolResult::Error { code, message } => (code.clone(), message.clone()),
        ToolResult::Timeout { duration, .. } => (
            TIMEOUT_CODE.to_string(),
            format!("timed out after {}ms", duration.as_millis()),
        ),
        ToolResult::Success { .. } => (String::new(), String::new()),
    }
}

static GLOBAL: OnceLock<Arc<ToolReliability>> = OnceLock::new();

/// 进程级共享实例（生产默认；注册表未注入实例时使用）。
pub fn global() -> Arc<ToolReliability> {
    GLOBAL
        .get_or_init(|| Arc::new(ToolReliability::from_env()))
        .clone()
}

/// 打开生产账本供运维入口（CLI / 网关 RPC）使用。
///
/// 即使失败策略开关关闭也打开 `config_dir()/tool-ledger.db`：查看/核验账本
/// 属于运维动作，不应被业务开关挡住；DB 不可用时返回错误（doctor 同步可见）。
pub fn open_ledger_for_ops() -> Result<ToolReliability, String> {
    let mut cfg = ReliabilityConfig::from_env();
    cfg.enabled = true;
    cfg.ledger_path = Some(ledger_db_path());
    let rel = ToolReliability::with_owner_registration(cfg, false);
    match rel.ledger.unavailable() {
        Some(error) => Err(error),
        None => Ok(rel),
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 可靠性记录：尝试次数上限 255（u8 上限），列下标与 SELECT 绑定。
const MAX_ATTEMPTS_U8: i64 = 255;
const NO_ATTEMPTS: i64 = 0;
const COL_ATTEMPTS: usize = 5;
const COL_CODE: usize = 6;
const COL_REASON: usize = 7;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, AtomicUsize};

    fn success(data: &str) -> ToolResult {
        ToolResult::Success {
            data: data.to_string(),
            metadata: HashMap::new(),
        }
    }

    fn args(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn enabled() -> ReliabilityConfig {
        ReliabilityConfig {
            enabled: true,
            retry_backoff: Duration::ZERO,
            ..Default::default()
        }
    }

    fn enabled_with_timeout(tool: &str, ms: u64) -> ReliabilityConfig {
        ReliabilityConfig {
            enabled: true,
            timeout_enabled: true,
            declared_timeouts: HashMap::from([(
                tool.to_string(),
                ToolTimeout {
                    declared_ms: Some(ms),
                },
            )]),
            retry_backoff: Duration::ZERO,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn disabled_layer_is_transparent() {
        let rel = ToolReliability::new(ReliabilityConfig::default());
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy(
                "shell_exec",
                &args(&[]),
                &ToolExecutionScope::default(),
                || {
                    let c = Arc::clone(&c);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Ok(success("ok"))
                    }
                },
            )
            .await
            .unwrap();
        assert!(r.is_success());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(rel.events().is_empty(), "关闭时不得产生行为变化事件");
    }

    #[tokio::test]
    async fn timeout_after_dispatch_reports_tool_timeout_with_markers() {
        let rel = ToolReliability::new(ReliabilityConfig {
            timeout_enabled: true,
            declared_timeouts: HashMap::from([(
                "slow_tool".to_string(),
                ToolTimeout {
                    declared_ms: Some(20),
                },
            )]),
            ..Default::default()
        });
        let r = rel
            .execute_with_policy(
                "slow_tool",
                &args(&[]),
                &ToolExecutionScope::default(),
                || async {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    Ok(success("late"))
                },
            )
            .await
            .unwrap();
        match r {
            ToolResult::Error { code, message } => {
                assert_eq!(code, TIMEOUT_CODE);
                assert!(message.contains("timed out after"), "{message}");
                assert!(message.contains("ms ["), "{message}");
                assert!(message.contains("code=TOOL_TIMEOUT"), "{message}");
                assert!(message.contains("retryable=false"), "{message}");
                assert!(message.contains("attempts=1"), "{message}");
                assert!(message.contains("read_only=false"), "{message}");
            }
            other => panic!("应为 TOOL_TIMEOUT，实际 {other:?}"),
        }
        // enabled=false → 不重试；但超时事件仍然可观测。
        assert!(rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::TimedOut));
    }

    #[tokio::test]
    async fn read_only_tool_retries_transient_failure_then_succeeds() {
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy(
                "read_file",
                &args(&[("path", "a.txt")]),
                &ToolExecutionScope::default(),
                || {
                    let c = Arc::clone(&c);
                    async move {
                        let n = c.fetch_add(1, Ordering::SeqCst);
                        if n == 0 {
                            Ok(ToolResult::Error {
                                code: "TIMEOUT".to_string(),
                                message: "上游瞬时超时".to_string(),
                            })
                        } else {
                            Ok(success("正文"))
                        }
                    }
                },
            )
            .await
            .unwrap();
        assert!(r.is_success(), "第二次尝试应成功: {r:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let events = rel.events();
        assert!(events
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::RetryScheduled && e.attempt == 1));
    }

    #[tokio::test]
    async fn non_idempotent_write_is_never_retried() {
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy(
                "shell_exec",
                &args(&[("command", "echo hi")]),
                &ToolExecutionScope::default(),
                || {
                    let c = Arc::clone(&c);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Ok(ToolResult::Error {
                            code: "TIMEOUT".to_string(),
                            message: "命令超时".to_string(),
                        })
                    }
                },
            )
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "非幂等写不得自动重试");
        match r {
            ToolResult::Error { message, .. } => {
                assert!(message.contains("retryable=false"), "{message}");
                assert!(message.contains("read_only=false"), "{message}");
                assert!(message.contains("idempotent=false"), "{message}");
            }
            other => panic!("应为带标记的 Error，实际 {other:?}"),
        }
        assert!(rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::OutcomeUnknown));
    }

    #[tokio::test]
    async fn idempotent_write_hit_skips_second_execution() {
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let a = args(&[("path", "out.txt"), ("content", "same")]);
        let scope = ToolExecutionScope {
            session: Some("s-1".to_string()),
            turn: Some("t-1".to_string()),
        };
        let c = Arc::clone(&calls);
        let first = rel
            .execute_with_policy("write_file", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(ToolResult::Success {
                        data: "written".to_string(),
                        metadata: HashMap::from([("path".to_string(), "out.txt".to_string())]),
                    })
                }
            })
            .await
            .unwrap();
        assert!(first.is_success());

        let c2 = Arc::clone(&calls);
        let second = rel
            .execute_with_policy("write_file", &a, &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        assert_eq!(second.data(), Some("written"), "应复用账本里的已完成结果");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "幂等命中不得重复执行");
        assert!(rel.events().iter().any(|e| {
            e.kind == ReliabilityEventKind::IdempotencyHit
                && e.idem_key == idempotency_key(&scope, "write_file", &a)
        }));
    }

    #[tokio::test]
    async fn policy_refusal_is_never_retried_even_for_read_only_tools() {
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy(
                "read_file",
                &args(&[("path", "x")]),
                &ToolExecutionScope::default(),
                || {
                    let c = Arc::clone(&c);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Ok(ToolResult::Error {
                            code: "POLICY_REFUSED".to_string(),
                            message: "被策略拒绝".to_string(),
                        })
                    }
                },
            )
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "策略拒绝绝不重试");
        match r {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "POLICY_REFUSED");
                assert!(message.contains("retryable=false"), "{message}");
                assert!(message.contains("max_retries=0"), "{message}");
            }
            other => panic!("应为 POLICY_REFUSED，实际 {other:?}"),
        }
        assert!(rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::PolicyRefusalSuppressed));
    }

    #[tokio::test]
    async fn approval_unavailable_is_never_retried() {
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy(
                "shell_exec",
                &args(&[("command", "rm -rf build")]),
                &ToolExecutionScope::default(),
                || {
                    let c = Arc::clone(&c);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Ok(ToolResult::Error {
                            code: "APPROVAL_UNAVAILABLE".to_string(),
                            message: "没有审批通道".to_string(),
                        })
                    }
                },
            )
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "无审批通道绝不自动重试");
        match r {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "APPROVAL_UNAVAILABLE");
                assert!(message.contains("retryable=false"), "{message}");
            }
            other => panic!("应为 APPROVAL_UNAVAILABLE，实际 {other:?}"),
        }
    }

    #[tokio::test]
    async fn unknown_ledger_reports_outcome_unknown_without_replaying() {
        let rel = ToolReliability::new(enabled_with_timeout("shell_exec", 20));
        let a = args(&[("command", "rm -rf build")]);
        let scope = ToolExecutionScope {
            session: Some("s-2".to_string()),
            turn: Some("t-2".to_string()),
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let first = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    Ok(success("done"))
                }
            })
            .await
            .unwrap();
        match first {
            ToolResult::Error { code, .. } => assert_eq!(code, TIMEOUT_CODE),
            other => panic!("首次应为 TOOL_TIMEOUT，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let c2 = Arc::clone(&calls);
        let second = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match second {
            ToolResult::Error { code, message } => {
                assert_eq!(code, OUTCOME_UNKNOWN_CODE);
                assert!(message.contains("核验外部状态"), "{message}");
                assert!(message.contains("retryable=false"), "{message}");
            }
            other => panic!("二次应为 TOOL_OUTCOME_UNKNOWN，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "未知结局不得盲目重放");
        assert!(rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::OutcomeUnknown));
    }

    #[tokio::test]
    async fn started_ledger_blocks_non_idempotent_write_before_dispatch() {
        let rel = ToolReliability::new(enabled());
        let a = args(&[("command", "deploy")]);
        let scope = ToolExecutionScope {
            session: Some("s-3".to_string()),
            turn: Some("t-3".to_string()),
        };
        let key = idempotency_key(&scope, "shell_exec", &a);
        let ctx = LedgerContext {
            key: &key,
            tool: "shell_exec",
            session: scope.session.as_deref(),
            turn: scope.turn.as_deref(),
        };
        rel.ledger.begin(&ctx, 1).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let r = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match r {
            ToolResult::Error { code, .. } => assert_eq!(code, OUTCOME_UNKNOWN_CODE),
            other => panic!("应拒绝派发，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "已开始未完成时不得派发");
    }

    #[tokio::test]
    async fn zero_deadline_aborts_before_first_poll() {
        let started = Arc::new(AtomicBool::new(false));
        let outcome = run_attempt(Some(Duration::ZERO), Arc::clone(&started), async {
            Ok(success("never-runs"))
        })
        .await;
        match outcome {
            Attempt::TimedOut {
                started: false,
                elapsed_ms: 0,
            } => {}
            other => panic!("0ms 预算应在首次派发前取消: {other:?}"),
        }
        assert!(!started.load(Ordering::SeqCst));
    }

    #[test]
    fn idempotency_key_is_order_independent_and_scope_isolated() {
        let a = args(&[("b", "2"), ("a", "1")]);
        let b = args(&[("a", "1"), ("b", "2")]);
        let scope = ToolExecutionScope {
            session: Some("s".to_string()),
            turn: Some("t".to_string()),
        };
        let same = idempotency_key(&scope, "write_file", &a);
        assert_eq!(same, idempotency_key(&scope, "write_file", &b));
        let other_session = ToolExecutionScope {
            session: Some("s2".to_string()),
            turn: Some("t".to_string()),
        };
        assert_ne!(same, idempotency_key(&other_session, "write_file", &a));
        let other_turn = ToolExecutionScope {
            session: Some("s".to_string()),
            turn: Some("t2".to_string()),
        };
        assert_ne!(same, idempotency_key(&other_turn, "write_file", &a));
        assert_ne!(same, idempotency_key(&scope, "shell_exec", &a));
    }

    #[test]
    fn artifact_paths_collect_args_and_metadata() {
        let a = args(&[("path", "out/deck.pptx"), ("content", "x")]);
        let result = ToolResult::Success {
            data: "ok".to_string(),
            metadata: HashMap::from([("artifact_path".to_string(), "out/deck.pptx".to_string())]),
        };
        assert_eq!(
            artifact_paths("write_file", &a, &result),
            vec!["out/deck.pptx".to_string()]
        );
    }

    #[test]
    fn tool_semantics_are_conservative() {
        assert_eq!(
            classify_tool("read_file").side_effect,
            SideEffectClass::ReadOnly
        );
        assert_eq!(
            classify_tool("write_file").side_effect,
            SideEffectClass::IdempotentWrite
        );
        for unknown in [
            "shell_exec",
            "code_exec",
            "delete_file",
            "browser",
            "future_tool",
        ] {
            let semantics = classify_tool(unknown);
            assert_eq!(semantics.side_effect, SideEffectClass::NonIdempotentWrite);
            assert!(!semantics.allows_retry(), "{unknown} 不得默认允许重试");
        }
    }

    #[test]
    fn default_config_is_off() {
        let cfg = ReliabilityConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.timeout_enabled);
        assert_eq!(cfg.timeout_policy.max_ms, None);
        assert!(cfg.declared_timeouts.is_empty(), "默认不声明任何预算");
    }

    #[test]
    fn process_local_ledger_notice_is_explicit() {
        // 账本重启即丢：必须有明确文案要求写类重放前核验外部状态，避免静默放行。
        assert!(PROCESS_LOCAL_LEDGER_NOTICE.contains("重启"));
        assert!(PROCESS_LOCAL_LEDGER_NOTICE.contains("核验外部状态"));
    }

    /* ── 回合锚点：改前 / 改后对照 ───────────────────────────────────── */

    #[tokio::test]
    async fn turn_anchor_enables_completed_reuse_for_non_idempotent_write() {
        // 改后：有稳定 turn 锚点 → 同一回合内非幂等写命中 Completed，直接复用。
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let a = args(&[("command", "deploy")]);
        let scope = ToolExecutionScope {
            session: Some("s-anchor".to_string()),
            turn: Some("turn-7".to_string()),
        };
        let c = Arc::clone(&calls);
        let first = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("deployed"))
                }
            })
            .await
            .unwrap();
        assert!(first.is_success());
        let c2 = Arc::clone(&calls);
        let second = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        assert_eq!(second.data(), Some("deployed"));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "同回合应复用，不得重复执行"
        );
        assert!(rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::IdempotencyHit
                && e.turn.as_deref() == Some("turn-7")));
    }

    #[tokio::test]
    async fn missing_turn_anchor_keeps_conservative_reexecution() {
        // 改前（也是缺失锚点时的现状）：没有 turn → 按新回合处理，非幂等写重跑。
        let rel = ToolReliability::new(enabled());
        let calls = Arc::new(AtomicUsize::new(0));
        let a = args(&[("command", "deploy")]);
        let scope = ToolExecutionScope {
            session: Some("s-no-turn".to_string()),
            turn: None,
        };
        let c = Arc::clone(&calls);
        let _first = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("deployed"))
                }
            })
            .await
            .unwrap();
        let c2 = Arc::clone(&calls);
        let _second = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("deployed-again"))
                }
            })
            .await
            .unwrap();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "无 turn 时保持保守重跑（与接线前逐字节一致）"
        );
        assert!(!rel
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::IdempotencyHit));
    }

    #[tokio::test]
    async fn ambient_prefers_turn_anchor_and_falls_back_to_usage_session() {
        let anchor =
            crate::session::turn_anchor::TurnAnchor::from_persisted_count("s-anchor", 7).unwrap();
        crate::session::turn_anchor::scope(anchor, async {
            let scope = ToolExecutionScope::ambient();
            assert_eq!(scope.session.as_deref(), Some("s-anchor"));
            assert_eq!(scope.turn.as_deref(), Some("turn-7"));
        })
        .await;

        crate::usage::SESSION
            .scope("s-usage".to_string(), async {
                let scope = ToolExecutionScope::ambient();
                assert_eq!(scope.session.as_deref(), Some("s-usage"));
                assert_eq!(scope.turn, None, "无锚点时不得伪造 turn");
            })
            .await;
    }

    #[test]
    fn outer_guard_adds_margin_over_inner_budget() {
        let rel = ToolReliability::new(ReliabilityConfig {
            timeout_enabled: true,
            declared_timeouts: HashMap::from([(
                "media".to_string(),
                ToolTimeout {
                    declared_ms: Some(600_000),
                },
            )]),
            ..Default::default()
        });
        assert_eq!(
            rel.effective_inner_budget("media"),
            Some(Duration::from_secs(600))
        );
        assert_eq!(
            rel.outer_guard_budget("media", Duration::from_secs(600), false),
            Duration::from_secs(660),
            "外层 = 内层 600s + 10% (60s)"
        );
        assert_eq!(
            rel.outer_guard_budget("media", Duration::from_millis(50), true),
            Duration::from_millis(50),
            "显式 timeout 是硬上限，不得加余量"
        );
        assert_eq!(
            rel.outer_guard_budget("unknown_tool", Duration::from_secs(30), false),
            Duration::from_secs(30),
            "无内层声明预算 → 外层原样"
        );

        let short = ToolReliability::new(ReliabilityConfig {
            timeout_enabled: true,
            declared_timeouts: HashMap::from([(
                "short".to_string(),
                ToolTimeout {
                    declared_ms: Some(100),
                },
            )]),
            ..Default::default()
        });
        assert_eq!(
            short.outer_guard_budget("short", Duration::from_millis(100), false),
            Duration::from_millis(350),
            "10% 小于 250ms 时取 250ms"
        );
    }

    #[test]
    fn outer_timeout_is_normalized_to_structured_error() {
        // 改前：外层 timeout 返回 ToolResult::Timeout（无稳定码、无标记）。
        // 改后：统一为 Error { code=TOOL_TIMEOUT } + [tool_error …] 标记。
        let normalized = normalize_timeout_result(
            "read_file",
            ToolResult::Timeout {
                tool_name: "read_file".to_string(),
                duration: Duration::from_millis(30),
            },
        );
        match normalized {
            ToolResult::Error { code, message } => {
                assert_eq!(code, TIMEOUT_CODE);
                assert!(message.contains("timed out after 30ms"), "{message}");
                assert!(
                    message.contains("[tool_error code=TOOL_TIMEOUT"),
                    "{message}"
                );
                assert!(message.contains("read_only=true"), "{message}");
            }
            other => panic!("应为结构化 TOOL_TIMEOUT，实际 {other:?}"),
        }
    }

    /* ── 账本持久化（P1 落地） ─────────────────────────────────────────── */

    fn temp_ledger_path(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "marguerite-tool-ledger-{}-{}-{}.db",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn cleanup_ledger(path: &Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension("archive.jsonl"));
        let _ = std::fs::remove_file(path.with_extension("db-wal"));
        let _ = std::fs::remove_file(path.with_extension("db-shm"));
    }

    fn persistent_config(path: &Path) -> ReliabilityConfig {
        ReliabilityConfig {
            enabled: true,
            retry_backoff: Duration::ZERO,
            ledger_path: Some(path.to_path_buf()),
            ..Default::default()
        }
    }

    fn ledger_ctx<'a>(
        key: &'a str,
        tool: &'a str,
        scope: &'a ToolExecutionScope,
    ) -> LedgerContext<'a> {
        LedgerContext {
            key,
            tool,
            session: scope.session.as_deref(),
            turn: scope.turn.as_deref(),
        }
    }

    /// 进程 A 写 Started 后退出 → 进程 B 启动把它提升为 Unknown → 同参重放被拦。
    #[tokio::test]
    async fn restart_promotes_started_to_unknown_and_blocks_replay() {
        let path = temp_ledger_path("restart");
        let cfg = persistent_config(&path);
        let scope = ToolExecutionScope {
            session: Some("s-restart".to_string()),
            turn: Some("turn-restart".to_string()),
        };
        let a = args(&[("command", "deploy")]);
        let key = idempotency_key(&scope, "shell_exec", &a);
        let ctx = ledger_ctx(&key, "shell_exec", &scope);

        // 进程 A：登记 Started 后模拟退出（不写 Completed/Unknown）。
        // 测试进程内多次打开共享同一个 process_boot_id，故这里显式注入两个
        // 不同身份来模拟「A 进程退出、B 进程启动」。
        let process_a =
            ToolReliability::with_identity(cfg.clone(), true, Some("boot-test-a".to_string()));
        process_a.ledger.begin(&ctx, 1).unwrap();
        drop(process_a);

        // 进程 B：重新打开同一 DB，启动时应把别的 boot_id 的 Started 提升为 Unknown。
        let process_b = ToolReliability::with_identity(cfg, true, Some("boot-test-b".to_string()));
        assert!(process_b.ledger.unavailable().is_none(), "DB 应可正常打开");
        let probe = probe_ledger_db(&path).expect("探针可读");
        assert!(probe.initialized);
        assert_eq!(probe.started, 0, "遗留 started 必须被提升");
        assert_eq!(probe.unknown, 1, "遗留 started 必须变成 unknown");

        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let result = process_b
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, OUTCOME_UNKNOWN_CODE, "{message}");
                assert!(message.contains("核验外部状态"), "{message}");
            }
            other => panic!("重启后的 Started 必须拦住重放，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "必须拒绝派发");
        assert!(process_b
            .events()
            .iter()
            .any(|e| e.kind == ReliabilityEventKind::OutcomeUnknown));
        cleanup_ledger(&path);
    }

    /// DB 是垃圾文件：非幂等写 fail-closed（不派发）；只读工具不受影响。
    #[tokio::test]
    async fn corrupt_ledger_fails_closed_for_non_idempotent_write() {
        let path = temp_ledger_path("corrupt");
        std::fs::write(&path, b"this is definitely not a sqlite database").unwrap();
        let rel = ToolReliability::new(persistent_config(&path));
        assert!(
            rel.ledger.unavailable().is_some(),
            "损坏的 DB 必须进入 Broken 状态"
        );

        let scope = ToolExecutionScope::default();
        let write_args = args(&[("command", "rm -rf build")]);
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let result = rel
            .execute_with_policy("shell_exec", &write_args, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, OUTCOME_UNKNOWN_CODE, "{message}");
                assert!(message.contains("fail-closed"), "{message}");
                assert!(message.contains("账本不可用"), "{message}");
            }
            other => panic!("损坏 DB 下非幂等写必须 fail-closed，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "不得派发");

        // 只读工具不需要账本，仍应正常执行。
        let c2 = Arc::clone(&calls);
        let read_result = rel
            .execute_with_policy("read_file", &args(&[("path", "a.txt")]), &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("正文"))
                }
            })
            .await
            .unwrap();
        assert!(read_result.is_success());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        cleanup_ledger(&path);
    }

    /// 容量只驱逐 Completed；TTL sweep 到期只删 Completed；30 天归档只处理安全条目。
    #[test]
    fn sweep_and_capacity_never_evict_started_or_unknown() {
        let path = temp_ledger_path("sweep");
        let cfg = ReliabilityConfig {
            enabled: true,
            ledger_ttl: Duration::ZERO,
            ledger_capacity: 5,
            ledger_path: Some(path.clone()),
            ..Default::default()
        };
        let rel = ToolReliability::new(cfg);
        let scope = ToolExecutionScope::default();

        let started_key = "safety-started";
        let started_ctx = ledger_ctx(started_key, "shell_exec", &scope);
        rel.ledger.begin(&started_ctx, 1).unwrap();

        let unknown_key = "safety-unknown";
        let unknown_ctx = ledger_ctx(unknown_key, "shell_exec", &scope);
        rel.ledger.begin(&unknown_ctx, 1).unwrap();
        rel.ledger
            .unknown(&unknown_ctx, 1, "TEST", "unknown")
            .unwrap();

        for i in 0..10 {
            let key = format!("done-{i}");
            let ctx = ledger_ctx(&key, "write_file", &scope);
            rel.ledger.complete(&ctx, 1, &success("ok"), &[]).unwrap();
        }

        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(
            probe.started + probe.unknown,
            2,
            "Started/Unknown 不得因容量被驱逐: {probe:?}"
        );
        assert!(
            probe.completed <= 3,
            "只应保留容量内的 Completed: {probe:?}"
        );

        let report = rel
            .ledger
            .sweep_at_for_tests(crate::cache::now_ms() + UNKNOWN_ARCHIVE_AFTER_MS + 1_000)
            .expect("sweep 可执行");
        assert_eq!(report.archived_safety, 2, "30 天后安全条目应被归档");
        assert!(
            report.deleted_completed >= 1,
            "TTL 到期的 Completed 应被删除"
        );

        let archive = path.with_extension("archive.jsonl");
        let content = std::fs::read_to_string(&archive).expect("归档文件应存在");
        assert!(content.contains(started_key), "{content}");
        assert!(content.contains(unknown_key), "{content}");

        let after = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(
            after.started + after.unknown,
            0,
            "归档后 DB 不得残留安全条目"
        );
        cleanup_ledger(&path);
    }

    /// 归档文件超过阈值即滚动：`.1`..`.N` 保留最近 N 个，最旧被删除并写事件。
    #[test]
    fn archive_rotates_by_size_and_keeps_last_n() {
        let path = temp_ledger_path("rotate");
        let cfg = ReliabilityConfig {
            enabled: true,
            ledger_path: Some(path.clone()),
            ledger_archive_max_bytes: 256,
            ledger_archive_keep: 3,
            ..Default::default()
        };
        let rel = ToolReliability::new(cfg);
        let scope = ToolExecutionScope::default();
        let now = crate::cache::now_ms();
        let mut rotated_rounds = 0;
        let mut deleted = 0;

        // 每轮写 4 条 started（每行 ~150B）再按 30 天前的 cutoff 归档一次。
        // 第 2 轮起当前文件已超 256B → 触发滚动。
        for round in 1..=5 {
            for index in 0..4 {
                let key = format!("rot-{round}-{index}");
                let ctx = ledger_ctx(&key, "shell_exec", &scope);
                rel.ledger.begin(&ctx, 1).unwrap();
            }
            let report = rel
                .ledger
                .sweep_at_for_tests(now + UNKNOWN_ARCHIVE_AFTER_MS + 1_000)
                .expect("sweep 可执行");
            if report.archive_rotations > 0 {
                rotated_rounds += 1;
            }
            deleted += report.archive_deleted;
        }

        let archive = path.with_extension("archive.jsonl");
        assert!(archive.exists(), "当前归档文件应存在");
        assert!(archive_with_suffix(&archive, 1).exists(), "应滚动出 .1");
        assert!(archive_with_suffix(&archive, 3).exists(), "应保留 .3");
        assert!(
            !archive_with_suffix(&archive, 4).exists(),
            "保留数 N=3，不得出现 .4"
        );
        assert_eq!(rotated_rounds, 4, "第 2..5 轮各滚动一次");
        assert_eq!(deleted, 1, "第 5 轮应删除最旧的 .3");

        let kept_oldest =
            std::fs::read_to_string(archive_with_suffix(&archive, 3)).expect("读 .3 失败");
        assert!(
            kept_oldest.contains("rot-2-"),
            ".3 应是最早保留的第 2 轮: {kept_oldest}"
        );
        assert!(
            !kept_oldest.contains("rot-1-"),
            "第 1 轮已被删除，不得残留: {kept_oldest}"
        );

        let probe = probe_ledger_db_with_rotation(&path, 256, 3).expect("归档探针可读");
        assert!(probe.archive.size_bytes > 0, "当前归档应非空: {probe:?}");
        assert_eq!(probe.archive.max_bytes, 256);
        assert_eq!(probe.archive.keep, 3);
        assert_eq!(probe.archive.backups, 3, "应保留 .1/.2/.3: {probe:?}");
        assert!(probe.archive.oldest_ms.is_some(), "最旧份时间应可读");

        for index in 1..=4 {
            let _ = std::fs::remove_file(archive_with_suffix(&archive, index));
        }
        cleanup_ledger(&path);
    }

    /// 多实例可见性：owner 心跳按进程登记；运维只读打开不得虚增实例数。
    #[test]
    fn owners_report_shared_instances_without_counting_read_opens() {
        let path = temp_ledger_path("owners");
        let cfg = persistent_config(&path);
        let _instance_a =
            ToolReliability::with_identity(cfg.clone(), true, Some("boot-owner-a".to_string()));
        let _instance_b =
            ToolReliability::with_identity(cfg.clone(), true, Some("boot-owner-b".to_string()));
        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(probe.owners_active, 2, "两个实例共享账本: {probe:?}");
        assert_eq!(probe.owners_total, 2);

        let ops = ToolReliability::with_identity(cfg, false, Some("boot-ops-read".to_string()));
        assert!(ops.ledger.unavailable().is_none());
        let after = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(
            after.owners_active, 2,
            "运维只读打开不得登记 owner: {after:?}"
        );
        assert_eq!(after.owners_total, 2);
        cleanup_ledger(&path);
    }

    /// 运维读取（CLI/RPC）不得把别的进程里正在执行的 Started 提升为 Unknown。
    #[test]
    fn ops_open_does_not_promote_in_flight_started() {
        let path = temp_ledger_path("ops-no-promote");
        let cfg = persistent_config(&path);
        let scope = ToolExecutionScope::default();
        let key = "in-flight";
        let ctx = ledger_ctx(key, "shell_exec", &scope);

        let live = ToolReliability::with_identity(cfg.clone(), true, Some("boot-live".to_string()));
        live.ledger.begin(&ctx, 1).unwrap();

        // 运维读取：registers_owner=false（与 open_ledger_for_ops 同口径）。
        let _ops = ToolReliability::with_identity(cfg.clone(), false, Some("boot-ops".to_string()));
        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(probe.started, 1, "运维读取不得提升在飞 Started: {probe:?}");
        assert_eq!(probe.unknown, 0);

        // 真正的另一个长期实例启动才做提升。
        let _next = ToolReliability::with_identity(cfg, true, Some("boot-next".to_string()));
        let after = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(after.started, 0, "新实例启动应提升遗留 Started");
        assert_eq!(after.unknown, 1);
        cleanup_ledger(&path);
    }

    /// 列表按 session/turn/state 过滤，返回运维需要的字段且不含结果原文。
    #[test]
    fn list_filters_by_scope_and_state() {
        let path = temp_ledger_path("list");
        let rel = ToolReliability::new(persistent_config(&path));
        let scope_a = ToolExecutionScope {
            session: Some("s-list-a".to_string()),
            turn: Some("turn-1".to_string()),
        };
        let scope_b = ToolExecutionScope {
            session: Some("s-list-b".to_string()),
            turn: Some("turn-2".to_string()),
        };
        let key_a = idempotency_key(&scope_a, "shell_exec", &args(&[("command", "deploy")]));
        let ctx_a = ledger_ctx(&key_a, "shell_exec", &scope_a);
        rel.ledger.begin(&ctx_a, 1).unwrap();
        rel.ledger
            .unknown(&ctx_a, 1, "TOOL_OUTCOME_UNKNOWN", "核验")
            .unwrap();

        let key_b = idempotency_key(&scope_b, "write_file", &args(&[("path", "b.txt")]));
        let ctx_b = ledger_ctx(&key_b, "write_file", &scope_b);
        rel.ledger.begin(&ctx_b, 1).unwrap();

        let key_c = idempotency_key(&scope_b, "write_file", &args(&[("path", "c.txt")]));
        let ctx_c = ledger_ctx(&key_c, "write_file", &scope_b);
        rel.ledger
            .complete(&ctx_c, 1, &success("done"), &["c.txt".to_string()])
            .unwrap();

        let scoped = rel
            .list_ledger_entries(
                &LedgerFilter {
                    session: Some("s-list-a".to_string()),
                    ..Default::default()
                },
                10,
            )
            .unwrap();
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].idem_key, key_a);
        assert_eq!(scoped[0].tool, "shell_exec");
        assert_eq!(scoped[0].state, "unknown");
        assert_eq!(
            scoped[0].code.as_deref(),
            Some("TOOL_OUTCOME_UNKNOWN"),
            "列表必须带出错误码"
        );
        assert_eq!(scoped[0].turn.as_deref(), Some("turn-1"));

        let unknown = rel
            .list_ledger_entries(
                &LedgerFilter {
                    state: Some("unknown".to_string()),
                    ..Default::default()
                },
                10,
            )
            .unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].state, "unknown");

        let completed = rel
            .list_ledger_entries(
                &LedgerFilter {
                    state: Some("completed".to_string()),
                    ..Default::default()
                },
                10,
            )
            .unwrap();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].artifacts, vec!["c.txt".to_string()]);

        assert!(rel
            .list_ledger_entries(
                &LedgerFilter {
                    state: Some("bogus".to_string()),
                    ..Default::default()
                },
                10,
            )
            .is_err());
        cleanup_ledger(&path);
    }

    /// resolve 不存在的 key 必须响亮失败，不得伪造成功。
    #[test]
    fn resolve_unknown_key_fails_loudly() {
        let path = temp_ledger_path("resolve-missing");
        let rel = ToolReliability::new(persistent_config(&path));
        for resolution in [
            LedgerResolution::VerifiedCompleted,
            LedgerResolution::VerifiedNotStarted,
            LedgerResolution::Abandoned,
        ] {
            let error = rel
                .resolve_ledger_entry("missing-key", resolution, "测试")
                .expect_err("不存在的 key 必须失败");
            assert!(error.contains("不存在"), "{error}");
        }
        cleanup_ledger(&path);
    }

    /// 显式 resolve：VerifiedNotStarted 清条目后允许重试。
    #[tokio::test]
    async fn resolve_verified_not_started_allows_retry() {
        let path = temp_ledger_path("resolve-retry");
        let rel = ToolReliability::new(persistent_config(&path));
        let scope = ToolExecutionScope {
            session: Some("s-resolve".to_string()),
            turn: Some("turn-resolve".to_string()),
        };
        let a = args(&[("command", "deploy")]);
        let key = idempotency_key(&scope, "shell_exec", &a);
        let ctx = ledger_ctx(&key, "shell_exec", &scope);
        rel.ledger.begin(&ctx, 1).unwrap();
        rel.ledger.unknown(&ctx, 1, "TEST", "unknown").unwrap();

        rel.resolve_ledger_entry(
            &key,
            LedgerResolution::VerifiedNotStarted,
            "测试核验：未开始",
        )
        .expect("resolve 应成功");
        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(probe.unknown, 0, "resolve 后不得残留 unknown");

        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let result = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("deployed"))
                }
            })
            .await
            .unwrap();
        assert!(result.is_success());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "resolve 后应允许重试");
        cleanup_ledger(&path);
    }

    /// 显式 resolve：VerifiedCompleted 写合成成功，阻止后续重复副作用。
    #[tokio::test]
    async fn resolve_verified_completed_prevents_replay() {
        let path = temp_ledger_path("resolve-done");
        let rel = ToolReliability::new(persistent_config(&path));
        let scope = ToolExecutionScope {
            session: Some("s-resolve-done".to_string()),
            turn: Some("turn-resolve-done".to_string()),
        };
        let a = args(&[("command", "deploy")]);
        let key = idempotency_key(&scope, "shell_exec", &a);
        let ctx = ledger_ctx(&key, "shell_exec", &scope);
        rel.ledger.begin(&ctx, 1).unwrap();
        rel.ledger.unknown(&ctx, 1, "TEST", "unknown").unwrap();

        rel.resolve_ledger_entry(
            &key,
            LedgerResolution::VerifiedCompleted,
            "测试核验：已完成",
        )
        .expect("resolve 应成功");
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&calls);
        let result = rel
            .execute_with_policy("shell_exec", &a, &scope, || {
                let c = Arc::clone(&c);
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match result {
            ToolResult::Success { data, .. } => {
                assert!(data.contains("已人工核验为完成"), "{data}");
            }
            other => panic!("应为合成成功结果，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "resolve 为完成后不得重放");
        cleanup_ledger(&path);
    }

    /// 容量上限 10k 时，驱逐只碰 Completed；Started/Unknown 必须留下。
    #[test]
    fn capacity_10k_never_evicts_started_or_unknown() {
        let path = temp_ledger_path("cap10k");
        let cfg = ReliabilityConfig {
            enabled: true,
            ledger_capacity: 10_000,
            ledger_path: Some(path.clone()),
            ..Default::default()
        };
        let rel = ToolReliability::new(cfg);
        let scope = ToolExecutionScope::default();

        let started_ctx = ledger_ctx("safety-started-10k", "shell_exec", &scope);
        rel.ledger.begin(&started_ctx, 1).unwrap();
        let unknown_ctx = ledger_ctx("safety-unknown-10k", "shell_exec", &scope);
        rel.ledger.begin(&unknown_ctx, 1).unwrap();
        rel.ledger
            .unknown(&unknown_ctx, 1, "TEST", "unknown")
            .unwrap();

        for i in 0..10_000 {
            let key = format!("cap-done-{i}");
            let ctx = ledger_ctx(&key, "write_file", &scope);
            rel.ledger.complete(&ctx, 1, &success("ok"), &[]).unwrap();
        }

        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(
            probe.started + probe.unknown,
            2,
            "10k 驱逐不得碰安全条目: {probe:?}"
        );
        assert!(probe.total <= 10_000, "总行数必须收敛到容量: {probe:?}");
        assert!(
            probe.completed <= 9_998,
            "只应保留容量内的 Completed: {probe:?}"
        );
        cleanup_ledger(&path);
    }

    /// Completed 结果超 64KB：只留 digest + 产物路径，命中时返回 OUTCOME_UNKNOWN。
    #[tokio::test]
    async fn oversized_completed_result_is_not_replayable() {
        let path = temp_ledger_path("big");
        let rel = ToolReliability::new(persistent_config(&path));
        let scope = ToolExecutionScope {
            session: Some("s-big".to_string()),
            turn: Some("turn-big".to_string()),
        };
        let a = args(&[("path", "big.txt")]);
        let big = "x".repeat(MAX_PERSISTED_RESULT_BYTES + 10);
        let calls = Arc::new(AtomicUsize::new(0));

        let c = Arc::clone(&calls);
        let first = rel
            .execute_with_policy("write_file", &a, &scope, || {
                let c = Arc::clone(&c);
                let big = big.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(success(&big))
                }
            })
            .await
            .unwrap();
        assert!(first.is_success());

        let c2 = Arc::clone(&calls);
        let second = rel
            .execute_with_policy("write_file", &a, &scope, || {
                let c2 = Arc::clone(&c2);
                async move {
                    c2.fetch_add(1, Ordering::SeqCst);
                    Ok(success("should-not-run"))
                }
            })
            .await
            .unwrap();
        match second {
            ToolResult::Error { code, message } => {
                assert_eq!(code, OUTCOME_UNKNOWN_CODE, "{message}");
                assert!(message.contains("65536"), "{message}");
                assert!(message.contains("digest="), "{message}");
                assert!(message.contains("big.txt"), "产物路径应保留: {message}");
            }
            other => panic!("超 64KB 的 Completed 不得回放，实际 {other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "不得重复执行");
        cleanup_ledger(&path);
    }

    /// 真实 DB 文件落盘后重开：Completed/Unknown 行仍能读到且 Completed 可复用。
    #[test]
    fn ledger_db_reopens_with_same_rows() {
        let path = temp_ledger_path("reopen");
        let cfg = persistent_config(&path);
        let scope = ToolExecutionScope {
            session: Some("s-reopen".to_string()),
            turn: Some("turn-reopen".to_string()),
        };
        let completed_key = idempotency_key(&scope, "write_file", &args(&[("path", "out.txt")]));
        let completed_ctx = ledger_ctx(&completed_key, "write_file", &scope);
        let unknown_key = idempotency_key(&scope, "shell_exec", &args(&[("command", "x")]));
        let unknown_ctx = ledger_ctx(&unknown_key, "shell_exec", &scope);

        let a = ToolReliability::new(cfg.clone());
        a.ledger
            .complete(&completed_ctx, 1, &success("ok"), &["out.txt".to_string()])
            .unwrap();
        a.ledger
            .unknown(&unknown_ctx, 1, "TEST", "unknown")
            .unwrap();
        drop(a);

        let b = ToolReliability::new(cfg);
        let probe = probe_ledger_db(&path).expect("探针可读");
        assert_eq!(probe.completed, 1, "Completed 行应重开可读: {probe:?}");
        assert_eq!(probe.unknown, 1, "Unknown 行应重开可读: {probe:?}");
        assert_eq!(probe.total, 2);
        let entry = b.ledger.lookup(&completed_key).expect("Completed 应命中");
        match entry {
            LedgerEntry::Completed {
                result, replayable, ..
            } => {
                assert!(replayable, "小结果应可复用");
                assert_eq!(result.data(), Some("ok"));
            }
            other => panic!("应为 Completed，实际 {other:?}"),
        }
        cleanup_ledger(&path);
    }

    /// LS-04（R8）：内存后端条目必须收敛到容量内；只驱逐 Completed，
    /// Started/Unknown 是安全条目，宁可超容也不删。
    #[test]
    fn memory_ledger_entries_bounded_by_capacity() {
        let cfg = ReliabilityConfig {
            enabled: true,
            ledger_capacity: 4,
            ledger_path: None,
            ..Default::default()
        };
        let rel = ToolReliability::new(cfg);
        let scope = ToolExecutionScope::default();

        for i in 0..50 {
            let key = format!("ls04-done-{i}");
            let ctx = ledger_ctx(&key, "write_file", &scope);
            rel.ledger.complete(&ctx, 1, &success("ok"), &[]).unwrap();
        }
        assert!(
            rel.ledger.memory_entry_count() <= 4,
            "内存账本条目必须 ≤ 上限: {}",
            rel.ledger.memory_entry_count()
        );

        // 安全条目不参与驱逐：塞入 10 个 Started 后全部保留（超容只告警）。
        for i in 0..10 {
            let key = format!("ls04-started-{i}");
            let ctx = ledger_ctx(&key, "shell_exec", &scope);
            rel.ledger.begin(&ctx, 1).unwrap();
        }
        assert_eq!(
            rel.ledger.memory_entry_count(),
            10,
            "Started 安全条目不得被容量驱逐"
        );

        // doctor 快照字段存在、非负，且至少包含本实例仍驻留的条目。
        let snap = ledger_observability_snapshot();
        let total = snap["inMemoryEntries"].as_i64().unwrap_or(-1);
        assert!(total >= 10, "inMemoryEntries 不得少报: {snap}");
    }
}
