//! 沙箱「OS 级隔离运行时」探测（零二次下载口径）。
//!
//! 设计约束（2026-11-11）：
//! 1. **只读探测，绝不联网**：所有判定来自本机文件 / 注册表以外的最小事实
//!    （marker 文件、PATH、包内清单、`wsl --status` 退出码），可在断网机器复现。
//! 2. **三分类，不许含糊**：
//!    - `not_installed`：本机支持安装，但还没装（可修，需要一次提权）；
//!    - `cannot_install`：本机/本平台装不了（能力缺失，不是"没点按钮"）；
//!    - `broken`：装过或标记损坏（可重装修复）；
//!    - `ready`：探测到有效隔离运行时。
//! 3. **不许把探测写成恒 true**：marker 必须 version + network 段齐全才算 ready；
//!    缺一段即 `broken`，不做"差不多就行"的降级。
//!
//! 这里探测的是 **pyengine 已实现的 Windows 原生沙箱**（离线本地账户 + 防火墙 +
//! WFP + 文件 ACL），不是 WSL / Docker。WSL 与 Docker 仅作为"可选替代运行时"
//! 如实列出，二者都不在本安装包内（见 `bundled`）。

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// pyengine `windows_default_setup.SETUP_VERSION`。
///
/// 两侧必须同版本号：marker 的 `setupVersion` 不等于它即视为"装坏了"
/// （旧版本留下的半成品，需要重装修复）。
pub const SETUP_MARKER_VERSION: u64 = 2;

/// 隔离运行时种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationRuntime {
    /// pyengine `windows_default`：离线账户 + 防火墙/WFP + ACL。
    WindowsNative,
    /// WSL2（Windows 可选功能，本安装包不带，需提权 + 重启）。
    Wsl2,
    /// Docker 引擎（本安装包不带；Docker Desktop 不可随包分发）。
    Docker,
    /// 没有隔离运行时。
    None,
}

impl IsolationRuntime {
    pub fn code(self) -> &'static str {
        match self {
            IsolationRuntime::WindowsNative => "windows-native",
            IsolationRuntime::Wsl2 => "wsl2",
            IsolationRuntime::Docker => "docker",
            IsolationRuntime::None => "none",
        }
    }
}

/// 运行时状态（机器可读分类；`sandbox.setup.status.state` 由它映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeState {
    Ready,
    NotInstalled,
    CannotInstall,
    Broken,
}

impl RuntimeState {
    pub fn code(self) -> &'static str {
        match self {
            RuntimeState::Ready => "ready",
            RuntimeState::NotInstalled => "not_installed",
            RuntimeState::CannotInstall => "cannot_install",
            RuntimeState::Broken => "broken",
        }
    }

    /// 映射到 webui `SandboxSetupState`（not_setup / setting_up / ready / failed / unavailable）。
    pub fn setup_state(self) -> &'static str {
        match self {
            RuntimeState::Ready => "ready",
            RuntimeState::NotInstalled => "not_setup",
            RuntimeState::CannotInstall => "unavailable",
            RuntimeState::Broken => "failed",
        }
    }
}

/// pyengine setup marker 的只读探测结果。
#[derive(Debug, Clone, Default)]
pub struct MarkerProbe {
    pub path: Option<PathBuf>,
    pub found: bool,
    pub setup_version: Option<u64>,
    pub has_network: bool,
    /// 三个持久存储目录（`sandbox` / `sandbox-secrets` / `sandbox-bin`）是否齐全。
    ///
    /// marker 是**安装完成时**才写的收尾物；只看 marker 会把「半装」（账户与 marker 已落、
    /// 存储目录没建、ACL 没锁）误判成 ready。实测：滚回后只删账户不删 marker，或安装中途
    /// 失败，pyengine 判 failed 而 Rust 曾判 ready。所以 ready 必须附带这条物证。
    pub storage_dirs_present: bool,
    /// 离线本地账户是否存在：`Some(false)` = 明确不存在（装坏了）；`None` = 未复核。
    pub offline_account_present: Option<bool>,
    /// marker 里记录的离线账户名（用于复核账户是否真的还在）。
    pub offline_username: Option<String>,
    /// 读取/解析失败原因（`found=true` 但解析失败时也填这里）。
    pub error: Option<String>,
}

impl MarkerProbe {
    pub fn is_ready(&self) -> bool {
        self.found && self.setup_version == Some(SETUP_MARKER_VERSION) && self.has_network
    }

