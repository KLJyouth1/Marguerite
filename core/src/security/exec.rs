//! 沙箱执行：经命令护栏校验后，在工作区内以受限方式运行外部命令
//!
//! - 命令先过 `CommandGuard` 静态拦截；
//! - 进程 `current_dir` 限定为工作区（不切换全局目录）；
//! - 通过操作系统超时机制强制终止（防挂死），Windows 上**连同子进程树**终止；
//! - 输出有上限（默认 256KB），超出部分继续排空但不再累积，并标记 `truncated`；
//! - 可选 shell：`cmd` / `powershell` / `pwsh` / `bash` / `sh` / 平台默认。
//!
//! # 为什么需要多 shell、输出上限与进程树终止
//!
//! 仅 `cmd /C` 一条路时，PowerShell 项目里的命令语法（`$env:FOO` / `Get-ChildItem`）
//! 根本无法执行；输出无上限时，一次 `dir /s C:\` 就能把上下文与内存一起打爆；
//! 超时只 `kill_on_drop` 杀直接子进程时，`npm run dev` 超时后 `node` 仍在后台占端口。
//! 因此支持多 shell、输出累积上限、以及 Windows 上连同子进程树终止。

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

use super::command_guard::CommandGuard;

/// 单次执行结果
#[derive(Debug, Clone)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    /// 输出被上限截断（stdout 或 stderr）
    pub truncated: bool,
    pub duration_ms: u64,
}

/// 默认命令执行超时
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// 默认输出上限（stdout / stderr 各自）
pub const DEFAULT_MAX_OUTPUT: usize = 256 * 1024;

/// 执行所用 shell。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecShell {
    /// 平台默认（Windows `cmd /C`，Unix `sh -c`）
    Default,
    Cmd,
    PowerShell,
    Pwsh,
    Bash,
    Sh,
}

impl ExecShell {
    /// 解析 shell id；`None` 表示未知 id（由调用方报错，不静默回落）。
    pub fn from_id(raw: &str) -> Option<Self> {
        Some(match raw.trim().to_ascii_lowercase().as_str() {
            "" | "default" | "auto" => ExecShell::Default,
            "cmd" | "cmd.exe" => ExecShell::Cmd,
            "powershell" | "windows-powershell" | "ps" | "ps5" => ExecShell::PowerShell,
            "pwsh" | "ps7" | "powershell7" => ExecShell::Pwsh,
            "bash" | "git-bash" | "gitbash" => ExecShell::Bash,
            "sh" | "posix" => ExecShell::Sh,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            ExecShell::Default => "default",
            ExecShell::Cmd => "cmd",
            ExecShell::PowerShell => "powershell",
            ExecShell::Pwsh => "pwsh",
            ExecShell::Bash => "bash",
            ExecShell::Sh => "sh",
        }
    }
}

/// 一次执行的完整请求（超时 / shell / 输出上限都可控）。
#[derive(Debug, Clone)]
pub struct ExecRequest<'a> {
    pub cmd: &'a str,
    pub cwd: &'a Path,
    pub timeout: Duration,
    pub shell: ExecShell,
    pub max_output_bytes: usize,
    /// `Some(names)` 时：先 `env_clear()`，再只注入这些变量（缺失的静默跳过）。
    /// `None`（默认）= 继承父进程环境，**与改造前完全一致**。
    pub env_allowlist: Option<Vec<String>>,
}

impl<'a> ExecRequest<'a> {
    pub fn new(cmd: &'a str, cwd: &'a Path) -> Self {
        Self {
            cmd,
            cwd,
            timeout: DEFAULT_TIMEOUT,
            shell: ExecShell::Default,
            max_output_bytes: DEFAULT_MAX_OUTPUT,
            env_allowlist: None,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_shell(mut self, shell: ExecShell) -> Self {
        self.shell = shell;
        self
    }

    pub fn with_max_output(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes.max(1024);
        self
    }

    /// 环境变量白名单（沙箱 provider 用；旧路径不调用它）。
    pub fn with_env_allowlist(mut self, names: Vec<String>) -> Self {
        self.env_allowlist = Some(names);
        self
    }
}

/// 在沙箱中执行一条 shell 命令（兼容入口，使用平台默认 shell）。
pub async fn sandboxed_exec(
    cmd: &str,
    cwd: &Path,
    timeout: Duration,
    guard: &CommandGuard,
) -> Result<ExecOutput> {
    exec_with(&ExecRequest::new(cmd, cwd).with_timeout(timeout), guard).await
}

/// 按请求执行：护栏 → 构造 shell → 有界读取 → 超时树终止。
///
/// 这是**旧路径**。`exec_with_scoped(None)` 与它逐字节一致；provider 打开时
/// `exec_with_scoped(Some(scope))` 才改走 `sandbox::SandboxProvider`。
pub async fn exec_with(req: &ExecRequest<'_>, guard: &CommandGuard) -> Result<ExecOutput> {
    super::exec_policy::check(req.cmd).map_err(|e| anyhow!("{e}"))?;
    guard.check(req.cmd)?;
    exec_direct(req).await
}

/// 带作用域的执行入口：`scope=None` = 旧路径；`Some` = 后端执行。
///
/// 它与旧路径共用同一份 [`exec_direct`]（护栏、超时、杀进程树、输出截断不复制），
/// 所以「切换关闭时行为与现状一致」不是口头承诺，而是同一段代码。
pub async fn exec_with_scoped(
    req: &ExecRequest<'_>,
    guard: &CommandGuard,
    scope: Option<&crate::sandbox::SandboxScope>,
) -> Result<ExecOutput> {
    // 沙箱策略闸门必须在 provider 分支**之前**：provider 后端自己也调 `exec_direct`，
    // 放在这里才能让 `Off` 与 `Local` 两条路都被同一道闸覆盖。
    super::exec_policy::check(req.cmd).map_err(|e| anyhow!("{e}"))?;
    if let Some(scope) = scope {
        let sandbox_req = crate::sandbox::SandboxExecRequest {
            command: req.cmd.to_string(),
            cwd: req.cwd.to_path_buf(),
            timeout: req.timeout,
            shell: req.shell.id().to_string(),
            max_output_bytes: req.max_output_bytes,
        };
        // provider 内部先过它自己的 CommandGuard（构造时注入同一实例即可）。
        let result = scope.provider.exec(&scope.handle, &sandbox_req).await?;
        return Ok(ExecOutput {
            stdout: result.stdout,
            stderr: result.stderr,
            exit_code: result.exit_code,
            truncated: result.truncated,
            duration_ms: result.duration_ms,
        });
    }
    guard.check(req.cmd)?;
    exec_direct(req).await
}

/// 受控执行本体（**不含** CommandGuard；由 [`exec_with`] / provider 各自先判定）。
///
/// `pub(crate)`：`sandbox::provider::LocalProcessProvider` 复用同一实现，
/// 不允许再写第二份超时/截断逻辑。
pub(crate) async fn exec_direct(req: &ExecRequest<'_>) -> Result<ExecOutput> {
    exec_direct_with_mode(req, SpawnMode::from_env()).await
}

/// spawn 方式开关。
///
/// 默认 `Std`（`tokio::process::Command`，与改造前逐字节一致）；只有显式设置
/// `MARGUERITE_RUST_EXEC_SPAWN=win32` 才走 [`crate::security::win_spawn`] 的
/// 挂起创建路径。Step 1 的目标是「行为等价」而不是「默认生效」——退回只需取消设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpawnMode {
    Std,
    Win32,
    /// 新 spawner + 受限令牌（Step 2；`MARGUERITE_RUST_EXEC_TOKEN=restricted`）。
    Win32Restricted,
}

impl SpawnMode {
    pub(crate) fn from_env() -> Self {
        #[cfg(windows)]
        {
            // 令牌开关优先：打开令牌必然走新 spawner。
            if std::env::var("MARGUERITE_RUST_EXEC_TOKEN")
                .map(|value| value.trim().eq_ignore_ascii_case("restricted"))
                .unwrap_or(false)
            {
                return SpawnMode::Win32Restricted;
            }
            if std::env::var("MARGUERITE_RUST_EXEC_SPAWN")
                .map(|value| value.trim().eq_ignore_ascii_case("win32"))
                .unwrap_or(false)
            {
                return SpawnMode::Win32;
            }
        }
        SpawnMode::Std
    }
}

/// 两种 spawn 方式的统一句柄（读取 / 等待 / 取 PID）。
enum Spawned {
    Std(Child),
    #[cfg(windows)]
    Win32(crate::security::win_spawn::WinChild),
}

impl Spawned {
    fn pid(&self) -> Option<u32> {
        match self {
            Spawned::Std(child) => child.id(),
            #[cfg(windows)]
            Spawned::Win32(child) => Some(child.pid()),
        }
    }

    fn take_stdout(&mut self) -> Option<Box<dyn AsyncRead + Unpin + Send>> {
        match self {
            Spawned::Std(child) => child
                .stdout
                .take()
                .map(|stdout| Box::new(stdout) as Box<dyn AsyncRead + Unpin + Send>),
            #[cfg(windows)]
            Spawned::Win32(child) => child
                .take_stdout()
                .map(|stdout| Box::new(stdout) as Box<dyn AsyncRead + Unpin + Send>),
        }
    }

    fn take_stderr(&mut self) -> Option<Box<dyn AsyncRead + Unpin + Send>> {
        match self {
            Spawned::Std(child) => child
                .stderr
                .take()
                .map(|stderr| Box::new(stderr) as Box<dyn AsyncRead + Unpin + Send>),
            #[cfg(windows)]
            Spawned::Win32(child) => child
                .take_stderr()
                .map(|stderr| Box::new(stderr) as Box<dyn AsyncRead + Unpin + Send>),
        }
    }

