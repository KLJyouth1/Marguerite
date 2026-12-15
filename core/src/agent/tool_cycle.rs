//! 工具循环
//!
//! 管理工具调用的生命周期，支持顺序执行和并行执行，
//! 提供超时控制、并发限制和结果收集能力。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use tokio::sync::Semaphore;

use crate::agent::task_checkpoint::{CheckpointStore, TaskCheckpoint};
use crate::agent::tool_cache::ToolCache;
use crate::agent::tool_compress::ToolCompressor;
use crate::mcp::registry::ToolRegistry;

/// 工具执行结果
#[derive(Debug, Clone)]
pub enum ToolResult {
    /// 执行成功
    Success {
        /// 返回数据
        data: String,
        /// 元数据
        metadata: HashMap<String, String>,
    },
    /// 执行错误
    Error {
        /// 错误消息
        message: String,
        /// 错误码
        code: String,
    },
    /// 超时
    Timeout {
        /// 工具名称
        tool_name: String,
        /// 超时时间
        duration: Duration,
    },
}

impl ToolResult {
    /// 判断结果是否为成功
    pub fn is_success(&self) -> bool {
        matches!(self, ToolResult::Success { .. })
    }

    /// 判断结果是否为错误
    pub fn is_error(&self) -> bool {
        matches!(self, ToolResult::Error { .. })
    }

    /// 判断结果是否为超时
    pub fn is_timeout(&self) -> bool {
        matches!(self, ToolResult::Timeout { .. })
    }

    /// 获取成功数据（如果结果是成功）
    pub fn data(&self) -> Option<&str> {
        match self {
            ToolResult::Success { data, .. } => Some(data),
            _ => None,
        }
    }
}

/// 工具调用
#[derive(Debug, Clone)]
pub struct ToolCall {
    /// 工具名称
    pub name: String,
    /// 参数
    pub arguments: HashMap<String, String>,
    /// 超时时间
    pub timeout: Duration,
    /// `timeout` 是否由调用方**显式**指定（模型 `timeout_sec` / `with_timeout`）。
    ///
    /// 显式指定时外层兜底预算不加余量（尊重用户/模型的硬上限）；默认预算
    /// 才允许内层先触发（外层 = 内层预算 + 余量，仅作防挂起）。
    pub timeout_explicit: bool,
    /// `timeout` 最终由哪一层决定（[`crate::agent::timeout_resolver::TimeoutSource`]）。
    ///
    /// 排障必需：日志里看到「900s」时，必须能一眼分辨它是模型声明的、运维用 env
    /// 覆盖的、后端档下限、观测学出来的，还是调用方硬覆盖的 —— 否则无法判断该调哪。
    pub timeout_source: crate::agent::timeout_resolver::TimeoutSource,
}

impl ToolCall {
    /// 创建新的工具调用（后端档由工具名推断，见 [`backend_tier_for`]）。
    pub fn new(name: &str, arguments: HashMap<String, String>) -> Self {
        Self::new_with_backend(name, arguments, backend_tier_for(name))
    }

    /// 创建新的工具调用，并**显式**给出后端档。
    ///
    /// [`backend_tier_for`] 只能按工具名推断后端；MCP 工具名由远端 server 决定，
    /// 清洗后与内置工具无法区分，因此调用方若确实知道这是 MCP 工具，应走这里传
    /// [`crate::agent::timeout_resolver::BackendTier::Mcp`]。
    pub fn new_with_backend(
        name: &str,
        arguments: HashMap<String, String>,
        backend: crate::agent::timeout_resolver::BackendTier,
    ) -> Self {
        // 超时预算由 `timeout_resolver` 按**显式优先级链**决定（模型 > env > 配置 >
        // 后端档 > 观测 > 静态默认），不再由本文件里四段互不知情的代码「谁先返回用谁」。
        // 模型显式声明的 timeout_sec 必须真的生效，否则「模型说给 300s，外层 30s
        // 就掐死」——用户看到的就是工具超时。
        let timeout_explicit = arguments
            .get("timeout_sec")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .is_some_and(|secs| secs > 0);
        let overrides = crate::agent::timeout_resolver::TimeoutOverrides::from_env(name);
        let resolved =
            crate::agent::timeout_resolver::resolve(name, &arguments, backend, &overrides);
        if resolved.clamped {
            tracing::warn!(
                tool = name,
                source = resolved.source.label(),
                budget_secs = resolved.timeout.as_secs(),
                "工具超时预算被 MAX_STEP_SECS 钳制"
            );
        }
        Self {
            name: name.to_string(),
            arguments,
            timeout: resolved.timeout,
            timeout_explicit,
            timeout_source: resolved.source,
        }
    }

    /// 设置超时（显式指定：外层兜底不再加余量）。
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self.timeout_explicit = true;
        self.timeout_source = crate::agent::timeout_resolver::TimeoutSource::CallerOverride;
        self
    }
}

/// 模型显式声明的超时（`timeout_sec` + 收尾余量，硬上限 1800s）。
///
/// 余量是必需的：进程退出、日志读取、结果序列化都发生在命令「跑完」之后；
/// 外层若按声明值掐死，用户看到的是超时，真实原因却是收尾没算进预算。
///
/// 返回 `None` = 模型没声明，交由 [`crate::agent::timeout_resolver`] 的下一层决定。
pub(crate) fn model_declared_timeout(arguments: &HashMap<String, String>) -> Option<Duration> {
    const MARGIN_SECS: u64 = 30;
    const MAX_SECS: u64 = 1_800;
    arguments
        .get("timeout_sec")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map(|secs| Duration::from_secs(secs.saturating_add(MARGIN_SECS).min(MAX_SECS)))
}

/// MCP 后端档的预算下限（秒）。
///
/// 一次 MCP 调用 = 握手 + 缓存未命中时的 `tools/list` + 远端执行；冷启动的 server
/// 常超过默认 30s，被误杀时用户看到的是「工具超时」而非「server 慢」。
const MCP_TIER_FLOOR_SECS: u64 = 60;

/// 后端档下限：按「工具动作 / 命令特征 / 后端类型」给出**不低于多少**的预算。
///
/// 返回 `None` = 本层不提出下限，交由 [`default_timeout_for`] 的静态默认决定。
/// 调用方（[`crate::agent::timeout_resolver::resolve`]）只会把它**上调**，
/// 永远不会因此把预算改小。
///
/// 前两条规则按**工具名**判定，与历史 `declared_or_inferred_timeout` 逐字节一致
/// （不因档位而失效），因此把 `ToolCall::new` 换成 resolver 不会改变既有预算。
pub(crate) fn backend_tier_timeout(
    name: &str,
    arguments: &HashMap<String, String>,
    backend: crate::agent::timeout_resolver::BackendTier,
) -> Option<Duration> {
    // CLI-Anything 的 `app_cli` 可能执行导出/批处理（LibreOffice 转 PDF、GIMP 渲染、
    // Blender 生成脚本等），默认 30s 会误杀；内部还有 120s 兜底，外层给 300s 余量。
    // 模型若显式给 `timeout_sec`，resolver 的 ① 层已经优先返回，不会被这里覆盖。
    if name == "computer_use"
        && arguments
            .get("action")
            .is_some_and(|action| action.trim().eq_ignore_ascii_case("app_cli"))
    {
        return Some(Duration::from_secs(300));
    }
    if name == "shell_exec" {
        if let Some(command) = arguments.get("command") {
            let command = command.to_ascii_lowercase();
            const LONG_COMMANDS: &[&str] = &[
                "cargo build",
                "cargo test",
                "cargo clippy",
                "npm install",
                "npm ci",
                "npm run build",
                "npm run test",
                "pnpm install",
                "yarn install",
                "pip install",
                "pytest",
                "vitest",
                "cmake",
                "docker build",
                "dotnet build",
                "gradle",
                "mvn ",
                "go build",
                "go test",
                "playwright",
                "cypress",
                "make ",
            ];
            if LONG_COMMANDS.iter().any(|hint| command.contains(hint)) {
                return Some(Duration::from_secs(900));
            }
        }
    }
    if backend == crate::agent::timeout_resolver::BackendTier::Mcp {
        return Some(Duration::from_secs(MCP_TIER_FLOOR_SECS));
    }
    None
}

/// 按工具名给出默认超时（R14）。
///
/// 历史缺陷：所有工具统一 30s。对**长任务工具**（媒体转码、3D 渲染、Office 批处理）
/// 这不是「保护」而是「必杀」—— 一段 2 分钟的视频转码在 30s 被强杀，用户看到的是
/// 「工具超时」，而真实原因是超时预算给错了。这类工具的正确做法是给足预算，并让
/// 工具自己按操作类型再收紧（如 `media probe` 内部只用 30s）。
///
/// 只放宽**确定性长任务**；`shell_exec` 等任意命令执行仍保持默认值（它的风险不在
/// 耗时而在副作用，放宽超时只会扩大影响窗口）。
pub fn default_timeout_for(name: &str) -> Duration {
    match name {
        // 媒体转码/抽帧：540s 内部预算 + 外层余量
        "media" => Duration::from_secs(600),
        // 3D 渲染（Blender 桥接入后使用）
        "blender" => Duration::from_secs(900),
        // Office COM 批处理（大批量表格/幻灯片常见数十秒）
        "office_automation" => Duration::from_secs(180),
        // 云端生图：主流服务商 1024×1024 单张 10–60s，高清/多张会到分钟级。
        "image_generate" => Duration::from_secs(300),
        // 云端生视频：一段 5–10s 的视频常见 1–5 分钟，且上游会排队。
        "video_generate" => Duration::from_secs(600),
        // 本地生视频：逐帧渲染 + x264 编码，长代码/长时长会到分钟级。
        "code_video" | "web_video" => Duration::from_secs(600),
        // Manim 首次渲染要编译场景 + 排版，给足时间。
        "manim_video" => Duration::from_secs(900),
        // 云端 ASR/TTS：长音频转写常见分钟级。
        "audio_transcribe" | "audio_speak" => Duration::from_secs(360),
        // 操作回放：按录制时间轴逐事件重放，60s 的宏 + 循环会超过默认 30s。
        "auto_replay" => Duration::from_secs(600),
        // 录制只做启动/停止（真正的录制在后台进程里），无需放宽。
        _ => Duration::from_secs(30),
    }
}

/// 按工具名推断后端档。
///
/// 只对**名字足以判定后端**的工具给出档位，其余一律
/// [`BackendTier::Default`]（不下调也不上调）。
///
/// MCP 工具名由远端 server 决定、经
/// [`crate::mcp::client::sanitize_mcp_tool_name`] 清洗后与内置工具**无法区分**，
/// 因此这里**不猜** —— 确实知道后端的调用方请用 [`ToolCall::new_with_backend`]
/// 显式传 [`BackendTier::Mcp`]，否则 MCP 档不会被自动命中（这是已知边界，不是漏做）。
pub(crate) fn backend_tier_for(name: &str) -> crate::agent::timeout_resolver::BackendTier {
    use crate::agent::timeout_resolver::BackendTier;
    match name {
        "shell_exec" => BackendTier::Terminal,
        "computer_use" => BackendTier::ComputerUse,
        _ => BackendTier::Default,
    }
}

// ---------------------------------------------------------------------------
// P3-1 长任务熔断：命中即「暂停 + 给出可回滚点」，不直接 abort 整个任务
// ---------------------------------------------------------------------------
//
// 三条判定（确定性、纯内存，不依赖模型/网络）：
// 1. 连续 5 次工具错误（`Error` 与 `Timeout` 都算失败）；
// 2. 60 秒窗口内错误率 > 15%（且窗口样本数 ≥ [`CIRCUIT_MIN_WINDOW_SAMPLES`]，
//    单点噪声不判熔断——连续错另有第 1 条的 5 连门槛）；
// 3. 同参数连续 3 步（参数指纹相同）判死循环。
//
// 命中后熔断器**只暂停**：返回 [`CircuitVerdict`]，其中 `checkpoint_id` 指向该任务的
// checkpoint（回滚点）；配合 [`CircuitBreaker::pause`] 把 checkpoint 状态置为
// `paused_for_rollback`，由操作员决定回滚 / 重放。已完成步骤不丢弃，任务不整单作废。

/// 连续工具错误触发阈值。
pub const CIRCUIT_MAX_CONSECUTIVE_ERRORS: usize = 5;
/// 错误率统计窗口（毫秒）。
pub const CIRCUIT_ERROR_WINDOW_MS: u64 = 60_000;
/// 窗口内错误率阈值（严格大于才触发）。
pub const CIRCUIT_ERROR_RATE: f64 = 0.15;
/// 窗口统计的最小样本数：低于此数不按错误率判定（太少样本的比率没有统计意义）。
pub const CIRCUIT_MIN_WINDOW_SAMPLES: usize = 8;
/// 同参数连续步数阈值。
pub const CIRCUIT_MAX_REPEAT_STEPS: usize = 3;

/// 熔断原因（三选一，可诊断、可审计）。
#[derive(Debug, Clone, PartialEq)]
pub enum CircuitReason {
    /// 连续工具错误
    ConsecutiveErrors {
        /// 连续错误数（≥ [`CIRCUIT_MAX_CONSECUTIVE_ERRORS`]）
        count: usize,
    },
    /// 窗口内错误率超阈值
    ErrorRate {
        /// 窗口内错误次数
        errors: usize,
        /// 窗口内调用次数
        calls: usize,
        /// 实际错误率
        rate: f64,
    },
    /// 同参数连续重复（疑似死循环）
    RepeatedParameters {
        /// 参数指纹
        fingerprint: String,
        /// 连续步数（≥ [`CIRCUIT_MAX_REPEAT_STEPS`]）
        steps: usize,
    },
}

impl std::fmt::Display for CircuitReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CircuitReason::ConsecutiveErrors { count } => {
                write!(
                    f,
                    "连续 {count} 次工具错误（阈值 {CIRCUIT_MAX_CONSECUTIVE_ERRORS}）"
                )
            }
            CircuitReason::ErrorRate {
                errors,
                calls,
                rate,
            } => write!(
                f,
                "60 秒窗口错误率 {:.2}%（{errors}/{calls}），阈值 {:.0}%",
                rate * 100.0,
                CIRCUIT_ERROR_RATE * 100.0
            ),
            CircuitReason::RepeatedParameters { fingerprint, steps } => write!(
                f,
                "同参数连续 {steps} 步（指纹 {fingerprint}），阈值 {CIRCUIT_MAX_REPEAT_STEPS}"
            ),
        }
    }
}

/// 熔断判定结果。
///
/// `tripped == true` 表示「暂停」：`checkpoint_id` 是可回滚点（任务 checkpoint 标识），
/// 调用方应中断当前回合、把控制权交回操作员；**不得**直接丢弃任务。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CircuitVerdict {
    /// 是否熔断
    pub tripped: bool,
    /// 熔断原因（未熔断时为 `None`）
    pub reason: Option<CircuitReason>,
    /// 可回滚点（任务 checkpoint 标识；未熔断时为 `None`）
    pub checkpoint_id: Option<String>,
}

impl CircuitVerdict {
    /// 未熔断。
    pub fn ok() -> Self {
        Self::default()
    }
}

/// 长任务熔断器（每条任务一个；观察工具回路的逐步结果）。
///
/// 用法（工具回路每步调用一次）：
/// ```ignore
/// let verdict = breaker.observe(&call, &result, task_checkpoint::now_ms());
/// if verdict.tripped {
///     breaker.pause(&store);          // 落盘可回滚点
///     // 暂停本任务、把 verdict 交给 UI / 操作员，而不是 abort
/// }
/// ```
#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    task_id: String,
    consecutive_errors: usize,
    /// 窗口样本：`(发生时刻 ms, 是否成功)`
    window: VecDeque<(u64, bool)>,
    last_fingerprint: Option<String>,
    repeated_steps: usize,
    tripped: Option<CircuitReason>,
}

