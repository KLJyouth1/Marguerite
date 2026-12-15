//! 沙箱策略持久化（对齐 webui `SandboxPolicy` 契约，Rust-first 离线确定性可用）
//!
//! Python 侧车不可用时，`sandbox.policy.get / defaults / update` 由 Rust 网关
//! 直接提供默认策略并落盘到 `data_dir/sandbox-policy.json`，避免 NOT_IMPLEMENTED
//! 与侧车代理阻塞 WS 事件循环。
//!
//! # 与执行链的关系（2026-11 改造）
//!
//! 改造前这里只存 JSON、只被 `sandbox.policy.get` 读给 `SandboxSettingsPanel.vue` 显示，
//! **没有任何执行路径消费** `network.blockAllNetwork` / `files.customDenyWritePaths`
//! ——界面开关是装饰。改造后：
//!
//! - [`to_typed`] 把持久化 JSON 反序列化成**同一个**
//!   [`crate::sandbox::policy::SandboxPolicy`] + [`SandboxTightening`]（单一真相）；
//! - [`from_typed`] 反向写回，同时保留 webui 可见字段，使「界面」与「执行」不会各说各话；
//! - 命令执行侧由 `security::exec_policy::check` 在 `security::exec.rs::exec_with` /
//!   `exec_with_scoped` spawn **之前**读本存储（走 [`SandboxPolicyStore::try_read`]，
//!   fail-closed）并判定**需审批前缀**与**被禁运行时**两项收紧项；
//! - 出网侧由 [`egress_guard::check`] 判定 `network.blockAllNetwork`（fail-closed）；
//! - **禁写路径（`files.customDenyWritePaths`）不在命令层判定** —— 命令串扫描挡不住
//!   `$(...)` / 变量展开 / 编码变形 / 解释器内写文件，由 `security::os_sandbox`
//!   与文件类工具各自负责。
//!
//! 诚实标注：新增的 `execution` 段是给 Rust 执行层读的；webui 不认识它，
//! 若前端 `sandbox.policy.update` 把它整块替换掉，[`to_typed`] 会退回
//! 「档位 = workspace-write + 界面开关」这一等价的保守形态（见其文档与单测），
//! 不会静默放宽边界。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::persistence::config::Config;
use crate::sandbox::policy::{SandboxPolicy, SandboxTightening};

/// 策略版本冲突错误码（webui `currentPolicyFromConflict` 依赖）
pub const POLICY_VERSION_CONFLICT: &str = "POLICY_VERSION_CONFLICT";

/// 执行层专用段落键（webui 忽略未知键；`to_typed` 优先读它）。
pub const EXECUTION_SECTION: &str = "execution";
/// 既有策略不可读或不是合法 JSON；不得用默认允许策略顶替。
pub const POLICY_READ_FAILED: &str = "SANDBOX_POLICY_READ_FAILED";
/// 默认策略或更新后的策略未能真实落盘。
pub const POLICY_SAVE_FAILED: &str = "SANDBOX_POLICY_SAVE_FAILED";

#[derive(Debug)]
pub(crate) struct PolicyReadError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl PolicyReadError {
    fn read(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            code: POLICY_READ_FAILED,
            message: format!("读取沙箱策略失败 {}：{}", path.display(), error),
        }
    }

    fn save(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            code: POLICY_SAVE_FAILED,
            message: format!("保存默认沙箱策略失败 {}：{}", path.display(), error),
        }
    }
}

/// 默认策略（对齐 webui `SandboxPolicy` 契约）
fn default_policy() -> Value {
    json!({
        "schemaVersion": 2,
        "policyVersion": 1,
        "files": {
            "customDenyWritePaths": [],
            "recursiveDeleteBackupEnabled": true,
            "backupQuotaBytes": 3221225472u64,
        },
        "commands": {
            "requireApprovalPrefixes": [],
            "systemTools": "auto",
        },
        "network": {
            "blockAllNetwork": false,
            "allowDomains": [],
            "denyDomains": [],
        },
        "runtimes": {
            "enabled": true,
            "python": true,
            "node": true,
            "gitBash": true,
        },
    })
}

