//! 会话级实时运行投影（任务总览的「进度」数据源）。
//!
//! # 为什么要有它
//!
//! 运行中的任务在 `sessions.list` 里原本只有一个布尔：`running` / `idle`。
//! 「跑到第几步、在用什么工具、多久没有产出」这些信息只存在于**事件流**里
//! （`session.event.*`），页面晚开一步就什么都收不到 —— 用户只能看到一个
//! 转圈的状态，无法判断它是真的在干活还是已经卡死。
//!
//! 本模块把同一条事件流投影成**有界内存快照**：订阅网关总线 `**`，按会话记录
//! 最近一次活动、当前阶段/工具、可选的 step/percent，供 `sessions.list` 读取。
//! 它只是观察者：不改变任何执行行为，投影失败也不影响主流程。
//!
//! # 边界（如实登记）
//!
//! - **只读投影，不落库**：进程重启后归零。读不到投影时调用方必须显示「未知」，
//!   不得用 `0` / `idle` 冒充。
//! - **不伪造进度**：`percent` 只在事件 payload 明确携带时填；`step` 同理。
//!   没有就是 `null`，UI 显示「—」。
//! - **有界**：最多 [`MAX_SESSIONS`] 个会话，超出按最后活动时间淘汰最旧。
//! - **懒安装**：网关启动点不在本模块的文件集内，故与 `task_ball` 同一范式——
//!   第一次读取时安装订阅；没有 tokio 运行时（CLI / 单测）静默跳过。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::events::envelope::{Envelope, EventType};
use crate::events::EventBus;

/// 最多跟踪的会话数（按最后活动时间淘汰最旧）。
pub const MAX_SESSIONS: usize = 128;
/// 超过该时长的投影视为过期（24h）：长跑 daemon 里昨天的活动不该继续显示。
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

/// 一个会话的运行投影。
#[derive(Debug, Clone, Default)]
struct Live {
    /// 最近一次「有产出」的事件时间（毫秒）。心跳/用量不刷新它。
    last_event_ms: i64,
    /// 最近事件种类：thinking / responding / tool / tool_result / step / progress / approval / heartbeat
    last_kind: String,
    /// 当前工具名（`tool_call` 携带）
    current_tool: Option<String>,
    /// 当前步骤序号（事件明确携带时才有）
    step: Option<u64>,
    /// 总步数（事件明确携带时才有）
    steps_total: Option<u64>,
    /// 进度百分比（0–100；事件明确携带时才有）
    percent: Option<f64>,
    /// 编排/计划阶段名（`progress.phase` 等）
    phase: Option<String>,
    /// 人类可读细节（如「生成第 3/8 页」）
    detail: Option<String>,
    /// 事件侧的终态信号（done / failed / cancelled）—— 与 DB 的 turn_attempt 互为印证
    terminal: Option<String>,
    terminal_message: Option<String>,
    terminal_ms: Option<i64>,
}

