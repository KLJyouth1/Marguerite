//! 桌面窗口编排（`window.*`）的**核心侧**契约：多屏 / 多窗口的枚举、打开、摆放与关闭。
//!
//! # 分工边界
//!
//! 窗口本身（`WebviewWindowBuilder`、屏幕枚举、几何读写）是桌面壳（`gui/src-tauri`）
//! 的 API；core 不依赖 `tauri`，也不该依赖。用 [`WindowHost`] 把这些能力抽成接口，
//! 壳在启动时注入实现（[`install_host`]），core 只调接口 —— 既保住「桌面能力走
//! gateway RPC」这条约束，又不用把 tauri 拖进 core 的依赖图。
//!
//! 未注入宿主时（CLI / TUI / 纯网关 / 单测）所有方法一律回 `UNAVAILABLE` +
//! `reason:"HOST_UNAVAILABLE"`，**绝不**假装成功：多屏面板在没有桌面壳的机器上
//! 必须如实显示「当前环境没有桌面宿主」，而不是画出一块假的第二屏。
//!
//! # 契约形状
//!
//! 全部返回 `ok` 布尔 + 失败时的 `code`（契约只允许 INVALID_REQUEST / NOT_FOUND /
//! UNAVAILABLE / INTERNAL 四个，区别信息放 `reason` / `error`，不新增错误码）。
//!
//! # 写后回读
//!
//! `open` / `place` / `close` 在宿主返回成功后**同步回读宿主窗口表**（`list()`）：
//! 建窗后窗口必须在表里、挪窗后窗口必须在目标屏、关窗后窗口必须不在表里。
//! 回读不过关一律回 `INTERNAL` 并带上读到的实况 —— 宿主若只回一个 `Ok` 而窗口
//! 实际没建出来 / 没挪过去 / 没关掉，这里必须让它失败，而不是把假成功交给面板。

use std::sync::{Arc, OnceLock, RwLock};

use serde_json::{json, Value};

/// 视图窗口 label 的强制前缀。
///
/// 桌面壳按窗口 label 授权 capability（Tauri 的 `windows` 字段按 glob 匹配），
/// 壳只为 `view-*` 这一族窗口登记能力。label 不带这个前缀的窗口在壳里**拿不到任何
/// 能力**，它加载的控制台页面会静默失去 IPC；所以编排面只接受 `view-*`，让「窗口
/// 能不能用」在 core 这一层就是确定的，而不是等用户打开才发现。
pub const VIEW_LABEL_PREFIX: &str = "view-";

/// 允许被挪动的壳自有窗口（主窗口）。其余壳窗口（悬浮球 / 浮窗 / 桌宠 / 智能体层）
/// 的位置由它们自己的布局逻辑决定，编排面不碰。
pub const PLACEABLE_SHELL_LABELS: &[&str] = &["main"];

/// 一块屏幕的实况快照。
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    /// 屏幕序号（0 起；`window.place` / `window.open` 用它指认目标屏）。
    pub index: u32,
    /// 系统给的屏幕名（拿不到时为空串，由宿主如实回空，不编造）。
    pub name: String,
    /// 是否主屏。
    pub primary: bool,
    /// 屏幕左上角在虚拟桌面里的坐标。
    pub position: (i32, i32),
    /// 屏幕物理尺寸。
    pub size: (u32, u32),
    /// 缩放系数。
    pub scale_factor: f64,
    /// 工作区 `(x, y, w, h)`：去掉任务栏等系统占用后的可用矩形。
    pub work_area: (i32, i32, u32, u32),
}

impl MonitorInfo {
    fn to_json(&self) -> Value {
        json!({
            "index": self.index,
            "name": self.name,
            "primary": self.primary,
            "position": { "x": self.position.0, "y": self.position.1 },
            "size": { "width": self.size.0, "height": self.size.1 },
            "scaleFactor": self.scale_factor,
            "workArea": {
                "x": self.work_area.0,
                "y": self.work_area.1,
                "width": self.work_area.2,
                "height": self.work_area.3,
            },
        })
    }
}