    /// marker 之外必须复核的物证缺口（空 = 物证齐全）。只报缺口，不猜。
    fn evidence_gaps(&self) -> Vec<String> {
        let mut gaps = Vec::new();
        if !self.storage_dirs_present {
            gaps.push(
                "持久存储目录缺失（sandbox-secrets / sandbox-bin 未创建 → 半装状态）".to_string(),
            );
        }
        if self.offline_account_present == Some(false) {
            gaps.push("离线本地账户不存在（被删除或未创建）".to_string());
        }
        gaps
    }

    fn to_json(&self) -> Value {
        json!({
            "path": self.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "found": self.found,
            "setupVersion": self.setup_version,
            "network": self.has_network,
            "storageDirs": self.storage_dirs_present,
            "offlineAccount": self.offline_account_present,
            "error": self.error,
        })
    }
}

/// 与 pyengine `setup_payload` 一致的布局：marker 在 `<root>/sandbox/setup_marker.json`，
/// 兄弟目录 `<root>/sandbox-secrets` 与 `<root>/sandbox-bin`。
fn storage_dirs_present(marker_path: &Path) -> bool {
    let Some(state_root) = marker_path.parent() else {
        return false;
    };
    let Some(root) = state_root.parent() else {
        return false;
    };
    state_root.is_dir()
        && root.join("sandbox-secrets").is_dir()
        && root.join("sandbox-bin").is_dir()
}

/// 复核 marker 里记录的离线本地账户是否仍存在（只读；`net user <name>` 退出码 0=存在、2=不存在）。
///
/// 权限被改 / 账户被删时 marker 仍然合法，此时必须判 `broken` 让用户重装，而不是报 ready。
fn probe_offline_account(username: &str) -> Option<bool> {
    if !cfg!(windows) {
        return None;
    }
    let exe = find_on_path(&["net.exe"]).or_else(|| {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .map(|p| p.join("System32").join("net.exe"))
            .filter(|p| p.is_file())
    })?;
    let (code, _) = run_capture(
        &exe,
        &["user", username],
        Duration::from_secs(SANDBOX_CMD_TIMEOUT_SECS),
    )?;
    Some(code == 0)
}

/// WSL 探测结果。
#[derive(Debug, Clone, Default)]
pub struct WslProbe {
    /// `wsl.exe` 是否存在。
    pub cli_present: bool,
    /// `wsl --status` 退出码：0=已启用；50=可选功能未启用；None=探测失败/超时。
    pub status_exit: Option<i32>,
    /// 已安装发行版数量（`wsl -l -q`）。
    pub distros: Option<usize>,
    /// 人读原因。
    pub detail: String,
}

impl WslProbe {
    fn to_json(&self) -> Value {
        json!({
            "cliPresent": self.cli_present,
            "statusExit": self.status_exit,
            "distros": self.distros,
            "detail": self.detail,
        })
    }

    /// 可选功能是否已启用（unknown 时为 None，不猜）。
    pub fn feature_enabled(&self) -> Option<bool> {
        match self.status_exit {
            Some(0) => Some(true),
            Some(50) => Some(false),
            _ => None,
        }
    }
}

/// 包内资产清单中的一条。
#[derive(Debug, Clone)]
pub struct BundledArtifact {
    pub kind: String,
    pub file: String,
    pub bytes: Option<u64>,
    /// 实际字节数（文件存在时）。
    pub actual_bytes: Option<u64>,
}

/// 随包资产探测结果。
#[derive(Debug, Clone, Default)]
pub struct BundledAssets {
    pub root: Option<PathBuf>,
    pub manifest: Option<PathBuf>,
    pub artifacts: Vec<BundledArtifact>,
    /// 清单存在但内容/文件不自洽时的原因（不许静默）。
    pub problem: Option<String>,
}

impl BundledAssets {
    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty()
    }

    /// 清单里所有资产是否都在包内且字节数一致（sha256 需显式 refresh 才校验）。
    pub fn all_present(&self) -> bool {
        !self.artifacts.is_empty()
            && self.problem.is_none()
            && self
                .artifacts
                .iter()
                .all(|a| a.actual_bytes.is_some() && a.actual_bytes == a.bytes)
    }

    fn to_json(&self) -> Value {
        let items: Vec<Value> = self
            .artifacts
            .iter()
            .map(|a| {
                json!({
                    "kind": a.kind,
                    "file": a.file,
                    "declaredBytes": a.bytes,
                    "actualBytes": a.actual_bytes,
                })
            })
            .collect();
        json!({
            "root": self.root.as_ref().map(|p| p.to_string_lossy().to_string()),
            "manifest": self.manifest.as_ref().map(|p| p.to_string_lossy().to_string()),
            "count": self.artifacts.len(),
            "allPresent": self.all_present(),
            "artifacts": items,
            "problem": self.problem,
        })
    }
}