fn without_auto_allow_prefixes(mut policy: Value) -> Value {
    if let Some(commands) = policy.get_mut("commands").and_then(Value::as_object_mut) {
        commands.remove("autoAllowPrefixes");
    }
    policy
}

/// 被 `runtimes` 段管理的解释器/工具链名（与 webui `runtimes` 键一一对应）。
const MANAGED_RUNTIMES: &[(&str, &str)] = &[
    ("python", "python"),
    ("node", "node"),
    ("gitBash", "gitbash"),
];

/// 持久化 JSON → **同一个** `SandboxPolicy` + 收紧项（消灭两套真相）。
///
/// 读取优先级：
/// 1. `execution.policy`（由 [`from_typed`] 写出的 serde 形态）——最忠实；
/// 2. 缺失/解析失败 → `workspace-write` 档位（不猜测、不放宽）；
/// 3. 界面开关段（`network` / `files` / `commands` / `runtimes`）**始终**并入收紧项，
///    所以即使 `execution` 段整块丢失，`blockAllNetwork` 与 `customDenyWritePaths`
///    仍然生效。
pub fn to_typed(policy: &Value) -> (SandboxPolicy, SandboxTightening) {
    let exec = policy.get(EXECUTION_SECTION);

    let tier = exec
        .and_then(|e| e.get("policy"))
        .and_then(|p| serde_json::from_value::<SandboxPolicy>(p.clone()).ok())
        .unwrap_or_default();

    let extra_writable_roots = exec
        .and_then(|e| e.get("extraWritableRoots"))
        .and_then(Value::as_array)
        .map(|arr| to_pathbufs(arr))
        .unwrap_or_default();

    let block_all_network = policy
        .pointer("/network/blockAllNetwork")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let deny_write_paths = policy
        .pointer("/files/customDenyWritePaths")
        .and_then(Value::as_array)
        .map(|arr| to_pathbufs(arr))
        .unwrap_or_default();

    let require_approval_prefixes = policy
        .pointer("/commands/requireApprovalPrefixes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let runtimes_enabled = policy
        .pointer("/runtimes/enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut disabled_runtimes: Vec<String> = Vec::new();
    if !runtimes_enabled {
        disabled_runtimes = MANAGED_RUNTIMES
            .iter()
            .map(|(_, id)| id.to_string())
            .collect();
    } else {
        for (key, id) in MANAGED_RUNTIMES {
            let on = policy
                .pointer(&format!("/runtimes/{key}"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if !on {
                disabled_runtimes.push((*id).to_string());
            }
        }
    }

    (
        tier,
        SandboxTightening {
            block_all_network,
            deny_write_paths,
            extra_writable_roots,
            require_approval_prefixes,
            disabled_runtimes,
        },
    )
}

/// `SandboxPolicy` + 收紧项 → 持久化 JSON（保留 base 的 webui 可见结构）。
///
/// `base` 为 `None` 时以 `default_policy()` 为底。返回体**同时**写
/// `execution.policy`（Rust 执行层的忠实形态）与界面字段（`blockAllNetwork` /
/// `customDenyWritePaths` / `requireApprovalPrefixes` / `runtimes.*`），
/// 二者由同一处代码产生，不可能各说各话。
pub fn from_typed(tier: &SandboxPolicy, tight: &SandboxTightening, base: Option<&Value>) -> Value {
    let mut out = base.cloned().unwrap_or_else(default_policy);
    if !out.is_object() {
        out = default_policy();
    }
    let obj = out.as_object_mut().expect("object");
    obj.entry("schemaVersion").or_insert_with(|| json!(2));

    let set_section = |root: &mut Value, path: [&str; 2], value: Value| {
        let obj = root.as_object_mut().expect("object");
        let section = obj.entry(path[0]).or_insert_with(|| json!({}));
        if !section.is_object() {
            *section = json!({});
        }
        section
            .as_object_mut()
            .expect("object")
            .insert(path[1].to_string(), value);
    };

    set_section(
        &mut out,
        ["network", "blockAllNetwork"],
        json!(tight.block_all_network),
    );
    set_section(
        &mut out,
        ["files", "customDenyWritePaths"],
        json!(from_pathbufs(&tight.deny_write_paths)),
    );
    set_section(
        &mut out,
        ["commands", "requireApprovalPrefixes"],
        json!(tight.require_approval_prefixes),
    );
    // runtimes：`enabled` 关掉即全关；否则逐项写
    let all_off = ["python", "node", "gitbash"].iter().all(|r| {
        tight
            .disabled_runtimes
            .iter()
            .any(|d| d.trim().to_ascii_lowercase() == *r)
    });
    set_section(&mut out, ["runtimes", "enabled"], json!(!all_off));
    for (key, id) in MANAGED_RUNTIMES {
        let disabled = tight
            .disabled_runtimes
            .iter()
            .any(|d| d.trim().to_ascii_lowercase() == *id);
        set_section(&mut out, ["runtimes", key], json!(!disabled));
    }

    out[EXECUTION_SECTION] = json!({
        "policy": serde_json::to_value(tier).unwrap_or(Value::Null),
        "extraWritableRoots": json!(from_pathbufs(&tight.extra_writable_roots)),
    });
    without_auto_allow_prefixes(out)
}

fn to_pathbufs(arr: &[Value]) -> Vec<PathBuf> {
    arr.iter()
        .filter_map(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .collect()
}

fn from_pathbufs(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// Windows 常见敏感路径（写入需审批），对齐 Python `builtin_deny_write_paths`
fn builtin_deny_write_paths() -> Vec<String> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Users"));
    [
        ".ssh",
        ".aws",
        ".kube",
        "AppData/Local/Google/Chrome/User Data/Default/Cookies",
        "AppData/Local/Microsoft/Edge/User Data/Default/Cookies",
        "Documents/桌面.ini",
        "Desktop",
    ]
    .iter()
    .filter_map(|rel| {
        let p = home.join(rel);
        p.exists().then(|| p.to_string_lossy().replace('/', "\\"))
    })
    .collect()
}

/// 沙箱策略存储（进程单例，落盘 `data_dir/sandbox-policy.json`）
pub struct SandboxPolicyStore {
    path: PathBuf,
}

impl SandboxPolicyStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("sandbox-policy.json"),
        }
    }

    fn load(&self) -> Result<Value, PolicyReadError> {
        match std::fs::read_to_string(&self.path) {
            Ok(raw) => serde_json::from_str(&raw)
                .map(without_auto_allow_prefixes)
                .map_err(|error| PolicyReadError::read(&self.path, error)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(default_policy()),
            Err(error) => Err(PolicyReadError::read(&self.path, error)),
        }
    }

    fn save(&self, policy: &Value) -> std::io::Result<()> {
        let payload = serde_json::to_string_pretty(policy)?;
        // 故障演练点：磁盘满必须在写任何字节前失败，旧策略保持完整可用。
        crate::persistence::fault_inject::check(
            crate::persistence::fault_inject::FaultPoint::PolicyPersist,
        )?;
        let Some(dir) = self.path.parent() else {
            std::fs::write(&self.path, payload)?;
            return Ok(());
        };
        std::fs::create_dir_all(dir)?;
        // 先写临时文件再原子替换：`fs::write` 会先截断旧文件，ENOSPC 时会留下半截策略，
        // 下一次读取直接判成「策略损坏」，等于把一次写失败放大成一次配置丢失。
        let tmp = dir.join(format!(".sandbox-policy.json.tmp-{}", std::process::id()));
        if let Err(error) = std::fs::write(&tmp, &payload) {
            let _ = std::fs::remove_file(&tmp);
            return Err(error);
        }
        if let Err(error) = std::fs::rename(&tmp, &self.path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(error);
        }
        Ok(())
    }

    /// 读取当前策略；只有文件确实不存在时才物化默认策略。
    /// 既有文件不可读/损坏与默认策略落盘失败都保留为不同错误，绝不静默换成默认放行。
    ///
    /// 执行出网闸门（[`egress_guard::check`]）与命令执行闸门
    /// （`security::exec_policy::check`）都走这里并 fail-closed；
    /// 版本更新也使用它，避免把损坏文件覆盖成一份看似成功的新策略。
    pub(crate) fn try_read(&self) -> Result<Value, PolicyReadError> {
        let policy = self.load()?;
        if !self.path.exists() {
            self.save(&policy)
                .map_err(|error| PolicyReadError::save(&self.path, error))?;
        }
        Ok(policy)
    }

    /// 读取策略或返回显式结构化错误（失败面**不是**策略，调用方必须判 `ok`）。
    pub fn read(&self) -> Value {
        match self.try_read() {
            Ok(policy) => policy,
            Err(error) => json!({
                "ok": false,
                "code": error.code,
                "error": error.message,
            }),
        }
    }

    /// 无条件保存策略；只有落盘成功才返回新的 policyVersion。
    pub fn save_policy(&self, mut policy: Value) -> Result<Value, String> {
        policy = without_auto_allow_prefixes(policy);
        let version = policy["policyVersion"].as_u64().unwrap_or(1) + 1;
        policy["policyVersion"] = json!(version);
        self.save(&policy)
            .map_err(|e| format!("保存沙箱策略失败 {}：{}", self.path.display(), e))?;
        Ok(policy)
    }

    /// 版本化更新：basePolicyVersion 不匹配 → POLICY_VERSION_CONFLICT（携带 currentPolicy）
    pub fn update(&self, base_version: u64, policy: Value) -> Result<Value, String> {
        let current = self
            .try_read()
            .map_err(|error| format!("{}|{}", error.code, error.message))?;
        let current_version = current["policyVersion"].as_u64().unwrap_or(1);
        if current_version != base_version {
            return Err(format!(
                "{POLICY_VERSION_CONFLICT}|{}",
                serde_json::to_string(&current).unwrap_or_else(|_| "{}".into())
            ));
        }
        self.save_policy(policy)
    }

    /// defaults 视图（builtinDenyWritePaths / runtimeTarget / runtimeVersions）
    pub fn defaults_view(&self) -> Value {
        json!({
            "builtinDenyWritePaths": builtin_deny_write_paths(),
            "runtimeTarget": Value::Null,
            "runtimeVersions": {},
        })
    }
}

fn store_lock() -> &'static Mutex<()> {
    static STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    STORE_LOCK.get_or_init(|| Mutex::new(()))
}

/// `sandbox.policy.get`
pub fn policy_get() -> Value {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    let store = SandboxPolicyStore::new(&Config::data_dir());
    match store.try_read() {
        Ok(policy) => policy,
        Err(error) => json!({
            "ok": false,
            "code": error.code,
            "error": error.message,
        }),
    }
}

/// `sandbox.policy.defaults`
pub fn policy_defaults() -> Value {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    SandboxPolicyStore::new(&Config::data_dir()).defaults_view()
}

/// `sandbox.policy.update`：成功返回新策略；版本冲突返回含 `POLICY_VERSION_CONFLICT` 前缀的 Err
pub fn policy_update(base_version: u64, policy: Value) -> Result<Value, String> {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    SandboxPolicyStore::new(&Config::data_dir()).update(base_version, policy)
}

/// Rust 模型与工具请求的统一出网闸门。
///
/// 每次请求都重新读取策略，不能只在 HTTP client 创建时判断：共享 client 缓存、
/// 长连接与运行中修改开关都必须遵守同一份当前策略。
pub mod egress_guard {
    use super::{Config, SandboxPolicyStore};

    pub const CODE: &str = "SANDBOX_NETWORK_BLOCKED";
    pub const MESSAGE: &str = "网络访问已被沙箱策略禁用；请在设置 → 沙箱 → 网络中调整策略后重试";

    pub const POLICY_UNAVAILABLE_CODE: &str = "SANDBOX_POLICY_UNAVAILABLE";
    pub const POLICY_UNAVAILABLE_MESSAGE: &str =
        "沙箱策略读取或默认物化失败；已按失败关闭阻止出网，请先修复策略文件";

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct NetworkBlocked {
        code: &'static str,
        message: &'static str,
    }

    impl NetworkBlocked {
        const fn network_disabled() -> Self {
            Self {
                code: CODE,
                message: MESSAGE,
            }
        }

        const fn policy_unavailable() -> Self {
            Self {
                code: POLICY_UNAVAILABLE_CODE,
                message: POLICY_UNAVAILABLE_MESSAGE,
            }
        }

        pub const fn code(self) -> &'static str {
            self.code
        }

        pub const fn message(self) -> &'static str {
            self.message
        }
    }

    impl std::fmt::Display for NetworkBlocked {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}: {}", self.code, self.message)
        }
    }

    impl std::error::Error for NetworkBlocked {}

    #[cfg(test)]
    thread_local! {
        static DATA_DIR_OVERRIDE: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
    }

    /// 测试线程独立的策略目录；避免临时 `blockAllNetwork` 经进程环境变量误伤其它用例。
    #[cfg(test)]
    pub(crate) fn set_data_dir_for_test(
        path: Option<std::path::PathBuf>,
    ) -> Option<std::path::PathBuf> {
        DATA_DIR_OVERRIDE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), path))
    }

    fn data_dir() -> std::path::PathBuf {
        #[cfg(test)]
        if let Some(dir) = DATA_DIR_OVERRIDE.with(|cell| cell.borrow().clone()) {
            return dir;
        }
        Config::data_dir()
    }

    /// 在真实请求发送前调用；开启或策略不可信时返回统一错误，不发起 DNS/TCP 请求。
    pub fn check() -> Result<(), NetworkBlocked> {
        let store = SandboxPolicyStore::new(&data_dir());
        let policy = match store.try_read() {
            Ok(policy) => policy,
            Err(error) => {
                tracing::warn!(
                    code = error.code,
                    error = %error.message,
                    "沙箱策略不可用，出网按失败关闭处理"
                );
                return Err(NetworkBlocked::policy_unavailable());
            }
        };
        let blocked = policy
            .pointer("/network/blockAllNetwork")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if blocked {
            Err(NetworkBlocked::network_disabled())
        } else {
            Ok(())
        }
    }
}