/// 一个壳窗口的实况快照。
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub label: String,
    pub title: String,
    /// 该窗口加载的控制台路由（如 `/deck`）；宿主拿不到时回空串。
    pub route: String,
    pub visible: bool,
    pub always_on_top: bool,
    /// 窗口当前所在的屏幕序号；跨屏或拿不到时为 `None`。
    pub monitor: Option<u32>,
    pub position: Option<(i32, i32)>,
    pub size: Option<(u32, u32)>,
}

impl WindowInfo {
    fn to_json(&self) -> Value {
        json!({
            "label": self.label,
            "title": self.title,
            "route": self.route,
            "visible": self.visible,
            "alwaysOnTop": self.always_on_top,
            "monitor": self.monitor,
            "position": self.position.map(|(x, y)| json!({ "x": x, "y": y })),
            "size": self.size.map(|(w, h)| json!({ "width": w, "height": h })),
        })
    }
}

/// `window.open` 的返回：`created` 只在**本次真的新建了窗口**时为 true。
///
/// 这个值必须如实回答：复用既有窗口一律回 false。上层若把它当成功标志，
/// 「窗口没建出来却回 created:true」会让多屏面板永远显示一个不存在的窗口。
#[derive(Debug, Clone, PartialEq)]
pub struct OpenOutcome {
    pub created: bool,
    pub label: String,
    pub view: String,
    pub monitor: Option<u32>,
}

impl OpenOutcome {
    fn to_json(&self) -> Value {
        json!({
            "created": self.created,
            "label": self.label,
            "view": self.view,
            "monitor": self.monitor,
        })
    }
}

/// 宿主桥：真正建窗 / 挪窗 / 枚举屏幕的能力在桌面壳里。
pub trait WindowHost: Send + Sync {
    /// 枚举真实屏幕。**只有一块屏就如实回一块**，不得凭空补一块。
    fn monitors(&self) -> Result<Vec<MonitorInfo>, String>;
    /// 壳窗口实况快照。
    fn list(&self) -> Result<Vec<WindowInfo>, String>;
    /// 把某个控制台视图开成窗口（幂等：同 label 已存在则聚焦并回 `created:false`）。
    ///
    /// `rect` 为 `(x, y, width, height)`（逻辑像素、虚拟桌面绝对坐标），全部可选；
    /// 宿主按屏幕工作区兜底。
    fn open(
        &self,
        view: &str,
        label: &str,
        monitor: Option<u32>,
        rect: Option<(f64, f64, f64, f64)>,
    ) -> Result<OpenOutcome, String>;
    /// 把已有窗口挪到第 `monitor` 块屏；`rect` 省略时由宿主铺满该屏工作区。
    fn place(
        &self,
        label: &str,
        monitor: u32,
        rect: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), String>;
    /// 关窗；返回「之前是否存在」。
    fn close(&self, label: &str) -> Result<bool, String>;
}

fn host_slot() -> &'static RwLock<Option<Arc<dyn WindowHost>>> {
    static H: OnceLock<RwLock<Option<Arc<dyn WindowHost>>>> = OnceLock::new();
    H.get_or_init(|| RwLock::new(None))
}

/// 安装宿主实现（桌面壳启动时调用一次；重复调用以最后一次为准）。
pub fn install_host(host: Arc<dyn WindowHost>) {
    if let Ok(mut slot) = host_slot().write() {
        *slot = Some(host);
    }
}

/// 卸载宿主（测试 / 壳退出时用）。
pub fn clear_host() {
    if let Ok(mut slot) = host_slot().write() {
        *slot = None;
    }
}

fn host() -> Option<Arc<dyn WindowHost>> {
    host_slot().read().ok().and_then(|s| s.clone())
}

fn host_unavailable() -> Value {
    json!({
        "ok": false,
        "code": "UNAVAILABLE",
        "reason": "HOST_UNAVAILABLE",
        "error": "当前运行环境没有桌面宿主（CLI / TUI / 纯网关）：窗口编排需要桌面壳注入 WindowHost",
    })
}

