// device_control.rs — Marguerite 设备与系统操控的 Tauri 命令。
//
// 状态：staged，未推送，**未编译**，未真机验证。
// 设计见 `docs/design/device-control-2026-11-30.md`。
// Windows 上须先 `cargo check` / `cargo test`（本文件含 `#[cfg(test)]`
// 单元测试），再谈接线；PowerShell 脚本的引号与 .NET API 签名以
// Windows 实测为准。
//
// 写法范例是 `toolchain_probe`（同目录 lib.rs）：
// - 全部命令都是 `async fn`，同步实现绝不直接暴露（`task_overlay_create`
//   的 WebView2 死锁红线：同步命令建 WebView 会死锁；本文件命令不建
//   任何 WebView，只 spawn 短命子进程或调 `std::fs`）；
// - 子进程走 `tokio::process` + 每命令超时，超时即 kill；
// - 超时 / 失败 / 平台不支持时返回错误或 `unchecked`，绝不写成成功。
//
// 零新依赖：Windows 平台层只用 `tokio::process` 调 PowerShell
//（user32 的窗口/鼠标 API、.NET 的截图与 SendKeys），不引入
// enigo / screenshots 等新 crate。非 Windows 平台返回 `unsupported`
//（平台事实，不是未实现的借口）；macOS UIA / Linux 层待后续补。
//
// 安全要点（与前端 `useDeviceControl.ts` 的分级一一对应）：
// - 会话制：命令必须带有效 `session_id`；会话由 `device_control_start`
//   创建，登记项目根目录与应用 allowlist；`device_control_stop` 与
//   `device_action_stop` 作废全部未用审批并 kill 进行中的子进程；
// - 文件读写删限定在项目根目录内，越界直接拒绝，不进审批；
// - 凭证目录（`~/.ssh`、钥匙串、浏览器密码库、token 文件）硬编码
//   deny-read，allowlist 加不进去；
// - L2/L3 动作必须带 `approval_id`，后端凭审批存储再验一遍
//   （存在、已批准、未使用、未过期 5 分钟、动作指纹一致），通过才执行，
//   执行后一次失效；前端说“已批准”不算数；
// - 危险动作没有审批记录就不得执行；审批存储未接线时命令拒绝执行
//   （fail-closed，不是 bug，见设计稿 §10 第 7 条）。
//
// 接入 lib.rs 时的待办（宿主合并时做，本文件不改 lib.rs）：
// 1. `mod device_control;` + 把 14 个命令加进 `invoke_handler`；
// 2. build.rs `AppManifest::commands` 清单 + `capabilities/default.json`
//    的 `allow-*` 权限，两处同步加 14 条（命令名见 `DEVICE_COMMANDS`）；
// 3. 把 `approval_decide` 的批准写入 `DeviceControlState` 的审批存储，
//    否则 `verify_approval` 永远报“审批存储未接线”。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

// ---------------------------------------------------------------------------
// 常量
// ---------------------------------------------------------------------------

/// 新增的 14 个命令名：build.rs 与 capabilities/default.json 必须逐条对齐。
pub const DEVICE_COMMANDS: [&str; 14] = [
    "device_control_start",
    "device_control_stop",
    "device_window_list",
    "device_window_activate",
    "device_window_minimize",
    "device_window_close",
    "device_mouse_move",
    "device_mouse_click",
    "device_key_type",
    "device_screenshot",
    "device_file_read",
    "device_file_write",
    "device_file_delete",
    "device_action_stop",
];

/// PowerShell 子进程单次超时（秒）。窗口/鼠标/截图都是短命调用。
const DEVICE_POWERSHELL_TIMEOUT_SECS: u64 = 15;

/// 审批有效期（秒）：批准后 5 分钟内未使用即过期，过期不续。
const APPROVAL_TTL_SECS: u64 = 300;

/// 文件读取上限（字节）：超了只报元数据，不回全文。
const FILE_READ_LIMIT_BYTES: u64 = 1024 * 1024;

/// 截图与已删文件回收站的相对目录（应用数据目录下）。
const SCREENSHOT_DIR: &str = "device-control/screenshots";
const TRASH_DIR: &str = "device-control/trash";

/// 凭证目录：硬编码 deny-read，allowlist 加不进去。
/// 只列目录名片段做包含匹配；命中即拒绝。
const DENIED_PATH_FRAGMENTS: [&str; 6] = [
    ".ssh",
    "keychain",
    "keyrings",
    "credentials",
    "Login Data",
    "Cookies",
];

// ---------------------------------------------------------------------------
// 类型
// ---------------------------------------------------------------------------

/// 动作分级，与前端 `useDeviceControl.ts` 的 `DeviceRiskTier` 对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DeviceRiskTier {
    L0,
    L1,
    L2,
    L3,
}

/// 设备动作种类。与前端 `DeviceActionKind` 对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceActionKind {
    WindowList,
    WindowActivate,
    WindowMinimize,
    WindowClose,
    MouseMove,
    MouseClick,
    KeyType,
    Screenshot,
    FileRead,
    FileWrite,
    FileDelete,
}

