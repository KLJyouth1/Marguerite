//! Marguerite GUI 壳 — Tauri 后端
//!
//! Phase C 桌面能力：系统托盘 + 全局快捷键 + 原生菜单。
//! Phase 6 Fusion：切换为唯一 GUI（egui crate 从 workspace 移除），并接入双引擎桥
//! —— PySidecar / 能力注册表 SSOT / 子代理事件流 / 侧车健康。
//! 壳层只做薄封装，业务逻辑全在 core（PPA 架构：枢·辙·脉·件·盾）。

use std::sync::{Arc, Mutex};

pub mod edition;
/// S1 Task 1.12：网关健康/控制页证据分类、恢复决策与可操作错误页。
mod gateway_boot;
/// D-1/D-2：活网关实例发现 + 端口覆盖解析（复用 core 实例指针基础设施，只读、不触碰令牌）。
mod gateway_discovery;
pub mod licensing;
/// Mallow 桌宠窗口命令（gui/src-tauri/src/mallow_pet.rs）：168×208 独立小窗。
mod mallow_pet;
pub mod recovery;
/// 托盘菜单的可测模型（规格 + id→动作分发）；外观点击不可自动化，靠这里的单测钉住。
pub mod tray_menu;
pub mod tray_probe;

use marguerite_core::domain::capabilities::{
    self, Capability, CapabilityGroup, CapabilityMaturity,
};
use marguerite_core::events::EventBus;
use marguerite_core::gateway::{self, GatewayState, DEFAULT_PORT};
use marguerite_core::guard::approval_registry::{global_registry, DecisionResult};
use marguerite_core::guard::repair::{RepairConfig, RepairLoop, RepairResult};
use marguerite_core::guard::syntax::Language;
use marguerite_core::guard::{GuardConfig, GuardGateway, GuardReport};
use marguerite_core::memory::{ExperienceKind, ExperienceLedger, LongTermMemory, SelfEvolution};
use marguerite_core::mode::ModeKind;
use marguerite_core::model::byok;
use marguerite_core::model::dual::DualModelCoordinator;
use marguerite_core::model::registry::{ModelProfile, ProfileKind};
use marguerite_core::model::selector::ModelSelector;
use marguerite_core::persistence::config::Config;
use marguerite_core::pyengine::{PyEngineSidecar, PyEngineStatus, SidecarConfig};
use marguerite_core::tui::workbench::{EngineRunner, RealEngine};
use marguerite_core::vision::VisionCapability;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// 应用状态：共享的护栏网关、修复循环、对话引擎、自进化经验台账
/// + 双引擎桥：PySidecar 运行时
pub struct AppState {
    pub gateway: GuardGateway,
    pub repair: RepairLoop,
    /// 对话引擎门面（RealEngine：真实事件流，非 Mock）
    pub engine: Arc<dyn EngineRunner>,
    /// 自进化经验台账（Phase E）：沉淀 + 召回闭环
    /// 内部持有 SQLite Connection（Send 非 Sync），故以 Mutex 包裹满足 Send+Sync
    pub evolution: Arc<Mutex<SelfEvolution>>,
    /// 模型选择器（Phase H4）：多命名档案 + 主/副模型选区，落盘 `models.json`
    pub model_selector: Arc<Mutex<ModelSelector>>,
    /// Marguerite Python 侧车（Phase 3 双引擎桥）：按需启动，首次调用前为 None
    pub py_sidecar: Arc<tokio::sync::Mutex<Option<Arc<PyEngineSidecar>>>>,
    /// 共享 token（与 Python 侧车 home 目录对齐）；启动侧车前用 auth::write_python_home_token 写入
    pub py_shared_token: String,
    /// 视觉能力（modlens 结构化取证）：可注入 resolver/transport，默认离线降级
    pub vision: Arc<VisionCapability>,
    /// 扑克游戏大厅（Game Hall）：进程内房间管理器，支持多人本地对战 + AI 座位
    pub poker: Arc<Mutex<marguerite_core::poker::PokerHub>>,
    /// 知识图谱（KB 2.0 质量层 · kb.graph）：实体-关系共现/定型边，内存图
    pub kb_graph: Arc<Mutex<marguerite_core::kb::KnowledgeGraph>>,
    /// P0 S3：磁盘 `plugins/manifests/*.plugin.json` 真源快照（setup 时只读装载一次）。
    ///
    /// 供 `plugins_list` / `doctor_check` 消费 —— 取代原先「从能力注册表假投影」的写法。
    pub plugin_manifests: Arc<Mutex<Vec<marguerite_core::plugins::manifest::PluginManifest>>>,
    /// P0 S3：patch 层只读装载摘要（含诊断）；未装载时为 `None`。
    pub plugin_patch_summary: Arc<Mutex<Option<marguerite_core::plugins::patch::PatchSummary>>>,
    /// 启动期诊断：`models.json` 读取/解析失败时折叠出的用户可读文案（无问题为空）。
    /// 在 `AppState::new()` 里装载一次并冻结，前端经 `app_startup_diagnostics` 只读。
    pub startup_diagnostics: Vec<String>,
}

impl AppState {
    pub fn new() -> Self {
        let gateway = GuardGateway::new(GuardConfig::default());
        let repair = RepairLoop::new(
            GuardGateway::new(GuardConfig::default()),
            RepairConfig::default(),
        );

        // Phase E/F：自进化经验台账，持久化到应用数据目录（非临时目录，跨会话保留）
        let data_dir = Config::data_dir();
        if let Err(error) = std::fs::create_dir_all(&data_dir) {
            eprintln!(
                "[app-state] 创建数据目录失败（{}）: {error}",
                data_dir.display()
            );
        }
        let mut ledger = ExperienceLedger::new(&data_dir.join("marguerite_experience.db"));
        if let Err(error) = ledger.init() {
            eprintln!("[app-state] 经验台账初始化失败: {error}");
        }
        let mut long_term = LongTermMemory::new(&data_dir.join("marguerite_ltm_gui.db"));
        if let Err(error) = long_term.init() {
            eprintln!("[app-state] 长期记忆初始化失败: {error}");
        }
        let evolution = Arc::new(Mutex::new(SelfEvolution::new(ledger, long_term)));

        // Phase D/F：接入真实引擎，并注入自进化经验台账
        //
        // 配置必须来自**磁盘 + 生效模型叠加**，不能用 `Config::default()`：后者
        // api_key / provider / base_url 全为空，一旦前端经 `run_turn` 走这条内嵌引擎，
        // 就会在「已配置密钥」的机器上必然鉴权失败（真实用户看到的是一句 401）。
        // 叠加 `models.json` active 档案，与 CLI / TUI / 网关看到同一个模型。
        let boot_config = marguerite_core::model::selector::apply_effective_model(
            &Config::load().unwrap_or_default(),
        );
        let engine: Arc<dyn EngineRunner> =
            Arc::new(RealEngine::from_config(boot_config).with_evolution(Some(evolution.clone())));

        // Phase H4：模型选择器（加载 models.json，首次运行落盘种子默认值）
        //
        // 历史缺陷：这里原是 `.expect("[h4] ModelSelector 初始化失败")`。
        // `models.json` 位于用户配置目录、允许手改与迁移，格式损坏时
        // `ModelRegistry::load` 返回 Err → `.expect` 直接 panic → 用户侧是
        // 「双击图标闪退、没有任何提示」。改为「备份现场 + 种子重建 + 记一条问题」，
        // 坏文件原样留在 `<name>.corrupt.json`，用户的档案不静默消失。
        let (selector, selector_issues) = {
            let models = marguerite_core::model::selector::models_path();
            let recovery = models.with_extension("corrupt.json");
            load_model_selector_with_recovery(&models, &recovery)
        };
        for issue in &selector_issues {
            eprintln!("[h4] {issue}");
        }
        // 把启动期问题冻结成用户可读文案：这是唯一一次装载现场，前端只读这里的结果。
        let startup_message = startup_issue_message(&selector_issues);
        let startup_diagnostics = if startup_message.is_empty() {
            Vec::new()
        } else {
            vec![startup_message]
        };
        if let Err(error) = selector.save() {
            eprintln!("[h4] 模型选择器初始状态落盘失败: {error}");
        }

        // 双引擎桥共享 token：16 字节 hex，启动侧车前写入到 `data_dir/pyengine-home/gateway-token`
        use rand::RngCore;
        let mut token_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut token_bytes);
        let py_shared_token = token_bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>();

        Self {
            gateway,
            repair,
            engine,
            evolution,
            model_selector: Arc::new(Mutex::new(selector)),
            py_sidecar: Arc::new(tokio::sync::Mutex::new(None)),
            py_shared_token,
            vision: Arc::new(VisionCapability::offline_default()),
            poker: Arc::new(Mutex::new(marguerite_core::poker::PokerHub::new())),
            kb_graph: Arc::new(Mutex::new(marguerite_core::kb::KnowledgeGraph::new())),
            plugin_manifests: Arc::new(Mutex::new(Vec::new())),
            plugin_patch_summary: Arc::new(Mutex::new(None)),
            startup_diagnostics,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

// ───────────── 能力注册表 SSOT（给前端「能力」页和欢迎向导使用）─────────────

#[derive(serde::Serialize)]
struct CapabilityView {
    id: String,
    name: String,
    group: String,
    tier: String,
    maturity: String,
    description: String,
    supersedes: Option<String>,
}

#[derive(serde::Serialize)]
struct CapabilityGroupView {
    group: String,
    items: Vec<CapabilityView>,
}

// 孤儿规则：不能在 marguerite-gui crate 内给 core::capabilities::CapabilityGroup 加 inherent impl。
// 幸运的是 core 已经提供了 `CapabilityGroup::label(&self)`，直接复用，避免变体名漂移。
fn group_label(g: CapabilityGroup) -> &'static str {
    g.label()
}

fn capability_to_view(c: &Capability) -> CapabilityView {
    CapabilityView {
        id: c.id.0.clone(),
        name: c.name.clone(),
        group: group_label(c.group).to_string(),
        tier: c.tier.label().to_string(),
        maturity: match c.maturity {
            CapabilityMaturity::Real => "Real",
            CapabilityMaturity::Partial => "Partial",
            CapabilityMaturity::Narrative => "Narrative",
        }
        .to_string(),
        description: c.description.clone(),
        supersedes: c.supersedes.clone(),
    }
}

// ─────────────────────────── 开机自启动（HKCU Run 键，零依赖） ───────────────────────────
//
// 为什么不用 tauri-plugin-autostart：那需要联网拉新依赖，而本机到 crates.io 未必可达
// （实测 huggingface 已被拦）。这里直接用 Windows 自带的 `reg.exe` 读写 HKCU 的 Run 键：
// 零新依赖、不触网、对安装后的 exe 同样有效。
//
// ⚠ 安装器必须同步：开启后会在 HKCU 写入一条名为 `Marguerite` 的值。卸载流程若不删除它，
// 会残留一条指向已删除 exe 的自启动项——所以 wix/nsis 的卸载步骤要一并清掉（见安装器配置）。
#[cfg(windows)]
const AUTOSTART_VALUE_NAME: &str = "Marguerite";
#[cfg(windows)]
// reg.exe add/delete 使用带根键的完整路径；RegGetValueW 使用分离的根键和子键。
const AUTOSTART_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// 开机自启动是否已开启。
///
/// 判定口径：Run 键里**存在** `Marguerite` 这个值即算开（不比对路径）。
/// 为什么不比对路径：便携版/多份安装并存时 exe 路径会变，按"值是否在册"判定更贴合
/// 用户对这个开关的意图；比对路径反而会把"用户已开启"误报成"已关闭"。
#[tauri::command]
fn autostart_status() -> Result<bool, String> {
    #[cfg(windows)]
    {
        #[link(name = "advapi32")]
        extern "system" {
            #[link_name = "RegGetValueW"]
            fn reg_get_value_w(
                key: usize,
                sub_key: *const u16,
                value: *const u16,
                flags: u32,
                value_type: *mut u32,
                data: *mut u8,
                data_len: *mut u32,
            ) -> i32;
        }
        // HKEY_CURRENT_USER：Win32 先将有符号 LONG 0x80000002 转为 -2147483646，
        // 再按 ULONG_PTR 宽度符号扩展；直接写零扩展 usize 在 64 位不是同一个预定义句柄。
        // 这里只查值是否存在，不读取内容，因此 data/data_len 均为空。
        const CURRENT_USER: isize = -2147483646;
        // RRF_RT_REG_SZ：要求目标值是字符串，避免把同名其它类型误当有效自启动项。
        const EXPECTED_STRING: u32 = 1;
        // Win32 ERROR_FILE_NOT_FOUND：键或值不存在，是“未开启”，不是查询失败。
        const NOT_FOUND: i32 = 2;
        let sub_key: Vec<u16> =
            std::ffi::OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
        let value: Vec<u16> = std::ffi::OsStr::new(AUTOSTART_VALUE_NAME)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        use std::os::windows::ffi::OsStrExt;
        let status = unsafe {
            reg_get_value_w(
                CURRENT_USER as usize,
                sub_key.as_ptr(),
                value.as_ptr(),
                EXPECTED_STRING,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        match status {
            0 => Ok(true),
            NOT_FOUND => Ok(false),
            code => Err(format!(
                "查询开机自启动注册表失败：{}",
                std::io::Error::from_raw_os_error(code)
            )),
        }
    }
    #[cfg(not(windows))]
    {
        // 非 Windows 平台不提供该能力：如实返回 false，而不是编造一个"已开启"。
        Ok(false)
    }
}

/// 开启/关闭开机自启动。
///
/// 失败必须回 Err 让前端如实提示（例如组策略限制 Run 键），**不要假装成功**——
/// 否则用户会以为下次开机应用会自动起来，实际不会。
#[tauri::command]
fn autostart_set(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe()
            .map_err(|e| format!("取当前程序路径失败：{e}"))?
            .to_string_lossy()
            .to_string();
        let out = if enabled {
            std::process::Command::new("reg")
                .args([
                    "add",
                    AUTOSTART_KEY,
                    "/v",
                    AUTOSTART_VALUE_NAME,
                    "/t",
                    "REG_SZ",
                    "/d",
                    &exe,
                    "/f",
                ])
                .output()
        } else {
            std::process::Command::new("reg")
                .args(["delete", AUTOSTART_KEY, "/v", AUTOSTART_VALUE_NAME, "/f"])
                .output()
        };
        match out {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(format!("调用 reg.exe 失败：{e}")),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("开机自启动目前仅支持 Windows".to_string())
    }
}

/// 列出全量能力（按组分，和 core/domain/capabilities::by_group() 顺序一致）
#[tauri::command]
fn capabilities_groups() -> Vec<CapabilityGroupView> {
    capabilities::by_group()
        .into_iter()
        .map(|(g, items)| CapabilityGroupView {
            group: group_label(g).to_string(),
            items: items.into_iter().map(capability_to_view).collect(),
        })
        .collect()
}

/// 能力总数 / 分层 / 真货占比（用于导航角标和向导 Page 2）
#[tauri::command]
fn capabilities_stats() -> CapabilityStatsView {
    let s = capabilities::stats();
    CapabilityStatsView {
        total: s.total,
        exclusive: s.exclusive,
        enhanced: s.enhanced,
        baseline: s.baseline,
        implemented: s.implemented,
        narrative: s.narrative,
    }
}

/// 原生 harness 能力注册表（单一事实源）。
///
/// 与 Python 侧车 `/harness/capabilities` 同源，但走 Rust 原生路径，
/// 供前端 HarnessPanel 在不依赖 Python 侧车的情况下读取能力清单
/// （呼应「把能力原生吸收、全变成我们自己的」）。
#[tauri::command]
fn harness_capabilities() -> Vec<marguerite_core::harness::CapabilityInfo> {
    marguerite_core::harness::CapabilityRegistry::new()
        .all()
        .to_vec()
}

#[derive(serde::Serialize)]
struct CapabilityStatsView {
    total: usize,
    exclusive: usize,
    enhanced: usize,
    baseline: usize,
    implemented: usize,
    narrative: usize,
}

// ───────────── 双引擎桥：Marguerite 侧车状态与启停 ─────────────

#[derive(serde::Serialize)]
struct SidecarStatusView {
    status: &'static str,
    port: Option<u16>,
    python: Option<String>,
    base_url: Option<String>,
}

fn py_status_to_str(s: PyEngineStatus) -> &'static str {
    match s {
        PyEngineStatus::Stopped => "stopped",
        PyEngineStatus::Starting => "starting",
        PyEngineStatus::Running => "running",
        PyEngineStatus::Restarting => "restarting",
        PyEngineStatus::Failed => "failed",
        // P0-1：崩溃循环熔断——UI 据此提示「侧车反复崩溃，已停止自动重启」。
        PyEngineStatus::Degraded => "degraded",
    }
}

/// Tauri async 命令：如果参数里带引用（State<'_, T>），则返回值必须是 Result。
#[tauri::command]
async fn sidecar_status(state: State<'_, Arc<AppState>>) -> Result<SidecarStatusView, String> {
    let guard = state.py_sidecar.lock().await;
    Ok(match &*guard {
        Some(sc) => SidecarStatusView {
            status: py_status_to_str(sc.status()),
            port: Some(sc.config.port),
            python: Some(sc.config.python_exe.to_string_lossy().to_string()),
            base_url: Some(sc.base_url()),
        },
        None => SidecarStatusView {
            status: "idle",
            port: None,
            python: None,
            base_url: None,
        },
    })
}

/// 侧车日志目录（Runtime 面板展示 + 排障入口）。
///
/// 与 `core/src/pyengine/sidecar.rs` 的 `sidecar_log_dir()` **同源**：
/// 不让前端自己拼 `%TEMP%/marguerite-sidecar`，否则一旦上游改了布局
/// （见该函数注释里的 `MARGUERITE_SIDECAR_LOG_DIR` 覆盖与迁移取舍），
/// 面板会指向一个不存在的路径 —— 那正是"看起来有功能、实际点不动"。
#[tauri::command]
fn sidecar_log_dir() -> String {
    marguerite_core::pyengine::sidecar::sidecar_log_dir()
        .display()
        .to_string()
}

const MAX_GUI_PANIC_RECORD_BYTES: usize = 16 * 1024;

fn append_gui_panic_record(path: &std::path::Path, record: &str) -> std::io::Result<()> {
    use std::io::Write;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // 脱敏放在**写入边界**：崩溃现场可能含 api_key / token / 用户主目录，任何调用方
    // 都不该因为忘了预处理就把密钥落进本地证据文件。顺序也不能反 —— 先截断再脱敏会把
    // 正在被截断的密钥切成半截，正则匹配不到而漏出去。
    let scrubbed = marguerite_core::observability::redact::scrub_text(record);
    let record = scrubbed.as_str();
    let bounded = if record.len() > MAX_GUI_PANIC_RECORD_BYTES {
        let mut end = MAX_GUI_PANIC_RECORD_BYTES;
        while !record.is_char_boundary(end) {
            end -= 1;
        }
        &record[..end]
    } else {
        record
    };
    let mut file = marguerite_core::observability::rotation::open_rotating(path)?;
    file.write_all(bounded.as_bytes())?;
    if !bounded.ends_with('\n') {
        file.write_all(b"\n")?;
    }
    file.flush()
}

fn install_gui_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|value| format!("{}:{}:{}", value.file(), value.line(), value.column()))
            .unwrap_or_else(|| "unknown-location".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|value| (*value).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_string());
        // 脱敏统一由写入边界 `append_gui_panic_record` 负责（先脱敏后截断），
        // 这里只负责拼出原始现场，避免两个脱敏点各自演进。
        let record = format!(
            "[gui-panic] pid={} location={} payload={}",
            std::process::id(),
            location,
            payload
        );
        let path = marguerite_core::pyengine::sidecar::sidecar_log_dir().join("gui-panic.log");
        if let Err(error) = append_gui_panic_record(&path, &record) {
            eprintln!("[gui-panic] 崩溃现场写入失败 {}: {error}", path.display());
        }
        previous(info);
    }));
}

/// 首次启动 Python 侧车（懒启动）：detect → start；如果已运行则复用。
#[tauri::command]
async fn sidecar_start(state: State<'_, Arc<AppState>>) -> Result<SidecarStatusView, String> {
    let mut guard = state.py_sidecar.lock().await;
    let reusable = guard.as_ref().is_some_and(|sidecar| {
        matches!(
            sidecar.status(),
            PyEngineStatus::Running | PyEngineStatus::Starting | PyEngineStatus::Restarting
        )
    });
    if reusable {
        drop(guard);
        return sidecar_status(state).await;
    }
    // Stopped / Failed / Degraded 必须丢弃旧实例；core 的人工重试契约是构造全新实例。
    if let Some(sidecar) = guard.take() {
        sidecar.stop().await;
    }
    // 1. detect 内部已经：找 python、找 pyengine_src、算 py_home、写 token
    let cfg = SidecarConfig::detect(state.py_shared_token.clone()).map_err(|e| e.to_string())?;

    // 2. 异步启动（含首次健康探测 + 守护任务后台 spawn）
    let sc = PyEngineSidecar::start(cfg)
        .await
        .map_err(|e| e.to_string())?;
    let sc = Arc::new(sc);
    let view = SidecarStatusView {
        status: py_status_to_str(sc.status()),
        port: Some(sc.config.port),
        python: Some(sc.config.python_exe.to_string_lossy().to_string()),
        base_url: Some(sc.base_url()),
    };
    *guard = Some(sc);
    Ok(view)
}

/// 停止侧车（清理子进程 + 释放锁）
#[tauri::command]
async fn sidecar_stop(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut guard = state.py_sidecar.lock().await;
    if let Some(sc) = guard.take() {
        sc.stop().await;
    }
    Ok(())
}

/// 护栏检查命令
#[tauri::command]
fn guard_check(state: State<Arc<AppState>>, code: String, lang: String) -> GuardReport {
    let language = Language::from_name(&lang).unwrap_or(Language::JavaScript);
    state.gateway.check(&code, language)
}

/// 自动修复命令
#[tauri::command]
fn repair_code(state: State<Arc<AppState>>, code: String, lang: String) -> RepairResult {
    let language = Language::from_name(&lang).unwrap_or(Language::JavaScript);
    state.repair.repair(&code, language)
}

/// 双模型规划（演示用，需配置 API Key）
#[tauri::command]
async fn plan_task(task: String) -> Result<Vec<String>, String> {
    if std::env::var("MARGUERITE_API_KEY").is_err() {
        return Err("未设置 MARGUERITE_API_KEY，无法执行双模型规划".into());
    }
    let cfg = marguerite_core::model::llm::LLMConfig {
        model: "deepseek-reasoner".to_string(),
        ..Default::default()
    };
    let planner = marguerite_core::model::llm::LLMClient::new(cfg);
    let executor = marguerite_core::model::llm::LLMClient::new(Default::default());
    let coordinator = DualModelCoordinator::new(planner, executor);
    let plan = coordinator.plan(&task).await.map_err(|e| e.to_string())?;
    Ok(plan.steps.into_iter().map(|s| s.description).collect())
}

/// 切换主窗口可见性（托盘左键 / 全局快捷键共用）
#[tauri::command]
fn toggle_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

// ───────────── 主窗口几何持久化（P0）─────────────
// 缺陷：此前每次启动都回到 1280×820 居中，多显示器/笔记本用户必须重摆。
// 约束：不新增依赖（Cargo.lock 不引入 tauri-plugin-window-state），只用
// Tauri 既有窗口 API + serde_json 落一个 app_config_dir/window-state.json。
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct SavedWindowState {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

impl Default for SavedWindowState {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1280,
            height: 820,
            maximized: false,
        }
    }
}

fn window_state_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("window-state.json"))
}

fn read_saved_window_state(app: &tauri::AppHandle) -> Option<SavedWindowState> {
    let path = window_state_path(app)?;
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 位置是否仍落在某块在用屏幕内。避免拔掉外接屏后窗口恢复到不可见区域。
fn window_state_is_visible(win: &tauri::WebviewWindow, state: &SavedWindowState) -> bool {
    let Ok(monitors) = win.available_monitors() else {
        return true;
    };
    if monitors.is_empty() {
        return true;
    }
    monitors.iter().any(|monitor| {
        let origin = monitor.position();
        let size = monitor.size();
        let right = origin.x.saturating_add(size.width as i32);
        let bottom = origin.y.saturating_add(size.height as i32);
        // 至少 120×48 的窗口落在该屏内，才认为可见。
        state.x.saturating_add(120) > origin.x
            && state.x < right
            && state.y.saturating_add(48) > origin.y
            && state.y < bottom
    })
}

fn restore_main_window_state(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let Some(state) = read_saved_window_state(app) else {
        return;
    };
    if state.width >= 640 && state.height >= 480 && window_state_is_visible(&win, &state) {
        let _ = win.set_size(tauri::PhysicalSize::new(state.width, state.height));
        let _ = win.set_position(tauri::PhysicalPosition::new(state.x, state.y));
    }
    if state.maximized {
        let _ = win.maximize();
    }
}

static WINDOW_STATE_SAVED_AT: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

fn save_main_window_state(app: &tauri::AppHandle, force: bool) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if win.is_minimized().unwrap_or(false) {
        return;
    }
    if !force {
        if let Ok(mut last) = WINDOW_STATE_SAVED_AT.lock() {
            let now = std::time::Instant::now();
            if let Some(prev) = *last {
                if now.duration_since(prev) < std::time::Duration::from_millis(600) {
                    return;
                }
            }
            *last = Some(now);
        }
    }
    let maximized = win.is_maximized().unwrap_or(false);
    let mut state = read_saved_window_state(app).unwrap_or_default();
    state.maximized = maximized;
    // 最大化时 outer_position/size 是最大化后的值，不能覆盖“还原尺寸”。
    if !maximized {
        if let (Ok(position), Ok(size)) = (win.outer_position(), win.inner_size()) {
            if size.width >= 400 && size.height >= 300 {
                state.x = position.x;
                state.y = position.y;
                state.width = size.width;
                state.height = size.height;
            }
        }
    }
    let Some(path) = window_state_path(app) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(raw) = serde_json::to_string_pretty(&state) {
        let _ = std::fs::write(path, raw);
    }
}

// ───────────── M2-C1：GUI 审批裁决桥（Intent Preview 动作确认卡）─────────────
// GUI 端事件经 `mgt:{session}` 转发 core 的 `approval` Envelope（含结构化
// tool_intent::ToolIntention），前端渲染 ActionCard；批准/拒绝走本命令，
// 经全局审批注册表定位持有挂起审批的 gate 完成裁决（fail-closed 语义由
// gate::resolve 保证：超时 / 已消费 / ID 不匹配一律不执行）。

#[derive(serde::Serialize)]
struct ApprovalDecisionView {
    /// 裁决是否真正消费了挂起审批（false = 不存在/已超时/已消费）
    resolved: bool,
}

/// 直接裁决一条挂起审批（M2-C1；与 `approval_approve` / `approval_deny` 共用同一实现）。
///
/// 注意：前端目前没有调用这个名字的代码——聊天审批实际走 `/api/approvals/resolve`
///（`webui/src/composables/chat/useChatApprovals.ts`）。注册只是给了入口，
/// 不等于“审批已接线”；找不到 ID 时仍返回 `resolved:false`（不执行、不报错）。
#[tauri::command]
fn approval_decide(id: String, approve: bool) -> ApprovalDecisionView {
    let resolved = match global_registry().decide(&id, approve) {
        DecisionResult::Decided(_) => true,
        DecisionResult::NotFound => false,
    };
    ApprovalDecisionView { resolved }
}

/// 批准一条挂起审批（M2-C1）
#[tauri::command]
fn approval_approve(approval_id: String) -> ApprovalDecisionView {
    approval_decide(approval_id, true)
}

/// 拒绝一条挂起审批（M2-C1）
#[tauri::command]
fn approval_deny(approval_id: String) -> ApprovalDecisionView {
    approval_decide(approval_id, false)
}

/// 启动期诊断（只读）：返回 `AppState::new()` 时已冻结的用户可读文案；无问题为空数组。
///
/// 刻意**不**在这里重新加载模型配置 —— 只读启动那一刻存下的值，避免二次装载
/// 把「原文件已备份」这一现场的判断改写成另一个结果。
#[tauri::command]
fn app_startup_diagnostics(state: State<'_, Arc<AppState>>) -> Vec<String> {
    state.startup_diagnostics.clone()
}

/// 运行一轮对话（真实引擎；事件经总线转发到前端事件通道）
///
/// 前端通过 `listen("mgt:{session}", ...)` 订阅本次会话的全部事件
/// （thinking / tool_call / tool_result / progress / done / error / status），
/// 按 `payload` 分流渲染。会话隔离由事件名中的 session 保证。
#[tauri::command]
async fn run_turn(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    text: String,
    session: String,
    mode: String,
) -> Result<(), String> {
    // 与构造 `state.engine` 时用的是**同一份**生效配置：若这里只看 config.yaml，
    // 而引擎用的是叠加后的档案密钥，两处判据会分叉（一处说「未配置」、另一处却真发请求）。
    let config = marguerite_core::model::selector::apply_effective_model(
        &Config::load().unwrap_or_default(),
    );
    if config.model.api_key.is_empty() {
        let event_name = format!("mgt:{session}");
        app.emit(&event_name, serde_json::json!({
            "event": "error",
            "payload": {
                "kind": "configuration",
                "code": "api_key_missing",
                "message": "API Key 未配置",
                "detail": "当前没有配置任何大模型 API Key，无法发送消息。请先配置 API Key 后再试。",
                "action": {
                    "label": "去配置",
                    "target": "settings/providers"
                },
                "recoverable": true
            }
        }))
        .map_err(|error| format!("发送 API Key 缺失事件失败: {error}"))?;
        return Ok(());
    }

    let mode_kind = ModeKind::from_name(&mode).unwrap_or(ModeKind::Bloom);
    let bus = Arc::new(EventBus::default());
    // 订阅全部事件并转发到前端（事件名含 session，避免多会话串台）
    let mut rx = bus.subscribe("**");
    let app_clone = app.clone();
    let event_name = format!("mgt:{session}");
    tokio::spawn(async move {
        while let Some(env) = rx.recv().await {
            if let Ok(payload) = serde_json::to_value(&env) {
                let _ = app_clone.emit(&event_name, payload);
            }
        }
    });

    let engine = state.engine.clone();
    engine
        .run_turn(text, mode_kind, session, bus)
        .await
        .map_err(|e| e.to_string())
}

/// 显示主窗口
#[tauri::command]
fn show_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// 关窗时**是否收进托盘**而不是退出。
///
/// 只拦主窗口：`task-overlay` / `mallow-pet` 是独立 webview，用户点它们的关闭
/// 就是想关掉那个浮窗；拦下来会变成"关不掉的浮窗"，比退出更让人恼火。
fn should_hide_instead_of_close(label: &str) -> bool {
    label == "main"
}

/// 「收进托盘」提示是否已发过（每进程一次，别每次关窗都弹通知）。
static CLOSE_TO_TRAY_HINT_SENT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 隐藏主窗口到托盘
#[tauri::command]
fn hide_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

// ───────────── P0-4：任务悬浮球（task-overlay）─────────────
//
// 由网关托管的 Vue 页面渲染（/control/task-overlay），窗口配置、
// 生命周期与拖拽命令自成一组，不新增窗口管理层。

const TASK_OVERLAY_LABEL: &str = "task-overlay";
const TASK_OVERLAY_W: f64 = 120.0;
const TASK_OVERLAY_H: f64 = 120.0;

/// 任务悬浮球 URL：端口取自生效网关端口 `gateway_port()`（D-2：覆盖/附着解析，回退 DEFAULT_PORT）。
fn task_overlay_url() -> String {
    format!("http://localhost:{}/control/task-overlay", gateway_port())
}

/// 任务悬浮球缺省位置：屏幕右下角（24px 边距）。纯函数（可单测）。
fn task_overlay_default_position(
    workarea: Option<(f64, f64, f64, f64)>,
    w: f64,
    h: f64,
) -> (f64, f64) {
    match workarea {
        Some((x, y, ww, wh)) => (x + ww - w - 24.0, y + wh - h - 24.0),
        None => (640.0, 120.0),
    }
}

/// `task_overlay_show` 的返回：`created` 是**真的新建了窗口**（复用既有窗口一律 false）。
///
/// 这个值必须如实回答，因为它会一路传回 core 的 `taskBall.show` —— 网关自己看不见窗口，
/// 若这里"乐观"给个 true，PRD C1 的 `{created:true}` 断言会在没有球的机器上全绿，
/// 正是我们这轮要消灭的假成功。
#[derive(serde::Serialize)]
struct TaskOverlayOp {
    created: bool,
    label: String,
}

/// 创建任务悬浮球窗口（同步实现，供 async 命令与 core 的 `TaskBallHost` 复用）。
///
/// 注意：**不要把这个函数直接暴露成同步 Tauri 命令** —— Windows 上同步命令建
/// WebView2 会死锁（与浮窗建窗同因）。命令层必须走 async（见下方的 async
/// `task_overlay_create` 包装）；trait 调用方在网关线程上，允许直接调用本函数。
/// 本函数刻意保持内部：改名加 `_sync` 后缀就是为了让“同步实现”与“async 命令”
/// 在名字上无法混淆；且同步版没有 `#[tauri::command]`，即使误写进
/// `generate_handler!` 也会在编译期失败，不会静默变成同步命令。
fn task_overlay_create_sync(app: tauri::AppHandle) -> Result<TaskOverlayOp, String> {
    use tauri::Manager;
    use tauri::WebviewWindowBuilder;

    if let Some(win) = app.get_webview_window(TASK_OVERLAY_LABEL) {
        win.show().map_err(|e| format!("任务悬浮球显示失败: {e}"))?;
        win.set_always_on_top(true)
            .map_err(|e| format!("任务悬浮球置顶失败: {e}"))?;
        return Ok(TaskOverlayOp {
            created: false,
            label: TASK_OVERLAY_LABEL.into(),
        });
    }

    let work = match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let a = monitor.work_area();
            Some((
                a.position.x as f64,
                a.position.y as f64,
                a.size.width as f64,
                a.size.height as f64,
            ))
        }
        _ => None,
    };
    let (x, y) = task_overlay_default_position(work, TASK_OVERLAY_W, TASK_OVERLAY_H);

    let mut builder = WebviewWindowBuilder::new(
        &app,
        TASK_OVERLAY_LABEL,
        tauri::WebviewUrl::External(
            task_overlay_url()
                .parse()
                .map_err(|e| format!("非法任务悬浮球 URL: {e}"))?,
        ),
    );
    // CDP 开关：参数必须与其它窗口逐字节相同，否则 WebView2 以 0x8007139F 拒绝启动。
    if let Some(args) = cdp_browser_args() {
        builder = builder.additional_browser_args(args);
    }
    let _win = builder
        .title("Marguerite Tasks")
    .inner_size(TASK_OVERLAY_W, TASK_OVERLAY_H)
    .position(x, y)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .visible(true)
    .skip_taskbar(true)
    .build()
    .map_err(|e| format!("任务悬浮球创建失败: {e}"))?;

    Ok(TaskOverlayOp {
        created: true,
        label: TASK_OVERLAY_LABEL.into(),
    })
}

/// 创建 / 显示任务悬浮球（async 命令包装，供前端直接调用本名）。
///
/// **必须是 async**：同步命令建 WebView2 会在 Windows 上死锁（见
/// `task_overlay_create_sync` 的注释与 `creation_commands_stay_async_to_avoid_windows_webview_deadlock`
/// 回归锁）。实现复用同步 `task_overlay_create_sync`；语义与 `task_overlay_show`
/// 完全一致（幂等：已存在则 show + 置前，`created:false`；新建则 `created:true`）。
#[tauri::command]
async fn task_overlay_create(app: tauri::AppHandle) -> Result<TaskOverlayOp, String> {
    task_overlay_create_sync(app)
}

/// 创建 / 显示任务悬浮球（幂等：已存在则 show + 置前）。
#[tauri::command]
async fn task_overlay_show(app: tauri::AppHandle) -> Result<TaskOverlayOp, String> {
    task_overlay_create_sync(app)
}

/// 隐藏任务悬浮球（存在则 hide，不存在静默跳过，保持幂等）。
///
/// 只 hide 不 destroy：destroy 会让下一次 `show` 重建 webview，等于每次隐藏都
/// 丢掉一次网络握手 —— 浮球是全应用里最频繁显隐的窗口。
#[tauri::command]
fn task_overlay_hide(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window(TASK_OVERLAY_LABEL) {
        win.hide().map_err(|e| format!("任务悬浮球隐藏失败: {e}"))?;
    }
    Ok(())
}

/// 切换显示/隐藏（托盘菜单快捷入口）。
#[tauri::command]
async fn task_overlay_toggle(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    match app.get_webview_window(TASK_OVERLAY_LABEL) {
        Some(win) => {
            if win
                .is_visible()
                .map_err(|e| format!("读取任务悬浮球可见性失败: {e}"))?
            {
                win.hide().map_err(|e| format!("任务悬浮球隐藏失败: {e}"))?;
                Ok(())
            } else {
                task_overlay_create_sync(app).map(|_| ())
            }
        }
        None => task_overlay_show(app).await.map(|_| ()),
    }
}

/// 任务悬浮球：拖拽到新屏幕坐标（x,y 为窗口左上角，由前端上报）。
#[tauri::command]
fn task_overlay_move(app: tauri::AppHandle, x: f64, y: f64) -> Result<(), String> {
    use tauri::Manager;
    let win = app
        .get_webview_window(TASK_OVERLAY_LABEL)
        .ok_or_else(|| "任务悬浮球不存在，无法移动".to_string())?;
    win.set_position(tauri::LogicalPosition { x, y })
        .map_err(|e| format!("任务悬浮球移动失败: {e}"))
}

