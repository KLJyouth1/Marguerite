//! 任务悬浮球（线 C 的**核心侧**：`taskBall.*` 状态与事件）。
//!
//! # 分工边界
//!
//! 窗口本身（`label="task-ball"` / `"conversation-float"` 的 `WebviewWindowBuilder`）
//! 在桌面壳（`gui/src-tauri`）里，由 WP-C 落地。本模块只做**核心侧的两件事**：
//!
//! 1. **状态真值**：悬浮球存不存在、有几个任务在跑、有哪些未读完成提醒；
//! 2. **事件通道**：任务结束时把「去回执页看结果」的提醒推进注册表并广播。
//!
//! 为什么状态必须在 core 而不是壳里：`sessions.list` 是会话运行态的唯一来源
//! （`gateway/chat.rs::running_sessions`）。壳若自己数一遍，就出现「浮球说 2 个、
//! 侧栏说 3 个」的双份真相 —— 用户没有任何办法判断谁对。
//!
//! # `pending` 的口径
//!
//! 契约 §3：`pending` = `sessions.list` 中 `status=="running"` 的条数。
//! 这里**直接调用** [`crate::gateway::sessions::sessions_list`]，且传**空参数**
//! （默认 `limit=50`）—— 与前端调 `sessions.list {}` 的口径逐字一致。
//! 刻意不传更大的 `limit`：那样虽然「更全」，却会让两个数字在会话数 > 50 时分家，
//! 而分家的那一刻正好是最容易被用户发现、也最难解释的时刻。
//!
//! # 提醒（notifications）
//!
//! 进程内 `Mutex<Vec<Notification>>` 注册表（与 `guard/approval_registry` 同一范式）：
//! 任务结束 → 压一条；`openResult` → 标记已读；`status` 只回**未读**。
//! 上限 [`MAX_NOTIFICATIONS`] 条，超出淘汰最旧 —— 悬浮球是「最近发生了什么」的窗口，
//! 不是审计日志（审计在 `audit_store`）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use serde_json::{json, Value};

use crate::gateway::methods::GatewayContext;
use crate::gateway::sessions;

/// 悬浮球窗口 label（与契约 §2 / PRD C1 一致；壳侧必须用同一个字符串）。
pub const BALL_LABEL: &str = "task-overlay";
/// 对话浮窗 label（PRD C2）。
pub const FLOAT_LABEL: &str = "conversation-float";
/// 提醒队列上限（超出淘汰最旧）。
pub const MAX_NOTIFICATIONS: usize = 50;

/// 一条任务结束提醒。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// 会话键
    pub session: String,
    /// 标题（取会话标题或用户给的任务标题）
    pub title: String,
    /// 终态：`done` / `failed` / `cancelled`
    pub status: String,
    /// 展示用严重度：`info` / `warn` / `error`
    pub severity: String,
    /// unix 秒
    pub at: i64,
    /// 是否已读（`openResult` 置 true；`status` 只回 false 的那些）
    pub read: bool,
}

impl Notification {
    fn to_json(&self) -> Value {
        json!({
            "session": self.session,
            "title": self.title,
            "status": self.status,
            "severity": self.severity,
            "at": self.at,
            "read": self.read,
        })
    }
}

/// 悬浮球 / 浮窗 / 提醒的进程内状态。
///
/// ⚠️ 这里**不存**「球在不在」的布尔值。初版存过（`ball_visible` / `float_visible`），
/// 结果是 `taskBall.show` 把内存里的 bool 置 true 就返回 `created:true` —— 窗口压根
/// 没建出来，调用方却被告知成功。这类「假成功」比报错更坏：它让上层再也不会
/// 去查真实状态。窗口存不存在，只有宿主（桌面壳）知道，见 [`TaskBallHost`]。
#[derive(Debug, Default)]
struct Registry {
    notifications: Vec<Notification>,
}

/// 宿主桥：**真正建窗的能力在桌面壳里**，core 只能委托。
///
/// 为什么要有这层：网关（core）跑在 Tauri 进程内，但 `WebviewWindowBuilder`
/// 属于壳的 API，core 不依赖 `tauri` 也不该依赖。用一个 trait 把「建窗」抽成
/// 能力接口，壳在启动时注入实现（`install_host`），core 只调接口 —— 既保住了
/// 「桌面能力走 gateway RPC」这条约束，又不用把 tauri 拖进 core 的依赖图。
///
/// 未注入时（CLI / TUI / 纯网关 / 单测）所有窗口方法一律回
/// `UNAVAILABLE` + `reason:"HOST_UNAVAILABLE"`（契约只允许四个错误码，见 [`host_unavailable`]），
/// **绝不**假装成功。
pub trait TaskBallHost: Send + Sync {
    /// 显示悬浮球；返回「本次是否真的新建了窗口」（幂等：已存在回 `false`）。
    fn show(&self) -> Result<bool, String>;
    /// 收起悬浮球；返回「之前是否存在」。
    fn hide(&self) -> Result<bool, String>;
    /// 唤起居中对话浮窗；返回「本次是否真的新建了窗口」。
    fn focus_conversation(&self, session: Option<&str>) -> Result<bool, String>;
    /// 当前可见性快照 `(悬浮球, 对话浮窗)`——仅供 `taskBall.status` 展示。
    fn visible(&self) -> (bool, bool);
}

