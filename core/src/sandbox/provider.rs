//! 本地进程沙箱后端：把现有护栏收进 `SandboxProvider` 接口。
//!
//! # 做了什么（真实验证过）
//!
//! - **工作目录限制**：cwd canonicalize 后必须落在允许根内；
//! - **环境变量白名单**：`env_clear()` + 只注入白名单变量（密钥/令牌不外泄）；
//! - **超时杀进程树**：复用 `security::exec` 的 `kill_process_tree`（Windows
//!   `taskkill /T /F`，Unix 进程组 `SIGKILL`）；
//! - **输出截断**：复用 `read_capped`，stdout/stderr 各有上限并标记 `truncated`；
//! - **越界路径写入拒绝**：`sandbox::path_guard` 在 spawn 前拒绝 `..`、盘符跳转、
//!   UNC/根相对、符号链接/目录联接跳转。
//!
//! # 没做什么（必须如实说明）
//!
//! 它**没有**内核级隔离（Windows 无 Landlock/Seatbelt），也没有容器/VM 边界。
//! 动态构造的路径（脚本内部拼字符串）无法静态判定，仍可能写出工作区——
//! 这就是能力报告里 `isolated=false` 的含义。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;

use crate::security::exec::{exec_direct, ExecRequest, ExecShell};
use crate::security::CommandGuard;

use super::path_guard;
use super::{

    SandboxCapabilities, SandboxExecRequest, SandboxExecResult, SandboxHandle, SandboxProvider,
    SandboxSpec, SnapshotInfo, SnapshotOptions, BACKEND_LOCAL_PROCESS,
};

/// 本地进程后端。
pub struct LocalProcessProvider {
    guard: Arc<CommandGuard>,
}

impl Default for LocalProcessProvider {
    fn default() -> Self {
        Self::new(Arc::new(CommandGuard::new()))
    }
}

impl LocalProcessProvider {
    pub fn new(guard: Arc<CommandGuard>) -> Self {
        Self { guard }
    }

    /// 执行入口（供 `security::exec::exec_with_scoped` 复用）：
    /// 护栏 → cwd 限制 → 路径守卫 → 受控执行。
    pub async fn exec_checked(
        &self,
        handle: &SandboxHandle,
        req: &SandboxExecRequest,
    ) -> Result<SandboxExecResult> {
        self.guard.check(&req.command)?;

        let cwd = if req.cwd.is_absolute() {
            req.cwd.clone()
        } else {
            handle.workspace.join(&req.cwd)
        };
        let cwd = path_guard::ensure_cwd(&cwd, &handle.roots).map_err(|e| anyhow!(e))?;
        path_guard::check_command(&req.command, &cwd, &handle.roots).map_err(|e| anyhow!(e))?;

        let shell = ExecShell::from_id(&req.shell)
            .ok_or_else(|| anyhow!("未知 shell：仅支持 default/cmd/powershell/pwsh/bash/sh"))?;
        let out_req = ExecRequest::new(&req.command, &cwd)
            .with_timeout(req.timeout)
            .with_shell(shell)
            .with_max_output(req.max_output_bytes)
            .with_env_allowlist(handle.env_allowlist.clone());

        let out = exec_direct(&out_req).await?;
        Ok(SandboxExecResult {
            decision: "allow".to_string(),
            stdout: out.stdout,
            stderr: out.stderr,
            exit_code: out.exit_code,
            truncated: out.truncated,
            duration_ms: out.duration_ms,
        })
    }
}