// ───────────── WP-C：任务悬浮球（沿用既有 task-overlay）+ 居中对话浮窗（conversation-float）─────────────
//
// 分工（这条分工决定了下面每个函数的形状，别改）：
//   · 网关（core）建不了 Tauri 窗口 —— 它没有 Tauri 上下文。所以「窗口是否真的出现」
//     这件事只能由壳回答：core 的 `taskBall.show/hide/focusConversation` 通过
//     `task_ball::TaskBallHost` trait 回调进来，`created` 是**这里**算出来的真实值。
//   · 前端**不许**用 `window.__TAURI__.core.invoke`（PRD 约束 5：桌面能力必须走
//     gateway RPC）。webview 只说 `rpc.call('taskBall.show')`，链路由 core → trait → 这里。
//
// 为什么复用既有 `task-overlay` 而不是新建 `task-ball`：
//   仓里已经有 `TASK_OVERLAY_LABEL = "task-overlay"`（120×120 / 透明 / 置顶 / 不进任务栏）
//   与 `task_overlay_show/hide/toggle/move` 四命令，再复制一套就是**第三个同构窗口**，
//   两个球会同时出现在右下角。本轮只把这条既有链路接通，不新增 label。
//
// 唯一的「新窗口」是 `conversation-float`：居中、有边框、可缩放、**不置顶**
// （置顶会在用户别处写代码时永久遮挡，与「不打断当前应用」的产品意图相反）。
//
// 硬约束：
//   · 端口一律取生效网关端口 `gateway_port()`（单一事实源：D-2 覆盖/附着解析，
//     回退 `marguerite_core::gateway::DEFAULT_PORT`），不硬编码；
//   · 两个 show 都必须幂等：已存在则 show(+focus) 复用，**不重建**（重建会丢掉已渲染
//     的对话、滚动位置与运行中的回合）。

const CONVERSATION_FLOAT_LABEL: &str = "conversation-float";
/// 浮窗尺寸上限：再大就成了「另一个主窗口」。
const CONVERSATION_FLOAT_MAX_W: f64 = 720.0;
const CONVERSATION_FLOAT_MAX_H: f64 = 560.0;
/// 居中时两侧合计留白（左右/上下各 48px），让浮窗永远不贴边。
const CONVERSATION_FLOAT_INSET: f64 = 96.0;
/// 浮窗尺寸下限：再小放不下「消息区 + 输入框」。
const CONVERSATION_FLOAT_MIN_W: f64 = 360.0;
const CONVERSATION_FLOAT_MIN_H: f64 = 280.0;

/// 对话浮窗 URL；`session` 非空时带上 `?session=<key>`，浮窗据此直接进该会话。
fn conversation_float_url(session: &str) -> String {
    let base = format!(
        "http://localhost:{}/control/conversation-float",
        gateway_port()
    );
    let key = session.trim();
    if key.is_empty() {
        base
    } else {
        format!("{base}?session={}", encode_query_value(key))
    }
}

/// 最小的查询参数编码：只转义会破坏 URL 结构的字节。
///
/// 刻意**保留 `:`**：会话键形如 `agent:main:webchat:ui-abc`，冒号在查询串里合法，
/// 编码成 `%3A` 只会让人工排查日志时多一次解码。
fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// 对话浮窗缺省几何：工作区居中，尺寸随工作区收缩但有上下限。
///
/// 返回 `(x, y, w, h)`；无显示器信息时按 1280×800 的假想工作区居中
/// （与 `task_overlay_default_position` 一致：宁可给出可预期的常量，也不返回零矩形）。
fn conversation_float_geometry(workarea: Option<(f64, f64, f64, f64)>) -> (f64, f64, f64, f64) {
    let (x, y, ww, wh) = workarea.unwrap_or((0.0, 0.0, 1280.0, 800.0));
    // `.min(ww)` 兜住「工作区比下限还小」的极端情况：此时宁可贴边，也不要溢出屏幕。
    let w = (ww - CONVERSATION_FLOAT_INSET)
        .clamp(CONVERSATION_FLOAT_MIN_W, CONVERSATION_FLOAT_MAX_W)
        .min(ww);
    let h = (wh - CONVERSATION_FLOAT_INSET)
        .clamp(CONVERSATION_FLOAT_MIN_H, CONVERSATION_FLOAT_MAX_H)
        .min(wh);
    (x + (ww - w) / 2.0, y + (wh - h) / 2.0, w, h)
}

/// 主显示器工作区（避开任务栏）；拿不到显示器时返回 `None`，由缺省位置兜底。
fn primary_workarea(app: &tauri::AppHandle) -> Option<(f64, f64, f64, f64)> {
    match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let area = monitor.work_area();
            Some((
                area.position.x as f64,
                area.position.y as f64,
                area.size.width as f64,
                area.size.height as f64,
            ))
        }
        _ => None,
    }
}

/// 对话浮窗操作的返回：复用与新建都会 `focused=true`
/// （语义就是「把浮窗端到用户面前」，没聚焦等于没完成）。
#[derive(serde::Serialize)]
struct ConversationFloatOp {
    created: bool,
    focused: bool,
    label: String,
}

/// 创建 / 唤起对话浮窗的同步实现（trait 调用方在网关线程上直接调用）。
///
/// ⚠️ 2026-11-10：原先这里还有一个 `conversation_float_show` 命令包装器（async），零调用方、
/// `capabilities/*` 刻意不给授权、`build.rs` 也不生成它的权限文件，已按审计结论删除。
/// **「Windows 上同步建 WebView2 会死锁（真机表现为整窗白屏）」这条约束没有随它消失**：
/// 任何新命令若创建 webview，命令层必须是 `async`，回归锁见
/// `creation_commands_stay_async_to_avoid_windows_webview_deadlock`。
fn conversation_float_create(
    app: tauri::AppHandle,
    session: Option<String>,
) -> Result<ConversationFloatOp, String> {
    use tauri::Manager;
    use tauri::WebviewWindowBuilder;

    let key = session.unwrap_or_default().trim().to_string();

    if let Some(win) = app.get_webview_window(CONVERSATION_FLOAT_LABEL) {
        win.show().map_err(|e| format!("对话浮窗显示失败: {e}"))?;
        win.unminimize()
            .map_err(|e| format!("对话浮窗还原失败: {e}"))?;
        win.set_focus()
            .map_err(|e| format!("对话浮窗聚焦失败: {e}"))?;
        if !key.is_empty() {
            let url = conversation_float_url(&key)
                .parse()
                .map_err(|e| format!("非法对话浮窗 URL: {e}"))?;
            win.navigate(url)
                .map_err(|e| format!("对话浮窗切换会话失败: {e}"))?;
        }
        return Ok(ConversationFloatOp {
            created: false,
            focused: true,
            label: CONVERSATION_FLOAT_LABEL.into(),
        });
    }

    let (x, y, w, h) = conversation_float_geometry(primary_workarea(&app));

    let mut builder = WebviewWindowBuilder::new(
        &app,
        CONVERSATION_FLOAT_LABEL,
        tauri::WebviewUrl::External(
            conversation_float_url(&key)
                .parse()
                .map_err(|e| format!("非法对话浮窗 URL: {e}"))?,
        ),
    );
    // CDP 开关：参数必须与其它窗口逐字节相同，否则 WebView2 以 0x8007139F 拒绝启动。
    if let Some(args) = cdp_browser_args() {
        builder = builder.additional_browser_args(args);
    }
    let _win = builder
        .title("Marguerite Conversation")
    .inner_size(w, h)
    .min_inner_size(CONVERSATION_FLOAT_MIN_W, CONVERSATION_FLOAT_MIN_H)
    .position(x, y)
    .decorations(true)
    .resizable(true)
    .always_on_top(false)
    .skip_taskbar(false)
    .visible(true)
    .build()
    .map_err(|e| format!("对话浮窗创建失败: {e}"))?;
    _win.set_focus()
        .map_err(|e| format!("对话浮窗聚焦失败: {e}"))?;

    Ok(ConversationFloatOp {
        created: true,
        focused: true,
        label: CONVERSATION_FLOAT_LABEL.into(),
    })
}

// ───────────── WP-C：TaskBallHost 的壳侧实现（把 core 的 RPC 接到真窗口）─────────────
//
// 这一层存在的唯一理由：网关（core）跑在同一个进程里，但 `WebviewWindowBuilder` 是壳的
// API，core 不依赖 tauri 也不该依赖。于是 core 把「建窗」抽成 `TaskBallHost` trait，
// 启动时由这里注入实现 —— 既保住「桌面能力走 gateway RPC」这条约束，又不用把 tauri
// 拖进 core 的依赖图。
//
// 正确性要求（比编译通过重要）：
//   · `show()` 返回的 created 必须是**真的新建了窗口**。core 会把它原样回给
//     `taskBall.show` 的调用方，PRD C1 的 `{created:true}` 断言就建立在这个值上；
//     这里若"乐观"给 true，会在没有球的机器上全绿 —— 正是这轮要消灭的假成功。
//   · 创建失败一律 `Err(String)`（core 转成 `ok:false` + 错误码），**不许** `Ok(false)` 蒙过去。
struct TauriTaskBallHost {
    app: tauri::AppHandle,
}

impl TauriTaskBallHost {
    fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl marguerite_core::gateway::task_ball::TaskBallHost for TauriTaskBallHost {
    fn show(&self) -> Result<bool, String> {
        // 复用既有 task-overlay 窗口（label 不新增第二个球），created 由壳如实回答。
        // 这里在非主线程（core 网关线程）调用同步创建实现；主线程同步建 WebView2 会死锁，
        // 所以任何命令层入口一律 async。
        task_overlay_create_sync(self.app.clone()).map(|op| op.created)
    }

    fn hide(&self) -> Result<bool, String> {
        use tauri::Manager;
        // `existed` 必须在 hide **之前**取：契约要的是「窗口本来在不在」，
        // 不是「这次调用有没有成功」（后者恒真，等于没信息）。
        let existed = self.app.get_webview_window(TASK_OVERLAY_LABEL).is_some();
        task_overlay_hide(self.app.clone())?;
        Ok(existed)
    }

    fn focus_conversation(&self, session: Option<&str>) -> Result<bool, String> {
        let key = session.unwrap_or_default().trim().to_string();
        // 已存在则 show + 聚焦复用并回 created=false（重建会丢掉正在跑的对话）。
        // 聚焦在命令内部完成（show → unminimize → set_focus），这里不重复做。
        Ok(conversation_float_create(
            self.app.clone(),
            if key.is_empty() { None } else { Some(key) },
        )?
        .created)
    }

    fn visible(&self) -> (bool, bool) {
        use tauri::Manager;
        let visible_of = |label: &str| {
            self.app
                .get_webview_window(label)
                .map(|win| win.is_visible().unwrap_or(false))
                .unwrap_or(false)
        };
        (
            visible_of(TASK_OVERLAY_LABEL),
            visible_of(CONVERSATION_FLOAT_LABEL),
        )
    }
}

// ───────────── 多屏窗口编排：WindowHost 的壳侧实现 ─────────────
//
// core 的 `window.*` RPC 只认 `WindowHost` 接口；真正建窗 / 挪窗 / 枚举屏幕的 API
// 在壳里。这里把两者接起来，并守住三条与「假成功」直接相关的纪律：
//   · `created` / `existed` 必须如实回答「这次真的建了 / 之前真的在」；
//   · 失败一律 `Err(String)`（core 转成 ok:false + 错误码），不许用 Ok 蒙过去；
//   · 建窗必须在**非主线程**发起 —— WebView2 的创建要主线程事件循环泵消息，在主
//     线程里同步建窗会死锁（命令层因此一律 async）。所以每个操作都放到一条短命
//     工作线程上，调用方带超时取结果：主线程卡住时网关线程不会无限期挂住。

use marguerite_core::gateway::window_host::{
    MonitorInfo as HostMonitorInfo, OpenOutcome as HostOpenOutcome, WindowHost as CoreWindowHost,
    WindowInfo as HostWindowInfo,
};

/// 窗口操作超时：主线程在这段时间内没有回话就如实回失败。
const WINDOW_OP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// 视图窗口缺省尺寸（逻辑像素；未指定 rect / monitor 时在主屏工作区居中）。
const VIEW_WINDOW_DEFAULT_W: f64 = 1280.0;
const VIEW_WINDOW_DEFAULT_H: f64 = 820.0;

struct TauriWindowHost {
    app: tauri::AppHandle,
}

impl TauriWindowHost {
    fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }

    /// 在一条短命工作线程上执行 `work`（保证不在主线程），带超时取回结果。
    fn run_blocking<R: Send + 'static>(
        op: &'static str,
        work: impl FnOnce() -> Result<R, String> + Send + 'static,
    ) -> Result<R, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name(format!("marguerite-window-{op}"))
            .spawn(move || {
                // 接收方可能已超时放弃：结果无处可送，线程正常收尾。
                if tx.send(work()).is_err() {
                    eprintln!("[window] {op} 的结果无人接收（调用方已超时）");
                }
            })
            .map_err(|e| format!("启动窗口操作线程失败: {e}"))?;
        match rx.recv_timeout(WINDOW_OP_TIMEOUT) {
            Ok(result) => result,
            Err(_) => Err(format!(
                "窗口操作 {op} 在 {} 秒内没有完成（主线程未响应）",
                WINDOW_OP_TIMEOUT.as_secs()
            )),
        }
    }
}

/// 控制台基址（与主窗口 / 悬浮球同一口径：生效网关端口）。
fn control_base_url() -> String {
    format!("http://localhost:{}/control", gateway_port())
}

/// 从窗口当前 URL 还原它加载的控制台路由（`/deck`）；不是控制台地址就回空串。
fn route_of_url(url: &tauri::Url, base: &str) -> String {
    let Some(rest) = url.as_str().strip_prefix(base) else {
        return String::new();
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    if path.is_empty() {
        "/".to_string()
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

/// 屏幕在枚举列表里的序号（按物理原点 + 尺寸匹配；匹配不到回 None）。
fn monitor_index_of(
    monitors: &[tauri::Monitor],
    target: &tauri::Monitor,
) -> Option<u32> {
    let key = |m: &tauri::Monitor| {
        (
            m.position().x,
            m.position().y,
            m.size().width,
            m.size().height,
        )
    };
    let want = key(target);
    monitors
        .iter()
        .position(|m| key(m) == want)
        .map(|index| index as u32)
}

/// 目标几何（**物理像素**）：指定屏幕 → 铺满该屏工作区；未指定 → 主屏工作区居中。
///
/// 用物理坐标而不是逻辑坐标：混合 DPI 的多屏布局里，逻辑坐标的换算取决于窗口落在
/// 哪块屏，写错一个系数窗口就飞到屏幕外；物理坐标是屏幕工作区的原样。
fn monitor_geometry(
    monitors: &[tauri::Monitor],
    monitor: Option<u32>,
) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    let target = monitor
        .and_then(|index| monitors.get(index as usize))
        .or_else(|| monitors.first())?;
    let work = target.work_area();
    if monitor.is_some() {
        return Some((
            tauri::PhysicalPosition::new(work.position.x, work.position.y),
            tauri::PhysicalSize::new(work.size.width, work.size.height),
        ));
    }
    let scale = if target.scale_factor() > 0.0 {
        target.scale_factor()
    } else {
        1.0
    };
    let width = ((VIEW_WINDOW_DEFAULT_W * scale).round() as u32).min(work.size.width);
    let height = ((VIEW_WINDOW_DEFAULT_H * scale).round() as u32).min(work.size.height);
    let x = work.position.x + (work.size.width as i32 - width as i32) / 2;
    let y = work.position.y + (work.size.height as i32 - height as i32) / 2;
    Some((
        tauri::PhysicalPosition::new(x, y),
        tauri::PhysicalSize::new(width, height),
    ))
}

impl CoreWindowHost for TauriWindowHost {
    fn monitors(&self) -> Result<Vec<HostMonitorInfo>, String> {
        let app = self.app.clone();
        Self::run_blocking("monitors", move || {
            let list = app
                .available_monitors()
                .map_err(|e| format!("枚举屏幕失败: {e}"))?;
            let primary = app.primary_monitor().ok().flatten();
            let key = |m: &tauri::Monitor| {
                (
                    m.position().x,
                    m.position().y,
                    m.size().width,
                    m.size().height,
                )
            };
            let primary_key = primary.as_ref().map(key);
            Ok(list
                .iter()
                .enumerate()
                .map(|(index, m)| {
                    let work = m.work_area();
                    HostMonitorInfo {
                        index: index as u32,
                        name: m.name().cloned().unwrap_or_default(),
                        primary: primary_key == Some(key(m)),
                        position: (m.position().x, m.position().y),
                        size: (m.size().width, m.size().height),
                        scale_factor: m.scale_factor(),
                        work_area: (work.position.x, work.position.y, work.size.width, work.size.height),
                    }
                })
                .collect())
        })
    }

    fn list(&self) -> Result<Vec<HostWindowInfo>, String> {
        let app = self.app.clone();
        Self::run_blocking("list", move || {
            use tauri::Manager;
            let monitors = app.available_monitors().unwrap_or_default();
            let base = control_base_url();
            let mut windows = Vec::new();
            for (label, win) in app.webview_windows() {
                let route = win
                    .url()
                    .ok()
                    .map(|url| route_of_url(&url, &base))
                    .unwrap_or_default();
                let monitor = win
                    .current_monitor()
                    .ok()
                    .flatten()
                    .and_then(|m| monitor_index_of(&monitors, &m));
                windows.push(HostWindowInfo {
                    label,
                    title: win.title().unwrap_or_default(),
                    route,
                    visible: win.is_visible().unwrap_or(false),
                    always_on_top: win.is_always_on_top().unwrap_or(false),
                    monitor,
                    position: win.outer_position().ok().map(|p| (p.x, p.y)),
                    size: win.outer_size().ok().map(|s| (s.width, s.height)),
                });
            }
            // HashMap 迭代顺序不稳定：按 label 排序，面板与回读才有可复现的顺序。
            windows.sort_by(|a, b| a.label.cmp(&b.label));
            Ok(windows)
        })
    }

    fn open(
        &self,
        view: &str,
        label: &str,
        monitor: Option<u32>,
        rect: Option<(f64, f64, f64, f64)>,
    ) -> Result<HostOpenOutcome, String> {
        let app = self.app.clone();
        let view = view.to_string();
        let label = label.to_string();
        Self::run_blocking("open", move || {
            use tauri::Manager;
            use tauri::WebviewWindowBuilder;
            let monitors = app.available_monitors().unwrap_or_default();
            if let Some(win) = app.get_webview_window(&label) {
                win.show()
                    .map_err(|e| format!("窗口 {label} 显示失败: {e}"))?;
                win.unminimize()
                    .map_err(|e| format!("窗口 {label} 取消最小化失败: {e}"))?;
                win.set_focus()
                    .map_err(|e| format!("窗口 {label} 聚焦失败: {e}"))?;
                let now = win
                    .current_monitor()
                    .ok()
                    .flatten()
                    .and_then(|m| monitor_index_of(&monitors, &m));
                // 复用既有窗口：如实回 created:false（重建会丢掉窗口里正在跑的东西）。
                return Ok(HostOpenOutcome {
                    created: false,
                    label,
                    view,
                    monitor: now,
                });
            }

            let url = format!("{}{}", control_base_url(), view);
            let mut builder = WebviewWindowBuilder::new(
                &app,
                &label,
                tauri::WebviewUrl::External(
                    url.parse()
                        .map_err(|e| format!("非法控制台 URL {url}: {e}"))?,
                ),
            );
            // CDP 开关：参数必须与其它窗口逐字节相同，否则 WebView2 以 0x8007139F 拒绝启动。
            if let Some(args) = cdp_browser_args() {
                builder = builder.additional_browser_args(args);
            }
            builder = builder
                .title(format!("Marguerite {view}"))
                .decorations(true)
                .resizable(true)
                .visible(true)
                .skip_taskbar(false);
            match rect {
                Some((x, y, w, h)) => {
                    builder = builder.position(x, y).inner_size(w, h);
                }
                None => {
                    builder = builder.inner_size(VIEW_WINDOW_DEFAULT_W, VIEW_WINDOW_DEFAULT_H);
                }
            }
            let win = builder
                .build()
                .map_err(|e| format!("视图窗口 {label} 创建失败: {e}"))?;
            // 没有显式 rect 时按屏幕工作区落位（物理像素，混合 DPI 下不会错位）。
            if rect.is_none() {
                if let Some((pos, size)) = monitor_geometry(&monitors, monitor) {
                    win.set_position(pos)
                        .map_err(|e| format!("窗口 {label} 落位失败: {e}"))?;
                    win.set_size(size)
                        .map_err(|e| format!("窗口 {label} 尺寸设置失败: {e}"))?;
                }
            }
            // created 的真值来自窗口表，而不是「build() 没报错」。
            let created = app.get_webview_window(&label).is_some();
            if !created {
                return Err(format!("窗口 {label} 创建调用返回成功，但窗口表里没有它"));
            }
            let now = win
                .current_monitor()
                .ok()
                .flatten()
                .and_then(|m| monitor_index_of(&monitors, &m));
            Ok(HostOpenOutcome {
                created,
                label,
                view,
                monitor: now,
            })
        })
    }

    fn place(
        &self,
        label: &str,
        monitor: u32,
        rect: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), String> {
        let app = self.app.clone();
        let label = label.to_string();
        Self::run_blocking("place", move || {
            use tauri::Manager;
            let win = app
                .get_webview_window(&label)
                .ok_or_else(|| format!("窗口 {label} 不存在"))?;
            let monitors = app
                .available_monitors()
                .map_err(|e| format!("枚举屏幕失败: {e}"))?;
            // 挪动必须可见才谈得上「落在哪块屏」，core 的回读也才有意义。
            win.show()
                .map_err(|e| format!("窗口 {label} 显示失败: {e}"))?;
            win.unminimize()
                .map_err(|e| format!("窗口 {label} 取消最小化失败: {e}"))?;
            match rect {
                Some((x, y, w, h)) => {
                    win.set_position(tauri::LogicalPosition::new(x, y))
                        .map_err(|e| format!("窗口 {label} 落位失败: {e}"))?;
                    win.set_size(tauri::LogicalSize::new(w, h))
                        .map_err(|e| format!("窗口 {label} 尺寸设置失败: {e}"))?;
                }
                None => {
                    let (pos, size) = monitor_geometry(&monitors, Some(monitor))
                        .ok_or_else(|| "没有可用的屏幕".to_string())?;
                    win.set_position(pos)
                        .map_err(|e| format!("窗口 {label} 落位失败: {e}"))?;
                    win.set_size(size)
                        .map_err(|e| format!("窗口 {label} 尺寸设置失败: {e}"))?;
                }
            }
            Ok(())
        })
    }

    fn close(&self, label: &str) -> Result<bool, String> {
        let app = self.app.clone();
        let label = label.to_string();
        Self::run_blocking("close", move || {
            use tauri::Manager;
            let Some(win) = app.get_webview_window(&label) else {
                // 本来就不在：如实回 existed:false，不制造幂等假象。
                return Ok(false);
            };
            // destroy 而不是 close：视图窗口没有待保存状态，而 close 会被页面的
            // closeRequested 处理拦截，拦截后 core 的回读会判「关了又没关」。
            win.destroy()
                .map_err(|e| format!("窗口 {label} 关闭失败: {e}"))?;
            Ok(true)
        })
    }
}

/// 经验视图（序列化给前端）
#[derive(serde::Serialize)]
struct ExperienceView {
    id: i64,
    kind: String,
    title: String,
    body: String,
    tags: Vec<String>,
    validated: bool,
}

/// 记录一条经验（踩坑 / 决策 / 解法），供自进化沉淀
#[tauri::command]
fn record_experience(
    state: State<'_, Arc<AppState>>,
    kind: String,
    title: String,
    body: String,
    tags: Vec<String>,
    signature: String,
) -> Result<i64, String> {
    let mut ev = state.evolution.lock().map_err(|e| e.to_string())?;
    let k = ExperienceKind::from_kind_str(&kind);
    ev.ledger
        .record(k, &title, &body, &tags, &signature)
        .map_err(|e| e.to_string())
}

/// 语义召回相关经验（自进化：执行前先读历史）
#[tauri::command]
fn search_experience(
    state: State<'_, Arc<AppState>>,
    query: String,
    limit: usize,
) -> Result<Vec<ExperienceView>, String> {
    let ev = state.evolution.lock().map_err(|e| e.to_string())?;
    let list = ev.ledger.search(&query, limit).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|e| ExperienceView {
            id: e.id,
            kind: e.kind.as_str().to_string(),
            title: e.title,
            body: e.body,
            tags: e.tags,
            validated: e.validated,
        })
        .collect())
}

/// 模型档案视图（序列化给前端）
#[derive(serde::Serialize)]
struct ModelProfileView {
    id: String,
    label: String,
    provider: String,
    model: String,
    kind: String,
    is_active: bool,
    is_copilot: bool,
}

/// 模型选择器整体状态视图
#[derive(serde::Serialize)]
struct ModelStateView {
    active: Option<String>,
    copilot: Option<String>,
    profiles: Vec<ModelProfileView>,
}

/// 列出全部模型档案（标注主/副模型）—— 供顶栏选择器渲染
#[tauri::command]
fn model_list(state: State<Arc<AppState>>) -> Result<ModelStateView, String> {
    let sel = state.model_selector.lock().map_err(|e| e.to_string())?;
    let reg = sel.registry();
    let profiles = reg
        .list()
        .iter()
        .map(|p| ModelProfileView {
            id: p.id.clone(),
            label: p.label.clone(),
            provider: p.provider.clone(),
            model: p.model.clone(),
            kind: match p.kind {
                ProfileKind::Cloud => "cloud",
                ProfileKind::Local => "local",
                ProfileKind::Custom => "custom",
            }
            .to_string(),
            is_active: reg.active == p.id,
            is_copilot: reg.copilot.as_deref() == Some(&p.id),
        })
        .collect();
    Ok(ModelStateView {
        active: Some(reg.active.clone()),
        copilot: reg.copilot.clone(),
        profiles,
    })
}

/// 切换主模型（即时生效，写入 models.json）
#[tauri::command]
fn model_use(state: State<Arc<AppState>>, id: String) -> Result<(), String> {
    let mut sel = state.model_selector.lock().map_err(|e| e.to_string())?;
    sel.use_active(&id).map_err(|e| e.to_string())
}

/// 设置 / 关闭 Bloom 副模型
#[tauri::command]
fn model_copilot(state: State<Arc<AppState>>, id: Option<String>) -> Result<(), String> {
    let mut sel = state.model_selector.lock().map_err(|e| e.to_string())?;
    sel.use_copilot(id).map_err(|e| e.to_string())
}

/// 删除模型档案（至少保留一个）
#[tauri::command]
fn model_remove(state: State<Arc<AppState>>, id: String) -> Result<(), String> {
    let mut sel = state.model_selector.lock().map_err(|e| e.to_string())?;
    sel.remove(&id).map(|_| ()).map_err(|e| e.to_string())
}

/// 新增自定义 API 接入点（api_key 非空前自动 AES-256-GCM 加密落盘）
#[tauri::command]
#[allow(clippy::too_many_arguments)] // 参数由前端 model_add 调用契约固定
fn model_add(
    state: State<Arc<AppState>>,
    id: String,
    label: String,
    provider: String,
    base_url: String,
    model: String,
    api_key: String,
    kind: String,
) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("接入点 ID 不可为空".into());
    }
    if base_url.trim().is_empty() || model.trim().is_empty() {
        return Err("基址(base_url)与模型名(model)不可为空".into());
    }
    let stored_key = if api_key.is_empty() {
        String::new()
    } else if byok::is_encrypted(&api_key) {
        api_key
    } else {
        byok::encrypt_api_key(&api_key).map_err(|e| e.to_string())?
    };
    let profile = ModelProfile {
        id: id.clone(),
        label: if label.trim().is_empty() {
            id.clone()
        } else {
            label.trim().to_string()
        },
        provider: if provider.trim().is_empty() {
            "custom".into()
        } else {
            provider.trim().to_string()
        },
        base_url: base_url.trim().to_string(),
        api_key: stored_key,
        // GUI 的「添加接入点」表单只收**密钥本体**，不收集环境变量名，故这里显式留空。
        // 留空 = 该档案不声明 env 来源，运行期只用上面的加密密钥；
        // 设置页里选「使用环境变量」走的是 `llmProfile.activate` 的另一条路径。
        api_key_env: String::new(),
        model: model.trim().to_string(),
        kind: match kind.as_str() {
            "local" => ProfileKind::Local,
            "custom" => ProfileKind::Custom,
            _ => ProfileKind::Cloud,
        },
        builtin: false,
        temperature: 0.7,
        max_tokens: 4096,
        tier: marguerite_core::model::tier::ModelTier::Balanced,
        tier_caps: marguerite_core::model::tier::TierCaps::default(),
        // GUI 里手工添加的档案**没有**声明过档位能力（caps 是 Default 填充的），
        // 故必须显式给 false：路由准入据此区分「未声明（信任档位、标记未验证）」
        // 与「已声明（用 caps 严格卡线）」。若给 true，会把默认均衡档当成作者的
        // 严格声明，把该档案错误地卡在旗舰候选链之外。
        tier_caps_declared: false,
        // GUI「添加接入点」表单没有多模态勾选项：显式写入 `Default`（全 false + declared=false），
        // 语义是「用户未声明」→ 运行期按 provider/model 名做保守自动识别（见 registry::recognize）；
        // 若这里省略字段，`ModelProfile` 的构造会直接编译失败（真机 2026-10-23 构建阻断）。
        capabilities: marguerite_core::model::registry::ModelCapabilities::default(),
        // GUI「添加接入点」表单暂不提供协议选择，默认 chat。
        // 需要 responses 的用户走设置页 / `marguerite model add --wire-api responses`，
        // 那两条路径都会把这个字段写进同一个 models.json。
        wire_api: marguerite_core::model::wire::WireApi::Chat,
        // 新增的协议能力声明：手工添加的接入点未声明任何能力，走 Default。
        capability: Default::default(),
        deprecated: None,
    };
    let mut sel = state.model_selector.lock().map_err(|e| e.to_string())?;
    sel.add(profile).map_err(|e| e.to_string())
}

/// 返回 models.json 绝对路径（供前端展示/调试）
#[tauri::command]
fn model_path() -> String {
    marguerite_core::model::selector::models_path()
        .to_string_lossy()
        .to_string()
}

// ───────────── P2/GUI 对齐：doctor / mcp / skills / session / exec / sandbox ─────────────

/// 将持久化 ModelConfig 转换为 LLMConfig（供 Fleet 等模块使用）
fn model_config_to_llm(
    m: &marguerite_core::persistence::config::ModelConfig,
) -> marguerite_core::model::llm::LLMConfig {
    use marguerite_core::model::llm::LLMConfig;
    use marguerite_core::model::thinking::{ThinkingEffort, CONTEXT_WINDOW_DEFAULT};
    // provider id → 协议走唯一事实源（与引擎侧同一处映射）。
    // 此前这份副本连字面量 "anthropic" 都不认，一律落进 Custom。
    let provider =
        marguerite_core::model::provider_protocol::provider_for_id(&m.provider, &m.base_url);
    LLMConfig {
        provider,
        model: m.model_name.clone(),
        api_key: m.api_key.clone(),
        base_url: m.base_url.clone(),
        max_tokens: 4096,
        temperature: 0.7,
        timeout_secs: 120,
        thinking: ThinkingEffort::Off,
        context_window: CONTEXT_WINDOW_DEFAULT,
        // 协议随 `config.yaml` 的 `[model] wire_api`；缺省 Chat。
        wire_api: m.wire_api,
        // 配置文件未声明协议级能力时走 Default（不按模型名猜测）。
        capability: Default::default(),
    }
}

#[derive(serde::Serialize)]
struct DoctorCheckView {
    name: String,
    ok: bool,
    detail: String,
    hint: String,
}

#[derive(serde::Serialize)]
struct DoctorReportView {
    os: String,
    arch: String,
    config_dir: String,
    model_name: String,
    model_provider: String,
    api_key_configured: bool,
    mcp_servers: usize,
    skills_dir: String,
    checks: Vec<DoctorCheckView>,
    total: usize,
    passed: usize,
    failed: usize,
    status: String,
}

/// 轻量运行时状态（供前端首次加载时判断是否需要引导配置）
#[tauri::command]
fn runtime_status() -> Result<serde_json::Value, String> {
    let config = marguerite_core::model::selector::apply_effective_model(
        &Config::load().unwrap_or_default(),
    );
    let key_ok = !config.model.api_key.is_empty();
    let config_exists = Config::config_path().exists();
    Ok(serde_json::json!({
        "api_key_configured": key_ok,
        "model_provider": format!("{:?}", config.model.provider),
        "model_name": config.model.model_name,
        "first_run": !config_exists,
        // 健康版本可读不等于 /control/ 可用；只认启动恢复循环的双证据状态。
        "gateway_ready": GATEWAY_READY.load(std::sync::atomic::Ordering::SeqCst),
    }))
}

/// 系统诊断（对齐 `marguerite doctor`）
#[tauri::command]
fn doctor_check(state: State<'_, Arc<AppState>>) -> DoctorReportView {
    let config = marguerite_core::model::selector::apply_effective_model(
        &Config::load().unwrap_or_default(),
    );
    let config_dir = Config::config_dir();
    let key_ok = !config.model.api_key.is_empty();

    let mut checks: Vec<DoctorCheckView> = Vec::new();

    // 配置目录
    checks.push(DoctorCheckView {
        name: "config".into(),
        ok: config_dir.exists(),
        detail: config_dir.display().to_string(),
        hint: if config_dir.exists() {
            String::new()
        } else {
            "配置目录不存在".into()
        },
    });

    // API Key
    checks.push(DoctorCheckView {
        name: "api_key".into(),
        ok: key_ok,
        detail: if key_ok {
            "已配置".into()
        } else {
            "未配置".into()
        },
        hint: if key_ok {
            String::new()
        } else {
            "运行 marguerite model use 配置 API Key".into()
        },
    });

    // MCP
    checks.push(DoctorCheckView {
        name: "mcp".into(),
        ok: true,
        detail: format!("{} 个 MCP 服务器", config.mcp.servers.len()),
        hint: String::new(),
    });

    // 技能目录
    let skills_path = std::path::Path::new(&config.skills.skills_dir);
    let skills_ok = skills_path.exists();
    checks.push(DoctorCheckView {
        name: "skills".into(),
        ok: skills_ok,
        detail: format!(
            "{} ({})",
            config.skills.skills_dir,
            if skills_ok { "存在" } else { "不存在" }
        ),
        hint: if skills_ok {
            String::new()
        } else {
            "技能目录不存在，将使用内置技能".into()
        },
    });

    // 沙箱
    checks.push(DoctorCheckView {
        name: "sandbox".into(),
        ok: true,
        detail: match std::env::consts::OS {
            "linux" => "Landlock 已支持".into(),
            "macos" => "Seatbelt 已支持".into(),
            _ => "当前平台只读降级（符合安全约束）".into(),
        },
        hint: String::new(),
    });

    // 引擎
    let engine = marguerite_core::orchestration::Orchestrator::new(config.clone());
    let engine_ok = engine.tool_count() > 0;
    checks.push(DoctorCheckView {
        name: "engine".into(),
        ok: engine_ok,
        detail: format!(
            "tools={} research_docs={} automations={}",
            engine.tool_count(),
            engine.research_doc_count(),
            engine.list_automations().len()
        ),
        hint: if engine_ok {
            String::new()
        } else {
            "引擎未注册任何工具".into()
        },
    });

    // ── P0 S3：插件真源组（让「声明了但没实现」在 doctor 里可见）──
    let manifests = snapshot_plugin_manifests(&state);
    let declarative = manifests.iter().filter(|m| m.is_declarative_only()).count();
    let native = manifests.len() - declarative;
    let manifest_diags: Vec<marguerite_core::plugins::ManifestDiagnostic> =
        manifests.iter().flat_map(|m| m.validate()).collect();
    let manifest_ok = !manifests.is_empty() && manifest_diags.is_empty();
    checks.push(DoctorCheckView {
        name: "plugin.manifest".into(),
        // detail 口径与 S3 测试/UI 一致：先报「N 份中多少 declarative-only」，再报诊断。
        detail: format!(
            "{} 份清单：{} declarative-only / {} native；validate 诊断 {} 条",
            manifests.len(),
            declarative,
            native,
            manifest_diags.len()
        ),
        ok: manifest_ok,
        hint: if manifests.is_empty() {
            "未装载到任何 plugin manifest（plugins/manifests 目录缺失？）".into()
        } else if manifest_diags.is_empty() {
            format!("{declarative} 份清单均为纯声明式（无 entry / permissions），原生实现尚未接入")
        } else {
            manifest_diags
                .iter()
                .map(|d| format!("[{}] {}: {}", d.code, d.manifest, d.message))
                .collect::<Vec<_>>()
                .join("; ")
        },
    });

    // patch 层摘要（S2 只读装载结果）
    let patch_summary = state
        .plugin_patch_summary
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let patch_diags = patch_summary
        .as_ref()
        .map(|s| s.diagnostics.len())
        .unwrap_or(0);
    checks.push(DoctorCheckView {
        name: "plugin.patch".into(),
        ok: patch_summary
            .as_ref()
            .is_some_and(|summary| summary.diagnostics.is_empty()),
        detail: match &patch_summary {
            Some(s) => format!("{} 条 patch；诊断 {} 条", s.total, s.diagnostics.len()),
            None => "未装载（未找到 plugins/patches）".into(),
        },
        hint: match (&patch_summary, patch_diags) {
            (None, _) => "patch 层未装载（plugins/patches 目录缺失或未启用）".into(),
            (Some(_), 0) => "patch 层装载无诊断".into(),
            (Some(s), _) => s
                .diagnostics
                .iter()
                .map(|d| format!("[{}] {}: {}", d.code, d.target, d.message))
                .collect::<Vec<_>>()
                .join("; "),
        },
    });

    let total = checks.len();
    let passed = checks.iter().filter(|c| c.ok).count();
    let failed = total - passed;
    let status = if failed == 0 { "ok" } else { "degraded" }.to_string();

    DoctorReportView {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        config_dir: config_dir.display().to_string(),
        model_name: config.model.model_name.clone(),
        model_provider: format!("{:?}", config.model.provider),
        api_key_configured: key_ok,
        mcp_servers: config.mcp.servers.len(),
        skills_dir: config.skills.skills_dir.clone(),
        checks,
        total,
        passed,
        failed,
        status,
    }
}

