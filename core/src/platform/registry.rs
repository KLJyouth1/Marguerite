//! Windows 注册表登记（线 D · WP-D：`registry.register` / `registry.status` /
//! `registry.unregister` 三条 RPC 的核心侧实现；RPC 臂由主理人在汇总期按契约 §4 接）。
//!
//! # 行为红线（契约 §3，每条都有对应用例钉住）
//!
//! 1. 只写 `HKCU\Software\Marguerite` 三个 REG_SZ 值：`AppId` / `Version` / `InstallPath`；
//! 2. 绝不写 HKLM；绝不写 `...\CurrentVersion\Run`（无自启）；非 Windows 目标整个降级；
//! 3. 幂等：`register` 重复调用覆盖同值；`unregister` 二次调用回
//!    `{ok:true, removed:false, reason:"ABSENT"}`；
//! 4. fail-closed：任何注册表错误向上带 `error` 文案与 `reason`，绝不吞成 ok；
//! 5. 单测不碰真注册表：所有注册表访问收进 [`RegWriter`] trait，生产实现
//!    [`WinregWriter`] 用 `winreg`（仅 windows 编译），测试实现 [`MockWriter`]
//!    用内存 HashMap（范式照 `gateway/task_ball.rs::FakeHost`：trait + 内存实现 +
//!    记账断言）。
//!
//! # 平台门控
//!
//! 逻辑函数（`register_with` 等）与 `winreg` 生产实现都只在 `cfg(windows)` 编译；
//! 非 Windows 目标下三个导出函数直接回 `UNSUPPORTED_PLATFORM`，不引入任何
//! Win32 依赖。两分支各用条件编译的单测覆盖（非 Windows 用例需在 linux CI 验证）。

use serde_json::{json, Value};

use crate::gateway::methods::GatewayContext;

/// 登记用的固定 AppId（契约 §3）。
pub const APP_ID: &str = "marguerite.desktop";
/// 登记的 `Version` 值：编译期取自 crate 版本，与网关 / 更新器同一真值源。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 登记子键（相对 HKCU）：只允许这一个路径，写别的路径都是越界（红线 1）。
#[cfg(windows)]
const REG_SUBKEY: &str = "Software\\Marguerite";
/// 出参 `path` 字段用的展示路径。
#[cfg(windows)]
const REG_PATH_DISPLAY: &str = "HKCU\\Software\\Marguerite";
/// 自启键标记（红线 2 的拒绝对象，测试按此断言「从未写过」）。
#[cfg(all(test, windows))]
const RUN_KEY_MARKER: &str = "currentversion\\run";

// ───────────────────────────────────────────────────────────────────────────
// RegWriter trait：把「真的碰注册表」收进一个可 mock 的接口（红线 5）
// ───────────────────────────────────────────────────────────────────────────

/// 注册表根键。刻意用枚举而不是裸 HKEY：mock 才能记账并断言「从未碰过 HKLM」。
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegRoot {
    /// HKEY_CURRENT_USER —— 本模块唯一的合法写根。
    CurrentUser,
    /// HKEY_LOCAL_MACHINE —— 绝不写；mock 对它的任何写请求直接拒绝。
    LocalMachine,
}

#[cfg(windows)]
impl RegRoot {
    /// 展示名（HKCU / HKLM）。
    fn as_str(self) -> &'static str {
        match self {
            RegRoot::CurrentUser => "HKCU",
            RegRoot::LocalMachine => "HKLM",
        }
    }
}

