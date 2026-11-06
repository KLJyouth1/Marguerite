//! 终端沙箱（v2 工作台）
//!
//! 默认拒绝的命令执行层：白名单三分法 → 解释器逃逸拦截 → 路径守卫 →
//! 模式门控 → 资源限制执行 → JSONL 审计。
//! 借鉴 NexusStar sandbox-cli；执行层可注入（便于测试超时/大输出）。

pub mod audit;
pub mod docker;
pub mod path_guard;
pub mod policy;
pub mod policy_store;
pub mod provider;
pub mod rpc;
pub mod snapshot;
pub mod whitelist;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::mode::ModeKind;
use whitelist::{basename, classify_full, has_inline_payload, CommandClass};

/// 本地进程后端标识（不是容器/虚拟机隔离）。
pub const BACKEND_LOCAL_PROCESS: &str = "local-process";
/// Docker 容器后端标识（本轮仅探测，不实现执行）。
pub const BACKEND_DOCKER: &str = "docker";

/// 默认不参与快照的目录名（按本仓库实测：`target*` / `node_modules` / `.git` 占绝对多数）。
///
/// `target` 另有前缀规则（`target-verify-orch` / `target-ours` 等同族构建目录）；
/// 具体匹配见 [`snapshot::is_excluded_dir`]。
pub const DEFAULT_SNAPSHOT_EXCLUDES: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".hg",
    ".svn",
    "dist",
    "build",
    ".next",
    ".cache",
    "__pycache__",
    ".venv",
    "venv",
    ".marguerite",
    ".marguerite-sidegit",
    ".marguerite-sandbox",
];

/// 资源限制
#[derive(Debug, Clone, Copy)]
pub struct ResourceLimit {
    /// 命令超时（秒），默认 60
    pub timeout_sec: u64,
    /// 输出上限（字节），默认 1MB，超限截断
    pub max_output_bytes: usize,
    /// 最大子进程数（防 fork 炸弹，当前为执行层配额占位）
    pub max_children: u32,
}

impl Default for ResourceLimit {
    fn default() -> Self {
        Self {
            timeout_sec: 60,
            max_output_bytes: 1024 * 1024,
            max_children: 8,
        }
    }
}

/// 沙箱执行结果
#[derive(Debug, Clone)]
pub struct SandboxResult {
    /// 决策：allow / deny / path_denied / timeout / error
    pub decision: &'static str,
    /// 标准输出（截断后）
    pub stdout: String,
    /// 标准错误（截断后）
    pub stderr: String,
    /// 退出码（-1 = 未执行/超时/错误）
    pub exit_code: i32,
    /// 耗时（毫秒）
    pub duration_ms: u64,
    /// 输出是否被截断
    pub truncated: bool,
    /// 本次执行对应的审计记录是否真实落盘。
    pub audit_persisted: bool,
    /// 审计落盘失败原因；成功时为 `None`。
    pub audit_error: Option<String>,
}

impl SandboxResult {
    fn denied(decision: &'static str, reason: impl Into<String>) -> Self {
        Self {
            decision,
            stdout: String::new(),
            stderr: reason.into(),
            exit_code: -1,
            duration_ms: 0,
            truncated: false,
            audit_persisted: false,
            audit_error: None,
        }
    }

    fn with_audit_result(mut self, result: std::io::Result<()>) -> Self {
        match result {
            Ok(()) => {
                self.audit_persisted = true;
                self.audit_error = None;
            }
            Err(error) => {
                self.audit_persisted = false;
                self.audit_error = Some(error.to_string());
            }
        }
        self
    }
}

/// 命令执行器输出
pub struct RunnerOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: i32,
    pub timed_out: bool,
}

/// 命令执行器 trait（测试可注入 mock）
#[async_trait]
pub trait CommandRunner: Send + Sync {
    async fn run(&self, argv: &[String], cwd: &Path, timeout: Duration) -> RunnerOutput;
}

/// 真实进程执行器（tokio::process；超时由沙箱层统一包裹，kill_on_drop 兜底杀进程）
pub struct ProcessRunner;