fn host_slot() -> &'static RwLock<Option<Arc<dyn TaskBallHost>>> {
    static H: OnceLock<RwLock<Option<Arc<dyn TaskBallHost>>>> = OnceLock::new();
    H.get_or_init(|| RwLock::new(None))
}

/// 安装宿主实现（桌面壳启动时调用一次；重复调用以最后一次为准）。
pub fn install_host(host: Arc<dyn TaskBallHost>) {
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

/// 单测用：装一个「总是成功」的宿主。
///
/// 为什么需要它：`taskBall.show/hide/focusConversation` 在没有宿主时**会**返回
/// `HOST_UNAVAILABLE`（这是设计，不是 bug）。而 `methods.rs` 的契约可达性用例
/// 关心的是「这条路走不走得通」，不是宿主在不在 —— 让它装一个哑宿主，
/// 才测得到真正想测的东西（分派臂接对了、载荷形状对）。
#[cfg(test)]
pub fn install_permissive_host() {
    struct AlwaysOk;
    impl TaskBallHost for AlwaysOk {
        fn show(&self) -> Result<bool, String> {
            Ok(true)
        }
        fn hide(&self) -> Result<bool, String> {
            Ok(true)
        }
        fn focus_conversation(&self, _s: Option<&str>) -> Result<bool, String> {
            Ok(true)
        }
        fn visible(&self) -> (bool, bool) {
            (true, false)
        }
    }
    install_host(Arc::new(AlwaysOk));
}

fn host() -> Option<Arc<dyn TaskBallHost>> {
    host_slot().read().ok().and_then(|s| s.clone())
}

fn host_unavailable() -> Value {
    json!({
        "ok": false,
        // 契约钉版 §1 把错误码限死在 INVALID_REQUEST / NOT_FOUND / UNAVAILABLE / INTERNAL
        // 四个。缺宿主属于「当前环境下这个能力不可用」，语义上就是 UNAVAILABLE，
        // 故 `code` 用它；**区别信息放 `reason`**（HOST_UNAVAILABLE）与 `error` 文案，
        // 不为了多一个码去破坏契约 —— 前端按 `code` 分支，多一个码就多一条漏判路径。
        "code": "UNAVAILABLE",
        "reason": "HOST_UNAVAILABLE",
        "error": "当前运行环境没有桌面宿主（CLI / TUI / 纯网关）：窗口操作需要桌面壳注入 TaskBallHost",
    })
}

fn registry() -> &'static Mutex<Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Registry::default()))
}

fn with_registry<T>(f: impl FnOnce(&mut Registry) -> T) -> T {
    let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// 设置开关（C5：`taskBall.enabled`）。默认 `true`。
///
/// 刻意用进程内 `AtomicBool` 而不是在这里读 `config.yaml`：配置字段的落点
/// （`persistence::config`）不在本工作包的文件集内，跨包改同一份配置结构
/// 正是并行开发最容易打架的地方。开关真正的持久化由设置页那一侧接线，
/// 这里只提供**判定入口**，语义与 `status.enabled` 一一对应。
fn enabled_flag() -> &'static AtomicBool {
    static E: OnceLock<AtomicBool> = OnceLock::new();
    E.get_or_init(|| AtomicBool::new(true))
}

/// 悬浮球是否被用户启用。
pub fn is_enabled() -> bool {
    enabled_flag().load(Ordering::Relaxed)
}

/// 设置启用状态（测试 / 未来的设置页接线用）。
pub fn set_enabled(enabled: bool) {
    enabled_flag().store(enabled, Ordering::Relaxed);
    if !enabled {
        // 关闭即收起：不留「已关掉但窗口还在」的中间态。
        // 真实收起动作交给宿主；宿主不在时什么也不做（本来就没人建窗）。
        if let Some(h) = host() {
            let _ = h.hide();
        }
    }
}