/// 注册表访问口：把「真的碰注册表」收进这一个可替换的接口（契约红线 5）。
///
/// 生产实现 [`WinregWriter`] 走 `winreg`（仅 windows 编译）；单测用内存
/// [`MockWriter`] 断言键 / 值 / 删除 / 操作记账。所有方法把错误文案原样上抛，
/// 调用方（`register_with` 等）必须 fail-closed。
#[cfg(windows)]
pub trait RegWriter: Send + Sync {
    /// 在 `root` 下创建（或打开）`path` 键并写入一个 REG_SZ 值（覆盖即幂等）。
    fn write_value(&self, root: RegRoot, path: &str, name: &str, value: &str)
        -> Result<(), String>;
    /// 读一个 REG_SZ 值；键或值不存在回 `Ok(None)`，读失败回 `Err`。
    fn read_value(&self, root: RegRoot, path: &str, name: &str) -> Result<Option<String>, String>;
    /// 删除整个键；返回「删除前是否存在」。
    fn delete_key(&self, root: RegRoot, path: &str) -> Result<bool, String>;
    /// 键是否存在。
    fn key_exists(&self, root: RegRoot, path: &str) -> Result<bool, String>;
}

/// 生产实现：`winreg` 直连（仅 windows 编译；单测**绝不**调用它，红线 5）。
#[cfg(windows)]
pub struct WinregWriter;

#[cfg(windows)]
impl RegWriter for WinregWriter {
    fn write_value(
        &self,
        root: RegRoot,
        path: &str,
        name: &str,
        value: &str,
    ) -> Result<(), String> {
        let hive = root_hive(root);
        let (key, _) = winreg::RegKey::predef(hive)
            .create_subkey(path)
            .map_err(|e| format!("create_subkey({}\\\\{}) 失败: {e}", root.as_str(), path))?;
        key.set_value(name, &value)
            .map_err(|e| format!("set_value({}\\\\{}, {name}) 失败: {e}", root.as_str(), path))
    }

    fn read_value(&self, root: RegRoot, path: &str, name: &str) -> Result<Option<String>, String> {
        let key = winreg::RegKey::predef(root_hive(root))
            .open_subkey(path)
            .map_err(|e| format!("open_subkey({}\\\\{}) 失败: {e}", root.as_str(), path))?;
        match key.get_value::<String, _>(name) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("get_value({name}) 失败: {e}")),
        }
    }

    fn delete_key(&self, root: RegRoot, path: &str) -> Result<bool, String> {
        match winreg::RegKey::predef(root_hive(root)).delete_subkey(path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!(
                "delete_subkey({}\\\\{}) 失败: {e}",
                root.as_str(),
                path
            )),
        }
    }

    fn key_exists(&self, root: RegRoot, path: &str) -> Result<bool, String> {
        match winreg::RegKey::predef(root_hive(root)).open_subkey(path) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!(
                "open_subkey({}\\\\{}) 失败: {e}",
                root.as_str(),
                path
            )),
        }
    }
}

