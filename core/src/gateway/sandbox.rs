//! 沙箱方法族（策略层能力 / 后端能力报告 / 安全模式状态）
//!
//! 诚实原则：区分
//! - **策略层**（Rust 网关恒可用）；
//! - **执行后端**（`local-process` 真实可用，但 `isolated=false`）；
//! - **容器后端**（Docker 本机缺失 → `status="unsupported"` + 原因，绝不静默成功）；
//! - **OS 级隔离运行时**（Windows 原生：离线账户 + 防火墙/WFP + ACL，经 pyengine 安装；
//!   本模块只做**真实探测**与**诚实降级**，探测口径见 [`crate::sandbox::runtime`]）。

use crate::gateway::methods::GatewayContext;
use crate::persistence::config::Config;
use crate::sandbox::docker::{probe_cached, DockerSandboxProvider};
use crate::sandbox::policy_store;
use crate::sandbox::provider::LocalProcessProvider;
use crate::sandbox::{SandboxProvider, SandboxSpec, SnapshotOptions};
use serde_json::{json, Value};
use std::path::Path;

/// 受限令牌开关是否打开（`MARGUERITE_RUST_EXEC_TOKEN=restricted`，**默认关**）。
///
/// 关掉时 `security::exec` 与改造前逐字节等价（13 条基线快照 digest
/// `61b292d7…3263` 不变），因此「写/注册表写/去特权」这几项只在开关打开时成立。
fn rust_exec_token_enabled() -> bool {
    if !cfg!(windows) {
        return false;
    }
    std::env::var("MARGUERITE_RUST_EXEC_TOKEN")
        .map(|value| value.trim().eq_ignore_ascii_case("restricted"))
        .unwrap_or(false)
}