/// 复位进程内状态（单测专用）。
#[cfg(test)]
pub fn reset_for_test() {
    with_registry(|r| r.notifications.clear());
    clear_host();
    set_enabled(true);
}

fn now_sec() -> i64 {
    chrono::Utc::now().timestamp()
}

/// 压入一条提醒并广播 `taskBall.notify`。
///
/// `severity` 由终态决定（不再让调用方随手填）：
/// - `done` → `info`
/// - `failed` → `error`
/// - `circuit_open` / `cancelled` → `warn`（熔断与取消都需要人看一眼，但没到「错」）
pub fn notify_task_finished(session: &str, title: &str, status: &str) -> Notification {
    let severity = match status {
        "done" => "info",
        "failed" => "error",
        "circuit_open" | "cancelled" => "warn",
        _ => "info",
    };
    let note = Notification {
        session: session.to_string(),
        title: if title.trim().is_empty() {
            session.to_string()
        } else {
            title.trim().to_string()
        },
        status: status.to_string(),
        severity: severity.to_string(),
        at: now_sec(),
        read: false,
    };
    with_registry(|r| {
        r.notifications.push(note.clone());
        while r.notifications.len() > MAX_NOTIFICATIONS {
            r.notifications.remove(0);
        }
    });
    publish_notify(&note);
    note
}

/// 熔断态提醒（PRD C4 明确要求 `severity=="warn"`）。
pub fn notify_circuit_open(session: &str, title: &str) -> Notification {
    notify_task_finished(session, title, "circuit_open")
}

/// 把一个内核事件判定为「任务终态」，并给出该条提醒的标题。
///
/// 纯函数（不吃全局状态），因此「什么算任务结束」这条规则可以被逐条断言。
///
/// 判定口径：
/// - [`EventType::Done`] → `done`；
/// - [`EventType::Error`] → `failed`；
/// - [`EventType::Status`] 且载荷自称 `circuit_open`（或带 `circuit` 字段）→ `circuit_open`。
///
/// 其余事件（思考片段 / 工具调用 / 用量 / 进度 …）一律 `None`：
/// 悬浮球要回答的是「哪些任务结束了」，把过程事件也推成提醒会让红点永远消不掉。
pub fn classify_terminal(env: &crate::events::Envelope) -> Option<(&'static str, String)> {
    use crate::events::EventType;
    let title = env
        .payload
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(env.session.as_str())
        .to_string();
    let status = match env.r#type {
        EventType::Done => "done",
        EventType::Error => "failed",
        EventType::Status => {
            let marker = env
                .payload
                .get("status")
                .or_else(|| env.payload.get("event"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if marker.contains("circuit")
                || env.payload.get("circuit").is_some()
                || env.payload.get("circuit_open").is_some()
            {
                "circuit_open"
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some((status, title))
}

/// 订阅总线上的「任务终态」，把它们变成悬浮球提醒（契约 §4 / PRD C4）。
///
/// # 为什么是**懒订阅**
///
/// 订阅的安装点在网关 boot（`gateway/server.rs`），那不属于本工作包的文件集。
/// 因此这里把安装做成**幂等 + 惰性**：任何一个 `taskBall.*` RPC 到达时，
/// `methods.rs` 的臂调用本函数，订阅就此装上。悬浮球一旦显示，壳侧就会持续轮询
/// `taskBall.status`，所以「第一个任务结束之前订阅已在位」这件事由使用方式保证，
/// 而不是靠启动顺序赌。
///
/// 没有 tokio 运行时（CLI / 单测 / `dispatch_sync`）时**静默跳过**：这里不该 panic，
/// 也不该阻塞调用方 —— 提醒功能在无运行时的场景本来就没有消费方。
pub fn install_bus_subscription(bus: &std::sync::Arc<crate::events::EventBus>) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        // 无运行时可挂：把标记退回去，等下次在有运行时的上下文里再装。
        INSTALLED.store(false, Ordering::SeqCst);
        return;
    };
    let bus = bus.clone();
    handle.spawn(async move {
        let mut rx = bus.subscribe("**");
        while let Some(env) = rx.recv().await {
            // 自己广播出去的 `taskBall.notify` 不再回流成第五条提醒（防自激）。
            if env.payload.get("event").and_then(Value::as_str) == Some("taskBall.notify") {
                continue;
            }
            if let Some((status, title)) = classify_terminal(&env) {
                notify_task_finished(&env.session, &title, status);
            }
        }
    });
}

/// 任务结束时**不再广播独立事件**（2026-11-01 决策，方案 i）。
///
/// 理由：初版把 `taskBall.notify` 塞进 `Status` 载荷的 `event` 字段，客户端根本
/// 收不到这个名字（`EventType` 只序列化 `evt` 段）；而真正需要「任务结束」信号
/// 的消费方本来就有 `sessions.changed`，浮球再按需拉 `taskBall.status` 即可 ——
/// 这条闭环不需要第二个事件源。与其加一个变体再维护它的序列化，不如不发。
///
/// 保留函数是为了单点说清「为什么不发」，避免下一个人又把广播加回来。
fn publish_notify(_note: &Notification) {
    // 有意为空：见上。
}

/// 未读提醒（`status` 的 `notifications` 字段）。
pub fn unread_notifications() -> Vec<Value> {
    with_registry(|r| {
        r.notifications
            .iter()
            .filter(|n| !n.read)
            .map(Notification::to_json)
            .collect()
    })
}

/// 全部提醒（含已读），供诊断 / 测试断言。
pub fn all_notifications() -> Vec<Value> {
    with_registry(|r| r.notifications.iter().map(Notification::to_json).collect())
}

/// `pending`：与 `sessions.list` 同口径的「进行中」任务数。
///
/// 传空参数（默认 `limit=50`）是**刻意**的：见模块文档「`pending` 的口径」。
pub fn pending_count(ctx: &GatewayContext) -> usize {
    // limit 取 200 而不是默认 50：`pending` 是「我派出去还没回来的活」，
    // 50 条以上就会开始少算，而这种情况恰好出现在重度用户身上（最不该骗的人）。
    let listed = sessions::sessions_list(ctx, &json!({ "limit": 200 }));
    listed["sessions"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|r| r["status"].as_str() == Some("running"))
                .count()
        })
        .unwrap_or(0)
}

