//! 沙箱方法族（策略层能力 / 后端能力报告 / 安全模式状态）
//!
//! 诚实原则：区分
//! - **策略层**（Rust 网关恒可用）；
//! - **执行后端**（`local-process` 真实可用，但 `isolated=false`）；
//! - **容器后端**（Docker 本机缺失 → `status="unsupported"` + 原因，绝不静默成功）；
//! - **OS 级隔离运行时**（未内置）。

use crate::gateway::methods::GatewayContext;
use crate::persistence::config::Config;
use crate::sandbox::docker::{probe_cached, DockerSandboxProvider};
use crate::sandbox::policy_store;
use crate::sandbox::provider::LocalProcessProvider;
use crate::sandbox::{SandboxProvider, SandboxSpec, SnapshotOptions};
use serde_json::{json, Value};
use std::path::Path;

/// `sandbox.status`：沙箱运行时状态（策略层 + 执行后端 + OS 级）
pub fn sandbox_status(_ctx: &GatewayContext) -> Value {
    let run_mode = policy_store::run_mode_get();
    json!({
        "policy": "ready",
        "isolation": "not_bundled",
        "backend": crate::sandbox::BACKEND_LOCAL_PROCESS,
        "platform": std::env::consts::OS,
        "run_mode": run_mode,
        "data_dir": Config::data_dir().to_string_lossy(),
    })
}

/// 本地进程后端能力（JSON）。
fn local_report() -> Value {
    serde_json::to_value(LocalProcessProvider::default().capabilities())
        .unwrap_or_else(|_| json!({ "backend": "local-process", "status": "unsupported" }))
}

/// Docker 后端能力（JSON，含探测详情）。
fn docker_report(refresh: bool) -> Value {
    let probe = probe_cached(refresh);
    let caps = DockerSandboxProvider::capabilities_for(&probe);
    let mut value = serde_json::to_value(caps)
        .unwrap_or_else(|_| json!({ "backend": "docker", "status": "unsupported" }));
    value["probe"] = serde_json::to_value(&probe).unwrap_or(Value::Null);
    value
}

/// `sandbox.capability.status`（对齐 webui `SandboxCapabilityReport`）
///
/// 如实区分布（根绝「安全模式不可用」的误导文案）：
/// - **策略层（policy_store）**：安全模式的文件/命令/网络护栏由 Rust 网关提供，**恒可用** → `available=true`、`code="ready"`。
/// - **执行后端**：`local-process` 可执行（`supported=true`），但 `isolated=false`——
///   它是进程级受限执行，不是隔离边界。
/// - **容器后端**：`docker` 如实返回 `unsupported`（本机无 Docker 或后端未实现）。
/// - **OS 级隔离运行时**（Windows Job 对象 / 浏览器沙箱）：未内置 → 单独 `isolation="not_bundled"` 标注。
/// - **内置浏览器桥**（CDP，需本机 Chromium）：探测后纳入 `capabilities`（诚实标注）。
pub fn sandbox_capability_status() -> Value {
    let browser_ready = crate::browser::BrowserBridge::new().is_available();
    let mut capabilities = vec!["policy".to_string(), "exec".to_string()];
    if browser_ready {
        capabilities.push("browser".to_string());
    }
    let local = local_report();
    let docker = docker_report(false);
    let (configured, warning) = crate::sandbox::provider::configured_backend();
    let execution_backend = match configured {
        crate::sandbox::provider::ConfiguredBackend::Off => "legacy",
        crate::sandbox::provider::ConfiguredBackend::Local => crate::sandbox::BACKEND_LOCAL_PROCESS,
        crate::sandbox::provider::ConfiguredBackend::Docker => "docker-unsupported",
    };
    json!({
        "available": true,
        "backend": crate::sandbox::BACKEND_LOCAL_PROCESS,
        "platform": std::env::consts::OS,
        "code": "ready",
        "isolation": "not_bundled",
        // 真实生效的执行入口：默认 legacy（开关关闭）；local-process 需显式环境变量。
        "executionBackend": execution_backend,
        "executionBackendWarning": warning,
        "reason": "安全模式策略层（文件/命令/网络护栏）与本地进程执行后端已就绪；\
             OS 级隔离运行时未内置，docker 后端 unsupported（见 providers）",
        "setupSupported": false,
        "restartRequired": false,
        "probeVersion": 1,
        "capabilities": capabilities,
        // 前端/诊断按此渲染，不允许把 local-process 说成「已启用隔离」。
        "providers": [local, docker],
    })
}