// ── 工具链探测（toolchain_probe，2026-11-30，方案 A）─────────────────────
// CodingWorkspace 四张目标卡片的真实探测源。设计见
// docs/design/toolchain-detection-2026-11-30.md，返回形状与该稿 §3 一致，
// 并按任务要求补了 `unchecked`（探测超时 / 失败时返回，绝不写成 missing）。
//
// 诚实规则（回归锁见 `toolchain_probe_*` 测试）：
// - 只读、无副作用：不写注册表、不改文件、不启动任何常驻进程；
// - 单个目标超时（每目标 10s）或 spawn 失败时，该目标返回 `unchecked` +
//   原因，不写成 `missing`，更不写成 `detected`；
// - iOS 在非 macOS 平台上直接返回 `unsupported`（平台事实，不是未安装）；
// - 微信开发者工具只认“候选路径”（见 `WECHAT_DEVTOOLS_CANDIDATE_DIRS`），
//   候选命中只报 `partial`，绝不报 `detected`——候选路径未经 Windows 实测确认；
// - 命令是 async，只 spawn 子进程、不创建任何 WebView：与
//   `task_overlay_create` 的 WebView2 死锁问题无关（该问题只发生在同步命令
//   建 WebView2 时）；子进程走 tokio::process + 超时，超时即 kill。
// - `probed_at` 用 std-only 的 `format_iso_utc` 生成（仓库没有 chrono/time 依赖）。

/// 单条探测命令的超时（秒）。四目标并发探测，最坏总耗时约 10s。
const TOOLCHAIN_PROBE_TIMEOUT_SECS: u64 = 10;

/// 单个目标的探测状态。序列化为小写字符串，与前端 `ToolchainState` 对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum ToolchainTargetState {
    Detected,
    Missing,
    Partial,
    Unsupported,
    Unchecked,
}

/// 单项探测检查（label + 是否通过）。前端探测后用它替换默认清单；
/// 某目标返回空 checks 时前端保留既有清单（见 useToolchainProbe）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolchainProbeCheck {
    label: String,
    done: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolchainTargetProbe {
    id: &'static str,
    state: ToolchainTargetState,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    checks: Vec<ToolchainProbeCheck>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolchainProbeResult {
    probed_at: String,
    targets: Vec<ToolchainTargetProbe>,
}

/// 单条探测命令的执行结果。
enum ProbeRunOutcome {
    /// 命令跑完（含非 0 退出码）。
    Ran(std::process::Output),
    /// spawn 失败（命令不存在等；`io::Error` 文案原样保留，便于定位）。
    SpawnFailed(String),
    /// 超时：子进程已被 kill（`kill_on_drop(true)`）。
    TimedOut,
}

/// 带超时跑一条探测命令。Windows 上 `.bat` / `.cmd`（如 gradle / npm）的
/// 解析由 std::process 按 PATHEXT 处理，无需手动包 cmd.exe。
async fn run_probe_command(program: &str, args: &[&str]) -> ProbeRunOutcome {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);
    match tokio::time::timeout(
        std::time::Duration::from_secs(TOOLCHAIN_PROBE_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    {
        Ok(Ok(output)) => ProbeRunOutcome::Ran(output),
        Ok(Err(e)) => ProbeRunOutcome::SpawnFailed(e.to_string()),
        Err(_) => ProbeRunOutcome::TimedOut,
    }
}

/// 取命令 stdout 的首个非空行（`--version` 类输出），截断到 200 字符防刷屏。
fn first_stdout_line(output: &std::process::Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

/// `node --version` 输出 `v22.12.0`；`npm --version` 输出 `10.9.0`。
/// 非数字开头的一律返回 None（不把别的文案当版本号）。
fn parse_plain_version(line: &str) -> Option<String> {
    let v = line.trim().strip_prefix('v').unwrap_or(line.trim());
    let first = v.chars().next()?;
    if !first.is_ascii_digit() {
        return None;
    }
    Some(v.split_whitespace().next().unwrap_or(v).to_string())
}

/// `gradle --version` 的版本行是 `Gradle 8.5`（前后还有分隔线，先找行再取词）。
fn parse_gradle_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("Gradle "))
        .and_then(|l| l.split_whitespace().nth(1))
        .map(str::to_string)
}

fn probe_check(label: &str, done: bool) -> ToolchainProbeCheck {
    ToolchainProbeCheck {
        label: label.to_string(),
        done,
    }
}

/// 探测未完成的目标：状态 `unchecked` + 原因，绝不写成 `missing`。
fn unchecked_target(id: &'static str, reason: &str) -> ToolchainTargetProbe {
    ToolchainTargetProbe {
        id,
        state: ToolchainTargetState::Unchecked,
        detail: format!("Probe did not complete: {reason} (unknown, not missing)."),
        version: None,
        checks: Vec::new(),
    }
}

/// 当前 UTC 时刻的 ISO 8601（`2026-11-30T00:53:20Z`）。std-only：仓库没有
/// chrono/time 依赖；纯函数 `format_iso_utc` 便于单测。
fn iso_utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_iso_utc(secs)
}

fn format_iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Howard Hinnant 的 civil-from-days 算法（公有领域算法）的 std-only 实现：
/// 把 Unix 纪元起的天数换算为 (年, 月, 日)。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

async fn probe_web() -> ToolchainTargetProbe {
    let (node, npm) = tokio::join!(
        run_probe_command("node", &["--version"]),
        run_probe_command("npm", &["--version"]),
    );
    if matches!(node, ProbeRunOutcome::TimedOut) || matches!(npm, ProbeRunOutcome::TimedOut) {
        return unchecked_target("web", "node / npm probe timed out after 10s");
    }
    let node_version = match &node {
        ProbeRunOutcome::Ran(o) if o.status.success() => parse_plain_version(&first_stdout_line(o)),
        _ => None,
    };
    let npm_version = match &npm {
        ProbeRunOutcome::Ran(o) if o.status.success() => parse_plain_version(&first_stdout_line(o)),
        _ => None,
    };
    // invoke 能到达本命令，本身就证明跑在 Tauri 桌面壳里。
    let checks = vec![
        probe_check("Node available", node_version.is_some()),
        probe_check("npm available", npm_version.is_some()),
        probe_check("Tauri desktop shell", true),
    ];
    match (node_version, npm_version) {
        (Some(node_v), Some(npm_v)) => ToolchainTargetProbe {
            id: "web",
            state: ToolchainTargetState::Detected,
            detail: format!("Node v{node_v} and npm {npm_v} found on PATH."),
            version: Some(node_v),
            checks,
        },
        (Some(node_v), None) => ToolchainTargetProbe {
            id: "web",
            state: ToolchainTargetState::Partial,
            detail: format!("Node v{node_v} found on PATH, but npm was not found."),
            version: Some(node_v),
            checks,
        },
        (None, Some(npm_v)) => ToolchainTargetProbe {
            id: "web",
            state: ToolchainTargetState::Partial,
            detail: format!("npm {npm_v} found on PATH, but node was not found."),
            version: None,
            checks,
        },
        (None, None) => ToolchainTargetProbe {
            id: "web",
            state: ToolchainTargetState::Missing,
            detail: "node and npm were not found on PATH.".to_string(),
            version: None,
            checks,
        },
    }
}

/// 从环境变量找 Android SDK 目录（存在才算）。只做 metadata 检查，不读内容。
async fn android_sdk_dir() -> Option<std::path::PathBuf> {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(dir) = std::env::var(var) {
            let path = std::path::PathBuf::from(dir);
            if tokio::fs::metadata(&path).await.is_ok() {
                return Some(path);
            }
        }
    }
    None
}

async fn probe_android() -> ToolchainTargetProbe {
    // 模拟器是 best-effort：它超时 / 不在 PATH 不影响目标状态（只影响检查行）。
    let (gradle, emulator) = tokio::join!(
        run_probe_command("gradle", &["--version"]),
        run_probe_command("emulator", &["-list-avds"]),
    );
    if matches!(gradle, ProbeRunOutcome::TimedOut) {
        return unchecked_target("android", "gradle probe timed out after 10s");
    }
    let gradle_version = match &gradle {
        ProbeRunOutcome::Ran(o) if o.status.success() => {
            parse_gradle_version(&String::from_utf8_lossy(&o.stdout))
        }
        _ => None,
    };
    let sdk_dir = android_sdk_dir().await;
    let (emulator_found, avd_count) = match &emulator {
        ProbeRunOutcome::Ran(o) if o.status.success() => (
            true,
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count(),
        ),
        _ => (false, 0),
    };
    let checks = vec![
        probe_check("Gradle installed", gradle_version.is_some()),
        probe_check("Android SDK directory present", sdk_dir.is_some()),
        probe_check("Emulator AVD configured", avd_count > 0),
    ];
    if let Some(version) = gradle_version {
        let emulator_note = if emulator_found {
            format!("; {avd_count} emulator AVD(s) listed")
        } else {
            "; emulator not on PATH".to_string()
        };
        ToolchainTargetProbe {
            id: "android",
            state: ToolchainTargetState::Detected,
            detail: format!("Gradle {version} found on PATH{emulator_note}."),
            version: Some(version),
            checks,
        }
    } else if let Some(dir) = sdk_dir {
        ToolchainTargetProbe {
            id: "android",
            state: ToolchainTargetState::Partial,
            detail: format!(
                "Android SDK found at {} but Gradle is not on PATH.",
                dir.display()
            ),
            version: None,
            checks,
        }
    } else {
        ToolchainTargetProbe {
            id: "android",
            state: ToolchainTargetState::Missing,
            detail: "Gradle not found on PATH and no Android SDK directory (ANDROID_HOME / ANDROID_SDK_ROOT) found."
                .to_string(),
            version: None,
            checks,
        }
    }
}

/// 微信开发者工具安装目录的**候选路径**——未经 Windows 本机实测确认。
///
/// - 以下路径只是“安装程序默认会装到的地方”的候选写法，不是已核实的事实；
///   实测确认前不得把其中任何一条当作确定路径，也不得据此报 `detected`。
/// - 用户可设 `WECHAT_DEVTOOLS_PATH` 环境变量指定真实安装目录（优先于候选，
///   命中即报 `detected`，因为那是用户明确给出的路径）。
/// - 候选命中只报 `partial`（见 `wechat_state_for_candidate_hit`）；候选
///   未命中报 `missing`，但 detail 必须写明“候选路径未经实测确认，可能漏检”。
/// - 不查 PATH 里的 `cli`：`cli` 这个名字太通用，误报风险高于收益。
///
/// Windows 实测确认后，把核实过的路径替换本表，并在实现说明里记录实测结果。
const WECHAT_DEVTOOLS_CANDIDATE_DIRS: &[&str] = &[
    // Windows 默认安装位置（候选，未实测确认）。
    "C:\\Program Files (x86)\\Tencent\\微信web开发者工具",
    "C:\\Program Files\\Tencent\\微信web开发者工具",
];

/// 候选路径命中时的状态：只能是 `partial`，绝不能是 `detected`。
/// 候选路径本身未经 Windows 实测确认，不能当作“已确认安装”。
fn wechat_state_for_candidate_hit(hit: bool) -> ToolchainTargetState {
    if hit {
        ToolchainTargetState::Partial
    } else {
        ToolchainTargetState::Missing
    }
}

async fn probe_wechat() -> ToolchainTargetProbe {
    let cli_name = if cfg!(target_os = "windows") {
        "cli.bat"
    } else {
        "cli"
    };
    // 1. 环境变量覆盖：用户明确给出的路径，命中即 detected。
    if let Ok(dir) = std::env::var("WECHAT_DEVTOOLS_PATH") {
        if !dir.trim().is_empty() {
            let cli = std::path::PathBuf::from(&dir).join(cli_name);
            if tokio::fs::metadata(&cli).await.is_ok() {
                return ToolchainTargetProbe {
                    id: "wechat",
                    state: ToolchainTargetState::Detected,
                    detail: format!("WeChat DevTools found at WECHAT_DEVTOOLS_PATH ({}).", dir),
                    version: None,
                    checks: vec![
                        probe_check("WeChat DevTools directory found", true),
                        probe_check("DevTools CLI executable present", true),
                    ],
                };
            }
        }
    }
    // 2. 候选路径：命中只报 partial（路径未经实测确认）。
    for dir in WECHAT_DEVTOOLS_CANDIDATE_DIRS {
        let cli = std::path::PathBuf::from(dir).join(cli_name);
        if tokio::fs::metadata(&cli).await.is_ok() {
            return ToolchainTargetProbe {
                id: "wechat",
                state: wechat_state_for_candidate_hit(true),
                detail: format!(
                    "WeChat DevTools found at candidate path {dir} (candidate path, not yet verified on Windows — treat as unconfirmed)."
                ),
                version: None,
                checks: vec![
                    probe_check("WeChat DevTools directory found", true),
                    probe_check("DevTools CLI executable present", true),
                ],
            };
        }
    }
    ToolchainTargetProbe {
        id: "wechat",
        state: wechat_state_for_candidate_hit(false),
        detail: "WeChat DevTools not found at any candidate path; candidate paths are not yet verified on Windows, so this may miss a real install — confirm the actual install path on Windows first."
            .to_string(),
        version: None,
        checks: vec![
            probe_check("WeChat DevTools directory found", false),
            probe_check("DevTools CLI executable present", false),
        ],
    }
}

async fn probe_ios() -> ToolchainTargetProbe {
    // iOS 模拟器只在 macOS 上可用：非 macOS 直接报 unsupported（平台事实，
    // 不是未安装），不跑任何命令。
    if !cfg!(target_os = "macos") {
        return ToolchainTargetProbe {
            id: "ios",
            state: ToolchainTargetState::Unsupported,
            detail: "iOS Simulator is only available on macOS (unsupported on this platform, not missing)."
                .to_string(),
            version: None,
            checks: vec![probe_check("Simulator runtime available", false)],
        };
    }
    match run_probe_command("xcrun", &["simctl", "list", "devices", "available"]).await {
        ProbeRunOutcome::Ran(o) if o.status.success() => ToolchainTargetProbe {
            id: "ios",
            state: ToolchainTargetState::Detected,
            detail: "xcrun simctl is available.".to_string(),
            version: None,
            checks: vec![probe_check("Simulator runtime available", true)],
        },
        ProbeRunOutcome::Ran(o) => ToolchainTargetProbe {
            id: "ios",
            state: ToolchainTargetState::Missing,
            detail: format!(
                "xcrun simctl failed (exit code {}).",
                o.status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            ),
            version: None,
            checks: vec![probe_check("Simulator runtime available", false)],
        },
        ProbeRunOutcome::SpawnFailed(e) => ToolchainTargetProbe {
            id: "ios",
            state: ToolchainTargetState::Missing,
            detail: format!(
                "xcrun not found ({e}) — Xcode / Command Line Tools are not installed."
            ),
            version: None,
            checks: vec![probe_check("Simulator runtime available", false)],
        },
        ProbeRunOutcome::TimedOut => {
            unchecked_target("ios", "xcrun simctl probe timed out after 10s")
        }
    }
}

/// 探测四项目标工具链（只读、无副作用）。async 命令：探测走
/// tokio::process + 每目标 10s 超时，不阻塞、不建 WebView，与
/// `task_overlay_create` 的 WebView2 死锁问题无关。
#[tauri::command]
async fn toolchain_probe() -> Result<ToolchainProbeResult, String> {
    let (android, wechat, ios, web) =
        tokio::join!(probe_android(), probe_wechat(), probe_ios(), probe_web(),);
    Ok(ToolchainProbeResult {
        probed_at: iso_utc_now(),
        targets: vec![android, wechat, ios, web],
    })
}

#[derive(serde::Serialize)]
struct McpServerView {
    name: String,
    command: String,
    args: Vec<String>,
}

/// MCP 服务器列表（对齐 `marguerite mcp list`）
#[tauri::command]
fn mcp_list() -> Vec<McpServerView> {
    let config = Config::load().unwrap_or_default();
    config
        .mcp
        .servers
        .iter()
        .map(|s| McpServerView {
            name: s.name.clone(),
            command: s.command.clone(),
            args: s.args.clone(),
        })
        .collect()
}

#[derive(serde::Serialize)]
struct SkillView {
    name: String,
    description: String,
    version: String,
    author: String,
}

/// 技能列表（对齐 `marguerite skills list`）
#[tauri::command]
fn skills_list() -> Result<Vec<SkillView>, String> {
    let config = Config::load().unwrap_or_default();
    let loader = marguerite_core::skills::loader::SkillLoader::new(std::path::Path::new(
        &config.skills.skills_dir,
    ));
    let skills = loader.load_all().map_err(|e| e.to_string())?;
    Ok(skills
        .iter()
        .map(|s| SkillView {
            name: s.name.clone(),
            description: s.description.clone(),
            version: s.version.clone(),
            author: s.author.clone().unwrap_or_default(),
        })
        .collect())
}

/// 安装技能（对齐 `marguerite skills install <url>`）
#[tauri::command]
async fn skills_install(url: String) -> Result<SkillView, String> {
    let config = Config::load().unwrap_or_default();
    let loader = marguerite_core::skills::loader::SkillLoader::new(std::path::Path::new(
        &config.skills.skills_dir,
    ));
    let skill = loader
        .download_and_register(&url)
        .await
        .map_err(|e| e.to_string())?;
    Ok(SkillView {
        name: skill.name,
        description: skill.description,
        version: skill.version,
        author: skill.author.unwrap_or_default(),
    })
}

#[derive(serde::Serialize)]
struct SessionView {
    session_id: String,
    summary: String,
    message_count: usize,
    updated_at: String,
}

/// 会话列表（对齐 `marguerite session list`）
#[tauri::command]
fn session_list() -> Result<Vec<SessionView>, String> {
    let db_path = Config::config_dir().join("sessions.db");
    let mut manager = marguerite_core::persistence::session::SessionManager::new(&db_path);
    manager.init().map_err(|e| e.to_string())?;
    let sessions = manager.list_sessions(50).map_err(|e| e.to_string())?;
    Ok(sessions
        .into_iter()
        .map(|s| SessionView {
            session_id: s.session_id,
            summary: s.summary,
            message_count: s.message_count,
            updated_at: s.updated_at,
        })
        .collect())
}

/// 删除会话（对齐 `marguerite session delete <id>`）
#[tauri::command]
fn session_delete(id: String) -> Result<(), String> {
    let db_path = Config::config_dir().join("sessions.db");
    let mut manager = marguerite_core::persistence::session::SessionManager::new(&db_path);
    manager.init().map_err(|e| e.to_string())?;
    manager.delete_session(&id).map_err(|e| e.to_string())
}

/// 创建工作区子目录（用于"新建会话/项目"的落盘目录）
/// 红线修复：此前无后端命令 → 前端无法直接创建文件夹开始对话。
#[tauri::command]
fn create_workspace_folder(name: String) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("目录名不可为空".into());
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err("目录名不可包含路径分隔符或 ..".into());
    }
    let base = Config::data_dir().join("workspaces");
    let path = base.join(name.trim());
    std::fs::create_dir_all(&path)
        .map_err(|e| format!("创建工作区目录失败({}): {}", path.display(), e))?;
    Ok(path.display().to_string())
}

/// 保存模型路由配置（前端路由切换器写入 → config.yaml.model_routing）
/// 红线修复：此前无后端命令 → 前端"保存路由"必失败。
#[tauri::command]
fn routing_save(json: String) -> Result<(), String> {
    let routing: marguerite_core::persistence::config::ModelRoutingConfig =
        serde_json::from_str(&json).map_err(|e| format!("解析路由配置失败: {}", e))?;
    let mut cfg = Config::load().map_err(|e| e.to_string())?;
    cfg.model_routing = routing;
    cfg.save().map_err(|e| e.to_string())
}

/// modlens 视觉取证：图片(base64) → 结构化 JSON 文档（文字/阅读顺序/语义/版面）。
/// 无视觉模型时降级为元数据兜底（绝不静默失败，返回 source=metadata-fallback）。
#[tauri::command]
async fn modlens_analyze(
    state: State<'_, Arc<AppState>>,
    image_base64: String,
    hint: String,
) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image_base64.trim())
        .map_err(|e| format!("图片 base64 解码失败: {e}"))?;
    let doc = state.vision.analyze_document(&bytes, &hint).await;
    Ok(doc.to_json())
}

// ───────────── 扑克游戏大厅（Game Hall / 赌 Token）─────────────

/// 创建扑克房间，返回 room_id
#[tauri::command]
fn poker_create_room(
    state: State<'_, Arc<AppState>>,
    name: String,
    small_blind: i64,
    big_blind: i64,
) -> Result<String, String> {
    let mut hub = state.poker.lock().map_err(|e| e.to_string())?;
    Ok(hub.create_room(name, small_blind, big_blind))
}

/// 加入房间（人/AI），返回座位号
#[tauri::command]
fn poker_join_room(
    state: State<'_, Arc<AppState>>,
    room_id: String,
    player_name: String,
    tokens: i64,
    is_human: bool,
) -> Result<u32, String> {
    let mut hub = state.poker.lock().map_err(|e| e.to_string())?;
    hub.join_room(&room_id, player_name, tokens, is_human)
}

/// 开局（发牌 + 盲注）
#[tauri::command]
fn poker_start_room(state: State<'_, Arc<AppState>>, room_id: String) -> Result<(), String> {
    let mut hub = state.poker.lock().map_err(|e| e.to_string())?;
    hub.start_room(&room_id)
}

/// 玩家行动。action: "fold"|"check"|"call"|"raise"|"all_in"（amount 仅 raise 使用）
#[tauri::command]
fn poker_action(
    state: State<'_, Arc<AppState>>,
    room_id: String,
    seat: u32,
    action: String,
    amount: Option<i64>,
) -> Result<(), String> {
    use marguerite_core::poker::ActionKind;
    let kind = match action.as_str() {
        "fold" => ActionKind::Fold,
        "check" => ActionKind::Check,
        "call" => ActionKind::Call,
        "raise" => ActionKind::Raise,
        "all_in" => ActionKind::AllIn,
        other => return Err(format!("未知动作: {other}")),
    };
    let mut hub = state.poker.lock().map_err(|e| e.to_string())?;
    hub.act(&room_id, seat, kind, amount)
}

/// 房间状态快照（供 UI 轮询/刷新）
#[tauri::command]
fn poker_state(
    state: State<'_, Arc<AppState>>,
    room_id: String,
) -> Result<marguerite_core::poker::PokerRoom, String> {
    let hub = state.poker.lock().map_err(|e| e.to_string())?;
    hub.room(&room_id)
        .cloned()
        .ok_or_else(|| "房间不存在".into())
}

/// AI 座位自动行动：循环到轮到人类座位或牌局结束。
/// 简单策略：无注可跟时过牌（有对子以上则最小加注）；注额超过剩余 Token 时好牌全下否则弃牌；其余跟注。
#[tauri::command]
fn poker_auto(state: State<'_, Arc<AppState>>, room_id: String) -> Result<(), String> {
    use marguerite_core::poker::{evaluate_7, ActionKind};
    let mut hub = state.poker.lock().map_err(|e| e.to_string())?;
    for _ in 0..64 {
        let (hand_over, cur, is_human, to_call, tokens, has_pair, street_high, min_raise) = {
            let room = hub.room(&room_id).ok_or("房间不存在")?;
            let idx = room.current_seat as usize;
            let p = &room.players[idx];
            let has_pair = match (p.hole[0], p.hole[1]) {
                (Some(a), Some(b)) => evaluate_7([a, b], &room.board).category >= 1,
                _ => false,
            };
            (
                room.hand_over,
                room.current_seat,
                p.is_human,
                room.street_high - p.street_committed,
                p.tokens,
                has_pair,
                room.street_high,
                room.min_raise,
            )
        };
        if hand_over {
            return Ok(());
        }
        if is_human {
            return Ok(());
        }
        let (action, amount) = if to_call <= 0 {
            if has_pair && tokens > min_raise * 2 {
                (ActionKind::Raise, Some(street_high + min_raise))
            } else {
                (ActionKind::Check, None)
            }
        } else if to_call >= tokens {
            if has_pair {
                (ActionKind::AllIn, None)
            } else {
                (ActionKind::Fold, None)
            }
        } else {
            (ActionKind::Call, None)
        };
        hub.act(&room_id, cur, action, amount)?;
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct ExecResultView {
    stdout: String,
    stderr: String,
    exit_code: i32,
    decision: String,
    truncated: bool,
}

/// 沙箱命令执行（对齐 `marguerite exec -- <cmd>`）
#[tauri::command]
async fn exec_command(argv: Vec<String>) -> Result<ExecResultView, String> {
    use marguerite_core::mode::ModeKind;
    use marguerite_core::sandbox::Sandbox;
    let sandbox = Sandbox::new(std::path::Path::new("."));
    sandbox.set_interactive(false);
    let result = sandbox
        .execute(&argv, std::path::Path::new("."), ModeKind::Agent)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ExecResultView {
        stdout: result.stdout,
        stderr: result.stderr,
        exit_code: result.exit_code,
        decision: result.decision.to_string(),
        truncated: result.truncated,
    })
}

#[derive(serde::Serialize)]
struct SandboxInfoView {
    os: String,
    platform_support: String,
    workspace: String,
}

/// 沙箱状态信息（对齐 `marguerite sandbox workspace`）
#[tauri::command]
fn sandbox_info() -> SandboxInfoView {
    let support = match std::env::consts::OS {
        "linux" => "Landlock (完整沙箱)",
        "macos" => "Seatbelt (完整沙箱)",
        _ => "只读降级 (Windows)",
    };
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".into());
    SandboxInfoView {
        os: std::env::consts::OS.into(),
        platform_support: support.into(),
        workspace: cwd,
    }
}

// ───────────── P2/GUI 对齐：computer_use / kb / fleet / evolve / plugins ─────────────

/// 计算机操控（对齐 TUI/CLI computer_use 工具，三层架构）
#[tauri::command]
#[allow(clippy::too_many_arguments)] // 输入动作参数天然较多，Tauri 命令签名直传
async fn computer_use_action(
    action: String,
    x: Option<i64>,
    y: Option<i64>,
    x2: Option<i64>,
    y2: Option<i64>,
    dx: Option<i64>,
    dy: Option<i64>,
    text: Option<String>,
    key: Option<String>,
    mode: Option<String>,
    max_edge: Option<u32>,
) -> Result<String, String> {
    use marguerite_core::tools::computer_use::dispatch;
    use std::collections::HashMap;
    let mut args: HashMap<String, String> = HashMap::new();
    args.insert("action".into(), action);
    if let Some(v) = x {
        args.insert("x".into(), v.to_string());
    }
    if let Some(v) = y {
        args.insert("y".into(), v.to_string());
    }
    if let Some(v) = x2 {
        args.insert("x2".into(), v.to_string());
    }
    if let Some(v) = y2 {
        args.insert("y2".into(), v.to_string());
    }
    if let Some(v) = dx {
        args.insert("dx".into(), v.to_string());
    }
    if let Some(v) = dy {
        args.insert("dy".into(), v.to_string());
    }
    if let Some(v) = text {
        args.insert("text".into(), v);
    }
    if let Some(v) = key {
        args.insert("key".into(), v);
    }
    if let Some(v) = mode {
        args.insert("mode".into(), v);
    }
    if let Some(v) = max_edge {
        args.insert("max_edge".into(), v.to_string());
    }

    let result = dispatch(args, None).await.map_err(|e| e.to_string())?;
    match result {
        marguerite_core::agent::tool_cycle::ToolResult::Success { data, .. } => Ok(data),
        marguerite_core::agent::tool_cycle::ToolResult::Error { message, .. } => Err(message),
        _ => Err("未知结果类型".into()),
    }
}

#[derive(serde::Serialize)]
struct KbSearchResultView {
    doc_id: String,
    score: f64,
    text_preview: String,
}

fn load_kb_docs(path: &std::path::Path) -> Result<Vec<(String, String)>, String> {
    match std::fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content)
            .map_err(|error| format!("知识库文件解析失败（{}）: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("知识库文件读取失败（{}）: {error}", path.display())),
    }
}

/// 知识库检索（BM25 混合检索）
#[tauri::command]
fn kb_search(query: String, top_k: Option<usize>) -> Result<Vec<KbSearchResultView>, String> {
    use marguerite_core::kb::hybrid::HybridRetriever;
    use marguerite_core::kb::store::KnowledgeBase;
    // 从数据目录加载持久化 KB（若存在），否则返回空结果
    let data_dir = Config::data_dir();
    let kb_path = data_dir.join("kb_store.json");
    let mut kb = KnowledgeBase::new();
    for (title, text) in load_kb_docs(&kb_path)? {
        kb.add_document(&title, &text);
    }
    let retriever = HybridRetriever::new(kb);
    let results = retriever.retrieve(&query, top_k.unwrap_or(5));
    Ok(results
        .into_iter()
        .map(|r| KbSearchResultView {
            doc_id: r.doc_id,
            score: r.fused_score,
            text_preview: r.chunk.chars().take(200).collect(),
        })
        .collect())
}

/// 知识库添加文档（同时索引进知识图谱，供 kb_graph_view 可视化）
#[tauri::command]
fn kb_add(state: State<'_, Arc<AppState>>, title: String, text: String) -> Result<(), String> {
    let data_dir = Config::data_dir();
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let kb_path = data_dir.join("kb_store.json");
    let mut docs = load_kb_docs(&kb_path)?;
    docs.push((title.clone(), text.clone()));
    let json = serde_json::to_string_pretty(&docs).map_err(|e| e.to_string())?;
    marguerite_core::persistence::write_json_atomic(&kb_path, &json).map_err(|e| e.to_string())?;
    // 同步索引进内存知识图谱
    let mut graph = state.kb_graph.lock().map_err(|e| e.to_string())?;
    graph.index_document(&title, &text);
    Ok(())
}

#[derive(serde::Serialize)]
struct KbGraphNodeView {
    id: String,
    degree: usize,
}

#[derive(serde::Serialize)]
struct KbGraphEdgeView {
    from: String,
    to: String,
    kind: String,
    weight: f64,
}

#[derive(serde::Serialize)]
struct KbGraphView {
    nodes: Vec<KbGraphNodeView>,
    edges: Vec<KbGraphEdgeView>,
    entity_count: usize,
    edge_count: usize,
}

/// 知识图谱全量视图（节点 + 边），供前端 SVG 图谱面板渲染。
/// 懒加载：把持久化 KB（kb_store.json）中尚未索引的文档补进内存图谱。
#[tauri::command]
fn kb_graph_view(state: State<'_, Arc<AppState>>) -> Result<KbGraphView, String> {
    let mut graph = state.kb_graph.lock().map_err(|e| e.to_string())?;

    // 懒加载持久化 KB 文档（仅补索引尚未进图的 doc_id）
    let data_dir = Config::data_dir();
    let kb_path = data_dir.join("kb_store.json");
    for (title, text) in load_kb_docs(&kb_path)? {
        if graph.entities_in_document(&title).is_empty() {
            graph.index_document(&title, &text);
        }
    }

    // 计算度数（出/入边计数）
    let edges = graph.edges();
    let mut degree: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for e in edges {
        *degree.entry(e.from.clone()).or_insert(0) += 1;
        *degree.entry(e.to.clone()).or_insert(0) += 1;
    }
    let nodes: Vec<KbGraphNodeView> = graph
        .entities()
        .into_iter()
        .map(|id| KbGraphNodeView {
            degree: degree.get(id).copied().unwrap_or(0),
            id: id.to_string(),
        })
        .collect();
    let edges_view: Vec<KbGraphEdgeView> = edges
        .iter()
        .map(|e| KbGraphEdgeView {
            from: e.from.clone(),
            to: e.to.clone(),
            kind: e.kind.label().to_string(),
            weight: e.weight,
        })
        .collect();
    Ok(KbGraphView {
        entity_count: graph.entity_count(),
        edge_count: graph.edge_count(),
        nodes,
        edges: edges_view,
    })
}

/// 查询与某实体直接相连的邻居
#[tauri::command]
fn kb_graph_related(
    state: State<'_, Arc<AppState>>,
    entity: String,
) -> Result<Vec<String>, String> {
    let graph = state.kb_graph.lock().map_err(|e| e.to_string())?;
    Ok(graph.neighbors(&entity))
}

// ───────────── Daily Usage（Token 消费统计，原生内置）─────────────

/// 用量聚合（总量/输入/输出/会话/调用次数/分模型明细）。
/// 台账为进程级单例（`usage::init` 幂等），数据落盘 `~/.marguerite/usage.db`。
#[tauri::command]
fn usage_summary() -> Result<serde_json::Value, String> {
    marguerite_core::usage::init();
    Ok(marguerite_core::usage::status(&serde_json::json!({})))
}

/// 最近 N 天按日聚合（热力图/月度开销数据源），UTC 日边界。
#[tauri::command]
fn usage_daily(days: u32) -> Result<serde_json::Value, String> {
    marguerite_core::usage::init();
    Ok(marguerite_core::usage::daily(days))
}

// ───────────── 自动化 / 定时任务（automation 面板的真实后端）─────────────
//
// 为什么需要这一组（2026-10-21 审计）：桌面端 nav 里的「自动化」此前是
// `PlaceholderPanel`（"该模块正在开发中"），而 core 早已有完整的
// `crate::schedule::ScheduleStore`（Reminder CRUD + 持久化到 SQLite），
// WebUI 也有整套 `cron.*` RPC + CronView。也就是说**能力早就存在，只是桌面端没接**。
//
// 与网关的分工遵循既有约定：Tauri 做 dispatch + 序列化，`ScheduleStore` 持有状态。
// 这里刻意**复用同一个 store**（`open_default`），而不是另建一张表——
// 否则桌面端建的任务 WebUI/CLI 看不到，形成又一处"双配置源"。

/// 列表：全部定时任务（不按会话过滤；桌面端是单用户视角，需要看到全部）。
#[tauri::command]
fn cron_list() -> Result<serde_json::Value, String> {
    let store = marguerite_core::schedule::ScheduleStore::open_default()?;
    let items: Vec<serde_json::Value> = store
        .all()
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "session": r.session,
                "message": r.message,
                "trigger": trigger_to_json(&r.trigger),
                "created_at_ms": r.created_at_ms,
                "next_fire_ms": r.next_fire_ms,
                "fired": r.fired,
            })
        })
        .collect();
    Ok(serde_json::json!({ "items": items }))
}

fn trigger_to_json(t: &marguerite_core::schedule::ReminderTrigger) -> serde_json::Value {
    use marguerite_core::schedule::ReminderTrigger;
    match t {
        ReminderTrigger::After { seconds } => {
            serde_json::json!({ "kind": "after", "value": seconds })
        }
        ReminderTrigger::At { ts_ms } => serde_json::json!({ "kind": "at", "value": ts_ms }),
        ReminderTrigger::Every { interval_seconds } => {
            serde_json::json!({ "kind": "every", "value": interval_seconds })
        }
    }
}

/// 把前端传来的 `{kind, value}` 解析成触发方式。
///
/// 校验放在这里而不是只信前端：`every` 有 ≥300 秒下限（防误填 1 秒把库打爆），
/// `at` 必须是未来时刻。错误原样回传，不吞成"创建成功"。
fn parse_trigger(
    kind: &str,
    value: i64,
) -> Result<marguerite_core::schedule::ReminderTrigger, String> {
    use marguerite_core::schedule::ReminderTrigger;
    match kind {
        "after" => {
            if value <= 0 {
                return Err("延迟秒数必须大于 0".into());
            }
            Ok(ReminderTrigger::After {
                seconds: value as u64,
            })
        }
        "at" => Ok(ReminderTrigger::At { ts_ms: value }),
        "every" => {
            if value < 300 {
                return Err("间隔不得小于 300 秒（防误填导致频繁触发）".into());
            }
            Ok(ReminderTrigger::Every {
                interval_seconds: value as u64,
            })
        }
        other => Err(format!("未知触发类型：{other}（可选 after / at / every）")),
    }
}

/// 当前毫秒时间戳。
///
/// 刻意用 `std::time` 而不是引入 `chrono`：gui crate 没有 chrono 依赖，
/// 为一个时间戳加依赖不值得。时钟回拨时返回 0（而非 panic），
/// `ScheduleStore::register` 会据此报 `NotFuture`，错误可见。
/// 命名与更新模块的 `now_ms() -> u64` 区分：cron 的 `ScheduleStore` 契约是 i64 毫秒。
fn cron_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 新建定时任务。
#[tauri::command]
fn cron_create(
    session: String,
    message: String,
    kind: String,
    value: i64,
) -> Result<serde_json::Value, String> {
    let trigger = parse_trigger(&kind, value)?;
    let mut store = marguerite_core::schedule::ScheduleStore::open_default()?;
    let now = cron_now_ms();
    let r = store
        .register(&session, &message, trigger, now)
        .map_err(|e| format!("{e:?}"))?;
    Ok(serde_json::json!({
        "ok": true,
        "item": {
            "id": r.id,
            "session": r.session,
            "message": r.message,
            "trigger": trigger_to_json(&r.trigger),
            "created_at_ms": r.created_at_ms,
            "next_fire_ms": r.next_fire_ms,
            "fired": r.fired,
        }
    }))
}

/// 删除定时任务。返回是否真的删掉了（id 不存在 → false，不谎报成功）。
#[tauri::command]
fn cron_remove(id: String) -> Result<serde_json::Value, String> {
    let mut store = marguerite_core::schedule::ScheduleStore::open_default()?;
    let removed = store.cancel(&id);
    Ok(serde_json::json!({ "ok": removed, "id": id }))
}

/// 立即触发一次（不等计划时刻）。
///
/// 语义选择：**一次性任务触发后即删除**（after/at 的语义就是"到点提醒一次"），
/// 周期任务（every）只推进 `next_fire_ms` 而保留。这样"立即运行"不会在列表里
/// 留下一条永远不会再触发的死任务。
#[tauri::command]
fn cron_run(id: String) -> Result<serde_json::Value, String> {
    use marguerite_core::schedule::ReminderTrigger;
    let mut store = marguerite_core::schedule::ScheduleStore::open_default()?;
    let target = store.all().into_iter().find(|r| r.id == id);
    let Some(r) = target else {
        return Err(format!("未找到任务：{id}"));
    };
    let message = r.message.clone();
    let recurring = matches!(r.trigger, ReminderTrigger::Every { .. });
    if !recurring {
        store.cancel(&id);
    }
    Ok(serde_json::json!({
        "ok": true,
        "id": id,
        "message": message,
        "recurring": recurring,
        // 桌面端据此把提醒作为系统消息投进当前会话，而不是"静默成功"
        "delivered": true,
    }))
}