    async fn wait(&mut self) -> std::io::Result<i32> {
        match self {
            Spawned::Std(child) => child.wait().await.map(|status| status.code().unwrap_or(-1)),
            #[cfg(windows)]
            Spawned::Win32(child) => child.wait().await,
        }
    }
}

pub(crate) async fn exec_direct_with_mode(
    req: &ExecRequest<'_>,
    mode: SpawnMode,
) -> Result<ExecOutput> {
    let mut command = build_shell_command(req)?;
    command
        .current_dir(req.cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    // 环境变量白名单：先清空，再只注入名单内的变量。
    // `None` 时完全不动环境（旧行为）。
    if let Some(names) = &req.env_allowlist {
        let mut values: Vec<(String, String)> = names
            .iter()
            .filter_map(|name| std::env::var(name).ok().map(|v| (name.clone(), v)))
            .collect();
        // 白名单含 COMSPEC 而父环境缺失时补同一合成值：否则两条 spawner 的子 cmd
        // 各用自身映像路径合成，解析路径大小写可能不同，同一请求两条路径的 `set`
        // 输出不再逐字节一致（env_clear 会先清掉 ensure_cmd_environment 的补值）。
        let has_comspec = values
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("COMSPEC"));
        if !has_comspec && names.iter().any(|n| n.eq_ignore_ascii_case("COMSPEC")) {
            let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            values.push((
                "COMSPEC".to_string(),
                format!("{system_root}\\System32\\cmd.exe"),
            ));
        }
        command.env_clear();
        command.envs(values);
    }
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    // 作业对象先建好、spawn 后立即把子进程放进去（缩小后代游离到作业之外的窗口）。
    // 声明在 `spawned` 之前：drop 顺序为「spawned 先、job 后」，句柄晚于子进程关闭。
    let exec_job = crate::sandbox::job::ExecJob::new();
    let mut spawned = match mode {
        SpawnMode::Std => {
            let child = command
                .spawn()
                .map_err(|e| anyhow!("failed to spawn `{}`: {}", req.shell.id(), e))?;
            #[cfg(windows)]
            if let Some(job) = exec_job.as_ref() {
                if let Some(raw) = child.raw_handle() {
                    job.assign(raw as isize);
                }
            }
            Spawned::Std(child)
        }
        #[cfg(windows)]
        SpawnMode::Win32 => {
            // 新路径：挂起创建 → 进 Job → 恢复线程（顺序由 win_spawn 内部保证）。
            let child = crate::security::win_spawn::spawn(
                &command,
                req.env_allowlist.is_some(),
                exec_job.as_ref(),
            )
            .map_err(|e| anyhow!("failed to spawn `{}`: {}", req.shell.id(), e))?;
            Spawned::Win32(child)
        }
        #[cfg(windows)]
        SpawnMode::Win32Restricted => {
            let child = crate::security::win_spawn::spawn_restricted(
                &command,
                req.env_allowlist.is_some(),
                exec_job.as_ref(),
            )
            .map_err(|e| anyhow!("failed to spawn `{}`: {}", req.shell.id(), e))?;
            Spawned::Win32(child)
        }
        #[cfg(not(windows))]
        SpawnMode::Win32 | SpawnMode::Win32Restricted => {
            return Err(anyhow!("win32 spawner 仅在 Windows 上可用"));
        }
    };
    let pid = spawned.pid();
    // 声明在 `spawned` 之后：drop 顺序是「后声明先 drop」，于是取消时先杀树、后由
    // `kill_on_drop`（或 WinChild 的 Drop）收直接子进程 —— 顺序反了的话父进程先死，
    // 孙进程被重新挂到别的父节点，`taskkill /T` 就再也找不到它。
    // 杀树优先用作业对象（`exec_job` 声明更早、drop 更晚，借用合法且句柄届时仍有效）。
    let mut tree = ProcessTreeGuard::new(pid).with_job(exec_job.as_ref());

    let mut out_task = tokio::spawn(read_capped(spawned.take_stdout(), req.max_output_bytes));
    let mut err_task = tokio::spawn(read_capped(spawned.take_stderr(), req.max_output_bytes));
    let started = Instant::now();

    match tokio::time::timeout(req.timeout, spawned.wait()).await {
        Ok(Ok(exit_code)) => {
            // 审计 CTL-04：子进程退出不等于管道关闭 —— 孙进程可能继承了
            // stdout/stderr 的写端，读取任务会在 EOF 前一直阻塞。原实现先
            // `disarm()` 再无限等读取，外层 timeout 到点只会 drop future，
            // 守卫已解除武装 → 进程树再也不被杀。
            // 现在：先给读取一个有界排空窗口；超时则终止进程树关闭管道，
            // 并显式 abort 读取任务，成功路径同样不再无界等待。
            let drain = async {
                let (stdout, out_trunc) = (&mut out_task)
                    .await
                    .map_err(|error| anyhow!("stdout read task failed: {error}"))??;
                let (stderr, err_trunc) = (&mut err_task)
                    .await
                    .map_err(|error| anyhow!("stderr read task failed: {error}"))??;
                Ok::<_, anyhow::Error>((stdout, out_trunc, stderr, err_trunc))
            };
            match tokio::time::timeout(Duration::from_secs(PIPE_DRAIN_TIMEOUT_SECS), drain).await {
                Ok(Ok((stdout, out_trunc, stderr, err_trunc))) => {
                    tree.disarm();
                    Ok(ExecOutput {
                        stdout: decode_console(&stdout),
                        stderr: decode_console(&stderr),
                        exit_code,
                        truncated: out_trunc || err_trunc,
                        duration_ms: started.elapsed().as_millis() as u64,
                    })
                }
                Ok(Err(e)) => {
                    tree.disarm();
                    Err(e)
                }
                Err(_) => {
                    // 孙进程仍在写管道：终止整棵进程树，让读取任务拿到 EOF/错误。
                    let killed = if exec_job.as_ref().is_some_and(|job| job.is_bound()) {
                        exec_job.as_ref().is_some_and(|job| job.terminate())
                    } else {
                        kill_process_tree(pid).await
                    };
                    tree.disarm();
                    out_task.abort();
                    err_task.abort();
                    let _ = out_task.await;
                    let _ = err_task.await;
                    Err(anyhow!(
                        "command exited but stdout/stderr pipes stayed open for {}s ({}); output drain aborted",
                        PIPE_DRAIN_TIMEOUT_SECS,
                        if killed {
                            "process tree terminated"
                        } else {
                            "process tree termination unverified"
                        }
                    ))
                }
            }
        }
        Ok(Err(e)) => Err(anyhow!("command execution error: {}", e)),
        Err(_) => {
            // 超时：先终止进程树，再收尸。读取任务必须显式 abort；
            // 孙进程若继承管道，等待它自然 EOF 会超出原超时预算。
            // 已进作业对象的优先用 TerminateJobObject（不受 PID 复用/父先退出的影响）；
            // 否则退回原有的 taskkill /T。
            let killed = if exec_job.as_ref().is_some_and(|job| job.is_bound()) {
                exec_job.as_ref().is_some_and(|job| job.terminate())
            } else {
                kill_process_tree(pid).await
            };
            tree.disarm();
            let reaped = matches!(
                tokio::time::timeout(Duration::from_secs(EXEC_TIMEOUT_SECS), spawned.wait()).await,
                Ok(Ok(_))
            );
            out_task.abort();
            err_task.abort();
            let _ = out_task.await;
            let _ = err_task.await;
            let termination = if killed && reaped {
                "process tree terminated"
            } else {
                "process tree termination unverified"
            };
            Err(anyhow!(
                "command timed out after {:?} ({}): {}",
                req.timeout,
                termination,
                req.cmd
            ))
        }
    }
}

/// 识别「单条 powershell / pwsh 调用」并按 argv 直接构造命令；否则返回 `None`。
///
/// 为什么只做这一种形态：`cmd /C "<整串>"` 会把 Rust 传给它的 `\"` 原样交给子程序，
/// 于是 `-File "…"` / `-Command "…"` 里的引号变成字面字符。argv 直连没有这层再解析，
/// 与 `tools/computer_use.rs` / `tools/builtin/win_auto.rs` 的正确范式一致。
/// 含真实 shell 操作符（`&&`、`||`、`|`、重定向）的命令返回 `None`，仍交给 cmd 处理。
#[cfg(windows)]
fn direct_powershell_call(cmd: &str) -> Option<Command> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let argv = split_windows_argv(trimmed);
    let exe = argv.first()?.to_ascii_lowercase();
    let is_ps = matches!(
        exe.as_str(),
        "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe"
    );
    if !is_ps {
        return None;
    }
    // 操作符必须按「独立 token」判断：引号内的 `|` 属于脚本内容，不是管道。
    if argv.iter().any(|t| {
        matches!(t.as_str(), "&&" | "||" | "|" | ">" | ">>" | "<" | ";")
            || t.starts_with('>')
            || t.starts_with('<')
    }) {
        return None;
    }
    let has_script_arg = argv.iter().any(|t| {
        let low = t.to_ascii_lowercase();
        matches!(
            low.as_str(),
            "-file" | "-f" | "-command" | "-c" | "-encodedcommand"
        )
    });
    if !has_script_arg {
        return None;
    }
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]);
    Some(c)
}