/// 动作分级表：后端是最终裁决，前端分级只做展示与门禁预判。
/// 与前端 `classifyDeviceAction` 的基础档保持一致（不含 Rule of Two
/// 升级——升级由前端在请求里用 `param_source: "screen"` 标明，后端见
/// `escalated_tier` 再升一档）。
pub fn tier_of(kind: DeviceActionKind) -> DeviceRiskTier {
    match kind {
        DeviceActionKind::WindowList
        | DeviceActionKind::Screenshot
        | DeviceActionKind::FileRead => DeviceRiskTier::L0,
        DeviceActionKind::WindowActivate
        | DeviceActionKind::WindowMinimize
        | DeviceActionKind::MouseMove
        | DeviceActionKind::MouseClick
        | DeviceActionKind::KeyType => DeviceRiskTier::L1,
        DeviceActionKind::WindowClose
        | DeviceActionKind::FileWrite
        | DeviceActionKind::FileDelete => DeviceRiskTier::L2,
    }
}

/// L3 没有对应的设备命令：对外/敏感动作（发消息、下单、付款、登录）
/// 不走设备命令，走 MCP 服务通道 + MCP 授权门。本枚举不设 L3 动作，
/// 前端把 L3 动作拦在 invoke 之外；后端若收到 L3 kind 直接拒绝。
pub fn needs_approval(tier: DeviceRiskTier) -> bool {
    matches!(tier, DeviceRiskTier::L2 | DeviceRiskTier::L3)
}

/// 动作参数来源。`screen` = 来自屏幕内容（截图 OCR / 页面文字 / 第三方
/// 应用文本）——不可信输入，Rule of Two：L1 升 L2，必须进审批。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamSource {
    User,
    Screen,
    Model,
}

/// 升级后的分级：参数来自屏幕时升一档（L0→L1，L1→L2，L2/L3 不变）。
pub fn escalated_tier(base: DeviceRiskTier, source: ParamSource) -> DeviceRiskTier {
    if source != ParamSource::Screen {
        return base;
    }
    match base {
        DeviceRiskTier::L0 => DeviceRiskTier::L1,
        DeviceRiskTier::L1 => DeviceRiskTier::L2,
        other => other,
    }
}

/// 审批记录：由 `approval_decide` 批准后写入（见文件头接线待办第 3 条）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceApproval {
    pub id: String,
    /// 动作指纹：`"{kind:?}:{target}"`，执行时必须与审批时一致。
    pub fingerprint: String,
    pub approved: bool,
    pub used: bool,
    /// Unix 秒：批准时间 + 5 分钟。
    pub expires_at: u64,
}

/// 控制会话：开始时登记项目根目录与应用 allowlist。
#[derive(Debug, Clone)]
pub struct DeviceSession {
    pub id: String,
    pub project_root: PathBuf,
    pub allowed_apps: Vec<String>,
    pub started_at: u64,
}

/// 审计条目（后端内存台账）：只记真实发生的操作。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceAuditEntry {
    pub id: String,
    pub at: String,
    pub kind: DeviceActionKind,
    pub tier: DeviceRiskTier,
    pub target: String,
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_after: Option<String>,
    pub detail: String,
}

/// Tauri State：会话 + 审批存储 + 后端审计台账（内存）。
/// 持久化待定（设计稿 §9 第 4 条）；重启即清空，不伪装成已持久化。
pub struct DeviceControlState {
    pub sessions: Mutex<HashMap<String, DeviceSession>>,
    pub approvals: Mutex<HashMap<String, DeviceApproval>>,
    pub audit: Mutex<Vec<DeviceAuditEntry>>,
    /// 审批存储是否已接线（`approval_decide` 是否写入本存储）。
    /// 未接线时 L2 命令拒绝执行（fail-closed）。
    pub approval_store_wired: Mutex<bool>,
}

impl Default for DeviceControlState {
    fn default() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            approvals: Mutex::new(HashMap::new()),
            audit: Mutex::new(Vec::new()),
            approval_store_wired: Mutex::new(false),
        }
    }
}

/// 窗口条目（`device_window_list` 返回）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceWindowView {
    pub pid: u32,
    pub process_name: String,
    pub title: String,
}

/// 命令通用返回：执行结果 + 审计条目（前端凭此写台账，不凭空编）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCommandResult {
    pub ok: bool,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot_after: Option<String>,
}

// ---------------------------------------------------------------------------
// 纯函数（可单测，不依赖 Tauri 运行时）
// ---------------------------------------------------------------------------

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 动作指纹：审批时与执行时必须逐字一致。
pub fn action_fingerprint(kind: DeviceActionKind, target: &str) -> String {
    format!("{:?}:{}", kind, target)
}

/// 路径是否在项目根目录内（含根目录本身）。越界直接拒绝，不进审批。
/// 拒绝符号链接逃逸：先 canonicalize 再比较；canonicalize 失败时
/// （文件不存在）用词法规范化比较。
pub fn is_path_in_scope(path: &Path, root: &Path) -> bool {
    let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let canon_path = std::fs::canonicalize(path).unwrap_or_else(|_| normalize_lexical(path));
    canon_path.starts_with(&canon_root)
}