#[async_trait]
impl CommandRunner for ProcessRunner {
    async fn run(&self, argv: &[String], cwd: &Path, _timeout: Duration) -> RunnerOutput {
        use std::process::Stdio;
        use tokio::process::Command;

        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .current_dir(cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let Ok(child) = cmd.spawn() else {
            return RunnerOutput {
                stdout: Vec::new(),
                stderr: format!("无法启动进程: {}", argv[0]).into_bytes(),
                exit_code: -1,
                timed_out: false,
            };
        };
        match child.wait_with_output().await {
            Ok(out) => RunnerOutput {
                stdout: out.stdout,
                stderr: out.stderr,
                exit_code: out.status.code().unwrap_or(-1),
                timed_out: false,
            },
            Err(e) => RunnerOutput {
                stdout: Vec::new(),
                stderr: format!("执行错误: {e}").into_bytes(),
                exit_code: -1,
                timed_out: false,
            },
        }
    }
}

/// 终端沙箱
pub struct Sandbox {
    workspace: PathBuf,
    audit: audit::AuditSink,
    limits: ResourceLimit,
    interactive: Arc<AtomicBool>,
    runner: Box<dyn CommandRunner>,
}

impl Sandbox {
    /// 创建沙箱（工作区目录 + 默认资源限制 + 真实进程执行器）
    pub fn new(workspace: &Path) -> Self {
        Self::with_runner(workspace, Box::new(ProcessRunner))
    }

    /// 创建沙箱（注入执行器，测试用）
    pub fn with_runner(workspace: &Path, runner: Box<dyn CommandRunner>) -> Self {
        let audit_dir = audit::default_audit_dir(workspace);
        Self {
            workspace: workspace.to_path_buf(),
            audit: audit::AuditSink::new(audit_dir),
            limits: ResourceLimit::default(),
            interactive: Arc::new(AtomicBool::new(true)),
            runner,
        }
    }

    /// 设置是否交互（agent 模式写命令门控；非交互 fail-closed）
    pub fn set_interactive(&self, interactive: bool) {
        self.interactive.store(interactive, Ordering::SeqCst);
    }

    /// 设置资源限制
    pub fn set_limits(&mut self, limits: ResourceLimit) {
        self.limits = limits;
    }

    /// 当前资源限制
    pub fn limits(&self) -> ResourceLimit {
        self.limits
    }

    /// 工作区路径
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// 执行命令（完整流水线）
    pub async fn execute(
        &self,
        argv: &[String],
        cwd: &Path,
        mode: ModeKind,
    ) -> Result<SandboxResult> {
        let started = Instant::now();

        // 判定层（同步）
        let check = self.check(argv, cwd, mode);
        if let Some(denied) = check {
            let audit_result = self.audit.record(&self.to_record(&denied, argv, cwd));
            return Ok(denied.with_audit_result(audit_result));
        }

        // 资源限制执行（超时统一在沙箱层包裹，超时随 future drop 由执行器 kill）
        let cwd_resolved = resolve_cwd(cwd);
        let timeout = Duration::from_secs(self.limits.timeout_sec);
        let run_fut = self.runner.run(argv, &cwd_resolved, timeout);
        let runner_out = match tokio::time::timeout(timeout, run_fut).await {
            Ok(out) => out,
            Err(_) => RunnerOutput {
                stdout: Vec::new(),
                stderr: Vec::new(),
                exit_code: -1,
                timed_out: true,
            },
        };
        let duration_ms = started.elapsed().as_millis() as u64;

        let (stdout, truncated) = cap(&runner_out.stdout, self.limits.max_output_bytes);
        let (stderr, _) = cap(&runner_out.stderr, self.limits.max_output_bytes);
        let result = SandboxResult {
            decision: if runner_out.timed_out {
                "timeout"
            } else {
                "allow"
            },
            stdout,
            stderr,
            exit_code: runner_out.exit_code,
            duration_ms,
            truncated,
            audit_persisted: false,
            audit_error: None,
        };
        let audit_result = self.audit.record(&self.to_record(&result, argv, cwd));
        Ok(result.with_audit_result(audit_result))
    }