/// 极简 Windows 命令行分词（仅供 [`direct_powershell_call`] 识别直连程序调用）。
///
/// 支持双引号包裹、`\"` 转义与空参数（`""`）；不处理 cmd 的 `^` 转义（那种命令
/// 本来就会命中外面的操作符判断、继续走 cmd）。
#[cfg(windows)]
fn split_windows_argv(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                chars.next();
                cur.push('"');
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 按请求构造 `Command`：不同 shell 的参数语义完全不同，必须分别拼。
fn build_shell_command(req: &ExecRequest<'_>) -> Result<Command> {
    let cmd = req.cmd;
    // Windows 专属：`powershell/pwsh -File "路径"` 这类**单条程序调用**必须 argv 直连。
    //
    // 事故（真机截图）：模型生成 `powershell -ExecutionPolicy Bypass -File "C:\...\x.ps1"`
    // 交给 `cmd /C`，Rust 会把内部双引号转义成 `\"`，而 cmd 不认这种转义 →
    // PowerShell 收到带字面引号的路径 → `Illegal characters in path`，脚本根本没跑。
    // 仓库里 `tools/computer_use.rs:59-66` 与 `tools/builtin/win_auto.rs` 早已记录同一坑，
    // 但通用 shell 路径漏了这条。这里补上：只拦「单个 powershell 调用、无 shell 操作符」
    // 的形态，复合命令（&&、||、|、重定向）仍走 cmd，语义不变。
    #[cfg(windows)]
    if matches!(req.shell, ExecShell::Cmd | ExecShell::Default) {
        if let Some(c) = direct_powershell_call(cmd) {
            return Ok(c);
        }
    }
    // `mut` 只在 Unix 分支（process_group）需要；Windows 上没有可变调用。
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut command = match req.shell {
        ExecShell::Default => {
            if cfg!(windows) {
                cmd_command(cmd)
            } else {
                let mut c = Command::new("sh");
                c.arg("-c").arg(cmd);
                c
            }
        }
        ExecShell::Cmd => {
            if !cfg!(windows) {
                return Err(anyhow!("cmd 仅在 Windows 上可用"));
            }
            cmd_command(cmd)
        }
        ExecShell::PowerShell => {
            if !cfg!(windows) {
                return Err(anyhow!("Windows PowerShell 仅在 Windows 上可用"));
            }
            let mut c = Command::new("powershell");
            c.args(["-NoLogo", "-NoProfile", "-Command"]).arg(cmd);
            c
        }
        ExecShell::Pwsh => {
            let mut c = Command::new("pwsh");
            c.args(["-NoLogo", "-NoProfile", "-Command"]).arg(cmd);
            c
        }
        ExecShell::Bash => {
            // `-lc` 让 .profile / .bashrc 里的 PATH 生效（nvm、conda 等）
            let mut c = Command::new("bash");
            c.args(["-lc", cmd]);
            c
        }
        ExecShell::Sh => {
            let mut c = Command::new("sh");
            c.arg("-c").arg(cmd);
            c
        }
    };
    // Python 子命令统一 UTF-8（与 `tools/code.rs`、`tools/cli_anything.rs` 同口径）。
    // 现场（2026-12-11 复查 `D:/Downloads/聊天/gen/dl_turbo.err`）：脚本把 stderr 重定向到
    // 文件时，控制台代码页（简中 CP936）把 tqdm 进度条写成 GBK，事后读日志就是乱码。
    // 只补缺省值：用户显式设置的 PYTHONIOENCODING / PYTHONUTF8 一律不动。
    if std::env::var_os("PYTHONIOENCODING").is_none() {
        command.env("PYTHONIOENCODING", "utf-8");
    }
    if std::env::var_os("PYTHONUTF8").is_none() {
        command.env("PYTHONUTF8", "1");
    }
    #[cfg(unix)]
    {
        // 独立进程组：shell 被终止时不会把宿主一起带走（超时按组发信号）。
        // tokio 的 Command 在 Unix 上自带 `process_group`（无需 std 的 CommandExt）。
        command.process_group(0);
    }
    Ok(command)
}

/// 构造 `cmd /C` 调用（含 UTF-8 代码页前置与命令解析环境兜底）。
///
/// 两个真机教训：
/// 1. 旧实现写 `chcp 65001 >nul && <cmd>`。`&&` 是**条件**串联：一旦 chcp 失败
///    （精简/受限环境里 `chcp.com` 不可解析，cmd 报「'chcp' 不是内部或外部命令」），
///    整条用户命令根本不会执行，agent 只看到 exit 1 然后原样重试十几次。
///    改为 `&`（无条件串联）+ `2>&1` 吞掉 chcp 自身的错误输出：代码页切不成不影响
///    用户命令，输出再由 [`decode_console`] 兜底解码。
/// 2. 子进程若继承到被裁剪的 `PATH` / `PATHEXT`，cmd 连内建以外的命令都解析不了。
///    这里只做**补全**（缺才加），不覆盖用户环境。
#[cfg(windows)]
fn cmd_command(cmd: &str) -> Command {
    let mut c = Command::new("cmd");
    let mut line = String::from("chcp 65001 >nul 2>&1 & ");
    line.push_str(cmd);
    c.arg("/C").arg(line);
    ensure_cmd_environment(&mut c);
    c
}

#[cfg(not(windows))]
fn cmd_command(cmd: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd);
    c
}

/// 补全 cmd 解析命令所需的环境变量（缺才补，已有的不动）。
#[cfg(windows)]
fn ensure_cmd_environment(command: &mut Command) {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let system32 = format!("{system_root}\\System32");
    // COMSPEC 缺失时显式补上（缺才补，已有的不动）：父环境没有 COMSPEC 时，子 cmd 会
    // 用自身映像路径合成一个，而两条 spawner 对 `cmd` 的解析路径大小写可能不同
    // （实测 `system32` vs `SYSTEM32`），同一请求两条路径的 `set` 输出就不再逐字节一致。
    if std::env::var_os("COMSPEC").is_none() {
        command.env("COMSPEC", format!("{system32}\\cmd.exe"));
    }
    let path = std::env::var("PATH").unwrap_or_default();
    if !path.split(';').any(|p| {
        p.trim()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(&system32)
    }) {
        let merged = if path.is_empty() {
            system32.clone()
        } else {
            format!("{system32};{path}")
        };
        command.env("PATH", merged);
    }
    let pathext = std::env::var("PATHEXT").unwrap_or_default();
    if !pathext.to_ascii_uppercase().contains(".COM") {
        // chcp 是 `chcp.com`：PATHEXT 少了 .COM 就会被 cmd 判成「不是内部或外部命令」。
        let merged = if pathext.is_empty() {
            ".COM;.EXE;.BAT;.CMD".to_string()
        } else {
            format!(".COM;{pathext}")
        };
        command.env("PATHEXT", merged);
    }
}

/// 控制台输出解码。
///
/// 先按 UTF-8 严格解码（chcp 生效时的正常路径）；失败再按 Windows **OEM 代码页**
/// （简中 = CP936/GBK）转换。旧实现一律 `from_utf8_lossy`，GBK 中文错误信息会被
/// 整段替换成 U+FFFD —— 用户和 agent 都读不出「'chcp' 不是内部或外部命令」，
/// 于是 agent 把同一个失败命令重试了十几次。
fn decode_console(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    #[cfg(windows)]
    if let Some(s) = decode_oem_codepage(bytes) {
        return s;
    }
    String::from_utf8_lossy(bytes).to_string()
}

/// 按 OEM 代码页把字节串转成 UTF-8（Windows 专属；解码失败返回 `None`）。
#[cfg(windows)]
fn decode_oem_codepage(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Globalization::{
        GetOEMCP, MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS,
    };
    if bytes.is_empty() {
        return Some(String::new());
    }
    let cp = unsafe { GetOEMCP() };
    // 先问所需宽度，再按该宽度解码；两次调用之间不改变源缓冲区。
    let len = unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None) };
    if len <= 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let written =
        unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut buf)) };
    if written <= 0 {
        return None;
    }
    buf.truncate(written as usize);
    Some(String::from_utf16_lossy(&buf))
}

/// 有界读取：超过 `cap` 后继续把管道读空（否则子进程会阻塞在写端），但不再累积。
async fn read_capped<R>(reader: Option<R>, cap: usize) -> std::io::Result<(Vec<u8>, bool)>
where
    R: AsyncRead + Unpin,
{
    let Some(mut reader) = reader else {
        return Ok((Vec::new(), false));
    };
    let mut out: Vec<u8> = Vec::new();
    let mut truncated = false;
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                let space = cap.saturating_sub(out.len());
                if space > 0 {
                    out.extend_from_slice(&buf[..n.min(space)]);
                }
                if n > space {
                    truncated = true;
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok((out, truncated))
}

/// 进程树守卫：所属 future 被 **drop** 时同步终止整棵进程树。
///
/// 为什么需要它：`Command::kill_on_drop(true)` 只保证直接子进程死掉。
/// 用户点「停止」→ `chat.abort` → `handle.abort()` → 执行 future 被 drop，
/// 此时 `cmd /C node app.js` 里的 `node` 孙进程会继续跑、继续占端口、继续写文件。
/// 界面显示「已取消」而进程仍在跑，正是本守卫要消掉的伪取消。
///
/// 同步（不 `await`）是硬要求：drop 可能发生在 abort 路径上，那里没有等待点。
/// `taskkill` 一次约 10–40ms，可接受；阻塞调用被 `spawn_blocking` 之外的路径包住时
/// 也不会 panic（`std::process::Command` 不依赖 tokio 运行时）。
pub(crate) struct ProcessTreeGuard<'a> {
    pid: Option<u32>,
    armed: bool,
    job: Option<&'a crate::sandbox::job::ExecJob>,
}