fn store() -> &'static Mutex<HashMap<String, Live>> {
    static S: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn text_of(payload: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(raw) = payload.get(*key).and_then(Value::as_str) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn number_of(payload: &Value, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(value) = payload.get(*key) {
            if let Some(n) = value.as_f64() {
                return Some(n);
            }
            if let Some(s) = value.as_str() {
                if let Ok(n) = s.parse::<f64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// 把一条事件投影进 `live`；返回是否产生了有效更新。
///
/// 纯函数（只改入参），便于逐条断言「什么算有产出、什么必须忽略」。
fn project(live: &mut Live, env: &Envelope) -> bool {
    let payload = &env.payload;
    let ts = env.ts.timestamp_millis();
    match env.r#type {
        EventType::Thinking => {
            live.last_kind = "thinking".into();
        }
        EventType::TextDelta => {
            live.last_kind = "responding".into();
        }
        EventType::ToolCall => {
            live.last_kind = "tool".into();
            live.current_tool = text_of(payload, &["tool", "toolName", "name", "tool_name"]);
        }
        EventType::ToolResult => {
            live.last_kind = "tool_result".into();
            live.current_tool = None;
        }
        EventType::StepStart | EventType::StepFinish => {
            live.last_kind = "step".into();
            live.step = number_of(payload, &["step", "round", "index"]).map(|n| n.max(0.0) as u64);
            live.steps_total =
                number_of(payload, &["stepsTotal", "steps_total", "total"]).map(|n| n.max(0.0) as u64);
        }
        EventType::Progress => {
            live.last_kind = "progress".into();
            if let Some(phase) = text_of(payload, &["phase", "kind", "stage"]) {
                live.phase = Some(phase);
            }
            if let Some(step) = number_of(payload, &["step", "current"]) {
                live.step = Some(step.max(0.0) as u64);
            }
            if let Some(total) = number_of(payload, &["stepsTotal", "steps_total", "total"]) {
                live.steps_total = Some(total.max(0.0) as u64);
            }
            if let Some(percent) = number_of(payload, &["percent", "progress"]) {
                live.percent = Some(percent.clamp(0.0, 100.0));
            }
            if let Some(detail) = text_of(payload, &["detail", "message", "label"]) {
                live.detail = Some(detail);
            }
        }
        EventType::Approval => {
            live.last_kind = "approval".into();
        }
        EventType::RunHeartbeat => {
            // 心跳只证明进程活着，不代表有产出：不刷新 last_event_ms。
            live.last_kind = "heartbeat".into();
            return true;
        }
        EventType::Usage => {
            // 用量事件与「任务在干什么」无关，且频次高：完全忽略。
            return false;
        }
        EventType::Done => {
            live.terminal = Some("done".into());
            live.terminal_ms = Some(ts);
            live.last_kind = "done".into();
        }
        EventType::Error => {
            live.terminal = Some("failed".into());
            live.terminal_message = text_of(payload, &["message", "error", "detail"]);
            live.terminal_ms = Some(ts);
            live.last_kind = "error".into();
        }
        EventType::Status => {
            let marker = text_of(payload, &["status", "state"]).unwrap_or_default();
            let terminal = match marker.as_str() {
                "cancelled" | "canceled" | "aborted" => Some("cancelled"),
                "timeout" | "timed_out" => Some("timeout"),
                "failed" | "error" => Some("failed"),
                _ => None,
            };
            match terminal {
                Some(status) => {
                    live.terminal = Some(status.into());
                    live.terminal_message = text_of(payload, &["message", "error", "reason"]);
                    live.terminal_ms = Some(ts);
                    live.last_kind = "status".into();
                }
                // 其余 status（模式切换、epoch 变更…）与任务进度无关，忽略。
                None => return false,
            }
        }
        // 会话列表变更 / 产物 / 桌面动作 / 记忆召回 / 路由决策…都不是「任务在干活」的信号。
        _ => return false,
    }
    live.last_event_ms = ts;
    true
}

fn prune(map: &mut HashMap<String, Live>, now: i64) {
    map.retain(|_, live| {
        let stamp = live.terminal_ms.unwrap_or(live.last_event_ms);
        now - stamp <= MAX_AGE_MS
    });
    if map.len() > MAX_SESSIONS {
        let mut ages: Vec<(String, i64)> = map
            .iter()
            .map(|(key, live)| {
                (key.clone(), live.terminal_ms.unwrap_or(live.last_event_ms))
            })
            .collect();
        ages.sort_by_key(|(_, stamp)| *stamp);
        let drop_count = map.len() - MAX_SESSIONS;
        for (key, _) in ages.into_iter().take(drop_count) {
            map.remove(&key);
        }
    }
}

/// 记录一条事件（供订阅循环调用；测试也直接调用）。
pub fn observe(env: &Envelope) {
    let session = env.session.trim();
    if session.is_empty() {
        return;
    }
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    let updated = {
        let live = map.entry(session.to_string()).or_default();
        project(live, env)
    };
    if updated {
        prune(&mut map, now_ms());
    }
}

/// 安装总线订阅（幂等；无 tokio 运行时则跳过并允许下次重试）。
pub fn install(bus: &Arc<EventBus>) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        INSTALLED.store(false, Ordering::SeqCst);
        return;
    };
    let bus = bus.clone();
    handle.spawn(async move {
        let mut rx = bus.subscribe("**");
        while let Some(env) = rx.recv().await {
            observe(&env);
        }
    });
}

/// 惰性入口：优先用调用方给的网关总线，缺省回落全局句柄。
pub fn ensure_installed(bus: Option<&Arc<EventBus>>) {
    if let Some(bus) = bus {
        install(bus);
        return;
    }
    if let Some(bus) = crate::events::global_bus() {
        install(&bus);
    }
}

/// 删除会话时清掉其投影（避免删除后仍显示旧的当前工具）。
pub fn forget(session: &str) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    map.remove(session);
}