// ───────────── 回合结束通知（turn-ended）─────────────
//
// 为什么需要：长任务（深度推理、批量执行）动辄几分钟，用户会切去干别的，
// 回来才发现早跑完了 —— 或者更糟，一直等着。ChatGPT / Codex 桌面端都有这条。
//
// 为什么放在 Rust 侧发、而不是 webui 里直接调插件 JS：
//   webui 是纯浏览器包，**没有** `@tauri-apps/api`（静态 import 会让 vite build 失败，
//   见 `webui/src/utils/tauriBridge.ts` 的注释）。它只能用 `__TAURI_INTERNALS__.invoke`
//   调 command。所以这里提供一个 command，把通知能力封装在壳内。
//
// 为什么不在前端用 Web Notification API：WebView2 / WKWebView 上行为不一致，
// 窗口最小化时可能静默失败，且拿不到系统通知中心的历史。
#[tauri::command]
fn notify_turn_ended(app: tauri::AppHandle, title: String, body: String) -> Result<bool, String> {
    use tauri_plugin_notification::NotificationExt;
    // 空标题的通知在 Windows 上会被静默丢弃；显式拒绝，让前端知道没发出去。
    if title.trim().is_empty() {
        return Err("通知标题不能为空".into());
    }
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| format!("通知发送失败：{e}"))?;
    Ok(true)
}

/// 回合**暂停**在「等待用户裁决审批」时的系统通知。
///
/// 与 [`notify_turn_ended`] 走同一条通知链路（同一插件、同一空标题校验与
/// 错误映射），只是语义不同：回合没有失败，而是被阻塞在人的裁决上。
/// webui 侧只需 `invoke('notify_blocked', { title, body })`。
#[tauri::command]
fn notify_blocked(app: tauri::AppHandle, title: String, body: String) -> Result<bool, String> {
    notify_turn_ended(app, title, body)
}

// ───────────── 三档模型分层 + 会话预算（四端同源展示）─────────────

/// 档位决策 + 预算台账 + 各档候选链。
///
/// 与 CLI `marguerite model tier` / TUI 状态栏 / WebUI `model.tier.get` 同源，
/// 都读 `SessionState`；桌面端不能再自算一套，否则四端数字会对不上。
#[tauri::command]
fn model_tier_get() -> Result<serde_json::Value, String> {
    use marguerite_core::model::tier::{ModelTier, SessionState, TierRequest, TierRules};
    let s = SessionState::load();
    let rules = TierRules::from_embedded();
    // 预算已用/剩余取 `usage` 台账实测：会话态里的 used 字段全仓无人写入（恒 0），
    // 直接读会给出「剩余 100%」假读数（与 WebUI/CLI/TUI 的诚实性要求一致）。
    let snap = marguerite_core::usage::tightest_budget_snapshot();
    let budget = match &snap {
        Some(b) => s.budget.clone().with_measured_snapshot(
            b.tokens_cap,
            b.usd_cap,
            b.tokens_used,
            b.usd_used,
        ),
        None => s.budget.clone(),
    };
    let decision = s.resolve_tier_with(
        TierRequest::default(),
        snap.as_ref().map(|b| b.remaining_ratio),
    );
    Ok(serde_json::json!({
        "locked_tier": s.locked_tier.map(|t| t.as_str()),
        "thinking_effort": s.thinking_effort.reasoning_effort(),
        "effective_tier": decision.tier.as_str(),
        "tier_reasons": decision.why,
        "budget": {
            "tokens_cap": budget.tokens_cap,
            "usd_cap": budget.usd_cap,
            "tokens_used": budget.tokens_used,
            "usd_used": budget.usd_used,
            "remaining_ratio": budget.remaining_ratio(),
            "state": budget.state().as_str(),
            "budget_source": if snap.is_some() { "usage_ledger" } else { "session_state" },
        },
        "tiers": {
            "flagship": rules.chain_for(ModelTier::Flagship),
            "balanced": rules.chain_for(ModelTier::Balanced),
            "turbo": rules.chain_for(ModelTier::Turbo),
        }
    }))
}

/// 锁定档位（auto/none = 解除锁定）。返回最新档位，避免前端再读一次。
#[tauri::command]
fn model_tier_set(tier: String) -> Result<serde_json::Value, String> {
    use marguerite_core::model::tier::{ModelTier, SessionState};
    let mut s = SessionState::load();
    s.locked_tier = match tier.trim() {
        "" | "auto" | "none" => None,
        other => Some(ModelTier::parse(other)),
    };
    s.save().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "ok": true,
        "locked_tier": s.locked_tier.map(|t| t.as_str()),
        "effective_tier": s.effective_tier().as_str(),
    }))
}

// ───────────── Better Sidebar：文件树 / 编辑器 / 浏览器 ─────────────

#[derive(serde::Serialize)]
struct FsEntryView {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
}

/// 列目录。空路径默认到工作区根（data_dir/workspaces）。
#[tauri::command]
fn fs_list_dir(path: String) -> Result<Vec<FsEntryView>, String> {
    let base = Config::data_dir();
    let p = if path.trim().is_empty() {
        base.join("workspaces")
    } else {
        std::path::PathBuf::from(&path)
    };
    let _ = std::fs::create_dir_all(&p);
    let canon = p
        .canonicalize()
        .map_err(|e| format!("无法访问目录 {}: {}", p.display(), e))?;
    let mut entries: Vec<FsEntryView> = Vec::new();
    let rd = std::fs::read_dir(&canon).map_err(|e| format!("读取目录失败: {e}"))?;
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue; // 隐藏文件/目录不展示，保持树干净
        }
        let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let size = if is_dir {
            0
        } else {
            item.metadata().map(|m| m.len()).unwrap_or(0)
        };
        entries.push(FsEntryView {
            name,
            path: item.path().to_string_lossy().to_string(),
            is_dir,
            size,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

/// 读文本文件（>512KB 拒绝，防止 UI 卡死）
#[tauri::command]
fn fs_read_file(path: String) -> Result<String, String> {
    let meta = std::fs::metadata(&path).map_err(|e| format!("无法访问文件: {e}"))?;
    if meta.len() > 512 * 1024 {
        return Err("文件超过 512KB，请用外部编辑器打开".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("读取失败: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

/// 写文本文件（自动创建父目录）
#[tauri::command]
fn fs_write_file(path: String, content: String) -> Result<(), String> {
    if let Some(parent) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    std::fs::write(&path, content).map_err(|e| format!("写入失败: {e}"))
}

/// 创建目录（含父目录），支持中文路径
#[tauri::command]
fn fs_mkdir(path: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("路径不可为空".into());
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("创建目录失败: {e}"))
}

/// 删除文件或目录（目录递归删除）
#[tauri::command]
fn fs_delete(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("路径不存在".into());
    }
    if p.is_dir() {
        std::fs::remove_dir_all(p).map_err(|e| format!("删除目录失败: {e}"))
    } else {
        std::fs::remove_file(p).map_err(|e| format!("删除文件失败: {e}"))
    }
}

/// 启动视频下载器：桌面端「检查更新」与官网下载共用同一个可执行文件。
///
/// 有意做成「找不到就如实说找不到」：不尝试自动下载下载器本身（那会变成
/// 另一个静默失败点），而是把搜索过的路径一并回给前端，让用户能自己放到位。
#[tauri::command]
fn launch_downloader(url: Option<String>) -> Result<serde_json::Value, String> {
    let mut searched: Vec<String> = Vec::new();
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();

    if let Ok(explicit) = std::env::var("MARGUERITE_DOWNLOADER") {
        if !explicit.trim().is_empty() {
            candidates.push(std::path::PathBuf::from(explicit));
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("MargueriteDownloader.exe"));
            candidates.push(dir.join("downloader").join("MargueriteDownloader.exe"));
        }
    }

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let base = std::path::PathBuf::from(local).join("Marguerite");
        candidates.push(base.join("downloader").join("MargueriteDownloader.exe"));
        candidates.push(base.join("MargueriteDownloader.exe"));
    }

    for candidate in &candidates {
        searched.push(candidate.display().to_string());
        if !candidate.is_file() {
            continue;
        }

        let mut command = std::process::Command::new(candidate);
        if let Some(target) = url.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            command.arg("--url").arg(target);
        }

        match command.spawn() {
            Ok(child) => {
                return Ok(serde_json::json!({
                    "ok": true,
                    "launched": true,
                    "path": candidate.display().to_string(),
                    "pid": child.id(),
                }));
            }
            Err(err) => {
                return Ok(serde_json::json!({
                    "ok": false,
                    "launched": false,
                    "code": "SPAWN_FAILED",
                    "message": err.to_string(),
                    "path": candidate.display().to_string(),
                }));
            }
        }
    }

    Ok(serde_json::json!({
        "ok": false,
        "launched": false,
        "code": "NOT_FOUND",
        "searched": searched,
    }))
}

/// 在系统默认浏览器打开链接（仅 http/https）
#[tauri::command]
fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|e| format!("链接非法: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("仅支持带有效主机的 http/https 链接".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| format!("打开浏览器失败: {e}"))
}

// ───────────── 自动更新（Tauri Updater） ─────────────
//
// 两个薄命令：check_for_updates 查远程清单，download_and_install_update 下载并安装。
// 进度经 `update://download-progress` 事件推给前端；安装完成后前端弹窗引导重启。
// 签名密钥不硬编码——由 tauri.conf.json 的 updater 段 + TAURI_SIGNING_PRIVATE_KEY env var 提供。

/// 检查远端是否有新版本。有更新返回 {available:true, version, date, body}；
/// 无更新返回 {available:false}；网络/清单错误返回 {available:false, error:"..."}。
#[tauri::command]
async fn check_for_updates(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    if !edition::EDITION.allows_update_check() {
        return Ok(edition::update_disabled());
    }
    use tauri_plugin_updater::UpdaterExt;
    let builder = app.updater_builder();
    let updater = builder.build().map_err(|e| format!("updater init: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(serde_json::json!({
            "available": true,
            "version": update.version,
            "date": update.date.as_ref().map(|d| d.to_string()),
            "body": update.body.as_ref().map(|b| b.to_string()),
        })),
        Ok(None) => Ok(serde_json::json!({ "available": false })),
        Err(e) => Ok(serde_json::json!({
            "available": false,
            "error": e.to_string(),
        })),
    }
}

/// 下载并安装已检出的更新。下载过程中emit `update://download-progress`
/// 事件（payload: {chunk, total}；chunk 为累计已下载字节数，total 为服务端总字节数）。
/// 安装完成后不自动重启——由前端弹窗引导。
#[tauri::command]
async fn download_and_install_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    use tauri_plugin_updater::UpdaterExt;
    let builder = app.updater_builder();
    let updater = builder.build().map_err(|e| format!("updater init: {e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("check: {e}"))?
        .ok_or_else(|| "没有可用更新".to_string())?;

    let app_clone = app.clone();
    let mut downloaded = 0u64;
    update
        .download_and_install(
            move |chunk: usize, total: Option<u64>| {
                downloaded = downloaded.saturating_add(chunk as u64);
                let _ = app_clone.emit(
                    "update://download-progress",
                    serde_json::json!({ "chunk": downloaded, "total": total }),
                );
            },
            || {},
        )
        .await
        .map_err(|e| format!("download/install: {e}"))?;

    Ok(serde_json::json!({ "ok": true }))
}

/// 立即重启应用（更新下载完成后由前端弹窗调用）。
#[tauri::command]
fn restart_app(app: tauri::AppHandle) -> Result<(), String> {
    app.restart();
}

// ───────────── 更新可靠性：前置自检 / 可执行失败 / 回滚 / 诊断导出 ─────────────
//
// 用户反馈（2026-11-02）：更新卡在安装阶段、关掉安装程序后进不去软件。
// 原实现只有一个「下载并安装」薄命令，失败时只回一行 `download/install: ...`，
// 前端也没有安装包路径、日志、回滚入口。这里把更新拆成
//
//   自检 → 下载到本机 → 安装 → 下次启动恢复
//
// 四段，每段都留下可执行证据。安装阶段在 Windows 上会退出当前进程
// （tauri-plugin-updater 的既有语义），所以「安装失败」由下次启动的
// `update_recovery_state` 读取 pending 标记后告诉用户，而不是静默消失。

/// 更新至少需要的可用磁盘空间（1 GiB）。安装包 + 解压 + 旧版本 exe 备份。
const UPDATE_MIN_FREE_BYTES: u64 = 1_073_741_824;

/// 更新清单检查的总超时：清单只有几百字节，20 秒足够。
/// 超时按「渠道不可达」处理，绝不无限挂起。
const UPDATE_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// 安装包下载的总时长上限（含流式 body）。10 分钟覆盖约 100 MB 在 170 KB/s 的慢网。
/// 超时即干净失败（不落盘、不写 pending），绝不无限占用用户机器。
const UPDATE_DOWNLOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// 用户状态文件（相对 `Config::config_dir()`）：更新前后按「缺什么补什么」恢复。
const UPDATE_USER_STATE_FILES: &[&str] = &[
    "config.yaml",
    "models.json",
    "sessions.db",
    "sessions.db-wal",
    "sessions.db-shm",
];

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn updates_dir() -> std::path::PathBuf {
    Config::data_dir().join("updates")
}

fn pending_update_path() -> std::path::PathBuf {
    updates_dir().join("pending-update.json")
}

fn last_update_path() -> std::path::PathBuf {
    updates_dir().join("last-update.json")
}

fn update_log_path() -> std::path::PathBuf {
    updates_dir().join("last-update.log")
}

fn rollback_dir(version: &str) -> std::path::PathBuf {
    updates_dir().join("rollback").join(version)
}

fn append_update_log(line: &str) {
    use std::io::Write;
    let path = update_log_path();
    let result = (|| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建日志目录失败: {error}"))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| format!("打开日志失败: {error}"))?;
        writeln!(file, "[{}] {}", now_ms(), line).map_err(|error| format!("写入日志失败: {error}"))
    })();
    if let Err(error) = result {
        eprintln!("[update] 无法记录更新日志（{}）: {error}", path.display());
    }
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// 解析 `0.2.20` 形态的版本号。解析失败返回 `None`（不猜）。
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn version_is_newer(target: &str, current: &str) -> bool {
    match (parse_version(target), parse_version(current)) {
        (Some(t), Some(c)) => t > c,
        _ => false,
    }
}

fn version_target_matches_arch(target: &str) -> bool {
    let target = target.to_ascii_lowercase();
    if target.is_empty() {
        return true;
    }
    let arch = std::env::consts::ARCH.to_ascii_lowercase();
    let wanted = match arch.as_str() {
        "x86_64" => ["x86_64", "x64"].as_slice(),
        "aarch64" => ["aarch64", "arm64"].as_slice(),
        "x86" => ["i686", "x86"].as_slice(),
        _ => return true,
    };
    target.split('-').any(|segment| wanted.contains(&segment))
}

#[cfg(windows)]
#[allow(non_snake_case)]
fn disk_free_bytes(path: &std::path::Path) -> Option<u64> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    use std::os::windows::ffi::OsStrExt;

    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    let wide: Vec<u16> = probe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_to_caller = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_to_caller,
            &mut total,
            &mut total_free,
        )
    };
    (ok != 0).then_some(free_to_caller)
}

#[cfg(not(windows))]
fn disk_free_bytes(_path: &std::path::Path) -> Option<u64> {
    None
}

/// 写权限探针：真实创建并删除一个临时文件，而不是只看 `metadata().permissions()`。
fn write_probe(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建目录失败: {e}"))?;
    let probe = dir.join(format!(
        ".marguerite-update-probe-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::write(&probe, b"probe").map_err(|e| format!("写入失败: {e}"))?;
    std::fs::remove_file(&probe)
        .map_err(|e| format!("清理写入探针失败（{}）: {e}", probe.display()))
}

fn current_install_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(Config::data_dir)
}

/// 读本地网关 `/api/health` 的版本（生效端口）。读不到返回 `None`（不猜）。
fn gateway_health_version() -> Option<String> {
    let raw = fetch_health_probe(gateway_port(), std::time::Duration::from_millis(1500))?;
    let body = raw.split("\r\n\r\n").nth(1)?;
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value
        .get("version")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
}

#[derive(Debug, Clone, serde::Serialize)]
struct UpdatePreflightCheck {
    id: String,
    ok: bool,
    detail: String,
}

impl UpdatePreflightCheck {
    fn new(id: &str, ok: bool, detail: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            ok,
            detail: detail.into(),
        }
    }
}

/// 更新前自检的纯逻辑入口（输入已采集好的事实，便于单测）。
// 参数刻意保持「一个事实一个入参」：这个纯函数是三种失败路径（磁盘 / 写权限 /
// 任务）的唯一测试缝，拆成结构体只会多一层样板，不增加可读性。
#[allow(clippy::too_many_arguments)]
fn build_preflight_checks(
    current: &str,
    target: Option<&str>,
    target_platform: &str,
    install_dir: &std::path::Path,
    data_dir: &std::path::Path,
    free_bytes: Option<u64>,
    gateway_version: Option<&str>,
    running_tasks: usize,
    install_write: Result<(), String>,
    data_write: Result<(), String>,
) -> Vec<UpdatePreflightCheck> {
    let mut checks = Vec::new();

    let (version_ok, version_detail) = match target {
        Some(target) => {
            let newer = version_is_newer(target, current);
            let arch = version_target_matches_arch(target_platform);
            if !newer {
                (
                    false,
                    format!("目标版本 {target} 不比当前版本 {current} 新，已拒绝安装"),
                )
            } else if !arch {
                (
                    false,
                    format!(
                        "安装包平台 {target_platform} 与当前系统架构 {} 不匹配",
                        std::env::consts::ARCH
                    ),
                )
            } else {
                (true, format!("{current} → {target}"))
            }
        }
        None => (true, format!("已是最新版本（{current}）")),
    };
    checks.push(UpdatePreflightCheck::new(
        "version",
        version_ok,
        version_detail,
    ));

    let gateway_ok = matches!(gateway_version, Some(v) if v == current);
    let gateway_detail = match gateway_version {
        Some(v) if v == current => format!("网关版本一致（{v}）"),
        Some(v) => format!("网关版本 {v} 与桌面端 {current} 不一致，请先退出旧网关进程"),
        None => "本地网关 1.5 秒内没有响应，无法确认任务状态".to_string(),
    };
    checks.push(UpdatePreflightCheck::new(
        "gateway",
        gateway_ok,
        gateway_detail,
    ));

    checks.push(UpdatePreflightCheck::new(
        "tasks",
        running_tasks == 0,
        if running_tasks == 0 {
            "没有进行中的任务".to_string()
        } else {
            format!("有 {running_tasks} 个任务正在运行；更新会重启应用，请先等任务完成或停止它们")
        },
    ));

    let (disk_ok, disk_detail) = match free_bytes {
        Some(free) if free >= UPDATE_MIN_FREE_BYTES => (
            true,
            format!(
                "可用 {}（需要 {}）",
                human_bytes(free),
                human_bytes(UPDATE_MIN_FREE_BYTES)
            ),
        ),
        Some(free) => (
            false,
            format!(
                "可用 {}，至少需要 {}",
                human_bytes(free),
                human_bytes(UPDATE_MIN_FREE_BYTES)
            ),
        ),
        None => (
            false,
            format!(
                "无法读取 {} 的磁盘可用空间；请手动确认至少 {} 可用后重试",
                install_dir.display(),
                human_bytes(UPDATE_MIN_FREE_BYTES)
            ),
        ),
    };
    checks.push(UpdatePreflightCheck::new("disk", disk_ok, disk_detail));

    let mut write_errors: Vec<String> = Vec::new();
    if let Err(e) = install_write {
        write_errors.push(format!("安装目录 {}: {e}", install_dir.display()));
    }
    if let Err(e) = data_write {
        write_errors.push(format!("数据目录 {}: {e}", data_dir.display()));
    }
    checks.push(UpdatePreflightCheck::new(
        "write",
        write_errors.is_empty(),
        if write_errors.is_empty() {
            "安装目录与数据目录均可写".to_string()
        } else {
            write_errors.join("；")
        },
    ));

    checks
}

fn preflight_value(
    current: &str,
    available: bool,
    latest: Option<&str>,
    checks: &[UpdatePreflightCheck],
) -> serde_json::Value {
    let blocking: Vec<&str> = checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| c.id.as_str())
        .collect();
    serde_json::json!({
        "ok": blocking.is_empty(),
        "available": available,
        "currentVersion": current,
        "latestVersion": latest,
        "checks": checks,
        "blocking": blocking,
        "checkedAtMs": now_ms(),
    })
}

/// 更新前自检：版本兼容、网关版本、进行中任务、磁盘空间、写权限。
/// 不满足时返回 `ok:false` 与逐项 `checks`，前端据此告诉用户「缺什么」。
#[tauri::command]
async fn update_preflight(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    if !edition::EDITION.allows_update_check() {
        return Ok(edition::update_disabled());
    }
    use tauri_plugin_updater::UpdaterExt;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let install_dir = current_install_dir();
    let data_dir = Config::data_dir();

    let updater = app
        .updater_builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .build()
        .map_err(|e| format!("updater init: {e}"))?;
    let found = match updater.check().await {
        Ok(found) => found,
        Err(e) => {
            let code = classify_updater_error(&e.to_string());
            let checks = if code == "invalid_manifest" {
                vec![UpdatePreflightCheck::new(
                    "version",
                    false,
                    format!("更新清单的版本号无法解析，已拒绝下载：{e}"),
                )]
            } else {
                vec![UpdatePreflightCheck::new(
                    "source",
                    false,
                    format!(
                        "无法读取更新清单（网络或代理问题，{} 秒内未完成）：{e}",
                        UPDATE_CHECK_TIMEOUT.as_secs()
                    ),
                )]
            };
            append_update_log(&format!("preflight check failed code={code}: {e}"));
            return Ok(preflight_value(&current, false, None, &checks));
        }
    };

    let Some(update) = found else {
        let checks = vec![UpdatePreflightCheck::new(
            "version",
            true,
            format!("已是最新版本（{current}）"),
        )];
        return Ok(preflight_value(&current, false, None, &checks));
    };

    let target = update.version.clone();
    let target_platform = update.target.clone();
    let free = disk_free_bytes(&install_dir);
    let install_write = write_probe(&install_dir);
    let data_write = write_probe(&data_dir);
    let gateway_version = gateway_health_version();
    let running_tasks = marguerite_core::gateway::chat::running_sessions().len();

    let mut checks = build_preflight_checks(
        &current,
        Some(&target),
        &target_platform,
        &install_dir,
        &data_dir,
        free,
        gateway_version.as_deref(),
        running_tasks,
        install_write,
        data_write,
    );
    // 签名只能在拿到安装包字节后校验（minisign 覆盖的是文件内容）；
    // 下载前至少拒绝「清单根本没带签名」的更新，避免白下载一轮。
    let signature_present = !update.signature.trim().is_empty();
    checks.push(UpdatePreflightCheck::new(
        "signature",
        signature_present,
        if signature_present {
            "清单已携带签名；下载完成后、落盘前会校验签名与版本".to_string()
        } else {
            "更新清单缺少签名，已拒绝下载（无法证明安装包来自发布者）".to_string()
        },
    ));
    Ok(preflight_value(&current, true, Some(&target), &checks))
}

fn classify_updater_error(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if lower.contains("signature") || lower.contains("verify") || lower.contains("checksum") {
        "integrity_failed"
    } else if lower.contains("denied")
        || lower.contains("permission")
        || lower.contains("os error 5")
        || lower.contains("access is denied")
    {
        "install_permission"
    } else if lower.contains("timed out") || lower.contains("timeout") {
        "download_timeout"
    } else if lower.contains("semver")
        || (lower.contains("version") && lower.contains("invalid value"))
        || (lower.contains("version") && lower.contains("expected"))
        || (lower.contains("version") && lower.contains("parse"))
    {
        // 清单里的版本号不是合法 semver（例如 `nightly` / `1.2`）。
        // 这属于「清单内容坏了」，不是网络问题，必须给出不同的结论。
        "invalid_manifest"
    } else if lower.contains("status: 404")
        || lower.contains("status: 403")
        || lower.contains("network")
        || lower.contains("connect")
        || lower.contains("dns")
    {
        "source_unreachable"
    } else {
        "download_failed"
    }
}

/// 下载更新到本机固定路径（不触发安装）。失败时返回 `ok:false` + 可执行下一步；
/// 成功时返回真实落盘路径，供安装失败后手动重试。进度事件与旧命令一致：
/// `update://download-progress` 的 `chunk` 是累计已下载字节数，不是单块长度。
#[tauri::command]
async fn download_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    if !edition::EDITION.allows_update_check() {
        return Ok(edition::update_disabled());
    }
    use tauri_plugin_updater::UpdaterExt;
    let updater = app
        .updater_builder()
        .timeout(UPDATE_DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|e| format!("updater init: {e}"))?;
    let update = match updater.check().await {
        Ok(Some(update)) => update,
        Ok(None) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "no_update",
                "phase": "download",
                "error": "没有可用更新",
            }))
        }
        Err(e) => {
            let code = classify_updater_error(&e.to_string());
            append_update_log(&format!("check failed: {e}"));
            return Ok(serde_json::json!({
                "ok": false,
                "code": code,
                "phase": "download",
                "error": e.to_string(),
                "logPath": update_log_path().display().to_string(),
            }));
        }
    };

    let version = update.version.clone();
    let target = update.target.clone();
    let safe_target = target.replace(['/', '\\', ':'], "_");
    let path = updates_dir()
        .join("downloads")
        .join(format!("Marguerite_{version}_{safe_target}-setup.exe"));
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "disk_write_failed",
                "phase": "download",
                "error": format!("创建下载目录失败: {e}"),
                "logPath": update_log_path().display().to_string(),
            }));
        }
    }

    append_update_log(&format!(
        "download start version={version} target={target} dest={}",
        path.display()
    ));
    let app_for_progress = app.clone();
    let mut downloaded = 0u64;
    let bytes = match update
        .download(
            move |chunk: usize, total: Option<u64>| {
                downloaded = downloaded.saturating_add(chunk as u64);
                let _ = app_for_progress.emit(
                    "update://download-progress",
                    serde_json::json!({ "chunk": downloaded, "total": total }),
                );
            },
            || {},
        )
        .await
    {
        Ok(bytes) => bytes,
        Err(e) => {
            let code = classify_updater_error(&e.to_string());
            append_update_log(&format!("download failed: {e}"));
            return Ok(serde_json::json!({
                "ok": false,
                "code": code,
                "phase": "download",
                "error": e.to_string(),
                "installerPath": path.display().to_string(),
                "logPath": update_log_path().display().to_string(),
            }));
        }
    };

    if let Err(e) = write_installer_atomic(&path, &bytes) {
        append_update_log(&format!("save installer failed: {e}"));
        return Ok(serde_json::json!({
            "ok": false,
            "code": "disk_write_failed",
            "phase": "download",
            "error": format!("安装包保存失败: {e}"),
            "installerPath": path.display().to_string(),
            "logPath": update_log_path().display().to_string(),
        }));
    }

    append_update_log(&format!(
        "download ok version={version} bytes={} path={}",
        bytes.len(),
        path.display()
    ));

    let marker = serde_json::json!({
        "schema": 1,
        "phase": "downloaded",
        "previousVersion": env!("CARGO_PKG_VERSION"),
        "targetVersion": version,
        "installerPath": path.display().to_string(),
        "installerBytes": bytes.len() as u64,
        "signature": update.signature,
        "createdAtMs": now_ms(),
    });
    // pending 标记写失败时不能假装下载成功：否则界面显示“已就绪”，
    // 下次启动却读不到状态（下载完成但 pending 丢失）。删除刚落的安装包，
    // 让失败回到干净状态，用户重试一次即可。
    if let Err(e) = write_pending_marker(&marker) {
        let cleanup_error = std::fs::remove_file(&path)
            .err()
            .filter(|error| error.kind() != std::io::ErrorKind::NotFound)
            .map(|error| error.to_string());
        append_update_log(&format!(
            "pending marker write failed: {e}; installer cleanup: {cleanup_error:?}"
        ));
        let message = if let Some(cleanup_error) = cleanup_error.as_deref() {
            format!("安装包已下载，但更新状态写入失败：{e}；安装包清理也失败，请手动删除：{cleanup_error}")
        } else {
            format!("安装包已下载，但更新状态写入失败，已清理安装包：{e}")
        };
        return Ok(serde_json::json!({
            "ok": false,
            "code": "state_write_failed",
            "phase": "download",
            "error": message,
            "cleanupError": cleanup_error,
            "installerPath": path.display().to_string(),
            "logPath": update_log_path().display().to_string(),
        }));
    }

    Ok(serde_json::json!({
        "ok": true,
        "version": version,
        "path": path.display().to_string(),
        "bytes": bytes.len() as u64,
        "logPath": update_log_path().display().to_string(),
    }))
}

/// 备份用户状态：只在目标缺失时恢复，绝不覆盖用户更新后的新改动。
fn backup_user_state(dest_dir: &std::path::Path) -> Vec<String> {
    let mut copied = Vec::new();
    let _ = std::fs::create_dir_all(dest_dir);
    for name in UPDATE_USER_STATE_FILES {
        let src = Config::config_dir().join(name);
        if !src.is_file() {
            continue;
        }
        let dst = dest_dir.join(name);
        if std::fs::copy(&src, &dst).is_ok() {
            copied.push((*name).to_string());
        }
    }
    copied
}

fn restore_missing_user_state(backup_dir: &std::path::Path) -> Vec<String> {
    let mut restored = Vec::new();
    for name in UPDATE_USER_STATE_FILES {
        let src = backup_dir.join(name);
        if !src.is_file() {
            continue;
        }
        let dst = Config::config_dir().join(name);
        if dst.exists() {
            continue;
        }
        if std::fs::copy(&src, &dst).is_ok() {
            restored.push((*name).to_string());
        }
    }
    restored
}

fn read_pending_marker() -> Result<Option<serde_json::Value>, String> {
    let path = pending_update_path();
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取更新状态失败（{}）: {error}", path.display())),
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|error| format!("更新状态不是合法 JSON（{}）: {error}", path.display()))
}

/// 用同目录的完整临时文件替换目标；Windows 必须显式允许覆盖既有文件。
fn replace_file(tmp: &std::path::Path, target: &std::path::Path, what: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            #[link_name = "MoveFileExW"]
            fn move_file_ex_w(
                existing_file_name: *const u16,
                new_file_name: *const u16,
                flags: u32,
            ) -> i32;
        }
        use std::os::windows::ffi::OsStrExt;
        let from: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let to: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        const REPLACE_EXISTING_AND_WRITE_THROUGH: u32 = 0x1 | 0x8;
        let replaced = unsafe {
            move_file_ex_w(
                from.as_ptr(),
                to.as_ptr(),
                REPLACE_EXISTING_AND_WRITE_THROUGH,
            )
        };
        if replaced == 0 {
            Err(format!(
                "替换{what}失败（{}）: {}",
                target.display(),
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(tmp, target)
            .map_err(|error| format!("替换{what}失败（{}）: {error}", target.display()))
    }
}

/// 原子写 pending 标记：先写 `.json.tmp`，再 rename。
///
/// 为什么不能 `let _ = std::fs::write(...)`：标记是「下载完成 / 正在安装」的唯一
/// 持久证据。写失败被吞掉后，界面仍显示“已下载”，而下次启动读不到 pending，
/// 用户看到的是「更新包没了、也没提示」——这正是 pending 状态丢失。
fn write_pending_marker(marker: &serde_json::Value) -> Result<(), String> {
    let dir = updates_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建更新目录失败: {e}"))?;
    let text =
        serde_json::to_string_pretty(marker).map_err(|e| format!("序列化更新状态失败: {e}"))?;
    let target = pending_update_path();
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("写入更新状态失败: {e}"))?;
    replace_file(&tmp, &target, "更新状态").inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// 原子写安装包：先写 `.part`，校验字节数后再 rename 到最终路径。
///
/// 直接 `std::fs::write(最终路径)` 在进程被杀/断电时会留下**半个安装包**，
/// 而文件名看起来和完整包一模一样。`.part` 后缀让半包在文件系统层面就可识别，
/// 且只有校验通过的完整字节才会出现在最终路径上。
fn write_installer_atomic(target: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = target.with_extension("part");
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建下载目录失败: {e}"))?;
    }
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(&tmp, bytes).map_err(|e| format!("写入安装包失败: {e}"))?;
    let written = std::fs::metadata(&tmp)
        .map(|m| m.len())
        .map_err(|e| format!("读取安装包大小失败: {e}"))?;
    if written != bytes.len() as u64 {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "安装包写入不完整：期望 {} 字节，实际 {written} 字节",
            bytes.len()
        ));
    }
    replace_file(&tmp, target, "安装包").inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn backup_previous_exe(
    previous: &str,
    install_dir: &std::path::Path,
) -> (Option<String>, Option<String>) {
    let Ok(exe) = std::env::current_exe() else {
        return (None, None);
    };
    let dir = rollback_dir(previous);
    if std::fs::create_dir_all(&dir).is_err() {
        return (None, None);
    }
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "marguerite-gui.exe".to_string());
    let backup = dir.join(&name);
    let backup_ok = std::fs::copy(&exe, &backup).is_ok();
    // 同目录副本：即使安装包只替换主 exe，也能带着既有 resources 直接启动。
    let alt = install_dir.join(format!("previous-{name}"));
    let alt_ok = std::fs::copy(&exe, &alt).is_ok();
    (
        backup_ok.then(|| backup.display().to_string()),
        alt_ok.then(|| alt.display().to_string()),
    )
}

/// 安装已下载的更新。Windows 上安装成功后进程会退出，因此这里在调用安装前
/// 先落盘 pending 标记、旧版本 exe 与用户状态备份；下次启动由
/// `update_recovery_state` 判定「成功」还是「失败并可回滚」。
#[tauri::command]
async fn install_downloaded_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    if !edition::EDITION.allows_update_check() {
        return Ok(edition::update_disabled());
    }
    use tauri_plugin_updater::UpdaterExt;

    let marker = match read_pending_marker() {
        Ok(Some(marker)) => marker,
        Ok(None) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "no_download",
                "phase": "install",
                "error": "没有已下载的安装包，请先下载",
            }))
        }
        Err(error) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "state_unreadable",
                "phase": "install",
                "error": error,
                "pendingPath": pending_update_path().display().to_string(),
                "logPath": update_log_path().display().to_string(),
            }))
        }
    };
    let installer_path = marker
        .get("installerPath")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if installer_path.is_empty() || !std::path::Path::new(&installer_path).is_file() {
        return Ok(serde_json::json!({
            "ok": false,
            "code": "installer_missing",
            "phase": "install",
            "error": format!("安装包不存在：{installer_path}"),
            "installerPath": installer_path,
            "logPath": update_log_path().display().to_string(),
        }));
    }
    let bytes = match std::fs::read(&installer_path) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "installer_unreadable",
                "phase": "install",
                "error": format!("读取安装包失败: {e}"),
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
            }));
        }
    };
    // 半包/截断包必须在联网复查之前就被识破：真实字节数写进了 pending 标记，
    // 对不上即拒绝，不把半包当完整包去验签或安装。
    if let Some(expected) = marker.get("installerBytes").and_then(|v| v.as_u64()) {
        if expected != bytes.len() as u64 {
            append_update_log(&format!(
                "installer size mismatch expected={expected} actual={}",
                bytes.len()
            ));
            return Ok(serde_json::json!({
                "ok": false,
                "code": "installer_corrupt",
                "phase": "install",
                "error": format!(
                    "安装包不完整：记录 {} 字节，实际 {} 字节，请重新下载",
                    expected,
                    bytes.len()
                ),
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
            }));
        }
    }

    let updater = app
        .updater_builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .build()
        .map_err(|e| format!("updater init: {e}"))?;
    let update = match updater.check().await {
        Ok(Some(update)) => update,
        Ok(None) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "no_update",
                "phase": "install",
                "error": "更新源未返回可安装版本；安装包已保存在本机，可手动运行",
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
            }));
        }
        Err(e) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": classify_updater_error(&e.to_string()),
                "phase": "install",
                "error": e.to_string(),
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
            }));
        }
    };
    if update.version
        != marker
            .get("targetVersion")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
    {
        return Ok(serde_json::json!({
            "ok": false,
            "code": "version_mismatch",
            "phase": "install",
            "error": "远端版本与已下载安装包不一致，请重新下载",
            "installerPath": installer_path,
            "logPath": update_log_path().display().to_string(),
        }));
    }
    if let Err(e) = update.verify(&bytes) {
        append_update_log(&format!("installer verify failed: {e}"));
        return Ok(serde_json::json!({
            "ok": false,
            "code": "integrity_failed",
            "phase": "install",
            "error": format!("安装包签名校验失败: {e}"),
            "installerPath": installer_path,
            "logPath": update_log_path().display().to_string(),
        }));
    }

    // 安装前再跑一次自检：下载可能耗时几分钟，任务/磁盘/权限都可能变化。
    let current = env!("CARGO_PKG_VERSION").to_string();
    let install_dir = current_install_dir();
    let data_dir = Config::data_dir();
    let checks = build_preflight_checks(
        &current,
        Some(&update.version),
        &update.target,
        &install_dir,
        &data_dir,
        disk_free_bytes(&install_dir),
        gateway_health_version().as_deref(),
        marguerite_core::gateway::chat::running_sessions().len(),
        write_probe(&install_dir),
        write_probe(&data_dir),
    );
    if checks.iter().any(|c| !c.ok) {
        let blocking: Vec<&str> = checks
            .iter()
            .filter(|c| !c.ok)
            .map(|c| c.id.as_str())
            .collect();
        append_update_log(&format!("preflight blocked before install: {blocking:?}"));
        return Ok(serde_json::json!({
            "ok": false,
            "code": if blocking.contains(&"write") { "install_permission" } else if blocking.contains(&"disk") { "disk_insufficient" } else if blocking.contains(&"tasks") { "active_tasks" } else { "preflight_blocked" },
            "phase": "install",
            "error": "更新前自检未通过",
            "checks": checks,
            "blocking": blocking,
            "installerPath": installer_path,
            "logPath": update_log_path().display().to_string(),
        }));
    }

    let previous = current.clone();
    let (backup_exe, backup_exe_alt) = backup_previous_exe(&previous, &install_dir);
    let user_state_dir = rollback_dir(&previous).join("user-state");
    let preserved = backup_user_state(&user_state_dir);

    let mut install_marker = marker.clone();
    install_marker["phase"] = serde_json::json!("installing");
    install_marker["previousVersion"] = serde_json::json!(previous);
    install_marker["targetVersion"] = serde_json::json!(update.version);
    install_marker["installerPath"] = serde_json::json!(installer_path);
    install_marker["backupExe"] = serde_json::json!(backup_exe);
    install_marker["backupExeAlt"] = serde_json::json!(backup_exe_alt);
    install_marker["userStateBackupDir"] = serde_json::json!(user_state_dir.display().to_string());
    install_marker["userStatePreserved"] = serde_json::json!(preserved);
    install_marker["installingAtMs"] = serde_json::json!(now_ms());
    // 没有恢复标记就启动安装 = 安装失败后无法判断该回滚到哪一版。
    // 因此标记写失败必须中止安装，而不是继续赌一次。
    if let Err(e) = write_pending_marker(&install_marker) {
        append_update_log(&format!("install aborted: marker write failed: {e}"));
        return Ok(serde_json::json!({
            "ok": false,
            "code": "state_write_failed",
            "phase": "install",
            "error": format!("无法写入更新恢复状态，已中止安装：{e}"),
            "installerPath": installer_path,
            "logPath": update_log_path().display().to_string(),
        }));
    }
    append_update_log(&format!(
        "install start previous={previous} target={} backup={backup_exe:?} state={preserved:?}",
        update.version
    ));

    match update.install(&bytes) {
        Ok(()) => {
            install_marker["phase"] = serde_json::json!("installed");
            let marker_written = write_pending_marker(&install_marker).is_ok();
            if !marker_written {
                append_update_log("install ok but phase=installed marker write failed");
            }
            append_update_log("install returned ok (non-Windows: restart required)");
            Ok(serde_json::json!({
                "ok": true,
                "phase": "installed",
                "version": update.version,
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
                "userStatePreserved": preserved,
                "stateWarning": if marker_written { serde_json::Value::Null } else { serde_json::json!("重启状态标记写入失败；若重启后未识别新版本，请手动重启一次") },
            }))
        }
        Err(e) => {
            let code = classify_updater_error(&e.to_string());
            install_marker["phase"] = serde_json::json!("install_failed");
            install_marker["failureCode"] = serde_json::json!(code);
            install_marker["failureMessage"] = serde_json::json!(e.to_string());
            install_marker["failedAtMs"] = serde_json::json!(now_ms());
            let marker_written = write_pending_marker(&install_marker).is_ok();
            if !marker_written {
                append_update_log("install failed and failure marker write also failed");
            }
            append_update_log(&format!("install failed code={code}: {e}"));
            Ok(serde_json::json!({
                "ok": false,
                "code": code,
                "phase": "install",
                "error": e.to_string(),
                "installerPath": installer_path,
                "logPath": update_log_path().display().to_string(),
                "rollbackAvailable": backup_exe.is_some() || backup_exe_alt.is_some(),
                "userStatePreserved": preserved,
                "stateWarning": if marker_written { serde_json::Value::Null } else { serde_json::json!("安装失败状态未能写入；请保留本机安装包并手动重试") },
            }))
        }
    }
}