/// 完整探测结果（gateway 直接序列化派生子集）。
#[derive(Debug, Clone)]
pub struct RuntimeProbe {
    pub platform: String,
    pub state: RuntimeState,
    pub runtime: IsolationRuntime,
    /// 人读一句话（中文；前端仍以 state/reasonCode 为准）。
    pub message: String,
    /// 证据细节（marker 路径、WSL 退出码、缺失资产），用于设置页展示。
    pub detail: String,
    pub requires_admin: bool,
    pub retryable: bool,
    pub restart_required: bool,
    /// 是否还需要用户二次下载（本路线恒 false）。
    pub download_required: bool,
    /// 证据等级：`pyengine-marker` / `none`。
    pub verified_by: &'static str,
    pub marker: MarkerProbe,
    pub wsl: WslProbe,
    pub docker_cli: bool,
    pub bundled: BundledAssets,
    pub remediation: Vec<String>,
}

impl RuntimeProbe {
    pub fn to_json(&self) -> Value {
        json!({
            "state": self.state.setup_state(),
            "reasonCode": self.state.code(),
            "platform": self.platform,
            "message": self.message,
            "detail": self.detail,
            "requiresAdmin": self.requires_admin,
            "retryable": self.retryable,
            "restartRequired": self.restart_required,
            "downloadRequired": self.download_required,
            "isolation": self.runtime.code(),
            "verifiedBy": self.verified_by,
            "probeVersion": 2,
            "evidence": {
                "marker": self.marker.to_json(),
                "wsl": self.wsl.to_json(),
                "dockerCli": self.docker_cli,
                "bundled": self.bundled.to_json(),
            },
            "remediation": self.remediation,
        })
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 真实环境探测（只读、离线、带缓存）
// ───────────────────────────────────────────────────────────────────────────

fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// pyengine setup marker 的候选路径。
///
/// 必须与侧车实际写入位置一致，否则会出现「装好了仍报未安装」的假阴性：
/// - 侧车由 Rust 以 `OPENSQUILLA_HOME=<data_dir>/pyengine-home` 启动（`pyengine/sidecar.rs`），
///   未设 `OPENSQUILLA_PROFILE` → 默认 profile `default`
///   → 状态根 = `<data_dir>/pyengine-home/default`（`opensquilla.paths.profile_home`）；
/// - token 落盘失败时侧车会降级到 `<temp>/marguerite-pyhome`；
/// - CLI / 非桌面模式 = `$HOME/.opensquilla`；
/// - `OPENSQUILLA_STATE_DIR` 优先级最高（显式覆盖）。
pub fn marker_candidates() -> Vec<PathBuf> {
    fn push_marker(out: &mut Vec<PathBuf>, root: &Path) {
        out.push(root.join("sandbox").join("setup_marker.json"));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("OPENSQUILLA_STATE_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() {
            push_marker(&mut out, &dir);
        }
    }
    // 桌面端：侧车的 pyengine-home（含 profile 子目录与降级目录）。
    let py_home = crate::persistence::config::Config::data_dir().join("pyengine-home");
    for root in [py_home, std::env::temp_dir().join("marguerite-pyhome")] {
        push_marker(&mut out, &root.join("default"));
        push_marker(&mut out, &root);
    }
    // 进程环境里显式给了 OPENSQUILLA_HOME（CLI / 排障直接跑侧车）。
    if let Some(root) = std::env::var_os("OPENSQUILLA_HOME") {
        let root = PathBuf::from(root);
        if !root.as_os_str().is_empty() {
            push_marker(&mut out, &root.join("default"));
            push_marker(&mut out, &root);
        }
    }
    // CLI 默认 `$HOME/.opensquilla`。
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    if let Some(home) = &home {
        push_marker(&mut out, &home.join(".opensquilla"));
    }
    // Desktop(Electron) 遗留目录。
    if let Some(appdata) = std::env::var_os("APPDATA") {
        push_marker(
            &mut out,
            &PathBuf::from(appdata)
                .join("@opensquilla")
                .join("desktop-electron")
                .join("opensquilla"),
        );
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// 读一个 marker 文件（只读；解析失败也返回 `found=true` + error）。
pub fn probe_marker_file(path: &Path) -> MarkerProbe {
    if !path.is_file() {
        return MarkerProbe {
            path: Some(path.to_path_buf()),
            ..Default::default()
        };
    }
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) => {
            return MarkerProbe {
                path: Some(path.to_path_buf()),
                found: true,
                error: Some(format!("读取失败: {e}")),
                ..Default::default()
            };
        }
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return MarkerProbe {
                path: Some(path.to_path_buf()),
                found: true,
                error: Some(format!("JSON 解析失败: {e}")),
                ..Default::default()
            };
        }
    };
    let version = parsed.get("setupVersion").and_then(Value::as_u64);
    let has_network = parsed
        .get("network")
        .map(|n| {
            n.get("offlineUserSid")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
                && n.get("allowedProxyPorts").is_some_and(Value::is_array)
        })
        .unwrap_or(false);
    let offline_username = parsed
        .get("network")
        .and_then(|n| n.get("offlineUsername"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    MarkerProbe {
        path: Some(path.to_path_buf()),
        found: true,
        setup_version: version,
        has_network,
        storage_dirs_present: storage_dirs_present(path),
        offline_account_present: None,
        offline_username,
        error: None,
    }
}

/// 取第一个存在的 marker；都不存在时返回最后一个候选（便于展示路径）。
pub fn probe_marker(candidates: &[PathBuf]) -> MarkerProbe {
    for c in candidates {
        if c.is_file() {
            return probe_marker_file(c);
        }
    }
    MarkerProbe {
        path: candidates.first().cloned(),
        ..Default::default()
    }
}

/// 在 PATH 里找可执行文件（不执行它；离线、无副作用）。
pub fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn docker_cli_present() -> bool {
    if std::env::var_os("DOCKER_HOST").is_some() {
        return true;
    }
    let names: &[&str] = if cfg!(windows) {
        &["docker.exe"]
    } else {
        &["docker"]
    };
    find_on_path(names).is_some()
}

/// 运行一个短命令并限时；超时即杀进程（只在探测路径使用）。
fn run_capture(program: &Path, args: &[&str], timeout: Duration) -> Option<(i32, String)> {
    use std::process::{Command, Stdio};

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut buf = Vec::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = out.read_to_end(&mut buf);
                }
                return Some((status.code().unwrap_or(-1), decode_console(&buf)));
            }
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(SANDBOX_POLL_MS));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(_) => return None,
        }
    }
}