impl CircuitBreaker {
    /// 为某任务创建熔断器（`task_id` 同时是 checkpoint 标识）。
    pub fn new(task_id: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            consecutive_errors: 0,
            window: VecDeque::new(),
            last_fingerprint: None,
            repeated_steps: 0,
            tripped: None,
        }
    }

    /// 所属任务（= checkpoint 标识 / 可回滚点）。
    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    /// 是否已熔断（暂停中）。
    pub fn is_tripped(&self) -> bool {
        self.tripped.is_some()
    }

    /// 记录一步工具调用结果并返回当前判定。
    ///
    /// `at_ms` 由调用方显式传入（一般取 `task_checkpoint::now_ms()`），便于离线单测
    /// 复现任意时间线，不读系统时钟。
    pub fn observe(&mut self, call: &ToolCall, result: &ToolResult, at_ms: u64) -> CircuitVerdict {
        let failed = result.is_error() || result.is_timeout();
        self.consecutive_errors = if failed {
            self.consecutive_errors + 1
        } else {
            0
        };

        let fingerprint = tool_fingerprint(&call.name, &call.arguments);
        if self.last_fingerprint.as_deref() == Some(fingerprint.as_str()) {
            self.repeated_steps += 1;
        } else {
            self.last_fingerprint = Some(fingerprint);
            self.repeated_steps = 1;
        }

        self.window.push_back((at_ms, !failed));
        // 只保留最近 60 秒的样本：更早的错误不得计入当前错误率（否则一次历史抖动会永久拉高）。
        let cutoff = at_ms.saturating_sub(CIRCUIT_ERROR_WINDOW_MS);
        while let Some(&(ts, _)) = self.window.front() {
            if ts < cutoff {
                self.window.pop_front();
            } else {
                break;
            }
        }

        if self.tripped.is_none() {
            if self.consecutive_errors >= CIRCUIT_MAX_CONSECUTIVE_ERRORS {
                self.tripped = Some(CircuitReason::ConsecutiveErrors {
                    count: self.consecutive_errors,
                });
            } else {
                let calls = self.window.len();
                let errors = self.window.iter().filter(|(_, ok)| !ok).count();
                let rate = if calls == 0 {
                    0.0
                } else {
                    errors as f64 / calls as f64
                };
                if calls >= CIRCUIT_MIN_WINDOW_SAMPLES && rate > CIRCUIT_ERROR_RATE {
                    self.tripped = Some(CircuitReason::ErrorRate {
                        errors,
                        calls,
                        rate,
                    });
                } else if self.repeated_steps >= CIRCUIT_MAX_REPEAT_STEPS {
                    self.tripped = Some(CircuitReason::RepeatedParameters {
                        fingerprint: self.last_fingerprint.clone().unwrap_or_default(),
                        steps: self.repeated_steps,
                    });
                }
            }
        }

        self.verdict()
    }

    /// 当前判定（不推进状态）。
    pub fn verdict(&self) -> CircuitVerdict {
        match &self.tripped {
            Some(reason) => CircuitVerdict {
                tripped: true,
                reason: Some(reason.clone()),
                checkpoint_id: Some(self.task_id.clone()),
            },
            None => CircuitVerdict::ok(),
        }
    }

    /// 操作员确认回滚 / 重放后恢复：清空计数、窗口与熔断态，重新度量。
    pub fn resume(&mut self) {
        self.consecutive_errors = 0;
        self.window.clear();
        self.last_fingerprint = None;
        self.repeated_steps = 0;
        self.tripped = None;
    }

    /// 把回滚点落盘：checkpoint 状态置为 `paused_for_rollback`。
    ///
    /// 任务尚未建立 checkpoint 时返回 `None`（不凭空造一份，避免伪造回滚点）。
    pub fn pause(&self, store: &CheckpointStore) -> Option<TaskCheckpoint> {
        store.pause_for_rollback(&self.task_id)
    }

    /// 熔断后的运行时处置：把「可回滚点」真正落到磁盘，再返回该 checkpoint。
    ///
    /// 与 [`CircuitBreaker::pause`] 的区别：工具回路是**长任务**，往往在熔断前并未
    /// 显式建立 checkpoint。此时 `pause` 会返回 `None` —— 等于对外宣称「有回滚点」
    /// 却查无此项。这里先建一份再置为 `paused_for_rollback`，让返回的
    /// `checkpoint_id` 真实可查、可回滚 / 可重放。
    ///
    /// 只在熔断时调用，正常回路零磁盘 IO。
    pub fn pause_with_rollback_point(
        &self,
        store: &CheckpointStore,
        session_id: &str,
        title: &str,
    ) -> Option<TaskCheckpoint> {
        if store.get(&self.task_id).is_none() {
            store
                .record(TaskCheckpoint::new(self.task_id.clone(), session_id, title))
                .ok()?;
        }
        store.pause_for_rollback(&self.task_id)
    }
}

/// 工具回路「每执行一个工具调用后」的唯一收口：把 `(调用, 结果)` 按顺序喂给熔断器。
///
/// - 下标对齐：`results[i]` 必须是 `calls[i]` 的结果（两个回路都按同序收集）；
/// - 命中即停：已判定熔断时后续步骤不再计入（避免同一条 turn 反复改写原因）；
/// - `at_ms` 由调用方显式传入（生产传 `task_checkpoint::now_ms()`），离线单测可复现任意时间线。
///
/// 返回 `verdict.tripped == true` 时，调用方应落回滚点（
/// [`CircuitBreaker::pause_with_rollback_point`]）并把「已暂停 + checkpoint_id + reason」
/// 返回给上层，而不是继续跑或 abort 进程。
pub fn observe_tool_steps(
    breaker: &mut CircuitBreaker,
    calls: &[ToolCall],
    results: &[ToolResult],
    at_ms: u64,
) -> CircuitVerdict {
    let mut verdict = breaker.verdict();
    for (call, result) in calls.iter().zip(results.iter()) {
        verdict = breaker.observe(call, result, at_ms);
        if verdict.tripped {
            break;
        }
    }
    verdict
}

/// 熔断判定是否应让任务**真正停车**（暂停 + 落回滚点）。
///
/// 三条判定里只有「错误驱动」的两条（连续错误 / 窗口错误率）归熔断器裁决。
/// 「同参数连续 3 步」在工具回路里**已由 `stream_loop` 的 doom-loop 两档机制负责**
/// （3 步注入纠正提示、5 步才硬中止）——若熔断器也在 3 步停车，就把「纠错层」
/// 变成死代码，并重演 v0.2.10 修过的缺陷（正常的同名同参连续调用被误杀）。
///
/// 故这里对 `RepeatedParameters` 返回 `false`：调用方应把该轨迹交回 doom-loop，
/// 并复位熔断器（否则一次重复会永久占住熔断态，后面的错误驱动判定再也报不出来）。
pub fn pauses_task(verdict: &CircuitVerdict) -> bool {
    verdict.tripped
        && !matches!(
            verdict.reason.as_ref(),
            Some(CircuitReason::RepeatedParameters { .. })
        )
}

/// 工具参数指纹（确定性 FNV-1a 64，与进程/哈希种子无关）。
///
/// 键排序后拼接，故 `HashMap` 插入顺序不影响结果；同「工具名 + 参数集合」恒等。
/// 只用于判「同参数连续重复」，不承担安全职责（不替代审批/沙箱）。
pub fn tool_fingerprint(name: &str, arguments: &HashMap<String, String>) -> String {
    let mut pairs: Vec<(&str, &str)> = arguments
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    pairs.sort_unstable();
    let mut canonical = String::with_capacity(name.len() + 1);
    canonical.push_str(name);
    for (k, v) in pairs {
        canonical.push('\u{1e}');
        canonical.push_str(k);
        canonical.push('=');
        canonical.push_str(v);
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in canonical.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod timeout_policy_tests {
    use super::*;

    #[test]
    fn long_running_tools_get_a_budget_they_can_finish_in() {
        // 回归：统一 30s 会把真实转码/渲染/批处理强杀，用户看到「超时」而非真实原因。
        assert!(default_timeout_for("media") >= Duration::from_secs(300));
        assert!(default_timeout_for("blender") >= Duration::from_secs(600));
        assert!(default_timeout_for("office_automation") > Duration::from_secs(30));
    }

    #[test]
    fn ordinary_and_dangerous_tools_keep_the_short_default() {
        // shell_exec 的风险在副作用而非耗时，放宽超时只会扩大影响窗口。
        for name in ["shell_exec", "read_file", "grep", "web_fetch", "browser"] {
            assert_eq!(
                default_timeout_for(name),
                Duration::from_secs(30),
                "{name} 不应被放宽超时"
            );
        }
    }

    #[test]
    fn tool_call_new_uses_the_policy() {
        let call = ToolCall::new("media", HashMap::new());
        assert_eq!(call.timeout, default_timeout_for("media"));
        // 显式覆盖仍然优先（调用方说了算）
        let call = ToolCall::new("media", HashMap::new()).with_timeout(Duration::from_secs(5));
        assert_eq!(call.timeout, Duration::from_secs(5));
    }

    #[test]
    fn model_declared_timeout_sec_is_actually_honored() {
        // 回归：模型写 timeout_sec=600，外层却按 30s 掐死。
        let mut args = HashMap::new();
        args.insert("command".to_string(), "python slow.py".to_string());
        args.insert("timeout_sec".to_string(), "600".to_string());
        let call = ToolCall::new("shell_exec", args);
        assert!(
            call.timeout >= Duration::from_secs(600),
            "{:?}",
            call.timeout
        );
    }

    #[test]
    fn long_build_commands_get_a_longer_budget() {
        let mut args = HashMap::new();
        args.insert("command".to_string(), "cargo test --all".to_string());
        let call = ToolCall::new("shell_exec", args);
        assert!(
            call.timeout >= Duration::from_secs(600),
            "{:?}",
            call.timeout
        );

        // 普通命令仍走保守默认，不因为一次长任务把所有 shell 放宽。
        let mut quick = HashMap::new();
        quick.insert("command".to_string(), "ls -la".to_string());
        assert_eq!(
            ToolCall::new("shell_exec", quick).timeout,
            Duration::from_secs(30)
        );
    }

    #[test]
    fn timeout_source_is_reported_for_diagnosis() {
        use crate::agent::timeout_resolver::TimeoutSource;
        // 静态默认：排障时必须能一眼看出预算不是被谁偷偷放宽的。
        let call = ToolCall::new("media", HashMap::new());
        assert_eq!(call.timeout_source, TimeoutSource::StaticDefault);
        // 调用方硬覆盖必须换标签，否则日志会把「人工设定」误报成「策略推断」。
        let call = call.with_timeout(Duration::from_secs(5));
        assert_eq!(call.timeout_source, TimeoutSource::CallerOverride);
        // 模型声明走 ① 层。
        let mut args = HashMap::new();
        args.insert("timeout_sec".to_string(), "120".to_string());
        assert_eq!(
            ToolCall::new("shell_exec", args).timeout_source,
            TimeoutSource::ModelDeclared
        );
        // 长命令特征命中后端档（不是静态默认）。
        let mut build = HashMap::new();
        build.insert("command".to_string(), "cargo build".to_string());
        assert_eq!(
            ToolCall::new("shell_exec", build).timeout_source,
            TimeoutSource::BackendTier
        );
    }

    #[test]
    fn mcp_backend_tier_raises_the_floor_but_never_lowers() {
        use crate::agent::timeout_resolver::BackendTier;
        // MCP 档只对显式声明生效；不声明时不得凭空抬高内置工具的预算。
        let plain = ToolCall::new("read_file", HashMap::new());
        let mcp = ToolCall::new_with_backend("read_file", HashMap::new(), BackendTier::Mcp);
        assert_eq!(plain.timeout, Duration::from_secs(30));
        assert!(
            mcp.timeout >= Duration::from_secs(60),
            "MCP 冷启动必须高于 30s 默认：{:?}",
            mcp.timeout
        );
        // 不得把已经很高的静态默认改小。
        let long = ToolCall::new_with_backend("blender", HashMap::new(), BackendTier::Mcp);
        assert_eq!(long.timeout, default_timeout_for("blender"));
    }
}

/// 工具循环默认工具缓存容量（FIFO 上限：超出仅淘汰最旧条目、不影响命中正确性）。
const DEFAULT_TOOL_CACHE_CAP: usize = 64;

/// 工具循环
///
/// 管理工具调用的执行生命周期，支持顺序和并行执行策略。
pub struct ToolCycle {
    /// 最大工具循环次数
    max_iterations: u32,
    /// 最大并行工具数
    max_concurrent: usize,
    /// 默认超时时间
    default_timeout: Duration,
    /// 工具注册表
    registry: Arc<ToolRegistry>,
    /// 所属会话 key（P2-3）：会话级提权按它查台账；`None` = 无会话上下文
    /// （CLI / 子智能体），此时提权一律不生效（fail-closed）。
    session_key: Option<String>,
    /// 幂等工具结果缓存：默认构造即注入（W-3，接 P-12 `ToolCache`）。注入后每次
    /// 工具调用同 (tool,args) 命中即返回缓存、不再重跑底层工具；非幂等（写/发/删/建）
    /// 与失败结果不入缓存（诚实，不掩盖瞬时失败）。跨轮/跨会话共享需显式 `with_tool_cache`
    /// 注入同一 `Arc<ToolCache>`。
    tool_cache: Option<Arc<ToolCache>>,
    /// 工具输出压缩器（W-4，接 P-12 `ToolCompressor`）：默认构造即注入。大体积工具输出
    /// （长日志/大 JSON/diff）经确定性压缩后进入上下文，缩小上下文、放大前缀缓存命中率；
    /// 原文按内容指纹存入内存 LRU，模型可经 `retrieve_full` 取回（CCR 可逆）。
    tool_compressor: Option<Arc<ToolCompressor>>,
    /// 是否无人值守上下文（routine / webhook / 团队节点等没人逐个确认的场景）。
    /// 默认 `false`（交互会话）；无人值守时按
    /// [`crate::guard::approval_policy`] 的白名单层判定：只读/幂等不打断，写类仍审批。
    unattended: bool,
    /// 可选审批门注入；默认仍使用进程级 `agent_gate()`。
    approval_gate: Option<Arc<crate::guard::gateway::ApprovalGate>>,
    /// 工作区根：参数级「跨领地」判定的唯一事实源。
    /// scoped 注册表自动继承其根；普通注册表可由宿主显式注入。
    workspace: Option<PathBuf>,
}

impl ToolCycle {
    /// 创建新的工具循环（默认注入幂等工具结果缓存，W-3）。
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        // 单批工具调用上限**不再从「轮数」推导**：轮数已可无上限（哨兵），
        // 按它取批量上限会把「一次模型调用」放大到 `u32::MAX`。
        // 这里改用明确的有限常量 24（历史 Standard 档取值），既容得下
        // 「模型一次读完一组文件」的合法批量，又始终有界。
        // 调用方仍可用 [`ToolCycle::set_max_iterations`] 按实际任务收窄/放宽。
        let batch_cap: u32 = DEFAULT_BATCH_CAP;
        let workspace = registry.workspace_root().map(Path::to_path_buf);
        Self {
            max_iterations: batch_cap,
            max_concurrent: DEFAULT_MAX_CONCURRENT,
            default_timeout: Duration::from_secs(30),
            registry,
            session_key: None,
            tool_cache: Some(Arc::new(ToolCache::with_default_policy(
                DEFAULT_TOOL_CACHE_CAP,
                None,
            ))),
            tool_compressor: Some(Arc::new(ToolCompressor::default())),
            unattended: false,
            approval_gate: None,
            workspace,
        }
    }

    /// 标记本次工具回路是否处于无人值守上下文（默认 `false`）。
    ///
    /// 只有**确实没人逐个确认**的运行才应打开：routine / webhook 触发的后台任务、
    /// 团队 DAG 节点等。打开后只读/幂等工具走白名单不再打断，写类与跨领地操作
    /// 仍然 100% 走审批（见 [`crate::guard::approval_policy`] 第三层）。
    pub fn with_unattended(mut self, unattended: bool) -> Self {
        self.unattended = unattended;
        self
    }

    /// 注入审批门；不注入时保持进程级 `agent_gate()` 的原有行为。
    pub fn with_approval_gate(mut self, gate: Arc<crate::guard::gateway::ApprovalGate>) -> Self {
        self.approval_gate = Some(gate);
        self
    }

    /// 注入工作区根（普通注册表没有 scoped 根时使用）。
    ///
    /// 根只参与执行前的策略判定，不改变工具自身的路径解析；两者必须由调用方
    /// 从同一来源注入，不能各猜一份。
    pub fn with_workspace(mut self, workspace: impl Into<PathBuf>) -> Self {
        self.workspace = Some(workspace.into());
        self
    }

    /// 绑定会话 key（P2-3）：审批旁路按会话生效，必须先知道自己在哪个会话里。
    pub fn with_session(mut self, session: Option<String>) -> Self {
        self.session_key = session;
        self
    }

    /// 注入共享幂等工具结果缓存（覆盖默认实例，用于跨轮/跨会话复用同一缓存）。
    pub fn with_tool_cache(mut self, cache: Arc<ToolCache>) -> Self {
        self.tool_cache = Some(cache);
        self
    }

    /// 注入共享工具输出压缩器（覆盖默认实例，用于跨轮/跨会话复用同一压缩器与 CCR 原文库）。
    pub fn with_tool_compressor(mut self, compressor: Arc<ToolCompressor>) -> Self {
        self.tool_compressor = Some(compressor);
        self
    }

    /// 执行工具调用（默认并行执行）
    pub async fn execute(&self, tool_calls: Vec<ToolCall>) -> Result<Vec<ToolResult>> {
        self.execute_parallel(tool_calls).await
    }

    /// 顺序执行工具调用
    ///
    /// 按顺序依次执行每个工具调用，前一个完成后才执行下一个。
    pub async fn execute_sequential(&self, tool_calls: Vec<ToolCall>) -> Result<Vec<ToolResult>> {
        if tool_calls.len() > self.max_iterations as usize {
            return Err(anyhow!(
                "Too many tool calls: {} (max: {})",
                tool_calls.len(),
                self.max_iterations
            ));
        }

        let mut results = Vec::with_capacity(tool_calls.len());

        for call in tool_calls {
            let result = dispatch_cached(
                DispatchServices {
                    cache: self.tool_cache.clone(),
                    compressor: self.tool_compressor.clone(),
                    registry: self.registry.clone(),
                },
                DispatchContext {
                    session_key: self.session_key.as_deref(),
                    unattended: self.unattended,
                    approval_gate: self.approval_gate.clone(),
                    workspace: self.workspace.as_deref(),
                },
                &call.name,
                &call.arguments,
                OuterTimeout {
                    budget: call.timeout,
                    explicit: call.timeout_explicit,
                },
            )
            .await;
            results.push(result);
        }

        Ok(results)
    }

    /// 并行执行工具调用
    ///
    /// 使用 tokio::spawn 并发执行所有工具调用，通过 Semaphore 控制并发数。
    pub async fn execute_parallel(&self, tool_calls: Vec<ToolCall>) -> Result<Vec<ToolResult>> {
        if tool_calls.len() > self.max_iterations as usize {
            return Err(anyhow!(
                "Too many tool calls: {} (max: {})",
                tool_calls.len(),
                self.max_iterations
            ));
        }

        let semaphore = Arc::new(Semaphore::new(self.max_concurrent));
        let mut handles = Vec::with_capacity(tool_calls.len());
        // 回合锚点必须跨 `tokio::spawn` 重新注入（task-local 不继承）；
        // 取不到时保持与串行路径一致的旧降级行为。
        let turn_anchor = crate::session::turn_anchor::current();
        // 思考档位同理：工具内部的 LLM 调用（research / vision 等）在 spawn 出来的
        // 任务里读 `current_turn_effort()`，不重新注入就会退回构造器兜底档，
        // 用户本轮拖到哪一档都无效。
        let turn_effort = crate::model::thinking::current_turn_effort();
        // 用量/产物归属同理：`SESSION` / `METER_SESSION` / `RUN_ID` 也是 task-local。
        // 工具内部的 LLM 调用按 `current_session()` 记账、文件工具按它登记产物；
        // 不重新注入时串行路径能记到本会话，并行路径却落进空会话（产物列表与会话用量都漏）。
        let usage_session = crate::usage::SESSION.try_with(|s| s.clone()).ok();
        let usage_meter = crate::usage::METER_SESSION.try_with(|s| s.clone()).ok();
        let usage_run = crate::usage::current_run();

        for call in tool_calls {
            let sem = semaphore.clone();
            let name = call.name.clone();
            let args = call.arguments.clone();
            let timeout = OuterTimeout {
                budget: call.timeout,
                explicit: call.timeout_explicit,
            };
            let registry = self.registry.clone();
            let cache = self.tool_cache.clone();
            let session_key = self.session_key.clone();
            let anchor = turn_anchor.clone();
            let effort = turn_effort;
            let usage_session = usage_session.clone();
            let usage_meter = usage_meter.clone();
            let usage_run = usage_run.clone();
            let unattended = self.unattended;
            let approval_gate = self.approval_gate.clone();
            let workspace = self.workspace.clone();

            let comp = self.tool_compressor.clone();
            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await;
                let fut = dispatch_cached(
                    DispatchServices {
                        cache,
                        compressor: comp,
                        registry,
                    },
                    DispatchContext {
                        session_key: session_key.as_deref(),
                        unattended,
                        approval_gate,
                        workspace: workspace.as_deref(),
                    },
                    &name,
                    &args,
                    timeout,
                );
                let anchored = async move {
                    match anchor {
                        Some(anchor) => crate::session::turn_anchor::scope(anchor, fut).await,
                        None => fut.await,
                    }
                };
                let metered = async move {
                    match usage_meter {
                        Some(meter) => crate::usage::METER_SESSION.scope(meter, anchored).await,
                        None => anchored.await,
                    }
                };
                let attributed = async move {
                    match usage_session {
                        Some(session) => crate::usage::SESSION.scope(session, metered).await,
                        None => metered.await,
                    }
                };
                let costed = async move {
                    match usage_run {
                        Some(run) => crate::usage::RUN_ID.scope(run, attributed).await,
                        None => attributed.await,
                    }
                };
                crate::model::thinking::scoped_effort(effort, costed).await
            });

            handles.push(handle);
        }

        let mut results = Vec::with_capacity(handles.len());
        for handle in handles {
            match handle.await {
                Ok(result) => results.push(result),
                Err(e) => results.push(ToolResult::Error {
                    message: format!("Task join error: {}", e),
                    code: "JOIN_ERROR".to_string(),
                }),
            }
        }

        Ok(results)
    }

    /// 单工具调用（带超时）
    async fn call_tool_with_timeout(
        &self,
        name: &str,
        args: &HashMap<String, String>,
        timeout: Duration,
    ) -> ToolResult {
        dispatch_cached(
            DispatchServices {
                cache: self.tool_cache.clone(),
                compressor: self.tool_compressor.clone(),
                registry: self.registry.clone(),
            },
            DispatchContext {
                session_key: self.session_key.as_deref(),
                unattended: self.unattended,
                approval_gate: self.approval_gate.clone(),
                workspace: self.workspace.as_deref(),
            },
            name,
            args,
            OuterTimeout {
                budget: timeout,
                explicit: true,
            },
        )
        .await
    }

    /// 单工具调用（使用默认超时）
    ///
    /// 调用单个工具，带超时控制。
    pub async fn call_tool(&self, name: &str, args: &HashMap<String, String>) -> ToolResult {
        self.call_tool_with_timeout(name, args, self.default_timeout)
            .await
    }

    /// 设置最大循环次数
    pub fn set_max_iterations(&mut self, n: u32) {
        self.max_iterations = n;
    }

    /// 设置最大并行数
    pub fn set_max_concurrent(&mut self, n: usize) {
        self.max_concurrent = n;
    }

    /// 获取最大循环次数
    pub fn max_iterations(&self) -> u32 {
        self.max_iterations
    }

    /// 获取最大并行数
    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    /// 获取默认超时时间
    pub fn default_timeout(&self) -> Duration {
        self.default_timeout
    }
}