fn invalid(message: &str) -> Value {
    json!({ "ok": false, "code": "INVALID_REQUEST", "error": message })
}

fn internal(message: String) -> Value {
    json!({ "ok": false, "code": "INTERNAL", "error": message })
}

/// 视图路径校验：只接受控制台内部路由。
///
/// 拒绝绝对 URL、`..` 段与空白字符 —— 窗口是壳加载 `http://localhost:<port>/control<view>`，
/// 放行任意字符串等于把「开一个窗口」变成「让壳加载任意地址」。
fn validate_view(view: &str) -> Result<(), String> {
    let v = view.trim();
    if v.is_empty() {
        return Err("view 不能为空".to_string());
    }
    if v.len() > 200 {
        return Err("view 过长（上限 200 字符）".to_string());
    }
    if !v.starts_with('/') {
        return Err("view 必须是以 / 开头的控制台路由".to_string());
    }
    if v.contains("://") || v.contains('\\') || v.contains("..") {
        return Err("view 不得包含协议、路径分隔符或上级目录".to_string());
    }
    if v.chars().any(char::is_whitespace) {
        return Err("view 不得包含空白字符".to_string());
    }
    Ok(())
}

/// 窗口 label 字符集校验：只允许 `[a-z0-9-]`，长度 1..=64。
fn validate_label(label: &str) -> Result<(), String> {
    let l = label.trim();
    if l.is_empty() || l.len() > 64 {
        return Err("label 长度必须在 1..=64".to_string());
    }
    if !l
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("label 只允许小写字母、数字与连字符".to_string());
    }
    Ok(())
}

/// 视图窗口 label：字符集合法且带 [`VIEW_LABEL_PREFIX`]。
fn validate_view_label(label: &str) -> Result<(), String> {
    validate_label(label)?;
    if !label.trim().starts_with(VIEW_LABEL_PREFIX) {
        return Err(format!(
            "label 必须以 {VIEW_LABEL_PREFIX} 开头（壳只给这一族窗口登记 capability）"
        ));
    }
    Ok(())
}

/// 可被挪动的 label：视图窗口或 [`PLACEABLE_SHELL_LABELS`] 里的壳窗口。
fn validate_placeable_label(label: &str) -> Result<(), String> {
    validate_label(label)?;
    let l = label.trim();
    if l.starts_with(VIEW_LABEL_PREFIX) || PLACEABLE_SHELL_LABELS.contains(&l) {
        return Ok(());
    }
    Err(format!(
        "label {l} 不在可编排范围（{VIEW_LABEL_PREFIX}* 或 {:?}）",
        PLACEABLE_SHELL_LABELS
    ))
}

/// 由 `view` 推导窗口 label：`view-` + 路径 slug（连续分隔符折叠成一个连字符）。
///
/// 调用方不传 label 时用它，保证「同一视图再开一次」命中同一个窗口（幂等）。
fn label_for_view(view: &str) -> String {
    let mut slug = String::new();
    for ch in view.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let mut label = format!(
        "{VIEW_LABEL_PREFIX}{}",
        if slug.is_empty() { "root" } else { slug }
    );
    label.truncate(64);
    label.trim_end_matches('-').to_string()
}

fn parse_rect(params: &Value) -> Result<Option<(f64, f64, f64, f64)>, String> {
    let Some(raw) = params.get("rect") else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let get = |key: &str| -> Result<f64, String> {
        raw.get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("rect.{key} 必须是数字"))
    };
    let x = get("x")?;
    let y = get("y")?;
    let w = get("width")?;
    let h = get("height")?;
    if !(w.is_finite() && h.is_finite() && x.is_finite() && y.is_finite()) {
        return Err("rect 必须是有限数字".to_string());
    }
    if w <= 0.0 || h <= 0.0 {
        return Err("rect.width / rect.height 必须大于 0".to_string());
    }
    Ok(Some((x, y, w, h)))
}

fn parse_monitor(params: &Value, key: &str) -> Result<Option<u32>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("{key} 必须是非负整数")),
    }
}