/// 启动时恢复上一次更新的结果：成功则清理标记并补齐缺失的用户状态；
/// 未成功则返回可重试 / 可回滚 / 可导诊断的恢复信息。
#[tauri::command]
fn update_recovery_state() -> serde_json::Value {
    let marker = match read_pending_marker() {
        Ok(Some(marker)) => marker,
        Ok(None) => return serde_json::json!({ "pending": false, "completed": false }),
        Err(error) => {
            return serde_json::json!({
                "pending": true,
                "completed": false,
                "phase": "state_unreadable",
                "failureCode": "state_unreadable",
                "failureMessage": error,
                "pendingPath": pending_update_path().display().to_string(),
                "rollbackAvailable": false,
                "logPath": update_log_path().display().to_string(),
            })
        }
    };
    let previous = marker
        .get("previousVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let target = marker
        .get("targetVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let current = env!("CARGO_PKG_VERSION");
    let restored = marker
        .get("userStateBackupDir")
        .and_then(|v| v.as_str())
        .map(std::path::Path::new)
        .map(restore_missing_user_state)
        .unwrap_or_default();

    let backup_exe = marker
        .get("backupExe")
        .and_then(|v| v.as_str())
        .filter(|p| std::path::Path::new(p).is_file());
    let backup_exe_alt = marker
        .get("backupExeAlt")
        .and_then(|v| v.as_str())
        .filter(|p| std::path::Path::new(p).is_file());

    if current == target {
        let mut completed = marker.clone();
        completed["phase"] = serde_json::json!("completed");
        completed["completedAtMs"] = serde_json::json!(now_ms());
        if let Err(error) = archive_pending_marker(&completed, "completed") {
            append_update_log(&format!("recovery completion archive failed: {error}"));
            return serde_json::json!({
                "pending": true,
                "completed": false,
                "phase": "completion_archive_failed",
                "previousVersion": previous,
                "targetVersion": target,
                "currentVersion": current,
                "failureCode": "state_write_failed",
                "failureMessage": error,
                "rollbackAvailable": backup_exe.is_some() || backup_exe_alt.is_some(),
                "restored": restored,
                "logPath": update_log_path().display().to_string(),
            });
        }
        append_update_log(&format!(
            "recovery: target {target} is running; update completed"
        ));
        return serde_json::json!({
            "pending": false,
            "completed": true,
            "previousVersion": previous,
            "targetVersion": target,
            "currentVersion": current,
            "restored": restored,
        });
    }

    serde_json::json!({
        "pending": true,
        "completed": false,
        "phase": marker.get("phase").and_then(|v| v.as_str()).unwrap_or("unknown"),
        "previousVersion": previous,
        "targetVersion": target,
        "currentVersion": current,
        "installerPath": marker.get("installerPath").and_then(|v| v.as_str()).unwrap_or(""),
        "failureCode": marker.get("failureCode").and_then(|v| v.as_str()).unwrap_or(""),
        "failureMessage": marker.get("failureMessage").and_then(|v| v.as_str()).unwrap_or(""),
        "rollbackAvailable": backup_exe.is_some() || backup_exe_alt.is_some(),
        "backupExe": backup_exe.or(backup_exe_alt).unwrap_or(""),
        "restored": restored,
        "logPath": update_log_path().display().to_string(),
    })
}

/// 把 pending 标记归档到 last-update.json（附处置结果），并删除 pending。
///
/// 归档失败时不删 pending：宁可下次再提示一次，也不能让更新状态凭空消失。
fn archive_pending_marker(marker: &serde_json::Value, disposition: &str) -> Result<(), String> {
    let mut archived = marker.clone();
    archived["disposition"] = serde_json::json!(disposition);
    archived["archivedAtMs"] = serde_json::json!(now_ms());
    std::fs::create_dir_all(updates_dir()).map_err(|e| format!("创建更新目录失败: {e}"))?;
    let text =
        serde_json::to_string_pretty(&archived).map_err(|e| format!("序列化归档状态失败: {e}"))?;
    let target = last_update_path();
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("写入归档状态失败: {e}"))?;
    replace_file(&tmp, &target, "归档状态").inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    std::fs::remove_file(pending_update_path()).map_err(|e| format!("清理 pending 标记失败: {e}"))
}

/// 回滚到上一版本：优先用安装目录内的副本（带 resources），其次数据目录备份。
/// 启动旧进程后当前进程退出；「至少保证进得去软件」。
#[tauri::command]
fn rollback_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let marker = match read_pending_marker() {
        Ok(Some(marker)) => marker,
        Ok(None) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "rollback_unavailable",
                "error": "没有上一版本的更新记录",
            }))
        }
        Err(error) => {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "state_unreadable",
                "error": error,
                "pendingPath": pending_update_path().display().to_string(),
            }))
        }
    };
    let restored = marker
        .get("userStateBackupDir")
        .and_then(|v| v.as_str())
        .map(std::path::Path::new)
        .map(restore_missing_user_state)
        .unwrap_or_default();

    let mut searched = Vec::new();
    let mut chosen: Option<std::path::PathBuf> = None;
    for key in ["backupExeAlt", "backupExe"] {
        if let Some(path) = marker.get(key).and_then(|v| v.as_str()) {
            let candidate = std::path::PathBuf::from(path);
            searched.push(candidate.display().to_string());
            if candidate.is_file() {
                chosen = Some(candidate);
                break;
            }
        }
    }
    let Some(backup) = chosen else {
        return Ok(serde_json::json!({
            "ok": false,
            "code": "rollback_unavailable",
            "error": "上一版本的备份文件不存在",
            "previousVersion": marker.get("previousVersion").and_then(|v| v.as_str()).unwrap_or(""),
            "installerPath": marker.get("installerPath").and_then(|v| v.as_str()).unwrap_or(""),
            "searched": searched,
            "restored": restored,
        }));
    };

    append_update_log(&format!("rollback: launching {}", backup.display()));

    #[cfg(windows)]
    {
        // 先退出当前进程，再启动旧 exe；单实例插件不会把旧进程当成「第二个实例」。
        let path = backup.display().to_string();
        let command = format!(
            "ping -n 3 127.0.0.1 > nul & start \"\" \"{}\"",
            path.replace('"', "\"\"")
        );
        std::process::Command::new("cmd")
            .args(["/C", &command])
            .spawn()
            .map_err(|e| format!("启动上一版本失败: {e}"))?;
        // 回滚成功即处置完毕：归档 pending 并标记 rolled_back。
        // 否则旧版本每次启动都会看到同一条“更新失败”，永远提示回滚。
        let archived = archive_pending_marker(&marker, "rolled_back");
        append_update_log(&format!("rollback archived pending: {archived:?}"));
        if let Err(error) = archived {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "state_write_failed",
                "error": format!("回滚状态归档失败，未退出当前实例：{error}"),
                "path": backup.display().to_string(),
                "restored": restored,
            }));
        }
        app.exit(0);
        Ok(
            serde_json::json!({ "ok": true, "path": backup.display().to_string(), "restored": restored, "archived": true }),
        )
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(&backup)
            .spawn()
            .map_err(|e| format!("启动上一版本失败: {e}"))?;
        let archived = archive_pending_marker(&marker, "rolled_back");
        append_update_log(&format!("rollback archived pending: {archived:?}"));
        if let Err(error) = archived {
            return Ok(serde_json::json!({
                "ok": false,
                "code": "state_write_failed",
                "error": format!("回滚状态归档失败，未退出当前实例：{error}"),
                "path": backup.display().to_string(),
                "restored": restored,
            }));
        }
        app.exit(0);
        Ok(
            serde_json::json!({ "ok": true, "path": backup.display().to_string(), "restored": restored, "archived": true }),
        )
    }
}

/// 用户选择「先继续用当前版本」：把 pending 标记归档，避免每次启动都弹恢复。
#[tauri::command]
fn dismiss_update_recovery() -> serde_json::Value {
    let marker = match read_pending_marker() {
        Ok(marker) => marker,
        Err(error) => {
            return serde_json::json!({
                "ok": false,
                "code": "state_unreadable",
                "error": error,
                "pendingPath": pending_update_path().display().to_string(),
            })
        }
    };
    if let Some(marker) = marker {
        match archive_pending_marker(&marker, "dismissed") {
            Ok(()) => append_update_log("recovery dismissed by user"),
            Err(e) => {
                append_update_log(&format!("dismiss archive failed: {e}"));
                return serde_json::json!({ "ok": false, "error": e });
            }
        }
    }
    serde_json::json!({ "ok": true })
}

/// 仅 debug 构建可用的更新链路探针入口（供 `examples/update_probe.rs` 复跑四条失败路径）。
///
/// 刻意不注册进 `invoke_handler`、不暴露给前端：它只是让真实命令能在无 WebView 的
/// 探针进程里被执行，走的仍是上面同一批函数与同一份 tauri.conf 更新配置。
/// release 构建不编译本函数。
#[cfg(debug_assertions)]
#[doc(hidden)]
pub async fn update_probe_dispatch(app: tauri::AppHandle, action: &str) -> serde_json::Value {
    let value = match action {
        "check" => check_for_updates(app).await,
        "preflight" => update_preflight(app).await,
        "download" => download_update(app).await,
        "install" => install_downloaded_update(app).await,
        "recovery" => Ok(update_recovery_state()),
        "rollback" => rollback_update(app),
        "dismiss" => Ok(dismiss_update_recovery()),
        other => {
            return serde_json::json!({
                "ok": false,
                "code": "unknown_action",
                "error": format!("未知探针动作：{other}"),
            })
        }
    };
    match value {
        Ok(v) => v,
        Err(e) => serde_json::json!({ "ok": false, "code": "probe_error", "error": e }),
    }
}

/// 只读：升级备份目录现状 + 最近一次保留清理的计划。
///
/// 刻意**不触发**启动预检、不删任何东西：它只数目录、走一遍 `retention.log`。
/// 任何失败都折进 `ok=false` 的 JSON，命令本身不返回 `Err`，避免设置页把
/// 「读不到」升级成弹窗或影响启动。
#[tauri::command]
fn upgrade_backup_info() -> serde_json::Value {
    let paths = match marguerite_core::persistence::upgrade_guard::default_paths() {
        Ok(paths) => paths,
        Err(error) => return serde_json::json!({ "ok": false, "error": error.to_string() }),
    };
    upgrade_backup_summary(&paths.backup_root)
}

/// `upgrade_backup_info` 的实现体：与 Tauri 解耦，便于用夹具直接断言读数。
fn upgrade_backup_summary(root: &std::path::Path) -> serde_json::Value {
    let mut complete = 0usize;
    let mut orphans = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !name.starts_with("upgrade-") {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if !kind.is_dir() {
                continue;
            }
            if entry.path().join("manifest.json").is_file() {
                complete += 1;
            } else {
                orphans += 1;
            }
            bytes = bytes.saturating_add(backup_dir_bytes(&entry.path()));
        }
    }
    serde_json::json!({
        "ok": true,
        "root": root.display().to_string(),
        "complete": complete,
        "orphans": orphans,
        "bytes": bytes,
        "lastPlan": last_retention_plan(root),
    })
}

fn backup_dir_bytes(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.filter_map(Result::ok) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            total = total.saturating_add(backup_dir_bytes(&entry.path()));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

/// 解析 `retention.log` 里最后一条头部行（`# <时间> 保留策略执行：完整备份 N 份，计划删除 M 份`）。
fn last_retention_plan(root: &std::path::Path) -> serde_json::Value {
    let Ok(raw) = std::fs::read_to_string(root.join("retention.log")) else {
        return serde_json::Value::Null;
    };
    let mut last: Option<(&str, usize, usize)> = None;
    for line in raw.lines() {
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        let at = rest.split_whitespace().next().unwrap_or_default();
        let complete = digits_after(rest, "完整备份 ").unwrap_or(0);
        let planned = digits_after(rest, "计划删除 ").unwrap_or(0);
        last = Some((at, complete, planned));
    }
    match last {
        Some((at, complete, planned)) => serde_json::json!({
            "at": at,
            "complete": complete,
            "planned": planned,
        }),
        None => serde_json::Value::Null,
    }
}

fn digits_after(text: &str, marker: &str) -> Option<usize> {
    let rest = text.split_once(marker)?.1;
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod upgrade_backup_info_tests {
    use super::*;

    fn fixture() -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "mg-upgrade-info-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(root.join("upgrade-a")).unwrap();
        std::fs::create_dir_all(root.join("upgrade-b")).unwrap();
        std::fs::create_dir_all(root.join("not-a-backup")).unwrap();
        std::fs::write(root.join("upgrade-a").join("manifest.json"), "{}").unwrap();
        std::fs::write(root.join("upgrade-a").join("payload.bin"), vec![0u8; 11]).unwrap();
        std::fs::write(root.join("upgrade-b").join("payload.bin"), vec![0u8; 7]).unwrap();
        std::fs::write(root.join("not-a-backup").join("keep.bin"), vec![0u8; 100]).unwrap();
        root
    }

    #[test]
    fn counts_only_guard_owned_directories_and_parses_last_plan() {
        let root = fixture();
        std::fs::write(
            root.join("retention.log"),
            "# 2026-11-15T02:10:00+08:00 保留策略执行：完整备份 11 份，计划删除 1 份\n\
             remove path=\"x\" bytes=1 reason=超出保留份数\n\
             # 2026-11-15T03:10:00+08:00 保留策略执行：完整备份 10 份，计划删除 2 份\n\
             remove path=\"y\" bytes=1 reason=超过保留天数\n",
        )
        .unwrap();

        let value = upgrade_backup_summary(&root);
        assert_eq!(value["ok"], serde_json::json!(true));
        assert_eq!(value["complete"], serde_json::json!(1));
        assert_eq!(value["orphans"], serde_json::json!(1));
        // 2 字节 manifest + 11 + 7；`not-a-backup` 的 100 B 不计入。
        assert_eq!(value["bytes"], serde_json::json!(20));
        assert_eq!(
            value["lastPlan"]["at"],
            serde_json::json!("2026-11-15T03:10:00+08:00")
        );
        assert_eq!(value["lastPlan"]["complete"], serde_json::json!(10));
        assert_eq!(value["lastPlan"]["planned"], serde_json::json!(2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_root_returns_zeroes_not_error() {
        let missing = std::env::temp_dir().join("mg-upgrade-info-missing-does-not-exist");
        let value = upgrade_backup_summary(&missing);
        assert_eq!(value["ok"], serde_json::json!(true));
        assert_eq!(value["complete"], serde_json::json!(0));
        assert_eq!(value["orphans"], serde_json::json!(0));
        assert_eq!(value["bytes"], serde_json::json!(0));
        assert!(value["lastPlan"].is_null());
    }
}

/// 在资源管理器里定位文件（安装包 / 日志 / 诊断包）。
#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let target = std::path::PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("路径不存在: {path}"));
    }
    #[cfg(windows)]
    {
        let arg = if target.is_dir() {
            format!("\"{}\"", target.display())
        } else {
            format!("/select,\"{}\"", target.display())
        };
        std::process::Command::new("explorer")
            .arg(arg)
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let dir = if target.is_dir() {
            target.clone()
        } else {
            target
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or(target.clone())
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("打开文件管理器失败: {e}"))?;
        Ok(())
    }
}

fn diagnostics_dir() -> std::path::PathBuf {
    Config::data_dir().join("diagnostics")
}

fn last_export_path() -> std::path::PathBuf {
    diagnostics_dir().join("last-export.json")
}

fn persist_diagnostic_record(mut record: serde_json::Value) -> serde_json::Value {
    let result = serde_json::to_string_pretty(&record)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            marguerite_core::persistence::write_json_atomic(&last_export_path(), &text)
                .map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        record["statusWarning"] = serde_json::json!(format!(
            "诊断结果未能写入 {}：{error}",
            last_export_path().display()
        ));
    }
    record
}

/// 一键导出脱敏诊断包（tar，未压缩）：复用 core 的唯一收集/脱敏实现，
/// 因此 `.env`、`desktop-credential.json`、`*-raw.jsonl` 等硬排除项不会进包，
/// `api_key` / `token` / `password` 等文本值统一替换为 `[redacted]`。
#[tauri::command]
fn export_diagnostics_bundle() -> serde_json::Value {
    use marguerite_core::observability::bundle::{export_bundle, BundleOptions};
    let dir = diagnostics_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return persist_diagnostic_record(serde_json::json!({
            "ok": false,
            "code": "export_failed",
            "error": format!("创建诊断目录失败: {e}"),
        }));
    }
    let dest = dir.join(format!("Marguerite-diagnostics-{}.tar", now_ms()));
    match export_bundle(&dest, &BundleOptions::default()) {
        Ok(manifest) => {
            let bytes = match std::fs::metadata(&dest) {
                Ok(metadata) if metadata.len() > 0 => metadata.len(),
                Ok(_) => {
                    return persist_diagnostic_record(serde_json::json!({
                        "ok": false,
                        "code": "export_failed",
                        "error": format!("诊断包为空：{}", dest.display()),
                        "path": dest.display().to_string(),
                        "exportedAtMs": now_ms(),
                    }))
                }
                Err(error) => {
                    return persist_diagnostic_record(serde_json::json!({
                        "ok": false,
                        "code": "export_failed",
                        "error": format!("诊断包落盘确认失败（{}）: {error}", dest.display()),
                        "path": dest.display().to_string(),
                        "exportedAtMs": now_ms(),
                    }))
                }
            };
            persist_diagnostic_record(serde_json::json!({
                "ok": true,
                "path": manifest.path,
                "bytes": bytes,
                "exportedAtMs": now_ms(),
                "entries": manifest.entries,
                "excluded": manifest.excluded,
                "collectionErrors": manifest.collection_errors,
                "truncations": manifest.truncations,
            }))
        }
        Err(e) => persist_diagnostic_record(serde_json::json!({
            "ok": false,
            "code": "export_failed",
            "error": format!("{e:#}"),
            "exportedAtMs": now_ms(),
        })),
    }
}

/// 上次诊断包导出的时间与产物摘要，供「支持与诊断」菜单显示。
#[tauri::command]
fn diagnostics_export_status() -> serde_json::Value {
    let raw = std::fs::read_to_string(last_export_path()).ok();
    match raw.and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok()) {
        Some(record) => {
            let ok = record.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let artifact_present = ok
                && record
                    .get("path")
                    .and_then(|value| value.as_str())
                    .and_then(|path| std::fs::metadata(path).ok())
                    .is_some_and(|metadata| metadata.is_file() && metadata.len() > 0);
            let mut out = record;
            out["hasExport"] = serde_json::json!(artifact_present);
            if ok && !artifact_present {
                out["ok"] = serde_json::json!(false);
                out["error"] = serde_json::json!("上次诊断包已不存在或为空，请重新导出");
            }
            out
        }
        None => serde_json::json!({
            "hasExport": false,
            "ok": false,
            "supportUrl": "https://github.com/KLJyouth1/Marguerite/issues",
        }),
    }
}

/// 壳侧版本信息：用于「界面版本 vs 网关版本」四类错误里的版本不匹配判定。
#[tauri::command]
fn app_version_info() -> serde_json::Value {
    serde_json::json!({
        "currentVersion": env!("CARGO_PKG_VERSION"),
        "gatewayVersion": gateway_health_version(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "supportUrl": "https://github.com/KLJyouth1/Marguerite/issues",
        "buildChannel": licensing::BUILD_CHANNEL,
        "edition": edition::manifest(),
    })
}

/// 控制台入口地址（只读）：splash 页的「进入控制台」按钮与 Rust 侧延迟导航共用同一事实源。
///
/// 为什么必须由壳下发：端口由壳在启动期解析（D-2：`MARGUERITE_GATEWAY_PORT` 覆盖 /
/// 同数据目录活实例附着，回退 `DEFAULT_PORT`），前端拿不到它。splash.js 曾把
/// `http://localhost:18790/control/` 写死，改端口后
/// 按钮会把人带到死地址。splash 页受 CSP 约束不能 fetch 网关（connect-src 不含回环
/// 端口），但 Tauri IPC 不受 connect-src 限制，所以用命令而不是探测。
///
/// 非桌面壳（浏览器里预览 splash.html）没有 IPC，由 splash.js 用同源 `/control/` 兜底。
#[tauri::command]
fn app_control_url() -> String {
    gateway_boot::entry_url(
        GATEWAY_READY.load(std::sync::atomic::Ordering::SeqCst),
        &control_url(),
    )
}

#[derive(serde::Serialize)]
struct FleetRoleView {
    role_id: String,
    provider: String,
    model: String,
    reasoning: String,
}

/// Fleet 角色列表（多模型并行路由）
#[tauri::command]
fn fleet_list() -> Vec<FleetRoleView> {
    let config = Config::load().unwrap_or_default();
    let llm = model_config_to_llm(&config.model);
    let fleet = marguerite_core::model::fleet::FleetConfig::with_defaults(&llm);
    fleet
        .roles
        .iter()
        .map(|(id, b)| FleetRoleView {
            role_id: id.clone(),
            provider: format!("{:?}", b.config.provider),
            model: b.config.model.clone(),
            reasoning: format!("{:?}", b.reasoning),
        })
        .collect()
}

/// Fleet 路由推荐（按任务描述推荐角色）
#[tauri::command]
fn fleet_route(task: String) -> Result<FleetRoleView, String> {
    let config = Config::load().unwrap_or_default();
    let llm = model_config_to_llm(&config.model);
    let fleet = marguerite_core::model::fleet::FleetConfig::with_defaults(&llm);
    let router = marguerite_core::model::fleet::FleetRouter::new(fleet);
    let decision = router
        .route_by_task(&task)
        .ok_or_else(|| "无可用路由".to_string())?;
    Ok(FleetRoleView {
        role_id: decision.role_id,
        provider: format!("{:?}", decision.binding.config.provider),
        model: decision.binding.config.model,
        reasoning: format!("{:?}", decision.binding.reasoning),
    })
}

#[derive(serde::Serialize)]
struct EvolutionRecordView {
    round: usize,
    accepted: bool,
    score: f64,
    timestamp: String,
    summary: String,
}

/// 自进化历史（对齐 harness evolve）
#[tauri::command]
fn evolve_history() -> Result<Vec<EvolutionRecordView>, String> {
    let data_dir = Config::data_dir();
    let runner = marguerite_core::harness::evolve::EvolutionRunner::new(&data_dir, "");
    let history = runner.load_history().map_err(|e| e.to_string())?;
    Ok(history
        .into_iter()
        .map(|r| EvolutionRecordView {
            round: r.round,
            accepted: r.accepted,
            score: r.score_after,
            timestamp: r.timestamp,
            summary: r.diagnosis.chars().take(200).collect(),
        })
        .collect())
}

#[derive(serde::Serialize)]
struct PluginDiagnosticView {
    /// 机器可读诊断码，如 `manifest.hot_without_entry`
    code: String,
    /// 产生该诊断的清单 name
    manifest: String,
    /// 人类可读说明
    message: String,
}

/// 插件槽视图（P0 S3）。
///
/// ⚠️ **向后兼容硬约束**：`name` / `kind` / `description` / `version` 四个字段是
/// 既有契约（`gui/src/panels/PluginsPanel.tsx` 在消费），**只增不改**；`mode` /
/// `entry` / `activation` / `permissions` / `diagnostics` 为 S3 纯增量字段。
#[derive(serde::Serialize)]
struct PluginSlotView {
    // ── 既有字段（名与类型保持不变）──
    name: String,
    kind: String,
    description: String,
    version: String,
    // ── P0 S3 新增字段 ──
    /// `"declarative-only"`（纯声明式，无原生实现）| `"native"`（声明了 entry 或权限）
    mode: String,
    /// 原生入口（相对 manifest 目录），无则 None
    entry: Option<String>,
    /// `"restart"` | `"hot"`
    activation: String,
    /// 已声明权限条数
    permissions: usize,
    /// 清单自洽性诊断（`PluginManifest::validate()`）
    diagnostics: Vec<PluginDiagnosticView>,
}

/// 插件清单列表（P0 S3：读**磁盘真源** `plugins/manifests/*.plugin.json`）。
///
/// 取代旧实现「从 `domain::capabilities::registry()` 假投影」——旧写法从不读磁盘清单，
/// 导致「装了不动」在 UI 上完全不可见。现按真源输出，并把 `validate()` 诊断一并带出，
/// 使「声明了但没实现」在同一张卡片上可见。
#[tauri::command]
fn plugins_list(state: State<'_, Arc<AppState>>) -> Vec<PluginSlotView> {
    use marguerite_core::plugins::Activation;

    snapshot_plugin_manifests(&state)
        .into_iter()
        .map(|m| {
            let diagnostics: Vec<PluginDiagnosticView> = m
                .validate()
                .into_iter()
                .map(|d| PluginDiagnosticView {
                    code: d.code.to_string(),
                    manifest: d.manifest,
                    message: d.message,
                })
                .collect();
            PluginSlotView {
                name: m.name.clone(),
                kind: "plugin".to_string(),
                description: m.description.clone(),
                version: m.version.clone(),
                mode: if m.is_declarative_only() {
                    "declarative-only".to_string()
                } else {
                    "native".to_string()
                },
                entry: m.entry.clone(),
                activation: match m.activation {
                    Activation::Restart => "restart".to_string(),
                    Activation::Hot => "hot".to_string(),
                },
                permissions: m.permissions.len(),
                diagnostics,
            }
        })
        .collect()
}

/// 多智能体桌面层：托盘入口 + 全局热键（Ctrl+Shift+X，可配置）
///
/// 只做加法：不动 edition / privacy 构建开关，不改变既有托盘项与快捷键链。
/// 热键优先级：`MARGUERITE_AGENT_LAYER_HOTKEY` > `<config_dir>/agent-layer.json` > 默认。
/// 注册失败不静默切到别的键：保留上一个可用组合，并把失败原因广播给卡片坞。
const AGENT_LAYER_DEFAULT_HOTKEY: &str = "CmdOrCtrl+Shift+X";

static AGENT_LAYER_SHORTCUT: std::sync::Mutex<Option<(String, Shortcut)>> =
    std::sync::Mutex::new(None);

fn agent_layer_hotkey_file() -> std::path::PathBuf {
    let dir = std::env::var("MARGUERITE_CONFIG_DIR")
        .ok()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(marguerite_core::persistence::config::Config::config_dir);
    dir.join("agent-layer.json")
}

fn read_agent_layer_hotkey() -> String {
    if let Ok(value) = std::env::var("MARGUERITE_AGENT_LAYER_HOTKEY") {
        if !value.trim().is_empty() {
            return value.trim().to_string();
        }
    }
    let path = agent_layer_hotkey_file();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(spec) = value.get("hotkey").and_then(|v| v.as_str()) {
                if !spec.trim().is_empty() {
                    return spec.trim().to_string();
                }
            }
        }
    }
    AGENT_LAYER_DEFAULT_HOTKEY.to_string()
}

fn write_agent_layer_hotkey(spec: &str) {
    let path = agent_layer_hotkey_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::json!({ "hotkey": spec });
    if let Err(error) = std::fs::write(
        &path,
        serde_json::to_string_pretty(&body).unwrap_or_default(),
    ) {
        eprintln!("[agent-layer] 热键配置写入失败 {}: {error}", path.display());
    }
}

fn set_agent_layer_visible(app: &tauri::AppHandle, visible: bool) {
    if let Some(layer) = app.get_webview_window("agent-layer") {
        // 指针层永远点击穿透；失败不致命（窗口可能尚未创建）。
        let _ = layer.set_ignore_cursor_events(true);
        let _ = if visible { layer.show() } else { layer.hide() };
    }
    if let Some(dock) = app.get_webview_window("agent-dock") {
        let _ = if visible { dock.show() } else { dock.hide() };
    }
}

fn agent_layer_is_visible(app: &tauri::AppHandle) -> bool {
    app.get_webview_window("agent-dock")
        .and_then(|win| win.is_visible().ok())
        .unwrap_or(false)
}

fn toggle_agent_layer(app: &tauri::AppHandle) {
    set_agent_layer_visible(app, !agent_layer_is_visible(app));
}

/// 托盘动作交给卡片坞里的 Web 层执行（暂停/终止都需要 RPC 与确认框）。
/// 先显示卡片坞，保证结果与失败原因一定可见。
fn notify_agent_layer(app: &tauri::AppHandle, action: &str) {
    set_agent_layer_visible(app, true);
    let payload = serde_json::json!({ "action": action });
    let _ = app.emit_to("agent-dock", "agent-layer://tray", payload.clone());
    let _ = app.emit("agent-layer://tray", payload);
}

fn report_agent_layer_hotkey_error(app: &tauri::AppHandle, spec: &str, error: &str) {
    let message = format!("热键 {spec} 注册失败（可能被其它软件占用）：{error}");
    eprintln!("[agent-layer] {message}");
    set_agent_layer_visible(app, true);
    let payload = serde_json::json!({ "spec": spec, "error": error });
    let _ = app.emit_to("agent-dock", "agent-layer://hotkey-error", payload.clone());
    let _ = app.emit("agent-layer://hotkey-error", payload);
}

fn register_agent_layer_hotkey(app: &tauri::AppHandle) -> Result<String, String> {
    let spec = read_agent_layer_hotkey();
    let shortcut: Shortcut = spec
        .parse()
        .map_err(|error| format!("无法解析热键 {spec}: {error}"))?;
    let previous = AGENT_LAYER_SHORTCUT
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some((_, old)) = previous.clone() {
        let _ = app.global_shortcut().unregister(old);
    }
    match app
        .global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                toggle_agent_layer(app);
            }
        }) {
        Ok(_) => {
            if let Ok(mut guard) = AGENT_LAYER_SHORTCUT.lock() {
                *guard = Some((spec.clone(), shortcut));
            }
            Ok(spec)
        }
        Err(error) => {
            // 回滚到上一个可用组合；没有旧组合就保持未注册，并明确报错。
            if let Some((old_spec, old)) = previous {
                let _ = app
                    .global_shortcut()
                    .on_shortcut(old, |app, _shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            toggle_agent_layer(app);
                        }
                    });
                if let Ok(mut guard) = AGENT_LAYER_SHORTCUT.lock() {
                    *guard = Some((old_spec, old));
                }
            }
            Err(format!("{error}"))
        }
    }
}

/// 把 [`tray_menu`] 的规格翻译成真实的 MenuItem / Submenu / 分隔符。
///
/// 托盘只允许一层子菜单（热键），深层嵌套直接 `unreachable!`——出现即说明规格写错。
fn append_tray_spec(
    app: &tauri::AppHandle,
    menu: &Menu<tauri::Wry>,
    spec: &[tray_menu::TrayEntry],
) -> tauri::Result<()> {
    use tray_menu::TrayEntry;
    for entry in spec {
        match entry {
            TrayEntry::Separator => menu.append(&PredefinedMenuItem::separator(app)?)?,
            TrayEntry::Item(item) => menu.append(&MenuItem::with_id(
                app,
                item.id,
                item.label.clone(),
                item.enabled,
                item.shortcut,
            )?)?,
            TrayEntry::Submenu { label, items } => {
                let submenu = tauri::menu::Submenu::new(app, *label, true)?;
                for child in items {
                    match child {
                        TrayEntry::Separator => {
                            submenu.append(&PredefinedMenuItem::separator(app)?)?
                        }
                        TrayEntry::Item(item) => submenu.append(&MenuItem::with_id(
                            app,
                            item.id,
                            item.label.clone(),
                            item.enabled,
                            item.shortcut,
                        )?)?,
                        TrayEntry::Submenu { .. } => {
                            unreachable!("托盘菜单只允许一层子菜单")
                        }
                    }
                }
                menu.append(&submenu)?;
            }
        }
    }
    Ok(())
}

/// 构建系统托盘与右键原生菜单
///
/// 菜单内容不在本函数里写死：全部来自 [`tray_menu::menu_spec`]（可单测的数据），
/// 本函数只负责把规格翻译成 Tauri 的 MenuItem/Submenu。
/// 托盘图标定位命令：返回屏幕矩形 + 当前菜单文案（内部即 `Shell_NotifyIconGetRect`）。
///
/// 为什么需要一条命令：通知区图标对 UIA 不可见，自动化没有别的办法点到它
/// （见 [`tray_probe`] 模块头与 runtime-acceptance.md §4）。
#[tauri::command]
fn tray_probe_state(app: tauri::AppHandle) -> serde_json::Value {
    tray_probe::payload(&app)
}

/// 启动期把托盘定位结果落盘（仅当 `MARGUERITE_TRAY_PROBE` 指向一个路径）。
///
/// 默认不写文件：这是诊断面，不是产品行为。取不到矩形时同样会写一份
/// `found=false` + 原因，避免「文件没有 = 一切正常」的误读。
fn write_tray_probe_if_requested(app: &tauri::AppHandle) {
    let Some(path) = std::env::var_os("MARGUERITE_TRAY_PROBE") else {
        return;
    };
    let payload = tray_probe::payload(app);
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    match std::fs::write(&path, text) {
        Ok(()) => eprintln!(
            "[tray] 定位结果已写入 {}",
            std::path::Path::new(&path).display()
        ),
        Err(e) => eprintln!(
            "[tray] 定位结果写入失败 {}: {e}",
            std::path::Path::new(&path).display()
        ),
    }
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let spec = tray_menu::menu_spec(&read_agent_layer_hotkey());
    let menu = Menu::new(app)?;
    append_tray_spec(app, &menu, &spec)?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    let _tray = TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("Marguerite 工作台")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(
            |app, event| match tray_menu::action_for(event.id().as_ref()) {
                tray_menu::TrayAction::Show => show_window(app.clone()),
                tray_menu::TrayAction::Hide => hide_window(app.clone()),
                tray_menu::TrayAction::MallowToggle => {
                    // 托盘事件在同步上下文里；建 webview 必须离开事件循环（见 mallow_pet_show 的 async 注释）。
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = mallow_pet::mallow_pet_toggle(handle).await;
                    });
                }
                tray_menu::TrayAction::MallowHide => {
                    let _ = mallow_pet::mallow_pet_hide(app.clone());
                }
                tray_menu::TrayAction::TaskToggle => {
                    // 任务悬浮球同样由 async 命令建 WebView；托盘同步上下文必须 spawn。
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = task_overlay_toggle(handle).await;
                    });
                }
                tray_menu::TrayAction::TaskHide => {
                    let _ = task_overlay_hide(app.clone());
                }
                tray_menu::TrayAction::AgentToggle => toggle_agent_layer(app),
                tray_menu::TrayAction::AgentPauseAll => notify_agent_layer(app, "pause-all"),
                tray_menu::TrayAction::AgentStopAll => notify_agent_layer(app, "stop-all"),
                tray_menu::TrayAction::AgentSettings => {
                    show_window(app.clone());
                    if let Some(main) = app.get_webview_window("main") {
                        // 设置是 webui 的 `/settings/:section` 路由；直接导航到扩展分区，
                        // 比模拟点击更稳（托盘事件没有 DOM 上下文）。
                        let target = tray_menu::settings_url(&control_url());
                        match tauri::Url::parse(&target) {
                            Ok(url) => {
                                let _ = main.navigate(url);
                            }
                            Err(error) => eprintln!("[agent-layer] 设置地址无效 {target}: {error}"),
                        }
                        let _ = main.set_focus();
                    }
                }
                tray_menu::TrayAction::SetHotkey(preset) => {
                    let spec = preset.spec();
                    write_agent_layer_hotkey(spec);
                    match register_agent_layer_hotkey(app) {
                        Ok(effective) => {
                            eprintln!("[agent-layer] 热键已切换: {effective}");
                            let _ = app.emit(
                                "agent-layer://hotkey-changed",
                                serde_json::json!({ "spec": effective }),
                            );
                        }
                        Err(error) => report_agent_layer_hotkey_error(app, spec, &error),
                    }
                }
                tray_menu::TrayAction::Quit => {
                    save_main_window_state(app, true);
                    // 正常退出：只有本进程真的自起了内嵌网关才删实例指针。
                    // 附着模式（D-1）下指针属于那个活实例——删掉它等于给下一个
                    // 启动者留「找不到活实例」的假现场，绝不碰。
                    tray_menu::quit_with(
                        || {
                            if OWN_EMBEDDED_GATEWAY.load(std::sync::atomic::Ordering::SeqCst) {
                                marguerite_core::gateway::auth::remove_instance_pointer(
                                    gateway_port(),
                                );
                            }
                        },
                        || app.exit(0),
                    );
                }
                // 未知 id：保持既有行为——忽略。
                tray_menu::TrayAction::Unknown => {}
            },
        )
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window(tray.app_handle().clone());
            }
        })
        .build(app)?;

    // 托盘刚建好就把「它在屏幕哪」变成可读事实（仅当显式开了 MARGUERITE_TRAY_PROBE）。
    write_tray_probe_if_requested(app);
    Ok(())
}