/// `sandbox.provider.capabilities` RPC。
///
/// 参数：
/// - `backend`: `local`（默认）/ `docker` / `auto`
/// - `refresh`: 是否强制重新探测 Docker（默认 false，60s 缓存）
pub fn sandbox_provider_capabilities(params: &Value) -> Value {
    let backend = params
        .get("backend")
        .and_then(Value::as_str)
        .unwrap_or("local")
        .trim()
        .to_ascii_lowercase();
    let refresh = params
        .get("refresh")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match backend.as_str() {
        "docker" => docker_report(refresh),
        "auto" => json!({
            "selected": crate::sandbox::BACKEND_LOCAL_PROCESS,
            "providers": [local_report(), docker_report(refresh)],
            // 机器可读：自动选择只落在本地进程后端，它没有隔离边界。
            "isolated": false,
            "note": "auto 仅选择可执行的本地进程后端；docker 后端未实现，不会假装已隔离",
        }),
        // `local` / 未知值：返回本地后端（未知值不静默切到 Docker）。
        _ => local_report(),
    }
}

/// `sandbox.setup.status`（对齐 webui `SandboxSetupStatusPayload`）
pub fn sandbox_setup_status() -> Value {
    json!({
        "state": "unavailable",
        "platform": std::env::consts::OS,
        "message": "Rust 网关未内置 OS 级沙箱运行时（策略层与本地进程后端可用）",
        "requiresAdmin": false,
        "detail": "sandbox.policy.* / sandbox.provider.capabilities 已由 Rust 网关提供；docker 后端 unsupported",
    })
}

// ───────────────────────────────────────────────────────────────────────────
// 快照 / 恢复 RPC（生产调用点）：这是 `SandboxProvider::snapshot/restore` 的
// 真实入口，不是仅供单测的 API。参数经回环网关 + token 认证，和 `sandbox.path.*`
// 同一安全面。
// ───────────────────────────────────────────────────────────────────────────

/// 解析必需的工作区路径。
fn workspace_param(params: &Value) -> Result<std::path::PathBuf, String> {
    params
        .get("workspace")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "缺少 workspace（工作区绝对路径）".to_string())
}

/// 构造本地后端 + 句柄（快照/恢复共用的开通步骤）。
async fn local_handle(
    workspace: &Path,
) -> Result<(LocalProcessProvider, crate::sandbox::SandboxHandle), String> {
    let provider = LocalProcessProvider::default();
    let handle = provider
        .provision(&SandboxSpec {
            workspace: workspace.to_path_buf(),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("开通本地后端失败：{e}"))?;
    Ok((provider, handle))
}

/// `sandbox.snapshot.create`：导出工作区快照（tar + zstd + 逐文件 sha256）。
///
/// 参数：`workspace`（必填）、`destDir`（可选）、`excludes`（可选数组）、
/// `maxTotalBytes`（可选）。
pub async fn sandbox_snapshot_create(params: &Value) -> Value {
    let workspace = match workspace_param(params) {
        Ok(p) => p,
        Err(e) => return json!({"ok": false, "code": "INVALID_PARAMS", "message": e}),
    };
    let (provider, handle) = match local_handle(&workspace).await {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "code": "SNAPSHOT_FAILED", "message": e}),
    };
    let mut options = SnapshotOptions::default();
    if let Some(dir) = params
        .get("destDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        options.dest_dir = std::path::PathBuf::from(dir);
    }
    if let Some(arr) = params.get("excludes").and_then(Value::as_array) {
        options.excludes = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
    }
    if let Some(n) = params.get("maxTotalBytes").and_then(Value::as_u64) {
        options.max_total_bytes = n;
    }
    match provider.snapshot(&handle, &options).await {
        Ok(info) => json!({"ok": true, "snapshot": info}),
        Err(e) => json!({"ok": false, "code": "SNAPSHOT_FAILED", "message": e.to_string()}),
    }
}

/// `sandbox.snapshot.restore`：从快照恢复并逐文件校验 sha256。
///
/// 参数：`workspace`（必填）、`snapshotPath`（必填，`.tar.zst` 或 `.manifest.json`）。
pub async fn sandbox_snapshot_restore(params: &Value) -> Value {
    let workspace = match workspace_param(params) {
        Ok(p) => p,
        Err(e) => return json!({"ok": false, "code": "INVALID_PARAMS", "message": e}),
    };
    let snapshot_path = match params
        .get("snapshotPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => std::path::PathBuf::from(p),
        None => {
            return json!({
                "ok": false,
                "code": "INVALID_PARAMS",
                "message": "缺少 snapshotPath（.tar.zst 或 .manifest.json）"
            })
        }
    };
    let (provider, handle) = match local_handle(&workspace).await {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "code": "RESTORE_FAILED", "message": e}),
    };
    match provider.restore(&handle, &snapshot_path).await {
        Ok(report) => restore_payload(report),
        Err(e) => json!({"ok": false, "code": "RESTORE_FAILED", "message": e.to_string()}),
    }
}