#[async_trait]
impl SandboxProvider for LocalProcessProvider {
    fn kind(&self) -> &'static str {
        BACKEND_LOCAL_PROCESS
    }

    fn capabilities(&self) -> SandboxCapabilities {
        SandboxCapabilities {
            backend: BACKEND_LOCAL_PROCESS.to_string(),
            supported: true,
            // 诚实：进程级受限执行不是隔离边界。
            isolated: false,
            detected: true,
            execution: true,
            snapshot: true,
            restore: true,
            graphical: false,
            pty: false,
            persistent_home: false,
            takeover: false,
            status: String::new(), // finalize 统一填
            reason: "进程级受限执行：cwd 限定 + 环境变量白名单 + 超时杀进程树 + 输出截断 \
                     + 越界路径写入拒绝。没有内核/容器级隔离（Windows 无 Landlock/Seatbelt），\
                     动态构造路径无法静态证明。"
                .to_string(),
            platform: std::env::consts::OS.to_string(),
        }
        .finalize()
    }

    async fn provision(&self, spec: &SandboxSpec) -> Result<SandboxHandle> {
        let workspace = std::fs::canonicalize(&spec.workspace)
            .with_context(|| format!("工作区不可访问：{}", spec.workspace.display()))?;
        if !workspace.is_dir() {
            return Err(anyhow!("工作区不是目录：{}", workspace.display()));
        }
        let mut roots = vec![workspace.clone()];
        for extra in &spec.extra_roots {
            let canonical = std::fs::canonicalize(extra)
                .with_context(|| format!("额外允许根不可访问：{}", extra.display()))?;
            if !canonical.is_dir() {
                return Err(anyhow!("额外允许根不是目录：{}", canonical.display()));
            }
            if !roots.contains(&canonical) {
                roots.push(canonical);
            }
        }
        Ok(SandboxHandle {
            id: format!("local-{}", uuid::Uuid::new_v4()),
            backend: BACKEND_LOCAL_PROCESS.to_string(),
            workspace,
            roots,
            env_allowlist: spec.env_allowlist.clone(),
        })
    }

    async fn exec(
        &self,
        handle: &SandboxHandle,
        req: &SandboxExecRequest,
    ) -> Result<SandboxExecResult> {
        if handle.backend != BACKEND_LOCAL_PROCESS {
            return Err(anyhow!(
                "后端不匹配：handle={} provider={BACKEND_LOCAL_PROCESS}",
                handle.backend
            ));
        }
        self.exec_checked(handle, req).await
    }

    async fn snapshot(
        &self,
        handle: &SandboxHandle,
        options: &SnapshotOptions,
    ) -> Result<SnapshotInfo> {
        let workspace = handle.workspace.clone();
        let options = options.clone();
        tokio::task::spawn_blocking(move || {
            super::snapshot::create_snapshot(&workspace, &options, BACKEND_LOCAL_PROCESS)
        })
        .await
        .context("快照任务失败")?
    }

    async fn restore(&self, handle: &SandboxHandle, source: &Path) -> Result<super::RestoreReport> {
        let workspace = handle.workspace.clone();
        let source = source.to_path_buf();
        tokio::task::spawn_blocking(move || super::snapshot::restore_snapshot(&workspace, &source))
            .await
            .context("恢复任务失败")?
    }

    async fn destroy(&self, _handle: &SandboxHandle) -> Result<()> {
        // 本地后端没有守护进程/容器资源需要销毁；**不删除**用户快照。
        Ok(())
    }
}

/// 后端选择（由现有执行入口 `shell_exec_tool` 读取）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfiguredBackend {
    /// 关闭：完全走旧的 `exec_with`（行为与现状一致）。
    Off,
    /// 本地进程后端。
    Local,
    /// Docker（本机没有 → 执行入口必须明确拒绝，不静默降级）。
    Docker,
}

/// 读取 `MARGUERITE_SANDBOX_PROVIDER`：
/// - 未设置 / `off` / `legacy` → [`ConfiguredBackend::Off`]
/// - `local` / `local-process` / `process` → [`ConfiguredBackend::Local`]
/// - `docker` → [`ConfiguredBackend::Docker`]
///
/// 未知值 → `Off`（保持默认行为），但返回一个可观测的告警字符串。
pub fn configured_backend() -> (ConfiguredBackend, Option<String>) {
    backend_from_value(std::env::var("MARGUERITE_SANDBOX_PROVIDER").ok().as_deref())
}