/// 全局快捷键备选链：主键被系统占用时依次尝试后备组合
const SHORTCUT_CANDIDATES: &[&str] = &[
    "CmdOrCtrl+Shift+Space",
    "CmdOrCtrl+Shift+M",
    "CmdOrCtrl+Alt+M",
    "CmdOrCtrl+Shift+Comma",
];

/// 注册全局快捷键（切换主窗口）。若主键已被系统占用，自动降级到备选组合，
/// 避免「HotKey already registered」报错导致功能不可用。
fn register_shortcut(app: &tauri::AppHandle) {
    for spec in SHORTCUT_CANDIDATES {
        let shortcut: Shortcut = match spec.parse() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[phase-c] 快捷键解析失败 ({spec}): {e}");
                continue;
            }
        };
        match app
            .global_shortcut()
            .on_shortcut(shortcut, |app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    toggle_window(app.clone());
                }
            }) {
            Ok(_) => {
                eprintln!("[phase-c] 全局快捷键已注册: {spec}");
                return;
            }
            Err(e) => {
                eprintln!("[phase-c] 全局快捷键注册失败 ({spec}): {e}");
            }
        }
    }
    eprintln!("[phase-c] 警告: 全部快捷键组合均被占用，切换窗口请用托盘");
}

/// 插件清单目录候选（`MARGUERITE_PLUGINS_DIR` > cwd > exe 同目录/上溯 > 安装资源布局）。
///
/// 与 core 的 `gateway::market::plugin_manifest_dir()` 同构 —— 该函数是 `pub(crate)`，
/// 跨 crate 无法复用，故在此复刻候选项与「目录必须存在」的口径。
fn plugin_manifest_dir_local() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("MARGUERITE_PLUGINS_DIR") {
        if !p.trim().is_empty() {
            let path = std::path::PathBuf::from(p);
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    let cwd = std::env::current_dir().ok()?;
    let exe = std::env::current_exe().ok()?;
    let mut candidates = vec![
        cwd.join("plugins").join("manifests"),
        exe.parent()?.join("plugins").join("manifests"),
        exe.parent()?.parent()?.join("plugins").join("manifests"),
        exe.parent()?
            .join("resources")
            .join("plugins")
            .join("manifests"),
    ];
    candidates.retain(|p| p.is_dir());
    candidates.into_iter().next()
}

/// P0 S3：按需回读磁盘 `plugins/manifests/*.plugin.json` 真源。
///
/// 与 setup 内 S2 只读装载块同口径（读失败/解析失败**按文件告警后跳过**，不让启动失败），
/// 但按**文件路径排序**以保证顺序确定。仅在 `AppState` 快照为空时被
/// `snapshot_plugin_manifests()` 调用（如 setup 尚未跑、或清单目录当时不存在）。
fn load_plugin_manifests_local() -> Vec<marguerite_core::plugins::manifest::PluginManifest> {
    use marguerite_core::plugins::manifest::PluginManifest;

    let Some(dir) = plugin_manifest_dir_local() else {
        eprintln!(
            "[plugin] 未找到 plugins/manifests 目录（MARGUERITE_PLUGINS_DIR / cwd / exe 上溯）"
        );
        return Vec::new();
    };
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) => {
            eprintln!("[plugin] 清单目录 {} 不可读: {e}", dir.display());
            return Vec::new();
        }
    };

    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let is_manifest = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.ends_with(".plugin.json"))
            .unwrap_or(false);
        if is_manifest {
            paths.push(path);
        }
    }
    // read_dir 顺序由文件系统决定；排序后与平台无关，且 plugins_list 输出稳定。
    paths.sort();

    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        match std::fs::read_to_string(&path) {
            Ok(text) => match PluginManifest::from_json(&text) {
                Ok(m) => out.push(m),
                Err(e) => eprintln!("[plugin] 清单 {} 解析失败，已跳过: {e}", path.display()),
            },
            Err(e) => eprintln!("[plugin] 清单 {} 读取失败，已跳过: {e}", path.display()),
        }
    }
    out
}

/// 取插件真源快照：优先 `AppState`（setup 装入），快照为空时按需回读磁盘。
///
/// **不回写** `AppState`，避免在只读消费路径上引入写锁竞争。
fn snapshot_plugin_manifests(
    state: &State<'_, Arc<AppState>>,
) -> Vec<marguerite_core::plugins::manifest::PluginManifest> {
    if let Ok(guard) = state.plugin_manifests.lock() {
        if !guard.is_empty() {
            return guard.clone();
        }
    }
    load_plugin_manifests_local()
}

/// 解析 Marguerite Web 界面产物目录（打包资源 > exe 同目录/上溯 > 工作目录），
/// 供内嵌网关托管 `/control/` 控制台。
///
/// 找不到时返回 `None`，由 core 的 `GatewayState::new` 继续走
/// `MARGUERITE_WEBUI_DIST` 环境变量与 `detect_webui_dir()`（含 cwd 上溯
/// `../webui/dist`）——绝不能回退成相对路径 `webui/dist` 去短路探测，
/// 否则双击裸 exe（如 `target\release`）时网关会 serve 不存在的目录，
/// UI 加载旧实例或 404，新改动不可见。
fn resolve_webui_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    let probes = probe_webui_candidates(webui_dir_candidates(app));
    let idx = pick_freshest_webui(&probes)?;
    let chosen = &probes[idx];
    // 「多份副本、内容不一致」才是旧副本遮蔽新副本的现场：此时必须发出声音，
    // 否则用户看到的永远是旧界面，而日志里一切正常（2026-11-15 实测现场）。
    let shadows: Vec<&WebuiProbe> = probes
        .iter()
        .enumerate()
        .filter(|(i, p)| *i != idx && p.has_index && p.fingerprint != chosen.fingerprint)
        .map(|(_, p)| p)
        .collect();
    if shadows.is_empty() {
        eprintln!(
            "[webui] 使用 {}（fingerprint={}, built_at={}）",
            chosen.dir.display(),
            chosen.fingerprint.as_deref().unwrap_or("<none>"),
            format_built_at(chosen.built_at),
        );
    } else {
        let ignored = shadows
            .iter()
            .map(|p| {
                format!(
                    "{}（fingerprint={}, built_at={}）",
                    p.dir.display(),
                    p.fingerprint.as_deref().unwrap_or("<none>"),
                    format_built_at(p.built_at),
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        eprintln!(
            "[webui] 警告：探测到内容不一致的 webui/dist 副本，按最新构建选用 {}（fingerprint={}, built_at={}）；\
被忽略：{ignored}。若界面仍是旧版，说明你改的是被忽略的那一份。",
            chosen.dir.display(),
            chosen.fingerprint.as_deref().unwrap_or("<none>"),
            format_built_at(chosen.built_at),
        );
    }
    Some(chosen.dir.clone())
}

/// 一份 `webui/dist` 候选的探测结论。
///
/// 为什么不只看探测顺序：曾经的顺序是「resource_dir → exe 同级 → 上溯 → cwd」，
/// 在开发机上是 `target/debug/webui/dist`（上一次构建留下的副本）排在仓库
/// `webui/dist`（刚构建的真源）之前。结果是 `npm run build` 成功、文件确实更新，
/// 但壳继续托管旧副本 —— 「构建成功、界面仍旧」的假成功。
#[derive(Clone, Debug)]
struct WebuiProbe {
    dir: std::path::PathBuf,
    has_index: bool,
    /// `webui-artifact-manifest.json` 的 `sourceFingerprint`（构建内容指纹）。
    fingerprint: Option<String>,
    /// 构建时刻：优先 manifest 的 mtime（vite 构建流水线的最后一个产物），
    /// 没有 manifest 时退回 `index.html` 的 mtime。
    built_at: Option<std::time::SystemTime>,
}

const WEBUI_MANIFEST: &str = "webui-artifact-manifest.json";

fn probe_webui_candidates(candidates: Vec<std::path::PathBuf>) -> Vec<WebuiProbe> {
    candidates
        .into_iter()
        .map(|dir| {
            let has_index = dir.join("index.html").is_file();
            let manifest = dir.join(WEBUI_MANIFEST);
            let fingerprint = std::fs::read_to_string(&manifest)
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|v| {
                    v.get("sourceFingerprint")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string())
                });
            let built_at = std::fs::metadata(&manifest)
                .and_then(|m| m.modified())
                .ok()
                .or_else(|| {
                    std::fs::metadata(dir.join("index.html"))
                        .and_then(|m| m.modified())
                        .ok()
                });
            WebuiProbe {
                dir,
                has_index,
                fingerprint,
                built_at,
            }
        })
        .collect()
}

/// 在都含 `index.html` 的候选中挑「最新构建」的一份；全部无时间戳时退回探测顺序。
///
/// 返回值是候选下标（不是路径），便于调用方拿到同一份 `WebuiProbe` 做日志。
fn pick_freshest_webui(probes: &[WebuiProbe]) -> Option<usize> {
    let mut best: Option<(usize, std::time::SystemTime)> = None;
    for (i, p) in probes.iter().enumerate() {
        if !p.has_index {
            continue;
        }
        let at = p.built_at.unwrap_or(std::time::UNIX_EPOCH);
        // 严格大于：时间相同（含全部缺失）时保留下标更小者，即探测顺序。
        match best {
            Some((_, best_at)) if at <= best_at => {}
            _ => best = Some((i, at)),
        }
    }
    best.map(|(i, _)| i)
}

fn format_built_at(at: Option<std::time::SystemTime>) -> String {
    match at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        Some(d) => format!("unix:{}", d.as_secs()),
        None => "<unknown>".to_string(),
    }
}

/// 可执行文件所在目录（Windows 上必须用 `current_exe()` 兜底）。
///
/// `tauri::path::PathResolver::executable_dir()` 在 Tauri 2.11 的文档里明确写着
/// **Windows: Not supported**（内部 `dirs::executable_dir()` 在 Windows 返回 `None`
/// → `Err(UnknownPath)`）。因此原 `if let Ok(exe) = app.path().executable_dir()`
/// 这条腿在 Windows 上**恒不成立**，「exe 同目录 + 上溯 6 级」是死代码——实测裸 exe
/// 只探测到 resource_dir 与 cwd 两个候选。此处回退到 `std::env::current_exe()`，
/// 让该腿真正生效（双击 `target\release\marguerite-gui.exe` → 上溯找到仓库 `webui/dist`）。
fn exe_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    if let Ok(dir) = app.path().executable_dir() {
        return Some(dir);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// `resolve_webui_dir` 的全部候选路径（按探测顺序）。
///
/// 单独抽出供**诊断输出**使用：产物缺失时必须能让用户看到「到底找过哪些路径」，
/// 而不是静默白屏（P0-D 缺陷 1：裸 exe 出仓库 → `/control/` 404 白屏且日志谎报就绪）。
fn webui_dir_candidates(app: &tauri::AppHandle) -> Vec<std::path::PathBuf> {
    use tauri::Manager;
    let mut candidates = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("webui/dist"));
    }
    if let Some(exe) = exe_dir(app) {
        candidates.push(exe.join("webui/dist"));
        // 与 pyengine 侧车探测一致：从 exe 目录向上逐级查找 `webui/dist`，
        // 覆盖 `target\release\marguerite-gui.exe` 双击 → `marguerite\webui\dist`。
        let mut base = exe;
        for _ in 0..6 {
            match base.parent() {
                Some(p) => {
                    candidates.push(p.join("webui/dist"));
                    base = p.to_path_buf();
                }
                None => break,
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("webui/dist"));
    }
    candidates
}

/// 解析内嵌技能目录（打包资源），供 `setup` 注入 `config.skills.skills_dir`。
///
/// 与 `resolve_webui_dir` 同构：优先 `resource_dir()/skills`，其次 `executable_dir()/skills`
/// 及逐级上溯，最后 cwd 直连。仅当该目录真实存在才返回 `Some`，否则返回 `None`，
/// 由 core 继续走默认相对 `"skills"`（cwd 上溯）——保证开发期未复制技能时不破坏。
fn resolve_skills_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    let mut candidates = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("skills"));
    }
    if let Some(exe) = exe_dir(app) {
        candidates.push(exe.join("skills"));
        // 从 exe 目录向上逐级查找 `skills`，覆盖 `target\release` 双击等场景。
        let mut base = exe;
        for _ in 0..6 {
            match base.parent() {
                Some(p) => {
                    candidates.push(p.join("skills"));
                    base = p.to_path_buf();
                }
                None => break,
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("skills"));
    }
    candidates.into_iter().find(|p| p.is_dir())
}

/// 非阻塞原生对话框（用于非致命告警，如托盘不可用、网关未就绪）。
///
/// 在 Tauri 异步运行时上派生任务展示，不阻塞启动主流程。
fn alert_async(app: &tauri::AppHandle, title: &str, msg: &str) {
    let handle: tauri::AppHandle = app.app_handle().clone();
    let title = title.to_string();
    let msg = msg.to_string();
    tauri::async_runtime::spawn(async move {
        handle.dialog().message(msg).title(title).show(move |_| {});
    });
}

// ---------------------------------------------------------------------------
// 内嵌网关「界面就绪」判定（P0-D 缺陷 1）
//
// 历史缺陷：就绪判定只做一次 TCP `connect_timeout`——网关在监听即打印
// 「内嵌网关已在 127.0.0.1:18790 就绪」，但 `/control/` 实际返回 404
// （裸 exe 复制到仓库外、`webui/dist` 缺失时），窗口全白且日志谎报成功。
// 现在改为真实 `GET /control/` 并要求 HTTP 200 + 非兜底诊断页。
// ---------------------------------------------------------------------------

/// `/control/` 探测结论
#[derive(Debug, Clone, PartialEq, Eq)]
enum ControlProbe {
    /// HTTP 200 且返回真实控制台入口（非兜底诊断页）
    Ready,
    /// 网关在监听，但返回兜底诊断页（core 侧 `webui/dist` 缺失）
    FallbackPage { status: u16 },
    /// 其它 HTTP 状态码（期望 200）
    HttpStatus { status: u16 },
    /// 连接 / 读取失败
    Unreachable { reason: String },
}

/// 从原始 HTTP 响应判定 `/control/` 是否真的可用（纯函数，便于单测）。
///
/// 规则：
/// - `200` 且**不含**兜底诊断页标记 → [`ControlProbe::Ready`]；
/// - 含标记（core 的产物缺失诊断页，固定 503）→ [`ControlProbe::FallbackPage`]；
/// - 无合法状态行 → [`ControlProbe::Unreachable`]；
/// - 其它状态码 → [`ControlProbe::HttpStatus`]（同样视为未就绪）。
fn classify_control_response(raw: &str) -> ControlProbe {
    let status = raw
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let is_fallback = raw.contains(marguerite_core::gateway::server::WEBUI_MISSING_MARKER);
    match (status, is_fallback) {
        (200, false) => ControlProbe::Ready,
        (_, true) => ControlProbe::FallbackPage { status },
        (0, false) => ControlProbe::Unreachable {
            reason: "响应缺少合法状态行".to_string(),
        },
        _ => ControlProbe::HttpStatus { status },
    }
}

/// 对 `127.0.0.1:{生效端口}/control/` 发一次真实 HTTP/1.1 GET（手写请求，
/// 不引入新依赖、不走任何第三方 HTTP 客户端），返回原始响应文本。
fn fetch_control_page(port: u16, timeout: std::time::Duration) -> Result<String, String> {
    use std::io::{Read, Write};
    let addr: std::net::SocketAddr = ([127u8, 0, 0, 1], port).into();
    let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("连接 127.0.0.1:{port} 失败: {e}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("设置读超时失败: {e}"))?;
    let _ = stream.set_write_timeout(Some(timeout));
    stream
        .write_all(
            b"GET /control/ HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: marguerite-gui-readiness\r\nConnection: close\r\n\r\n",
        )
        .map_err(|e| format!("发送 GET /control/ 失败: {e}"))?;
    let _ = stream.flush();

    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > 512 * 1024 {
                    break;
                }
            }
            // 读超时：已读到的部分照常判定（不因末尾无 FIN 而丢弃整段响应）
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                break
            }
            Err(e) => return Err(format!("读取 /control/ 响应失败: {e}")),
        }
    }
    if buf.is_empty() {
        return Err("连接被立即关闭（无任何响应字节）".to_string());
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// 真实探测一次 `/control/` 可用性。
fn probe_control_page(port: u16, timeout: std::time::Duration) -> ControlProbe {
    match fetch_control_page(port, timeout) {
        Ok(raw) => classify_control_response(&raw),
        Err(reason) => ControlProbe::Unreachable { reason },
    }
}

fn http_status_code(raw: &str) -> Option<u16> {
    raw.lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()
}

fn bounded_probe_detail(raw: &str) -> String {
    let scrubbed = marguerite_core::observability::redact::scrub_text(raw);
    let mut end = scrubbed.len().min(1200);
    while !scrubbed.is_char_boundary(end) {
        end -= 1;
    }
    scrubbed[..end].to_string()
}

/// 把原始 `/api/health` 响应分成可执行证据。
///
/// 只有明确的其它服务身份才判 Foreign；损坏响应/非 JSON 不能被武断说成
/// “另一个程序”，统一是健康检查失败。`engine=rust` 但 `status!=ok` 也不能附着。
fn classify_health_evidence(raw: Option<String>) -> gateway_boot::HealthEvidence {
    use gateway_boot::HealthEvidence;
    let Some(raw) = raw else {
        return HealthEvidence::Unreachable {
            detail: "未取得 /api/health 响应（连接失败、超时或连接被关闭）".to_string(),
        };
    };
    let status = http_status_code(&raw);
    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("");
    let json = serde_json::from_str::<serde_json::Value>(body).ok();
    let engine = json
        .as_ref()
        .and_then(|value| value.get("engine"))
        .and_then(|value| value.as_str());
    let health_status = json
        .as_ref()
        .and_then(|value| value.get("status"))
        .and_then(|value| value.as_str());
    if engine == Some("rust") {
        if status == Some(200) && health_status == Some("ok") {
            return HealthEvidence::Healthy {
                version: json
                    .as_ref()
                    .and_then(|value| value.get("version"))
                    .and_then(|value| value.as_str())
                    .unwrap_or("unknown")
                    .to_string(),
            };
        }
        return HealthEvidence::Unhealthy {
            detail: format!(
                "health_http={status:?}, health_status={health_status:?}; body={}",
                bounded_probe_detail(body)
            ),
        };
    }
    if json.as_ref().is_some_and(|value| value.is_object())
        && (engine.is_some() || health_status.is_some())
    {
        return HealthEvidence::Foreign {
            detail: format!(
                "health_http={status:?}, engine={engine:?}, status={health_status:?}; 缺少可附着的 Marguerite 健康身份"
            ),
        };
    }
    HealthEvidence::Unhealthy {
        detail: format!(
            "health_http={status:?}; 响应不是有效的 Marguerite 健康 JSON: {}",
            bounded_probe_detail(&raw)
        ),
    }
}

fn collect_gateway_snapshot(
    port: u16,
    webui_missing: bool,
    webui_candidates: &[std::path::PathBuf],
) -> gateway_boot::Snapshot {
    let port_open = std::net::TcpStream::connect_timeout(
        &([127u8, 0, 0, 1], port).into(),
        std::time::Duration::from_millis(500),
    )
    .is_ok();
    let raw_health = fetch_health_probe(port, std::time::Duration::from_millis(1200));
    let health = classify_health_evidence(raw_health);
    let control = probe_control_page(port, std::time::Duration::from_millis(1200));
    let control = match control {
        ControlProbe::Ready => gateway_boot::ControlEvidence::Ready,
        ControlProbe::FallbackPage { status } => {
            gateway_boot::ControlEvidence::FallbackPage { status }
        }
        ControlProbe::HttpStatus { status } => gateway_boot::ControlEvidence::HttpStatus { status },
        ControlProbe::Unreachable { reason } => {
            gateway_boot::ControlEvidence::Unreachable { reason }
        }
    };
    gateway_boot::Snapshot {
        port,
        port_open,
        health,
        control,
        webui_missing,
        webui_candidates: webui_candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 端口占用者判定（R14）：区分「本产品网关」与「别的程序」
// ---------------------------------------------------------------------------
//
// 历史缺陷：端口被占 → 一律弹「Marguerite 已在运行」并 exit(1)。实测本机一个
// 残留 `marguerite-core.exe` 占着 18790 时，桌面端因此**完全无法启动**，
// 而桌面上并没有任何窗口 —— 用户被告知了一个不成立的事实，也没有恢复路径。
//
// 判定依据用 `/api/health` 的**结构化字段**（`engine == "rust"`），而不是
// 「TCP 能连上」：后者任何监听进程都满足，等于没判。

/// 端口占用者分类
#[derive(Debug, Clone, PartialEq, Eq)]
enum PortOwner {
    /// 端口空闲，可以自起网关
    Free,
    /// 本产品的 Rust 网关已在跑（可附着复用）
    OurGateway { version: String },
    /// 别的程序占着（不可附着）
    Foreign,
}

/// 从 `/api/health` 响应体判定占用者身份。
///
/// 纯函数，便于单测：输入是原始 HTTP 响应（含状态行），输出分类。
/// 判定必须同时满足 `status == "ok"` 与 `engine == "rust"`——只认其中一个
/// 会把恰好返回 `{"status":"ok"}` 的第三方服务误认成本产品网关。
fn classify_port_owner(raw: &str) -> PortOwner {
    let Some(body_start) = raw.find("\r\n\r\n").map(|i| i + 4) else {
        return PortOwner::Foreign;
    };
    // 状态行必须是 200；别的状态码说明该端口上不是健康的本产品网关
    if !raw.starts_with("HTTP/1.1 200") && !raw.starts_with("HTTP/1.0 200") {
        return PortOwner::Foreign;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw[body_start..]) else {
        return PortOwner::Foreign;
    };
    if v.get("engine").and_then(|x| x.as_str()) != Some("rust")
        || v.get("status").and_then(|x| x.as_str()) != Some("ok")
    {
        return PortOwner::Foreign;
    }
    PortOwner::OurGateway {
        version: v
            .get("version")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
            .to_string(),
    }
}

/// 探测指定端口当前归属（Free / 本产品网关 / 别的程序）。
///
/// D-1：端口由调用方传入（生效端口或指针里的候选端口），不再只探 DEFAULT_PORT——
/// 跨端口同数据目录的活实例正是原守卫漏检的场景。
fn probe_port_owner(port: u16) -> PortOwner {
    // 先试 bind：成功即空闲（guard 立刻释放，交给网关线程去绑）。
    match std::net::TcpListener::bind(std::net::SocketAddr::from(([127u8, 0, 0, 1], port))) {
        Ok(_guard) => return PortOwner::Free,
        Err(e)
            if e.kind() != std::io::ErrorKind::AddrInUse
                && e.kind() != std::io::ErrorKind::PermissionDenied =>
        {
            // 不是「被占用」而是别的绑定失败（如权限）：同样按不可用处理，
            // 交给后续 alert_fatal 报准确原因，而不是在这里猜。
            return PortOwner::Foreign;
        }
        Err(_) => {}
    }
    match fetch_health_probe(port, std::time::Duration::from_millis(1200)) {
        Some(raw) => classify_port_owner(&raw),
        None => PortOwner::Foreign,
    }
}

/// `GET /api/health` 原始响应（供端口归属判定）。失败返回 None。
fn fetch_health_probe(port: u16, timeout: std::time::Duration) -> Option<String> {
    use std::io::{Read, Write};
    let addr = std::net::SocketAddr::from(([127u8, 0, 0, 1], port));
    let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    stream
        .write_all(
            format!(
                "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > 64 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    (!buf.is_empty()).then(|| String::from_utf8_lossy(&buf).into_owned())
}

/// 冷启动超时后的**后台续探 + 自动导航**（R13，2026-10-18）。
///
/// 为什么需要：首轮就绪等待有截止时间（20s）。一旦超时，窗口停在 core 的
/// `/control/` 诊断页（503）或 WebView 的连接错误页，而**原实现没有任何恢复
/// 路径**——用户只能关掉重开，重开时网关早已就绪，于是表现为「重启一下就好了」
/// 这种最难复现、也最难解释的缺陷。
///
/// 本函数起一个 detached 线程，最多再等 [`LATE_READY_BUDGET`]；一旦 `/control/`
/// 真的就绪，就把主窗口导航回控制台。三项设计约束：
/// 1. **不阻塞启动**：全程后台，主线程该干嘛干嘛；
/// 2. **不重复建窗**：只对既有 `main` 窗口做 `navigate`，不新开窗口、不改变
///    用户已手动导航到别处之外的会话状态（`navigate` 仅重载控制台入口）；
/// 3. **失败静默**：再次超时只记一行 stderr，不再弹第二个对话框（避免叠加骚扰）。
static GATEWAY_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static GATEWAY_RECOVERY_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static GATEWAY_MANUAL_RETRIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GATEWAY_RETRY_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GATEWAY_LAST_FAILURE: std::sync::Mutex<Option<gateway_boot::GatewayFailure>> =
    std::sync::Mutex::new(None);

fn show_gateway_status_page(
    app: &tauri::AppHandle,
    failure: Option<&gateway_boot::GatewayFailure>,
) {
    if let Some(failure) = failure {
        mark_gateway_failure(Some(failure.clone()));
    }
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("[gateway] 主窗口缺失，无法显示网关错误页");
        return;
    };
    if let Err(error) = window.set_title("Marguerite · 网关恢复") {
        eprintln!("[gateway] 设置错误页标题失败: {error}");
    }
    let url = gateway_boot::STATUS_URL;
    if let Err(error) = window.navigate(
        url.parse()
            .unwrap_or_else(|_| unreachable!("gateway status URL is a fixed loopback URL")),
    ) {
        eprintln!("[gateway] 显示网关状态页失败: {error}");
    }
}

/// 自定义协议读取最近一次真实探测结论；没有失败证据时只显示等待，不伪造在线。
fn gateway_status_html() -> String {
    if GATEWAY_READY.load(std::sync::atomic::Ordering::SeqCst) {
        let url = control_url();
        return format!(
            "<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\">\
             <meta http-equiv=\"refresh\" content=\"0;url={url}\">\
             <body><p>网关已就绪，正在进入控制台…</p>\
             <p><a href=\"{url}\">若未自动跳转，请点此进入</a></p></body></html>"
        );
    }
    let failure = GATEWAY_LAST_FAILURE
        .lock()
        .ok()
        .and_then(|last| last.clone());
    let attempt = GATEWAY_MANUAL_RETRIES.load(std::sync::atomic::Ordering::SeqCst);
    match failure.as_ref() {
        Some(failure) => gateway_boot::render_failure_page(failure, attempt),
        None => gateway_boot::render_waiting_page().to_string(),
    }
}

fn mark_gateway_failure(failure: Option<gateway_boot::GatewayFailure>) {
    if let Ok(mut last) = GATEWAY_LAST_FAILURE.lock() {
        *last = failure;
    }
}

/// 启动/恢复共用的真实健康循环。
///
/// 与旧「90 秒后静默停止」不同：失败会分类显示在主窗，后台继续探测；
/// 手动重试只唤醒同一循环，不叠加网关运行时或多个导航线程。
fn spawn_gateway_recovery(
    app: tauri::AppHandle,
    port: u16,
    webui_missing: bool,
    webui_candidates: Vec<std::path::PathBuf>,
    manual_retry: bool,
) {
    if manual_retry {
        GATEWAY_MANUAL_RETRIES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        GATEWAY_RETRY_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // 链接的自定义协议响应本身会显示「正在重新检测」；这里不抢先导航，
        // 避免把用户点击的响应页覆盖成旧错误。唤醒后由探测线程更新最终状态。
    }
    if GATEWAY_RECOVERY_RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        eprintln!("[gateway] 恢复探测已在运行，本次重试不叠加线程");
        return;
    }
    std::thread::spawn(move || {
        struct RecoveryGuard;
        impl Drop for RecoveryGuard {
            fn drop(&mut self) {
                GATEWAY_RECOVERY_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _guard = RecoveryGuard;
        let mut machine = gateway_boot::RecoveryMachine::default();
        let initial_retries = GATEWAY_MANUAL_RETRIES.load(std::sync::atomic::Ordering::SeqCst);
        for _ in 0..initial_retries {
            machine.request_retry();
        }
        let mut first = true;
        let mut last_kind = None;
        let mut seen_generation =
            GATEWAY_RETRY_GENERATION.load(std::sync::atomic::Ordering::SeqCst);
        loop {
            let generation = GATEWAY_RETRY_GENERATION.load(std::sync::atomic::Ordering::SeqCst);
            let manual = generation != seen_generation;
            seen_generation = generation;
            if manual {
                machine.request_retry();
            }
            let snapshot = collect_gateway_snapshot(port, webui_missing, &webui_candidates);
            let failure = gateway_boot::classify_failure(&snapshot);
            if let Some(failure) = &failure {
                let kind_changed = last_kind.as_ref() != Some(&failure.kind);
                if first || manual || kind_changed {
                    eprintln!(
                        "[gateway] {} retry={} summary={} technical={}",
                        failure.kind.code(),
                        machine.attempts(),
                        failure.summary,
                        failure.technical
                    );
                }
                GATEWAY_READY.store(false, std::sync::atomic::Ordering::SeqCst);
                mark_gateway_failure(Some(failure.clone()));
                if first || manual || kind_changed {
                    let shown = failure.clone();
                    let show_app = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        show_gateway_status_page(&show_app, Some(&shown));
                    });
                }
                last_kind = Some(failure.kind.clone());
                let _ = machine.observe(Some(failure));
                first = false;
                std::thread::sleep(std::time::Duration::from_secs(2));
                continue;
            }

            GATEWAY_READY.store(true, std::sync::atomic::Ordering::SeqCst);
            mark_gateway_failure(None);
            alert_gateway_version_mismatch(
                &app,
                port,
                match &snapshot.health {
                    gateway_boot::HealthEvidence::Healthy { version } => version,
                    _ => "unknown",
                },
            );
            if machine.observe(None) == gateway_boot::RecoveryAction::Navigate {
                let url = control_url();
                let parsed_url = match url.parse() {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        eprintln!("[gateway] 控制台地址解析失败，将重试: {error}");
                        machine.reset_navigation_after_failed_navigate();
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        continue;
                    }
                };
                let nav_app = app.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                let scheduled = app.run_on_main_thread(move || {
                    let result = (|| {
                        let window = nav_app
                            .get_webview_window("main")
                            .ok_or_else(|| "主窗口缺失".to_string())?;
                        window
                            .navigate(parsed_url)
                            .map_err(|error| error.to_string())
                    })();
                    let _ = tx.send(result);
                });
                match scheduled {
                    Ok(()) => match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                        Ok(Ok(())) => {
                            eprintln!("[gateway] 健康与控制台检查通过，已进入 {url}");
                            return;
                        }
                        Ok(Err(error)) => {
                            eprintln!("[gateway] 就绪但导航失败，将重试: {error}");
                        }
                        Err(error) => {
                            eprintln!("[gateway] 导航结果未知，将重新探测: {error}");
                        }
                    },
                    Err(error) => eprintln!("[gateway] 导航调度失败，将重试: {error}"),
                }
                // observe 已记录 navigated；导航失败时不能被 AlreadyNavigated 挡住。
                machine.reset_navigation_after_failed_navigate();
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            return;
        }
    });
}

/// 错误页「重新检测」：唤醒唯一探测循环；若内嵌网关已退出/尚未启动，
/// 再走一次既有正常启动装配。`start_normal_backend` 自身有 chrome 一次性锁
/// 与网关启动防重入，因此这里可以安全重复调用。
fn retry_gateway_from_error_page(app: tauri::AppHandle) {
    let candidates = webui_dir_candidates(&app);
    spawn_gateway_recovery(
        app.clone(),
        gateway_port(),
        resolve_webui_dir(&app).is_none(),
        candidates,
        true,
    );
    if !EMBEDDED_GATEWAY_RUNNING.load(std::sync::atomic::Ordering::SeqCst)
        && !EMBEDDED_GATEWAY_STARTING.load(std::sync::atomic::Ordering::SeqCst)
    {
        let retry_app = app.clone();
        let _ = app.run_on_main_thread(move || start_normal_backend(&retry_app));
    }
}

// ───────────── D-1/D-2：生效网关端口（启动期一次解析，全壳单一事实源）─────────────
//
// 历史缺陷（D-1，2026-12-02 巡检实测）：端口被 DEFAULT_PORT 编译期钉死，端口守卫
// 只探 18790。同数据目录、异端口的网关（实测 18791）已在跑时，壳仍按 18790 自起
// 内嵌网关，升级预检冷备份撞上活实例持有的字节区间锁而饿死
// （GUI_CONTENDED_RETRY attempt=2/15 停滞），主窗口白屏。
//
// 现在：启动路由先解析生效端口——
//   1. `MARGUERITE_GATEWAY_PORT` 显式覆盖（D-2）；
//   2. 否则只读扫描 `<dataDir>/instances/*.json`（core auth 的指针基础设施，
//      绝不含 token），`process_alive(pid)` + 该端口 `/api/health`(200, engine=rust)
//      双重判活，发现同数据目录活实例即取其端口附着（D-1）；
//   3. 都没有才回退 DEFAULT_PORT 走原内嵌网关路径。
// 解析经 OnceLock 冻结一次；窗口 URL / 就绪探测 / 端口守卫全部共用 `gateway_port()`。
// 「仅回环 127.0.0.1」不变量不变：所有地址仍是 localhost/127.0.0.1。
// 令牌纪律：壳从不读令牌文件——附着时令牌仍由网关注入其托管的 /control/ 页面
// （data-ws-token，core server.rs::maybe_inject_index），走现有安全通道。

static EFFECTIVE_GATEWAY_PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

/// 本进程是否真的自起了内嵌网关（正常路径在 `gateway::run` 前置位）。
/// 附着模式保持 false：退出时不得删活实例的指针（见托盘 Quit）。
static OWN_EMBEDDED_GATEWAY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// 本进程的网关运行时是否已成功进入 `gateway::run`。bind 失败/提前退出会清回 false，
/// 供「重新检测」判断是否需要重新启动，而不是对不存在的端口无限空探。
static EMBEDDED_GATEWAY_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// 防止重试按钮并发创建多个 GatewayState / 运行时。
static EMBEDDED_GATEWAY_STARTING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 生效网关端口：全壳 URL / 探测的单一事实源（首次调用时解析并冻结）。
pub(crate) fn gateway_port() -> u16 {
    *EFFECTIVE_GATEWAY_PORT.get_or_init(resolve_gateway_port)
}

/// 解析顺序：显式覆盖 > 同数据目录活实例 > DEFAULT_PORT。
fn resolve_gateway_port() -> u16 {
    if let Some(port) = gateway_discovery::port_override_from_env() {
        eprintln!(
            "[gateway] 端口覆盖生效（{}={port}）：目标端口以覆盖值为准",
            gateway_discovery::PORT_OVERRIDE_ENV
        );
        return port;
    }
    let data_dir = Config::data_dir();
    let pointers = gateway_discovery::scan_instance_pointers(&data_dir);
    if let Some(port) = gateway_discovery::select_attach_port(
        &pointers,
        &data_dir,
        std::process::id(),
        marguerite_core::gateway::auth::process_alive,
        |candidate| health_confirms_same_instance(candidate, &data_dir),
    ) {
        eprintln!(
            "[gateway] 发现同数据目录的活实例（port={port}，指针 {} 份），启动将附着复用",
            pointers.len()
        );
        return port;
    }
    DEFAULT_PORT
}

/// 候选端口的健康确认：`/api/health` 200 + engine=rust + status=ok；
/// 响应带 `data_dir` 时还必须与本地一致（防 PID 复用/陈旧指针误附着；
/// 旧版网关无该字段时退回指针 dataDir 比较，已在 select_attach_port 完成）。
fn health_confirms_same_instance(port: u16, own_data_dir: &std::path::Path) -> bool {
    let Some(raw) = fetch_health_probe(port, std::time::Duration::from_millis(1200)) else {
        return false;
    };
    if !matches!(classify_port_owner(&raw), PortOwner::OurGateway { .. }) {
        return false;
    }
    if let Some(body) = raw.split("\r\n\r\n").nth(1) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
            if let Some(dir) = value.get("data_dir").and_then(|v| v.as_str()) {
                return gateway_discovery::same_data_dir(dir, &own_data_dir.to_string_lossy());
            }
        }
    }
    true
}

/// 控制台入口地址（单一定义，供窗口配置校验与延迟导航共用）。
fn control_url() -> String {
    format!("http://localhost:{}/control/", gateway_port())
}

/// 并发占用时的自动重试预算：15 次 × 2s ≈ 30s。
///
/// 只对 `GuardError::is_contended()` 生效；损坏类失败仍然立即进恢复页。
const CONTENTION_RETRY_LIMIT: u32 = 15;
const CONTENTION_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// 同一时刻只允许一个预检线程，避免「重新检查」按钮被连点后叠加冷备。
static PREFLIGHT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 以 `--safe` 重启自身，并退出当前实例。
///
/// 新进程不注册单实例插件（见 `run()`），所以可与旧实例短暂并存；
/// 旧实例延迟退出，给新进程留出端口释放时间。
fn spawn_safe_mode_instance(app: &tauri::AppHandle) {
    let exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("[safe-mode] 取 current_exe 失败：{error}");
            return;
        }
    };
    match std::process::Command::new(&exe).arg("--safe").spawn() {
        Ok(child) => eprintln!(
            "[safe-mode] 已启动安全模式实例 pid={} exe={}",
            child.id(),
            exe.display()
        ),
        Err(error) => {
            eprintln!("[safe-mode] 启动失败：{error}");
            return;
        }
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        app.exit(0);
    });
}