    /// 判定层：白名单 → 逃逸拦截 → 路径守卫 → 模式门控
    ///
    /// 返回 `Some` 表示命令被拒（含拒绝原因）。
    fn check(&self, argv: &[String], cwd: &Path, mode: ModeKind) -> Option<SandboxResult> {
        if argv.is_empty() {
            return Some(SandboxResult::denied("deny", "空命令"));
        }
        let base = basename(argv.first().map(String::as_str).unwrap_or(""));

        // 1) 白名单三分法 + git 子命令 + 参数复核
        match classify_full(argv) {
            CommandClass::Deny => {
                return Some(SandboxResult::denied("deny", whitelist::deny_reason(argv)));
            }
            CommandClass::ReadOnly => {}
            CommandClass::Write => {
                // 4) 模式门控
                match mode_gate(mode, &self.interactive) {
                    Ok(()) => {}
                    Err(reason) => {
                        return Some(SandboxResult::denied("deny", reason));
                    }
                }
            }
        }

        // 2) 解释器逃逸拦截（python -c / node -e / ...）
        if whitelist::INTERPRETERS.contains(&base) && has_inline_payload(base, &argv[1..]) {
            return Some(SandboxResult::denied(
                "deny",
                format!("解释器 '{base}' 内联执行被拦截"),
            ));
        }

        // 3) 路径守卫（cwd 必须位于工作区子树内）
        if !validate_cwd(cwd, &self.workspace) {
            return Some(SandboxResult::denied(
                "path_denied",
                format!("工作目录 {:?} 在工作区外", cwd),
            ));
        }

        None
    }

    /// 组装审计记录
    fn to_record(&self, result: &SandboxResult, argv: &[String], cwd: &Path) -> audit::AuditRecord {
        audit::AuditRecord {
            ts: chrono::Local::now().to_rfc3339(),
            trace_id: Uuid::new_v4().to_string(),
            decision: result.decision.to_string(),
            command: argv.first().cloned().unwrap_or_default(),
            args: argv.to_vec(),
            cwd: cwd.display().to_string(),
            exit_code: result.exit_code,
            duration_ms: result.duration_ms,
            stdout_bytes: result.stdout.len(),
            stderr_bytes: result.stderr.len(),
        }
    }
}

/// 模式门控：Write 类命令按模式判定
fn mode_gate(mode: ModeKind, interactive: &AtomicBool) -> Result<(), String> {
    match mode {
        ModeKind::Plan => Err("plan 模式禁止写命令".to_string()),
        ModeKind::Bloom => Ok(()),
        ModeKind::Ensemble => Ok(()),
        ModeKind::OmniTranscend => Ok(()),
        ModeKind::Agent => {
            if interactive.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err("写命令需审批（非交互默认拒绝）".to_string())
            }
        }
    }
}

/// 路径守卫：cwd 规范化后必须是工作区的子路径（组件级前缀匹配）。
///
/// F-05 修复：canonicalize **失败即拒绝**（fail-closed）。旧实现失败时回退原始
/// 路径比较，符号链接/不存在路径可能绕过前缀判定；而 cwd 不存在时命令本就
/// 无法执行，拒绝不会损失合法能力。
fn validate_cwd(cwd: &Path, workspace: &Path) -> bool {
    let (Ok(cwd_c), Ok(ws_c)) = (std::fs::canonicalize(cwd), std::fs::canonicalize(workspace))
    else {
        return false;
    };
    cwd_c.starts_with(&ws_c)
}

/// 解析 cwd：canonicalize 失败则退回原值（判定层已保证在工作区内）
fn resolve_cwd(cwd: &Path) -> PathBuf {
    std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf())
}