/// 内部工具执行函数
///
/// 检查工具是否在注册表中，然后执行。
async fn execute_tool_internal(
    registry: &ToolRegistry,
    name: &str,
    args: &HashMap<String, String>,
) -> Result<ToolResult> {
    // 模式门控（MSC-2）：Plan（只读探索）模式在**工具执行链路上**硬拒绝写类工具，
    // 使 `mode.switch` 切到 Plan 后真实拒绝修改类动作，而非仅注入提示段。
    // 非 Plan 模式不受影响（读一次全局运行时模式，零行为回归）。
    if crate::mode::runtime_denies_tool(name) {
        return Ok(ToolResult::Error {
            message: format!("Plan 模式（只读探索）禁止执行写类工具：{name}"),
            code: "MODE_DENIED".to_string(),
        });
    }
    // 先检查本地工具
    if registry.has_tool(name) {
        // 本地工具经 get_tool 返回 None，走 execute_local_tool；
        // MCP 工具经 get_tool 命中后走其 execute（与 chain::executor 一致）。
        if let Some(tool) = registry.get_tool(name) {
            return tool.execute(args).await;
        }
        return registry.execute_local_tool(name, args).await;
    }

    Err(anyhow!("Tool '{}' not found in registry", name))
}

/// 经幂等工具缓存分派单次工具调用（W-3，接 P-12 `ToolCache`）。
///
/// - 注入缓存时：相同 (tool,args) 命中即返回缓存结果、不再重跑底层工具；未命中执行
///   `execute_tool_internal` 并按「幂等 + 成功」门控回填缓存（非幂等/失败不缓存，诚实）。
/// - 未注入缓存时：退化为直接超时包装执行，语义与旧 `call_tool` 一致。
/// 若注入了压缩器则压缩工具结果，否则原样返回（确定性、无副作用）。
#[allow(clippy::doc_lazy_continuation)] // 单行续写文档，非列表项
fn maybe_compress(
    compressor: &Option<Arc<ToolCompressor>>,
    name: &str,
    r: ToolResult,
) -> ToolResult {
    match compressor {
        Some(c) => c.compress(name, &r),
        None => r,
    }
}

/// 外层兜底预算 + 是否显式指定（打包成结构，避免 `dispatch_cached` 参数过多）。
#[derive(Debug, Clone, Copy)]
struct OuterTimeout {
    budget: Duration,
    explicit: bool,
}

struct DispatchServices {
    cache: Option<Arc<ToolCache>>,
    compressor: Option<Arc<ToolCompressor>>,
    registry: Arc<ToolRegistry>,
}

struct DispatchContext<'a> {
    session_key: Option<&'a str>,
    unattended: bool,
    approval_gate: Option<Arc<crate::guard::gateway::ApprovalGate>>,
    workspace: Option<&'a Path>,
}

/// 参数解析失败时的显式拒绝（原始文本由 `runtime::parse_tool_args` 保留）。
///
/// 必须在缓存 / 审批 / 执行之前返回：非法参数不该进工具缓存，也不该弹审批卡。
fn invalid_arguments_error(args: &HashMap<String, String>) -> Option<ToolResult> {
    let raw = args.get(crate::agent::runtime::PARSE_ERROR_KEY)?;
    let preview: String = raw.chars().take(500).collect();
    Some(ToolResult::Error {
        message: format!("工具参数不是合法 JSON 对象，未执行。收到的原始参数：{preview}"),
        code: crate::tools::error_codes::TOOL_ARGUMENTS_INVALID.to_string(),
    })
}

async fn dispatch_cached(
    services: DispatchServices,
    context: DispatchContext<'_>,
    name: &str,
    args: &HashMap<String, String>,
    timeout: OuterTimeout,
) -> ToolResult {
    // 观测埋点：只影响**下一次**同类调用的预算，不改变本次结果。
    // 放在这里而不是两个执行入口，是因为串行与并行都必过本函数（单一埋点）。
    let started = std::time::Instant::now();
    let key = crate::agent::timeout_learning::observation_key(name, args);
    let result = dispatch_cached_inner(services, context, name, args, timeout).await;
    let timed_out = result.is_timeout();
    crate::agent::timeout_learning::global().record(&key, started.elapsed(), timed_out);
    result
}

async fn dispatch_cached_inner(
    services: DispatchServices,
    context: DispatchContext<'_>,
    name: &str,
    args: &HashMap<String, String>,
    timeout: OuterTimeout,
) -> ToolResult {
    if let Some(result) = invalid_arguments_error(args) {
        return result;
    }
    let DispatchServices {
        cache,
        compressor,
        registry,
    } = services;
    let DispatchContext {
        session_key,
        unattended,
        approval_gate,
        workspace,
    } = context;
    // 外层只作兜底：内层有声明预算时，外层 = 内层 + max(10%, 250ms)，
    // 让内层在自己的预算内完成重试与退避；显式 timeout 原样尊重。
    let timeout =
        registry
            .reliability_handle()
            .outer_guard_budget(name, timeout.budget, timeout.explicit);
    // 0) 高危闸门（P0-4）：**必须在超时包裹之外**。
    //
    // `execute_tool_internal` 被 `tokio::time::timeout(t, …)` 包着，而 t 是工具自身
    // 的超时（默认 30s），短于审批门的 60s 超时 —— 审批若放在里面，用户在第 45 秒
    // 点「允许」时工具早已被判 Timeout，批准永远到不了执行。故在超时之外先挂起审批。
    //
    // Plan 模式下写类工具会被 `execute_tool_internal` 硬拒，这里先跳过闸门，
    // 避免「先弹确认卡、批准后又被模式拒绝」这种浪费用户操作的顺序。
    if !crate::mode::runtime_denies_tool(name) {
        // 编队硬隔离先于审批：越权调用直接按 SCOPE_* 记账，不弹卡、不执行，
        // 让 bridge 的 denial_limit 能观察到真实越权次数并触发自动回退。
        if let Some(blocked) = registry.preflight_scope(name, args) {
            return blocked;
        }
        let turn = crate::session::turn_anchor::current().map(|anchor| anchor.turn);
        let scope = ApprovalScope {
            gate: approval_gate.unwrap_or_else(crate::guard::gateway::agent_gate),
            host_present: crate::guard::gateway::agent_approval_host_present(),
            session_key,
            turn: turn.as_deref(),
            task: None,
            unattended,
            bus: None,
            workspace,
        };
        if let Some(blocked) = suspend_with_risk(&scope, name, args, false).await {
            return blocked;
        }
    }
    if let Some(cache) = &cache {
        // 缓存键用独立副本，执行闭包用另一副本，避免与 execute_cached 的 & 借用冲突。
        let key_tool = name.to_string();
        let key_args = args.clone();
        let exec_tool = key_tool.clone();
        let exec_args = key_args.clone();
        let reg = registry.clone();
        let t = timeout;
        let comp = compressor.clone();
        let result = cache
            .execute_cached(&key_tool, &key_args, move || {
                let reg = reg.clone();
                let exec_args = exec_args.clone();
                let exec_tool = exec_tool.clone();
                let comp = comp.clone();
                async move {
                    let raw = match tokio::time::timeout(
                        t,
                        execute_tool_internal(&reg, &exec_tool, &exec_args),
                    )
                    .await
                    {
                        Ok(Ok(result)) => result,
                        Ok(Err(e)) => ToolResult::Error {
                            message: e.to_string(),
                            code: "EXECUTION_ERROR".to_string(),
                        },
                        Err(_) => ToolResult::Timeout {
                            tool_name: exec_tool.clone(),
                            duration: t,
                        },
                    };
                    // 统一超时形状：工具体自身返回的 Timeout 也转为结构化 TOOL_TIMEOUT。
                    let raw = crate::tools::reliability::normalize_timeout_result(&exec_tool, raw);
                    maybe_compress(&comp, &exec_tool, raw)
                }
            })
            .await;
        if !cache.is_cachable(name) {
            // 非缓存工具可能改变文件、Git、记忆或远端状态；即使失败也可能部分生效，
            // 不能让后续只读调用继续命中写入前的缓存。
            cache.invalidate();
        }
        return result;
    }
    // 无缓存：直接超时包装执行 + 压缩
    let raw =
        match tokio::time::timeout(timeout, execute_tool_internal(&registry, name, args)).await {
            Ok(Ok(result)) => result,
            Ok(Err(e)) => ToolResult::Error {
                message: e.to_string(),
                code: "EXECUTION_ERROR".to_string(),
            },
            Err(_) => ToolResult::Timeout {
                tool_name: name.to_string(),
                duration: timeout,
            },
        };
    let raw = crate::tools::reliability::normalize_timeout_result(name, raw);
    maybe_compress(&compressor, name, raw)
}

/// 审批作用域：把 gate / 宿主位 / 归属 / 无人值守 / 事件总线打包。
///
/// 生产路径用进程级门 + [`crate::guard::gateway::agent_approval_host_present`]；
/// 单测传自己的短超时门 + 本地事件总线，避免靠全局副作用造场景
/// （同进程并行用例会互相串扰，且要么白等 60s、要么无法验证「批准后真的执行」）。
pub(crate) struct ApprovalScope<'a> {
    /// 审批门
    pub gate: Arc<crate::guard::gateway::ApprovalGate>,
    /// 此刻是否存在可裁决宿主
    pub host_present: bool,
    /// 归属会话
    pub session_key: Option<&'a str>,
    /// 归属回合
    pub turn: Option<&'a str>,
    /// 归属任务
    pub task: Option<&'a str>,
    /// 无人值守上下文
    pub unattended: bool,
    /// 事件总线；`None` = 用进程级全局总线
    pub bus: Option<Arc<crate::events::EventBus>>,
    /// 工作区根；`None` 时绝对路径按跨领地保守处理
    pub workspace: Option<&'a Path>,
}