/// Windows 控制台程序（`wsl.exe`）重定向时输出 UTF-16LE；其他情况按 UTF-8 解。
fn decode_console(bytes: &[u8]) -> String {
    if bytes.len() >= 4 {
        let zeros_at_odd = bytes
            .iter()
            .skip(1)
            .step_by(2)
            .take(bytes.len().min(64) / 2)
            .filter(|b| **b == 0)
            .count();
        let half = bytes.len().min(64) / 2;
        if half > 4 && zeros_at_odd * 2 > half {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units).replace('\0', "");
        }
    }
    String::from_utf8_lossy(bytes).replace('\0', "")
}

const WSL_CACHE_TTL: Duration = Duration::from_secs(60);
static WSL_CACHE: OnceLock<Mutex<Option<(Instant, WslProbe)>>> = OnceLock::new();

/// 探测 WSL（`wsl --status` 退出码是权威事实：50 = 可选功能未启用）。
pub fn probe_wsl(refresh: bool) -> WslProbe {
    let cache = WSL_CACHE.get_or_init(|| Mutex::new(None));
    if !refresh {
        if let Ok(guard) = cache.lock() {
            if let Some((at, probe)) = guard.as_ref() {
                if at.elapsed() < WSL_CACHE_TTL {
                    return probe.clone();
                }
            }
        }
    }
    let probe = probe_wsl_uncached();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), probe.clone()));
    }
    probe
}

fn probe_wsl_uncached() -> WslProbe {
    if !cfg!(windows) {
        return WslProbe {
            cli_present: false,
            detail: format!("{} 平台不使用 WSL", platform_name()),
            ..Default::default()
        };
    }
    let Some(exe) = find_on_path(&["wsl.exe"]).or_else(|| {
        let system32 = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .map(|p| p.join("System32").join("wsl.exe"));
        system32.filter(|p| p.is_file())
    }) else {
        return WslProbe {
            cli_present: false,
            detail: "未找到 wsl.exe".to_string(),
            ..Default::default()
        };
    };
    let Some((exit, _out)) = run_capture(
        &exe,
        &["--status"],
        Duration::from_secs(SANDBOX_CMD_TIMEOUT_SECS),
    ) else {
        return WslProbe {
            cli_present: true,
            status_exit: None,
            detail: "wsl --status 超过 3s 未返回（结果记为 unknown，不猜）".to_string(),
            ..Default::default()
        };
    };
    let mut probe = WslProbe {
        cli_present: true,
        status_exit: Some(exit),
        detail: match exit {
            0 => "WSL 可选功能已启用".to_string(),
            50 => "WSL 可选功能未启用（启用需要管理员权限，且通常要重启）".to_string(),
            _ => format!("wsl --status 退出码 {exit}（未知状态，按 unknown 处理）"),
        },
        ..Default::default()
    };
    if exit == 0 {
        if let Some((_, out)) = run_capture(
            &exe,
            &["-l", "-q"],
            Duration::from_secs(SANDBOX_CMD_TIMEOUT_SECS),
        ) {
            probe.distros = Some(out.lines().map(str::trim).filter(|l| !l.is_empty()).count());
        }
    }
    probe
}