/// 读取投影快照。返回 `None` = 本进程没收到过该会话的任何事件（**未知**，不是 idle）。
pub fn snapshot(session: &str) -> Option<Value> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    let live = map.get(session)?;
    let now = now_ms();
    let last_output = if live.last_event_ms > 0 {
        Some(live.last_event_ms)
    } else {
        None
    };
    Some(json!({
        "known": true,
        "lastEventAtMs": last_output,
        "lastKind": live.last_kind,
        "currentTool": live.current_tool,
        "step": live.step,
        "stepsTotal": live.steps_total,
        "percent": live.percent,
        "phase": live.phase,
        "detail": live.detail,
        // 静默秒数只按「有产出」的事件算；心跳不算产出。
        "silenceSeconds": last_output.map(|ts| ((now - ts).max(0)) / 1000),
        "terminal": live.terminal,
        "terminalMessage": live.terminal_message,
        "terminalAtMs": live.terminal_ms,
    }))
}

/// 最近一次有产出的时间（毫秒）。供 `sessions.list` 在 DB 时间戳与事件时间之间取较新者。
pub fn last_output_ms(session: &str) -> Option<i64> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    map.get(session)
        .and_then(|live| (live.last_event_ms > 0).then_some(live.last_event_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::envelope::EventType;
    use serde_json::json;

    fn env(kind: EventType, payload: Value) -> Envelope {
        Envelope::new(kind, payload, "agent:main:webchat:probe")
    }

    #[test]
    fn tool_call_updates_activity_and_current_tool() {
        let mut live = Live::default();
        assert!(project(
            &mut live,
            &env(EventType::ToolCall, json!({ "tool": "read_file" }))
        ));
        assert_eq!(live.last_kind, "tool");
        assert_eq!(live.current_tool.as_deref(), Some("read_file"));
        assert!(live.last_event_ms > 0);
    }

    #[test]
    fn heartbeat_does_not_refresh_output_clock() {
        let mut live = Live::default();
        project(&mut live, &env(EventType::ToolCall, json!({ "tool": "x" })));
        let output_ms = live.last_event_ms;
        live.last_event_ms = output_ms - 10_000;
        project(&mut live, &env(EventType::RunHeartbeat, json!({})));
        assert_eq!(live.last_event_ms, output_ms - 10_000, "心跳不得算产出");
        assert_eq!(live.last_kind, "heartbeat");
    }

    #[test]
    fn progress_only_reports_percent_when_payload_carries_it() {
        let mut live = Live::default();
        project(
            &mut live,
            &env(
                EventType::Progress,
                json!({ "phase": "plan", "step": 2, "stepsTotal": 5 }),
            ),
        );
        assert_eq!(live.phase.as_deref(), Some("plan"));
        assert_eq!(live.step, Some(2));
        assert_eq!(live.steps_total, Some(5));
        assert_eq!(live.percent, None, "未携带 percent 时必须是未知，不能填 0");
    }

    #[test]
    fn error_and_cancel_land_as_terminal_signals() {
        let mut live = Live::default();
        project(
            &mut live,
            &env(EventType::Error, json!({ "message": "HTTP 402 余额不足" })),
        );
        assert_eq!(live.terminal.as_deref(), Some("failed"));
        assert_eq!(live.terminal_message.as_deref(), Some("HTTP 402 余额不足"));

        let mut cancelled = Live::default();
        project(
            &mut cancelled,
            &env(EventType::Status, json!({ "status": "aborted" })),
        );
        assert_eq!(cancelled.terminal.as_deref(), Some("cancelled"));
    }

    #[test]
    fn non_run_events_are_ignored() {
        for kind in [
            EventType::Usage,
            EventType::SessionsChanged,
            EventType::ArtifactUpdated,
            EventType::RouterDecision,
        ] {
            let mut live = Live::default();
            assert!(!project(&mut live, &env(kind, json!({}))), "{kind:?}");
            assert_eq!(live.last_event_ms, 0);
        }
    }

    #[test]
    fn status_without_terminal_marker_is_ignored() {
        let mut live = Live::default();
        assert!(!project(
            &mut live,
            &env(EventType::Status, json!({ "status": "ok" }))
        ));
    }

    #[test]
    fn snapshot_is_none_for_unseen_session() {
        assert!(snapshot("agent:main:webchat:never-seen").is_none());
    }

    #[test]
    fn observe_writes_a_snapshot() {
        observe(&Envelope::new(
            EventType::TextDelta,
            json!({ "text": "hi" }),
            "agent:main:webchat:snap",
        ));
        let snap = snapshot("agent:main:webchat:snap").expect("必须能读到投影");
        assert_eq!(snap["lastKind"], "responding");
        assert!(snap["lastEventAtMs"].as_i64().unwrap() > 0);
        forget("agent:main:webchat:snap");
        assert!(snapshot("agent:main:webchat:snap").is_none());
    }
}