impl<'a> ProcessTreeGuard<'a> {
    pub(crate) fn new(pid: Option<u32>) -> Self {
        Self {
            pid,
            armed: true,
            job: None,
        }
    }

    /// 接上本次执行已绑定的作业对象：取消时优先 `TerminateJobObject`。
    pub(crate) fn with_job(mut self, job: Option<&'a crate::sandbox::job::ExecJob>) -> Self {
        self.job = job;
        self
    }

    /// 正常结束 / 已显式杀过树后解除武装，避免重复 `taskkill` 打日志噪声。
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for ProcessTreeGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Some(pid) = self.pid else { return };
        // 作业对象优先：`TerminateJobObject` 对作业内全部进程原子生效，不依赖
        // `taskkill /T` 的进程树快照。满载时取消恰逢父进程执行 `start` 创建孙进程，
        // 快照会漏掉刚出生的孙进程 —— 它随即被重新挂载、继续写文件（伪取消）。
        // 只有没绑进作业（assign 失败）才退回 taskkill。
        let killed = match self.job {
            Some(job) if job.is_bound() => job.terminate() || kill_tree_sync(pid),
            _ => kill_tree_sync(pid),
        };
        if killed {
            tracing::warn!(pid, "执行被取消，已终止整棵进程树");
        } else {
            tracing::warn!(pid, "执行被取消，进程树终止未确认（可能已自行退出）");
        }
    }
}

/// 同步终止进程树；返回是否确认成功。
///
/// Windows 用 `taskkill /F /T`（`/T` 才是「整棵树」）；Unix 用进程组信号，
/// 进程组由 `build_shell_command` 的 `process_group(0)` 建立。
fn kill_tree_sync(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use crate::proc::SilentCommand;
        let mut c = std::process::Command::new("taskkill");
        c.silent()
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(unix)]
    {
        // 进程组组长（`process_group(0)`）→ 组内全部进程。
        unsafe { libc::kill(-(pid as i32), libc::SIGKILL) == 0 }
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = pid;
        false
    }
}