/// 随包资源根候选目录。
pub fn resource_root_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os("MARGUERITE_RESOURCES_DIR") {
        out.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("resources"));
            if cfg!(target_os = "macos") {
                if let Some(contents) = dir.parent() {
                    out.push(contents.join("Resources"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("resources"));
    }
    out
}

/// 包内清单路径：`<root>/sandbox/runtime-manifest.json`。
pub fn manifest_path_in(root: &Path) -> PathBuf {
    root.join("sandbox").join("runtime-manifest.json")
}

/// 探测随包资产（只校验存在性与字节数；sha256 由 `verify=true` 时校验）。
pub fn probe_bundled_assets(verify_hashes: bool) -> BundledAssets {
    probe_bundled_assets_in(&resource_root_candidates(), verify_hashes)
}

/// 同上，但资源根由调用方给定（单测注入用）。
pub fn probe_bundled_assets_in(candidates: &[PathBuf], verify_hashes: bool) -> BundledAssets {
    let Some((root, manifest)) = candidates
        .iter()
        .map(|r| (r.clone(), manifest_path_in(r)))
        .find(|(_, m)| m.is_file())
    else {
        return BundledAssets {
            root: candidates.first().cloned(),
            ..Default::default()
        };
    };
    let raw = match std::fs::read_to_string(&manifest) {
        Ok(raw) => raw,
        Err(e) => {
            return BundledAssets {
                root: Some(root),
                manifest: Some(manifest),
                problem: Some(format!("清单不可读: {e}")),
                ..Default::default()
            };
        }
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return BundledAssets {
                root: Some(root),
                manifest: Some(manifest),
                problem: Some(format!("清单 JSON 解析失败: {e}")),
                ..Default::default()
            };
        }
    };
    let Some(items) = parsed.get("artifacts").and_then(Value::as_array) else {
        return BundledAssets {
            root: Some(root),
            manifest: Some(manifest),
            problem: Some("清单缺少 artifacts 数组".to_string()),
            ..Default::default()
        };
    };
    let mut artifacts = Vec::new();
    let mut problem = None;
    for item in items {
        let kind = item
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let Some(file) = item.get("file").and_then(Value::as_str) else {
            problem = Some(format!("资产 {kind} 缺少 file 字段"));
            continue;
        };
        let declared = item.get("bytes").and_then(Value::as_u64);
        let path = root.join(file);
        let actual = std::fs::metadata(&path).ok().map(|m| m.len());
        if actual.is_none() {
            problem = Some(format!("资产缺失: {file}"));
        } else if let (Some(declared), Some(actual)) = (declared, actual) {
            if declared != actual {
                problem = Some(format!(
                    "资产字节数不符: {file} 声明 {declared} 实际 {actual}"
                ));
            }
        }
        if verify_hashes {
            if let Some(expected) = item.get("sha256").and_then(Value::as_str) {
                match hash_file(&path) {
                    Some(actual_sha) if actual_sha.eq_ignore_ascii_case(expected) => {}
                    Some(actual_sha) => {
                        problem = Some(format!(
                            "资产 sha256 不符: {file} 声明 {expected} 实际 {actual_sha}"
                        ));
                    }
                    None => problem = Some(format!("资产不可读，无法校验 sha256: {file}")),
                }
            }
        }
        artifacts.push(BundledArtifact {
            kind,
            file: file.to_string(),
            bytes: declared,
            actual_bytes: actual,
        });
    }
    BundledAssets {
        root: Some(root),
        manifest: Some(manifest),
        artifacts,
        problem,
    }
}