/// 桌面前台运行时每两分钟上报一次在线心跳。
///
/// 只更新官网设备列表的 `last_seen_at_ms`；站点不可达或令牌被吊销时静默
/// 结束本次上报，绝不影响本地授权判定。心跳线程随进程退出，不持有窗口。
fn spawn_license_presence(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(45));
        loop {
            if let Some(manager) = app.try_state::<licensing::LicenseManager>() {
                manager.report_presence();
            }
            std::thread::sleep(std::time::Duration::from_secs(120));
        }
    });
}

fn spawn_upgrade_preflight(app: tauri::AppHandle) {
    if PREFLIGHT_RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        eprintln!("[upgrade-guard] 预检已在进行，忽略重复请求");
        return;
    }
    std::thread::spawn(move || {
        // ── D-1/D-2 启动路由：先解析生效端口；目标端口已有本产品活网关 → 直接附着 ──
        //
        // 附着 = 跳过本进程的升级预检与内嵌网关。数据目录由活实例持有：它启动时
        // 已做过自己的启动检查，本进程再跑冷备份只会撞它持有的字节区间锁而饿死
        // （GUI_CONTENDED_RETRY 停滞、主窗口白屏的根因）。这里发现即附着，
        // 不再进入争用重试循环；无活实例时才走下方原有预检路径。
        let target_port = gateway_port();
        if let PortOwner::OurGateway { version } = probe_port_owner(target_port) {
            eprintln!(
                "[upgrade-guard] GUI_ATTACH port={target_port} version={version} reason=同数据目录活实例在跑，跳过本进程预检与内嵌网关"
            );
            let attach_app = app.clone();
            if let Err(error) = app.run_on_main_thread(move || {
                start_attached_backend(&attach_app, target_port, &version);
            }) {
                eprintln!("[gateway] 附着启动调度失败: {error}");
            }
            PREFLIGHT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        let mut attempts: u32 = 0;
        loop {
            attempts += 1;
            let progress_app = app.clone();
            let result =
                marguerite_core::persistence::upgrade_guard::startup_preflight_with_progress(
                    &mut |progress| {
                        let _ = progress_app.emit("upgrade://preflight-progress", progress);
                    },
                );
            match result {
                Ok(report) => {
                    let normal_app = app.clone();
                    if let Err(error) = app.run_on_main_thread(move || {
                        eprintln!("[upgrade-guard] GUI_APPSTATE_CONSTRUCTING");
                        normal_app.manage(Arc::new(AppState::new()));
                        normal_app.manage(licensing::LicenseManager::new());
                        spawn_license_presence(normal_app.clone());
                        eprintln!("[upgrade-guard] GUI_APPSTATE_READY");
                        if let Some(repair) = report.repair.as_ref().filter(|repair| repair.verified) {
                            if let Some(step) = repair.succeeded_step {
                                eprintln!(
                                    "UPGRADE_GUARD_REPAIRED step={step} rows={} verified={}",
                                    repair.rows_after, repair.verified
                                );
                            }
                        }
                        if let Some(pruned) = report.pruned {
                            eprintln!(
                                "[upgrade-guard] GUI_RETENTION kept={} removed={} failed={} orphans={} freed_bytes={}",
                                pruned.kept_backups,
                                pruned.removed_backups,
                                pruned.failed_removals,
                                pruned.removed_orphans,
                                pruned.freed_bytes
                            );
                            // 让「静默清理」变成可见：前端订阅 upgrade://retention 展示。
                            // 事件发不出去（前端未就绪/无 webview）不影响启动，错误被丢弃。
                            let retention_log = report
                                .backup_dir
                                .parent()
                                .map(|root| root.join("retention.log").display().to_string());
                            let _ = normal_app.emit(
                                "upgrade://retention",
                                serde_json::json!({
                                    "kept": pruned.kept_backups,
                                    "removed": pruned.removed_backups,
                                    "failed": pruned.failed_removals,
                                    "orphans": pruned.removed_orphans,
                                    "freedBytes": pruned.freed_bytes,
                                    "logPath": retention_log,
                                }),
                            );
                        }
                        eprintln!(
                            "[upgrade-guard] GUI_NORMAL_START files={} backup={} attempts={}",
                            report.file_count,
                            report.backup_dir.display(),
                            attempts
                        );
                        start_normal_backend(&normal_app);
                    }) {
                        eprintln!("[upgrade-guard] 正常启动调度失败: {error}");
                    }
                    PREFLIGHT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                Err(error) if error.is_contended() && attempts <= CONTENTION_RETRY_LIMIT => {
                    eprintln!(
                        "[upgrade-guard] GUI_CONTENDED_RETRY attempt={attempts}/{CONTENTION_RETRY_LIMIT} error={error}"
                    );
                    std::thread::sleep(CONTENTION_RETRY_INTERVAL);
                }
                Err(error) => {
                    let contended = error.is_contended();
                    let recovery_app = app.clone();
                    if let Err(spawn_error) = app.run_on_main_thread(move || {
                        let shown = if contended {
                            // 并发写入不是数据损坏：给「占用 + 重试」页，不给只读恢复页。
                            recovery::show_contention(&recovery_app, &error, attempts)
                        } else {
                            recovery::show_in_window(&recovery_app, error)
                        };
                        if let Err(show_error) = shown {
                            eprintln!("[upgrade-guard] 恢复窗启动失败: {show_error}");
                        }
                    }) {
                        eprintln!("[upgrade-guard] 恢复窗调度失败: {spawn_error}");
                    }
                    PREFLIGHT_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
            }
        }
    });
}

/// 附着网关版本与壳期望不一致时的可见告警（R14 纪律：不静默连旧版）。
///
/// 版本一致时什么都不做；不一致时弹一次非阻塞原生对话框：界面由那个网关托管，
/// 契约可能错位，给可执行处置（关掉那个进程再重启），而不是让用户对着
/// 无法解释的功能缺失猜。从 `start_normal_backend` 抽出，D-1 附着路径共用。
fn alert_gateway_version_mismatch(app: &tauri::AppHandle, port: u16, version: &str) {
    if version == env!("CARGO_PKG_VERSION") {
        return;
    }
    alert_async(
        app,
        "已连接到另一个版本的网关",
        &format!(
            "127.0.0.1:{port} 上运行的网关版本为 {version}，当前桌面端为 {}。\n\
             界面由该网关托管，若出现功能缺失或契约错误，请先关闭那个进程（可能是 CLI/TUI 或旧版桌面端）再重启。",
            env!("CARGO_PKG_VERSION")
        ),
    );
}

/// 壳级 chrome：系统托盘 + 窗口切换全局快捷键 + 智能体层热键。
///
/// 从 `start_normal_backend` 抽出（D-1）：附着路径同样需要这套壳能力，
/// 两条启动路径共用本函数。职责全部委托既有实现（`build_tray` /
/// `register_shortcut` / `register_agent_layer_hotkey`），不另造一份。
///
/// 每进程只装一次：恢复页「重新检查」会让启动路由再走一遍，重复建托盘 /
/// 注册快捷键会叠加图标或报「HotKey already registered」。
fn install_shell_chrome(app: &tauri::AppHandle) {
    static CHROME_INSTALLED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if CHROME_INSTALLED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        eprintln!("[shell] chrome 已安装过，跳过重复装配");
        return;
    }
    if let Err(e) = build_tray(app) {
        // 托盘非致命：用原生对话框告知，但继续启动（不退出）。
        alert_async(
            app,
            "系统托盘不可用",
            &format!("托盘初始化失败，部分快捷操作将不可用：{e}"),
        );
    }
    register_shortcut(app);
    match register_agent_layer_hotkey(app) {
        Ok(spec) => eprintln!("[agent-layer] 热键已注册: {spec}"),
        Err(error) => {
            let spec = read_agent_layer_hotkey();
            report_agent_layer_hotkey_error(app, &spec, &error);
        }
    }
}

/// D-1 附着启动：复用同数据目录已在跑的网关，本进程**不自起内嵌网关**。
///
/// 与 `start_normal_backend` 的分工：正常路径 = 升级预检 + 自起网关；
/// 附着路径跳过预检（活实例启动时已做过自己的检查，本进程再跑冷备份只会撞
/// 它持有的字节区间锁而饿死），只做壳侧装配：
/// 1. 登记 `AppState` / `LicenseManager`（壳命令与授权心跳仍要真实状态）；
/// 2. 版本不一致如实告警 + 安装壳级 chrome（与正常路径同一套函数）；
/// 3. 解锁 splash 门禁后，等 `/control/` 真就绪把主窗口导航到附着端口
///    （`control_url()` 单一事实源，端口已在启动路由冻结为 `port`）。
///
/// `OWN_EMBEDDED_GATEWAY` 保持 false：退出时不删活实例的指针（见托盘 Quit）。
/// 令牌纪律不变：壳不读令牌文件，鉴权由对端网关注入其托管的 /control/ 页面完成。
fn start_attached_backend(app: &tauri::AppHandle, port: u16, version: &str) {
    eprintln!("[upgrade-guard] GUI_ATTACH_APPSTATE_CONSTRUCTING port={port} version={version}");
    app.manage(Arc::new(AppState::new()));
    app.manage(licensing::LicenseManager::new());
    spawn_license_presence(app.clone());
    eprintln!("[upgrade-guard] GUI_ATTACH_APPSTATE_READY port={port}");
    alert_gateway_version_mismatch(app, port, version);
    install_shell_chrome(app);
    // splash 的「进入控制台」按钮由 stage=complete 的进度事件解锁（splash.js 门禁）。
    // 附着路径没有本进程的预检，但活实例已完成它自己的启动检查——如实发一条
    // 完成事件，计数为 0（本进程确实没有拷贝任何文件），不伪造进度数字。
    let _ = app.emit(
        "upgrade://preflight-progress",
        serde_json::json!({
            "stage": "complete",
            "completed_files": 0,
            "total_files": 0,
            "completed_bytes": 0,
            "total_bytes": 0,
            "elapsed_ms": 0,
        }),
    );

    // 与内嵌路径共用健康 + 控制页双证据恢复循环。附着网关的产物由对端管理，
    // 因此不传本进程的 webui 候选；健康失败时绝不导航到它的 /control/。
    spawn_gateway_recovery(app.clone(), port, false, Vec::new(), false);
}

fn start_normal_backend(app: &tauri::AppHandle) {
    eprintln!("[upgrade-guard] GUI_GATEWAY_SETUP");
    let handle = app.clone();
    // D-2：生效端口（覆盖/附着解析已在启动路由冻结；此处只读同一事实源）。
    let port = gateway_port();

    // ── 单实例 / 端口占用守卫（127.0.0.1:生效端口）──
    //
    // R14（2026-10-19）修：原实现把「端口被占用」**一律**当成「另一个 Marguerite
    // 正在运行」，弹窗后 `exit(1)`。但实测（2026-10-18 本机）一个残留的
    // `marguerite-core.exe`（CLI/服务进程）占着 18790 时，桌面端会**拒绝启动**并
    // 谎称「Marguerite 已在运行」——而桌面上根本没有窗口，用户唯一能做的只有
    // 重启机器。这是把「端口冲突」误判成「单实例」的语义错误。
    //
    // 现在先**问清楚占用者是谁**（`GET /api/health` 的 `engine=rust` + `version`）：
    // - 本产品网关 → **附着复用**（不再自起一个），窗口直接连它；版本不一致时
    //   如实弹一次提示（不静默连旧版，避免界面出现无法解释的契约错误）；
    // - 别的程序 → 给出可执行的处置指引（查 PID / 结束进程 / 改端口），不装作
    //   「另一个 Marguerite 在跑」。
    //
    // D-1 后这里通常是「Free」：目标端口已有活实例的情形在启动路由
    // （spawn_upgrade_preflight 首段）就被附着截走，不会走到预检之后。
    // 保留本守卫兜住预检期间端口被抢的竞态。
    let port_owner = probe_port_owner(port);
    if let PortOwner::Foreign = port_owner {
        // 不退出进程：恢复循环会把「端口冲突/健康失败」分类显示在主窗，
        // 用户释放端口后可直接重新检测。此处仍不把外部服务当本产品网关附着。
        eprintln!("[gateway] 127.0.0.1:{port} 未通过本产品健康检查；进入可重试恢复页，不冒充在线");
    }
    let attached_gateway = match &port_owner {
        PortOwner::OurGateway { version } => {
            eprintln!(
                        "[gateway] 端口 {port} 上已有 Marguerite 网关（version={version}），进入附着模式：复用现有网关，不再自起一个"
                    );
            alert_gateway_version_mismatch(&handle, port, version);
            true
        }
        _ => false,
    };

    install_shell_chrome(&handle);

    // ── 内嵌统一网关（双引擎桥）：桌面端承载 Marguerite Web 界面 ──
    // 同进程启动 18790 回环网关并托管 webui/dist 控制台，Web 界面经
    // `ws://localhost:18790/ws` 走 RPC v3 全量方法（渠道/技能/记忆/工具）。
    // 端口占用由上方健康归属守卫分类；若 bind 仍因竞态失败，恢复页会显示
    // 真实错误并允许重试，不会静默降级到未通过健康检查的陈旧实例。
    let webui_candidates = webui_dir_candidates(app);
    let webui_dir = resolve_webui_dir(app);
    let webui_missing = webui_dir.is_none();
    if webui_missing {
        eprintln!(
            "[gateway] 未找到 webui/dist（探测 {} 个候选路径）：/control/ 将回诊断页而非控制台",
            webui_candidates.len()
        );
    }
    let bundled_skills = resolve_skills_dir(app);
    let gw_app = app.clone();
    if attached_gateway {
        eprintln!("[gateway] 附着模式：复用 127.0.0.1:{port} 上已有的网关，跳过内嵌网关启动");
    } else if EMBEDDED_GATEWAY_RUNNING.load(std::sync::atomic::Ordering::SeqCst)
        || EMBEDDED_GATEWAY_STARTING.swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        eprintln!("[gateway] 内嵌网关已在运行/启动中，重试不重复创建");
    } else {
        std::thread::spawn(move || {
            struct StartingGuard;
            impl Drop for StartingGuard {
                fn drop(&mut self) {
                    EMBEDDED_GATEWAY_STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
                    EMBEDDED_GATEWAY_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _starting_guard = StartingGuard;
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    // 不退出桌面壳：恢复页保留重试/重启出口，并记录真实失败。
                    eprintln!("[gateway] Tokio 运行时初始化失败: {e}");
                    return;
                }
            };
            rt.block_on(async move {
                    // 会话入口叠加「用户选择的模型」：网关的 `ctx.config` 是 chat 发信的
                    // 密钥/模型判据（`gateway::chat` 的 api_key 门禁、`system.health` 上报的
                    // provider/model），若这里只读 config.yaml，则会与 `models.json` 里
                    // 用户选中的档案分叉——表现为「界面显示 A 模型，实际跑 B」。
                    let mut config = marguerite_core::model::selector::apply_effective_model(
                        &marguerite_core::persistence::config::Config::load().unwrap_or_default(),
                    );
                    // 安装版：把打包内嵌的技能目录（resource_dir/skills 等）注入
                    // config.skills.skills_dir，使 WebUI skills.list 能枚举到内置技能；
                    // 开发期 src-tauri/skills 未复制时 bundled_skills 为 None，保留默认
                    // 相对 "skills"（cwd 上溯）以兼容本地源码运行。仅改内存快照，不落盘，
                    // 避免安装路径变更后残留绝对路径失效。
                    if let Some(skills) = bundled_skills {
                        config.skills.skills_dir = skills.to_string_lossy().into_owned();
                    }
                    // ── P0 S2：插件 patch 层**只读装载**（解析 + 校验 + 排序 + 摘要日志）──
                    // 现状：「装了不动」在本项目是**完全静默**的（清单只被当数据读）。
                    // 本切片只加载一次并打一行摘要；**不 apply 到槽位**（见后续切片 S4），
                    // 不改 GatewayState、不新增 RPC。装载失败仅告警，绝不让启动失败。
                    {
                        use marguerite_core::plugins::manifest::PluginManifest;
                        use marguerite_core::plugins::patch;

                        let known: Vec<PluginManifest> =
                            match plugin_manifest_dir_local() {
                                Some(dir) => match std::fs::read_dir(&dir) {
                                    Ok(entries) => {
                                        let mut out = Vec::new();
                                        for entry in entries.flatten() {
                                            let path = entry.path();
                                            let is_manifest = path
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .map(|n| n.ends_with(".plugin.json"))
                                                .unwrap_or(false);
                                            if !is_manifest {
                                                continue;
                                            }
                                            match std::fs::read_to_string(&path) {
                                                Ok(text) => match PluginManifest::from_json(&text) {
                                                    Ok(m) => out.push(m),
                                                    Err(e) => eprintln!(
                                                        "[patch] 清单 {} 解析失败，已跳过: {e}",
                                                        path.display()
                                                    ),
                                                },
                                                Err(e) => eprintln!(
                                                    "[patch] 清单 {} 读取失败，已跳过: {e}",
                                                    path.display()
                                                ),
                                            }
                                        }
                                        out
                                    }
                                    Err(e) => {
                                        eprintln!(
                                            "[patch] 清单目录 {} 不可读: {e}",
                                            dir.display()
                                        );
                                        Vec::new()
                                    }
                                },
                                None => {
                                    eprintln!(
                                        "[patch] 未找到 plugins/manifests 目录，patch 校验将全部报 orphan_target"
                                    );
                                    Vec::new()
                                }
                            };

                        // P0 S3：把真源清单快照存进 AppState（供 plugins_list / doctor_check 读取）。
                        // 只加字段，不改 GatewayState、不改本块既有校验语义。
                        if let Some(state) = gw_app.try_state::<Arc<AppState>>() {
                            if let Ok(mut guard) = state.plugin_manifests.lock() {
                                *guard = known.clone();
                            }
                        }

                        match patch::patches_dir() {
                            Some(dir) => match patch::PatchLayer::load_dir(&dir) {
                                Ok(layers) => {
                                    let summary = patch::summarize(&layers, &known);
                                    // P0 S3：patch 摘要（含诊断）同样存入 AppState，供 doctor 消费。
                                    if let Some(state) = gw_app.try_state::<Arc<AppState>>() {
                                        if let Ok(mut guard) = state.plugin_patch_summary.lock() {
                                            *guard = Some(summary.clone());
                                        }
                                    }
                                    let profiles = summary
                                        .by_profile
                                        .iter()
                                        .map(|(p, n)| format!("{p}={n}"))
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    eprintln!(
                                        "[patch] 装载 {} 条 patch（profile: {}），诊断 {} 条",
                                        summary.total,
                                        if profiles.is_empty() {
                                            "无".to_string()
                                        } else {
                                            profiles
                                        },
                                        summary.diagnostics.len()
                                    );
                                    for d in &summary.diagnostics {
                                        eprintln!(
                                            "[patch] [{}] target={} {}",
                                            d.code, d.target, d.message
                                        );
                                    }
                                }
                                Err(e) => {
                                    eprintln!("[patch] patch 目录 {} 装载失败: {e:#}", dir.display())
                                }
                            },
                            None => eprintln!(
                                "[patch] 未找到 patch 目录（MARGUERITE_PATCHES_DIR / plugins/patches）"
                            ),
                        }
                    }

                    match GatewayState::new(config, webui_dir) {
                        Ok(state) => {
                            let state = std::sync::Arc::new(state);
                            // WP-C：注入「建窗」宿主 —— 必须早于 `gateway::run`，
                            // 否则第一批 `taskBall.*` 会拿到 HOST_UNAVAILABLE。
                            // 没注入时 core 如实回 HOST_UNAVAILABLE（CLI/TUI 就该如此），
                            // 而不是假装 created:true —— 这正是本轮要消灭的假成功。
                            marguerite_core::gateway::task_ball::install_host(
                                std::sync::Arc::new(TauriTaskBallHost::new(gw_app.clone())),
                            );
                            // 多屏窗口编排（`window.*`）的宿主：与 taskBall 同理，必须早于
                            // `gateway::run`。没注入时 core 如实回 UNAVAILABLE +
                            // reason:"HOST_UNAVAILABLE"（CLI / TUI 就该如此），不会假装
                            // 窗口已经建出来。
                            marguerite_core::gateway::window_host::install_host(
                                std::sync::Arc::new(TauriWindowHost::new(gw_app.clone())),
                            );
                            // D-1：本进程确实要自起内嵌网关——置位后托盘 Quit 才删
                            // 自己的实例指针（附着路径从不走到这里，标志保持 false）。
                            OWN_EMBEDDED_GATEWAY
                                .store(true, std::sync::atomic::Ordering::SeqCst);
                            EMBEDDED_GATEWAY_RUNNING
                                .store(true, std::sync::atomic::Ordering::SeqCst);
                            // D-2：bind 生效端口（覆盖/附着解析的单一事实源），
                            // 不再钉死 DEFAULT_PORT——否则覆盖端口时窗口指向的
                            // 地址与网关实际监听的端口分叉，控制台必白屏。
                            if let Err(e) = gateway::run(state, port).await {
                                // bind 竞态/运行失败由健康循环持续分类展示；不杀占用进程，
                                // 也不退出整个桌面壳，用户释放端口后可直接重试。
                                EMBEDDED_GATEWAY_RUNNING
                                    .store(false, std::sync::atomic::Ordering::SeqCst);
                                eprintln!("[gateway] 内嵌网关在 127.0.0.1:{port} 运行失败: {e}");
                                let failure = gateway_boot::GatewayFailure {
                                    kind: gateway_boot::FailureKind::PortConflict,
                                    title: "内嵌网关启动失败".to_string(),
                                    summary: format!(
                                        "内嵌网关未能在 127.0.0.1:{port} 启动：{e}"
                                    ),
                                    hint: format!(
                                        "请检查端口占用后点「重新检测」；若端口已释放，重试会重新启动网关。\n\
                                         查询：netstat -ano | findstr :{port}"
                                    ),
                                    technical: format!("{e:#}"),
                                };
                                let failure_app = gw_app.clone();
                                let _ = gw_app.run_on_main_thread(move || {
                                    show_gateway_status_page(&failure_app, Some(&failure));
                                });
                            }
                        }
                        Err(e) => {
                            eprintln!("[gateway] GatewayState 初始化失败: {e}");
                            let failure = gateway_boot::GatewayFailure {
                                kind: gateway_boot::FailureKind::HealthFailed,
                                title: "网关状态初始化失败".to_string(),
                                summary: format!("无法初始化网关状态：{e}"),
                                hint: "请先检查数据目录与配置，再点「重新检测」；不要删除原始数据。"
                                    .to_string(),
                                technical: format!("{e:#}"),
                            };
                            let failure_app = gw_app.clone();
                            let _ = gw_app.run_on_main_thread(move || {
                                show_gateway_status_page(&failure_app, Some(&failure));
                            });
                        }
                    }
                });
        });
    }

    // 首帧仍是本地 splash；后台真实探测，不阻塞主线程。健康 + /control/ 双证据
    // 通过后由 spawn_gateway_recovery 立即导航，失败则显示可重试分类错误页。
    const SPLASH_MAX_DWELL_MS: u64 = 1_200;
    eprintln!("[splash] 等待真实就绪，不追加人工品牌停留（上限 {SPLASH_MAX_DWELL_MS}ms）");
    spawn_gateway_recovery(handle, port, webui_missing, webui_candidates, false);
}

/// 打开 WebView 调试器（internal）。
///
/// 仅 `internal` 通道通过 feature 启用了 `tauri/devtools`。
#[cfg(feature = "internal")]
#[tauri::command]
fn open_devtools(window: tauri::WebviewWindow) -> Result<(), String> {
    window.open_devtools();
    Ok(())
}

/// public 包如实返回不可用，而不是假装成功，避免把「点了没反应」误判成缺陷。
#[cfg(not(feature = "internal"))]
#[tauri::command]
fn open_devtools(_window: tauri::WebviewWindow) -> Result<(), String> {
    Err("devtools is only available in the internal channel".to_string())
}

/// 调试/验收开关 `MARGUERITE_CDP_PORT`（如 9333）对应的 WebView2 浏览器参数。
///
/// 未设置时返回 `None`，行为与正式构建完全一致。**所有窗口必须用同一份参数**：
/// Tauri 2.12.5 没有把 per-window dataDirectory 传给 WebView2，不同参数共用同一
/// user-data 目录会被 WebView2 以 HRESULT(0x8007139F) 拒绝启动 —— 所以程序化建窗
/// （任务浮球 / 对话浮窗 / Mallow 桌宠）也要走这里，不能只给主窗口加。
///
/// 进程级 `OnceLock`：同一次运行里每个窗口拿到的字符串逐字节相同。
pub(crate) fn cdp_browser_args() -> Option<&'static str> {
    static ARGS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ARGS.get_or_init(|| {
        let port = std::env::var("MARGUERITE_CDP_PORT").ok()?;
        let port = port.trim();
        if port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        Some(format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
        ))
    })
    .as_deref()
}