/// 终止进程树（异步入口，供超时路径使用）。
///
/// 与 [`ProcessTreeGuard`] 共用同一份 [`kill_tree_sync`]，避免「超时杀树」与
/// 「取消杀树」出现两套实现而慢慢漂移。
async fn kill_process_tree(pid: Option<u32>) -> bool {
    let Some(pid) = pid else {
        tracing::warn!("进程 ID 缺失，无法核实进程树是否终止");
        return false;
    };
    let killed = tokio::task::spawn_blocking(move || kill_tree_sync(pid))
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "taskkill 等待任务失败");
            false
        });
    if !killed {
        tracing::warn!(pid, "taskkill 未能确认终止进程树");
    }
    killed
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 受限执行的等待上限（秒）。
const EXEC_TIMEOUT_SECS: u64 = 3;
/// 子进程退出后，等待 stdout/stderr 管道排空的上限（孙进程继承写端时可能不 EOF）。
const PIPE_DRAIN_TIMEOUT_SECS: u64 = 5;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn ws() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("marguerite_exec_{}", uuid::Uuid::new_v4()))
    }

    struct FailingReader;

    impl tokio::io::AsyncRead for FailingReader {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(std::io::Error::other("fixture read failure")))
        }
    }

    #[tokio::test]
    async fn read_capped_propagates_read_failures() {
        let err = read_capped(Some(FailingReader), 1024)
            .await
            .expect_err("读取失败不得被压成空输出");
        assert!(err.to_string().contains("fixture read failure"));
    }

    /// 造一个「孙进程延迟写文件」的命令：直接子进程保活约 8s，孙进程约 3.5s 后落盘。
    ///
    /// 判据选副作用文件而不是进程表：孙进程若还活着，文件必然出现；文件不出现
    /// 只能是它真的死了 —— 进程表还可能是 PID 复用造成的假阳性。
    ///
    /// 两个细节都是踩过的：① 直接子进程必须**活到被取消那一刻**，否则
    /// `taskkill /T` 连父 PID 都查不到，红的是夹具而不是产品；② 孙进程用 `cmd`
    /// 而不是 PowerShell —— 机器满载时 PowerShell 启动要 2s+，会把「1.2s 后才写」
    /// 拖到断言之后，那时坏实现也能蒙过用例。
    fn late_writer_command(dir: &Path, marker: &Path) -> String {
        let marker_name = marker
            .file_name()
            .expect("marker 必须有文件名")
            .to_string_lossy()
            .to_string();
        #[cfg(windows)]
        {
            // 延时必须点名 `%SystemRoot%\System32\ping.exe`：本机 PATH 上
            // `C:\Python314\Scripts\ping.py`（impacket 版）会遮住系统 ping，
            // 裸写 `ping` 会直接抛 Python traceback、退出码 1，夹具就废了。
            let ping = r#""%SystemRoot%\System32\ping.exe""#;
            let writer = dir.join("writer.cmd");
            std::fs::write(
                &writer,
                format!("@echo off\r\n{ping} -n 4 127.0.0.1 >NUL\r\necho alive>{marker_name}\r\n"),
            )
            .expect("写孙进程脚本");
            let main = dir.join("late_writer.cmd");
            std::fs::write(
                &main,
                format!("@echo off\r\nstart \"\" /B writer.cmd\r\n{ping} -n 10 127.0.0.1 >NUL\r\n"),
            )
            .expect("写父进程脚本");
            // 用**相对名**、且不加引号：`exec_direct` 走 `cmd /C`，Rust 会把内层双引号
            // 转义成 `\"`，而 cmd 不认这种转义（见 `build_shell_command` 的事故注释）。
            // 夹具里带上绝对路径的引号，命令会静默失败、退出码非 0，用例就会退化成
            // 「什么也没跑」的空断言。
            "call late_writer.cmd".to_string()
        }
        #[cfg(unix)]
        {
            let writer = dir.join("writer.sh");
            std::fs::write(
                &writer,
                format!("#!/bin/sh\nsleep 3\ntouch '{marker_name}'\n"),
            )
            .expect("写孙进程脚本");
            let main = dir.join("late_writer.sh");
            std::fs::write(&main, "#!/bin/sh\nsh writer.sh &\nsleep 10\n").expect("写父进程脚本");
            "sh late_writer.sh".to_string()
        }
    }

    /// 取消必须真正停下：abort 掉执行 future 后，命令派生的孙进程不得继续运行。
    ///
    /// 这条用例盯的是真实缺陷：`kill_on_drop` 只杀直接子进程，`chat.abort` /
    /// `handle.abort()` drop 掉执行 future 后，`node` / `npm run dev` 这类孙进程
    /// 仍在跑 —— 界面显示已取消，端口和 CPU 都还被占着。
    #[tokio::test]
    async fn aborting_exec_kills_the_whole_process_tree() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("late.txt");
        let cmd = late_writer_command(&dir, &marker);

        // 对照组先跑：不取消，命令必须真的执行、孙进程必须写出 marker。
        // 顺序很重要 —— 夹具坏掉时（例如命令静默失败）必须在实验组之前就红，
        // 否则「取消后 marker 不存在」会退化成空断言。
        let req = ExecRequest::new(&cmd, &dir).with_timeout(Duration::from_secs(30));
        let control = exec_direct(&req).await.expect("对照组命令应正常返回");
        assert_eq!(
            control.exit_code, 0,
            "对照组命令退出码非 0（夹具失效）：stdout={} stderr={}",
            control.stdout, control.stderr
        );
        assert!(
            marker.exists(),
            "对照组没有写出 marker，测试本身失效：stdout={} stderr={}",
            control.stdout,
            control.stderr
        );
        std::fs::remove_file(&marker).expect("清掉对照组的 marker");

        // 实验组：跑起来 300ms 后 abort（等价于用户点「停止」）
        let task = {
            let cwd = dir.clone();
            let cmd = cmd.clone();
            tokio::spawn(async move {
                let req = ExecRequest::new(&cmd, &cwd).with_timeout(Duration::from_secs(60));
                exec_direct(&req).await
            })
        };
        tokio::time::sleep(Duration::from_millis(300)).await;
        task.abort();
        let _ = task.await;
        // 孙进程约 3.5s 后写文件；这里等到 5s，留出满载机器上的调度抖动。
        tokio::time::sleep(Duration::from_millis(5000)).await;
        assert!(
            !marker.exists(),
            "取消后孙进程仍在运行并写出了 {:?}（伪取消）",
            marker
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn runs_benign_command() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let guard = Arc::new(CommandGuard::new());
        let out = sandboxed_exec("echo hello", &dir, DEFAULT_TIMEOUT, &guard)
            .await
            .unwrap();
        assert!(out.stdout.contains("hello"));
        assert_eq!(out.exit_code, 0);
        assert!(!out.truncated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `powershell -File "带 空格 的路径"` 必须 argv 直连，不能经 `cmd /C`。
    ///
    /// 真机事故：经 cmd 时 Rust 的 `\"` 原样到达 PowerShell → `Illegal characters in path`，
    /// 脚本根本没执行（用户看到 13 分钟全是 `[exit -1]`）。
    #[cfg(windows)]
    #[tokio::test]
    async fn powershell_file_invocation_survives_quoting() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("probe script.ps1"); // 故意带空格
                                                   // 额外输出子进程自己的命令行：用它逐字节比对 std 与新 spawner 的 quoting。
        std::fs::write(
            &script,
            "Write-Output 'argv-ok'\r\nWrite-Output ([Environment]::CommandLine)\r\n",
        )
        .unwrap();
        let cmd = format!(
            "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
            script.display()
        );
        // 形态识别：必须走直连分支
        assert!(direct_powershell_call(&cmd).is_some());
        let guard = Arc::new(CommandGuard::new());
        let req = ExecRequest::new(&cmd, &dir);
        let std_out = exec_direct_with_mode(&req, SpawnMode::Std).await.unwrap();
        let win_out = exec_direct_with_mode(&req, SpawnMode::Win32).await.unwrap();
        assert!(
            std_out.stdout.contains("argv-ok"),
            "stdout={:?} stderr={:?}",
            std_out.stdout,
            std_out.stderr
        );
        assert!(
            !std_out.stderr.contains("Illegal characters"),
            "引号仍被 cmd 破坏: {}",
            std_out.stderr
        );
        // 判据加严：命令行字符串必须逐字节相等（子进程自己回报的 CommandLine）。
        assert_eq!(
            std_out.stdout.as_bytes(),
            win_out.stdout.as_bytes(),
            "std 与新 spawner 的命令行/输出必须逐字节一致"
        );
        assert_eq!(std_out.exit_code, win_out.exit_code);
        let _ = guard; // 这条用例只验证 spawn 层，不经护栏
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 复合命令与普通命令仍交给 cmd（不得被直连分支截胡）。
    #[cfg(windows)]
    #[test]
    fn compound_commands_stay_on_cmd() {
        assert!(
            direct_powershell_call("powershell -File \"C:\\x y\\a.ps1\" && echo done").is_none()
        );
        assert!(direct_powershell_call("echo hi").is_none());
        assert!(direct_powershell_call("dir > out.txt").is_none());
        // 引号内的管道属于脚本内容，不是 shell 管道
        assert!(
            direct_powershell_call("powershell -c \"Get-Process | Select -First 2\"").is_some()
        );
        assert_eq!(
            split_windows_argv("powershell -File \"C:\\a b\\x.ps1\""),
            vec!["powershell", "-File", "C:\\a b\\x.ps1"]
        );
    }

    #[tokio::test]
    async fn respects_requested_cwd() {
        let dir = ws();
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let guard = Arc::new(CommandGuard::new());
        let cmd = if cfg!(windows) { "cd" } else { "pwd" };
        let out = exec_with(&ExecRequest::new(cmd, &sub), &guard)
            .await
            .unwrap();
        assert!(
            out.stdout
                .to_lowercase()
                .contains(&sub.to_string_lossy().to_lowercase()),
            "cwd 应生效，实际: {:?}",
            out.stdout
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn truncates_oversized_output_but_keeps_exit_code() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let guard = Arc::new(CommandGuard::new());
        let cmd = if cfg!(windows) {
            "for /L %i in (1,1,2000) do @echo 0123456789012345678901234567890123456789"
        } else {
            "yes 0123456789012345678901234567890123456789 | head -n 2000"
        };
        let out = exec_with(&ExecRequest::new(cmd, &dir).with_max_output(4096), &guard)
            .await
            .unwrap();
        assert!(out.truncated, "超限必须标记 truncated");
        assert!(out.stdout.len() <= 4096, "stdout 不得超过上限");
        assert_eq!(out.exit_code, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn blocks_dangerous_command() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let guard = Arc::new(CommandGuard::new());
        let res = sandboxed_exec("sudo rm -rf /", &dir, DEFAULT_TIMEOUT, &guard).await;
        assert!(res.is_err(), "dangerous command must be blocked pre-spawn");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn times_out_long_running() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let guard = Arc::new(CommandGuard::new());
        // 用真正会阻塞的命令（5s）配合 300ms 超时，验证强制终止
        let block = if cfg!(windows) {
            let system_ping = std::path::PathBuf::from(
                std::env::var("SystemRoot").expect("Windows 测试必须提供 SystemRoot"),
            )
            .join("System32")
            .join("PING.EXE");
            assert!(system_ping.is_file(), "系统 ping.exe 必须存在");
            format!("{} -n 5 127.0.0.1", system_ping.display())
        } else {
            "sleep 5".to_string()
        };
        let res = sandboxed_exec(&block, &dir, Duration::from_millis(300), &guard).await;
        assert!(res.is_err(), "should time out");
        let msg = res.unwrap_err().to_string();
        assert!(msg.contains("timed out"), "错误应说明超时: {msg}");
        // 判据加严：只说超时不够，必须确认整棵进程树已被终止（否则 `node` 还在后台占端口）。
        assert!(
            msg.contains("process tree terminated"),
            "超时错误必须带进程树终止确认: {msg}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_ids_parse_strictly() {
        assert_eq!(ExecShell::from_id("pwsh"), Some(ExecShell::Pwsh));
        assert_eq!(
            ExecShell::from_id("PowerShell"),
            Some(ExecShell::PowerShell)
        );
        assert_eq!(ExecShell::from_id(""), Some(ExecShell::Default));
        assert_eq!(ExecShell::from_id("klingon"), None);
    }

    /// 开关对照：关闭（scope=None）与旧 `exec_with` 输出一致；打开后环境白名单
    /// 与越界路径拒绝才生效。这就是「关闭时行为与现状一致」的可核对证据。
    #[cfg(windows)]
    #[tokio::test]
    async fn provider_switch_off_is_identical_and_on_tightens() {
        // 本用例会把**整个进程环境块**跑两遍再逐变量比对；而其它测试会临时 set_var
        // 隔离目录（如 MARGUERITE_SCHEDULE_DB）。不持全局串行闸时，两次 spawn 之间
        // 被别的用例改一个变量就判红（实测：一次全量跑里 left 多出
        // MARGUERITE_SCHEDULE_DB，单跑永远绿）—— 那是测试串扰，不是 spawner 差异。
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = ws();
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let outside_name = format!("outside-{}.txt", uuid::Uuid::new_v4());
        let outside_path = dir.parent().unwrap().join(&outside_name);
        std::fs::write(&outside_path, "outside-content").unwrap();
        let guard = Arc::new(CommandGuard::new());

        // ① 关闭态：`exec_with_scoped(None)` 与旧入口输出逐字段一致。
        let legacy = sandboxed_exec("echo hello", &sub, DEFAULT_TIMEOUT, &guard)
            .await
            .unwrap();
        let off = exec_with_scoped(&ExecRequest::new("echo hello", &sub), &guard, None)
            .await
            .unwrap();
        assert_eq!(legacy.stdout, off.stdout);
        assert_eq!(legacy.exit_code, off.exit_code);
        assert_eq!(legacy.truncated, off.truncated);
        println!(
            "OFF_PATH_EQUAL stdout_eq={} exit_eq={} truncated_eq={}",
            legacy.stdout == off.stdout,
            legacy.exit_code == off.exit_code,
            legacy.truncated == off.truncated
        );

        // ①-b 环境块比对：同一请求走 std 与新 spawner，变量集合必须一致。
        // 只按行排序后比较：Windows 环境块的行序不属于契约（std 自己用哈希表拼块），
        // 变量集合与取值才是。
        let std_env = exec_direct_with_mode(&ExecRequest::new("set", &sub), SpawnMode::Std)
            .await
            .unwrap();
        let win_env = exec_direct_with_mode(&ExecRequest::new("set", &sub), SpawnMode::Win32)
            .await
            .unwrap();
        let mut std_lines: Vec<&str> = std_env.stdout.lines().collect();
        let mut win_lines: Vec<&str> = win_env.stdout.lines().collect();
        std_lines.sort();
        win_lines.sort();
        if std_lines != win_lines {
            // **绝不把环境块打进断言消息**：里面含 API key / 访问令牌 / JWT，一旦失败
            // 就会随测试日志落盘（本机实测已在失败输出里看到 sk-… 与 Bearer 令牌）。
            // 只报「取值不一致的变量名」，让失败可诊断但不泄密。
            let pick = |lines: &[&str], name: &str| -> Option<String> {
                lines
                    .iter()
                    .find(|line| line.split('=').next() == Some(name))
                    .map(|line| (*line).to_string())
            };
            let mut names: Vec<String> = std_lines
                .iter()
                .chain(win_lines.iter())
                .map(|line| line.split('=').next().unwrap_or_default().to_string())
                .collect();
            names.sort();
            names.dedup();
            let differing: Vec<&str> = names
                .iter()
                .filter(|name| pick(&std_lines, name) != pick(&win_lines, name))
                .map(String::as_str)
                .collect();
            panic!(
                "环境块变量集合必须一致（std vs 新 spawner）：不一致的变量名 = {differing:?}\
                 （只列变量名；取值可能是密钥，不写进日志）"
            );
        }

        // ② 打开态：环境白名单让未列名的 USERNAME 消失（旧路径可见）。
        let scope = crate::sandbox::provider::local_scope(
            &dir,
            Vec::new(),
            crate::sandbox::default_env_allowlist(),
            guard.clone(),
        )
        .await
        .unwrap();
        let old_env = sandboxed_exec("set", &sub, DEFAULT_TIMEOUT, &guard)
            .await
            .unwrap();
        let new_env = exec_with_scoped(&ExecRequest::new("set", &sub), &guard, Some(&scope))
            .await
            .unwrap();
        assert!(
            old_env.stdout.to_ascii_lowercase().contains("username="),
            "旧路径应继承 USERNAME"
        );
        assert!(
            !new_env.stdout.to_ascii_lowercase().contains("username="),
            "provider 打开后 USERNAME 不得再传给子进程"
        );

        // ③ 打开态：`..` 越界路径在 spawn 前被拒绝（sub\..\.. = ws 的父目录）。
        let err = exec_with_scoped(
            &ExecRequest::new(&format!("type ..\\..\\{outside_name}"), &sub),
            &guard,
            Some(&scope),
        )
        .await
        .expect_err("provider 打开后必须拒绝 .. 越界路径");
        assert!(err.to_string().contains("越界"), "{err}");

        let _ = std::fs::remove_file(&outside_path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn powershell_shell_executes_cmdlet() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let guard = Arc::new(CommandGuard::new());
        let out = exec_with(
            &ExecRequest::new("Write-Output marguerite-powershell", &dir)
                .with_shell(ExecShell::PowerShell),
            &guard,
        )
        .await
        .unwrap();
        assert!(
            out.stdout.contains("marguerite-powershell"),
            "实际: {:?}",
            out.stdout
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ───────────────────────────────────────────────────────────────────────
    // Step 0：行为快照（不参与常规 `cargo test`，需显式 --ignored 运行）
    //
    // 目的：在**改 spawn 之前**冻结现有 `exec_direct` 的可观察行为，作为 Step 1
    // 新 spawner 的等价基准。抓的字段：stdout / stderr / exitCode / truncated /
    // durationMs / 超时后进程树是否真的死掉（副作用文件）。
    //
    // 运行方式（输出路径必须是绝对路径）：
    //   $env:MARGUERITE_EXEC_BASELINE_OUT = "d:\...\baseline-std.json"
    //   cargo test -p marguerite-core --lib security::exec::tests::baseline_snapshot \
    //     -- --ignored --nocapture
    //
    // 稳定性：文件里额外落一个 `canonicalDigest`（剔除 durationMs / capturedAt /
    // 本机路径后的摘要）。连跑两遍摘要相同 = 快照可复现；否则先修测试环境，
    // 不把噪声带进 Step 1 的等价判定。
    // ───────────────────────────────────────────────────────────────────────

    struct BaselineCase {
        id: &'static str,
        cmd: String,
        shell: ExecShell,
        cwd: std::path::PathBuf,
        timeout: Duration,
        max_output: usize,
        env_allowlist: Option<Vec<String>>,
        /// 超时用例：kill 后等待一段时间，检查这个副作用文件是否出现。
        marker: Option<std::path::PathBuf>,
        wait_after_ms: u64,
    }

    impl BaselineCase {
        fn request(&self) -> ExecRequest<'_> {
            let mut req = ExecRequest::new(&self.cmd, &self.cwd)
                .with_timeout(self.timeout)
                .with_shell(self.shell)
                .with_max_output(self.max_output);
            if let Some(names) = &self.env_allowlist {
                req = req.with_env_allowlist(names.clone());
            }
            req
        }
    }

    /// 快照 / 金丝雀共用的一组用例。
    ///
    /// 选择的理由：每一条都是曾经在真机上出过事或最容易在重写 spawn 时被破坏的
    /// 形态——空格、引号、中文、超长输出、找不到程序、超时杀树、环境白名单、
    /// PowerShell 直连、stdin 为 NUL。
    fn baseline_cases(dir: &Path) -> Vec<BaselineCase> {
        let chinese_dir = dir.join("中文 目录");
        std::fs::create_dir_all(&chinese_dir).expect("创建中文路径工作目录");
        let script = dir.join("probe script.ps1");
        std::fs::write(&script, "Write-Output 'argv-ok'\r\n").expect("写带空格的 ps1");
        let marker = dir.join("late-baseline.txt");
        // 不用裸 `ping`：本机 PATH 上可能被 `ping.py` 遮住（见 late_writer 注释）。
        let system_ping = r"%SystemRoot%\System32\ping.exe".to_string();
        // 监听端口只绑不接受：`Connect` 成功与否只取决于有没有网络拦截。
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑回环端口");
        let port = listener.local_addr().expect("取本地端口").port();
        // listener 活到用例结束；这里不 accept（backlog 足够 Connect 成功）。
        std::mem::forget(listener);

        vec![
            BaselineCase {
                id: "echo-simple",
                cmd: "echo marguerite-baseline".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "echo-multi-space",
                cmd: "echo alpha   beta    gamma".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "echo-quoted",
                cmd: "echo \"quoted value\" & echo second-token".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "echo-chinese-arg",
                cmd: "echo 中文参数-基线".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "chinese-cwd",
                cmd: "cd".into(),
                shell: ExecShell::Default,
                cwd: chinese_dir,
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "long-output-truncated",
                cmd: "for /L %i in (1,1,2000) do @echo 0123456789012345678901234567890123456789"
                    .into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: 4096,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "missing-program",
                cmd: "marguerite-definitely-missing-prog-xyz".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "nonzero-exit",
                cmd: "exit /b 7".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "timeout-kills-tree",
                cmd: format!("{system_ping} -n 6 127.0.0.1 >NUL & echo alive>late-baseline.txt"),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_millis(500),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: Some(marker),
                wait_after_ms: 6000,
            },
            BaselineCase {
                id: "env-allowlist-set",
                cmd: "set".into(),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: Some(vec![
                    "SystemRoot".to_string(),
                    "SYSTEMDRIVE".to_string(),
                    "ComSpec".to_string(),
                    "PATH".to_string(),
                    "PATHEXT".to_string(),
                ]),
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "powershell-shell",
                cmd: "Write-Output ps-baseline".into(),
                shell: ExecShell::PowerShell,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "powershell-file-quoting",
                cmd: format!(
                    "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
                    script.display()
                ),
                shell: ExecShell::Default,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
            BaselineCase {
                id: "loopback-network",
                cmd: format!(
                    "$c=New-Object Net.Sockets.TcpClient; $c.Connect('127.0.0.1',{port}); \
                     if($c.Connected){{'NET-OK'}}else{{'NET-FAIL'}}"
                ),
                shell: ExecShell::PowerShell,
                cwd: dir.to_path_buf(),
                timeout: Duration::from_secs(30),
                max_output: DEFAULT_MAX_OUTPUT,
                env_allowlist: None,
                marker: None,
                wait_after_ms: 0,
            },
        ]
    }

    /// 剔除不稳定字段（耗时 / 时间戳）后的规范化 JSON + sha256。
    ///
    /// 临时目录每次运行都不同，已经在 [`capture_baseline`] 里统一替换成 `<WS>`，
    /// 因此这里只需去掉耗时与时间戳，摘要即可复现。
    fn canonical_digest(value: &serde_json::Value) -> String {
        use sha2::{Digest, Sha256};
        let mut clone = value.clone();
        if let Some(cases) = clone.get_mut("cases").and_then(|v| v.as_array_mut()) {
            for case in cases {
                if let Some(obj) = case.as_object_mut() {
                    obj.remove("durationMs");
                    obj.remove("waitAfterMs");
                }
            }
        }
        if let Some(obj) = clone.as_object_mut() {
            obj.remove("capturedAt");
            obj.remove("host");
            obj.remove("canonicalDigest");
        }
        let text = serde_json::to_string(&clone).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(text.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// 把本次运行专属的临时目录 / 随机回环端口替换成占位符，让快照可跨运行 diff。
    fn scrub(text: &str, dir: &Path) -> String {
        let raw = dir.to_string_lossy();
        let text = text.replace(raw.as_ref(), "<WS>");
        regex::Regex::new(r"127\.0\.0\.1',\d+\)")
            .expect("回环端口正则")
            .replace_all(&text, "127.0.0.1',<PORT>)")
            .to_string()
    }

    async fn capture_baseline(dir: &Path) -> serde_json::Value {
        let mut cases = Vec::new();
        for case in baseline_cases(dir) {
            let started = Instant::now();
            let result = exec_direct(&case.request()).await;
            let duration_ms = started.elapsed().as_millis() as u64;
            let mut record = serde_json::json!({
                "id": case.id,
                "cmd": scrub(&case.cmd, dir),
                "shell": case.shell.id(),
                "cwdIsChinese": case.cwd.to_string_lossy().contains("中文"),
                "timeoutMs": case.timeout.as_millis() as u64,
                "maxOutput": case.max_output,
                "envAllowlist": case.env_allowlist,
                "durationMs": duration_ms,
            });
            if let Some(marker) = &case.marker {
                tokio::time::sleep(Duration::from_millis(case.wait_after_ms)).await;
                record["waitAfterMs"] = serde_json::json!(case.wait_after_ms);
                record["markerExistsAfterWait"] = serde_json::json!(marker.exists());
            }
            match result {
                Ok(out) => {
                    record["ok"] = serde_json::json!(true);
                    record["stdout"] = serde_json::json!(scrub(&out.stdout, dir));
                    record["stderr"] = serde_json::json!(scrub(&out.stderr, dir));
                    record["exitCode"] = serde_json::json!(out.exit_code);
                    record["truncated"] = serde_json::json!(out.truncated);
                    record["stdoutLen"] = serde_json::json!(out.stdout.len());
                }
                Err(error) => {
                    record["ok"] = serde_json::json!(false);
                    record["error"] = serde_json::json!(scrub(&error.to_string(), dir));
                }
            }
            cases.push(record);
        }
        serde_json::json!({
            "schema": "marguerite.rust-exec.baseline.v1",
            "spawnMode": "std",
            "capturedAt": chrono::Local::now().to_rfc3339(),
            "host": std::env::consts::OS,
            "cases": cases,
        })
    }

    /// Step 0 快照落盘（`#[ignore]`：只在人工取证时跑）。
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "人工取证：需要 MARGUERITE_EXEC_BASELINE_OUT 绝对路径"]
    async fn baseline_snapshot() {
        let out_path = std::env::var("MARGUERITE_EXEC_BASELINE_OUT")
            .expect("必须设置 MARGUERITE_EXEC_BASELINE_OUT（绝对路径），不允许写到临时目录里丢失");
        let out_path = std::path::PathBuf::from(out_path);
        assert!(
            out_path.is_absolute(),
            "MARGUERITE_EXEC_BASELINE_OUT 必须是绝对路径"
        );
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let mut value = capture_baseline(&dir).await;
        let digest = canonical_digest(&value);
        value["canonicalDigest"] = serde_json::json!(digest);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).expect("创建快照目录");
        }
        std::fs::write(&out_path, serde_json::to_string_pretty(&value).unwrap())
            .expect("写快照文件");
        println!(
            "BASELINE_WRITTEN path={} digest={} cases={}",
            out_path.display(),
            digest,
            value["cases"].as_array().map(|a| a.len()).unwrap_or(0)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ───────────────────────────────────────────────────────────────────────
    // Step 1 金丝雀：同一组请求分别走 std 与新 spawner，逐字段 / 逐字节比对。
    // ───────────────────────────────────────────────────────────────────────

    /// 开关默认必须是 std：没显式设成 win32 时不许悄悄切新路径。
    #[test]
    fn spawn_mode_is_std_without_env() {
        if std::env::var_os("MARGUERITE_RUST_EXEC_SPAWN").is_some() {
            return; // 外部显式设置时这条用例无意义
        }
        assert_eq!(SpawnMode::from_env(), SpawnMode::Std);
    }

    /// 从子进程的两根管道并行收集原始字节（不做任何解码）。
    #[cfg(windows)]
    async fn drain_raw<O, E>(mut stdout: O, mut stderr: E) -> (Vec<u8>, Vec<u8>)
    where
        O: tokio::io::AsyncRead + Unpin,
        E: tokio::io::AsyncRead + Unpin,
    {
        use tokio::io::AsyncReadExt;
        let mut out = Vec::new();
        let mut err = Vec::new();
        let _ = tokio::join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err));
        (out, err)
    }

    /// 用指定 spawn 方式启动一条**原始 argv**（不经 shell），返回原始输出与退出码。
    #[cfg(windows)]
    async fn run_argv_raw(mode: SpawnMode, args: &[String], cwd: &Path) -> (Vec<u8>, Vec<u8>, i32) {
        let mut command = Command::new("powershell");
        command
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command.creation_flags(0x08000000);
        match mode {
            SpawnMode::Std => {
                let mut child = command.spawn().expect("std spawn");
                let (out, err) = drain_raw(
                    child.stdout.take().expect("stdout"),
                    child.stderr.take().expect("stderr"),
                )
                .await;
                let code = child.wait().await.expect("wait").code().unwrap_or(-1);
                (out, err, code)
            }
            SpawnMode::Win32 => {
                let mut child =
                    crate::security::win_spawn::spawn(&command, false, None).expect("win spawn");
                let (out, err) = drain_raw(
                    child.take_stdout().expect("stdout"),
                    child.take_stderr().expect("stderr"),
                )
                .await;
                let code = child.wait().await.expect("wait");
                (out, err, code)
            }
            SpawnMode::Win32Restricted => {
                let mut child = crate::security::win_spawn::spawn_restricted(&command, false, None)
                    .expect("restricted spawn");
                let (out, err) = drain_raw(
                    child.take_stdout().expect("stdout"),
                    child.take_stderr().expect("stderr"),
                )
                .await;
                let code = child.wait().await.expect("wait");
                (out, err, code)
            }
        }
    }

    /// 金丝雀矩阵：Step 0 的每一个用例都必须在新 spawner 上得到同一结果。
    ///
    /// 比对口径：
    /// - stdout / stderr **逐字节**相等（`env-allowlist-set` 例外，见下）；
    /// - 退出码、截断标志相等；
    /// - 超时用例的错误文本相等，且副作用文件都不出现（进程树真被杀）；
    /// - `env-allowlist-set` 的行序由 Windows 环境块决定，不属于契约，按行排序后比对集合。
    #[cfg(windows)]
    #[tokio::test]
    async fn new_spawner_matches_std_on_baseline_matrix() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        // 新 spawner（无令牌）与受限令牌两种模式都必须与 std 等价。
        for mode in [SpawnMode::Win32, SpawnMode::Win32Restricted] {
            for case in baseline_cases(&dir) {
                let req = case.request();
                let std_result = exec_direct_with_mode(&req, SpawnMode::Std).await;
                let std_marker = if let Some(marker) = &case.marker {
                    tokio::time::sleep(Duration::from_millis(case.wait_after_ms)).await;
                    let exists = marker.exists();
                    let _ = std::fs::remove_file(marker);
                    Some(exists)
                } else {
                    None
                };

                let win_result = exec_direct_with_mode(&req, mode).await;
                let win_marker = if let Some(marker) = &case.marker {
                    tokio::time::sleep(Duration::from_millis(case.wait_after_ms)).await;
                    let exists = marker.exists();
                    let _ = std::fs::remove_file(marker);
                    Some(exists)
                } else {
                    None
                };

                assert_eq!(
                    std_marker, win_marker,
                    "{}: 进程树终止结果必须一致",
                    case.id
                );
                match (std_result, win_result) {
                    (Ok(std_out), Ok(win_out)) => {
                        assert_eq!(
                            std_out.exit_code, win_out.exit_code,
                            "{}: 退出码必须一致",
                            case.id
                        );
                        assert_eq!(
                            std_out.truncated, win_out.truncated,
                            "{}: 截断标志必须一致",
                            case.id
                        );
                        if case.id == "env-allowlist-set" {
                            let mut a: Vec<&str> = std_out.stdout.lines().collect();
                            let mut b: Vec<&str> = win_out.stdout.lines().collect();
                            a.sort();
                            b.sort();
                            if a != b {
                                // 同 provider_switch：只报变量名，取值可能是密钥。
                                let names = |lines: &[&str]| {
                                    lines
                                        .iter()
                                        .map(|line| {
                                            line.split('=').next().unwrap_or_default().to_string()
                                        })
                                        .collect::<Vec<_>>()
                                };
                                panic!(
                                "{}: 环境变量集合必须一致（std={:?} win={:?}；只列变量名，不打印取值）",
                                case.id,
                                names(&a),
                                names(&b)
                            );
                            }
                            assert!(
                                !win_out.stdout.to_ascii_lowercase().contains("username="),
                                "{}: 未列名的 USERNAME 不得传给子进程",
                                case.id
                            );
                        } else {
                            assert_eq!(
                                std_out.stdout.as_bytes(),
                                win_out.stdout.as_bytes(),
                                "{}: stdout 必须逐字节一致",
                                case.id
                            );
                            assert_eq!(
                                std_out.stderr.as_bytes(),
                                win_out.stderr.as_bytes(),
                                "{}: stderr 必须逐字节一致",
                                case.id
                            );
                        }
                    }
                    (Err(std_err), Err(win_err)) => {
                        assert_eq!(
                            std_err.to_string(),
                            win_err.to_string(),
                            "{}: 错误文本必须一致（含超时与进程树终止确认）",
                            case.id
                        );
                    }
                    (std_out, win_out) => panic!(
                        "{} ({mode:?}): 结果类型不一致 std_ok={} win_ok={}",
                        case.id,
                        std_out.is_ok(),
                        win_out.is_ok()
                    ),
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 命令行字符串逐字节相等：让子进程回报自己的 `GetCommandLineW`。
    ///
    /// 这条用例盯的是 quoting：空格、引号、中文、空参数、结尾反斜杠、超长参数——
    /// 任何一条规则写错，std 与新 spawner 交给 `CreateProcessW` 的字符串就会分叉。
    #[cfg(windows)]
    #[tokio::test]
    async fn command_line_bytes_match_std() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        // 让子进程打印自己的 `GetCommandLineW`。用 `-File` 而不是 `-Command`：
        // `-Command` 会把后续参数并入脚本解析（夹具会直接语法错误），`-File` 的
        // 剩余参数是脚本参数，脚本忽略它们、只回报命令行。
        let script = dir.join("cmdline.ps1");
        std::fs::write(&script, "[Environment]::CommandLine\r\n").unwrap();
        let base = vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-File".to_string(),
            script.to_string_lossy().to_string(),
        ];
        let long_arg = "x".repeat(4000);
        let extras = [
            "spaced value",
            "quote\"inside",
            "中文 参数",
            "",
            r"C:\dir with space\",
            long_arg.as_str(),
        ];
        for extra in extras {
            let mut args = base.clone();
            args.push(extra.to_string());
            let (std_out, std_err, std_code) = run_argv_raw(SpawnMode::Std, &args, &dir).await;
            for mode in [SpawnMode::Win32, SpawnMode::Win32Restricted] {
                let (win_out, win_err, win_code) = run_argv_raw(mode, &args, &dir).await;
                assert!(
                    !std_out.is_empty(),
                    "夹具失效：CommandLine 输出为空 args={args:?} stderr={:?}",
                    String::from_utf8_lossy(&std_err)
                );
                assert_eq!(
                    std_out,
                    win_out,
                    "命令行必须逐字节相等 args={args:?}\nstd={:?}\nwin={:?}",
                    String::from_utf8_lossy(&std_out),
                    String::from_utf8_lossy(&win_out)
                );
                assert_eq!(std_code, win_code, "退出码必须一致 args={args:?}");
                assert_eq!(std_err, win_err, "stderr 必须逐字节一致 args={args:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Step 2 实测矩阵：开关关（无令牌）/ 开关开（受限令牌）各跑一遍。
    ///
    /// 只测三件被要求的事：进程能不能起、能不能写文件、能不能改注册表；
    /// 外加两条「令牌没有改变」的负向证据（文件读、特权）。
    #[cfg(windows)]
    #[tokio::test]
    async fn restricted_token_probe_matrix() {
        let dir = ws();
        std::fs::create_dir_all(&dir).unwrap();
        let system_root = std::env::var("SystemRoot").expect("SystemRoot");
        // 探针文件名必须**每次唯一**：`C:\Windows` 的 ACL 含 `CREATOR OWNER:(OI)(CI)(IO)(F)`，
        // 管理员先创建的文件会给 Administrator SID 继承一条 (F)。若受限探针复用同一路径，
        // 写入走的是「已存在文件 + 创建者 ACE」而不是「新建文件」——实测 WROTE，
        // 看起来像令牌失效，实际是量具把权限结论测成了文件所有权结论。
        let probe_id = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        // 管理员基线（off）与受限（on）必须打在**不同对象**上。
        // `C:\Windows` / `HKLM\Software` 的 ACL 含 `CREATOR OWNER:(OI)(CI)(IO)(F)`：
        // 管理员先建的文件/键会给「创建者用户 SID」继承一条 (F)，而该用户 SID 正在
        // 限制 SID 列表里 → 受限子进程写「已存在对象」会经创建者 ACE 放行（实测 WROTE），
        // 量具遂把「新建对象的权限」测成了「既有对象的所有权」。此前 off/on 共用同一
        // 命令串、off 先跑，等于管理员替受限探针把目标先建好，正是这一陷阱。
        // 修法：off 打基线对象，on 打一个 off 从未碰过的新对象，才测得出「新建被拒」。
        let windows_probe_off = format!(
            r"echo x>%SystemRoot%\marguerite-token-probe-off-{probe_id}.txt && echo WROTE || echo DENIED"
        );
        let windows_probe_on = format!(
            r"echo x>%SystemRoot%\marguerite-token-probe-on-{probe_id}.txt && echo WROTE || echo DENIED"
        );
        let hklm_probe_off =
            r"%SystemRoot%\System32\reg.exe add HKLM\Software\MargueriteTokenProbeOff /v P /d 1 /f >nul && echo WROTE || echo DENIED".to_string();
        let hklm_probe_on =
            r"%SystemRoot%\System32\reg.exe add HKLM\Software\MargueriteTokenProbeOn /v P /d 1 /f >nul && echo WROTE || echo DENIED".to_string();
        let privileges_probe = r"%SystemRoot%\System32\whoami.exe /priv".to_string();
        let read_windows_probe = r"type %SystemRoot%\System32\drivers\etc\hosts".to_string();
        // 探针命令里**不允许出现双引号**：命令最终以 `cmd /C "<整串>"` 交付，
        // std 会把内部引号转义成 `\"`，而 cmd 不认这种转义（会把 `\"` 当字面量），
        // 得到的“DENIED”是引号被破坏，不是权限结论。`%SystemRoot%` 展开后无空格，
        // 不需要引号。stderr 只屏蔽 reg 的成功输出，失败信息保留用于取证。
        // whoami / reg 必须全路径：本机 PATH 里 Git 的 GNU whoami 排在 System32 之前，
        // 裸 `whoami /priv` 会落到 GNU whoami（报 extra operand '/priv'），量的不是令牌特权。
        // 每项 = (id, off 命令, on 命令)；off/on 同命令者表示该对象不受保护、两侧都放行。
        let probes: Vec<(&str, String, String)> = vec![
            (
                "start",
                "echo TOKEN-START".to_string(),
                "echo TOKEN-START".to_string(),
            ),
            (
                "write-temp",
                "echo x>probe-token.txt && echo WROTE || echo DENIED".to_string(),
                "echo x>probe-token.txt && echo WROTE || echo DENIED".to_string(),
            ),
            // 基线：管理员能写 Windows 目录（off 建 -off- 文件，断言 off 侧 WROTE）。
            (
                "write-windows",
                windows_probe_off.clone(),
                windows_probe_off.clone(),
            ),
            // 受限：on 打一个 off 从未创建过的 -on- 新文件 → 预期 DENIED。
            (
                "write-windows-restricted",
                windows_probe_off.clone(),
                windows_probe_on.clone(),
            ),
            (
                "reg-hkcu",
                r"%SystemRoot%\System32\reg.exe add HKCU\Software\MargueriteTokenProbe /v P /d 1 /f >nul && echo WROTE || echo DENIED".to_string(),
                r"%SystemRoot%\System32\reg.exe add HKCU\Software\MargueriteTokenProbe /v P /d 1 /f >nul && echo WROTE || echo DENIED".to_string(),
            ),
            // 基线 off 建 ...Off 键（断言 off 侧 WROTE）；受限 on 建全新 ...On 键 → DENIED。
            ("reg-hklm", hklm_probe_off.clone(), hklm_probe_on.clone()),
            (
                "privileges",
                privileges_probe.clone(),
                privileges_probe.clone(),
            ),
            (
                "read-windows",
                read_windows_probe.clone(),
                read_windows_probe.clone(),
            ),
        ];

        let mut readings = std::collections::HashMap::new();
        let describe = |result: &Result<ExecOutput, anyhow::Error>| match result {
            Ok(out) => format!(
                "code={} out={:?} err={:?}",
                out.exit_code,
                out.stdout.trim(),
                out.stderr.trim()
            ),
            Err(error) => format!("<err: {error}>"),
        };
        for (id, off_cmd, on_cmd) in &probes {
            let off = exec_direct_with_mode(
                &ExecRequest::new(off_cmd, &dir).with_timeout(Duration::from_secs(30)),
                SpawnMode::Std,
            )
            .await;
            let on = exec_direct_with_mode(
                &ExecRequest::new(on_cmd, &dir).with_timeout(Duration::from_secs(30)),
                SpawnMode::Win32Restricted,
            )
            .await;
            println!(
                "TOKEN_PROBE id={id} off={} on={}",
                describe(&off),
                describe(&on)
            );
            let text = |result: &Result<ExecOutput, anyhow::Error>| match result {
                Ok(out) => out.stdout.trim().to_string(),
                Err(error) => format!("<spawn-error: {error}>"),
            };
            readings.insert(*id, (text(&off), text(&on)));
        }

        let get = |id: &str| readings.get(id).expect("probe 缺失");
        // 1) 进程能起
        assert!(get("start").0.contains("TOKEN-START"));
        assert!(
            get("start").1.contains("TOKEN-START"),
            "受限令牌下进程起不来"
        );
        // 2) 文件写：用户目录成功；Windows 目录被拒
        assert_eq!(get("write-temp").1, "WROTE", "受限令牌不应阻止用户目录写入");
        assert_eq!(
            get("write-windows").0,
            "WROTE",
            "开关关时管理员本应能写 Windows 目录"
        );
        assert_eq!(
            get("write-windows-restricted").1,
            "DENIED",
            "受限令牌未拦住 Windows 目录新建文件"
        );
        // 3) 注册表：HKCU 成功；HKLM 被拒
        assert_eq!(get("reg-hkcu").1, "WROTE", "受限令牌不应阻止 HKCU 写入");
        assert_eq!(get("reg-hklm").0, "WROTE", "开关关时管理员本应能写 HKLM");
        assert_eq!(get("reg-hklm").1, "DENIED", "受限令牌未拦住 HKLM 写入");
        // 4) 特权被剥离（DISABLE_MAX_PRIVILEGE）
        assert!(
            get("privileges").0.contains("SeDebugPrivilege"),
            "开关关时应能看到特权列表"
        );
        assert!(
            !get("privileges").1.contains("SeDebugPrivilege"),
            "受限令牌下不应再有特权"
        );
        // 5) 文件读仍然开放（令牌不限制读）
        assert!(
            get("read-windows").1.contains("localhost"),
            "受限令牌下读取系统文件应仍然成功: {:?}",
            get("read-windows").1
        );

        // 清理探针产生的系统副作用（含历史版本留下的固定文件名）。
        let _ = std::fs::remove_file(format!(
            r"{system_root}\marguerite-token-probe-off-{probe_id}.txt"
        ));
        let _ = std::fs::remove_file(format!(
            r"{system_root}\marguerite-token-probe-on-{probe_id}.txt"
        ));
        let _ = std::fs::remove_file(format!(r"{system_root}\marguerite-token-probe.txt"));
        let reg_exe = format!(r"{system_root}\System32\reg.exe");
        let _ = std::process::Command::new(&reg_exe)
            .args(["delete", r"HKCU\Software\MargueriteTokenProbe", "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::process::Command::new(&reg_exe)
            .args(["delete", r"HKLM\Software\MargueriteTokenProbe", "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // off/on 分别打在 ...Off / ...On 两个不同键上，两者都要清（On 预期未建成，/f 容错）。
        let _ = std::process::Command::new(&reg_exe)
            .args(["delete", r"HKLM\Software\MargueriteTokenProbeOff", "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::process::Command::new(&reg_exe)
            .args(["delete", r"HKLM\Software\MargueriteTokenProbeOn", "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