fn hash_file(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

// ───────────────────────────────────────────────────────────────────────────
// 分类（纯函数，便于单测）
// ───────────────────────────────────────────────────────────────────────────

/// 依据探测事实给出状态。**不猜**：缺少证据一律按不可用/未安装处理。
pub fn classify(
    platform: &str,
    marker: MarkerProbe,
    wsl: WslProbe,
    docker_cli: bool,
    bundled: BundledAssets,
) -> RuntimeProbe {
    let mut remediation = Vec::new();
    if platform != "windows" {
        return RuntimeProbe {
            platform: platform.to_string(),
            state: RuntimeState::CannotInstall,
            runtime: IsolationRuntime::None,
            message: format!(
                "本构建只在 Windows 上内置了 OS 级隔离探测；{platform} 走侧车后端，Rust 引擎无法验证"
            ),
            detail: "Rust exec 路径没有 Job Object / sandbox-exec 绑定（见 docs/design/2026-11-11-sandbox-runtime-zero-download.md）".to_string(),
            requires_admin: false,
            retryable: false,
            restart_required: false,
            download_required: false,
            verified_by: "none",
            marker,
            wsl,
            docker_cli,
            bundled,
            remediation,
        };
    }

    if marker.is_ready() {
        // marker 齐全还不够：存储目录与离线账户是本机真实副作用，必须一并复核，
        // 否则「半装」会被报成 ready（实测曾发生）。
        let gaps = marker.evidence_gaps();
        if !gaps.is_empty() {
            remediation
                .push("在「设置 → 沙箱」点「重试安装」以补齐存储目录 / 重建离线账户".to_string());
            return RuntimeProbe {
                platform: platform.to_string(),
                state: RuntimeState::Broken,
                runtime: IsolationRuntime::None,
                message: "沙箱装坏了：setup marker 齐全，但本机缺少安装应产生的副作用".to_string(),
                detail: format!("判定依据：{}", gaps.join("；")),
                requires_admin: true,
                retryable: true,
                restart_required: false,
                download_required: false,
                verified_by: "none",
                marker,
                wsl,
                docker_cli,
                bundled,
                remediation,
            };
        }
        // 账户存在性可能探测不到（非 Windows 构建或 net.exe 不可用）：此时如实写明「未复核」，
        // 不把「没查」说成「查过且通过」。
        let identity_note = if marker.offline_account_present.is_some() {
            "已复核离线账户存在（net user）"
        } else {
            "离线账户存在性未复核（net.exe 不可用）"
        };
        return RuntimeProbe {
            platform: platform.to_string(),
            state: RuntimeState::Ready,
            runtime: IsolationRuntime::WindowsNative,
            message: "Windows 原生安全沙箱已就绪（离线账户 + 防火墙/WFP 网络边界 + 文件 ACL）"
                .to_string(),
            detail: format!(
                "setup marker 校验通过（setupVersion={}，network 段齐全）：{}；\
                 已复核存储目录齐全（sandbox / sandbox-secrets / sandbox-bin），{}；\
                 防火墙/WFP 的即时复核由侧车 sandbox.setup.status 提供",
                SETUP_MARKER_VERSION,
                marker
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "<unknown>".to_string()),
                identity_note
            ),
            requires_admin: false,
            retryable: false,
            restart_required: false,
            download_required: false,
            verified_by: "pyengine-marker",
            marker,
            wsl,
            docker_cli,
            bundled,
            remediation,
        };
    }

    if marker.found {
        let mut reasons = Vec::new();
        match marker.setup_version {
            Some(v) if v == SETUP_MARKER_VERSION => {}
            Some(v) => reasons.push(format!("setupVersion={v}（期望 {SETUP_MARKER_VERSION}）")),
            None => reasons.push("setupVersion 缺失或不是整数".to_string()),
        }
        if !marker.has_network {
            reasons.push("network 段缺失（防火墙/WFP 未落地）".to_string());
        }
        if let Some(err) = marker.error.as_ref() {
            reasons.push(err.clone());
        }
        remediation.push("在「设置 → 沙箱」点「重试安装」以重建离线账户与网络边界".to_string());
        remediation.push(
            "若反复失败，先删除 sandbox/setup_marker.json 再重试（旧标记会被自动判定为装坏了）"
                .to_string(),
        );
        return RuntimeProbe {
            platform: platform.to_string(),
            state: RuntimeState::Broken,
            runtime: IsolationRuntime::None,
            message: "沙箱装坏了：本机存在 setup marker，但内容不完整或版本不符".to_string(),
            detail: format!("判定依据：{}", reasons.join("；")),
            requires_admin: true,
            retryable: true,
            restart_required: false,
            download_required: false,
            verified_by: "none",
            marker,
            wsl,
            docker_cli,
            bundled,
            remediation,
        };
    }

    // 未安装：本机有能力装（Windows 原生链由侧车提供）。
    remediation.push("在「设置 → 沙箱」点「重试安装」，在弹出的 UAC 里允许一次提权".to_string());
    remediation.push(
        "安装会创建离线本地账户、防火墙/WFP 规则与文件 ACL；不需要联网、不需要重启".to_string(),
    );
    let mut detail_parts = vec![
        "marker 不存在：尚未完成一次性初始化".to_string(),
        "安装内容：离线本地账户 + 防火墙/WFP 网络边界 + 工作区 ACL（pyengine windows_default）"
            .to_string(),
        format!("wsl：{}", wsl.detail),
        format!(
            "docker CLI：{}",
            if docker_cli { "已找到" } else { "未找到" }
        ),
    ];
    let mut restart_required = false;
    if !bundled.is_empty() {
        detail_parts.push(format!(
            "包内资产：{} 项，allPresent={}（资产存在 ≠ 已导入）",
            bundled.artifacts.len(),
            bundled.all_present()
        ));
        if bundled.all_present() && wsl.feature_enabled() == Some(false) {
            detail_parts.push(
                "包内已带 WSL rootfs，但 Windows 可选功能未启用：启用需要管理员权限并重启"
                    .to_string(),
            );
            restart_required = true;
        }
    }
    RuntimeProbe {
        platform: platform.to_string(),
        state: RuntimeState::NotInstalled,
        runtime: IsolationRuntime::None,
        message: if restart_required {
            "安全沙箱未安装：包内已带 WSL rootfs，但 Windows 可选功能未启用（需要管理员权限并重启一次）"
                .to_string()
        } else {
            "安全沙箱未安装：本机可用「Windows 原生隔离」完成安装，无需下载任何运行时、无需重启"
                .to_string()
        },
        detail: detail_parts.join("；"),
        requires_admin: true,
        retryable: true,
        restart_required,
        download_required: false,
        verified_by: "none",
        marker,
        wsl,
        docker_cli,
        bundled,
        remediation,
    }
}