/// 输出截断（上限 max 字节，超限标记 truncated）
fn cap(bytes: &[u8], max: usize) -> (String, bool) {
    if bytes.len() <= max {
        (String::from_utf8_lossy(bytes).into_owned(), false)
    } else {
        (String::from_utf8_lossy(&bytes[..max]).into_owned(), true)
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 可替换沙箱后端（SandboxProvider）
//
// 设计依据：`docs/research/2026-11-03-mausbot-rakazo.md` §3.3。
// 关键纪律：**能力必须诚实**——没有后端、没有隔离、 Docker 缺失，都要返回
// `supported=false` / `status="unsupported"` 并带真实原因，绝不把「只有策略层」
// 渲染成「已启用隔离」。
// ───────────────────────────────────────────────────────────────────────────

/// 后端能力报告（`sandbox.provider.capabilities` RPC 直接序列化它）。
///
/// 字段语义刻意分开：
/// - `supported`：**此刻能否真正承担执行**（Docker 缺失 = false）；
/// - `isolated`：是否提供宿主机之外的隔离边界（本地进程后端恒 false）；
/// - `detected`：外部运行时是否被探测到（Docker 存在但后端未实现时 true / supported false）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SandboxCapabilities {
    /// `local-process` / `docker`
    pub backend: String,
    /// 此刻是否可真正执行（不是「声明有」）
    pub supported: bool,
    /// 是否有宿主机之外的隔离边界
    pub isolated: bool,
    /// 外部运行时探测结果（本地后端恒 true）
    pub detected: bool,
    /// 能否执行命令
    pub execution: bool,
    /// 能否导出工作区快照
    pub snapshot: bool,
    /// 能否从快照恢复
    pub restore: bool,
    /// 图形桌面 / PTY / 持久 home / 接管（本轮本地后端全 false）
    pub graphical: bool,
    pub pty: bool,
    pub persistent_home: bool,
    pub takeover: bool,
    /// 机器可读状态：`supported` / `unsupported`
    pub status: String,
    /// 人话原因（`unsupported` 时必填，不得为空）
    pub reason: String,
    /// 平台标识
    pub platform: String,
}

impl SandboxCapabilities {
    /// 统一收敛 status：`supported` 是唯一真相，不允许两侧自相矛盾。
    pub fn finalize(mut self) -> Self {
        self.status = if self.supported {
            "supported".to_string()
        } else {
            "unsupported".to_string()
        };
        if !self.supported && self.reason.trim().is_empty() {
            self.reason = "后端未提供原因（按 unsupported 处理）".to_string();
        }
        self
    }
}

/// 后端开通规格
#[derive(Debug, Clone)]
pub struct SandboxSpec {
    /// 主工作区根（必须存在）
    pub workspace: PathBuf,
    /// 额外允许根（多根会话）
    pub extra_roots: Vec<PathBuf>,
    /// 环境变量白名单（只有名单中的变量会传给子进程）
    pub env_allowlist: Vec<String>,
    /// 默认超时
    pub timeout: Duration,
    /// 默认输出上限（stdout / stderr 各自）
    pub max_output_bytes: usize,
}

impl Default for SandboxSpec {
    fn default() -> Self {
        Self {
            workspace: PathBuf::new(),
            extra_roots: Vec::new(),
            env_allowlist: default_env_allowlist(),
            timeout: crate::security::exec::DEFAULT_TIMEOUT,
            max_output_bytes: crate::security::exec::DEFAULT_MAX_OUTPUT,
        }
    }
}

/// 默认环境变量白名单：够让 cmd/PowerShell/构建工具找到系统路径，但**不传**
/// API key、令牌、用户私有变量。
pub fn default_env_allowlist() -> Vec<String> {
    [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "SystemDrive",
        "WINDIR",
        "COMSPEC",
        "TEMP",
        "TMP",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "NUMBER_OF_PROCESSORS",
        "PSModulePath",
        "LANG",
        "LC_ALL",
        "TERM",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// 已开通的后端句柄（工作区 + 允许根 + 句柄 id）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxHandle {
    pub id: String,
    pub backend: String,
    pub workspace: PathBuf,
    pub roots: Vec<PathBuf>,
    /// 生效的环境变量白名单（来自 `SandboxSpec`，执行时以此为准）
    pub env_allowlist: Vec<String>,
}

/// 一次执行请求（与 `security::exec` 的解耦形状：shell 用 id 字符串传递）。
#[derive(Debug, Clone)]
pub struct SandboxExecRequest {
    pub command: String,
    /// 绝对路径或相对 `handle.workspace` 的路径；越界即拒绝
    pub cwd: PathBuf,
    pub timeout: Duration,
    /// `default|cmd|powershell|pwsh|bash|sh`
    pub shell: String,
    pub max_output_bytes: usize,
}

impl SandboxExecRequest {
    pub fn new(command: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            command: command.into(),
            cwd: cwd.into(),
            timeout: crate::security::exec::DEFAULT_TIMEOUT,
            shell: "default".to_string(),
            max_output_bytes: crate::security::exec::DEFAULT_MAX_OUTPUT,
        }
    }
}

/// 执行结果（`decision` 与 `security::SandboxResult` 同词表：allow/timeout/error）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxExecResult {
    pub decision: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub truncated: bool,
    pub duration_ms: u64,
}