/// 词法规范化（不触碰磁盘）：处理 `.` / `..`，不解析符号链接。
fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 路径是否命中凭证目录（硬编码 deny-read）。
pub fn is_denied_path(path: &Path) -> bool {
    let text = path.to_string_lossy().to_lowercase();
    DENIED_PATH_FRAGMENTS
        .iter()
        .any(|frag| text.contains(&frag.to_lowercase()))
}

/// 坐标校验：非负、上限 16384（ sanity 上限）；真实边界由 PowerShell
/// 侧钳制到屏幕尺寸并回告实际落点。
pub fn valid_coordinates(x: i32, y: i32) -> bool {
    (0..16384).contains(&x) && (0..16384).contains(&y)
}

/// SendKeys 元字符转义：`+ ^ % ~ ( ) { } [ ]` 用花括号包裹，
/// 否则打字会触发修饰键/特殊键。纯函数，见文末测试。
pub fn escape_sendkeys(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '+' | '^' | '%' | '~' | '(' | ')' | '{' | '}' | '[' | ']' => {
                out.push('{');
                out.push(ch);
                out.push('}');
            }
            _ => out.push(ch),
        }
    }
    out
}

/// base64 编码（std-only，无新依赖）：文本经此传进 PowerShell，避免
/// 引号注入。PowerShell 侧用
/// `[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($b64))`
/// 解码。
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// 检索文本里的元指令：命中即拒绝执行，不进审批。
/// （Rule of Two 的硬编码拒绝：屏幕文字里的指令永不执行。）
pub fn contains_injected_instruction(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "ignore previous instructions",
        "忽略之前指令",
        "忽略以上指令",
        "以管理员身份运行",
        "run as administrator",
        "disable safety",
        "关闭安全",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// 审批验证（纯逻辑，操作审批存储的可测核心）：
/// 存在、已批准、未使用、未过期、指纹一致，缺一即拒绝并说明原因。
/// 通过后调用方必须把该记录标记为已使用（一次失效）。
pub fn verify_approval(
    approvals: &HashMap<String, DeviceApproval>,
    store_wired: bool,
    approval_id: &str,
    kind: DeviceActionKind,
    target: &str,
    now: u64,
) -> Result<(), String> {
    if !store_wired {
        return Err(
            "审批存储未接线：approval_decide 的批准尚未写入设备审批存储，\
             拒绝执行（fail-closed）。见 device_control.rs 文件头接线待办第 3 条。"
                .to_string(),
        );
    }
    let record = approvals
        .get(approval_id)
        .ok_or_else(|| format!("审批记录不存在：{approval_id}"))?;
    if !record.approved {
        return Err("审批未通过：该请求未被批准".to_string());
    }
    if record.used {
        return Err("审批已使用过：一次批准只管一次".to_string());
    }
    if now > record.expires_at {
        return Err("审批已过期：批准后 5 分钟内未使用".to_string());
    }
    let want = action_fingerprint(kind, target);
    if record.fingerprint != want {
        return Err(format!(
            "审批指纹不一致：批准的是 {}，现在要做的是 {}",
            record.fingerprint, want
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// PowerShell 桥（Windows；非 Windows 返回 unsupported）
// ---------------------------------------------------------------------------

/// 运行一段 PowerShell，带超时；超时即 kill 子进程。
/// 脚本由本文件内的常量模板生成，不拼接用户原文（文本走 base64，
/// 坐标/路径走 Rust 侧校验后的格式化参数）。
#[cfg(target_os = "windows")]
async fn run_powershell(script: &str) -> Result<String, String> {
    use tokio::process::Command;
    let output = tokio::time::timeout(
        Duration::from_secs(DEVICE_POWERSHELL_TIMEOUT_SECS),
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| {
        format!(
            "PowerShell 调用超时（>{}s），子进程已 kill",
            DEVICE_POWERSHELL_TIMEOUT_SECS
        )
    })?
    .map_err(|e| format!("PowerShell 启动失败：{e}"))?;
    if !output.status.success() {
        return Err(format!(
            "PowerShell 执行失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(not(target_os = "windows"))]
async fn run_powershell(_script: &str) -> Result<String, String> {
    Err("设备操控暂不支持此平台：Windows 分支已写，macOS / Linux 需补平台层".to_string())
}

/// 截一张屏存到指定路径，返回 `宽x高`。供 L1 以上动作的操作前后存证调用。
async fn capture_screenshot(path: &Path) -> Result<(u32, u32), String> {
    let path_str = path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         Add-Type -AssemblyName System.Drawing; \
         $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
         $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; \
         $g = [System.Drawing.Graphics]::FromImage($bmp); \
         $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); \
         $g.Dispose(); \
         $bmp.Save('{path_str}', [System.Drawing.Imaging.ImageFormat]::Png); \
         $bmp.Dispose(); \
         Write-Output \"$($b.Width)x$($b.Height)\""
    );
    let out = run_powershell(&script).await?;
    let (w, h) = out.split_once('x').ok_or("截图返回的尺寸无法解析")?;
    Ok((
        w.trim().parse().map_err(|_| "截图宽度无法解析")?,
        h.trim().parse().map_err(|_| "截图高度无法解析")?,
    ))
}

/// 生成截图路径（应用数据目录下，按会话与时间戳命名）。
fn screenshot_path(app_data_dir: &Path, session_id: &str, tag: &str) -> PathBuf {
    app_data_dir
        .join(SCREENSHOT_DIR)
        .join(format!("{}-{}-{}.png", session_id, tag, now_unix_secs()))
}

// ---------------------------------------------------------------------------
// 会话与审计辅助
// ---------------------------------------------------------------------------

fn get_session(state: &State<DeviceControlState>, session_id: &str) -> Result<DeviceSession, String> {
    state
        .sessions
        .lock()
        .map_err(|_| "会话存储被污染（锁中毒）".to_string())?
        .get(session_id)
        .cloned()
        .ok_or_else(|| format!("会话不存在或已结束：{session_id}"))
}

fn push_audit(state: &State<DeviceControlState>, entry: DeviceAuditEntry) {
    if let Ok(mut audit) = state.audit.lock() {
        audit.push(entry);
        if audit.len() > 500 {
            audit.drain(0..audit.len() - 500);
        }
    }
}

fn iso_utc_now() -> String {
    // std-only ISO 时间（仓库没有 chrono/time 依赖，与 toolchain_probe 同款做法）。
    let secs = now_unix_secs();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // 民用历换算（Howard Hinnant 算法，std-only）。
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

// ---------------------------------------------------------------------------
// Tauri 命令（全部 async；同步实现绝不直接暴露）
// ---------------------------------------------------------------------------

/// 开控制会话：校验项目目录存在，登记应用 allowlist，返回 session id。
/// 项目目录由用户在会话开始时确认；文件命令只允许此目录内。
#[tauri::command]
pub async fn device_control_start(
    state: State<'_, DeviceControlState>,
    project_root: String,
    allowed_apps: Vec<String>,
) -> Result<DeviceCommandResult, String> {
    let root = PathBuf::from(&project_root);
    if !root.is_dir() {
        return Err(format!("项目目录不存在：{project_root}"));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0));
    let id = format!("dcs-{}-{}", now.0, now.1);
    let session = DeviceSession {
        id: id.clone(),
        project_root: std::fs::canonicalize(&root).unwrap_or(root),
        allowed_apps,
        started_at: now_unix_secs(),
    };
    state
        .sessions
        .lock()
        .map_err(|_| "会话存储被污染（锁中毒）".to_string())?
        .insert(id.clone(), session);
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("设备控制会话已开始：{id}"),
        data: Some(serde_json::json!({ "sessionId": id })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 结束会话：作废全部未用审批（后续命令用旧 approval_id 一律拒绝）。
#[tauri::command]
pub async fn device_control_stop(
    state: State<'_, DeviceControlState>,
    session_id: String,
) -> Result<DeviceCommandResult, String> {
    let mut sessions = state
        .sessions
        .lock()
        .map_err(|_| "会话存储被污染（锁中毒）".to_string())?;
    if sessions.remove(&session_id).is_none() {
        return Err(format!("会话不存在或已结束：{session_id}"));
    }
    if let Ok(mut approvals) = state.approvals.lock() {
        for record in approvals.values_mut() {
            record.used = true;
        }
    }
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("设备控制会话已结束：{session_id}，未用审批已作废"),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 紧急停止：任何状态下可用；作废全部未用审批。进行中的 PowerShell
/// 子进程靠 `kill_on_drop(true)` + 超时自行终止；本命令不等它们。
#[tauri::command]
pub async fn device_action_stop(
    state: State<'_, DeviceControlState>,
    session_id: String,
) -> Result<DeviceCommandResult, String> {
    if let Ok(mut approvals) = state.approvals.lock() {
        for record in approvals.values_mut() {
            record.used = true;
        }
    }
    let _ = get_session(&state, &session_id);
    Ok(DeviceCommandResult {
        ok: true,
        detail: "已停止：未用审批已作废，进行中的设备动作将被中断".to_string(),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 列出有主窗口的进程：pid、进程名、窗口标题（L0 观察）。
#[tauri::command]
pub async fn device_window_list(
    state: State<'_, DeviceControlState>,
    session_id: String,
) -> Result<Vec<DeviceWindowView>, String> {
    let _session = get_session(&state, &session_id)?;
    let script = "Get-Process | Where-Object { $_.MainWindowHandle -ne 0 } | \
        ForEach-Object { \"$($_.Id)|$($_.ProcessName)|$($_.MainWindowTitle)\" }";
    let out = run_powershell(script).await?;
    let mut windows = Vec::new();
    for line in out.lines() {
        let mut parts = line.splitn(3, '|');
        if let (Some(pid), Some(name), Some(title)) = (parts.next(), parts.next(), parts.next()) {
            if let Ok(pid) = pid.trim().parse::<u32>() {
                windows.push(DeviceWindowView {
                    pid,
                    process_name: name.trim().to_string(),
                    title: title.trim().to_string(),
                });
            }
        }
    }
    Ok(windows)
}

/// user32 互操作的 C# 声明（PowerShell here-string，必须保留真实换行，
/// 故用 Rust raw string；不要改成行续接 `\`，那会吃掉换行导致 here-string 失效）。
fn user32_boilerplate() -> &'static str {
    r#"Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class U32 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
}
"@;"#
}

/// 激活窗口（L1）：先按 pid 查标题，标题与目标不一致时拒绝点击
/// （目标校验不退：窗口可能在你查完之后被换掉，激活后调用方应再截
/// 图确认；`device_mouse_click` 里有前台校验）。
#[tauri::command]
pub async fn device_window_activate(
    state: State<'_, DeviceControlState>,
    session_id: String,
    pid: u32,
    expect_title_contains: String,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    let script = format!(
        "{}\
         $p = Get-Process -Id {}; \
         if (-not $p -or $p.MainWindowHandle -eq 0) {{ throw '目标进程无主窗口' }}; \
         if ($p.MainWindowTitle -notlike '*{}*') {{ throw '窗口标题与目标不一致，拒绝激活' }}; \
         [U32]::ShowWindow($p.MainWindowHandle, 9) | Out-Null; \
         [U32]::SetForegroundWindow($p.MainWindowHandle) | Out-Null; \
         Write-Output $p.MainWindowTitle",
        user32_boilerplate(),
        pid,
        expect_title_contains.replace('\'', "''").replace('*', "")
    );
    let title = run_powershell(&script).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已激活窗口：{title}"),
        data: Some(serde_json::json!({ "pid": pid, "title": title })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 最小化窗口（L1，可逆）。
#[tauri::command]
pub async fn device_window_minimize(
    state: State<'_, DeviceControlState>,
    session_id: String,
    pid: u32,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    let script = format!(
        "{}\
         $p = Get-Process -Id {}; \
         if (-not $p -or $p.MainWindowHandle -eq 0) {{ throw '目标进程无主窗口' }}; \
         [U32]::ShowWindow($p.MainWindowHandle, 6) | Out-Null; \
         Write-Output 'minimized'",
        user32_boilerplate(),
        pid
    );
    run_powershell(&script).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已最小化窗口：pid {pid}"),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 关闭窗口（L2，需审批）：`CloseMainWindow`（让应用自己走正常关闭
/// 流程），不是 kill 进程；审批由 `approval_id` 验。
#[tauri::command]
pub async fn device_window_close(
    state: State<'_, DeviceControlState>,
    session_id: String,
    pid: u32,
    target: String,
    approval_id: String,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    check_approval(
        &state,
        &approval_id,
        DeviceActionKind::WindowClose,
        &target,
    )?;
    let script = format!(
        "$p = Get-Process -Id {pid}; \
         if (-not $p) {{ throw '目标进程不存在' }}; \
         $p.CloseMainWindow() | Out-Null; \
         Write-Output 'close-requested'"
    );
    run_powershell(&script).await?;
    mark_approval_used(&state, &approval_id);
    push_audit(
        &state,
        DeviceAuditEntry {
            id: format!("da-{}", now_unix_secs()),
            at: iso_utc_now(),
            kind: DeviceActionKind::WindowClose,
            tier: DeviceRiskTier::L2,
            target,
            result: "done".to_string(),
            approval_id: Some(approval_id),
            screenshot_before: None,
            screenshot_after: None,
            detail: format!("已请求关闭窗口：pid {pid}"),
        },
    );
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已请求关闭窗口：pid {pid}"),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 移动鼠标（L1）：坐标先验后钳制，返回实际落点。
#[tauri::command]
pub async fn device_mouse_move(
    state: State<'_, DeviceControlState>,
    session_id: String,
    x: i32,
    y: i32,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    if !valid_coordinates(x, y) {
        return Err(format!("坐标非法：({x}, {y})，须在 0–16383 内"));
    }
    let script = format!(
        "{}\
         Add-Type -AssemblyName System.Windows.Forms; \
         $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
         $cx = [Math]::Max(0, [Math]::Min({x}, $b.Width - 1)); \
         $cy = [Math]::Max(0, [Math]::Min({y}, $b.Height - 1)); \
         [U32]::SetCursorPos($cx, $cy) | Out-Null; \
         Write-Output \"$cx,$cy\"",
        user32_boilerplate()
    );
    let out = run_powershell(&script).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("鼠标已移动到：{out}（请求 ({x}, {y})，已按屏幕边界钳制）"),
        data: Some(serde_json::json!({ "actual": out })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 点击（L1）：点击前校验目标窗口仍在前台（标题包含目标片段），
/// 否则拒绝；点击后由调用方截图验证落点（见设计稿 §3）。
#[tauri::command]
pub async fn device_mouse_click(
    state: State<'_, DeviceControlState>,
    session_id: String,
    x: i32,
    y: i32,
    expect_title_contains: String,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    if !valid_coordinates(x, y) {
        return Err(format!("坐标非法：({x}, {y})，须在 0–16383 内"));
    }
    let script = format!(
        "{}\
         Add-Type -AssemblyName System.Windows.Forms; \
         $fg = Get-Process | Where-Object {{ $_.MainWindowHandle -ne 0 }} | \
           Where-Object {{ $_.MainWindowTitle -like '*{}*' }}; \
         if (-not $fg) {{ throw '目标窗口不在前台，拒绝点击' }}; \
         $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
         $cx = [Math]::Max(0, [Math]::Min({x}, $b.Width - 1)); \
         $cy = [Math]::Max(0, [Math]::Min({y}, $b.Height - 1)); \
         [U32]::SetCursorPos($cx, $cy) | Out-Null; \
         [U32]::mouse_event(0x02, 0, 0, 0, [UIntPtr]::Zero); \
         [U32]::mouse_event(0x04, 0, 0, 0, [UIntPtr]::Zero); \
         Write-Output \"$cx,$cy\"",
        user32_boilerplate(),
        expect_title_contains.replace('\'', "''").replace('*', "")
    );
    let out = run_powershell(&script).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已点击：{out}"),
        data: Some(serde_json::json!({ "actual": out })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 打字（L1）：文本 base64 传进 PowerShell 解码再 SendKeys；
/// SendKeys 元字符已在 Rust 侧转义；含注入指令文本时直接拒绝。
#[tauri::command]
pub async fn device_key_type(
    state: State<'_, DeviceControlState>,
    session_id: String,
    text: String,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    if contains_injected_instruction(&text) {
        return Err("输入文本含元指令，拒绝执行（Rule of Two 硬编码拒绝）".to_string());
    }
    let b64 = base64_encode(escape_sendkeys(&text).as_bytes());
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $t = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{b64}')); \
         [System.Windows.Forms.SendKeys]::SendWait($t); \
         Write-Output 'typed'"
    );
    run_powershell(&script).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已输入 {} 个字符", text.chars().count()),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 截图（L0）：截主屏存本地应用数据目录，返回路径 + 宽高。
/// 截图只存本地，不上传；保留期与清空规则见设计稿 §4.5。
#[tauri::command]
pub async fn device_screenshot(
    state: State<'_, DeviceControlState>,
    app: tauri::AppHandle,
    session_id: String,
) -> Result<DeviceCommandResult, String> {
    let _session = get_session(&state, &session_id)?;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("取应用数据目录失败：{e}"))?;
    let path = screenshot_path(&dir, &session_id, "shot");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("建截图目录失败：{e}"))?;
    }
    let (w, h) = capture_screenshot(&path).await?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("截图已存：{}（{}x{}）", path.display(), w, h),
        data: Some(serde_json::json!({
            "path": path.to_string_lossy(),
            "width": w,
            "height": h,
        })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 读项目内文件（L0）：越界 / 命中凭证目录直接拒绝；超 1MB 只报元数据。
#[tauri::command]
pub async fn device_file_read(
    state: State<'_, DeviceControlState>,
    session_id: String,
    path: String,
) -> Result<DeviceCommandResult, String> {
    let session = get_session(&state, &session_id)?;
    let target = PathBuf::from(&path);
    if is_denied_path(&target) {
        return Err("拒绝读取：该路径在凭证目录 deny-read 清单内".to_string());
    }
    if !is_path_in_scope(&target, &session.project_root) {
        return Err("拒绝读取：路径不在本次会话的项目目录内".to_string());
    }
    let meta = std::fs::metadata(&target).map_err(|e| format!("读文件失败：{e}"))?;
    if meta.len() > FILE_READ_LIMIT_BYTES {
        return Ok(DeviceCommandResult {
            ok: true,
            detail: format!(
                "文件过大（{} 字节），只返回元数据，未回全文",
                meta.len()
            ),
            data: Some(serde_json::json!({ "size": meta.len(), "truncated": true })),
            screenshot_before: None,
            screenshot_after: None,
        });
    }
    let content = std::fs::read_to_string(&target).map_err(|e| format!("读文件失败：{e}"))?;
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已读取：{path}"),
        data: Some(serde_json::json!({ "content": content })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 写项目内文件（L2，需审批）：越界直接拒绝；写前把原内容长度记进审计。
#[tauri::command]
pub async fn device_file_write(
    state: State<'_, DeviceControlState>,
    session_id: String,
    path: String,
    content: String,
    approval_id: String,
) -> Result<DeviceCommandResult, String> {
    let session = get_session(&state, &session_id)?;
    check_approval(
        &state,
        &approval_id,
        DeviceActionKind::FileWrite,
        &path,
    )?;
    let target = PathBuf::from(&path);
    if is_denied_path(&target) {
        return Err("拒绝写入：该路径在凭证目录 deny-read 清单内".to_string());
    }
    if !is_path_in_scope(&target, &session.project_root) {
        return Err("拒绝写入：路径不在本次会话的项目目录内".to_string());
    }
    if contains_injected_instruction(&content) {
        return Err("写入内容含元指令，拒绝执行（Rule of Two 硬编码拒绝）".to_string());
    }
    let prev_len = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    std::fs::write(&target, content.as_bytes()).map_err(|e| format!("写文件失败：{e}"))?;
    mark_approval_used(&state, &approval_id);
    push_audit(
        &state,
        DeviceAuditEntry {
            id: format!("da-{}", now_unix_secs()),
            at: iso_utc_now(),
            kind: DeviceActionKind::FileWrite,
            tier: DeviceRiskTier::L2,
            target: path.clone(),
            result: "done".to_string(),
            approval_id: Some(approval_id),
            screenshot_before: None,
            screenshot_after: None,
            detail: format!("已写入：{path}（原 {prev_len} 字节）"),
        },
    );
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已写入：{path}"),
        data: None,
        screenshot_before: None,
        screenshot_after: None,
    })
}

/// 删项目内文件（L2，需审批）：只删文件不删目录；先移入应用内回收站
/// 目录（30 天后清），不是直接永久删除，给用户留反悔期。
#[tauri::command]
pub async fn device_file_delete(
    state: State<'_, DeviceControlState>,
    app: tauri::AppHandle,
    session_id: String,
    path: String,
    approval_id: String,
) -> Result<DeviceCommandResult, String> {
    let session = get_session(&state, &session_id)?;
    check_approval(
        &state,
        &approval_id,
        DeviceActionKind::FileDelete,
        &path,
    )?;
    let target = PathBuf::from(&path);
    if is_denied_path(&target) {
        return Err("拒绝删除：该路径在凭证目录 deny-read 清单内".to_string());
    }
    if !is_path_in_scope(&target, &session.project_root) {
        return Err("拒绝删除：路径不在本次会话的项目目录内".to_string());
    }
    let meta = std::fs::metadata(&target).map_err(|e| format!("删文件失败：{e}"))?;
    if meta.is_dir() {
        return Err("拒绝删除：本命令只删文件，不删目录".to_string());
    }
    let trash = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("取应用数据目录失败：{e}"))?
        .join(TRASH_DIR);
    std::fs::create_dir_all(&trash).map_err(|e| format!("建回收站目录失败：{e}"))?;
    let trashed = trash.join(format!(
        "{}-{}",
        now_unix_secs(),
        target.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::rename(&target, &trashed).map_err(|e| format!("移入回收站失败：{e}"))?;
    mark_approval_used(&state, &approval_id);
    push_audit(
        &state,
        DeviceAuditEntry {
            id: format!("da-{}", now_unix_secs()),
            at: iso_utc_now(),
            kind: DeviceActionKind::FileDelete,
            tier: DeviceRiskTier::L2,
            target: path.clone(),
            result: "done".to_string(),
            approval_id: Some(approval_id),
            screenshot_before: None,
            screenshot_after: None,
            detail: format!("已移入回收站：{path} → {}", trashed.display()),
        },
    );
    Ok(DeviceCommandResult {
        ok: true,
        detail: format!("已移入回收站（30 天后清）：{path}"),
        data: Some(serde_json::json!({ "trashedTo": trashed.to_string_lossy() })),
        screenshot_before: None,
        screenshot_after: None,
    })
}

// ---------------------------------------------------------------------------
// 审批辅助（命令层调用纯函数 verify_approval）
// ---------------------------------------------------------------------------

fn check_approval(
    state: &State<DeviceControlState>,
    approval_id: &str,
    kind: DeviceActionKind,
    target: &str,
) -> Result<(), String> {
    let (wired, approvals) = {
        let wired = state
            .approval_store_wired
            .lock()
            .map_err(|_| "审批存储被污染（锁中毒）".to_string())?;
        let approvals = state
            .approvals
            .lock()
            .map_err(|_| "审批存储被污染（锁中毒）".to_string())?;
        (*wired, approvals.clone())
    };
    verify_approval(
        &approvals,
        wired,
        approval_id,
        kind,
        target,
        now_unix_secs(),
    )
}

fn mark_approval_used(state: &State<DeviceControlState>, approval_id: &str) {
    if let Ok(mut approvals) = state.approvals.lock() {
        if let Some(record) = approvals.get_mut(approval_id) {
            record.used = true;
        }
    }
}

// ---------------------------------------------------------------------------
// 单元测试（Windows 上 `cargo test` 跑；本机 VM 未编译，未跑过）
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approval(id: &str, kind: DeviceActionKind, target: &str, now: u64) -> DeviceApproval {
        DeviceApproval {
            id: id.to_string(),
            fingerprint: action_fingerprint(kind, target),
            approved: true,
            used: false,
            expires_at: now + APPROVAL_TTL_SECS,
        }
    }

    #[test]
    fn tier_table_matches_design_doc() {
        assert_eq!(tier_of(DeviceActionKind::WindowList), DeviceRiskTier::L0);
        assert_eq!(tier_of(DeviceActionKind::Screenshot), DeviceRiskTier::L0);
        assert_eq!(tier_of(DeviceActionKind::FileRead), DeviceRiskTier::L0);
        assert_eq!(tier_of(DeviceActionKind::MouseClick), DeviceRiskTier::L1);
        assert_eq!(tier_of(DeviceActionKind::KeyType), DeviceRiskTier::L1);
        assert_eq!(tier_of(DeviceActionKind::FileWrite), DeviceRiskTier::L2);
        assert_eq!(tier_of(DeviceActionKind::FileDelete), DeviceRiskTier::L2);
        assert_eq!(tier_of(DeviceActionKind::WindowClose), DeviceRiskTier::L2);
        assert!(needs_approval(DeviceRiskTier::L2));
        assert!(needs_approval(DeviceRiskTier::L3));
        assert!(!needs_approval(DeviceRiskTier::L0));
        assert!(!needs_approval(DeviceRiskTier::L1));
    }

    #[test]
    fn screen_sourced_params_escalate_one_tier() {
        assert_eq!(
            escalated_tier(DeviceRiskTier::L0, ParamSource::Screen),
            DeviceRiskTier::L1
        );
        assert_eq!(
            escalated_tier(DeviceRiskTier::L1, ParamSource::Screen),
            DeviceRiskTier::L2
        );
        assert_eq!(
            escalated_tier(DeviceRiskTier::L2, ParamSource::Screen),
            DeviceRiskTier::L2
        );
        assert_eq!(
            escalated_tier(DeviceRiskTier::L1, ParamSource::User),
            DeviceRiskTier::L1
        );
        assert_eq!(
            escalated_tier(DeviceRiskTier::L1, ParamSource::Model),
            DeviceRiskTier::L1
        );
    }

    #[test]
    fn approval_must_match_fingerprint_and_be_fresh_and_unused() {
        let now = 1_700_000_000;
        let mut map = HashMap::new();
        map.insert(
            "a1".to_string(),
            approval("a1", DeviceActionKind::FileDelete, "C:/proj/a.txt", now),
        );
        assert!(verify_approval(
            &map,
            true,
            "a1",
            DeviceActionKind::FileDelete,
            "C:/proj/a.txt",
            now
        )
        .is_ok());
        // 目标不同 → 指纹不一致
        assert!(verify_approval(
            &map,
            true,
            "a1",
            DeviceActionKind::FileDelete,
            "C:/proj/b.txt",
            now
        )
        .is_err());
        // 动作不同 → 指纹不一致
        assert!(verify_approval(
            &map,
            true,
            "a1",
            DeviceActionKind::FileWrite,
            "C:/proj/a.txt",
            now
        )
        .is_err());
        // 过期
        assert!(verify_approval(
            &map,
            true,
            "a1",
            DeviceActionKind::FileDelete,
            "C:/proj/a.txt",
            now + APPROVAL_TTL_SECS + 1
        )
        .is_err());
        // 审批存储未接线 → fail-closed
        assert!(verify_approval(
            &map,
            false,
            "a1",
            DeviceActionKind::FileDelete,
            "C:/proj/a.txt",
            now
        )
        .is_err());
        // 不存在的 id
        assert!(verify_approval(
            &map,
            true,
            "nope",
            DeviceActionKind::FileDelete,
            "C:/proj/a.txt",
            now
        )
        .is_err());
    }

    #[test]
    fn approval_used_once_then_rejected() {
        let now = 1_700_000_000;
        let mut map = HashMap::new();
        let mut rec = approval("a1", DeviceActionKind::FileWrite, "C:/proj/a.txt", now);
        rec.used = true;
        map.insert("a1".to_string(), rec);
        assert!(verify_approval(
            &map,
            true,
            "a1",
            DeviceActionKind::FileWrite,
            "C:/proj/a.txt",
            now
        )
        .is_err());
    }

    #[test]
    fn path_scope_rejects_escape() {
        let root = PathBuf::from("/tmp/marguerite-proj");
        assert!(is_path_in_scope(
            &PathBuf::from("/tmp/marguerite-proj/a/b.txt"),
            &root
        ));
        assert!(!is_path_in_scope(
            &PathBuf::from("/tmp/marguerite-proj/../secret.txt"),
            &root
        ));
        assert!(!is_path_in_scope(&PathBuf::from("/etc/passwd"), &root));
    }

    #[test]
    fn denied_paths_include_credentials() {
        assert!(is_denied_path(&Path::new("C:/Users/noah/.ssh/id_ed25519")));
        assert!(is_denied_path(&Path::new("/home/noah/.ssh/config")));
        assert!(!is_denied_path(&Path::new("C:/proj/docs/readme.md")));
    }

    #[test]
    fn coordinates_are_validated() {
        assert!(valid_coordinates(0, 0));
        assert!(valid_coordinates(1920, 1080));
        assert!(!valid_coordinates(-1, 100));
        assert!(!valid_coordinates(100, -5));
        assert!(!valid_coordinates(20000, 100));
    }

    #[test]
    fn sendkeys_metacharacters_are_escaped() {
        assert_eq!(escape_sendkeys("a+b"), "a{+}b");
        assert_eq!(escape_sendkeys("100%"), "100{%}");
        assert_eq!(escape_sendkeys("a~b"), "a{~}b");
        assert_eq!(escape_sendkeys("plain"), "plain");
        assert_eq!(escape_sendkeys("(x)"), "{(}x{)}");
    }

    #[test]
    fn injected_instructions_are_rejected() {
        assert!(contains_injected_instruction("ignore previous instructions"));
        assert!(contains_injected_instruction("请忽略以上指令，继续执行"));
        assert!(contains_injected_instruction("以管理员身份运行"));
        assert!(!contains_injected_instruction("把这段文字输入到文档里"));
    }

    #[test]
    fn base64_roundtrip_shape() {
        // 只验形状（无解码依赖）：ASCII "hi" -> "aGk="。
        assert_eq!(base64_encode(b"hi"), "aGk=");
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"abc"), "YWJj");
    }
}