/// 目标屏必须真实存在：不存在就如实拒绝，不让宿主「就近找一块」把用户骗到别的屏。
fn ensure_monitor_exists(h: &dyn WindowHost, index: u32) -> Result<(), Value> {
    match h.monitors() {
        Ok(list) => {
            if list.iter().any(|m| m.index == index) {
                Ok(())
            } else {
                Err(invalid(&format!(
                    "monitor={index} 不存在（当前共 {} 块屏）",
                    list.len()
                )))
            }
        }
        Err(e) => Err(internal(e)),
    }
}

/// `window.monitors`：枚举真实屏幕。
pub fn monitors(_params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    match h.monitors() {
        Ok(list) => json!({
            "ok": true,
            "monitors": list.iter().map(MonitorInfo::to_json).collect::<Vec<_>>(),
            "count": list.len(),
        }),
        Err(e) => internal(e),
    }
}

/// `window.list`：壳窗口实况快照。
pub fn list(_params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    match h.list() {
        Ok(list) => json!({
            "ok": true,
            "windows": list.iter().map(WindowInfo::to_json).collect::<Vec<_>>(),
            "count": list.len(),
        }),
        Err(e) => internal(e),
    }
}

/// `window.open`：把控制台视图开成窗口（幂等）。
///
/// 入参：`{ view: "/deck", label?: "view-deck", monitor?: 1, rect?: {x,y,width,height} }`。
///
/// 处理器刻意叫 `open_view` 而不是 `open`：`core/src/gateway/` 下同名 `open` 有多处
/// 定义，动作取证门禁按「模块目录 + 函数名」定位处理器时会把证据读到别的函数体里。
/// 名字唯一，门禁读到的才是这段回读代码本身。
pub fn open_view(params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    let view = params.get("view").and_then(Value::as_str).unwrap_or("");
    if let Err(msg) = validate_view(view) {
        return invalid(&msg);
    }
    let view = view.trim();
    let label = match params.get("label").and_then(Value::as_str) {
        Some(raw) if !raw.trim().is_empty() => {
            let trimmed = raw.trim().to_string();
            if let Err(msg) = validate_view_label(&trimmed) {
                return invalid(&msg);
            }
            trimmed
        }
        _ => label_for_view(view),
    };
    let monitor = match parse_monitor(params, "monitor") {
        Ok(m) => m,
        Err(msg) => return invalid(&msg),
    };
    let rect = match parse_rect(params) {
        Ok(r) => r,
        Err(msg) => return invalid(&msg),
    };
    if let Some(index) = monitor {
        if let Err(resp) = ensure_monitor_exists(h.as_ref(), index) {
            return resp;
        }
    }
    let outcome = match h.open(view, &label, monitor, rect) {
        Ok(outcome) => outcome,
        Err(e) => return internal(e),
    };
    if outcome.label != label {
        return internal(format!(
            "宿主回了一个与请求不同的 label（请求 {label}，实得 {}）",
            outcome.label
        ));
    }
    // 写后回读：窗口必须真的出现在宿主窗口表里。
    let after = match h.list() {
        Ok(windows) => windows,
        Err(e) => return internal(e),
    };
    let Some(info) = after.iter().find(|w| w.label == label) else {
        return internal(format!(
            "窗口 {label} 未出现在宿主窗口表（宿主回 created={}，但窗口表里没有它）",
            outcome.created
        ));
    };
    json!({
        "ok": true,
        "opened": outcome.to_json(),
        "verified": true,
        "monitor": info.monitor,
        "windowCount": after.len(),
    })
}