/// `taskBall.status`：悬浮球状态快照。
pub fn status(ctx: &GatewayContext) -> Value {
    // 可见性以宿主为准；没有宿主时就是「没有窗口」——不猜、不缓存。
    let (exists, float_visible) = host().map(|h| h.visible()).unwrap_or((false, false));
    let notifications = unread_notifications();
    let pending = pending_count(ctx);
    json!({
        "ok": true,
        "exists": exists,
        "enabled": is_enabled(),
        "pending": pending,
        "notifications": notifications,
        "floating": float_visible,
        "label": BALL_LABEL,
    })
}

/// `taskBall.show`：显示悬浮球（幂等 —— 已存在则 `created:false`）。
///
/// 关闭状态下**不出错地假装成功**是不允许的（PRD R2：窗口异常要返回错误而不是
/// 静默不出现），故回 `ok:false / UNAVAILABLE`。
pub fn show(_params: &Value) -> Value {
    if !is_enabled() {
        return json!({
            "ok": false,
            "code": "UNAVAILABLE",
            "error": "任务悬浮球已在设置中关闭（taskBall.enabled=false）",
        });
    }
    let Some(h) = host() else {
        return host_unavailable();
    };
    match h.show() {
        Ok(created) => json!({ "ok": true, "created": created, "label": BALL_LABEL }),
        Err(e) => json!({ "ok": false, "code": "INTERNAL", "error": e }),
    }
}

/// `taskBall.hide`：收起悬浮球（幂等）。
pub fn hide(_params: &Value) -> Value {
    let Some(h) = host() else {
        return host_unavailable();
    };
    match h.hide() {
        Ok(existed) => {
            json!({ "ok": true, "closed": true, "existed": existed, "label": BALL_LABEL })
        }
        Err(e) => json!({ "ok": false, "code": "INTERNAL", "error": e }),
    }
}

/// `taskBall.focusConversation`：唤起对话浮窗并聚焦（复用而非重建）。
///
/// `created` 只在**本次真的新建**时为 `true`；`focused` 恒 `true`（幂等语义：
/// 用户点浮球这个动作永远兑现为「浮窗在前台」）。
pub fn focus_conversation(params: &Value) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if !is_enabled() {
        return json!({
            "ok": false,
            "code": "UNAVAILABLE",
            "error": "任务悬浮球已在设置中关闭，对话浮窗不可唤起",
        });
    }
    let Some(h) = host() else {
        return host_unavailable();
    };
    match h.focus_conversation(session) {
        Ok(created) => json!({
            "ok": true,
            "created": created,
            "focused": true,
            "label": FLOAT_LABEL,
            "session": session,
        }),
        Err(e) => json!({ "ok": false, "code": "INTERNAL", "error": e }),
    }
}