/// 快照选项
#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    /// 快照落盘目录（`<id>.tar.zst` + `<id>.manifest.json`）
    pub dest_dir: PathBuf,
    /// 不打包的目录名（默认 [`DEFAULT_SNAPSHOT_EXCLUDES`]）
    pub excludes: Vec<String>,
    /// 源文件总量上限（超限即中止，避免悄悄吞掉半张快照）
    pub max_total_bytes: u64,
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            dest_dir: PathBuf::new(),
            excludes: DEFAULT_SNAPSHOT_EXCLUDES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            max_total_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}

/// 快照结果（含内容哈希与归档哈希）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub id: String,
    pub backend: String,
    pub archive_path: String,
    pub manifest_path: String,
    /// `.tar.zst` 字节数
    pub archive_bytes: u64,
    /// 源文件总字节数（未压缩）
    pub total_bytes: u64,
    pub files: u64,
    /// 归档文件 sha256
    pub archive_sha256: String,
    /// 逐文件内容哈希的聚合哈希（path\0sha256 排序后）
    pub content_hash: String,
    pub created_at: String,
    pub duration_ms: u64,
    pub excluded: Vec<String>,
}

/// 恢复报告：校验结果必须可核对，不能只说「恢复成功」。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub files_restored: u64,
    pub bytes_restored: u64,
    pub verified_files: u64,
    /// 任何与清单 sha256 不一致的文件（空 = 全一致）
    pub mismatches: Vec<String>,
    pub archive_sha256_verified: bool,
    pub duration_ms: u64,
}

/// 可替换沙箱后端。
///
/// 实现约束：
/// - `capabilities` 必须是**实测/探测结果**，不是愿望清单；
/// - 不支持的操作用 `Err` 明确拒绝，不得静默成功；
/// - `snapshot` 必须记录逐文件 sha256，`restore` 必须校验。
#[async_trait]
pub trait SandboxProvider: Send + Sync {
    /// 后端标识（`local-process` / `docker`）
    fn kind(&self) -> &'static str;

    /// 能力报告（诚实：不支持要带原因）
    fn capabilities(&self) -> SandboxCapabilities;

    /// 开通后端（本地后端 = 校验工作区并生成句柄；Docker = 当前返回 unsupported）
    async fn provision(&self, spec: &SandboxSpec) -> Result<SandboxHandle>;

    /// 执行命令（工作目录限制 + 环境白名单 + 超时杀进程树 + 输出截断 + 越界路径拒绝）
    async fn exec(
        &self,
        handle: &SandboxHandle,
        req: &SandboxExecRequest,
    ) -> Result<SandboxExecResult>;

    /// 导出工作区快照（tar + zstd + 逐文件 sha256）
    async fn snapshot(
        &self,
        handle: &SandboxHandle,
        options: &SnapshotOptions,
    ) -> Result<SnapshotInfo>;

    /// 从快照恢复并逐文件校验 sha256
    async fn restore(&self, handle: &SandboxHandle, source: &Path) -> Result<RestoreReport>;

    /// 销毁后端资源（本地后端无守护资源，等价 no-op；不得删除用户快照）
    async fn destroy(&self, handle: &SandboxHandle) -> Result<()>;
}

/// 执行入口到后端的绑定（`security::exec::exec_with_scoped` 消费）。
#[derive(Clone)]
pub struct SandboxScope {
    pub provider: Arc<dyn SandboxProvider>,
    pub handle: SandboxHandle,
}

#[cfg(test)]
mod penetration_tests;