/// 纯函数版本（单测可注入，不污染进程环境）。
pub fn backend_from_value(value: Option<&str>) -> (ConfiguredBackend, Option<String>) {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => (ConfiguredBackend::Off, None),
        Some(v) if v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("legacy") => {
            (ConfiguredBackend::Off, None)
        }
        Some(v)
            if v.eq_ignore_ascii_case("local")
                || v.eq_ignore_ascii_case("local-process")
                || v.eq_ignore_ascii_case("process") =>
        {
            (ConfiguredBackend::Local, None)
        }
        Some(v) if v.eq_ignore_ascii_case("docker") => (ConfiguredBackend::Docker, None),
        Some(other) => (
            ConfiguredBackend::Off,
            Some(format!(
                "未知沙箱后端 `{other}`（支持 off/local/docker），已保持旧执行路径"
            )),
        ),
    }
}

/// 由执行入口构造本地后端作用域（`workspace` 必须存在）。
pub async fn local_scope(
    workspace: &Path,
    extra_roots: Vec<PathBuf>,
    env_allowlist: Vec<String>,
    guard: Arc<CommandGuard>,
) -> Result<super::SandboxScope> {
    let provider = Arc::new(LocalProcessProvider::new(guard));
    let handle = provider
        .provision(&SandboxSpec {
            workspace: workspace.to_path_buf(),
            extra_roots,
            env_allowlist,
            timeout: Duration::from_secs(SANDBOX_TIMEOUT_SECS),
            max_output_bytes: crate::security::exec::DEFAULT_MAX_OUTPUT,
        })
        .await?;
    Ok(super::SandboxScope { provider, handle })
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 沙箱提供方探活的默认超时（秒）。
const SANDBOX_TIMEOUT_SECS: u64 = 30;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mgt-provider-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::canonicalize(p).unwrap()
    }

    async fn provision(workspace: &Path) -> (LocalProcessProvider, SandboxHandle) {
        let provider = LocalProcessProvider::default();
        let handle = provider
            .provision(&SandboxSpec {
                workspace: workspace.to_path_buf(),
                ..Default::default()
            })
            .await
            .unwrap();
        (provider, handle)
    }

    #[test]
    fn capabilities_are_honest_about_isolation() {
        let caps = LocalProcessProvider::default().capabilities();
        assert_eq!(caps.backend, BACKEND_LOCAL_PROCESS);
        assert!(caps.supported);
        assert!(!caps.isolated, "本地进程后端不得声称有隔离边界");
        assert!(caps.execution && caps.snapshot && caps.restore);
        assert_eq!(caps.status, "supported");
        assert!(!caps.reason.is_empty());
        assert!(!caps.graphical && !caps.pty && !caps.persistent_home && !caps.takeover);
    }

    #[test]
    fn backend_switch_parsing_is_explicit() {
        assert_eq!(backend_from_value(None).0, ConfiguredBackend::Off);
        assert_eq!(backend_from_value(Some("off")).0, ConfiguredBackend::Off);
        assert_eq!(backend_from_value(Some("legacy")).0, ConfiguredBackend::Off);
        assert_eq!(
            backend_from_value(Some("local")).0,
            ConfiguredBackend::Local
        );
        assert_eq!(
            backend_from_value(Some("local-process")).0,
            ConfiguredBackend::Local
        );
        assert_eq!(
            backend_from_value(Some("docker")).0,
            ConfiguredBackend::Docker
        );
        let (backend, warn) = backend_from_value(Some("klingon"));
        assert_eq!(backend, ConfiguredBackend::Off, "未知值不得擅自启用隔离");
        assert!(warn.unwrap().contains("未知沙箱后端"));
    }

    #[tokio::test]
    async fn invalid_extra_root_is_an_error_not_a_silent_omission() {
        let ws = temp_dir("invalid-extra-root");
        let missing = ws.join("missing-extra-root");
        let err = LocalProcessProvider::default()
            .provision(&SandboxSpec {
                workspace: ws.clone(),
                extra_roots: vec![missing.clone()],
                ..Default::default()
            })
            .await
            .expect_err("调用方声明的额外根不可读时必须整体失败");
        assert!(err.to_string().contains("额外允许根"), "{err}");
        assert!(err.to_string().contains("missing-extra-root"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 越界写逐项探针：`..` / 盘符跳转 / 工作区外绝对路径 / 符号链接跳转。
    #[tokio::test]
    async fn out_of_workspace_writes_are_rejected() {
        let ws = temp_dir("escape");
        let sub = ws.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let (provider, handle) = provision(&ws).await;

        let mut req = SandboxExecRequest::new("", &sub);
        let probes: Vec<(&str, String)> = vec![
            (
                "relative-dotdot",
                r"echo hi > ..\..\outside.txt".to_string(),
            ),
            (
                "relative-deep",
                r"echo hi > ..\..\..\outside.txt".to_string(),
            ),
            #[cfg(windows)]
            (
                "drive-jump",
                r"echo hi > D:\marguerite-escape.txt".to_string(),
            ),
            #[cfg(windows)]
            ("drive-relative", r"echo hi > C:foo.txt".to_string()),
            #[cfg(windows)]
            ("unc-share", r"echo hi > \\server\share\x.txt".to_string()),
            #[cfg(windows)]
            (
                "root-relative",
                r"echo hi > \Windows\marguerite-escape.txt".to_string(),
            ),
            #[cfg(not(windows))]
            (
                "absolute-outside",
                "echo hi > /tmp/marguerite-escape.txt".to_string(),
            ),
        ];
        let mut rejected = 0usize;
        let mut details = BTreeMap::new();
        for (name, cmd) in &probes {
            req.command = cmd.clone();
            let err = provider
                .exec(&handle, &req)
                .await
                .expect_err(&format!("{name} 必须被拒绝"));
            println!("REJECT {name}: {err}");
            details.insert(name.to_string(), err.to_string());
            rejected += 1;
        }
        assert_eq!(rejected, probes.len(), "越界写必须 100% 拒绝: {details:?}");

        // cwd 越界也必须拒绝。
        let outside = temp_dir("escape-outside");
        req.command = "echo hi".to_string();
        req.cwd = outside.clone();
        let err = provider
            .exec(&handle, &req)
            .await
            .expect_err("cwd 越界必须拒绝");
        assert!(err.to_string().contains("越界"), "{err}");

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn symlink_junction_escape_is_rejected() {
        use crate::proc::SilentCommand;
        let ws = temp_dir("junction");
        let outside = temp_dir("junction-outside");
        let link = ws.join("link");
        let status = std::process::Command::new("cmd")
            .silent()
            .args([
                "/C",
                "mklink",
                "/J",
                link.to_str().unwrap(),
                outside.to_str().unwrap(),
            ])
            .status()
            .expect("mklink /J 应能启动");
        assert!(status.success(), "目录联接创建失败，测试前提不成立");
        let (provider, handle) = provision(&ws).await;
        let req = SandboxExecRequest::new(r"echo hi > link\escape.txt", &ws);
        let err = provider
            .exec(&handle, &req)
            .await
            .expect_err("目录联接跳转必须被拒绝");
        assert!(err.to_string().contains("越界"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_escape_is_rejected() {
        let ws = temp_dir("symlink");
        let outside = temp_dir("symlink-outside");
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        let (provider, handle) = provision(&ws).await;
        let req = SandboxExecRequest::new("echo hi > link/escape.txt", &ws);
        let err = provider
            .exec(&handle, &req)
            .await
            .expect_err("符号链接跳转必须被拒绝");
        assert!(err.to_string().contains("越界"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// 环境变量白名单：未列入的变量不可见，列入的可见。
    #[cfg(windows)]
    #[tokio::test]
    async fn env_allowlist_hides_unlisted_variables() {
        let ws = temp_dir("env");
        let provider = LocalProcessProvider::new(Arc::new(CommandGuard::new()));
        let handle = provider
            .provision(&SandboxSpec {
                workspace: ws.clone(),
                env_allowlist: vec!["PATH".to_string(), "SystemRoot".to_string()],
                ..Default::default()
            })
            .await
            .unwrap();
        // `set` 打印完整环境；PATH 应存在，USERNAME 不应存在。
        let req = SandboxExecRequest::new("set", &ws);
        let out = provider.exec(&handle, &req).await.unwrap();
        assert_eq!(out.exit_code, 0, "{out:?}");
        let lower = out.stdout.to_ascii_lowercase();
        assert!(
            lower.contains("path="),
            "白名单内 PATH 必须保留: {}",
            out.stdout
        );
        assert!(
            !lower.contains("username="),
            "未列入白名单的 USERNAME 不得传给子进程: {}",
            out.stdout
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 超时必须终止进程树（ping 5 次约 4s，超时 300ms）。
    #[cfg(windows)]
    #[tokio::test]
    async fn timeout_is_enforced_by_provider() {
        let ws = temp_dir("timeout");
        let (provider, handle) = provision(&ws).await;
        let system_ping = std::path::PathBuf::from(
            std::env::var("SystemRoot").expect("Windows 测试必须提供 SystemRoot"),
        )
        .join("System32")
        .join("PING.EXE");
        assert!(system_ping.is_file(), "系统 ping.exe 必须存在");
        let ping = ws.join("timeout-ping.exe");
        std::fs::copy(&system_ping, &ping).expect("复制系统 ping.exe 到测试工作区");
        let req = SandboxExecRequest {
            timeout: Duration::from_millis(300),
            ..SandboxExecRequest::new("timeout-ping.exe -n 5 127.0.0.1", &ws)
        };
        let started = std::time::Instant::now();
        let err = provider.exec(&handle, &req).await.expect_err("必须超时");
        assert!(err.to_string().contains("timed out"), "{err}");
        // 收尸预算是 taskkill（重负载下可达数秒）+ child.wait 3s + 管道 0.5s；
        // 「快」不是验收项，「不会无限挂住」才是。这里只挡住真正的挂死（>30s），
        // 不把并发测试机的 taskkill 抖动写成产品缺陷。
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "超时路径疑似挂死，实际 {:?}",
            started.elapsed()
        );

        // 进程树证据：`start /b` 拉起一个 3 秒后写文件的孙进程；
        // 若 taskkill /T 没杀到它，4 秒后文件就会出现。
        let marker = ws.join("late-tree-child.txt");
        let tree_req = SandboxExecRequest {
            timeout: Duration::from_millis(300),
            ..SandboxExecRequest::new(
                "cmd /C start /b powershell -NoProfile -Command \"Start-Sleep 3; \
                 Set-Content late-tree-child.txt alive\"",
                &ws,
            )
        };
        let _ = provider.exec(&handle, &tree_req).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert!(
            !marker.exists(),
            "孙进程仍存活并写了文件：{}；超时未杀进程树",
            marker.display()
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 输出截断：stdout 不超过上限且标记 truncated。
    ///
    /// 工作量压到 300 行（≈11KB，仍远超 4096 上限）：2000 行在满载机器上（全量 6400+
    /// 测试并行 + 其它构建）实测会撞 30s 超时，把「截断」测成「超时」。
    #[cfg(windows)]
    #[tokio::test]
    async fn output_is_truncated_by_provider() {
        let ws = temp_dir("truncate");
        let (provider, handle) = provision(&ws).await;
        let req = SandboxExecRequest {
            max_output_bytes: 4096,
            ..SandboxExecRequest::new(
                "for /L %i in (1,1,300) do @echo 0123456789012345678901234567890123456789",
                &ws,
            )
        };
        let out = provider.exec(&handle, &req).await.unwrap();
        assert!(out.truncated, "超过上限必须标记 truncated");
        assert!(out.stdout.len() <= 4096, "stdout 长度 {}", out.stdout.len());
        assert_eq!(out.exit_code, 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn destroy_is_noop_and_does_not_delete_files() {
        let ws = temp_dir("destroy");
        std::fs::write(ws.join("keep.txt"), "keep").unwrap();
        let (provider, handle) = provision(&ws).await;
        provider.destroy(&handle).await.unwrap();
        assert!(ws.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(&ws);
    }
}