/// 根键枚举 → winreg 预定义句柄。
#[cfg(windows)]
fn root_hive(root: RegRoot) -> winreg::HKEY {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    match root {
        RegRoot::CurrentUser => HKEY_CURRENT_USER,
        RegRoot::LocalMachine => HKEY_LOCAL_MACHINE,
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 核心逻辑（吃 trait，不直接碰 winreg → 可被 mock 驱动逐条验证红线）
// ───────────────────────────────────────────────────────────────────────────

/// 统一的失败出参：契约四码之一 + 区分性 reason + 人读 error 文案（红线 4）。
#[cfg(windows)]
fn fail(code: &str, reason: &str, error: String) -> Value {
    json!({ "ok": false, "code": code, "reason": reason, "error": error })
}

/// 写入三个登记值（红线 1）并回成功出参。
///
/// `install_path` 为 `None`（拿不到 exe 目录）→ `UNAVAILABLE / NO_INSTALL_PATH`，
/// **拒绝猜测**路径，也不写任何值。
#[cfg(windows)]
pub fn register_with(writer: &dyn RegWriter, install_path: Option<&str>) -> Value {
    let Some(install) = install_path else {
        return fail(
            "UNAVAILABLE",
            "NO_INSTALL_PATH",
            "无法定位安装目录（current_exe/canonicalize 失败）：登记需要真实 InstallPath，拒绝猜测"
                .into(),
        );
    };
    // 红线 1：只写这三个值，只写这一个键，只写 HKCU。逐值写、逐值查错 ——
    // 任何一步失败立刻 fail-closed 上抛，绝不带着半套登记谎报成功。
    let values: [(&str, &str); 3] = [
        ("AppId", APP_ID),
        ("Version", VERSION),
        ("InstallPath", install),
    ];
    for (name, value) in values {
        if let Err(e) = writer.write_value(RegRoot::CurrentUser, REG_SUBKEY, name, value) {
            return fail(
                "INTERNAL",
                "REG_WRITE_FAILED",
                format!("写入注册表值 {name} 失败: {e}"),
            );
        }
    }
    json!({
        "ok": true,
        "registered": true,
        "path": REG_PATH_DISPLAY,
        "version": VERSION,
    })
}

/// 读登记状态：键/值在 → `registered:true` + path/version；不在 → `ABSENT`。
#[cfg(windows)]
pub fn status_with(writer: &dyn RegWriter) -> Value {
    let exists = match writer.key_exists(RegRoot::CurrentUser, REG_SUBKEY) {
        Ok(v) => v,
        Err(e) => {
            return fail(
                "INTERNAL",
                "REG_READ_FAILED",
                format!("读取注册表键失败: {e}"),
            )
        }
    };
    if !exists {
        return json!({ "ok": true, "registered": false, "reason": "ABSENT" });
    }
    let app_id = match writer.read_value(RegRoot::CurrentUser, REG_SUBKEY, "AppId") {
        Ok(v) => v,
        Err(e) => {
            return fail(
                "INTERNAL",
                "REG_READ_FAILED",
                format!("读取注册表值 AppId 失败: {e}"),
            )
        }
    };
    let Some(_) = app_id else {
        // 键在但 AppId 没了：视同未登记（三值登记是原子的语义单位）。
        return json!({ "ok": true, "registered": false, "reason": "ABSENT" });
    };
    let version = match writer.read_value(RegRoot::CurrentUser, REG_SUBKEY, "Version") {
        Ok(v) => v.unwrap_or_default(),
        Err(e) => {
            return fail(
                "INTERNAL",
                "REG_READ_FAILED",
                format!("读取注册表值 Version 失败: {e}"),
            )
        }
    };
    json!({
        "ok": true,
        "registered": true,
        "path": REG_PATH_DISPLAY,
        "version": version,
    })
}

/// 删除登记键（幂等）：已存在 → `removed:true`；不存在 → `removed:false + ABSENT`。
#[cfg(windows)]
pub fn unregister_with(writer: &dyn RegWriter) -> Value {
    match writer.delete_key(RegRoot::CurrentUser, REG_SUBKEY) {
        Ok(true) => json!({ "ok": true, "removed": true }),
        Ok(false) => json!({ "ok": true, "removed": false, "reason": "ABSENT" }),
        Err(e) => fail(
            "INTERNAL",
            "REG_DELETE_FAILED",
            format!("删除注册表键失败: {e}"),
        ),
    }
}

/// `InstallPath`：`current_exe` 的 canonicalize 父目录（去 `\\?\` 逐字前缀）。
/// 取不到 → `None`（`register` 回 `UNAVAILABLE`，不猜，红线 4）。
#[cfg(windows)]
fn install_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().ok().unwrap_or(exe);
    let dir = exe.parent()?;
    if dir.as_os_str().is_empty() {
        return None;
    }
    Some(strip_verbatim(dir).to_string_lossy().into_owned())
}

/// 去掉 Windows canonicalize 产生的 `\\?\`（以及 `\\?\UNC\`）逐字路径前缀，
/// 让登记值是人可读的常规路径（`D:\...` / `\\server\share`）。
#[cfg(windows)]
fn strip_verbatim(p: &std::path::Path) -> std::path::PathBuf {
    let s = p.as_os_str().to_string_lossy();
    let Some(rest) = s.strip_prefix(r"\\?\") else {
        return p.to_path_buf();
    };
    if let Some(unc) = rest.strip_prefix("UNC\\") {
        return std::path::PathBuf::from(format!(r"\\{unc}"));
    }
    std::path::PathBuf::from(rest)
}

// ───────────────────────────────────────────────────────────────────────────
// 导出函数（契约 §3 签名钉死；RPC 臂由主理人汇总期接入，见 §4）
// ───────────────────────────────────────────────────────────────────────────

/// `registry.register`：写三值登记（幂等，红线 1/3）。
///
/// `ctx` 目前仅用于满足统一方法签名（网关臂按契约 §4 直调本函数）；
/// 安装路径与版本的真实来源是 `current_exe` 与编译期版本号，**不**从入参猜。
#[cfg(windows)]
pub fn register(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    register_with(&WinregWriter, install_path().as_deref())
}

/// `registry.status`：读登记状态（红线 1：只读 HKCU\Software\Marguerite）。
#[cfg(windows)]
pub fn status(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    status_with(&WinregWriter)
}

/// `registry.unregister`：删登记键（幂等，红线 3）。
#[cfg(windows)]
pub fn unregister(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    unregister_with(&WinregWriter)
}

// ───────────────────────────────────────────────────────────────────────────
// 非 Windows：能力整体降级（契约红线 2 的条件编译分支）
// ───────────────────────────────────────────────────────────────────────────

/// 非 Windows 平台的统一不可用出参。
#[cfg(not(windows))]
fn unsupported_unavailable() -> Value {
    json!({
        "ok": false,
        "code": "UNAVAILABLE",
        "reason": "UNSUPPORTED_PLATFORM",
        "error": "注册表登记仅支持 Windows（当前平台没有注册表后端）",
    })
}

/// 非 Windows 下 `registry.register`：恒 `UNAVAILABLE / UNSUPPORTED_PLATFORM`。
#[cfg(not(windows))]
pub fn register(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    unsupported_unavailable()
}

/// 非 Windows 下 `registry.status`：恒 `ok:true + registered:false`。
#[cfg(not(windows))]
pub fn status(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    json!({ "ok": true, "registered": false, "reason": "UNSUPPORTED_PLATFORM" })
}

/// 非 Windows 下 `registry.unregister`：恒 `UNAVAILABLE / UNSUPPORTED_PLATFORM`。
#[cfg(not(windows))]
pub fn unregister(ctx: &GatewayContext) -> Value {
    let _ = ctx;
    unsupported_unavailable()
}

// ───────────────────────────────────────────────────────────────────────────
// 单测（Windows 分支）：全部走内存 MockWriter，绝不碰真注册表（红线 5）
// ───────────────────────────────────────────────────────────────────────────

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashMap};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// 一次写 / 读 / 删 / 探测操作的记账项（用于断言「从未碰 HKLM / Run 键」）。
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Op {
        Write(RegRoot, String, String, String),
        Read(RegRoot, String, String),
        Delete(RegRoot, String),
        Exists(RegRoot, String),
    }

    /// 内存注册表：`HashMap<(root, path), {name: value}>` + 操作记账 + 故障注入。
    ///
    /// 防御性设计：对 `RegRoot::LocalMachine` 的**任何写请求直接拒绝** ——
    /// 即使被测代码越界写 HKLM，也会在这里被拦下并让 register fail-closed，
    /// 断言两头都堵死。
    #[derive(Default)]
    struct MockWriter {
        values: Mutex<HashMap<(RegRoot, String), BTreeMap<String, String>>>,
        log: Mutex<Vec<Op>>,
        fail_writes: AtomicBool,
        fail_deletes: AtomicBool,
    }

    impl MockWriter {
        fn new() -> Self {
            Self::default()
        }

        /// 读当前用户某个键下的一个值（测试断言用）。
        fn value_of(&self, path: &str, name: &str) -> Option<String> {
            self.values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(RegRoot::CurrentUser, path.to_string()))
                .and_then(|m| m.get(name).cloned())
        }

        /// 全部「写 / 删」操作的 `(root, path)` 列表（拒写 HKLM / Run 的断言面）。
        fn mutating_ops(&self) -> Vec<(RegRoot, String)> {
            self.log
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter_map(|op| match op {
                    Op::Write(root, path, _, _) | Op::Delete(root, path) => {
                        Some((*root, path.clone()))
                    }
                    _ => None,
                })
                .collect()
        }

        fn push_log(&self, op: Op) {
            self.log.lock().unwrap_or_else(|e| e.into_inner()).push(op);
        }
    }

    impl RegWriter for MockWriter {
        fn write_value(
            &self,
            root: RegRoot,
            path: &str,
            name: &str,
            value: &str,
        ) -> Result<(), String> {
            self.push_log(Op::Write(
                root,
                path.to_string(),
                name.to_string(),
                value.to_string(),
            ));
            if root == RegRoot::LocalMachine {
                return Err("mock 拒绝写入 HKLM".into());
            }
            if self.fail_writes.load(Ordering::SeqCst) {
                return Err("注入的写失败".into());
            }
            self.values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry((root, path.to_string()))
                .or_default()
                .insert(name.to_string(), value.to_string());
            Ok(())
        }

        fn read_value(
            &self,
            root: RegRoot,
            path: &str,
            name: &str,
        ) -> Result<Option<String>, String> {
            self.push_log(Op::Read(root, path.to_string(), name.to_string()));
            Ok(self
                .values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(root, path.to_string()))
                .and_then(|m| m.get(name).cloned()))
        }

        fn delete_key(&self, root: RegRoot, path: &str) -> Result<bool, String> {
            self.push_log(Op::Delete(root, path.to_string()));
            if self.fail_deletes.load(Ordering::SeqCst) {
                return Err("注入的删失败".into());
            }
            Ok(self
                .values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(root, path.to_string()))
                .is_some())
        }

        fn key_exists(&self, root: RegRoot, path: &str) -> Result<bool, String> {
            self.push_log(Op::Exists(root, path.to_string()));
            Ok(self
                .values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(&(root, path.to_string())))
        }
    }

    /// 测试进程的 exe 目录（`InstallPath` 的期望真值）。
    fn expected_install() -> String {
        install_path().expect("测试二进制一定有 exe 路径")
    }

    // ── 红线 1：只写 HKCU\Software\Marguerite 三值 ─────────────────────

    #[test]
    fn register_writes_exactly_three_expected_values() {
        let w = MockWriter::new();
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["registered"], true, "{out}");
        assert_eq!(out["path"], REG_PATH_DISPLAY, "{out}");
        assert_eq!(out["version"], VERSION, "{out}");
        // 三值齐全且值正确
        assert_eq!(w.value_of(REG_SUBKEY, "AppId").as_deref(), Some(APP_ID));
        assert_eq!(w.value_of(REG_SUBKEY, "Version").as_deref(), Some(VERSION));
        assert_eq!(
            w.value_of(REG_SUBKEY, "InstallPath").as_deref(),
            Some(expected_install().as_str())
        );
        // 除三值外不许有别的值
        let map = w.values.lock().unwrap_or_else(|e| e.into_inner());
        let key_map = map
            .get(&(RegRoot::CurrentUser, REG_SUBKEY.to_string()))
            .expect("登记键必须存在");
        assert_eq!(key_map.len(), 3, "只允许三个值: {key_map:?}");
    }

    // ── 红线 3：幂等 ───────────────────────────────────────────────────

    #[test]
    fn register_is_idempotent_overwriting_the_same_three_values() {
        let w = MockWriter::new();
        let first = register_with(&w, Some(&expected_install()));
        assert_eq!(first["ok"], true, "{first}");
        let second = register_with(&w, Some(&expected_install()));
        assert_eq!(second["ok"], true, "重复登记必须成功: {second}");
        assert_eq!(second["registered"], true, "{second}");
        assert_eq!(
            w.value_of(REG_SUBKEY, "AppId").as_deref(),
            Some(APP_ID),
            "幂等 = 覆盖同值"
        );
        let map = w.values.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(map.len(), 1, "重复登记不得新开键");
    }

    #[test]
    fn unregister_removes_then_second_call_reports_absent() {
        let w = MockWriter::new();
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], true, "{out}");

        let first = unregister_with(&w);
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["removed"], true, "{first}");

        let second = unregister_with(&w);
        assert_eq!(
            second["ok"], true,
            "ABSENT 也是 ok:true（语义性空结果）: {second}"
        );
        assert_eq!(second["removed"], false, "{second}");
        assert_eq!(second["reason"], "ABSENT", "{second}");
    }

    // ── 红线 2：绝不写 HKLM、绝不写 Run 自启键 ─────────────────────────

    #[test]
    fn never_touches_hklm_root() {
        let w = MockWriter::new();
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(
            out["ok"], true,
            "mock 会对 HKLM 写入直接报错，ok:true 证明从未尝试: {out}"
        );
        let _ = status_with(&w);
        let _ = unregister_with(&w);
        for (root, path) in w.mutating_ops() {
            assert_ne!(root, RegRoot::LocalMachine, "红线 2：绝不写 HKLM（{path}）");
            assert_eq!(root, RegRoot::CurrentUser, "写根只允许 HKCU");
            assert_eq!(
                path, REG_SUBKEY,
                "只允许写 Software\\Marguerite，却写了 {path}"
            );
        }
    }

    #[test]
    fn never_writes_run_autostart_key() {
        let w = MockWriter::new();
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], true, "{out}");
        let _ = status_with(&w);
        let _ = unregister_with(&w);
        for (root, path) in w.mutating_ops() {
            assert!(
                !path.to_lowercase().contains(RUN_KEY_MARKER),
                "红线 2：绝不写自启 Run 键（{root:?} {path}）"
            );
        }
    }

    // ── status 生命周期 ─────────────────────────────────────────────────

    #[test]
    fn status_reflects_registration_lifecycle() {
        let w = MockWriter::new();
        let before = status_with(&w);
        assert_eq!(before["ok"], true, "{before}");
        assert_eq!(before["registered"], false, "{before}");
        assert_eq!(before["reason"], "ABSENT", "{before}");

        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], true, "{out}");
        let after = status_with(&w);
        assert_eq!(after["registered"], true, "{after}");
        assert_eq!(after["version"], VERSION, "{after}");
        assert_eq!(after["path"], REG_PATH_DISPLAY, "{after}");

        let _ = unregister_with(&w);
        assert_eq!(status_with(&w)["registered"], false, "注销后必须回 ABSENT");
    }

    // ── 红线 4：fail-closed，错误上抛带原因 ────────────────────────────

    #[test]
    fn writer_failure_fails_closed_with_reason() {
        let w = MockWriter::new();
        w.fail_writes.store(true, Ordering::SeqCst);
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], false, "红线 4：写失败绝不允许吞成 ok: {out}");
        assert_eq!(out["code"], "INTERNAL", "{out}");
        assert_eq!(out["reason"], "REG_WRITE_FAILED", "{out}");
        assert!(
            out["error"].as_str().unwrap_or("").contains("注入的写失败"),
            "error 必须带上层文案: {out}"
        );
        assert_eq!(
            w.value_of(REG_SUBKEY, "AppId"),
            None,
            "失败时不得留下半套登记"
        );
    }

    #[test]
    fn delete_failure_fails_closed_too() {
        let w = MockWriter::new();
        let out = register_with(&w, Some(&expected_install()));
        assert_eq!(out["ok"], true, "{out}");
        w.fail_deletes.store(true, Ordering::SeqCst);
        let gone = unregister_with(&w);
        assert_eq!(gone["ok"], false, "删失败也不许吞成 ok: {gone}");
        assert_eq!(gone["code"], "INTERNAL", "{gone}");
        assert_eq!(gone["reason"], "REG_DELETE_FAILED", "{gone}");
    }

    // ── UNAVAILABLE 路径：拿不到安装目录就拒绝，不猜 ────────────────────

    #[test]
    fn missing_install_path_is_unavailable_not_guessed() {
        let w = MockWriter::new();
        let out = register_with(&w, None);
        assert_eq!(out["ok"], false, "{out}");
        assert_eq!(out["code"], "UNAVAILABLE", "{out}");
        assert_eq!(out["reason"], "NO_INSTALL_PATH", "{out}");
        assert!(
            out["error"].as_str().unwrap_or("").contains("拒绝猜测"),
            "{out}"
        );
        assert!(
            w.values
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty(),
            "拿不到路径就不许写任何东西"
        );
    }

    // ── InstallPath 真值来源：current_exe 的 canonicalize 父目录 ────────

    #[test]
    fn install_path_points_at_the_running_executable_directory() {
        let dir = install_path().expect("测试进程必有 exe");
        let p = Path::new(&dir);
        assert!(p.is_absolute(), "InstallPath 必须是绝对路径: {dir}");
        let exe = std::env::current_exe().expect("current_exe 可用");
        let expected = exe
            .canonicalize()
            .expect("canonicalize 可用")
            .parent()
            .expect("有父目录")
            .to_path_buf();
        assert_eq!(
            p,
            strip_verbatim(&expected),
            "InstallPath 必须 = exe 父目录（去逐字前缀）: {dir}"
        );
        assert!(!dir.starts_with(r"\\?\"), "不得残留逐字前缀: {dir}");
    }
}

// ───────────────────────────────────────────────────────────────────────────
// 单测（非 Windows 分支）：覆盖 UNSUPPORTED_PLATFORM 文案（契约红线 2）。
//
// ⚠️ 本机（交付环境）是 Windows：这些用例**不会**在 windows 编译执行，
// 需在 linux CI（`cargo test -p marguerite-core --lib platform`）上验证。
// 非 Windows 分支无注册表后端，公开函数可直接调用，不触碰任何系统状态。
// ───────────────────────────────────────────────────────────────────────────

#[cfg(all(test, not(windows)))]
mod non_windows_tests {
    use super::*;

    use crate::events::EventBus;
    use crate::persistence::config::Config;

    /// 构造一个测试用网关上下文（字段口径照 `gateway/task_ball.rs` 的测试 ctx）。
    fn ctx() -> GatewayContext {
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!("mgt-registry-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        Config::set_config_dir_override(dir);
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now() - Duration::from_secs(1),
            bus: Arc::new(EventBus::default()),
        }
    }

    /// 非 Windows：status 恒 `{registered:false, reason:"UNSUPPORTED_PLATFORM"}`。
    #[test]
    fn status_is_always_unsupported_platform() {
        let v = status(&ctx());
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["registered"], false, "{v}");
        assert_eq!(v["reason"], "UNSUPPORTED_PLATFORM", "{v}");
    }

    /// 非 Windows：register / unregister 恒 `UNAVAILABLE + UNSUPPORTED_PLATFORM`。
    #[test]
    fn register_and_unregister_are_unavailable() {
        for (name, v) in [
            ("register", register(&ctx())),
            ("unregister", unregister(&ctx())),
        ] {
            assert_eq!(v["ok"], false, "{name} → {v}");
            assert_eq!(v["code"], "UNAVAILABLE", "{name} → {v}");
            assert_eq!(v["reason"], "UNSUPPORTED_PLATFORM", "{name} → {v}");
        }
    }
}
