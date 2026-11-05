//! Docker 沙箱后端：**本轮只做探测与诚实能力报告**。
//!
//! 本机硬事实（2026-11-03 实测）：`docker` 不在 PATH，`wsl -l -q` 只打印 WSL 帮助。
//! 因此本模块：
//!
//! - 真实执行 `docker --version` 探测（带超时，不阻塞网关）；
//! - 能力报告返回 `supported=false` / `status="unsupported"` + 真实原因；
//! - `provision/exec/snapshot/restore/destroy` **一律返回错误**，绝不假装成功。
//!
//! 即使某台机器探测到 Docker，本仓库**尚未实现容器执行链路**，所以 `supported`
//! 仍然是 `false`——探测结果放在 `detected=true`，原因写明「仅探测、未实现、未验证」。

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{
    SandboxCapabilities, SandboxExecRequest, SandboxExecResult, SandboxHandle, SandboxProvider,
    SandboxSpec, SnapshotInfo, SnapshotOptions, BACKEND_DOCKER,
};

/// 探测超时：Docker 缺失时 spawn 立即失败；存在但 daemon 卡住时最多等 1.5s。
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
/// 缓存有效期：避免每次打开设置页都起一次子进程。
const PROBE_TTL: Duration = Duration::from_secs(60);

/// Docker 探测结果
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerProbe {
    /// `docker --version` 是否成功
    pub found: bool,
    /// 版本输出（成功时）
    pub version: Option<String>,
    /// 失败原因（缺失/超时/非零退出）
    pub error: Option<String>,
    /// 探测时间（ISO 8601）
    pub checked_at: String,
}