/// 真实环境探测入口（`refresh` 绕过 WSL/资产哈希缓存）。
pub fn probe(refresh: bool) -> RuntimeProbe {
    let mut marker = probe_marker(&marker_candidates());
    // marker 可读时才复核离线账户（避免对损坏 marker 里的脏名字跑命令）。
    if marker.found && marker.error.is_none() {
        if let Some(name) = marker.offline_username.clone() {
            marker.offline_account_present = probe_offline_account(&name);
        }
    }
    let wsl = probe_wsl(refresh);
    let docker_cli = docker_cli_present();
    let bundled = probe_bundled_assets(refresh);
    classify(platform_name(), marker, wsl, docker_cli, bundled)
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 沙箱命令的超时（秒）与轮询间隔（毫秒）。
const SANDBOX_CMD_TIMEOUT_SECS: u64 = 3;
const SANDBOX_POLL_MS: u64 = 20;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 按 pyengine 的真实布局建 marker：`<root>/sandbox/setup_marker.json`
    /// + 兄弟目录 `sandbox-secrets` / `sandbox-bin`（安装完成应产生的副作用）。
    fn temp_marker(name: &str, body: &Value) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mgt-rt-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sandbox")).unwrap();
        std::fs::create_dir_all(root.join("sandbox-secrets")).unwrap();
        std::fs::create_dir_all(root.join("sandbox-bin")).unwrap();
        let path = root.join("sandbox").join("setup_marker.json");
        std::fs::write(&path, serde_json::to_vec_pretty(body).unwrap()).unwrap();
        path
    }

    fn ready_body() -> Value {
        json!({
            "setupVersion": 2,
            "network": {
                "offlineUserSid": "S-1-5-21-1-2-3-1001",
                "allowedProxyPorts": [18790],
                "allowLocalBinding": false,
                "firewallRuleVersion": 1,
                "wfpRuleVersion": 1
            }
        })
    }

    #[test]
    fn marker_absent_is_not_installed_and_needs_no_download() {
        let probe = classify(
            "windows",
            MarkerProbe::default(),
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::NotInstalled);
        assert_eq!(probe.state.setup_state(), "not_setup");
        assert!(probe.requires_admin);
        assert!(probe.retryable);
        assert!(!probe.download_required, "本路线不允许二次下载");
        assert!(
            probe.message.contains("无需重启") && !probe.restart_required,
            "默认路线不要求重启: {}",
            probe.message
        );
    }

    #[test]
    fn valid_marker_is_ready_only_with_network_section() {
        let path = temp_marker("ready", &ready_body());
        let marker = probe_marker_file(&path);
        assert!(marker.is_ready(), "{marker:?}");
        let probe = classify(
            "windows",
            marker,
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Ready);
        assert_eq!(probe.runtime, IsolationRuntime::WindowsNative);
        assert_eq!(probe.verified_by, "pyengine-marker");
        assert!(!probe.requires_admin);
        assert!(!probe.download_required);
    }

    /// 反例（本轮端到端实测抓到）：marker 齐全但存储目录没建 = 半装，必须 broken。
    /// 不能只看 marker 就报 ready，否则前端会显示「已就绪」而 pyengine 实际装失败。
    #[test]
    fn marker_ready_but_storage_dirs_missing_is_broken() {
        let path = temp_marker("halfinstall", &ready_body());
        let root = path.parent().unwrap().parent().unwrap().to_path_buf();
        std::fs::remove_dir_all(root.join("sandbox-secrets")).unwrap();
        std::fs::remove_dir_all(root.join("sandbox-bin")).unwrap();
        let marker = probe_marker_file(&path);
        assert!(marker.is_ready(), "marker 本身仍是合法的: {marker:?}");
        assert!(!marker.storage_dirs_present);
        let probe = classify(
            "windows",
            marker,
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Broken);
        assert_eq!(probe.state.setup_state(), "failed");
        assert!(probe.detail.contains("存储目录"), "{}", probe.detail);
        assert!(probe.retryable);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 反例：账户被删但 marker 还在 → 装坏了（不能报 ready）。
    #[test]
    fn marker_ready_but_offline_account_missing_is_broken() {
        let path = temp_marker("noaccount", &ready_body());
        let mut marker = probe_marker_file(&path);
        marker.offline_account_present = Some(false);
        let probe = classify(
            "windows",
            marker,
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Broken);
        assert!(probe.detail.contains("离线本地账户"), "{}", probe.detail);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn marker_without_network_is_broken_not_ready() {
        let path = temp_marker(
            "nonet",
            &json!({"setupVersion": 2, "network": {"offlineUserSid": ""}}),
        );
        let marker = probe_marker_file(&path);
        assert!(marker.found);
        assert!(!marker.is_ready());
        let probe = classify(
            "windows",
            marker,
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Broken);
        assert_eq!(probe.state.setup_state(), "failed");
        assert!(probe.detail.contains("network"));
        assert!(probe.retryable);
    }

    #[test]
    fn old_marker_version_is_broken() {
        let path = temp_marker(
            "oldver",
            &json!({"setupVersion": 1, "network": ready_body()["network"].clone()}),
        );
        let probe = classify(
            "windows",
            probe_marker_file(&path),
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Broken);
        assert!(probe.detail.contains("setupVersion=1"));
    }

    #[test]
    fn corrupt_marker_json_is_broken_with_reason() {
        let dir = std::env::temp_dir().join(format!("mgt-rt-corrupt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("setup_marker.json");
        std::fs::write(&path, b"{not-json").unwrap();
        let marker = probe_marker_file(&path);
        assert!(marker.found);
        assert!(marker.error.is_some());
        let probe = classify(
            "windows",
            marker,
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::Broken);
    }

    #[test]
    fn non_windows_is_cannot_install_and_not_retryable() {
        let probe = classify(
            "linux",
            MarkerProbe::default(),
            WslProbe::default(),
            false,
            BundledAssets::default(),
        );
        assert_eq!(probe.state, RuntimeState::CannotInstall);
        assert_eq!(probe.state.setup_state(), "unavailable");
        assert!(!probe.retryable);
        assert!(!probe.download_required);
    }

    #[test]
    fn wsl_exit_50_maps_to_feature_disabled() {
        let wsl = WslProbe {
            cli_present: true,
            status_exit: Some(50),
            ..Default::default()
        };
        assert_eq!(wsl.feature_enabled(), Some(false));
        let unknown = WslProbe {
            cli_present: true,
            status_exit: None,
            ..Default::default()
        };
        assert_eq!(unknown.feature_enabled(), None, "探测失败必须是 unknown");
    }

    #[test]
    fn bundled_assets_missing_file_is_reported_not_silent() {
        let root = std::env::temp_dir().join(format!("mgt-rt-assets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sandbox")).unwrap();
        std::fs::write(
            root.join("sandbox").join("runtime-manifest.json"),
            serde_json::to_vec_pretty(&json!({
                "version": 1,
                "artifacts": [
                    {"kind": "wsl-rootfs", "file": "sandbox/wsl/rootfs.tar", "bytes": 10}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let manifest = root.join("sandbox").join("runtime-manifest.json");
        assert!(manifest.is_file());
        // 注入资源根，验证"资产缺失必须被报出"（不依赖进程级资源根）。
        let assets = probe_bundled_assets_in(std::slice::from_ref(&root), false);
        assert_eq!(assets.artifacts.len(), 1);
        assert!(!assets.all_present(), "缺失资产不得被当成 allPresent");
        assert!(
            assets
                .problem
                .as_deref()
                .unwrap_or_default()
                .contains("资产缺失"),
            "{:?}",
            assets.problem
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