/// `sandbox.status`：沙箱运行时状态（策略层 + 执行后端 + OS 级）
pub fn sandbox_status(_ctx: &GatewayContext) -> Value {
    let run_mode = policy_store::run_mode_get();
    let isolation = crate::sandbox::runtime::probe(false);
    json!({
        "policy": "ready",
        "isolation": isolation.runtime.code(),
        "isolationState": isolation.state.setup_state(),
        // 诚实边界：Rust exec 尚未绑定 OS 级隔离（见 sandbox.capability.status 同名字段），
        // 但已绑定 Job Object 做进程树围栏（rustExecContainment）。
        "rustExecIsolated": false,
        // 受限令牌口径（只有 `MARGUERITE_RUST_EXEC_TOKEN=restricted` 时生效；默认关）。
        "rustExecTokenMode": if rust_exec_token_enabled() { "restricted" } else { "off" },
        // 写隔离 / 注册表写 / 去特权：开关打开时**实测**成立（见
        // exec.rs 的 restricted_token_probe_matrix 读数：
        //   写 Windows 目录 关=WROTE / 开=DENIED；写 HKLM 关=WROTE / 开=DENIED；
        //   写临时目录 开=WROTE；写 HKCU 开=WROTE；特权列表 开=只剩 SeChangeNotifyPrivilege）。
        // 开关关掉时它们**不成立**，所以这里跟随开关值，而不是恒 true。
        "rustExecWriteConfined": rust_exec_token_enabled(),
        "rustExecRegistryWriteConfined": rust_exec_token_enabled(),
        "rustExecPrivilegesStripped": rust_exec_token_enabled(),
        // 文件读：**仍然开放**。限制 SID 含 Everyone / Users / Authenticated Users，
        // 实测受限令牌下读取 `%SystemRoot%\System32\drivers\etc\hosts` 成功。
        "rustExecReadOpen": true,
        // 网络：**没有**任何拦截。实测证据见
        // `artifacts/rust-exec-baseline/baseline-std.json` 的 `loopback-network=NET-OK`，
        // 且 std / 新 spawner 两种方式结果一致。字段含义是「未受限」，不是「已隔离」。
        "rustExecNetworkOpen": true,
        // 显式标注：网络隔离**未实现**。不用 `rustExecNetworkOpen:false` 暗示「已关住」。
        "rustExecNetworkMode": "unimplemented",
        // 覆盖面：只有 `security::exec` 这一条路径；独立 spawn 的入口见 notCovered，
        // 不允许把本报告读成「所有 Rust 子进程都管住了」。
        "rustExecCoverage": {
            "covered": ["security::exec"],
            "notCovered": [
                "terminal/backend.rs",
                "sandbox/mod.rs:145 (ProcessRunner)",
                "mcp/host.rs",
                "browser",
                "pyengine/sidecar",
                "git / tools / governance 等独立 spawn"
            ]
        },
        "rustExecContainment": if cfg!(windows) { "job-object" } else { "process-group" },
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
    // OS 级隔离：以真实探测结果为准（Windows 原生沙箱 = 离线账户 + 防火墙/WFP + ACL）。
    // ⚠️ 诚实边界：该隔离只约束 **pyengine 执行的工具**；Rust `security::exec` 是
    // cwd + 命令护栏 + Job Object 进程树围栏（`crate::sandbox::job`），开关打开时再加
    // 受限令牌（写/注册表写/去特权），但**读与网络仍然开放**，因此 `rustExecIsolated`
    // 恒为 false，且不把 "isolation" 塞进 capabilities（避免过度宣称）。
    let runtime = crate::sandbox::runtime::probe(false);
    let isolation_ready = runtime.state == crate::sandbox::runtime::RuntimeState::Ready;
    json!({
        "available": true,
        "backend": crate::sandbox::BACKEND_LOCAL_PROCESS,
        "platform": std::env::consts::OS,
        "code": "ready",
        "isolation": if isolation_ready { runtime.runtime.code() } else { "not_bundled" },
        // 隔离运行时的机器可读状态：ready / not_installed / cannot_install / broken。
        "isolationState": runtime.state.code(),
        "isolationDetail": runtime.detail,
        // 隔离的适用范围与 Rust 侧真实情况（不许把 sidecar 隔离说成整机隔离）。
        "isolationAppliesTo": "pyengine-tools",
        "rustExecIsolated": false,
        // 受限令牌口径（默认关；只有显式设置 MARGUERITE_RUST_EXEC_TOKEN=restricted 才生效）。
        "rustExecTokenMode": if rust_exec_token_enabled() { "restricted" } else { "off" },
        // 写 / 注册表写 / 去特权：开关打开时实测成立（读数见 sandbox.status 同名字段注释），
        // 关掉时不成立 → 跟随开关值。
        "rustExecWriteConfined": rust_exec_token_enabled(),
        "rustExecRegistryWriteConfined": rust_exec_token_enabled(),
        "rustExecPrivilegesStripped": rust_exec_token_enabled(),
        // 读仍然开放（限制 SID 含 Everyone/Users，实测读系统文件成功）；不能因为上了令牌就改口。
        "rustExecReadOpen": true,
        // 如实说明：Rust exec 的网络**没有**被限制（实测可直连回环端口，见 Step 0 快照）。
        "rustExecNetworkOpen": true,
        // 显式标注：网络隔离未实现（`false` 会被读成「已隔离」，这里不用）。
        "rustExecNetworkMode": "unimplemented",
        // 覆盖范围与已知遗漏：只覆盖 security::exec，其它独立 spawn 不在本机制内。
        "rustExecCoverage": {
            "covered": ["security::exec"],
            "notCovered": [
                "terminal/backend.rs",
                "sandbox/mod.rs:145 (ProcessRunner)",
                "mcp/host.rs",
                "browser",
                "pyengine/sidecar",
                "git / tools / governance 等独立 spawn"
            ]
        },
        // Rust exec 的真实进程围栏：Windows = Job Object（超时用 TerminateJobObject），
        // Unix = 进程组。注意它是**生命周期**约束，不是安全隔离。
        "rustExecContainment": if cfg!(windows) { "job-object" } else { "process-group" },
        // 真实生效的执行入口：默认 legacy（开关关闭）；local-process 需显式环境变量。
        "executionBackend": execution_backend,
        "executionBackendWarning": warning,
        "reason": if isolation_ready {
            "策略层（文件/命令/网络护栏）+ 本地进程执行后端 + Windows 原生隔离运行时均已就绪"
        } else {
            "安全模式策略层（文件/命令/网络护栏）与本地进程执行后端已就绪；\
             OS 级隔离运行时尚未就绪（见 isolationState / sandbox.setup.status），docker 后端 unsupported"
        },
        // Windows 上安装链真实存在（pyengine windows_default），不是占位。
        "setupSupported": cfg!(windows),
        "setupState": runtime.state.setup_state(),
        "restartRequired": runtime.restart_required,
        "downloadRequired": false,
        "probeVersion": 2,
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
///
/// 2026-11-11 修正：此前恒返回 `state="unavailable"` +「Rust 网关未内置 OS 级沙箱运行时」，
/// 即使 pyengine 的 Windows 原生沙箱（离线账户 + 防火墙/WFP + ACL）已经装好也照弹错误。
/// 现在改为**真实探测**：marker 齐全 → `ready`；marker 缺失 → `not_setup`（可修，无需下载/重启）；
/// marker 损坏/版本不符 → `failed`；本平台无安装链 → `unavailable`。
///
/// 参数：`refresh`（可选，bool）→ 绕过 WSL / 资产哈希的 60s 缓存重新探测。
pub fn sandbox_setup_status(params: &Value) -> Value {
    let refresh = params
        .get("refresh")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    crate::sandbox::runtime::probe(refresh).to_json()
}

/// `sandbox.setup.ensure` 的诚实降级（侧车离线/超时，安装没能开始）。
///
/// 真正的安装动作（创建离线本地账户、防火墙/WFP 规则、ACL）在 pyengine：
/// `opensquilla.sandbox.backend.windows_default_setup`。Rust 不复制这套提权逻辑，
/// 也不假装已经装上——这里只如实报「为什么这次没装成」。
pub fn sandbox_setup_ensure_fallback(code: &str) -> Value {
    let mut payload = crate::sandbox::runtime::probe(false).to_json();
    let (message, detail) = match code {
        "sidecar_offline" => (
            "装不了：安装需要 Python 侧车执行一次提权初始化，但侧车当前未运行",
            "code=sidecar_offline；安装入口 sandbox.setup.ensure 由 pyengine windows_default_setup 提供",
        ),
        "sidecar_timeout" => (
            "装不了：提权安装超时未返回（通常停在 UAC 弹窗上）",
            "code=sidecar_timeout；请确认 UAC 弹窗后重试；安装仍在侧车进行时会体现为 setting_up",
        ),
        _ => (
            "装不了：安装未执行",
            "code=unknown；见 sandbox.setup.status 的 evidence 字段",
        ),
    };
    payload["state"] = json!("failed");
    payload["reasonCode"] = json!(code);
    payload["message"] = json!(message);
    payload["detail"] = json!(detail);
    payload["requiresAdmin"] = json!(cfg!(windows));
    payload["retryable"] = json!(true);
    payload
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
        // 隔离字段必须来自真实探测：本机没装时是 not_bundled，装好后是 windows-native。
        let isolation = v["isolation"].as_str().unwrap_or_default();
        assert!(
            matches!(isolation, "not_bundled" | "windows-native"),
            "isolation 不得是别的值: {isolation}"
        );
        assert!(
            matches!(
                v["isolationState"].as_str().unwrap_or_default(),
                "ready" | "not_installed" | "cannot_install" | "broken"
            ),
            "isolationState 必须可判定: {}",
            v["isolationState"]
        );
        assert_eq!(v["downloadRequired"], false, "本路线不允许二次下载");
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

    /// 反例：`sandbox.setup.status` 不许再恒返回「未内置 OS 级沙箱运行时」。
    #[test]
    fn setup_status_is_probe_driven_and_never_blank() {
        let v = sandbox_setup_status(&json!({}));
        let state = v["state"].as_str().unwrap_or_default();
        assert!(
            matches!(
                state,
                "ready" | "not_setup" | "setting_up" | "failed" | "unavailable"
            ),
            "state 必须是 webui 已知五态之一: {state}"
        );
        assert_eq!(v["downloadRequired"], false);
        assert!(
            v["message"].as_str().unwrap_or_default().len() > 8,
            "message 必须是人读原因: {v}"
        );
        assert!(
            v["evidence"].is_object(),
            "必须附探测证据，不能只给结论: {v}"
        );
        let reason = v["reasonCode"].as_str().unwrap_or_default();
        assert!(
            matches!(
                reason,
                "ready" | "not_installed" | "cannot_install" | "broken"
            ),
            "reasonCode 必须三分类可判定: {reason}"
        );
        if reason != "ready" {
            assert_eq!(v["retryable"].as_bool(), Some(true), "未就绪必须可重试");
        }
    }

    #[test]
    fn ensure_fallback_distinguishes_offline_and_timeout() {
        let offline = sandbox_setup_ensure_fallback("sidecar_offline");
        assert_eq!(offline["state"], "failed");
        assert_eq!(offline["reasonCode"], "sidecar_offline");
        assert_eq!(offline["retryable"], true);
        assert!(offline["message"]
            .as_str()
            .unwrap_or_default()
            .contains("侧车"));

        let timeout = sandbox_setup_ensure_fallback("sidecar_timeout");
        assert_eq!(timeout["reasonCode"], "sidecar_timeout");
        assert!(timeout["message"]
            .as_str()
            .unwrap_or_default()
            .contains("UAC"));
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