impl DockerProbe {
    fn missing(reason: impl Into<String>) -> Self {
        Self {
            found: false,
            version: None,
            error: Some(reason.into()),
            checked_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

static PROBE_CACHE: OnceLock<Mutex<Option<(Instant, DockerProbe)>>> = OnceLock::new();

/// 探测 Docker（同步、带 1.5s 上限）。
///
/// 用独立线程 + `recv_timeout`：`std::process::Command` 自己没有超时，
/// 在 tokio worker 上直接 `output()` 可能把整条 WS 通道拖住。
pub fn probe_docker() -> DockerProbe {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("mgt-docker-probe".to_string())
        .spawn(move || {
            #[cfg_attr(not(windows), allow(unused_mut))]
            let mut cmd = std::process::Command::new("docker");
            cmd.arg("--version")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            #[cfg(windows)]
            {
                use crate::proc::SilentCommand;
                cmd.silent();
            }
            let _ = tx.send(cmd.output());
        });
    if spawned.is_err() {
        return DockerProbe::missing("无法创建 Docker 探测线程");
    }
    match rx.recv_timeout(PROBE_TIMEOUT) {
        Ok(Ok(out)) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            DockerProbe {
                found: true,
                version: Some(if version.is_empty() {
                    "docker --version 成功（无版本输出）".to_string()
                } else {
                    version
                }),
                error: None,
                checked_at: chrono::Utc::now().to_rfc3339(),
            }
        }
        Ok(Ok(out)) => DockerProbe::missing(format!(
            "`docker --version` 退出码 {:?}：{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Ok(Err(e)) => DockerProbe::missing(format!(
            "无法启动 `docker --version`（{e}）：本机 PATH 中没有 Docker"
        )),
        Err(_) => DockerProbe::missing(format!(
            "`docker --version` 超过 {}ms 未返回（Docker daemon/CLI 可能挂起）",
            PROBE_TIMEOUT.as_millis()
        )),
    }
}

/// 带缓存的探测（`refresh=true` 强制重新探测）。
pub fn probe_cached(refresh: bool) -> DockerProbe {
    let cache = PROBE_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if !refresh {
        if let Some((at, probe)) = guard.as_ref() {
            if at.elapsed() < PROBE_TTL {
                return probe.clone();
            }
        }
    }
    let probe = probe_docker();
    *guard = Some((Instant::now(), probe.clone()));
    probe
}

/// Docker 后端（能力报告 + 未实现操作的明确拒绝）。
pub struct DockerSandboxProvider {
    probe: DockerProbe,
}

impl DockerSandboxProvider {
    /// 使用缓存探测（RPC 友好）。
    pub fn new() -> Self {
        Self {
            probe: probe_cached(false),
        }
    }

    /// 注入探测结果（测试用）。
    pub fn with_probe(probe: DockerProbe) -> Self {
        Self { probe }
    }

    /// 计算能力报告（诚实：探测到 ≠ 已实现）。
    pub fn capabilities_for(probe: &DockerProbe) -> SandboxCapabilities {
        let (supported, reason) = if probe.found {
            (
                false,
                format!(
                    "已探测到 Docker（{}），但本仓库尚未实现容器执行后端：本轮只有探测与能力报告，\
                     未进行任何容器隔离验证，因此按 unsupported 处理，不静默降级。",
                    probe.version.as_deref().unwrap_or("版本未知")
                ),
            )
        } else {
            (
                false,
                format!(
                    "未检测到可用的 Docker：{}。容器后端不可用，执行入口不会假装已隔离。",
                    probe.error.as_deref().unwrap_or("docker 探测失败")
                ),
            )
        };
        SandboxCapabilities {
            backend: BACKEND_DOCKER.to_string(),
            supported,
            isolated: false,
            detected: probe.found,
            execution: false,
            snapshot: false,
            restore: false,
            graphical: false,
            pty: false,
            persistent_home: false,
            takeover: false,
            status: String::new(),
            reason,
            platform: std::env::consts::OS.to_string(),
        }
        .finalize()
    }

    fn unsupported_error(&self) -> anyhow::Error {
        let caps = Self::capabilities_for(&self.probe);
        anyhow!("docker 后端不可用（unsupported）：{}", caps.reason)
    }
}

impl Default for DockerSandboxProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SandboxProvider for DockerSandboxProvider {
    fn kind(&self) -> &'static str {
        BACKEND_DOCKER
    }

    fn capabilities(&self) -> SandboxCapabilities {
        Self::capabilities_for(&self.probe)
    }

    async fn provision(&self, _spec: &SandboxSpec) -> Result<SandboxHandle> {
        Err(self.unsupported_error())
    }

    async fn exec(
        &self,
        _handle: &SandboxHandle,
        _req: &SandboxExecRequest,
    ) -> Result<SandboxExecResult> {
        Err(self.unsupported_error())
    }

    async fn snapshot(
        &self,
        _handle: &SandboxHandle,
        _options: &SnapshotOptions,
    ) -> Result<SnapshotInfo> {
        Err(self.unsupported_error())
    }

    async fn restore(
        &self,
        _handle: &SandboxHandle,
        _source: &Path,
    ) -> Result<super::RestoreReport> {
        Err(self.unsupported_error())
    }

    async fn destroy(&self, _handle: &SandboxHandle) -> Result<()> {
        Err(self.unsupported_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_docker_reports_unsupported_with_reason() {
        let probe = DockerProbe::missing("本机 PATH 中没有 docker");
        let provider = DockerSandboxProvider::with_probe(probe);
        let caps = provider.capabilities();
        assert_eq!(caps.backend, BACKEND_DOCKER);
        assert!(!caps.supported, "Docker 缺失时 supported 必须 false");
        assert!(!caps.isolated, "Docker 缺失时不得声称有隔离");
        assert!(!caps.detected);
        assert_eq!(caps.status, "unsupported");
        assert!(caps.reason.contains("未检测到"), "{}", caps.reason);
        assert!(!caps.execution && !caps.snapshot && !caps.restore);
    }

    #[test]
    fn detected_but_unimplemented_is_still_unsupported() {
        let probe = DockerProbe {
            found: true,
            version: Some("Docker version 27.0.0".to_string()),
            error: None,
            checked_at: "2026-11-03T00:00:00Z".to_string(),
        };
        let caps = DockerSandboxProvider::with_probe(probe).capabilities();
        assert!(caps.detected);
        assert!(!caps.supported, "探测到 Docker ≠ 已实现后端");
        assert_eq!(caps.status, "unsupported");
        assert!(caps.reason.contains("尚未实现"), "{}", caps.reason);
    }

    #[tokio::test]
    async fn unsupported_operations_fail_loudly() {
        let provider = DockerSandboxProvider::with_probe(DockerProbe::missing("no docker"));
        let spec = SandboxSpec::default();
        let err = provider.provision(&spec).await.unwrap_err().to_string();
        assert!(err.contains("unsupported"), "{err}");

        let handle = SandboxHandle {
            id: "fake".into(),
            backend: BACKEND_DOCKER.into(),
            workspace: std::env::temp_dir(),
            roots: vec![std::env::temp_dir()],
            env_allowlist: Vec::new(),
        };
        let req = SandboxExecRequest::new("echo hi", std::env::temp_dir());
        let err = provider.exec(&handle, &req).await.unwrap_err().to_string();
        assert!(err.contains("unsupported"), "{err}");
        let err = provider
            .snapshot(&handle, &SnapshotOptions::default())
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("unsupported"), "{err}");
        let err = provider
            .restore(&handle, Path::new("nope.tar.zst"))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("unsupported"), "{err}");
        let err = provider.destroy(&handle).await.unwrap_err().to_string();
        assert!(err.contains("unsupported"), "{err}");
    }
}