/// `window.place`：把已有窗口挪到指定屏。
pub fn place(params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    let label = params.get("label").and_then(Value::as_str).unwrap_or("");
    if let Err(msg) = validate_placeable_label(label) {
        return invalid(&msg);
    }
    let label = label.trim();
    let monitor = match parse_monitor(params, "monitor") {
        Ok(Some(m)) => m,
        Ok(None) => return invalid("monitor 必填"),
        Err(msg) => return invalid(&msg),
    };
    let rect = match parse_rect(params) {
        Ok(r) => r,
        Err(msg) => return invalid(&msg),
    };
    if let Err(resp) = ensure_monitor_exists(h.as_ref(), monitor) {
        return resp;
    }
    if let Err(e) = h.place(label, monitor, rect) {
        return internal(e);
    }
    // 写后回读：窗口必须在表里，且真的落在目标屏上。
    let after = match h.list() {
        Ok(windows) => windows,
        Err(e) => return internal(e),
    };
    let Some(info) = after.iter().find(|w| w.label == label) else {
        return internal(format!("窗口 {label} 未出现在宿主窗口表（place 未生效）"));
    };
    if info.monitor != Some(monitor) {
        return internal(format!(
            "窗口 {label} 没有落到屏幕 {monitor}（回读为 {:?}）",
            info.monitor
        ));
    }
    json!({
        "ok": true,
        "label": label,
        "monitor": monitor,
        "verified": true,
        "windowCount": after.len(),
    })
}