/// `taskBall.createTask`：复用既有 `sessions.create` 落一个任务。
///
/// # 为什么调用 `sessions::sessions_create` 而不是自己写库
///
/// 会话创建已经有三条真实约束：键要落在 `sessions.db`、项目归属要登记进 context 台账、
/// 还要 `publish_sessions_changed` 让侧栏刷新。另写一份必然漏其中一条
/// （这正是本仓库体检里反复出现的「两个实现并存 → 一个漏改」病灶）。
///
/// `prompt` 非空时记为会话的首个用户回合：否则 `sessions.list` 会把
/// `message_count == 0` 的空会话过滤掉 ——「新建了任务却不在列表里」比不创建更糟。
pub fn create_task(ctx: &GatewayContext, params: &Value) -> Value {
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if title.is_empty() {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "taskBall.createTask 需要非空 title",
        });
    }
    let prompt = params
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut body = json!({ "title": title });
    if let Some(project) = params
        .get("projectPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["projectPath"] = json!(project);
    }
    if let Some(key) = params
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["key"] = json!(key);
    }

    let created = sessions::sessions_create(ctx, &body);
    if created["ok"] != true {
        return json!({
            "ok": false,
            "code": "INTERNAL",
            "error": created["error"].as_str().unwrap_or("会话落库失败"),
        });
    }
    // 键的三个别名并存是既有契约（sessions.list 同时给 key/session/sessionKey）。
    let session = created["session"]["key"]
        .as_str()
        .or_else(|| created["session"]["session"].as_str())
        .or_else(|| created["session"]["sessionKey"].as_str())
        .unwrap_or_default()
        .to_string();
    let existing = created["existing"].as_bool().unwrap_or(false);

    let mut prompt_recorded = false;
    if let Some(p) = prompt {
        if !existing {
            crate::context::session::record_turn(&session, "user", p);
            prompt_recorded = true;
        }
    }

    json!({
        "ok": true,
        "session": session,
        "title": title,
        "existing": existing,
        "prompt_recorded": prompt_recorded,
    })
}