/// `sandbox.run_mode.preference.get / set` 落盘（`data_dir/run-mode.json`）
pub fn run_mode_get() -> Value {
    let path = Config::data_dir().join("run-mode.json");
    let mode = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v["runMode"].as_str().map(str::to_string))
        .unwrap_or_else(|| "full".into());
    json!({ "runMode": mode, "source": "config" })
}

pub fn run_mode_set(mode: &str) -> Value {
    let mode = if mode == "safe" { "safe" } else { "full" };
    let path = Config::data_dir().join("run-mode.json");
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            return json!({
                "ok": false,
                "code": "SANDBOX_RUN_MODE_SAVE_FAILED",
                "error": format!("创建运行模式目录失败 {}：{}", dir.display(), e),
            });
        }
    }
    if let Err(e) = std::fs::write(&path, json!({ "runMode": mode }).to_string()) {
        return json!({
            "ok": false,
            "code": "SANDBOX_RUN_MODE_SAVE_FAILED",
            "error": format!("保存运行模式失败 {}：{}", path.display(), e),
        });
    }
    // 2026-11-25 真机缺陷：UI 的「完全访问」只写 run-mode.json，而审批裁决读的是
    // 提权台账（`guard::elevated`），两条轴从未联动 —— 用户开了完全访问，规则表里
    // 标 ask 的工具照样弹卡。这里在**同一次写入**里同步提权默认档位，让「完全访问」
    // 在审批链上真的有语义。
    //
    // 安全边界（与 `elevated` 模块头一致）：只跳过「弹卡等人点允许」；
    // deny 清单、参数级判定、Plan 只读、模式黑名单、沙箱策略一律不放宽。
    // 「安全」模式写 `off` 是显式收回，避免上次的 full 遗留成永久旁路。
    crate::guard::elevated::global().set_default_mode(Some(if mode == "full" {
        "full".to_string()
    } else {
        "off".to_string()
    }));
    json!({ "ok": true, "runMode": mode, "source": "config" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_policy_contract() {
        let p = default_policy();
        assert_eq!(p["schemaVersion"], 2);
        assert_eq!(p["policyVersion"], 1);
        for key in ["files", "commands", "network", "runtimes"] {
            assert!(p[key].is_object(), "{key} 应为对象");
        }
        assert!(p["files"]["customDenyWritePaths"].is_array());
        assert!(p["commands"]["systemTools"].is_string());
        assert!(p["network"]["blockAllNetwork"].is_boolean());
    }

    #[test]
    fn test_update_version_conflict_carries_current() {
        let dir = std::env::temp_dir().join(format!("mgt-pstore-{}", uuid::Uuid::new_v4()));
        let s = SandboxPolicyStore::new(&dir);
        let err = s.update(99, default_policy()).unwrap_err();
        assert!(err.starts_with(POLICY_VERSION_CONFLICT), "err: {err}");
        let current = err.split('|').nth(1).unwrap_or("{}");
        let v: Value = serde_json::from_str(current).unwrap();
        assert_eq!(v["policyVersion"], 1);
    }

    #[test]
    fn test_update_success_bumps_version() {
        let dir = std::env::temp_dir().join(format!("mgt-pstore2-{}", uuid::Uuid::new_v4()));
        let s = SandboxPolicyStore::new(&dir);
        let saved = s.update(1, default_policy()).unwrap();
        assert_eq!(saved["policyVersion"], 2);
        // 再读应持久化
        let s2 = SandboxPolicyStore::new(&dir);
        assert_eq!(s2.read()["policyVersion"], 2);
    }

    #[test]
    fn auto_allow_prefixes_are_removed_from_policy_surface() {
        let mut policy = default_policy();
        policy["commands"]["autoAllowPrefixes"] = json!([["git", "push"]]);
        assert!(default_policy()["commands"]
            .get("autoAllowPrefixes")
            .is_none());

        let dir = std::env::temp_dir().join(format!("mgt-pstore-auto-{}", uuid::Uuid::new_v4()));
        let store = SandboxPolicyStore::new(&dir);
        let saved = store.update(1, policy.clone()).unwrap();
        assert!(saved["commands"].get("autoAllowPrefixes").is_none());
        let raw = std::fs::read_to_string(dir.join("sandbox-policy.json")).unwrap();
        assert!(!raw.contains("autoAllowPrefixes"));
        assert!(SandboxPolicyStore::new(&dir).read()["commands"]
            .get("autoAllowPrefixes")
            .is_none());

        let projected = from_typed(
            &crate::sandbox::policy::SandboxPolicy::default(),
            &crate::sandbox::policy::SandboxTightening::default(),
            Some(&policy),
        );
        assert!(projected["commands"].get("autoAllowPrefixes").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_update_read_failure_does_not_bump_version() {
        let dir = crate::tests::test_serialization::unique_temp_path("policy-save-failure");
        std::fs::create_dir_all(dir.join("sandbox-policy.json")).unwrap();
        let store = SandboxPolicyStore::new(&dir);
        let result = store.update(1, default_policy());
        assert!(result.is_err(), "读取失败不得返回递增后的策略：{result:?}");
        let current = store.read();
        assert_eq!(current["ok"], false);
        assert_eq!(current["code"], POLICY_READ_FAILED);
        assert!(
            current["policyVersion"].is_null(),
            "失败面不得伪造版本：{current}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn policy_get_reports_default_materialization_failure() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = crate::tests::test_serialization::unique_temp_path("policy-read-save");
        std::fs::write(&dir, "not a directory").unwrap();
        let data_dir =
            crate::tests::test_serialization::EnvVarGuard::set("MARGUERITE_DATA_DIR", &dir);
        let result = policy_get();
        drop(data_dir);
        std::fs::remove_file(&dir).unwrap();

        assert_eq!(
            result["ok"], false,
            "默认策略落盘失败不得被静默吞掉：{result}"
        );
        assert_eq!(result["code"], "SANDBOX_POLICY_SAVE_FAILED");
        assert!(result["error"].as_str().is_some_and(|e| !e.is_empty()));
    }

    #[test]
    fn corrupt_policy_is_an_error_and_update_does_not_overwrite_it() {
        let dir = crate::tests::test_serialization::unique_temp_path("policy-corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sandbox-policy.json");
        std::fs::write(&path, "{not-json").unwrap();
        let store = SandboxPolicyStore::new(&dir);

        let current = store.read();
        assert_eq!(current["ok"], false);
        assert_eq!(current["code"], POLICY_READ_FAILED);
        let err = store.update(1, default_policy()).unwrap_err();
        assert!(err.starts_with(POLICY_READ_FAILED), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not-json");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn egress_fails_closed_when_policy_is_unreadable() {
        let dir = crate::tests::test_serialization::unique_temp_path("policy-egress-corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sandbox-policy.json"), "{not-json").unwrap();
        let previous = egress_guard::set_data_dir_for_test(Some(dir.clone()));
        let rejection = egress_guard::check().expect_err("策略不可读时不得发起出网");
        egress_guard::set_data_dir_for_test(previous);

        assert_eq!(rejection.code(), egress_guard::POLICY_UNAVAILABLE_CODE);
        assert!(rejection.to_string().contains("失败关闭"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_mode_set_reports_write_failure() {
        let _serial = crate::tests::test_serialization::lock_blocking();
        let dir = crate::tests::test_serialization::unique_temp_path("run-mode-save");
        std::fs::create_dir_all(&dir).unwrap();
        let data_dir =
            crate::tests::test_serialization::EnvVarGuard::set("MARGUERITE_DATA_DIR", &dir);
        std::fs::create_dir_all(dir.join("run-mode.json")).unwrap();
        let result = run_mode_set("safe");
        let persisted = run_mode_get();
        drop(data_dir);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(result["ok"], false, "写盘失败不得冒充成功：{result}");
        assert_eq!(result["code"], "SANDBOX_RUN_MODE_SAVE_FAILED");
        assert_eq!(persisted["runMode"], "full");
    }

    /// 磁盘满时必须显式失败，且**旧策略文件保持不变**（不许留下半截 JSON）。
    #[test]
    fn enospc_during_save_fails_explicitly_and_keeps_previous_policy() {
        let dir = crate::tests::test_serialization::unique_temp_path("policy-enospc");
        std::fs::create_dir_all(&dir).unwrap();
        let store = SandboxPolicyStore::new(&dir);
        let mut policy = default_policy();
        policy["policyVersion"] = serde_json::json!(7);
        store.save_policy(policy.clone()).unwrap();
        let path = dir.join("sandbox-policy.json");
        let before = std::fs::read_to_string(&path).unwrap();

        {
            let _guard = crate::persistence::fault_inject::arm(
                crate::persistence::fault_inject::FaultPoint::PolicyPersist,
            );
            let mut next = policy.clone();
            next["policyVersion"] = serde_json::json!(8);
            let error = store.save_policy(next).expect_err("磁盘满不得静默成功");
            assert!(error.contains("ENOSPC"), "{error}");
        }

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "失败不得截断/覆盖既有策略文件"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "失败后不得残留临时文件: {leftovers:?}"
        );

        // 解除注入后必须能正常落盘（证明失败来自注入，而不是夹具不可写）。
        // save_policy 的契约是「落盘成功才把 policyVersion +1」：输入 8 → 成功应为 9。
        let mut next = policy.clone();
        next["policyVersion"] = serde_json::json!(8);
        let saved = store.save_policy(next).unwrap();
        assert_eq!(saved["policyVersion"], 9);
        assert_eq!(store.read()["policyVersion"], 9);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windows 专属：`builtin_deny_write_paths()` 按 `USERPROFILE` 拼 Windows 相对路径，
    /// 且用 `exists()` 过滤 —— 在 Unix 上 USERPROFILE 不存在、这些路径也不存在，
    /// 函数合法地返回空表，因此**没有**可在 Unix 上断言的对应行为。
    #[cfg(windows)]
    #[test]
    fn test_builtin_deny_write_paths_non_empty_on_windows() {
        let paths = builtin_deny_write_paths();
        // Windows 下至少包含用户主目录下的敏感项
        assert!(paths
            .iter()
            .any(|p| p.contains(".ssh") || p.contains("Desktop")));
    }
}