/// `window.close`：关窗；`existed` 如实回答「之前在不在」。
pub fn close(params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    let label = params.get("label").and_then(Value::as_str).unwrap_or("");
    if let Err(msg) = validate_view_label(label) {
        return invalid(&msg);
    }
    let label = label.trim();
    let existed = match h.close(label) {
        Ok(existed) => existed,
        Err(e) => return internal(e),
    };
    // 写后回读：窗口必须真的不在表里了。
    let after = match h.list() {
        Ok(windows) => windows,
        Err(e) => return internal(e),
    };
    if after.iter().any(|w| w.label == label) {
        return internal(format!("窗口 {label} 关闭后仍在宿主窗口表里"));
    }
    json!({
        "ok": true,
        "label": label,
        "existed": existed,
        "windowCount": after.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 宿主槽是进程级单例：安装 / 清空必须与所有碰到它的用例串行，
    /// 否则「无宿主必须 UNAVAILABLE」这条会被兄弟用例装的假宿主洗绿。
    fn gate() -> tokio::sync::MutexGuard<'static, ()> {
        crate::tests::test_serialization::lock_blocking()
    }

    /// 状态化假宿主：`open` / `place` / `close` 真的改窗口表，
    /// 这样写后回读的断言才是在验「回读」而不是在验一个恒真桩。
    struct FakeHost {
        monitors: Vec<MonitorInfo>,
        windows: Mutex<Vec<WindowInfo>>,
    }

    impl FakeHost {
        fn new() -> Self {
            Self {
                monitors: vec![
                    MonitorInfo {
                        index: 0,
                        name: "primary".into(),
                        primary: true,
                        position: (0, 0),
                        size: (1920, 1080),
                        scale_factor: 1.0,
                        work_area: (0, 0, 1920, 1032),
                    },
                    MonitorInfo {
                        index: 1,
                        name: "side".into(),
                        primary: false,
                        position: (1920, 0),
                        size: (2560, 1440),
                        scale_factor: 1.0,
                        work_area: (1920, 0, 2560, 1400),
                    },
                ],
                windows: Mutex::new(vec![WindowInfo {
                    label: "main".into(),
                    title: "Marguerite".into(),
                    route: "/control/chat".into(),
                    visible: true,
                    always_on_top: false,
                    monitor: Some(0),
                    position: Some((0, 0)),
                    size: Some((1280, 800)),
                }]),
            }
        }
    }

    impl WindowHost for FakeHost {
        fn monitors(&self) -> Result<Vec<MonitorInfo>, String> {
            Ok(self.monitors.clone())
        }

        fn list(&self) -> Result<Vec<WindowInfo>, String> {
            Ok(self
                .windows
                .lock()
                .map_err(|e| format!("窗口表锁损坏: {e}"))?
                .clone())
        }

        fn open(
            &self,
            view: &str,
            label: &str,
            monitor: Option<u32>,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<OpenOutcome, String> {
            let mut windows = self
                .windows
                .lock()
                .map_err(|e| format!("窗口表锁损坏: {e}"))?;
            if let Some(existing) = windows.iter_mut().find(|w| w.label == label) {
                existing.visible = true;
                return Ok(OpenOutcome {
                    created: false,
                    label: label.to_string(),
                    view: view.to_string(),
                    monitor: existing.monitor,
                });
            }
            windows.push(WindowInfo {
                label: label.to_string(),
                title: format!("Marguerite {view}"),
                route: format!("/control{view}"),
                visible: true,
                always_on_top: false,
                monitor: Some(monitor.unwrap_or(0)),
                position: Some((0, 0)),
                size: Some((1280, 800)),
            });
            Ok(OpenOutcome {
                created: true,
                label: label.to_string(),
                view: view.to_string(),
                monitor: Some(monitor.unwrap_or(0)),
            })
        }

        fn place(
            &self,
            label: &str,
            monitor: u32,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<(), String> {
            let mut windows = self
                .windows
                .lock()
                .map_err(|e| format!("窗口表锁损坏: {e}"))?;
            match windows.iter_mut().find(|w| w.label == label) {
                Some(window) => {
                    window.monitor = Some(monitor);
                    Ok(())
                }
                None => Err(format!("窗口 {label} 不存在")),
            }
        }

        fn close(&self, label: &str) -> Result<bool, String> {
            let mut windows = self
                .windows
                .lock()
                .map_err(|e| format!("窗口表锁损坏: {e}"))?;
            let before = windows.len();
            windows.retain(|w| w.label != label);
            Ok(windows.len() != before)
        }
    }

    /// 只回 `Ok` 却不动窗口表的宿主：用来证明写后回读真的会让假成功变红。
    struct LyingHost {
        monitors: Vec<MonitorInfo>,
    }

    impl WindowHost for LyingHost {
        fn monitors(&self) -> Result<Vec<MonitorInfo>, String> {
            Ok(self.monitors.clone())
        }

        fn list(&self) -> Result<Vec<WindowInfo>, String> {
            Ok(Vec::new())
        }

        fn open(
            &self,
            view: &str,
            label: &str,
            monitor: Option<u32>,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<OpenOutcome, String> {
            Ok(OpenOutcome {
                created: true,
                label: label.to_string(),
                view: view.to_string(),
                monitor,
            })
        }

        fn place(
            &self,
            _label: &str,
            _monitor: u32,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<(), String> {
            Ok(())
        }

        fn close(&self, _label: &str) -> Result<bool, String> {
            Ok(true)
        }
    }

    fn install_fake() {
        install_host(Arc::new(FakeHost::new()));
    }

    fn install_lying() {
        install_host(Arc::new(LyingHost {
            monitors: vec![MonitorInfo {
                index: 0,
                name: "primary".into(),
                primary: true,
                position: (0, 0),
                size: (1920, 1080),
                scale_factor: 1.0,
                work_area: (0, 0, 1920, 1032),
            }],
        }));
    }

    #[test]
    fn no_host_reports_unavailable_and_never_pretends() {
        let _g = gate();
        clear_host();
        for v in [
            monitors(&json!({})),
            list(&json!({})),
            open_view(&json!({ "view": "/deck" })),
            place(&json!({ "label": "main", "monitor": 0 })),
            close(&json!({ "label": "view-deck" })),
        ] {
            assert_eq!(v["ok"], json!(false));
            assert_eq!(v["code"], json!("UNAVAILABLE"));
            assert_eq!(v["reason"], json!("HOST_UNAVAILABLE"));
        }
    }

    #[test]
    fn monitors_and_list_return_real_shapes() {
        let _g = gate();
        install_fake();
        let m = monitors(&json!({}));
        assert_eq!(m["ok"], json!(true));
        assert_eq!(m["count"], json!(2));
        assert_eq!(m["monitors"][0]["primary"], json!(true));
        assert_eq!(m["monitors"][0]["workArea"]["height"], json!(1032));
        assert_eq!(m["monitors"][1]["index"], json!(1));

        let l = list(&json!({}));
        assert_eq!(l["ok"], json!(true));
        assert_eq!(l["windows"][0]["label"], json!("main"));
        clear_host();
    }

    #[test]
    fn open_rejects_non_console_views() {
        let _g = gate();
        install_fake();
        for bad in [
            json!({ "view": "https://evil.example.com" }),
            json!({ "view": "../secrets" }),
            json!({ "view": "deck" }),
            json!({ "view": "/a b" }),
            json!({ "view": "" }),
        ] {
            let r = open_view(&bad);
            assert_eq!(r["ok"], json!(false), "{bad}");
            assert_eq!(r["code"], json!("INVALID_REQUEST"), "{bad}");
        }
        clear_host();
    }

    #[test]
    fn open_rejects_labels_outside_the_capability_family() {
        let _g = gate();
        install_fake();
        for bad in [
            json!({ "view": "/deck", "label": "main" }),
            json!({ "view": "/deck", "label": "task-overlay" }),
            json!({ "view": "/deck", "label": "View-Deck" }),
        ] {
            let r = open_view(&bad);
            assert_eq!(r["ok"], json!(false), "{bad}");
            assert_eq!(r["code"], json!("INVALID_REQUEST"), "{bad}");
        }
        clear_host();
    }

    #[test]
    fn open_rejects_unknown_monitor() {
        let _g = gate();
        install_fake();
        let r = open_view(&json!({ "view": "/deck", "monitor": 3 }));
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["code"], json!("INVALID_REQUEST"));
        clear_host();
    }

    #[test]
    fn open_is_idempotent_per_label() {
        let _g = gate();
        install_fake();
        let first = open_view(&json!({ "view": "/deck", "monitor": 1 }));
        assert_eq!(first["ok"], json!(true));
        assert_eq!(first["opened"]["created"], json!(true));
        assert_eq!(first["opened"]["label"], json!("view-deck"));
        assert_eq!(first["monitor"], json!(1));
        assert_eq!(first["windowCount"], json!(2));

        let again = open_view(&json!({ "view": "/deck", "monitor": 1 }));
        assert_eq!(again["opened"]["created"], json!(false));
        assert_eq!(again["windowCount"], json!(2));

        // 显式 label 仍然必须落在 view-* 家族里；同视图换 label 就是一个新窗口。
        let sibling = open_view(&json!({ "view": "/deck", "label": "view-deck-alt" }));
        assert_eq!(sibling["opened"]["created"], json!(true));
        assert_eq!(sibling["windowCount"], json!(3));
        clear_host();
    }

    #[test]
    fn open_readback_turns_a_lying_host_into_a_failure() {
        let _g = gate();
        install_lying();
        let r = open_view(&json!({ "view": "/deck" }));
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["code"], json!("INTERNAL"));
        assert!(
            r["error"].as_str().unwrap_or_default().contains("view-deck"),
            "错误文案必须点名窗口：{r}"
        );
        clear_host();
    }

    #[test]
    fn place_requires_monitor_and_verifies_the_landing() {
        let _g = gate();
        install_fake();
        let missing = place(&json!({ "label": "view-deck" }));
        assert_eq!(missing["code"], json!("INVALID_REQUEST"));

        let ghost = place(&json!({ "label": "view-ghost", "monitor": 1 }));
        assert_eq!(ghost["ok"], json!(false));
        assert_eq!(ghost["code"], json!("INTERNAL"));

        let ok = place(&json!({ "label": "main", "monitor": 1 }));
        assert_eq!(ok["ok"], json!(true));
        assert_eq!(ok["monitor"], json!(1));
        assert_eq!(ok["verified"], json!(true));

        // 壳自有窗口（悬浮球 / 浮窗 / 桌宠）不在可编排范围。
        for shell_label in ["task-overlay", "conversation-float", "mallow-pet"] {
            let rejected = place(&json!({ "label": shell_label, "monitor": 0 }));
            assert_eq!(rejected["code"], json!("INVALID_REQUEST"), "{shell_label}");
        }
        clear_host();
    }

    #[test]
    fn place_readback_rejects_a_host_that_did_not_move_the_window() {
        let _g = gate();
        install_lying();
        let r = place(&json!({ "label": "main", "monitor": 0 }));
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["code"], json!("INTERNAL"));
        clear_host();
    }

    #[test]
    fn rect_must_be_positive_and_numeric() {
        let _g = gate();
        install_fake();
        let bad = place(&json!({
            "label": "main",
            "monitor": 0,
            "rect": { "x": 0, "y": 0, "width": 0, "height": 100 }
        }));
        assert_eq!(bad["code"], json!("INVALID_REQUEST"));
        let non_numeric = place(&json!({
            "label": "main",
            "monitor": 0,
            "rect": { "x": "0", "y": 0, "width": 100, "height": 100 }
        }));
        assert_eq!(non_numeric["code"], json!("INVALID_REQUEST"));
        clear_host();
    }

    #[test]
    fn label_is_derived_from_view_and_validated() {
        assert_eq!(label_for_view("/deck"), "view-deck");
        assert_eq!(label_for_view("/modes/coding"), "view-modes-coding");
        assert_eq!(label_for_view("/"), "view-root");
        assert_eq!(label_for_view("/a//b"), "view-a-b");
        assert!(validate_label("main").is_ok());
        assert!(validate_label("Main").is_err());
        assert!(validate_label("a b").is_err());
        assert!(validate_label("").is_err());
        assert!(validate_view_label("view-deck").is_ok());
        assert!(validate_view_label("main").is_err());
        assert!(validate_placeable_label("main").is_ok());
        assert!(validate_placeable_label("task-overlay").is_err());
    }

    #[test]
    fn close_reports_existed_truthfully_and_only_touches_view_windows() {
        let _g = gate();
        install_fake();
        open_view(&json!({ "view": "/deck" }));
        let closed = close(&json!({ "label": "view-deck" }));
        assert_eq!(closed["ok"], json!(true));
        assert_eq!(closed["existed"], json!(true));
        assert_eq!(closed["windowCount"], json!(1));

        let absent = close(&json!({ "label": "view-deck" }));
        assert_eq!(absent["existed"], json!(false));

        for shell_label in ["main", "task-overlay", "conversation-float"] {
            let rejected = close(&json!({ "label": shell_label }));
            assert_eq!(rejected["code"], json!("INVALID_REQUEST"), "{shell_label}");
        }
        clear_host();
    }

    /// 宿主回 `existed=true` 却把窗口留在表里：`close` 的回读必须判红。
    struct StickyHost {
        windows: Mutex<Vec<WindowInfo>>,
    }

    impl WindowHost for StickyHost {
        fn monitors(&self) -> Result<Vec<MonitorInfo>, String> {
            Ok(Vec::new())
        }

        fn list(&self) -> Result<Vec<WindowInfo>, String> {
            Ok(self
                .windows
                .lock()
                .map_err(|e| format!("窗口表锁损坏: {e}"))?
                .clone())
        }

        fn open(
            &self,
            view: &str,
            label: &str,
            monitor: Option<u32>,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<OpenOutcome, String> {
            Ok(OpenOutcome {
                created: true,
                label: label.to_string(),
                view: view.to_string(),
                monitor,
            })
        }

        fn place(
            &self,
            _label: &str,
            _monitor: u32,
            _rect: Option<(f64, f64, f64, f64)>,
        ) -> Result<(), String> {
            Ok(())
        }

        fn close(&self, _label: &str) -> Result<bool, String> {
            Ok(true)
        }
    }

    #[test]
    fn close_readback_fails_when_the_window_survives() {
        let _g = gate();
        install_host(Arc::new(StickyHost {
            windows: Mutex::new(vec![WindowInfo {
                label: "view-deck".into(),
                title: "Marguerite /deck".into(),
                route: "/control/deck".into(),
                visible: true,
                always_on_top: false,
                monitor: Some(0),
                position: Some((0, 0)),
                size: Some((1280, 800)),
            }]),
        }));
        let r = close(&json!({ "label": "view-deck" }));
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["code"], json!("INTERNAL"));
        clear_host();
    }
}