fn restore_payload(report: crate::sandbox::RestoreReport) -> Value {
    let verified = report.archive_sha256_verified && report.mismatches.is_empty();
    if verified {
        json!({"ok": true, "verified": true, "restore": report})
    } else {
        json!({
            "ok": false,
            "code": "RESTORE_VERIFICATION_FAILED",
            "message": "恢复后的文件或归档未通过完整性校验；restore 中含真实报告",
            "verified": false,
            "restore": report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_payload_never_claims_success_when_verification_fails() {
        let report = crate::sandbox::RestoreReport {
            files_restored: 1,
            bytes_restored: 4,
            verified_files: 0,
            mismatches: vec!["hello.txt: expected=x actual=y".into()],
            archive_sha256_verified: true,
            duration_ms: 1,
        };
        let failed = restore_payload(report);
        assert_eq!(failed["ok"], false, "{failed}");
        assert_eq!(failed["code"], "RESTORE_VERIFICATION_FAILED", "{failed}");
        assert_eq!(failed["verified"], false, "{failed}");
        assert_eq!(failed["restore"]["filesRestored"], 1, "{failed}");

        let clean = restore_payload(crate::sandbox::RestoreReport {
            files_restored: 1,
            bytes_restored: 4,
            verified_files: 1,
            mismatches: Vec::new(),
            archive_sha256_verified: true,
            duration_ms: 1,
        });
        assert_eq!(clean["ok"], true, "{clean}");
        assert_eq!(clean["verified"], true, "{clean}");
    }

    #[test]
    fn capability_status_reports_local_and_docker_honestly() {
        let v = sandbox_capability_status();
        assert_eq!(v["backend"], crate::sandbox::BACKEND_LOCAL_PROCESS);
        assert_eq!(v["isolation"], "not_bundled");
        let providers = v["providers"].as_array().expect("providers 必须是数组");
        assert_eq!(providers.len(), 2);
        let local = providers
            .iter()
            .find(|p| p["backend"] == crate::sandbox::BACKEND_LOCAL_PROCESS)
            .expect("必须有 local-process 报告");
        assert_eq!(local["supported"], true);
        assert_eq!(local["isolated"], false, "本地进程后端不得说已隔离");
        assert_eq!(local["snapshot"], true);

        let docker = providers
            .iter()
            .find(|p| p["backend"] == crate::sandbox::BACKEND_DOCKER)
            .expect("必须有 docker 报告");
        assert_eq!(docker["status"], "unsupported");
        assert_eq!(docker["supported"], false);
        assert!(
            docker["reason"].as_str().unwrap_or_default().len() > 8,
            "unsupported 必须带真实原因: {docker:?}"
        );
    }

    #[test]
    fn provider_rpc_defaults_to_local_and_docker_is_unsupported() {
        let local = sandbox_provider_capabilities(&json!({}));
        assert_eq!(local["backend"], crate::sandbox::BACKEND_LOCAL_PROCESS);
        assert_eq!(local["status"], "supported");
        assert_eq!(local["isolated"], false);

        let docker = sandbox_provider_capabilities(&json!({"backend": "docker", "refresh": true}));
        assert_eq!(docker["backend"], crate::sandbox::BACKEND_DOCKER);
        assert_eq!(docker["status"], "unsupported");
        assert!(docker["probe"].is_object(), "必须附探测详情");

        let auto = sandbox_provider_capabilities(&json!({"backend": "auto"}));
        assert_eq!(auto["selected"], crate::sandbox::BACKEND_LOCAL_PROCESS);
        assert_eq!(auto["isolated"], false);
        assert_eq!(auto["providers"].as_array().unwrap().len(), 2);
    }

    /// 网关 RPC 入口的端到端往返：走 `sandbox.snapshot.create` /
    /// `sandbox.snapshot.restore` 处理函数（async dispatch 调的就是它们），
    /// 导出 → 删除 → 恢复 → 逐文件校验。
    #[tokio::test]
    async fn snapshot_rpc_roundtrip_through_gateway_handlers() {
        let base = std::env::temp_dir().join(format!("mgt-gw-snapshot-{}", uuid::Uuid::new_v4()));
        let ws = base.join("workspace");
        let dest = base.join("snapshots");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("hello.txt"), "gateway-rpc-roundtrip").unwrap();

        let created = sandbox_snapshot_create(&json!({
            "workspace": ws.display().to_string(),
            "destDir": dest.display().to_string(),
        }))
        .await;
        assert_eq!(created["ok"], true, "{created}");
        let archive = created["snapshot"]["archivePath"]
            .as_str()
            .expect("snapshot.archivePath")
            .to_string();
        assert!(Path::new(&archive).exists(), "归档必须真实落盘");

        std::fs::remove_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        let restored = sandbox_snapshot_restore(&json!({
            "workspace": ws.display().to_string(),
            "snapshotPath": archive,
        }))
        .await;
        assert_eq!(restored["ok"], true, "{restored}");
        assert_eq!(restored["verified"], true, "{restored}");
        assert_eq!(
            restored["restore"]["mismatches"].as_array().unwrap().len(),
            0
        );
        assert!(ws.join("hello.txt").exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