/// 高危动作的审批闸门（P0-4）：规则表判定命中即挂起审批，未批准不放行（fail-closed）。
///
/// # 判定来源
///
/// 「要不要审批」**全部**来自 [`crate::guard::approval_policy`] 的三层规则表
/// （工具 → 参数模式 → 无人值守），不再在函数里散落 `if intent.high_risk || …`。
/// 这里只负责：拿到裁决 → 按等级执行（allow 放行 / ask 挂起 / deny 拒绝）。
///
/// # 返回
///
/// - `None`：策略放行，或审批通过 → 调用方继续执行；
/// - `Some(ToolResult::Error)`：策略拒绝 / 拒绝 / 超时 / 无审批通道 → **不执行**。
///
/// # 多 pending
///
/// 每个请求进 [`crate::guard::gateway::ApprovalGate`] 时都有自己的 id、超时与归属，
/// 同一批次里多个写类操作可以同时挂起、各自裁决，互不阻塞。
pub(crate) async fn suspend_with_risk(
    scope: &ApprovalScope<'_>,
    name: &str,
    args: &HashMap<String, String>,
    force_high: bool,
) -> Option<ToolResult> {
    let args_json = args_json_of(args);
    let decision = if force_high {
        // 远程命令的破坏力无法用本机启发式判定：强制 ask（不跳过确认）。
        crate::guard::approval_policy::PolicyDecision {
            level: crate::guard::approval_policy::ApprovalLevel::Ask,
            hit: true,
            rule: Some("forced.remote-command".to_string()),
            layer: Some(crate::guard::approval_policy::RuleLayer::Tool),
            reason: "远程命令一律人工确认（无法用本机文件系统启发式判定）".to_string(),
        }
    } else {
        let input = crate::guard::approval_policy::ApprovalInput {
            tool: name,
            args: &args_json,
            unattended: scope.unattended,
            workspace: scope.workspace,
        };
        crate::guard::approval_policy::global().evaluate(&input)
    };
    let level = decision.level;

    let intent = crate::guard::tool_intent::analyze(name, &args_json);
    let risk = if force_high || intent.high_risk || intent.destructive || intent.irreversible {
        crate::guard::gateway::RiskLevel::High
    } else {
        crate::guard::gateway::RiskLevel::Medium
    };
    // `RiskLevel` 无 `Display`，事件里按 wire 值（`low`/`medium`/`high`）如实上报。
    let risk_str = match risk {
        crate::guard::gateway::RiskLevel::Low => "low",
        crate::guard::gateway::RiskLevel::Medium => "medium",
        crate::guard::gateway::RiskLevel::High => "high",
    };
    let policy_rule = decision.rule.clone();
    let policy_reason = decision.reason.clone();
    let policy_layer = decision.layer.map(|layer| match layer {
        crate::guard::approval_policy::RuleLayer::Tool => "tool".to_string(),
        crate::guard::approval_policy::RuleLayer::Args => "args".to_string(),
        crate::guard::approval_policy::RuleLayer::Unattended => "unattended".to_string(),
    });

    // 0) 工作区边界：规则禁止，不是审批事项。
    //
    // 越界路径无论有没有审批宿主、用户批不批准、会话是否提权，都会在路径解析层被
    // `ws.resolve()` 拒绝；继续走审批只会返回误导性的「开启审批通道后重试」。
    // 因此这里在 deny/allow/提权/挂起**之前**直接按「规则禁止」返回，并点名越界路径。
    // 注意：它不进 `turn_budget::is_approval_blocked`——那是「等人」的签名，
    // 这是「规则不允许」，两者不该共用重试止损语义。
    if policy_rule.as_deref() == Some(crate::guard::approval_policy::CROSS_TERRITORY_RULE) {
        let target =
            crate::guard::approval_policy::first_escaping_path(&args_json, scope.workspace)
                .unwrap_or_else(|| "（未能解析出越界路径）".to_string());
        let root = scope
            .workspace
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "（未设置工作区根）".to_string());
        emit_policy_denial(scope, name, risk_str, &intent, &decision);
        return Some(ToolResult::Error {
            message: format!(
                "工作区边界限制（规则 {}）：目标路径 {target} 越出工作区根 {root}，被规则直接禁止。\
                 这与审批无关——换审批通道、获批或开启提权都无效；请改到工作区内，\
                 或调整工作区根。",
                policy_rule.as_deref().unwrap_or("unknown")
            ),
            code: crate::guard::approval_policy::WORKSPACE_BOUNDARY_CODE.to_string(),
        });
    }
    // 1) deny：直接拒绝，不弹卡（策略已明确禁止）。
    if level == crate::guard::approval_policy::ApprovalLevel::Deny {
        emit_policy_denial(scope, name, risk_str, &intent, &decision);
        return Some(ToolResult::Error {
            message: format!(
                "审批策略拒绝（规则 {}）：{}。不要换命令或换工具重试。",
                policy_rule.as_deref().unwrap_or("unknown"),
                policy_reason
            ),
            code: "APPROVAL_DENIED_BY_POLICY".to_string(),
        });
    }
    // 2) allow：不打断。
    if level == crate::guard::approval_policy::ApprovalLevel::Allow {
        return None;
    }

    // 3) ask：挂起审批。
    // P2-3：该会话已开启「审批旁路 / 完全提权」→ 跳过人工确认这一步，
    // 但仍发 Approval 事件（`elevated_skip: true`）留审计轨迹。
    // 边界：只跳过 ask；deny / 模式黑名单 / Plan 只读 / 沙箱策略在别处判定，不在此放宽。
    //
    // 2026-11-25 修正：旧写法要求 `session_key` 为 Some 才查提权，于是子代理 /
    // `with_session(None)` 路径会**绕过**完全访问设置、照样弹卡 —— 用户看到的就是
    // 「明明开了完全访问还要授权」。`skips_approval_for(None)` 本就会回落到全局
    // 默认档位，这里把判断提到 `if let` 之外即可。
    let elevated_session = scope.session_key;
    if crate::guard::elevated::global().skips_approval_for(elevated_session) {
        let bus = scope.bus.clone().or_else(crate::events::global_bus);
        if let Some(bus) = bus {
            bus.publish(crate::events::Envelope::new(
                crate::events::EventType::Approval,
                serde_json::json!({
                    "elevated_skip": true,
                    "tool": name,
                    "tool_name": name,
                    "risk": risk_str,
                    "intent": serde_json::to_value(&intent).unwrap_or_default(),
                    "session_key": elevated_session,
                    "turn": scope.turn,
                    "task": scope.task,
                    "unattended": scope.unattended,
                    "policy_rule": policy_rule,
                    "policy_reason": policy_reason,
                    "policy_layer": policy_layer,
                    "source": "agent.tool_cycle",
                    "reason": "已开启完全访问 / 审批旁路，跳过人工确认",
                }),
                elevated_session.unwrap_or(""),
            ));
        }
        return None;
    }
    // 注意：即使 `host_present == false`，也必须照常创建 pending 并发出请求帧 ——
    // 「fail-closed 拒绝也要先抬审批」是既有产品约定（审计与无人值守事件都依赖它）。
    // 无宿主时 pending 会在 `wait` 里立即按非交互拒绝，最终映射成 APPROVAL_UNAVAILABLE。
    let pending = scope
        .gate
        .request_with(crate::guard::gateway::ApprovalRequest {
            tool: name.to_string(),
            args: args_json.to_string(),
            risk,
            origin: crate::guard::gateway::ApprovalOrigin::default(),
            session: scope.session_key.map(str::to_string),
            turn: scope.turn.map(str::to_string),
            task: scope.task.map(str::to_string),
            unattended: scope.unattended,
            // 宿主位**逐条快照**：并发下另一个非交互请求不得把本条的裁决通道关掉。
            interactive: Some(scope.host_present),
            timeout: None,
            policy_rule: policy_rule.clone(),
            policy_reason: Some(policy_reason.clone()),
        });
    // 注册进全局注册表：WebUI 每 2s 轮询 `/api/approvals` 据此渲染确认卡，
    // 裁决时经同一注册表定位到**本**门（与 chain::executor 抬升路径完全同源）。
    crate::guard::approval_registry::global_registry().register(scope.gate.clone(), &pending);
    // 事件总线在线时额外推一条 approval 事件：TUI 的内联审批框靠它进入
    // AwaitingApproval 状态（`tui/workbench/state.rs` 的 EventType::Approval 分支），
    // WebUI 也据此把当前会话运行态切到「等待你的审批」。
    // 截止时刻用**秒**（与 WebUI `ApprovalCard` 的 `deadline - Date.now()/1000` 同单位；
    // 发毫秒会让卡片把 1.79e12 当秒解释，倒计时显示成 29863472225:03）。
    let deadline_secs = (chrono::Utc::now().timestamp()) + pending.timeout.as_secs() as i64;
    publish_approval_event(
        scope,
        &pending,
        risk_str,
        &intent,
        Some(deadline_secs),
        None,
    );

    // 等待裁决：订阅审批门的 record() 唤醒，不轮询（三个审批入口共用同一实现）
    let outcome = scope.gate.wait(&pending).await;
    // 已消费 → 从注册表移除，防止陈旧 ID 被重复裁决（与 executor 同语义）
    crate::guard::approval_registry::global_registry().unregister(&pending.id);

    // A1：裁决一落地就补发收尾事件 —— 前端不必等到回合结束才知道「已拒绝 / 已超时」。
    // fail-closed 若只在工具结果里出现，运行态会一直停在「思考中」，直到 90 秒后
    // 模型自己把错误写进正文；期间用户看不到任何可行动的状态。
    let (resolution, approved, reason) = match outcome {
        crate::guard::gateway::ApprovalOutcome::Approved => (
            "approved",
            true,
            format!("已批准，继续执行：{}", intent.scope),
        ),
        crate::guard::gateway::ApprovalOutcome::Denied if !scope.host_present => (
            "unavailable",
            false,
            format!("没有可用的审批通道（无人可裁决），未执行：{}", intent.scope),
        ),
        crate::guard::gateway::ApprovalOutcome::Denied => {
            ("denied", false, format!("已拒绝，未执行：{}", intent.scope))
        }
        crate::guard::gateway::ApprovalOutcome::Timeout => (
            "expired",
            false,
            format!(
                "审批超时（{}s，fail-closed），未执行：{}",
                pending.timeout.as_secs(),
                intent.scope
            ),
        ),
        crate::guard::gateway::ApprovalOutcome::Pending => {
            ("pending", false, format!("仍待审批：{}", intent.scope))
        }
    };
    publish_approval_event(
        scope,
        &pending,
        risk_str,
        &intent,
        None,
        Some((resolution, approved, reason.as_str())),
    );

    match outcome {
        crate::guard::gateway::ApprovalOutcome::Approved => None,
        crate::guard::gateway::ApprovalOutcome::Denied if !scope.host_present => {
            Some(ToolResult::Error {
                message: format!(
                    "没有可用的审批通道（无人可裁决），已按 fail-closed 拒绝执行：{}。\
                     这不是用户拒绝，也不是策略禁止；请向用户说明需要开启审批宿主\
                     （桌面控制台或 TUI）后重试。",
                    intent.scope
                ),
                code: "APPROVAL_UNAVAILABLE".to_string(),
            })
        }
        crate::guard::gateway::ApprovalOutcome::Denied => Some(ToolResult::Error {
            message: format!(
                "高危操作被拒绝，未执行：{}（{}；规则 {}：{}）。不要重试同一命令；\
                 请向用户说明已被拒绝，等用户显式批准后再试。",
                intent.scope,
                intent.side_effects.join("；"),
                pending.policy_rule.as_deref().unwrap_or("unmatched"),
                pending.policy_reason.as_deref().unwrap_or("需人工确认")
            ),
            code: "APPROVAL_DENIED".to_string(),
        }),
        crate::guard::gateway::ApprovalOutcome::Timeout => Some(ToolResult::Error {
            message: format!(
                "高危操作审批超时（fail-closed），未执行：{}。不要换命令或换工具重试；\
                 请向用户说明需要显式审批，并基于已有信息作答。",
                intent.scope
            ),
            code: "APPROVAL_TIMEOUT".to_string(),
        }),
        crate::guard::gateway::ApprovalOutcome::Pending => Some(ToolResult::Error {
            message: format!("高危操作未获批准，未执行：{}", intent.scope),
            code: "APPROVAL_PENDING".to_string(),
        }),
    }
}

/// W3.1：远程命令（`collab.ssh.exec`）的审批入口。
///
/// 复用与工具回路**完全相同**的一条链路（规则表 → `ApprovalGate` → 全局注册表 →
/// 控制台审批卡 → 裁决），只是把「是否高危」显式置位：远程命令的破坏力
/// （在远端执行 `rm -rf`、改生产配置）无法用本机文件系统启发式判定。
pub(crate) async fn suspend_for_remote_command(
    gate: Arc<crate::guard::gateway::ApprovalGate>,
    host_present: bool,
    session_key: Option<&str>,
    name: &str,
    args: &HashMap<String, String>,
) -> Option<ToolResult> {
    let scope = ApprovalScope {
        gate,
        host_present,
        session_key,
        turn: None,
        task: None,
        unattended: false,
        bus: None,
        workspace: None,
    };
    suspend_with_risk(&scope, name, args, true).await
}

/// 策略直接拒绝时补一条裁决事件：右栏审批轴看到的是「已拒绝」，不是凭空消失。
fn emit_policy_denial(
    scope: &ApprovalScope<'_>,
    name: &str,
    risk: &str,
    intent: &crate::guard::tool_intent::ToolIntention,
    decision: &crate::guard::approval_policy::PolicyDecision,
) {
    let bus = scope.bus.clone().or_else(crate::events::global_bus);
    let Some(bus) = bus else {
        return;
    };
    let session = scope
        .session_key
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("agent");
    let id = format!("policy_{}", uuid::Uuid::new_v4());
    bus.publish(crate::events::Envelope::new(
        crate::events::EventType::Approval,
        serde_json::json!({
            "id": id,
            "approval_id": id,
            "session_key": session,
            "key": session,
            "turn": scope.turn,
            "task": scope.task,
            "unattended": scope.unattended,
            "namespace": "exec",
            "tool": name,
            "tool_name": name,
            "risk": risk,
            "intent": serde_json::to_value(intent).unwrap_or_default(),
            "policy_rule": decision.rule,
            "policy_layer": decision.layer.as_ref().map(|layer| match layer {
                crate::guard::approval_policy::RuleLayer::Tool => "tool",
                crate::guard::approval_policy::RuleLayer::Args => "args",
                crate::guard::approval_policy::RuleLayer::Unattended => "unattended",
            }),
            "policy_reason": decision.reason,
            "resolution": "denied",
            "approved": false,
            "reason": format!("审批策略拒绝：{}", decision.reason),
            "source": "agent.tool_cycle",
        }),
        session,
    ));
}

/// 发布一条审批事件（`session.event.approval`）。
///
/// `resolution = None` → 请求（挂起）帧；`Some((resolution, approved, reason))` → 裁决帧。
/// 信封与 payload 都带**真实会话键**：控制台按 `meta.session` 过滤，硬编码
/// `"agent"` 会让「等待你的审批」进不了当前会话，用户只看到「思考中」。
fn publish_approval_event(
    scope: &ApprovalScope<'_>,
    pending: &crate::guard::gateway::PendingApproval,
    risk: &str,
    intent: &crate::guard::tool_intent::ToolIntention,
    deadline_secs: Option<i64>,
    resolution: Option<(&str, bool, &str)>,
) {
    let bus = scope.bus.clone().or_else(crate::events::global_bus);
    let Some(bus) = bus else {
        return;
    };
    let session = scope
        .session_key
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("agent");
    let payload = approval_event_payload(session, pending, risk, intent, deadline_secs, resolution);
    bus.publish(crate::events::Envelope::new(
        crate::events::EventType::Approval,
        payload,
        session,
    ));
}

/// 审批事件的 payload 构造（纯函数，便于单测验证字段形状与会话归属）。
fn approval_event_payload(
    session: &str,
    pending: &crate::guard::gateway::PendingApproval,
    risk: &str,
    intent: &crate::guard::tool_intent::ToolIntention,
    deadline_secs: Option<i64>,
    resolution: Option<(&str, bool, &str)>,
) -> serde_json::Value {
    // 只暴露截断后的命令文本：`args` 全文可能含凭据；TUI 的审批视图读 `args`，
    // 给它同一份截断文本即可保持可用，不把完整入参广播出去。
    let command = approval_command(&pending.args);
    let mut payload = serde_json::json!({
        // 双键：TUI 读 `id`，链式执行器 / WebUI 读 `approval_id`
        "id": pending.id,
        "approval_id": pending.id,
        "session_key": session,
        "key": session,
        // 归属（多 pending 并存时前端按它区分「哪一条属于哪一轮/哪个任务」）
        "turn": pending.turn,
        "task": pending.task,
        "unattended": pending.unattended,
        // 策略解释（「为什么这张卡被抬起来」）
        "policy_rule": pending.policy_rule,
        "policy_reason": pending.policy_reason,
        "namespace": "exec",
        "tool": pending.tool,
        "tool_name": pending.tool,
        "command": &command,
        "args": &command,
        "risk": risk,
        "intent": serde_json::to_value(intent).unwrap_or_default(),
        "source": "agent.tool_cycle",
    });
    match resolution {
        None => {
            payload["reason"] = serde_json::json!(match &pending.policy_reason {
                Some(reason) => format!("需人工确认：{}", reason),
                None => format!("高危操作需人工确认：{}", intent.scope),
            });
            if let Some(deadline) = deadline_secs {
                payload["deadline"] = serde_json::json!(deadline);
            }
        }
        Some((resolution, approved, reason)) => {
            payload["resolution"] = serde_json::json!(resolution);
            payload["approved"] = serde_json::json!(approved);
            payload["reason"] = serde_json::json!(reason);
        }
    }
    payload
}