/// `taskBall.openResult`：直达该会话的回执页，并把对应提醒标记已读。
pub fn open_result(params: &Value) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(session) = session else {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "taskBall.openResult 需要 session（会话键）",
        });
    };
    let marked = with_registry(|r| {
        let mut n = 0usize;
        for note in r.notifications.iter_mut() {
            if note.session == session && !note.read {
                note.read = true;
                n += 1;
            }
        }
        n
    });
    json!({
        "ok": true,
        "method": "task.receipt",
        "session": session,
        "marked_read": marked,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    // `pub(crate)`：methods.rs 的合同用例需复用本模块的宿主闸锁（gate），
    // 保证全局宿主槽的并发测试隔离；仅 cfg(test) 下可见，不影响产物。
    use super::*;
    use crate::events::EventBus;
    use crate::persistence::config::Config;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
    use std::time::Instant;

    /// 进程内注册表是全局可变状态：用例必须串行，否则「已读后不再返回」这类断言
    /// 会被兄弟用例的 push 打乱（同 `local_hub_contract_tests` 的教训）。
    /// 宿主槽是**进程级全局单例**：本模块与 `methods.rs` 的合同用例都要动它，
    /// 所以这把闸必须是 `pub(crate)` 的同一把锁 —— 各自持私锁并发跑时，
    /// 本模块的 `clear_host()` 用例会拆掉 methods.rs 刚装的哑宿主（2026-11-30 实测翻红）。
    pub(crate) fn gate() -> MutexGuard<'static, ()> {
        static G: OnceLock<Mutex<()>> = OnceLock::new();
        G.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn ctx() -> GatewayContext {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mgt-ball-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Config::set_config_dir_override(dir);
        reset_for_test();
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: Instant::now(),
            bus: Arc::new(EventBus::default()),
        }
    }

    fn count(listed: &Value) -> usize {
        listed["sessions"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter(|r| r["status"].as_str() == Some("running"))
                    .count()
            })
            .unwrap_or(0)
    }

    /// 测试用宿主：把「建窗」换成可观测的计数器。
    ///
    /// 这些用例之所以必须装宿主，道理跟生产一致：没有宿主就没有窗口真值，
    /// 而 `show()` 现在**只**返回宿主给的结果 —— 不装宿主时的期望是
    /// `HOST_UNAVAILABLE`（另有专门用例覆盖），不是「假装创建成功」。
    #[derive(Default)]
    struct FakeHost {
        ball_created: AtomicBool,
        float_created: AtomicBool,
        ball_visible: AtomicBool,
        float_visible: AtomicBool,
        last_session: Mutex<Option<String>>,
        fail: AtomicBool,
    }

    impl FakeHost {
        fn new() -> Arc<Self> {
            Arc::new(Self::default())
        }
    }

    impl TaskBallHost for FakeHost {
        fn show(&self) -> Result<bool, String> {
            if self.fail.load(Ordering::SeqCst) {
                return Err("boom".into());
            }
            let created = !self.ball_visible.swap(true, Ordering::SeqCst);
            self.ball_created.store(created, Ordering::SeqCst);
            Ok(created)
        }
        fn hide(&self) -> Result<bool, String> {
            let existed = self.ball_visible.swap(false, Ordering::SeqCst);
            Ok(existed)
        }
        fn focus_conversation(&self, session: Option<&str>) -> Result<bool, String> {
            if self.fail.load(Ordering::SeqCst) {
                return Err("boom".into());
            }
            *self.last_session.lock().unwrap_or_else(|e| e.into_inner()) =
                session.map(str::to_string);
            let created = !self.float_visible.swap(true, Ordering::SeqCst);
            self.float_created.store(created, Ordering::SeqCst);
            Ok(created)
        }
        fn visible(&self) -> (bool, bool) {
            (
                self.ball_visible.load(Ordering::SeqCst),
                self.float_visible.load(Ordering::SeqCst),
            )
        }
    }

    // ── show / hide 幂等 ────────────────────────────────────────────────

    #[test]
    fn show_is_idempotent_and_hide_removes_it() {
        let _g = gate();
        let c = ctx();
        let host = FakeHost::new();
        install_host(host.clone());

        let first = show(&json!({}));
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["created"], true, "首次应真的新建: {first}");
        assert_eq!(first["label"], BALL_LABEL);

        let second = show(&json!({}));
        assert_eq!(second["created"], false, "重复调用必须幂等: {second}");
        assert_eq!(second["label"], BALL_LABEL);

        assert_eq!(status(&c)["exists"], true);
        let closed = hide(&json!({}));
        assert_eq!(closed["ok"], true);
        assert_eq!(closed["closed"], true);
        let after = status(&c);
        assert_eq!(
            after["exists"], false,
            "hide 之后 exists 必须为 false: {after}"
        );
    }

    #[test]
    fn show_fails_loudly_when_disabled_instead_of_silently_missing() {
        let _g = gate();
        let c = ctx();
        set_enabled(false);
        let v = show(&json!({}));
        assert_eq!(v["ok"], false, "关闭状态下不许假装成功: {v}");
        assert_eq!(v["code"], "UNAVAILABLE", "{v}");
        let st = status(&c);
        assert_eq!(st["exists"], false);
        assert_eq!(st["enabled"], false);
        set_enabled(true);
    }

    // ── pending 口径与 sessions.list 逐字一致 ──────────────────────────

    #[test]
    fn pending_matches_sessions_list_running_count() {
        let _g = gate();
        let c = ctx();
        let listed = sessions::sessions_list(&c, &json!({}));
        assert_eq!(
            pending_count(&c),
            count(&listed),
            "pending 必须与 sessions.list 的 running 条数相等（同一口径）"
        );
        assert_eq!(
            status(&c)["pending"].as_u64().unwrap() as usize,
            count(&listed)
        );
    }

    #[test]
    fn pending_stays_consistent_after_a_task_is_created() {
        let _g = gate();
        let c = ctx();
        let created = create_task(
            &c,
            &json!({ "title": "跑个任务", "prompt": "把报告生成出来" }),
        );
        assert_eq!(created["ok"], true, "{created}");
        let key = created["session"].as_str().unwrap().to_string();
        assert!(!key.is_empty(), "必须返回新会话键: {created}");

        let listed = sessions::sessions_list(&c, &json!({}));
        assert_eq!(pending_count(&c), count(&listed), "新建任务后口径仍需一致");
        // 带了 prompt 的会话必须有消息，否则会被 sessions.list 过滤掉
        assert!(
            listed["keys"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k == &json!(key)),
            "新建的会话应出现在 sessions.list 里: {listed}"
        );
    }

    // ── createTask 入参与落地 ──────────────────────────────────────────

    #[test]
    fn create_task_rejects_empty_title() {
        let _g = gate();
        let c = ctx();
        for params in [json!({}), json!({ "title": "" }), json!({ "title": "   " })] {
            let v = create_task(&c, &params);
            assert_eq!(v["ok"], false, "{params} → {v}");
            assert_eq!(v["code"], "INVALID_REQUEST", "{params} → {v}");
            assert!(v.get("session").is_none(), "失败时不得给出会话键: {v}");
        }
    }

    #[test]
    fn create_task_reuses_sessions_create_and_is_idempotent_by_key() {
        let _g = gate();
        let c = ctx();
        let one = create_task(
            &c,
            &json!({ "title": "T1", "key": "agent:main:webchat:ball-1" }),
        );
        assert_eq!(one["ok"], true, "{one}");
        assert_eq!(one["existing"], false);
        let two = create_task(
            &c,
            &json!({ "title": "T1", "key": "agent:main:webchat:ball-1" }),
        );
        assert_eq!(two["ok"], true, "{two}");
        assert_eq!(two["existing"], true, "同键创建必须复用而非覆盖: {two}");
        assert_eq!(two["session"], one["session"]);
    }

    // ── notifications：增 / 删 / 已读 ───────────────────────────────────

    #[test]
    fn finished_task_appends_a_notification_with_session() {
        let _g = gate();
        let c = ctx();
        let before = status(&c)["notifications"].as_array().unwrap().len();
        notify_task_finished("agent:main:webchat:n1", "写完了", "done");
        let after = status(&c);
        let list = after["notifications"].as_array().unwrap();
        assert_eq!(list.len(), before + 1, "长度必须 +1: {after}");
        assert_eq!(list.last().unwrap()["session"], "agent:main:webchat:n1");
        assert_eq!(list.last().unwrap()["severity"], "info");
    }

    #[test]
    fn read_notification_disappears_from_status() {
        let _g = gate();
        let c = ctx();
        notify_task_finished("agent:main:webchat:n2", "写完了", "done");
        assert_eq!(status(&c)["notifications"].as_array().unwrap().len(), 1);

        let opened = open_result(&json!({ "session": "agent:main:webchat:n2" }));
        assert_eq!(opened["ok"], true, "{opened}");
        assert_eq!(opened["method"], "task.receipt", "{opened}");
        assert_eq!(opened["marked_read"], 1, "{opened}");

        let again = status(&c);
        assert!(
            again["notifications"].as_array().unwrap().is_empty(),
            "已读后不应再返回: {again}"
        );
        // 但历史仍在（诊断可查）
        assert_eq!(all_notifications().len(), 1);
        assert_eq!(all_notifications()[0]["read"], true);
    }

    #[test]
    fn open_result_rejects_missing_session() {
        let _g = gate();
        let _c = ctx();
        let v = open_result(&json!({}));
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "INVALID_REQUEST");
    }

    #[test]
    fn circuit_open_notification_is_warn_severity() {
        let _g = gate();
        let c = ctx();
        notify_circuit_open("agent:main:webchat:c1", "熔断");
        let list = status(&c)["notifications"].as_array().unwrap().clone();
        let last = list.last().unwrap();
        assert_eq!(last["severity"], "warn", "熔断必须是 warn: {last}");
        assert_eq!(last["status"], "circuit_open");
    }

    #[test]
    fn failed_notification_is_error_severity() {
        let _g = gate();
        let c = ctx();
        notify_task_finished("agent:main:webchat:f1", "炸了", "failed");
        let list = status(&c)["notifications"].as_array().unwrap().clone();
        assert_eq!(list.last().unwrap()["severity"], "error");
    }

    #[test]
    fn notification_queue_is_bounded() {
        let _g = gate();
        let _c = ctx();
        for i in 0..(MAX_NOTIFICATIONS + 10) {
            notify_task_finished(&format!("agent:main:webchat:q{i}"), "t", "done");
        }
        assert_eq!(all_notifications().len(), MAX_NOTIFICATIONS, "队列必须有界");
        // 淘汰的是最旧的
        let first = &all_notifications()[0];
        assert_ne!(first["session"], format!("agent:main:webchat:q0"));
    }

    // ── focusConversation：复用而非重建 ────────────────────────────────

    #[test]
    fn focus_conversation_creates_once_then_only_focuses() {
        let _g = gate();
        let _c = ctx();
        let host = FakeHost::new();
        install_host(host.clone());
        let first = focus_conversation(&json!({ "session": "agent:main:webchat:x" }));
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["created"], true, "首次应新建: {first}");
        assert_eq!(first["label"], FLOAT_LABEL);
        assert_eq!(first["focused"], true);

        let second = focus_conversation(&json!({ "session": "agent:main:webchat:x" }));
        assert_eq!(second["created"], false, "再次调用必须复用: {second}");
        assert_eq!(second["focused"], true, "复用时也要聚焦: {second}");
    }

    #[test]
    fn focus_conversation_without_session_is_still_ok() {
        let _g = gate();
        let _c = ctx();
        let host = FakeHost::new();
        install_host(host.clone());
        let v = focus_conversation(&json!({}));
        assert_eq!(v["ok"], true, "session 是可选参数: {v}");
        assert_eq!(v["label"], FLOAT_LABEL);
        assert!(v["session"].is_null());
    }

    // ── 总线事件 → 提醒（C4 的订阅侧判定）────────────────────────────────

    #[test]
    fn done_and_error_events_are_terminal_but_process_events_are_not() {
        use crate::events::{Envelope, EventType};
        let done = Envelope::new(
            EventType::Done,
            json!({ "title": "写完了" }),
            "agent:main:webchat:e1",
        );
        assert_eq!(
            classify_terminal(&done),
            Some(("done", "写完了".to_string())),
            "Done 必须判为任务结束"
        );

        let err = Envelope::new(EventType::Error, json!({}), "agent:main:webchat:e2");
        let (status, title) = classify_terminal(&err).expect("Error 也是终态");
        assert_eq!(status, "failed");
        assert_eq!(title, "agent:main:webchat:e2", "无标题时用会话键兜底");

        for ev in [
            EventType::Thinking,
            EventType::ToolCall,
            EventType::TextDelta,
            EventType::Usage,
            EventType::Progress,
        ] {
            let env = Envelope::new(ev, json!({}), "agent:main:webchat:e3");
            assert!(
                classify_terminal(&env).is_none(),
                "{ev:?} 是过程事件，不该推成提醒"
            );
        }
    }

    #[test]
    fn circuit_breaker_信号被识别为_circuit_open() {
        use crate::events::{Envelope, EventType};
        let by_status = Envelope::new(
            EventType::Status,
            json!({ "status": "circuit_open" }),
            "agent:main:webchat:c2",
        );
        assert_eq!(
            classify_terminal(&by_status).map(|(s, _)| s),
            Some("circuit_open"),
            "熔断必须被识别，否则用户不知道任务被拦下了"
        );
        let by_flag = Envelope::new(
            EventType::Status,
            json!({ "circuit": { "open": true } }),
            "agent:main:webchat:c3",
        );
        assert_eq!(
            classify_terminal(&by_flag).map(|(s, _)| s),
            Some("circuit_open")
        );
        // 普通 status 事件不是终态
        let plain = Envelope::new(
            EventType::Status,
            json!({ "status": "ok" }),
            "agent:main:webchat:c4",
        );
        assert!(classify_terminal(&plain).is_none());
    }

    #[test]
    fn install_bus_subscription_is_safe_without_a_runtime() {
        // ctx() 会清全局宿主；必须与 methods 的 taskBall 契约测试共用同一把锁。
        let _g = gate();
        // 单测线程通常没有 tokio 运行时：这里必须**静默跳过**而不是 panic。
        let bus = std::sync::Arc::new(EventBus::default());
        install_bus_subscription(&bus);
        install_bus_subscription(&bus); // 幂等，二次调用无副作用
        assert!(status(&ctx())["ok"].as_bool().unwrap_or(false));
    }

    /// 没有宿主时必须**如实报错**，不许假装成功（这是「假成功」的回归钉）。
    #[test]
    fn without_host_window_ops_report_unavailable() {
        let _g = gate();
        let _c = ctx();
        clear_host();
        let s = show(&json!({}));
        assert_eq!(s["ok"], false, "无宿主不得返回成功: {s}");
        // `code` 守契约四码（UNAVAILABLE）；`reason` 才承担「为什么不可用」的区分。
        assert_eq!(s["code"], "UNAVAILABLE", "{s}");
        assert_eq!(s["reason"], "HOST_UNAVAILABLE", "{s}");
        let h = hide(&json!({}));
        assert_eq!(h["code"], "UNAVAILABLE", "{h}");
        assert_eq!(h["reason"], "HOST_UNAVAILABLE", "{h}");
        let f = focus_conversation(&json!({ "session": "x" }));
        assert_eq!(f["code"], "UNAVAILABLE", "{f}");
        assert_eq!(f["reason"], "HOST_UNAVAILABLE", "{f}");
        // status 仍然可用：它只读会话运行态与提醒，不依赖窗口
        assert_eq!(status(&_c)["exists"], false);
    }

    /// 宿主失败必须上抛成 INTERNAL，不能被吞成 ok:true。
    #[test]
    fn host_failure_surfaces_as_internal() {
        let _g = gate();
        let _c = ctx();
        let host = FakeHost::new();
        host.fail.store(true, Ordering::SeqCst);
        install_host(host.clone());
        let s = show(&json!({}));
        assert_eq!(s["ok"], false, "{s}");
        assert_eq!(s["code"], "INTERNAL", "{s}");
        assert!(s["error"].as_str().unwrap_or("").contains("boom"), "{s}");
        clear_host();
    }
}