/// 应用入口
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 内测构建：把「关被动遥测」的默认值写进本进程环境，侧车（pyengine）作为子进程继承。
    // 这段整体被 `#[cfg(not(feature = "public"))]` 摘除，正式版二进制里不存在；
    // 取值来自 `edition::PRIVACY_ENV_DEFAULTS`（编译期常量），不读配置、不接受命令行覆盖。
    #[cfg(not(feature = "public"))]
    {
        for (key, value) in edition::PRIVACY_ENV_DEFAULTS {
            if std::env::var_os(key).is_none() {
                std::env::set_var(key, value);
            }
        }
    }
    // internal 通道在代码层关闭外网更新检查：用户点按钮也不会发出请求。
    // 仅作用于外网；本地回环（127.0.0.1 / localhost / 网关 WS）不受影响。
    marguerite_core::gateway::update::set_network_enabled(licensing::BUILD_CHANNEL != "internal");
    install_gui_panic_hook();
    // 通道默认日志级别：仅在用户/环境未显式设置 RUST_LOG 时注入。
    // 注：Rust 侧当前没有 tracing 初始化，真正消费它的是 Python 侧车
    // （core/src/pyengine/sidecar.rs 把 RUST_LOG 映射成 OPENSQUILLA_LOG_LEVEL）。
    if std::env::var_os("RUST_LOG").is_none() {
        #[cfg(feature = "public")]
        std::env::set_var("RUST_LOG", "info");
        #[cfg(not(feature = "public"))]
        std::env::set_var("RUST_LOG", "debug");
    }
    let mut context = tauri::generate_context!();
    // 调试/验收开关开启时，config 里的窗口改由 setup 用 builder 显式创建：
    // Tauri 2.12.5 的自动建窗路径（app.rs `WebviewWindowBuilder::from_config(..)?.build()?`）
    // 从不读 `WindowConfig.additional_browser_args` —— 该字段只在 builder 的 setter 里被消费，
    // 写进 config 到不了 wry/WebView2（本机 WebView2 158 实测不产生 CDP 端口）。
    // `create = false` 是官方给的「跳过自动建窗」开关（tauri-utils `WindowConfig::create`），
    // 窗口定义本身原样 clone 出来交给 setup；原本就不自动创建的窗口（create 已是 false）不动。
    let mut deferred_windows = Vec::new();
    if cdp_browser_args().is_some() {
        for window in &mut context.config_mut().app.windows {
            if window.create {
                window.create = false;
                deferred_windows.push(window.clone());
            }
        }
    }
    let builder = tauri::Builder::default()
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { .. } => {
                    save_main_window_state(window.app_handle(), true);
                }
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                    save_main_window_state(window.app_handle(), false);
                }
                tauri::WindowEvent::Destroyed => {
                    save_main_window_state(window.app_handle(), true);
                }
                _ => {}
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if !should_hide_instead_of_close(window.label()) {
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
                if !CLOSE_TO_TRAY_HINT_SENT.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    use tauri_plugin_notification::NotificationExt;
                    let _ = window
                        .app_handle()
                        .notification()
                        .builder()
                        .title("Marguerite 仍在后台运行")
                        .body("运行中的任务不会中断。点托盘图标可恢复窗口；要真正退出请用托盘菜单「退出 Marguerite」。")
                        .show();
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        ;
    // 内测版（internal）不注册 updater 插件：tauri 的更新检查全部经由 UpdaterExt，
    // 插件未注册时 `updater_builder()` 在 init 阶段即返回 Err（5 个调用点都已正确处理
    // 该 Err，见 check_for_updates 的 map_err），**因此不会发起任何外网请求**。
    //
    // 这是「内测版无需联网」的第二道闸：
    //   第一道 = core/src/gateway/update.rs 的 set_network_enabled（注入见本文件 :5891），
    //            覆盖 core 侧对 api.github.com / raw.githubusercontent.com 的检查；
    //   第二道 = 此处，覆盖 tauri-plugin-updater 对 tauri.conf.json 里 endpoints 的检查。
    // 正式版保持原行为（tauri.conf.json 的 updater.active = true）。
    let builder = if licensing::BUILD_CHANNEL == "internal" {
        builder
    } else {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    };
    // 安全模式实例必须能与原实例并存：既不抢单实例锁，也不把参数转交给旧实例。
    let safe_mode =
        marguerite_core::persistence::safe_mode::requested(&std::env::args().collect::<Vec<_>>());
    let builder = if safe_mode {
        eprintln!("[safe-mode] 本次为安全模式启动：跳过单实例插件");
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
    };
    let app_result = builder
        // 恢复页/占用页的按钮没有 IPC 通道（页面是 Chromium 错误页），
        // 所以用自定义协议做「点击 → Rust 动作」的真通道，而不是只改文案。
        .register_uri_scheme_protocol("marguerite-control", |app, request| {
            let path = request.uri().path().to_string();
            let html = if path.starts_with("/safe-mode") {
                // tauri 2.12 起 `register_uri_scheme_protocol` 的回调首参由 `&AppHandle`
                // 改为 `UriSchemeContext`；必须经 `app_handle()` 取回 AppHandle，
                // 直接把 app 传进去会得到 E0308（expected &AppHandle）与 E0599（无 clone）。
                spawn_safe_mode_instance(app.app_handle());
                "<!doctype html><meta charset=\"utf-8\"><body style=\"font-family:Segoe UI,sans-serif;padding:24px\">正在以只读安全模式重新启动（不读写你的数据）…</body>".to_string()
            } else if path.starts_with("/retry-startup") {
                spawn_upgrade_preflight(app.app_handle().clone());
                "<!doctype html><meta charset=\"utf-8\"><body style=\"font-family:Segoe UI,sans-serif;padding:24px\">正在重新执行启动检查；就绪后窗口会自动回到主界面。</body>".to_string()
            } else if path.starts_with(gateway_boot::RETRY_PATH) {
                let handle = app.app_handle().clone();
                retry_gateway_from_error_page(handle);
                let attempt = GATEWAY_MANUAL_RETRIES.load(std::sync::atomic::Ordering::SeqCst);
                gateway_boot::render_retry_page(attempt)
            } else if path.starts_with(gateway_boot::RESTART_PATH) {
                app.app_handle().restart()
            } else if path.starts_with("/gateway-status") {
                gateway_status_html()
            } else {
                "<!doctype html><meta charset=\"utf-8\"><body style=\"font-family:Segoe UI,sans-serif;padding:24px\">未知操作</body>".to_string()
            };
            tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(html.into_bytes())
                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
        })
        .setup(move |app| {
            // CDP 开关开启时窗口在 config 里被标成 create=false（见 run() 开头），这里补建。
            // 必须早于 restore_main_window_state —— 后者读的是已经存在的 main 窗口。
            if let Some(args) = cdp_browser_args() {
                for window_config in &deferred_windows {
                    tauri::WebviewWindowBuilder::from_config(app.handle(), window_config)?
                        .additional_browser_args(args)
                        .build()?;
                }
            }
            // P0：先恢复上次窗口几何，再启动升级预检（预检不依赖窗口）。
            restore_main_window_state(app.handle());
            // 半隔离检测前移到普通启动路径：原先只在升级预检/设置页里打，
            // 日常启动「只设了 MARGUERITE_DATA_DIR」的环境一句提示都没有。
            marguerite_core::persistence::upgrade_guard::warn_half_isolation_once();
            spawn_upgrade_preflight(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            guard_check,
            // 托盘图标定位（Shell_NotifyIconGetRect → 屏幕矩形），供自动化点到那个图标
            tray_probe_state,
            // 开机自启动（HKCU Run 键，零依赖；见文件上方说明与安装器同步要求）
            autostart_status,
            autostart_set,
            repair_code,
            plan_task,
            app_startup_diagnostics,
            run_turn,
            approval_approve,
            approval_deny,
            approval_decide,
            toggle_window,
            show_window,
            hide_window,
            open_devtools,
            // Mallow 桌宠（168×208 独立小窗，独立命令组，契约与托盘菜单同步）
            mallow_pet::mallow_pet_show,
            mallow_pet::mallow_pet_hide,
            mallow_pet::mallow_pet_toggle,
            mallow_pet::mallow_pet_open_chat,
            // P0-4：任务悬浮球（与桌宠同构的独立命令组）
            task_overlay_show,
            task_overlay_create,
            task_overlay_hide,
            task_overlay_toggle,
            task_overlay_move,
            record_experience,
            search_experience,
            model_list,
            model_use,
            model_copilot,
            model_remove,
            model_add,
            model_path,
            capabilities_groups,
            capabilities_stats,
            harness_capabilities,
            sidecar_status,
            sidecar_log_dir,
            sidecar_start,
            sidecar_stop,
            doctor_check,
            toolchain_probe,
            runtime_status,
            mcp_list,
            skills_list,
            skills_install,
            session_list,
            session_delete,
            create_workspace_folder,
            routing_save,
            modlens_analyze,
            exec_command,
            sandbox_info,
            computer_use_action,
            kb_search,
            kb_add,
            fleet_list,
            fleet_route,
            evolve_history,
            plugins_list,
            poker_create_room,
            poker_join_room,
            poker_start_room,
            poker_action,
            poker_state,
            poker_auto,
            kb_graph_view,
            kb_graph_related,
            usage_summary,
            usage_daily,
            cron_list,
            cron_create,
            cron_remove,
            cron_run,
            notify_turn_ended,
            notify_blocked,
            model_tier_get,
            model_tier_set,
            fs_list_dir,
            fs_read_file,
            fs_write_file,
            fs_mkdir,
            fs_delete,
            launch_downloader,
            open_url,
            // 自动更新（Tauri updater）
            check_for_updates,
            download_and_install_update,
            restart_app,
            // 更新可靠性：自检 / 分段下载 / 安装 / 恢复 / 回滚 / 诊断导出
            update_preflight,
            download_update,
            install_downloaded_update,
            update_recovery_state,
            rollback_update,
            dismiss_update_recovery,
            reveal_path,
            upgrade_backup_info,
            export_diagnostics_bundle,
            diagnostics_export_status,
            app_version_info,
            // splash 页「进入控制台」：地址与端口由壳下发（单一事实源 control_url）。
            app_control_url,
            licensing::license_status,
            licensing::license_activate,
            licensing::license_device_start,
            licensing::license_device_poll,
            licensing::license_refresh,
            licensing::license_logout,
            licensing::license_store,
            licensing::license_order,
            licensing::license_purchases,
            licensing::license_assets_list,
            licensing::license_asset_download
        ])
        .run(context);
    // 启动路径不 panic（见 `startup_path_contains_no_expect_panics`）：运行时起不来
    // 时给可见的 stderr + 非零退出码，而不是一个只会显示「程序已停止工作」的 abort。
    if let Err(error) = app_result {
        eprintln!("[gui] Tauri 运行时启动失败: {error}");
        std::process::exit(1);
    }
}

/// 加载模型选择器；`models.json` 损坏时备份现场并用种子重建，**绝不 panic**。
///
/// 返回 `(选择器, 问题描述)`；问题描述为空表示正常加载。
///
/// 三态语义（与 `ModelRegistry::load` 的既有行为对齐）：
/// - 文件不存在 → 种子默认值（正常，无问题）；
/// - 文件存在且可解析 → 原样加载；
/// - 文件存在但不可解析 → 复制一份到 `recovery` 留证，源文件**暂不覆盖**
///   （由调用方随后的 `save()` 写回种子），并如实记一条问题。
fn load_model_selector_with_recovery(
    source: &std::path::Path,
    recovery: &std::path::Path,
) -> (ModelSelector, Vec<String>) {
    match ModelSelector::with_path(source.to_path_buf()) {
        Ok(selector) => (selector, Vec::new()),
        Err(error) => {
            let mut issues = Vec::new();
            if source.exists() {
                // 备份失败也必须继续重建：用户至少要能启动起来把档案导出去。
                match std::fs::copy(source, recovery) {
                    Ok(_) => issues.push(format!(
                        "models.json 已损坏（{error}），原文件已备份到 {}",
                        recovery.display()
                    )),
                    Err(copy_error) => issues.push(format!(
                        "models.json 已损坏（{error}），备份到 {} 失败：{copy_error}",
                        recovery.display()
                    )),
                }
            } else {
                issues.push(format!("models.json 无法加载：{error}"));
            }
            issues.push(format!("已用种子默认值重建：{}", source.display()));
            (ModelSelector::recovered_at(source.to_path_buf()), issues)
        }
    }
}

/// 把启动期问题折叠成一句可展示文案（无问题返回空串）。
fn startup_issue_message(issues: &[String]) -> String {
    if issues.is_empty() {
        return String::new();
    }
    format!("模型选择器初始化失败：{}", issues.join("；"))
}

#[cfg(test)]
mod startup_preflight_tests {
    use super::{load_model_selector_with_recovery, startup_issue_message};

    fn temporary_json_path(label: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "marguerite-startup-test-{}-{label}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn corrupt_model_file_enters_recovery_without_panicking_or_overwriting_source() {
        // 与 recovery 用例串行：失败预检会把进程级 raw mode 置为 READ_ONLY，
        // 本用例的 `selector.save()` 需要 READY 才能发到写句柄。
        let _lock = crate::recovery::tests::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let source = temporary_json_path("corrupt-source");
        let recovery = temporary_json_path("recovery");
        std::fs::write(&source, b"{broken-json").unwrap();

        let (selector, issues) = load_model_selector_with_recovery(&source, &recovery);

        let message = startup_issue_message(&issues);
        assert!(message.contains("模型选择器初始化失败"), "{message}");
        assert!(message.contains("models.json") || message.contains("corrupt-source"));
        assert_eq!(std::fs::read(&source).unwrap(), b"{broken-json");
        selector.save().unwrap();
        assert!(recovery.exists());
        let _ = std::fs::remove_file(source);
        let _ = std::fs::remove_file(recovery);
    }

    #[test]
    fn startup_path_contains_no_expect_panics() {
        let source = include_str!("lib.rs");
        // 只看**代码行**：注释里提到 `.expect(`（例如记录历史缺陷的那句说明）
        // 不该判红。此前正是这句注释让本用例恒红，等于这条启动锁一直没在工作。
        let code_only = |src: &str| {
            src.lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let app_state = source
            .split("impl AppState")
            .nth(1)
            .and_then(|tail| tail.split("// ───────────── 能力注册表").next())
            .unwrap();
        assert!(!code_only(app_state).contains(".expect("));
        let run = source
            .split("pub fn run()")
            .nth(1)
            .and_then(|tail| tail.split("#[cfg(test)]").next())
            .unwrap();
        assert!(!code_only(run).contains(".expect("));
    }

    #[test]
    fn app_state_and_gateway_are_after_preflight() {
        let source = include_str!("lib.rs");
        let worker = source
            .split("fn spawn_upgrade_preflight")
            .nth(1)
            .and_then(|tail| tail.split("fn start_normal_backend").next())
            .expect("预检工作线程必须存在");
        let preflight = worker.find("startup_preflight_with_progress").unwrap();
        let app_state = worker.find("AppState::new()").unwrap();
        let gateway = worker.find("start_normal_backend(&normal_app)").unwrap();
        assert!(preflight < app_state && app_state < gateway);
        let run = source.split("pub fn run()").nth(1).unwrap();
        assert!(!run.contains(".manage(Arc::new(AppState::new()))"));
    }

    #[test]
    fn splash_cannot_bypass_preflight() {
        // 回归锁：启动页的预检门禁在 **splash.js**（splash.html 只剩外置脚本标签，
        // 内联脚本被 CSP script-src 'self' 禁止）。此前本用例读 splash.html，
        // 断言必然失配 —— 于是「跳过预检」这条真实风险长期无人看守（量具坏）。
        let page = include_str!("../../../webui/public/splash.html");
        assert!(
            page.contains("/splash.js"),
            "splash.html 必须引用外置脚本 /splash.js"
        );
        assert!(
            !page.contains("localhost:18790"),
            "splash.html 不得写死回环端口（地址由壳下发）"
        );
        let script = include_str!("../../../webui/public/splash.js");
        assert!(script.contains("upgrade://preflight-progress"));
        assert!(script.contains("preflightPassed"));
        assert!(script.contains("event.preventDefault()"));
        assert!(
            !script.contains("localhost:18790"),
            "splash.js 不得写死回环端口；控制台地址必须经 app_control_url 下发"
        );
        assert!(
            script.contains("app_control_url"),
            "splash.js 必须经 app_control_url 向壳取控制台地址"
        );
    }
}

// ───────────── V2.2-Tauri 联调：关窗拦截决策纯逻辑单测 ─────────────
//
// 真实 `cargo tauri dev` 需要桌面会话 + WebView2，无法在无头 CI 自动断言。
// 此处把「关窗是否收进托盘」的决策抽成可测函数，在 lib 层单测覆盖；
// 命令本体（WebviewWindowBuilder 配置）由 `cargo check -p marguerite-gui` 编译门禁
// + 人工 `cargo tauri dev` 冒烟清单（见 docs/development.md）保证。
#[cfg(test)]
mod close_to_tray_tests {
    use super::*;

    #[test]
    fn only_main_window_hides_to_tray() {
        // 主窗口：关窗 = 收进托盘（任务还在进程里跑，退出等于杀任务）
        assert!(should_hide_instead_of_close("main"));
    }

    #[test]
    fn overlay_windows_still_close_for_real() {
        // 浮窗必须能真关掉：拦下来会变成"关不掉的浮窗"，比多一个退出入口更恼人
        for label in [
            "mallow-pet",
            "task-overlay",
            "conversation-float",
            "",
            "splash",
        ] {
            assert!(!should_hide_instead_of_close(label), "{label} 不应被拦截");
        }
    }
}

#[cfg(test)]
mod shell_window_tests {
    use super::*;

    #[test]
    fn splash_console_entry_uses_single_port_source_and_readiness_gate() {
        // 端口仍只有 control_url 一个来源；但数据预检完成不等于网关健康，
        // 未就绪时 app_control_url 必须把人工入口送到可重试状态页。
        let ready_before = GATEWAY_READY.load(std::sync::atomic::Ordering::SeqCst);
        GATEWAY_READY.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(app_control_url(), gateway_boot::STATUS_URL);
        assert_eq!(
            control_url(),
            format!("http://localhost:{DEFAULT_PORT}/control/")
        );
        GATEWAY_READY.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(app_control_url(), control_url());
        GATEWAY_READY.store(ready_before, std::sync::atomic::Ordering::SeqCst);
    }

    #[test]
    fn creation_commands_stay_async_to_avoid_windows_webview_deadlock() {
        // 回归锁：Tauri 在 Windows 上要求异步命令创建 webview（同步命令会死锁，
        // 实机表现为「窗口出现但 WebView2 没挂上、整窗纯白」）。
        // 如果未来有人把 async 去掉，测试会立即失败，而不是等到发版才在真机上复现。
        let source = include_str!("lib.rs");
        // 按行首匹配，避免测试自身的字符串字面量把断言“自证”成通过。
        // 2026-11-10：名单从 5 条减为 4 条 —— `conversation_float_show` 命令包装器已删除
        // （零调用方、ACL 刻意不给、`build.rs` 不生成其权限文件）；建窗实现
        // `conversation_float_create` 仍由 `TaskBallHost` 在网关线程同步调用，不受这条锁影响。
        // 2026-11-30：新增 async `task_overlay_create` 包装，名单 4 条 → 5 条 —— 它同样建
        // WebView2，同步化会死锁；同步实现 `task_overlay_create_sync` 刻意不在名单里。
        // 2026-11-30：桌宠悬浮窗命令组移除，名单 5 条 → 3 条。Mallow 桌宠的
        // `mallow_pet_show` / `mallow_pet_toggle` 同样建 WebView2 且必须 async，但它们定义
        // 在单独的 `mallow_pet.rs` 里，本测试只读 `lib.rs` 本身，盖不到它们；
        // 建议在 Windows 上以 `cargo test mallow_pet` + 代码审查拿住这两条。
        for name in [
            "task_overlay_show",
            "task_overlay_create",
            "task_overlay_toggle",
        ] {
            let needle = format!("async fn {name}(");
            assert!(
                source
                    .lines()
                    .any(|line| line.trim_start().starts_with(&needle)),
                "{name} 必须是 async 命令：Windows 同步命令创建 WebView2 会死锁"
            );
        }
    }

    #[test]
    fn toolchain_probe_is_async_and_registered() {
        // 回归锁（2026-11-30）：`toolchain_probe` 必须是 async 命令并注册进
        // `generate_handler!`；同步命令里阻塞等子进程会卡住 IPC 线程。
        // 按行首匹配，避免测试自身的字符串字面量把断言“自证”成通过。
        let source = include_str!("lib.rs");
        assert!(
            source
                .lines()
                .any(|line| line.trim_start().starts_with("async fn toolchain_probe(")),
            "toolchain_probe 必须是 async 命令"
        );
        assert!(
            !source
                .lines()
                .any(|line| line.trim_start().starts_with("fn toolchain_probe(")),
            "toolchain_probe 不得有同步版本"
        );
        assert!(
            source.lines().any(|line| line.trim() == "toolchain_probe,"),
            "toolchain_probe 必须注册进 generate_handler!"
        );
    }

    #[test]
    fn toolchain_probe_iso_timestamp_is_utc_rfc3339() {
        assert_eq!(format_iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_iso_utc(1_796_000_000), "2026-11-30T00:53:20Z");
        assert_eq!(format_iso_utc(1_760_000_000), "2025-10-09T08:53:20Z");
    }

    #[test]
    fn toolchain_probe_version_parsing() {
        assert_eq!(parse_plain_version("v22.12.0"), Some("22.12.0".to_string()));
        assert_eq!(parse_plain_version("10.9.0"), Some("10.9.0".to_string()));
        assert_eq!(parse_plain_version(""), None);
        assert_eq!(parse_plain_version("Gradle 8.5"), None);
        let gradle_out = "------------------------------------------------------------\nGradle 8.5\n------------------------------------------------------------\n";
        assert_eq!(parse_gradle_version(gradle_out), Some("8.5".to_string()));
        assert_eq!(parse_gradle_version("v22.12.0"), None);
    }

    #[test]
    fn toolchain_probe_wechat_candidate_hit_is_never_detected() {
        // 候选路径未经 Windows 实测确认：命中只报 partial，绝不报 detected。
        assert_eq!(
            wechat_state_for_candidate_hit(true),
            ToolchainTargetState::Partial
        );
        assert_eq!(
            wechat_state_for_candidate_hit(false),
            ToolchainTargetState::Missing
        );
    }
}

/// P0-4：任务悬浮球纯逻辑单测。
#[cfg(test)]
mod task_overlay_tests {
    use super::*;

    #[test]
    fn default_position_sits_at_bottom_right() {
        let (x, y) = task_overlay_default_position(
            Some((0.0, 0.0, 1920.0, 1040.0)),
            TASK_OVERLAY_W,
            TASK_OVERLAY_H,
        );
        assert_eq!(x, 1920.0 - TASK_OVERLAY_W - 24.0);
        assert_eq!(y, 1040.0 - TASK_OVERLAY_H - 24.0);
    }

    #[test]
    fn default_position_falls_back_without_monitor() {
        let (x, y) = task_overlay_default_position(None, TASK_OVERLAY_W, TASK_OVERLAY_H);
        assert_eq!((x, y), (640.0, 120.0));
    }

    #[test]
    fn overlay_window_constants_are_consistent() {
        let url = task_overlay_url();
        assert!(
            url.starts_with(&format!(
                "http://localhost:{DEFAULT_PORT}/control/task-overlay"
            )),
            "got: {url}"
        );
        assert_eq!(TASK_OVERLAY_LABEL, "task-overlay");
        assert_eq!((TASK_OVERLAY_W, TASK_OVERLAY_H), (120.0, 120.0));
    }
}

/// WP-C：居中对话浮窗（conversation-float）的纯逻辑单测。
///
/// 窗口本体（WebviewWindowBuilder）无法在无头 CI 里断言，因此把**决策**抽成纯函数：
/// 居中几何、URL 拼装。命令本体由 `cargo check` 编译门禁 + `cargo tauri dev` 冒烟
/// 清单保证（与 `shell_window_tests` / `task_overlay_tests` 的分工一致）。
#[cfg(test)]
mod conversation_float_tests {
    use super::*;

    #[test]
    fn float_is_centered_and_capped() {
        let (x, y, w, h) = conversation_float_geometry(Some((0.0, 0.0, 1920.0, 1040.0)));
        assert_eq!((w, h), (CONVERSATION_FLOAT_MAX_W, CONVERSATION_FLOAT_MAX_H));
        // 居中：左右、上下留白相等
        assert_eq!(x, (1920.0 - w) / 2.0);
        assert_eq!(y, (1040.0 - h) / 2.0);
    }

    #[test]
    fn float_shrinks_with_the_workarea_but_keeps_its_bounds() {
        // 700×500 工作区：两侧各让 48px，尺寸仍落在上下限之间（不被上限截断）
        let (x, y, w, h) = conversation_float_geometry(Some((0.0, 0.0, 700.0, 500.0)));
        assert_eq!(
            (w, h),
            (
                700.0 - CONVERSATION_FLOAT_INSET,
                500.0 - CONVERSATION_FLOAT_INSET
            )
        );
        assert_eq!((x, y), ((700.0 - w) / 2.0, (500.0 - h) / 2.0));

        // 极小工作区（如 400×300）：夹到下限，但绝不超出屏幕
        let (x, _y, w, h) = conversation_float_geometry(Some((0.0, 0.0, 400.0, 300.0)));
        assert!((CONVERSATION_FLOAT_MIN_W..=400.0).contains(&w));
        assert!((CONVERSATION_FLOAT_MIN_H..=300.0).contains(&h));
        assert!(x >= 0.0 && x + w <= 400.0);
    }

    #[test]
    fn float_offsets_from_a_non_zero_workarea_origin() {
        // 副屏 / 左侧竖屏：工作区原点不在 (0,0) 时仍居中于该工作区
        let (x, y, w, h) = conversation_float_geometry(Some((80.0, 40.0, 1000.0, 800.0)));
        assert_eq!(x, 80.0 + (1000.0 - w) / 2.0);
        assert_eq!(y, 40.0 + (800.0 - h) / 2.0);
    }

    #[test]
    fn float_falls_back_without_monitor() {
        let (x, y, w, h) = conversation_float_geometry(None);
        assert_eq!((w, h), (CONVERSATION_FLOAT_MAX_W, CONVERSATION_FLOAT_MAX_H));
        assert_eq!((x, y), (280.0, 120.0));
    }

    #[test]
    fn float_url_omits_the_session_query_when_absent() {
        let url = conversation_float_url("   ");
        assert_eq!(
            url,
            format!("http://localhost:{DEFAULT_PORT}/control/conversation-float"),
            "没有会话时不该留下空的 ?session="
        );
    }

    #[test]
    fn float_url_keeps_session_keys_readable() {
        let url = conversation_float_url("agent:main:webchat:ui-abc123");
        assert_eq!(
            url,
            format!(
                "http://localhost:{DEFAULT_PORT}/control/conversation-float?session=agent:main:webchat:ui-abc123"
            ),
            "冒号在查询串里合法，保留它便于人工排查"
        );
    }

    #[test]
    fn float_url_escapes_structural_characters() {
        // `&` / `#` / 空格必须转义，否则会话键会把 URL 撕成两半
        let url = conversation_float_url("a b&c#d");
        assert!(url.ends_with("?session=a%20b%26c%23d"), "got: {url}");
    }

    #[test]
    fn float_label_and_size_band_are_sane() {
        assert_eq!(CONVERSATION_FLOAT_LABEL, "conversation-float");
        // 上下限倒置会让 `f64::clamp` 直接 panic（运行时才炸），故在编译期钉住。
        const { assert!(CONVERSATION_FLOAT_MIN_W < CONVERSATION_FLOAT_MAX_W) };
        const { assert!(CONVERSATION_FLOAT_MIN_H < CONVERSATION_FLOAT_MAX_H) };
        // 与任务悬浮球同源：两者都走 `/control/<label>`，端口同一事实源
        assert_eq!(TASK_OVERLAY_LABEL, "task-overlay");
    }
}

/// P0-D 缺陷 1：内嵌网关「界面就绪」判定的单测。
///
/// 原缺陷是「TCP connect 成功即判就绪」——产物缺失时 `/control/` 实为 404 白屏，
/// 日志却打印就绪。这些测试把判定钉在真实 HTTP 状态 + 内容标记上。
#[cfg(test)]
mod gateway_readiness_tests {
    use super::*;
    const REAL_INDEX: &str =
        "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\n\r\n<!doctype html><html><body><div id=\"app\"></div></body></html>";

    #[test]
    fn ready_only_for_200_without_fallback_marker() {
        assert_eq!(
            classify_control_response(REAL_INDEX),
            ControlProbe::Ready,
            "200 + 真实入口应判就绪"
        );
    }

    #[test]
    fn missing_webui_fallback_page_is_never_ready() {
        // core 兜底诊断页：503 + 标记（标记常量与 core 同源，防两处字面量漂移）
        let page = format!(
            "HTTP/1.1 503 Service Unavailable\r\ncontent-type: text/html\r\nx-marguerite-webui: missing\r\n\r\n<!doctype html><html><body {}>未找到 webui/dist</body></html>",
            marguerite_core::gateway::server::WEBUI_MISSING_MARKER
        );
        assert_eq!(
            classify_control_response(&page),
            ControlProbe::FallbackPage { status: 503 },
            "兜底诊断页不得判就绪（这正是原缺陷的假阳性）"
        );
    }

    #[test]
    fn status_200_with_marker_still_treated_as_fallback() {
        // 防御：万一诊断页状态码被改成 200，标记仍能拦住假就绪
        let page = format!(
            "HTTP/1.1 200 OK\r\n\r\n<html><body {}></body></html>",
            marguerite_core::gateway::server::WEBUI_MISSING_MARKER
        );
        assert_eq!(
            classify_control_response(&page),
            ControlProbe::FallbackPage { status: 200 }
        );
    }

    #[test]
    fn blank_404_and_other_statuses_are_not_ready() {
        // 实测的原缺陷响应：404 且 content-length: 0（空白窗）
        let blank = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n";
        assert_eq!(
            classify_control_response(blank),
            ControlProbe::HttpStatus { status: 404 }
        );
        assert_eq!(
            classify_control_response("HTTP/1.1 500 Internal Server Error\r\n\r\nx"),
            ControlProbe::HttpStatus { status: 500 }
        );
        assert!(matches!(
            classify_control_response("not-http-at-all"),
            ControlProbe::Unreachable { .. }
        ));
    }

    #[test]
    fn diagnostics_list_probed_paths_and_fix_actions() {
        let candidates = vec![
            r"C:\app\resources\webui\dist".to_string(),
            r"C:\app\webui\dist".to_string(),
        ];
        let snapshot = gateway_boot::Snapshot {
            port: DEFAULT_PORT,
            port_open: true,
            health: gateway_boot::HealthEvidence::Healthy {
                version: "test".into(),
            },
            control: gateway_boot::ControlEvidence::FallbackPage { status: 503 },
            webui_missing: true,
            webui_candidates: candidates.clone(),
        };
        let failure = gateway_boot::classify_failure(&snapshot).expect("missing UI must fail");
        assert!(
            failure.summary.contains("HTTP 503"),
            "摘要: {}",
            failure.summary
        );
        for candidate in &candidates {
            assert!(
                failure.hint.contains(candidate),
                "诊断须列出已探测路径: {}",
                failure.hint
            );
        }
        assert!(failure.hint.contains("npm run build"), "诊断须给构建指引");
        assert!(
            failure.hint.contains("MARGUERITE_WEBUI_DIST"),
            "诊断须给环境变量"
        );
        assert!(failure.hint.contains("exe 同级目录"), "诊断须给放置指引");

        // 健康失败但并非产物缺失：不得误导用户重装 webui。
        let unreachable = gateway_boot::Snapshot {
            port: DEFAULT_PORT,
            port_open: false,
            health: gateway_boot::HealthEvidence::Unreachable {
                detail: "连接失败: 拒绝".into(),
            },
            control: gateway_boot::ControlEvidence::Unreachable {
                reason: "连接失败: 拒绝".into(),
            },
            webui_missing: false,
            webui_candidates: candidates,
        };
        let failure = gateway_boot::classify_failure(&unreachable).expect("must fail");
        assert!(
            failure.summary.contains("无法连接"),
            "摘要: {}",
            failure.summary
        );
        assert!(
            failure.summary.contains("18790"),
            "端口指引: {}",
            failure.summary
        );
        assert!(!failure.hint.contains("npm run build"), "不该误报产物缺失");
    }

    // ── R14：端口占用者判定 ──────────────────────────────────────────
    // 缺陷背景：端口被占时一律弹「Marguerite 已在运行」并 exit(1)。实测本机
    // 一个残留 marguerite-core.exe 占着 18790 就让桌面端完全无法启动。

    #[test]
    fn port_owner_recognises_own_gateway_with_version() {
        let raw = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n\
                   {\"status\":\"ok\",\"engine\":\"rust\",\"version\":\"0.2.13\",\"uptime_ms\":42}";
        assert_eq!(
            classify_port_owner(raw),
            PortOwner::OurGateway {
                version: "0.2.13".to_string()
            }
        );
    }

    #[test]
    fn port_owner_treats_third_party_ok_as_foreign() {
        // 第三方服务也可能回 {"status":"ok"}：缺 engine=rust 必须判为外部占用，
        // 否则会「附着」到一个根本不是本产品的端口上，界面全错。
        let raw = "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\"}";
        assert_eq!(classify_port_owner(raw), PortOwner::Foreign);
        // engine 存在但不是 rust（如 Python 侧车）同样不是可附着的网关
        let py = "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\",\"engine\":\"python\"}";
        assert_eq!(classify_port_owner(py), PortOwner::Foreign);
    }

    #[test]
    fn port_owner_rejects_non_200_and_non_json() {
        // 状态码非 200：即便 body 像健康检查也不认（可能是网关的错误页）
        let raw = "HTTP/1.1 503 Service Unavailable\r\n\r\n\
                   {\"status\":\"ok\",\"engine\":\"rust\",\"version\":\"0.2.13\"}";
        assert_eq!(classify_port_owner(raw), PortOwner::Foreign);
        // 纯文本（如 `upstream connect failed …`）不是 JSON
        let text = "HTTP/1.1 502 Bad Gateway\r\n\r\nupstream connect failed";
        assert_eq!(classify_port_owner(text), PortOwner::Foreign);
        // 没有 header/body 分隔符
        assert_eq!(classify_port_owner("HTTP/1.1 200 OK"), PortOwner::Foreign);
    }

    #[test]
    fn port_owner_accepts_health_without_version_field() {
        // 旧版网关（本次改动前）不带 version：仍应可附着，版本记为 unknown，
        // 由调用方决定是否提示「版本未知」——不能因为缺字段就判定成外部程序。
        let raw = "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\",\"engine\":\"rust\"}";
        assert_eq!(
            classify_port_owner(raw),
            PortOwner::OurGateway {
                version: "unknown".to_string()
            }
        );
    }

    #[test]
    fn health_evidence_separates_foreign_unhealthy_and_ready() {
        use gateway_boot::HealthEvidence;
        let foreign = classify_health_evidence(Some(
            "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\",\"engine\":\"python\"}".into(),
        ));
        assert!(matches!(foreign, HealthEvidence::Foreign { .. }));
        let degraded = classify_health_evidence(Some(
            "HTTP/1.1 503 Service Unavailable\r\n\r\n{\"status\":\"starting\",\"engine\":\"rust\"}"
                .into(),
        ));
        assert!(matches!(degraded, HealthEvidence::Unhealthy { .. }));
        let garbage = classify_health_evidence(Some(
            "HTTP/1.1 200 OK\r\n\r\n<html>not health json</html>".into(),
        ));
        assert!(matches!(garbage, HealthEvidence::Unhealthy { .. }));
        let healthy = classify_health_evidence(Some(
            "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\",\"engine\":\"rust\",\"version\":\"test\"}"
                .into(),
        ));
        assert_eq!(
            healthy,
            HealthEvidence::Healthy {
                version: "test".into()
            }
        );
    }

    fn spawn_loopback_fixture(
        health_status: &'static str,
        health_body: &'static str,
        control_status: &'static str,
        control_body: &'static str,
    ) -> (u16, std::thread::JoinHandle<()>) {
        let listener =
            std::net::TcpListener::bind(std::net::SocketAddr::from(([127u8, 0, 0, 1], 0))).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            // collect_gateway_snapshot 先做一次 TCP 预连接，再发 health/control 两个 GET。
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut request = [0u8; 2048];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let request = String::from_utf8_lossy(&request);
                let (status, body) = if request.starts_with("GET /api/health ") {
                    (health_status, health_body)
                } else {
                    (control_status, control_body)
                };
                use std::io::Write;
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, handle)
    }

    #[test]
    fn real_loopback_probes_distinguish_conflict_and_recovery() {
        let (foreign_port, foreign_server) = spawn_loopback_fixture(
            "200 OK",
            "{\"status\":\"ok\",\"engine\":\"other\"}",
            "404 Not Found",
            "missing",
        );
        let snapshot = collect_gateway_snapshot(foreign_port, false, &[]);
        let failure = gateway_boot::classify_failure(&snapshot).expect("foreign must fail");
        assert_eq!(failure.kind, gateway_boot::FailureKind::PortConflict);
        foreign_server.join().unwrap();

        let (healthy_port, healthy_server) = spawn_loopback_fixture(
            "200 OK",
            "{\"status\":\"ok\",\"engine\":\"rust\",\"version\":\"test\"}",
            "200 OK",
            "<!doctype html><div id=app></div>",
        );
        let snapshot = collect_gateway_snapshot(healthy_port, false, &[]);
        assert_eq!(
            snapshot.health,
            gateway_boot::HealthEvidence::Healthy {
                version: "test".into()
            }
        );
        assert_eq!(snapshot.control, gateway_boot::ControlEvidence::Ready);
        assert!(gateway_boot::classify_failure(&snapshot).is_none());
        healthy_server.join().unwrap();
    }
}

#[cfg(test)]
mod update_reliability_tests {
    use super::*;

    #[test]
    fn compares_versions_without_assuming_patch_parts() {
        assert_eq!(parse_version("0.2.20"), Some((0, 2, 20)));
        assert_eq!(parse_version("v0.2.21-beta.1"), Some((0, 2, 21)));
        assert_eq!(parse_version("0.2"), Some((0, 2, 0)));
        assert_eq!(parse_version("not-a-version"), None);
        assert!(version_is_newer("0.2.21", "0.2.20"));
        assert!(!version_is_newer("0.2.20", "0.2.20"));
        assert!(!version_is_newer("0.2.19", "0.2.20"));
    }

    #[test]
    fn rejects_an_installer_built_for_another_arch() {
        let current = std::env::consts::ARCH;
        assert!(version_target_matches_arch(&format!("windows-{current}")));
        let other = if current == "x86_64" {
            "aarch64"
        } else {
            "x86_64"
        };
        assert!(!version_target_matches_arch(&format!("windows-{other}")));
        // 缺 target 字段（老清单）不阻断，交给签名校验兜底。
        assert!(version_target_matches_arch(""));
    }

    #[test]
    fn preflight_blocks_insufficient_disk_and_names_the_shortfall() {
        let checks = build_preflight_checks(
            "0.2.20",
            Some("0.2.21"),
            &format!("windows-{}", std::env::consts::ARCH),
            std::path::Path::new("C:/Marguerite"),
            std::path::Path::new("C:/Users/me/AppData/Local/Marguerite"),
            Some(64 * 1024 * 1024),
            Some("0.2.20"),
            0,
            Ok(()),
            Ok(()),
        );
        let disk = checks.iter().find(|c| c.id == "disk").expect("disk check");
        assert!(!disk.ok, "64MB 必须判定为不足: {disk:?}");
        assert!(
            disk.detail.contains("64.0 MB"),
            "须给出实际可用量: {}",
            disk.detail
        );
        assert!(
            disk.detail.contains("1.0 GB"),
            "须给出所需量: {}",
            disk.detail
        );
        assert!(checks.iter().all(|c| c.id != "write" || c.ok));
    }

    #[test]
    fn preflight_blocks_unwritable_install_dir_with_the_path() {
        let checks = build_preflight_checks(
            "0.2.20",
            Some("0.2.21"),
            &format!("windows-{}", std::env::consts::ARCH),
            std::path::Path::new("C:/Program Files/Marguerite"),
            std::path::Path::new("C:/Users/me/AppData/Local/Marguerite"),
            Some(4 * 1024 * 1024 * 1024),
            Some("0.2.20"),
            0,
            Err("写入失败: Access is denied. (os error 5)".to_string()),
            Ok(()),
        );
        let write = checks
            .iter()
            .find(|c| c.id == "write")
            .expect("write check");
        assert!(!write.ok, "{write:?}");
        assert!(
            write.detail.contains("C:/Program Files/Marguerite"),
            "须告诉用户哪个目录不可写: {}",
            write.detail
        );
    }

    #[test]
    fn preflight_blocks_when_tasks_are_running_or_gateway_is_absent() {
        let checks = build_preflight_checks(
            "0.2.20",
            Some("0.2.21"),
            &format!("windows-{}", std::env::consts::ARCH),
            std::path::Path::new("C:/Marguerite"),
            std::path::Path::new("C:/Users/me/AppData/Local/Marguerite"),
            Some(4 * 1024 * 1024 * 1024),
            None,
            2,
            Ok(()),
            Ok(()),
        );
        let tasks = checks
            .iter()
            .find(|c| c.id == "tasks")
            .expect("tasks check");
        assert!(!tasks.ok);
        assert!(tasks.detail.contains('2'), "须给出任务数: {}", tasks.detail);
        let gateway = checks
            .iter()
            .find(|c| c.id == "gateway")
            .expect("gateway check");
        assert!(!gateway.ok, "网关无响应必须阻断，不能盲装: {gateway:?}");
    }

    #[test]
    fn updater_errors_map_to_actionable_codes() {
        assert_eq!(
            classify_updater_error("Access is denied. (os error 5)"),
            "install_permission"
        );
        assert_eq!(
            classify_updater_error("Download request failed with status: 404"),
            "source_unreachable"
        );
        assert_eq!(
            classify_updater_error("signature verification failed"),
            "integrity_failed"
        );
        assert_eq!(classify_updater_error("timed out"), "download_timeout");
        assert_eq!(classify_updater_error("unexpected"), "download_failed");
    }

    #[test]
    fn invalid_manifest_version_is_not_reported_as_network_failure() {
        // tauri-plugin-updater 用 serde 解析 semver，错误原文形如：
        // invalid value: string "nightly", expected a valid semver version
        assert_eq!(
            classify_updater_error(
                "invalid value: string \"nightly\", expected a valid semver version"
            ),
            "invalid_manifest"
        );
        assert_eq!(
            classify_updater_error("failed to parse version 1.2"),
            "invalid_manifest"
        );
        // 版本不一致是本产品自己的结论，不能被误分类成清单损坏。
        assert_eq!(
            classify_updater_error("version mismatch"),
            "download_failed"
        );
    }

    #[test]
    fn installer_write_is_atomic_and_never_leaves_a_half_final_file() {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-update-atomic-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let target = dir.join("pkg.exe");

        write_installer_atomic(&target, b"complete-bytes").expect("原子写入");
        assert_eq!(std::fs::read(&target).unwrap(), b"complete-bytes");
        assert!(
            !dir.join("pkg.part").exists(),
            "成功落盘后不得留下 .part 半包"
        );

        // 再次写入应覆盖旧文件，且不产生半包。
        write_installer_atomic(&target, b"new-bytes").expect("覆盖写入");
        assert_eq!(std::fs::read(&target).unwrap(), b"new-bytes");
        assert!(!dir.join("pkg.part").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn human_bytes_keeps_units_readable() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1024), "1.0 KB");
        assert_eq!(human_bytes(64 * 1024 * 1024), "64.0 MB");
        assert_eq!(human_bytes(UPDATE_MIN_FREE_BYTES), "1.0 GB");
    }

    #[test]
    fn preflight_value_lists_blocking_ids_only_when_failed() {
        let checks = vec![
            UpdatePreflightCheck::new("disk", false, "磁盘不足"),
            UpdatePreflightCheck::new("write", true, "可写"),
        ];
        let value = preflight_value("0.2.20", true, Some("0.2.21"), &checks);
        assert_eq!(value["ok"], serde_json::json!(false));
        assert_eq!(value["blocking"], serde_json::json!(["disk"]));
        assert_eq!(value["latestVersion"], serde_json::json!("0.2.21"));
    }
}

#[cfg(test)]
mod gui_panic_contract_tests {
    use super::*;

    #[test]
    fn panic_record_is_bounded_appended_and_redacted() {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-gui-panic-test-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let path = dir.join("gui-panic.log");
        append_gui_panic_record(&path, "first api_key=sk-test-secret").unwrap();
        append_gui_panic_record(&path, &"界".repeat(MAX_GUI_PANIC_RECORD_BYTES)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("first api_key=[redacted]\n"), "{text}");
        assert!(!text.contains("sk-test-secret"));
        assert!(
            text.len() > MAX_GUI_PANIC_RECORD_BYTES,
            "第二条记录必须真实追加"
        );
        assert!(text.contains("界界界"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn panic_evidence_is_bounded_local_and_collectable() {
        let src = include_str!("lib.rs");
        let production = src.split("#[cfg(test)]").next().unwrap_or(src);
        for needle in [
            "fn install_gui_panic_hook",
            "std::panic::set_hook",
            "gui-panic.log",
            "MAX_GUI_PANIC_RECORD_BYTES",
        ] {
            assert!(
                production.contains(needle),
                "GUI panic 本地证据链缺少 `{needle}`"
            );
        }
    }
}

#[cfg(test)]
mod webui_dir_freshness_tests {
    use super::*;

    /// 造一份 webui/dist：含 index.html 与 manifest，可分别指定内容指纹与构建时刻。
    fn make_dist(
        root: &std::path::Path,
        fingerprint: Option<&str>,
        built_at: Option<u64>,
        with_index: bool,
    ) -> std::path::PathBuf {
        let dir = root.to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        if with_index {
            std::fs::write(
                dir.join("index.html"),
                "<!doctype html><div id=\"app\"></div>",
            )
            .unwrap();
        }
        if let Some(fp) = fingerprint {
            let manifest =
                serde_json::json!({"schemaVersion": 1, "sourceFingerprint": fp, "files": []});
            std::fs::write(
                dir.join(WEBUI_MANIFEST),
                serde_json::to_string(&manifest).unwrap(),
            )
            .unwrap();
        }
        if let Some(secs) = built_at {
            let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            let times = std::fs::FileTimes::new()
                .set_accessed(when)
                .set_modified(when);
            let stamp = |name: &str| {
                let f = std::fs::File::options()
                    .write(true)
                    .open(dir.join(name))
                    .unwrap();
                f.set_times(times).unwrap();
            };
            if dir.join(WEBUI_MANIFEST).is_file() {
                stamp(WEBUI_MANIFEST);
            }
            if with_index {
                stamp("index.html");
            }
        }
        dir
    }

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "mg-webui-freshness-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// 回归的原缺陷：探测顺序把「exe 旁的旧副本」排在「仓库真源」之前，
    /// 于是构建成功、界面仍旧。选优必须按构建时刻，而不是按顺序。
    #[test]
    fn fresh_build_wins_even_when_probe_order_prefers_the_stale_copy() {
        let root = temp_root("fresh");
        let stale = make_dist(
            &root.join("exe-side"),
            Some("aaaaaaaaaaaa"),
            Some(1_700_000_000),
            true,
        );
        let fresh = make_dist(
            &root.join("repo"),
            Some("bbbbbbbbbbbb"),
            Some(1_700_000_900),
            true,
        );
        // 顺序故意是「旧的在前」——这正是 webui_dir_candidates 现场的次序。
        let probes = probe_webui_candidates(vec![stale.clone(), fresh.clone()]);

        assert_eq!(
            pick_freshest_webui(&probes),
            Some(1),
            "旧副本不得因为排在前面而胜出"
        );
        assert_eq!(probes[1].fingerprint.as_deref(), Some("bbbbbbbbbbbb"));
        assert_ne!(
            probes[0].fingerprint, probes[1].fingerprint,
            "两份内容不同，本用例的前提是它们确实是两个构建"
        );
    }

    /// 同一份构建被拷贝到多个位置时，时间戳相同（xcopy 保留源时间）。
    /// 此时不得靠「谁先被 stat」决定，必须稳定退回探测顺序。
    #[test]
    fn identical_build_times_keep_probe_order() {
        let root = temp_root("same-ts");
        let a = make_dist(&root.join("a"), Some("f0f0f0f0"), Some(1_700_000_000), true);
        let b = make_dist(&root.join("b"), Some("f0f0f0f0"), Some(1_700_000_000), true);
        let probes = probe_webui_candidates(vec![a, b]);
        assert_eq!(
            probes[0].built_at, probes[1].built_at,
            "本用例前提：两份时间相同"
        );
        assert_eq!(
            pick_freshest_webui(&probes),
            Some(0),
            "时间相同应稳定退回探测顺序（不引入随机性）"
        );
    }

    #[test]
    fn candidate_without_index_html_is_never_selected() {
        let root = temp_root("no-index");
        let newer_but_empty = make_dist(
            &root.join("newer-empty"),
            Some("cccc"),
            Some(1_800_000_000),
            false,
        );
        let older_but_usable = make_dist(
            &root.join("older-usable"),
            Some("dddd"),
            Some(1_700_000_000),
            true,
        );
        let probes = probe_webui_candidates(vec![newer_but_empty, older_but_usable]);
        assert_eq!(
            pick_freshest_webui(&probes),
            Some(1),
            "没有 index.html 的目录再新也不能当界面托管源"
        );
    }

    /// 改前口径的对照：旧实现是 `candidates.into_iter().find(|p| p.join("index.html").is_file())`，
    /// 即「探测顺序里第一个有 index.html 的」。同一组 fixture 下它命中旧副本 —— 这条断言
    /// 把「改前/改后」钉在同一份数据上，避免以后有人把选优逻辑又改回顺序优先。
    #[test]
    fn legacy_probe_order_would_have_picked_the_stale_copy() {
        let root = temp_root("legacy-compare");
        let stale = make_dist(
            &root.join("exe-side"),
            Some("aaaaaaaaaaaa"),
            Some(1_700_000_000),
            true,
        );
        let fresh = make_dist(
            &root.join("repo"),
            Some("bbbbbbbbbbbb"),
            Some(1_700_000_900),
            true,
        );
        let probes = probe_webui_candidates(vec![stale, fresh]);

        let legacy = probes.iter().position(|p| p.has_index);
        assert_eq!(legacy, Some(0), "旧规则（顺序优先）确实会选中旧副本");
        assert_eq!(
            pick_freshest_webui(&probes),
            Some(1),
            "新规则必须选中后构建的那一份"
        );
    }

    #[test]
    fn manifest_less_copy_still_competes_on_index_mtime() {
        let root = temp_root("manifest-less");
        let with_manifest_old =
            make_dist(&root.join("old"), Some("eeee"), Some(1_700_000_000), true);
        let no_manifest_new = make_dist(&root.join("hand-copied"), None, Some(1_700_000_800), true);
        let probes = probe_webui_candidates(vec![with_manifest_old, no_manifest_new]);
        assert_eq!(
            pick_freshest_webui(&probes),
            Some(1),
            "手工拷贝（无 manifest）的产物也要按 index.html 时间参与比较，不能被静默判负"
        );
        assert!(probes[1].fingerprint.is_none());
    }
}