/// 从审批参数里取出可展示的命令（截断到 240 字符，绝不回显完整敏感入参）。
fn approval_command(args: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(args).unwrap_or(serde_json::Value::Null);
    let raw = value
        .get("command")
        .or_else(|| value.get("cmd"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let mut out: String = raw.chars().take(240).collect();
    if raw.chars().count() > 240 {
        out.push('…');
    }
    out
}

/// 把工具参数（`HashMap<String,String>`）渲染成意图分析 / 审批门要用的 JSON 对象。
///
/// 工具回路的参数是「字符串化的 JSON 值」，故这里统一按字符串装箱：`intent` 表里的
/// 布尔/数组信号（`overwrite`/`recursive`/`paths`）在字符串形态下也能命中
/// （`tool_intent::flag` 与 `batch_marker` 都接受字符串形态）。
fn args_json_of(args: &HashMap<String, String>) -> serde_json::Value {
    serde_json::Value::Object(
        args.iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::registry::{ToolExecutor, ToolRegistry};
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 负控：非法 JSON 参数必须在调度入口显式失败，并回显原始文本。
    #[test]
    fn invalid_arguments_short_circuit_with_explicit_error() {
        let args = HashMap::from([(
            crate::agent::runtime::PARSE_ERROR_KEY.to_string(),
            "{\"path\": ".to_string(),
        )]);
        let result = invalid_arguments_error(&args).expect("应判定为非法参数");
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "TOOL_ARGUMENTS_INVALID");
                assert!(
                    message.contains("{\"path\": "),
                    "错误应回显原始参数: {message}"
                );
            }
            other => panic!("应为错误结果，实际 {other:?}"),
        }
        assert!(
            invalid_arguments_error(&HashMap::new()).is_none(),
            "空参数是合法状态，不应被拒绝"
        );
    }

    struct EchoTool;

    #[async_trait]
    impl ToolExecutor for EchoTool {
        fn name(&self) -> &str {
            "read_file"
        }

        fn description(&self) -> &str {
            "Echo tool for testing"
        }

        async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
            let msg = args.get("message").cloned().unwrap_or_default();
            Ok(ToolResult::Success {
                data: format!("echo: {}", msg),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "message": {"type": "string"}
                }
            })
        }
    }

    struct SlowTool;

    #[async_trait]
    impl ToolExecutor for SlowTool {
        fn name(&self) -> &str {
            "find_files"
        }

        fn description(&self) -> &str {
            "Slow tool for testing timeout"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(ToolResult::Success {
                data: "done".to_string(),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    struct FailingTool;

    #[async_trait]
    impl ToolExecutor for FailingTool {
        fn name(&self) -> &str {
            "grep"
        }

        fn description(&self) -> &str {
            "Tool that always fails"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            Ok(ToolResult::Error {
                message: "Intentional failure".to_string(),
                code: "TEST_FAIL".to_string(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    fn setup_registry() -> Arc<ToolRegistry> {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(EchoTool));
        registry.register_local(Box::new(FailingTool));
        Arc::new(registry)
    }

    /// 写类工具（名字命中门控矩阵的 Write 类），用于验证 Plan 只读模式硬拒绝。
    struct WriteTool;

    #[async_trait]
    impl ToolExecutor for WriteTool {
        fn name(&self) -> &str {
            "edit_file"
        }

        fn description(&self) -> &str {
            "Write tool for Plan-mode denial test"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            Ok(ToolResult::Success {
                data: "written".to_string(),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    #[tokio::test]
    async fn test_sequential_execution() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let calls = vec![
            ToolCall::new("read_file", {
                let mut args = HashMap::new();
                args.insert("message".to_string(), "hello".to_string());
                args
            }),
            ToolCall::new("read_file", {
                let mut args = HashMap::new();
                args.insert("message".to_string(), "world".to_string());
                args
            }),
        ];

        let results = cycle.execute_sequential(calls).await.unwrap();
        assert_eq!(results.len(), 2);
        assert!(results[0].is_success());
        assert!(results[1].is_success());
        assert_eq!(results[0].data(), Some("echo: hello"));
        assert_eq!(results[1].data(), Some("echo: world"));
    }

    #[tokio::test]
    async fn test_parallel_execution() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let calls = vec![
            ToolCall::new("read_file", {
                let mut args = HashMap::new();
                args.insert("message".to_string(), "parallel1".to_string());
                args
            }),
            ToolCall::new("read_file", {
                let mut args = HashMap::new();
                args.insert("message".to_string(), "parallel2".to_string());
                args
            }),
            ToolCall::new("read_file", {
                let mut args = HashMap::new();
                args.insert("message".to_string(), "parallel3".to_string());
                args
            }),
        ];

        let results = cycle.execute_parallel(calls).await.unwrap();
        assert_eq!(results.len(), 3);
        for result in &results {
            assert!(result.is_success());
        }
    }

    #[tokio::test]
    async fn test_timeout_control() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(SlowTool));
        let registry = Arc::new(registry);

        let mut cycle = ToolCycle::new(registry);
        cycle.set_max_concurrent(1);

        let call =
            ToolCall::new("find_files", HashMap::new()).with_timeout(Duration::from_millis(100));

        let results = cycle.execute_sequential(vec![call]).await.unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_error(), "超时必须统一为结构化 Error");

        match &results[0] {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "TOOL_TIMEOUT");
                assert!(message.contains("timed out after 100ms"), "{message}");
                assert!(
                    message.contains("[tool_error code=TOOL_TIMEOUT"),
                    "{message}"
                );
            }
            _ => panic!("Expected structured TOOL_TIMEOUT"),
        }
    }

    #[tokio::test]
    async fn test_tool_error() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let call = ToolCall::new("grep", HashMap::new());
        let results = cycle.execute_sequential(vec![call]).await.unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_error());

        match &results[0] {
            ToolResult::Error { message, code } => {
                assert_eq!(message, "Intentional failure");
                assert_eq!(code, "TEST_FAIL");
            }
            _ => panic!("Expected Error"),
        }
    }

    #[tokio::test]
    async fn test_tool_not_found() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let call = ToolCall::new("nonexistent", HashMap::new());
        let results = cycle.execute_sequential(vec![call]).await.unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_error());
    }

    #[tokio::test]
    async fn test_execute_default_parallel() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let calls = vec![ToolCall::new("read_file", {
            let mut args = HashMap::new();
            args.insert("message".to_string(), "default".to_string());
            args
        })];

        let results = cycle.execute(calls).await.unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_success());
        assert_eq!(results[0].data(), Some("echo: default"));
    }

    /// 探针工具：只回报当前任务里看到的 `TURN_EFFORT`。
    /// 借用 `read_file` 这个只读名，避开审批门（本用例验证的是档位传递，不是审批）。
    struct EffortProbeTool;

    #[async_trait]
    impl ToolExecutor for EffortProbeTool {
        fn name(&self) -> &str {
            "read_file"
        }

        fn description(&self) -> &str {
            "probe the turn effort visible inside a spawned tool task"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            Ok(ToolResult::Success {
                data: format!("{:?}", crate::model::thinking::current_turn_effort()),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    /// `TURN_EFFORT` 是 task-local，`tokio::spawn` 不继承；工具内部的 LLM 调用
    /// （research / vision）靠它决定请求体档位，必须像回合锚点一样重新注入。
    #[tokio::test]
    async fn test_parallel_tools_inherit_turn_effort_across_spawn() {
        use crate::model::thinking::{scoped_effort, ThinkingEffort};

        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(EffortProbeTool));
        let cycle = ToolCycle::new(Arc::new(registry));

        let results = scoped_effort(Some(ThinkingEffort::Max), async {
            cycle
                .execute_parallel(vec![ToolCall::new("read_file", HashMap::new())])
                .await
        })
        .await
        .unwrap();

        assert!(
            results[0].is_success(),
            "探针工具未成功执行：{:?}",
            results[0]
        );
        assert_eq!(
            results[0].data(),
            Some("Some(Max)"),
            "spawn 出来的工具任务必须看得到用户本轮档位"
        );
    }

    /// 探针工具：回报并行工具任务里看到的三层归属 task-local。
    ///
    /// 借用 `read_file` 只读名，避开审批门（本用例验证归属传递，不是审批）。
    struct AttributionProbeTool;

    #[async_trait]
    impl ToolExecutor for AttributionProbeTool {
        fn name(&self) -> &str {
            "read_file"
        }

        fn description(&self) -> &str {
            "probe SESSION / METER_SESSION / RUN_ID visible inside a spawned tool task"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            let session = crate::usage::SESSION
                .try_with(|s| s.clone())
                .unwrap_or_default();
            let meter = crate::usage::METER_SESSION
                .try_with(|s| s.clone())
                .unwrap_or_default();
            let run = crate::usage::current_run().unwrap_or_default();
            Ok(ToolResult::Success {
                data: format!("{session}|{meter}|{run}"),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    /// `SESSION` / `METER_SESSION` / `RUN_ID` 也都是 task-local，`tokio::spawn` 不继承。
    /// 并行工具任务里缺任一层，后果各不相同：产物登记落到默认会话、用量记到错会话、
    /// 成本无法归到本轮 run。三件必须一起断言，避免以后只补其中一层。
    #[tokio::test]
    async fn test_parallel_tools_inherit_usage_attribution_across_spawn() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(AttributionProbeTool));
        let cycle = ToolCycle::new(Arc::new(registry));

        let results = crate::usage::SESSION
            .scope(
                "sess-para".to_string(),
                crate::usage::METER_SESSION.scope(
                    "meter-para".to_string(),
                    crate::usage::RUN_ID.scope(
                        "run-para".to_string(),
                        cycle.execute_parallel(vec![ToolCall::new("read_file", HashMap::new())]),
                    ),
                ),
            )
            .await
            .unwrap();

        assert!(
            results[0].is_success(),
            "探针工具未成功执行：{:?}",
            results[0]
        );
        assert_eq!(
            results[0].data(),
            Some("sess-para|meter-para|run-para"),
            "spawn 出来的工具任务必须同时看得到 SESSION / METER_SESSION / RUN_ID"
        );
    }

    #[tokio::test]
    async fn test_call_tool_success() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let mut args = HashMap::new();
        args.insert("message".to_string(), "direct".to_string());
        let result = cycle.call_tool("read_file", &args).await;
        assert!(result.is_success());
        assert_eq!(result.data(), Some("echo: direct"));
    }

    #[tokio::test]
    async fn test_call_tool_error() {
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let result = cycle.call_tool("grep", &HashMap::new()).await;
        assert!(result.is_error());
        match &result {
            ToolResult::Error { message, code } => {
                assert_eq!(message, "Intentional failure");
                assert_eq!(code, "TEST_FAIL");
            }
            _ => panic!("Expected Error"),
        }
    }

    #[test]
    fn test_plan_mode_denies_write_tool_at_execution() {
        // MSC-2 验收④：Plan（只读）模式在**真实工具执行链路**上拒绝写类工具；
        // 其他模式（Agent）放行——证明 mode.switch 到 Plan 后是「真拒绝」而非仅提示。
        //
        // 用同步 `#[test]` + `block_on`（而非 `#[tokio::test]`）：既满足「改写全局
        // runtime_mode 必须持有 test_runtime_mode_guard」的约束，又不把 MutexGuard
        // 跨 await 持有（clippy::await_holding_lock）。
        use crate::mode::{set_runtime_mode, test_runtime_mode_guard, ModeKind};
        let _g = test_runtime_mode_guard();
        let prev = crate::mode::runtime_mode();
        let rt = tokio::runtime::Runtime::new().unwrap();

        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(WriteTool));
        let cycle = ToolCycle::new(Arc::new(registry));

        // Plan：写类工具被硬拒绝（MODE_DENIED），且不触碰底层工具。
        set_runtime_mode(ModeKind::Plan);
        let denied = rt.block_on(cycle.call_tool("edit_file", &HashMap::new()));
        match &denied {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "MODE_DENIED");
                assert!(message.contains("Plan"));
            }
            other => panic!("Plan 模式应拒绝写类工具，得到 {other:?}"),
        }

        // Agent：同一工具正常执行（无回归）。
        set_runtime_mode(ModeKind::Agent);
        let allowed = rt.block_on(cycle.call_tool("edit_file", &HashMap::new()));
        assert!(
            allowed.is_success(),
            "Agent 模式写类工具应放行，得到 {allowed:?}"
        );

        set_runtime_mode(prev);
    }

    /// 外层兜底必须让内层先触发：首次失败在 nominal 外层预算之后，第二次仍能成功。
    ///
    /// 构造：nominal 外层 10ms，内层声明 500ms（外层兜底 = 500 + max(50, 250) = 750ms）。
    /// 第一次尝试 sleep 12ms 后返回 `TIMEOUT`（已越过 nominal 10ms）；若无兜底余量，
    /// 外层会在 10ms 掐死，第二次永远不会发生。现在第二次在 ~12ms 启动并成功。
    struct InnerRetryProbe {
        calls: Arc<AtomicUsize>,
        stamps: Arc<std::sync::Mutex<Vec<std::time::Instant>>>,
    }

    #[async_trait]
    impl ToolExecutor for InnerRetryProbe {
        fn name(&self) -> &str {
            "read_file"
        }

        fn description(&self) -> &str {
            "inner retry probe"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            self.stamps
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(std::time::Instant::now());
            if n == 0 {
                tokio::time::sleep(Duration::from_millis(12)).await;
                Ok(ToolResult::Error {
                    code: "TIMEOUT".to_string(),
                    message: "first attempt times out".to_string(),
                })
            } else {
                tokio::time::sleep(Duration::from_millis(5)).await;
                Ok(ToolResult::Success {
                    data: "second-ok".to_string(),
                    metadata: HashMap::new(),
                })
            }
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    #[tokio::test]
    async fn test_inner_retry_runs_after_outer_nominal_budget() {
        let calls = Arc::new(AtomicUsize::new(0));
        let stamps = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(InnerRetryProbe {
            calls: Arc::clone(&calls),
            stamps: Arc::clone(&stamps),
        }));
        let rel = Arc::new(crate::tools::reliability::ToolReliability::new(
            crate::tools::reliability::ReliabilityConfig {
                enabled: true,
                timeout_enabled: true,
                declared_timeouts: HashMap::from([(
                    "read_file".to_string(),
                    crate::tools::timeout_policy::ToolTimeout {
                        declared_ms: Some(500),
                    },
                )]),
                retry_backoff: Duration::ZERO,
                ..Default::default()
            },
        ));
        let registry = Arc::new(registry.with_reliability(Arc::clone(&rel)));
        let cycle = ToolCycle::new(registry);

        let mut call = ToolCall::new("read_file", HashMap::new());
        call.timeout = Duration::from_millis(10);
        call.timeout_explicit = false;
        let results = cycle.execute_sequential(vec![call]).await.unwrap();

        assert!(
            results[0].is_success(),
            "内层重试必须完成: {:?}",
            results[0]
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2, "第二次尝试必须发生");
        let stamps = stamps.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(stamps.len(), 2);
        assert!(
            stamps[1].duration_since(stamps[0]) >= Duration::from_millis(12),
            "第二次尝试必须在 nominal 外层 10ms 之后启动，才能证明外层没有抢先"
        );
        assert!(
            rel.events()
                .iter()
                .any(|e| e.kind == crate::tools::reliability::ReliabilityEventKind::RetryScheduled),
            "必须发出 retry_scheduled 事件"
        );
    }

    #[tokio::test]
    async fn test_parallel_timeout() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(SlowTool));
        let registry = Arc::new(registry);

        let mut cycle = ToolCycle::new(registry);
        cycle.set_max_concurrent(1);

        let calls = vec![
            ToolCall::new("find_files", HashMap::new()).with_timeout(Duration::from_millis(100)),
            ToolCall::new("find_files", HashMap::new()).with_timeout(Duration::from_millis(100)),
        ];

        let results = cycle.execute_parallel(calls).await.unwrap();
        assert_eq!(results.len(), 2);
        for result in &results {
            assert!(result.is_error(), "超时必须统一为结构化 Error");
        }
        match &results[0] {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "TOOL_TIMEOUT");
                assert!(message.contains("timed out after 100ms"), "{message}");
                assert!(
                    message.contains("[tool_error code=TOOL_TIMEOUT"),
                    "{message}"
                );
            }
            _ => panic!("Expected structured TOOL_TIMEOUT"),
        }
    }

    #[tokio::test]
    async fn test_parallel_error_and_success_mixed() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let registry = setup_registry();
        let cycle = ToolCycle::new(registry);

        let calls = vec![
            ToolCall::new("read_file", HashMap::new()),
            ToolCall::new("grep", HashMap::new()),
            ToolCall::new("missing", HashMap::new()),
        ];

        let results = cycle.execute_parallel(calls).await.unwrap();
        assert_eq!(results.len(), 3);
        assert!(results[0].is_success());
        assert!(results[1].is_error());
        assert!(results[2].is_error());
    }

    #[tokio::test]
    async fn test_max_iterations_exceeded() {
        let registry = setup_registry();
        let mut cycle = ToolCycle::new(registry);
        cycle.set_max_iterations(1);

        let calls = vec![
            ToolCall::new("read_file", HashMap::new()),
            ToolCall::new("read_file", HashMap::new()),
        ];

        // 顺序执行超出限制
        let result = cycle.execute_sequential(calls.clone()).await;
        assert!(result.is_err());

        // 并行执行超出限制
        let result = cycle.execute_parallel(calls).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_concurrent_limit() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(EchoTool));
        let registry = Arc::new(registry);

        let mut cycle = ToolCycle::new(registry);
        cycle.set_max_concurrent(2);

        let calls = (0..5)
            .map(|i| {
                ToolCall::new("read_file", {
                    let mut args = HashMap::new();
                    args.insert("message".to_string(), format!("msg{}", i));
                    args
                })
            })
            .collect();

        let results = cycle.execute_parallel(calls).await.unwrap();
        assert_eq!(results.len(), 5);
        for result in &results {
            assert!(result.is_success());
        }
    }

    #[test]
    fn test_tool_result_is_success() {
        let success = ToolResult::Success {
            data: "ok".to_string(),
            metadata: HashMap::new(),
        };
        assert!(success.is_success());
        assert!(!success.is_error());
        assert!(!success.is_timeout());
        assert_eq!(success.data(), Some("ok"));
    }

    #[test]
    fn test_tool_result_is_error() {
        let error = ToolResult::Error {
            message: "fail".to_string(),
            code: "ERR".to_string(),
        };
        assert!(error.is_error());
        assert!(!error.is_success());
        assert!(!error.is_timeout());
        assert_eq!(error.data(), None);
    }

    #[test]
    fn test_tool_result_is_timeout() {
        let timeout = ToolResult::Timeout {
            tool_name: "test".to_string(),
            duration: Duration::from_secs(1),
        };
        assert!(timeout.is_timeout());
        assert!(!timeout.is_success());
        assert!(!timeout.is_error());
        assert_eq!(timeout.data(), None);
    }

    #[test]
    fn test_tool_call_with_timeout() {
        let call = ToolCall::new("test", HashMap::new()).with_timeout(Duration::from_secs(10));
        assert_eq!(call.timeout.as_secs(), 10);
        assert_eq!(call.name, "test");
    }

    #[test]
    fn test_tool_cycle_defaults() {
        let registry = Arc::new(ToolRegistry::new());
        let cycle = ToolCycle::new(registry);
        // 单批上限来自自适应预算（Standard 档 24），不再是硬编码 10；
        // 但必须始终有限且不小于历史值，避免一次批量把整轮拖死。
        assert!(
            (10..=crate::agent::budget_policy::MAX_TOOL_ROUNDS as u32)
                .contains(&cycle.max_iterations()),
            "unexpected batch cap: {}",
            cycle.max_iterations()
        );
        assert_eq!(cycle.max_concurrent(), 5);
        assert_eq!(cycle.default_timeout().as_secs(), 30);
    }

    #[test]
    fn test_tool_cycle_setters() {
        let registry = Arc::new(ToolRegistry::new());
        let mut cycle = ToolCycle::new(registry);
        cycle.set_max_iterations(20);
        cycle.set_max_concurrent(10);
        assert_eq!(cycle.max_iterations(), 20);
        assert_eq!(cycle.max_concurrent(), 10);
    }

    /// 计数工具：每次真实执行 +1，用于验证缓存是否跳过重复执行（W-3）。
    struct CountingTool(Arc<AtomicUsize>);

    #[async_trait]
    impl ToolExecutor for CountingTool {
        fn name(&self) -> &str {
            // 用**真实只读工具名**，才能被默认幂等策略（只读白名单）缓存 ——
            // 这正是这两个用例要验证的缓存机制。历史上用的是 `count`，而新策略
            // 只缓存已知只读工具，故改名以保持用例意图。注意不能用 `read_file`：
            // 它已因「键里没有新鲜度」被刻意移出缓存白名单（见 tool_cache.rs），
            // 拿它当样本会把本用例变成在验证一个**错误**行为。
            "list_dir"
        }
        fn description(&self) -> &str {
            "counts executions"
        }
        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(ToolResult::Success {
                data: "c".into(),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    #[tokio::test]
    async fn test_tool_cycle_caches_repeat_calls() {
        // W-3：注入 ToolCache 后，同一 (tool,args) 的两次 call_tool 仅执行底层工具一次
        // （第二次命中缓存，不再重跑）。
        let mut registry = ToolRegistry::new();
        let calls = Arc::new(AtomicUsize::new(0));
        registry.register_local(Box::new(CountingTool(calls.clone())));
        let registry = Arc::new(registry);
        let cache = Arc::new(ToolCache::with_default_policy(8, None));
        let cycle = ToolCycle::new(registry).with_tool_cache(cache.clone());
        let args = HashMap::from([("x".to_string(), "1".to_string())]);

        let _r1 = cycle.call_tool("list_dir", &args).await;
        let _r2 = cycle.call_tool("list_dir", &args).await;

        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "相同入参第二次应命中工具缓存，底层工具仅执行 1 次"
        );
        assert!(
            cache.stats().hits >= 1,
            "工具缓存应记录命中，hits={}",
            cache.stats().hits
        );
    }

    #[tokio::test]
    async fn test_tool_cycle_default_injects_cache_and_caches() {
        // W-3 延伸：默认构造的 ToolCycle 即带工具缓存（生产默认）；execute_sequential
        // 重复同参应仅执行底层工具一次（第二次命中缓存）。
        let mut registry = ToolRegistry::new();
        let calls = Arc::new(AtomicUsize::new(0));
        registry.register_local(Box::new(CountingTool(calls.clone())));
        let registry = Arc::new(registry);
        let cycle = ToolCycle::new(registry);
        let cache = cycle
            .tool_cache
            .clone()
            .expect("ToolCycle::new 应默认注入 ToolCache（W-3 未完成时缺失）");

        let args = HashMap::from([("x".to_string(), "1".to_string())]);
        let calls_tc = vec![
            ToolCall::new("list_dir", args.clone()),
            ToolCall::new("list_dir", args),
        ];
        let _ = cycle.execute_sequential(calls_tc).await.unwrap();

        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "相同入参顺序两次应仅执行底层工具 1 次"
        );
        assert!(
            cache.stats().hits >= 1,
            "默认工具缓存应记录命中，hits={}",
            cache.stats().hits
        );
    }

    /// 大 JSON 工具经 call_tool 返回时，应被确定性压缩并附指纹（W-4 接线验证）。
    struct BigJsonTool;

    #[async_trait]
    impl ToolExecutor for BigJsonTool {
        fn name(&self) -> &str {
            "codebase_search"
        }
        fn description(&self) -> &str {
            "returns large json"
        }
        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            // 构造含大数组的对象：超默认预算（2000），且数组截断后显著变短，
            // 验证 W-4 压缩器在 call_tool 链路上真正生效并附指纹。
            let items: Vec<String> = (0..300)
                .map(|i| {
                    format!(
                        "{{\"id\":{},\"name\":\"item number {} with a long descriptive label\"}}",
                        i, i
                    )
                })
                .collect();
            Ok(ToolResult::Success {
                data: format!("{{\"items\":[{}]}}", items.join(",")),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    #[tokio::test]
    async fn test_tool_cycle_compresses_large_tool_output() {
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(BigJsonTool));
        let registry = Arc::new(registry);
        let cycle = ToolCycle::new(registry);
        let comp = cycle
            .tool_compressor
            .clone()
            .expect("ToolCycle::new 应默认注入 ToolCompressor（W-4）");
        let result = cycle.call_tool("codebase_search", &HashMap::new()).await;
        assert!(result.is_success());
        let data = result.data().expect("应有数据");
        assert!(
            data.contains("compressed sha256:"),
            "大输出应被压缩并附指纹: {}",
            data
        );
        assert!(comp.stats().compressed >= 1, "压缩器应记录一次压缩");
    }
}

/// 高危审批闸门（P0-4）的回归守卫。
///
/// 所有用例的 gate 与「宿主在场」标志都**显式注入**，不读进程级单例 ——
/// 否则同进程并行用例会互相串扰（一个用例把宿主点亮，另一个用例就白等审批超时）。
#[cfg(test)]
mod approval_gate_tests {
    use super::*;
    use crate::guard::gateway::{ApprovalGate, ApprovalOutcome, RiskLevel};
    use crate::mcp::registry::{ToolExecutor, ToolRegistry};
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 计数工具：`shell_exec` 是真实 ExecWrite 工具名，会命中高危判定。
    struct SpyShell(Arc<AtomicUsize>);

    #[async_trait]
    impl ToolExecutor for SpyShell {
        fn name(&self) -> &str {
            "shell_exec"
        }
        fn description(&self) -> &str {
            "spy shell executor"
        }
        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(ToolResult::Success {
                data: "ran".into(),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
    }

    fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    /// 测试用审批作用域（本地门 + 显式宿主位 + 可选本地事件总线）。
    fn test_scope<'a>(
        gate: Arc<crate::guard::gateway::ApprovalGate>,
        host_present: bool,
        session: Option<&'a str>,
        unattended: bool,
        bus: Option<Arc<crate::events::EventBus>>,
    ) -> ApprovalScope<'a> {
        ApprovalScope {
            gate,
            host_present,
            session_key: session,
            turn: None,
            task: None,
            unattended,
            bus,
            workspace: None,
        }
    }

    /// 构造一条 pending（测试里需要逐字段断言时用）。
    fn pending_fixture(tool: &str, args: &str) -> crate::guard::gateway::PendingApproval {
        crate::guard::gateway::PendingApproval {
            id: "ap-1".to_string(),
            tool: tool.to_string(),
            args: args.to_string(),
            risk: RiskLevel::High,
            origin: crate::guard::gateway::ApprovalOrigin::Default,
            created_at: std::time::Instant::now(),
            timeout: Duration::from_secs(60),
            interactive: true,
            session: None,
            turn: None,
            task: None,
            unattended: false,
            policy_rule: None,
            policy_reason: None,
        }
    }

    /// A1：审批事件必须带**真实会话键**（旧实现信封写死 `"agent"`，控制台按
    /// `meta.session` 过滤 → 「等待你的审批」进不了当前会话），且裁决帧必须带
    /// `resolution`，前端才能立即把状态从「等待审批」切走。
    #[test]
    fn approval_event_payload_carries_session_and_resolution() {
        let pending = pending_fixture(
            "shell_exec",
            r#"{"command":"netstat -ano | findstr 18790"}"#,
        );
        let intent = crate::guard::tool_intent::analyze(
            "shell_exec",
            &serde_json::json!({ "command": "netstat -ano" }),
        );

        let pending_payload =
            approval_event_payload("sess-42", &pending, "high", &intent, Some(1_000), None);
        assert_eq!(pending_payload["session_key"], "sess-42");
        assert_eq!(pending_payload["key"], "sess-42");
        assert_eq!(pending_payload["approval_id"], "ap-1");
        assert_eq!(pending_payload["command"], "netstat -ano | findstr 18790");
        assert_eq!(pending_payload["deadline"], 1_000);
        assert!(
            pending_payload.get("resolution").is_none(),
            "挂起帧不应有 resolution"
        );
        // TUI 的审批视图读 `args`：给它截断后的命令文本，而不是完整入参。
        assert_eq!(pending_payload["args"], "netstat -ano | findstr 18790");

        let resolved_payload = approval_event_payload(
            "sess-42",
            &pending,
            "high",
            &intent,
            None,
            Some(("expired", false, "审批超时")),
        );
        assert_eq!(resolved_payload["session_key"], "sess-42");
        assert_eq!(resolved_payload["resolution"], "expired");
        assert_eq!(resolved_payload["approved"], false);
    }

    /// 命令展示截断：超长命令不得把整段入参（可能含凭据）塞进事件。
    #[test]
    fn approval_command_is_truncated_and_extracted() {
        let long = "x".repeat(400);
        let args = serde_json::json!({ "command": long }).to_string();
        let shown = approval_command(&args);
        assert!(shown.chars().count() <= 241, "{shown}");
        assert!(shown.ends_with('…'));
        assert_eq!(approval_command(r#"{"cmd":"echo hi"}"#), "echo hi");
        assert_eq!(approval_command("not-json"), "");
    }

    /// 判定面：规则表只拦破坏性/不可逆/桌面/系统级不可逆；普通读写一律放行。
    ///
    /// 这条用例同时是「产品可用性」的守卫：若哪天把普通 `write_file` 也纳入确认，
    /// 每个写文件都要用户点一次按钮。判定来源现在是
    /// [`crate::guard::approval_policy`] 的规则表（不再是函数里的启发式 `if`）。
    #[test]
    fn approval_policy_scopes_exactly_the_high_risk_surface() {
        let policy = crate::guard::approval_policy::global();
        let level_of = |tool: &str, args: &HashMap<String, String>| {
            let json = args_json_of(args);
            let input = crate::guard::approval_policy::ApprovalInput::new(tool, &json);
            policy.evaluate(&input).level
        };
        // 必须拦：永久删除 / 删除 / 覆盖写 / 危险 shell / 终止进程 / 桌面控制
        let must_gate = [
            (
                "delete_file_permanent",
                args_of(&[("path", "D:/x/report.txt")]),
            ),
            ("delete_file", args_of(&[("path", "D:/x/a.txt")])),
            ("fs_delete", args_of(&[("path", "D:/x/a.txt")])),
            (
                "write_file",
                args_of(&[("path", "a.md"), ("content", "x"), ("overwrite", "true")]),
            ),
            ("shell_exec", args_of(&[("command", "rm -rf build")])),
            (
                "shell_exec",
                args_of(&[("command", "Remove-Item -Recurse D:\\old")]),
            ),
            (
                "process_manage",
                args_of(&[("action", "kill"), ("pid", "4321")]),
            ),
            ("system_control", args_of(&[("action", "click")])),
            ("office_automation", args_of(&[("action", "export_pdf")])),
            ("window_manage", args_of(&[("action", "focus")])),
            // 2026-10-23：回放会真实驱动本机键鼠，与 system_control 同属高危面。
            ("auto_replay", args_of(&[("name", "daily-report")])),
            (
                "auto_record",
                args_of(&[("action", "start"), ("name", "m")]),
            ),
        ];
        for (tool, args) in must_gate {
            assert_ne!(
                level_of(tool, &args),
                crate::guard::approval_policy::ApprovalLevel::Allow,
                "{tool}({args:?}) 属高危面，必须要求人工确认"
            );
        }

        // 必须放行：只读 / 普通写 / 无害命令 / 只读执行 / 出网
        let must_pass = [
            ("read_file", args_of(&[("path", "a.md")])),
            ("write_file", args_of(&[("path", "a.md"), ("content", "x")])),
            (
                "append_file",
                args_of(&[("path", "log.txt"), ("content", "x")]),
            ),
            ("make_dir", args_of(&[("path", "out")])),
            ("shell_exec", args_of(&[("command", "cargo test")])),
            ("run_tests", args_of(&[("command", "cargo test")])),
            ("git_status", args_of(&[])),
            ("web_search", args_of(&[("query", "rust")])),
            ("kb_search", args_of(&[("query", "q")])),
            // 多模态产物工具不驱动本机 UI，只读写工作区 → 不应每次点确认。
            ("image_generate", args_of(&[("prompt", "a cat")])),
            ("audio_transcribe", args_of(&[("path", "a.wav")])),
            ("audio_speak", args_of(&[("text", "你好")])),
        ];
        for (tool, args) in must_pass {
            assert_eq!(
                level_of(tool, &args),
                crate::guard::approval_policy::ApprovalLevel::Allow,
                "{tool}({args:?}) 不属高危面，不应打断用户（否则每次操作都要点确认）"
            );
        }
    }

    /// 无宿主（CLI / 未启动控制台）→ 立即 fail-closed，**且不白等审批超时**。
    #[tokio::test]
    async fn no_host_is_immediately_denied_without_waiting_for_timeout() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        // 60s 门 + 无宿主：若实现退化成「等超时」，这里会挂满 60s
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(60)));
        let started = std::time::Instant::now();
        let scope = test_scope(gate, false, None, false, None);
        let blocked = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        let blocked = blocked.expect("无宿主时必须 fail-closed");
        assert!(blocked.is_error(), "应是错误结果（未执行）: {blocked:?}");
        assert!(blocked.data().is_none(), "不得输出任何伪装成成功的内容");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "无宿主必须立即拒绝，不得白等审批超时（实测 {:?}）",
            started.elapsed()
        );
    }

    /// 负控：无宿主必须报 `APPROVAL_UNAVAILABLE`，不得与"用户拒绝"共用错误码，
    /// 否则模型会把"没人能裁决"讲成"用户否决了你"。
    #[tokio::test]
    async fn no_host_reports_unavailable_not_denied() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(60)));
        let scope = test_scope(gate, false, None, false, None);
        let out = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        match out.expect("无宿主必须 fail-closed") {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "APPROVAL_UNAVAILABLE", "错误码必须可诊断");
                assert!(message.contains("不是用户拒绝"), "需向模型区分拒绝来源");
            }
            other => panic!("无宿主应是 Error，实际 {other:?}"),
        }
    }

    /// 宿主在场 + 批准 → 闸门放行（返回 None），调用方得以继续执行。
    #[tokio::test]
    async fn host_present_and_approved_releases_the_call() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(10)));
        let judge = gate.clone();
        let approver = tokio::spawn(async move {
            // 直接向**本门**轮询挂起项：走全局注册表会拿到并行用例的项，误伤他人。
            for _ in 0..500 {
                if let Some(p) = judge.pending() {
                    return judge.approve(&p.id);
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            false
        });

        let scope = test_scope(gate, true, None, false, None);
        let out = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        assert!(out.is_none(), "批准后应放行: {out:?}");
        assert!(approver.await.unwrap_or(false), "裁决方应真的批准到本门");
    }

    /// 宿主在场 + 拒绝 → 不执行，错误码可诊断。
    #[tokio::test]
    async fn host_present_and_denied_blocks_the_call() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(10)));
        let judge = gate.clone();
        tokio::spawn(async move {
            for _ in 0..500 {
                if let Some(p) = judge.pending() {
                    let _ = judge.deny(&p.id);
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });

        let scope = test_scope(gate, true, None, false, None);
        // 用 `shell_exec` 而不是越界的文件路径：本用例要验的是「宿主在场 + 拒绝
        // → APPROVAL_DENIED」，而越界路径会先命中工作区边界（WORKSPACE_BOUNDARY_DENIED）
        // 根本走不到审批门 —— 那只测了边界，没测审批。
        let out = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        match out.expect("拒绝后必须阻断") {
            ToolResult::Error { code, .. } => {
                assert_eq!(code, "APPROVAL_DENIED", "错误码必须可诊断")
            }
            other => panic!("拒绝应是 Error，实际 {other:?}"),
        }
    }

    /// 并行审批：3 个写类操作同时挂起，各自独立 id / 超时 / 归属，互不吞并。
    ///
    /// 旧实现「一次仅一个挂起项」：第二个调用返回 `APPROVAL_BUSY`，批量写操作必然
    /// 串行失败。本用例同时给出**真实事件记录**（3 个挂起帧 + 3 个超时裁决帧）。
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn three_write_ops_hold_parallel_pendings_with_events() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let bus = Arc::new(crate::events::EventBus::new(512));
        let mut rx = bus.subscribe("**");
        // 超时 800ms：三个请求错峰 0/60/120ms 创建，同时挂起窗口足够宽。
        let gate = Arc::new(ApprovalGate::new(Duration::from_millis(800)));
        let mut handles = Vec::new();
        for (idx, delay_ms) in [(0usize, 0u64), (1, 60), (2, 120)] {
            let gate = gate.clone();
            let bus = bus.clone();
            handles.push(tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                let mut args = HashMap::new();
                args.insert("path".to_string(), format!("write-{idx}.txt"));
                args.insert("content".to_string(), "x".to_string());
                // 参数层规则 `args.overwrite-flag` 命中 → ask
                args.insert("overwrite".to_string(), "true".to_string());
                let scope = ApprovalScope {
                    gate,
                    host_present: true,
                    session_key: Some("sess-parallel"),
                    turn: Some("turn-7"),
                    task: Some("task-parallel"),
                    unattended: false,
                    bus: Some(bus),
                    workspace: None,
                };
                suspend_with_risk(&scope, "write_file", &args, false).await
            }));
        }

        // 等到三条同时挂起（轮询本门，不依赖全局注册表的并行污染）。
        let mut live = gate.live_pendings();
        for _ in 0..120 {
            live = gate.live_pendings();
            if live.len() == 3 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(live.len(), 3, "三个写类操作必须同时挂起，实际 {live:?}");
        let ids: Vec<String> = live.iter().map(|p| p.id.clone()).collect();
        assert_eq!(
            std::collections::HashSet::<&String>::from_iter(ids.iter()).len(),
            3,
            "每个 pending 必须有独立 id"
        );
        for pending in &live {
            assert_eq!(pending.session.as_deref(), Some("sess-parallel"));
            assert_eq!(pending.turn.as_deref(), Some("turn-7"));
            assert_eq!(pending.task.as_deref(), Some("task-parallel"));
            assert_eq!(pending.timeout, Duration::from_millis(800));
            assert_eq!(
                pending.policy_rule.as_deref(),
                Some("args.overwrite-flag"),
                "挂起原因必须可解释"
            );
        }
        // 全局注册表也应同时看到这三条（右栏快照的来源）
        let registered = crate::guard::approval_registry::global_registry().pending_ids();
        for id in &ids {
            assert!(registered.contains(id), "注册表缺少挂起项 {id}");
        }

        // 三条各自超时（独立计时），每个任务都返回 APPROVAL_TIMEOUT。
        for handle in handles {
            match handle.await.expect("并发任务不应 panic") {
                Some(ToolResult::Error { code, .. }) => {
                    assert_eq!(code, "APPROVAL_TIMEOUT", "超时必须 fail-closed");
                }
                other => panic!("超时应返回 APPROVAL_TIMEOUT，实际 {other:?}"),
            }
        }

        // 事件记录：3 个挂起帧（带 policy_rule / 归属）+ 3 个 expired 裁决帧。
        let mut requested = 0usize;
        let mut expired = 0usize;
        while let Ok(env) = rx.try_recv() {
            if env.r#type != crate::events::EventType::Approval {
                continue;
            }
            let payload = &env.payload;
            let id = payload["approval_id"].as_str().unwrap_or_default();
            if payload["resolution"].is_null() {
                requested += 1;
                assert!(ids.iter().any(|known| known == id), "未知挂起 id: {id}");
                assert_eq!(payload["policy_rule"], "args.overwrite-flag", "{payload}");
                assert_eq!(payload["session_key"], "sess-parallel", "{payload}");
                assert_eq!(payload["turn"], "turn-7", "{payload}");
                assert_eq!(payload["task"], "task-parallel", "{payload}");
            } else if payload["resolution"] == "expired" {
                expired += 1;
                assert!(ids.iter().any(|known| known == id), "未知裁决 id: {id}");
            }
        }
        assert_eq!(requested, 3, "应有 3 条挂起事件，实际 {requested}");
        assert_eq!(expired, 3, "应有 3 条 expired 裁决事件，实际 {expired}");
    }

    /// 多 pending 下裁决互不吞并：批准一条，其它条仍然挂起。
    #[tokio::test]
    async fn approving_one_pending_does_not_consume_the_others() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(60)));
        let a = gate.request("write_file", "{}".to_string(), RiskLevel::Medium);
        let b = gate.request("edit_file", "[]".to_string(), RiskLevel::Medium);
        let c = gate.request("delete_file", "{}".to_string(), RiskLevel::High);
        assert!(gate.approve(&b.id));
        assert_eq!(gate.outcome(&b.id), ApprovalOutcome::Approved);
        assert_eq!(gate.outcome(&a.id), ApprovalOutcome::Pending);
        assert_eq!(gate.outcome(&c.id), ApprovalOutcome::Pending);
        assert!(gate.deny(&a.id));
        assert_eq!(gate.outcome(&a.id), ApprovalOutcome::Denied);
        assert_eq!(
            gate.outcome(&c.id),
            ApprovalOutcome::Pending,
            "第三条不受影响"
        );
    }

    /// 规则表真的在执行前判定：deny 命中时工具**一次都不会执行**，且带解释事件。
    #[tokio::test]
    async fn policy_deny_blocks_before_execution_with_explanation() {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(SpyShell(calls.clone())));
        let registry = Arc::new(registry);
        let _cycle = ToolCycle::new(registry.clone());

        let bus = Arc::new(crate::events::EventBus::new(64));
        let mut rx = bus.subscribe("**");
        let scope = test_scope(
            crate::guard::gateway::agent_gate(),
            false,
            Some("sess-policy-deny"),
            false,
            Some(bus),
        );
        let out = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "shutdown /s /t 0")]),
            false,
        )
        .await;
        match out.expect("deny 必须阻断") {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "APPROVAL_DENIED_BY_POLICY");
                assert!(message.contains("args.deny.shutdown"), "{message}");
            }
            other => panic!("deny 应是 Error，实际 {other:?}"),
        }
        // 直接调用回路（不经过审批闸门）才会真的执行；这里确认没有被执行过。
        assert_eq!(calls.load(Ordering::SeqCst), 0, "deny 后不得执行工具");
        assert!(registry.has_tool("shell_exec"));

        // 裁决事件必须带规则解释（右栏审批轴据此显示「已拒绝」而不是凭空消失）。
        let mut denied_events = 0usize;
        while let Ok(env) = rx.try_recv() {
            if env.r#type != crate::events::EventType::Approval {
                continue;
            }
            if env.payload["resolution"] == "denied" {
                denied_events += 1;
                assert_eq!(env.payload["policy_rule"], "args.deny.shutdown");
                assert_eq!(env.payload["policy_layer"], "args");
                assert!(env.payload["policy_reason"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("直接拒绝"));
            }
        }
        assert_eq!(denied_events, 1, "deny 必须留下一条可解释的裁决事件");
        println!(
            "[policy-deny] tool=shell_exec rule={:?} code=APPROVAL_DENIED_BY_POLICY \
             executed_count={} approval_events={}",
            "args.deny.shutdown",
            calls.load(Ordering::SeqCst),
            denied_events
        );
    }

    /// 无人值守（真实执行路径）：只读 0 次打断、写类 100% 打断（含事件计数）。
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn unattended_counts_zero_readonly_and_all_writes() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let bus = Arc::new(crate::events::EventBus::new(512));
        let mut rx = bus.subscribe("**");
        // 无宿主：写类请求会被立即按 fail-closed 拒绝，但**请求事件必须发出**（打断计数）。
        let gate = Arc::new(ApprovalGate::new(Duration::from_millis(50)));
        let readonly = [
            ("read_file", args_of(&[("path", "src/main.rs")])),
            ("grep", args_of(&[("pattern", "fn main")])),
            ("memory_search", args_of(&[("query", "q")])),
        ];
        let writes = [
            (
                "write_file",
                args_of(&[("path", "src/main.rs"), ("content", "x")]),
            ),
            ("edit_file", args_of(&[("path", "src/main.rs")])),
            ("delete_file", args_of(&[("path", "tmp/x.txt")])),
        ];
        let mut readonly_interrupts = 0usize;
        for (tool, args) in &readonly {
            let scope = test_scope(
                gate.clone(),
                false,
                Some("sess-unattended"),
                true,
                Some(bus.clone()),
            );
            if suspend_with_risk(&scope, tool, args, false).await.is_some() {
                readonly_interrupts += 1;
            }
        }
        let mut write_interrupts = 0usize;
        for (tool, args) in &writes {
            let scope = test_scope(
                gate.clone(),
                false,
                Some("sess-unattended"),
                true,
                Some(bus.clone()),
            );
            if suspend_with_risk(&scope, tool, args, false).await.is_some() {
                write_interrupts += 1;
            }
        }
        assert_eq!(readonly_interrupts, 0, "无人值守只读必须 0 次打断");
        assert_eq!(
            write_interrupts,
            writes.len(),
            "无人值守写类必须 100% 打断（fail-closed 拒绝也要先抬审批）"
        );

        // 事件计数：只读工具 0 条审批事件；写类 3 条挂起帧（+ 3 条裁决帧）。
        let mut requested_ids: Vec<String> = Vec::new();
        while let Ok(env) = rx.try_recv() {
            if env.r#type != crate::events::EventType::Approval {
                continue;
            }
            if env.payload["resolution"].is_null() {
                requested_ids.push(
                    env.payload["approval_id"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                );
                assert_eq!(env.payload["unattended"], true, "{}", env.payload);
            }
        }
        assert_eq!(requested_ids.len(), 3, "只读不得产生审批事件");
        assert!(requested_ids.iter().all(|id| !id.is_empty()));
    }

    /// 工作区根进入工具回路后，绝对路径越界写在执行前被拒，且不产生副作用。
    #[tokio::test]
    async fn workspace_root_blocks_cross_territory_write_before_side_effect() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let root = std::env::temp_dir().join(format!("mgt-approval-root-{}", uuid::Uuid::new_v4()));
        let outside = root
            .parent()
            .unwrap_or(&root)
            .join(format!("mgt-approval-outside-{}.txt", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &root, None, None, None)
            .unwrap();
        let cycle = ToolCycle::new(Arc::new(registry)).with_workspace(root.clone());

        let denied = cycle
            .call_tool(
                "write_file",
                &args_of(&[
                    ("path", outside.to_string_lossy().as_ref()),
                    ("content", "must-not-write"),
                ]),
            )
            .await;
        match denied {
            ToolResult::Error { code, message } => {
                // 越界写不是「等人审批」：真正的墙在路径解析层（`ws.resolve()` 无条件拒绝），
                // 所以即使有审批宿主、用户亲手批准、会话开了提权，这笔写也进不去。
                // 错误码必须单独立为「规则禁止」，不能复用 APPROVAL_DENIED（用户否决）
                // 或 APPROVAL_UNAVAILABLE（没通道、等人）——后两者会把用户引向「去开审批」，
                // 而那条路本质上是走不通的。
                assert_eq!(code, "WORKSPACE_BOUNDARY_DENIED");
                assert!(message.contains("工作区边界限制"), "{message}");
                assert!(
                    message.contains("与审批无关"),
                    "文案必须点明这不是审批问题: {message}"
                );
                assert!(message.contains("换审批通道"), "{message}");
                assert!(message.contains("调整工作区根"), "{message}");
                assert!(
                    message.contains(&outside.to_string_lossy().to_string()),
                    "阻断消息必须点名被拦下的目标路径: {message}"
                );
            }
            other => panic!("越界写必须在执行前被拒绝: {other:?}"),
        }
        assert!(!outside.exists(), "越界写不得产生任何文件");

        let allowed = cycle
            .call_tool(
                "write_file",
                &args_of(&[("path", "inside.txt"), ("content", "ok")]),
            )
            .await;
        assert!(allowed.is_success(), "根内相对路径应正常执行: {allowed:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("inside.txt")).unwrap(),
            "ok"
        );

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&outside);
    }

    /// P2-3：会话开启 bypass 后，高危工具**不再弹审批**；其它会话不受影响。
    ///
    /// 无宿主 + 60s 门是刻意的最坏场景：没跳过就会 fail-closed（或白等超时），
    /// 因此「立即返回 None 且没有挂起项」同时证明「真的跳过了」与「没有放宽别的门」。
    #[tokio::test]
    async fn elevated_bypass_skips_high_risk_confirmation_only_for_its_session() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let session = "agent:p2-3-bypass-test";
        let elevated = crate::guard::elevated::global();
        elevated.set(session, Some("bypass")).unwrap();

        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(60)));
        let started = std::time::Instant::now();
        let scope = test_scope(gate.clone(), false, Some(session), false, None);
        let out = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        assert!(out.is_none(), "已提权会话应跳过人工确认: {out:?}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "跳过必须立即生效，不得白等审批超时"
        );
        assert!(gate.pending().is_none(), "跳过后不得产生挂起项");

        let scope = test_scope(
            gate.clone(),
            false,
            Some("agent:p2-3-unrelated"),
            false,
            None,
        );
        let other = suspend_with_risk(
            &scope,
            "shell_exec",
            &args_of(&[("command", "rm -rf build")]),
            false,
        )
        .await;
        assert!(other.is_some(), "未提权会话仍必须 fail-closed");

        elevated.set(session, None).unwrap();
    }

    /// **接线守卫**：闸门必须真的接在 `dispatch_cached` 上，而不是个没人调用的辅助函数。
    ///
    /// 本用例走完整 `call_tool` 路径（进程级门 + 自动宿主判定）。逐案情况：
    /// - 无宿主（CLI/库调用）→ `APPROVAL_UNAVAILABLE`（与"用户拒绝"分开）；
    /// - 宿主在场（同进程网关用例注册过全局总线）→ 10ms 测试超时后 `APPROVAL_TIMEOUT`；
    /// - 同进程若有用例把全局模式留在 `Plan`，则是 `MODE_DENIED`（同样是 fail-closed）。
    ///
    /// 三条分支都满足要守的不变量：① 不假装成功；② `shell_exec` 底层实现一次都没执行。
    #[tokio::test]
    async fn dispatch_blocks_high_risk_tool_and_never_executes_it() {
        let _singleton_guard = crate::tests::test_serialization::lock().await;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut registry = ToolRegistry::new();
        registry.register_local(Box::new(SpyShell(calls.clone())));
        let cycle = ToolCycle::new(Arc::new(registry));

        let result = cycle
            .call_tool("shell_exec", &args_of(&[("command", "rm -rf build")]))
            .await;

        match result {
            ToolResult::Error { code, message } => {
                assert!(
                    code.starts_with("APPROVAL_") || code == "MODE_DENIED",
                    "必须是 fail-closed 类错误码，实际 {code}: {message}"
                );
            }
            other => panic!("高危工具未获批准时不得返回成功/超时: {other:?}"),
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "未获批准的 `rm -rf` 绝不能落到真实执行"
        );
    }

    /// 真机验收（P1）：Plan 档下 `computer_use(screenshot)` 必须走到**工具本体**。
    ///
    /// 只断言分类函数不够——这里走完整 `execute_sequential`：动作级审批（Allow）→
    /// Plan 模式门控（`computer_use` 已豁免）→ 真实截屏实现，并要求返回坐标契约与帧指纹。
    ///
    /// 会真实截屏，故 `#[ignore]`；桌面会话下手动跑：
    /// `cargo test -p marguerite-core --lib plan_mode_screenshot_reaches_tool_body -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "真机：会真实截屏，只在桌面会话下手动运行"]
    // 这把锁是**测试专用**的运行模式序列化锁：必须在整个 await 期间持有，
    // 否则并发的模式切换会让本用例截到的不是 Plan 门控结果。测试内没有其它
    // 任务会再抢它，不存在死锁面，故显式放行（真实代码里的持锁跨 await 仍判红）。
    #[allow(clippy::await_holding_lock)]
    async fn plan_mode_screenshot_reaches_tool_body() {
        if !cfg!(windows) {
            return;
        }
        let _g = crate::mode::test_runtime_mode_guard();
        let prev = crate::mode::runtime_mode();
        crate::mode::set_runtime_mode(crate::mode::ModeKind::Plan);

        let dir = std::env::temp_dir();
        let mut registry = ToolRegistry::new();
        crate::tools::computer_use::register_computer_use_tools(&mut registry, &dir, None)
            .expect("注册 computer_use");
        let cycle = ToolCycle::new(Arc::new(registry));
        let out = cycle
            .execute_sequential(vec![ToolCall::new(
                "computer_use",
                args_of(&[("action", "screenshot"), ("rulers", "true")]),
            )])
            .await
            .expect("execute_sequential 不应整体报错");
        crate::mode::set_runtime_mode(prev);

        match &out[0] {
            ToolResult::Success { data, metadata } => {
                assert!(
                    data.contains("capture="),
                    "必须走到工具本体并返回坐标契约，实际：{}",
                    &data[..data.len().min(300)]
                );
                assert!(
                    metadata.contains_key("screenshot.hash"),
                    "工具本体必须返回帧指纹"
                );
                println!("PLAN screenshot ok: {}", &data[..data.len().min(300)]);
            }
            other => panic!("Plan 档 screenshot 应执行成功，实际 {other:?}"),
        }
    }
}

/// P3-1 长任务熔断（暂停 + 回滚点）的回归守卫。
///
/// 全部用例显式传入 `at_ms` 时间线，不读系统时钟：同一用例可复现任意时间序。
#[cfg(test)]
mod circuit_tests {
    use super::*;
    use crate::agent::task_checkpoint::{CheckpointStore, TaskCheckpoint, PAUSED_FOR_ROLLBACK};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    fn args(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    fn call(tool: &str, arg: &str) -> ToolCall {
        ToolCall::new(tool, args(&[("arg", arg)]))
    }

    fn ok() -> ToolResult {
        ToolResult::Success {
            data: "ok".to_string(),
            metadata: HashMap::new(),
        }
    }

    fn err() -> ToolResult {
        ToolResult::Error {
            message: "boom".to_string(),
            code: "E_TOOL".to_string(),
        }
    }

    static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    fn unique_dir() -> PathBuf {
        let n = DIR_SEQ.fetch_add(1, AtomicOrdering::SeqCst);
        std::env::temp_dir().join(format!("marg-circuit-{}-{n}", std::process::id()))
    }

    /// 连续 5 次工具错误 → 熔断（暂停）并给出可回滚点；4 连错不提前判。
    #[test]
    fn circuit_trips_after_five_consecutive_tool_errors() {
        let mut breaker = CircuitBreaker::new("task-five-errors");
        let mut last = CircuitVerdict::ok();
        for i in 0..CIRCUIT_MAX_CONSECUTIVE_ERRORS {
            last = breaker.observe(
                &call("read_file", &format!("file-{i}")),
                &err(),
                i as u64 * 100,
            );
        }
        assert!(
            last.tripped,
            "连续 5 次工具错误必须熔断（暂停），而非继续空转"
        );
        match last.reason.clone() {
            Some(CircuitReason::ConsecutiveErrors { count }) => assert_eq!(count, 5),
            other => panic!("熔断原因应是连续错误，实际 {other:?}"),
        }
        assert_eq!(
            last.checkpoint_id.as_deref(),
            Some("task-five-errors"),
            "熔断必须返回可回滚点（checkpoint 标识）"
        );

        // 可回滚点真的落盘：checkpoint 进入 paused_for_rollback，已完成步骤不被丢弃。
        let store = CheckpointStore::open(unique_dir()).unwrap();
        store
            .record(TaskCheckpoint::new("task-five-errors", "sess", "长任务"))
            .unwrap();
        let paused = breaker
            .pause(&store)
            .expect("已建 checkpoint 的任务应能暂停");
        assert_eq!(paused.status, PAUSED_FOR_ROLLBACK, "应进入可回滚暂停态");
        assert_eq!(
            store.list_interrupted().len(),
            0,
            "暂停态不是「进程中断的在飞任务」，不应混进中断清单"
        );

        // 四连错（窗口样本数不足）不得熔断：证据驱动，不反应过敏。
        let mut short = CircuitBreaker::new("task-four-errors");
        let mut v = CircuitVerdict::ok();
        for i in 0..4u64 {
            v = short.observe(&call("read_file", &format!("f{i}")), &err(), i * 100);
        }
        assert!(!v.tripped, "4 连错不应提前熔断，实际 {v:?}");
    }

    /// 60 秒窗口内错误率 > 15% → 熔断；窗口外的历史错误不得计入。
    #[test]
    fn circuit_trips_on_error_rate_inside_sixty_second_window() {
        let mut breaker = CircuitBreaker::new("task-error-rate");
        let mut verdict = CircuitVerdict::ok();
        for i in 0..14u64 {
            // 非连续错误：2、6、11，最长连续 1（不会命中 5 连门槛）
            let failed = matches!(i, 2 | 6 | 11);
            let result = if failed { err() } else { ok() };
            verdict = breaker.observe(&call("read_file", &format!("p{i}")), &result, i * 100);
        }
        assert!(verdict.tripped, "2/8 = 25% 错误率（非连续）应熔断");
        match verdict.reason.clone() {
            Some(CircuitReason::ErrorRate {
                errors,
                calls,
                rate,
            }) => {
                assert_eq!(errors, 2, "窗口内 2 次错误");
                assert_eq!(
                    calls, 8,
                    "第 2 次错误后的第 8 个窗口样本触发（2/8 = 25%），而非累计到人手"
                );
                assert!(rate > CIRCUIT_ERROR_RATE, "实际错误率 {rate} 应超阈值");
            }
            other => panic!("熔断原因应是错误率，实际 {other:?}"),
        }

        // 窗口剪枝：7 个旧样本（4 错 = 57%）因不足最小样本数不判熔断；
        // 120 秒后追加成功样本，旧错误必须被剪掉，否则 4/8 = 50% 会被误判熔断。
        let mut stale = CircuitBreaker::new("task-window-prune");
        let mut v = CircuitVerdict::ok();
        for i in 0..7u64 {
            let result = if i < 4 { err() } else { ok() };
            v = stale.observe(&call("read_file", &format!("old{i}")), &result, i * 100);
        }
        assert!(!v.tripped, "样本数不足最小窗口样本，不得按错误率熔断");
        for i in 0..8u64 {
            v = stale.observe(
                &call("read_file", &format!("fresh{i}")),
                &ok(),
                120_000 + i * 10,
            );
        }
        assert!(!v.tripped, "60 秒窗口外的历史错误不得计入当前错误率");
    }

    /// 同参数连续 3 步 → 判循环并熔断；2 步不判；参数变化打断循环；回滚后恢复。
    #[test]
    fn circuit_trips_when_same_parameters_repeat_three_steps() {
        let same = args(&[("path", "D:/w/report.md"), ("limit", "100")]);
        let mut breaker = CircuitBreaker::new("task-same-params");
        let mut verdict = CircuitVerdict::ok();
        for i in 0..CIRCUIT_MAX_REPEAT_STEPS {
            verdict = breaker.observe(
                &ToolCall::new("read_file", same.clone()),
                &ok(),
                i as u64 * 50,
            );
        }
        assert!(verdict.tripped, "同参数连续 3 步应判循环并熔断");
        match verdict.reason.clone() {
            Some(CircuitReason::RepeatedParameters { fingerprint, steps }) => {
                assert_eq!(steps, 3);
                assert_eq!(fingerprint, tool_fingerprint("read_file", &same));
            }
            other => panic!("熔断原因应是同参数循环，实际 {other:?}"),
        }
        assert_eq!(verdict.checkpoint_id.as_deref(), Some("task-same-params"));

        // 指纹与 HashMap 插入顺序无关（确定性、跨进程稳定）。
        let mut reversed = HashMap::new();
        reversed.insert("limit".to_string(), "100".to_string());
        reversed.insert("path".to_string(), "D:/w/report.md".to_string());
        assert_eq!(
            tool_fingerprint("read_file", &same),
            tool_fingerprint("read_file", &reversed),
            "参数指纹必须与插入顺序无关"
        );

        // 同参数 2 步不判循环；第 3 步换参数即打断连续计数。
        let mut two = CircuitBreaker::new("task-two-steps");
        let mut v = CircuitVerdict::ok();
        for i in 0..2u64 {
            v = two.observe(&ToolCall::new("read_file", same.clone()), &ok(), i * 50);
        }
        assert!(!v.tripped, "同参数 2 步不应判循环");
        v = two.observe(
            &ToolCall::new("read_file", args(&[("path", "D:/w/other.md")])),
            &ok(),
            150,
        );
        assert!(!v.tripped, "参数变化应打断连续计数");

        // 操作员确认回滚后恢复度量。
        breaker.resume();
        assert!(!breaker.verdict().tripped, "resume 后应回到未熔断");
    }

    /// **接线验证①**：走收口函数 `observe_tool_steps`，连续 5 次工具错误 →
    /// 返回暂停判定 + 真实可查的 checkpoint_id（回滚点已落盘为 `paused_for_rollback`）。
    #[test]
    fn circuit_wiring_pauses_with_checkpoint_id_on_consecutive_errors() {
        let mut breaker = CircuitBreaker::new("task-wiring-five-errors");
        let calls: Vec<ToolCall> = (0..CIRCUIT_MAX_CONSECUTIVE_ERRORS)
            .map(|i| call("read_file", &format!("step-{i}")))
            .collect();
        let results: Vec<ToolResult> = calls.iter().map(|_| err()).collect();

        let verdict = observe_tool_steps(&mut breaker, &calls, &results, 0);
        assert!(verdict.tripped, "收口处必须判定熔断（暂停），而非继续空转");
        assert_eq!(
            verdict.reason,
            Some(CircuitReason::ConsecutiveErrors { count: 5 }),
            "熔断原因应是连续 5 次错误"
        );
        let checkpoint_id = verdict
            .checkpoint_id
            .clone()
            .expect("熔断必须返回可回滚点 id");
        assert_eq!(checkpoint_id, breaker.task_id());

        // 回滚点必须真实存在：先建 checkpoint 再置为暂停态（不是只报一个 id）。
        let store = CheckpointStore::open(unique_dir()).unwrap();
        let paused = breaker
            .pause_with_rollback_point(&store, "sess-wiring", "智能体工具回路")
            .expect("熔断后必须能落回滚点");
        assert_eq!(paused.status, PAUSED_FOR_ROLLBACK);
        let loaded = store.get(&checkpoint_id).expect("回滚点必须可按 id 查回");
        assert_eq!(
            loaded.status, PAUSED_FOR_ROLLBACK,
            "查回的回滚点应仍是暂停态"
        );
        assert_eq!(loaded.session_id, "sess-wiring");
        assert!(
            store.list_interrupted().is_empty(),
            "暂停态不应混进「进程中断的在飞任务」清单"
        );
    }

    /// **接线验证②**：成功一步即清零连续错误计数；命中后 `resume()` 复位，
    /// 下一条任务（新熔断器）不继承上一条的错误计数。
    #[test]
    fn circuit_wiring_resumes_after_success_and_does_not_inherit_previous_task() {
        // 3 连错 → 1 成功 → 1 错：连续计数必须清零，不得熔断。
        let mut breaker = CircuitBreaker::new("task-wiring-resume");
        let mut v = CircuitVerdict::ok();
        for i in 0..3u64 {
            v = observe_tool_steps(
                &mut breaker,
                &[call("read_file", &format!("r{i}"))],
                &[err()],
                i * 100,
            );
        }
        assert!(!v.tripped, "3 连错不该熔断，实际 {v:?}");
        v = observe_tool_steps(&mut breaker, &[call("read_file", "after-ok")], &[ok()], 300);
        assert!(!v.tripped);
        v = observe_tool_steps(
            &mut breaker,
            &[call("read_file", "after-ok-err")],
            &[err()],
            400,
        );
        assert!(!v.tripped, "成功之后连续错误计数应已清零，实际 {v:?}");

        // 命中 → resume：熔断态与计数一并复位，重新度量时 4 连错仍不熔断。
        for i in 0..CIRCUIT_MAX_CONSECUTIVE_ERRORS as u64 {
            v = observe_tool_steps(
                &mut breaker,
                &[call("read_file", &format!("trip-{i}"))],
                &[err()],
                500 + i * 100,
            );
        }
        assert!(v.tripped, "5 连错应熔断");
        breaker.resume();
        assert!(
            !breaker.is_tripped() && !breaker.verdict().tripped,
            "resume 后应回到未熔断"
        );
        let mut after = CircuitVerdict::ok();
        for i in 0..4u64 {
            after = observe_tool_steps(
                &mut breaker,
                &[call("read_file", &format!("reset-{i}"))],
                &[err()],
                2000 + i * 100,
            );
        }
        assert!(
            !after.tripped,
            "resume 清空计数后 4 连错不得熔断，实际 {after:?}"
        );

        // 新任务的熔断器从零开始：上一条任务的 5 连错不会顺延。
        let mut next = CircuitBreaker::new("task-wiring-next");
        let mut nv = CircuitVerdict::ok();
        for i in 0..4u64 {
            nv = observe_tool_steps(
                &mut next,
                &[call("read_file", &format!("next-{i}"))],
                &[err()],
                i * 100,
            );
        }
        assert!(
            !nv.tripped,
            "新任务不得继承上一条任务的错误计数，实际 {nv:?}"
        );
    }

    /// **接线验证③**：正常路径（无错 + 低错误率）绝不误熔断。
    #[test]
    fn circuit_wiring_does_not_trip_on_normal_path() {
        let mut breaker = CircuitBreaker::new("task-wiring-normal");
        // 12 步全成功（参数各异，避开同参数 3 步的死循环判定）。
        let calls: Vec<ToolCall> = (0..12)
            .map(|i| call("read_file", &format!("n{i}")))
            .collect();
        let results: Vec<ToolResult> = calls.iter().map(|_| ok()).collect();
        let verdict = observe_tool_steps(&mut breaker, &calls, &results, 0);
        assert!(!verdict.tripped, "全成功路径不得熔断：{verdict:?}");
        assert!(verdict.checkpoint_id.is_none(), "未熔断时不返回回滚点");

        // 20 步里 2 次非连续错误（10% < 15% 阈值、最长连续 1）→ 仍不得熔断。
        let mut noisy = CircuitBreaker::new("task-wiring-noisy");
        let mut nv = CircuitVerdict::ok();
        for i in 0..20u64 {
            let failed = matches!(i, 4 | 13);
            let result = if failed { err() } else { ok() };
            nv = observe_tool_steps(
                &mut noisy,
                &[call("grep", &format!("q{i}"))],
                &[result],
                i * 1_000,
            );
        }
        assert!(!nv.tripped, "10% 错误率低于阈值，不应熔断：{nv:?}");

        // 正常任务里的同名同参连续 3 步（如对同一工具连按同参数调用）：熔断器会判重复，
        // 但 `pauses_task` 必须为 false —— 该轨迹归 doom-loop 的纠错层（3 步提醒 / 5 步中止），
        // 熔断器不得在 3 步就停车（否则正常任务被误杀）。
        let mut legit = CircuitBreaker::new("task-wiring-legit-repeat");
        let same = args(&[("path", "D:/w/report.md")]);
        let mut lv = CircuitVerdict::ok();
        for i in 0..CIRCUIT_MAX_REPEAT_STEPS as u64 {
            lv = observe_tool_steps(
                &mut legit,
                &[ToolCall::new("read_file", same.clone())],
                &[ok()],
                i * 100,
            );
        }
        assert!(lv.tripped, "同参数连续 3 步，熔断器本身应判定重复");
        assert!(
            !pauses_task(&lv),
            "重复判定不得让任务停车（交由 doom-loop 纠错层）"
        );
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 默认并行工具数：单轮内同时跑多少个工具调用。
const DEFAULT_MAX_CONCURRENT: usize = 5;
/// 默认单批工具调用上限（**一轮**内最多接受多少个工具调用）。
///
/// 与「轮数」解耦：轮数已无上限，批量上限必须始终有限——否则
/// `MARGUERITE_SUBAGENT_TOOL_ROUNDS=unlimited` 会把一次模型调用放大成风暴。
const DEFAULT_BATCH_CAP: u32 = 24;
