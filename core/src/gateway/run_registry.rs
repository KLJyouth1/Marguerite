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
//! - **只读投影，本身不落库**：进程重启后事件流归零。T5（#33）之后多了一条
//!   **台账 hydrate**（[`hydrate_run`]，由 `harness::liveness::hydrate_after_restart`
//!   喂数据）：重启后仍能显示「昨天有什么没收口」，但这类条目带 `fromLedger=true`，
//!   UI 必须标「来自持久化台账，非实时」。读不到投影时调用方必须显示「未知」，
//!   不得用 `0` / `idle` 冒充。
//! - **不伪造进度**：`percent` 只在事件 payload 明确携带时填；`step` 同理。
//!   没有就是 `null`，UI 显示「—」。
//! - **不伪造活性**：`state` 只来自 `session.event.run_liveness` 或台账 hydrate；
//!   四件证据全缺时 `noEvidence=true`，UI 显示「无证据」而**不是** running。
//! - **有界**：最多 `capacity()` 个条目（默认 [`MAX_SESSIONS`]，env 可上调），
//!   超出按最后活动时间淘汰最旧；过期窗口见 `max_age_ms()`。
//! - **懒安装**：网关启动点不在本模块的文件集内，故与 `task_ball` 同一范式——
//!   第一次读取时安装订阅；没有 tokio 运行时（CLI / 单测）静默跳过。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::events::envelope::{Envelope, EventType};
use crate::events::EventBus;

/// 最多跟踪的会话/run 数（按最后活动时间淘汰最旧）。
///
/// 为什么可配（§8.6）：这张表原来只放「会话」，128 绰绰有余；T5 之后它还要承载
/// **子代理与后台任务的活性 run**，数量天然比会话多一个量级，写死 128 会把正在跑的
/// 卡片淘汰掉——那正好制造出本轨要消灭的「看不到动静」。默认值不变（保守），
/// `MARGUERITE_RUN_REGISTRY_LIMIT` 可上调到 1..=1024。
pub const MAX_SESSIONS: usize = 128;
/// 投影视为过期的时长（默认 24h）：长跑 daemon 里昨天的活动不该继续显示。
/// `MARGUERITE_RUN_REGISTRY_TTL_HOURS`（1..=720）可覆盖；调小只会更早显示「未知」，
/// 不会伪造状态。
const DEFAULT_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

fn capacity() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var("MARGUERITE_RUN_REGISTRY_LIMIT")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|v| (1..=1024).contains(v))
            .unwrap_or(MAX_SESSIONS)
    })
}

fn max_age_ms() -> i64 {
    static AGE: OnceLock<i64> = OnceLock::new();
    *AGE.get_or_init(|| {
        std::env::var("MARGUERITE_RUN_REGISTRY_TTL_HOURS")
            .ok()
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|v| (1..=720).contains(v))
            .unwrap_or(DEFAULT_MAX_AGE_MS / 3_600_000)
            * 3_600_000
    })
}

/// 一个会话的运行投影。
#[derive(Debug, Clone, Default)]
struct Live {
    /// 最近一次「有产出」的事件时间（毫秒）。心跳/用量不刷新它。
    last_event_ms: i64,
    /// 最近事件种类：thinking / responding / tool / tool_result / step / progress / approval / heartbeat / liveness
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
    // ---- T5（#33）监管字段：全部来自 `session.event.run_liveness` 或台账 hydrate ----
    /// 被监管的 run（子代理 / 后台任务 / 计划步）
    run_id: Option<String>,
    /// 六态之一（`queued|running|stalled|blocked|failed|succeeded`）；未观测 = `None`
    state: Option<String>,
    /// UI 徽章档位（后端算好，前端不猜颜色语义）
    badge: Option<String>,
    /// 判红/判黄/恢复/孤儿的稳定码
    stall_code: Option<String>,
    /// ASCII 结构化判定依据（哪几件静默 + 超阈值倍数），可查询、可核对
    stall_reason: Option<String>,
    /// 最近一次活性帧时间（≠ 产出时间：卡死帧也要留下痕迹）
    last_liveness_ms: Option<i64>,
    /// 最近一次心跳时间（只证明进程活着，不代表有产出）
    last_heartbeat_ms: Option<i64>,
    /// 活性证据四件套快照（§8.2 形状）
    evidence: Option<Value>,
    /// 四件全缺 = 无证据（UI 必须显示「无证据」而不是 running）
    no_evidence: bool,
    /// 本条投影来自持久化台账 hydrate（重启后），**不是实时事件**
    from_ledger: bool,
    /// run 类型（chat_turn / subagent / background / plan_step）
    kind: Option<String>,
    /// 任务摘要（状态卡的标题）
    target: Option<String>,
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
            live.steps_total = number_of(payload, &["stepsTotal", "steps_total", "total"])
                .map(|n| n.max(0.0) as u64);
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
            live.last_heartbeat_ms = Some(ts);
            return true;
        }
        EventType::RunLiveness => {
            // #33 活性帧：更新状态轴，但**不**把「判红」当成产出。
            // 只有 `recovered`（真的又有产出了）才刷新产出时钟 —— 否则一条
            // `stalled` 帧会把静默时间清零，卡死的 run 反而看起来「刚动过」。
            live.last_kind = "liveness".into();
            live.last_liveness_ms = Some(ts);
            live.run_id = text_of(payload, &["run_id", "runId"]);
            live.kind = text_of(payload, &["kind"]);
            if let Some(state) = text_of(payload, &["state"]) {
                live.state = Some(state);
            }
            live.badge = text_of(payload, &["badge"]);
            live.stall_code = text_of(payload, &["code"]);
            live.stall_reason = text_of(payload, &["reason"]);
            if let Some(step) = number_of(payload, &["step"]) {
                live.step = Some(step.max(0.0) as u64);
            }
            if let Some(total) = number_of(payload, &["stepsTotal", "steps_total"]) {
                live.steps_total = Some(total.max(0.0) as u64);
            }
            if let Some(evidence) = payload.get("evidence") {
                if evidence.is_object() {
                    live.evidence = Some(evidence.clone());
                }
            }
            live.no_evidence = payload
                .get("noEvidence")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| is_no_evidence_payload(live.evidence.as_ref()));
            // 实时帧到达即说明「本进程看得到它」，撤销 hydrate 徽标
            live.from_ledger = false;
            if live.terminal.is_none() {
                match live.state.as_deref() {
                    Some("failed") => {
                        live.terminal = Some("failed".into());
                        live.terminal_message = live.stall_reason.clone();
                        live.terminal_ms = Some(ts);
                    }
                    Some("succeeded") => {
                        live.terminal = Some("done".into());
                        live.terminal_ms = Some(ts);
                    }
                    _ => {}
                }
            }
            if payload.get("transition").and_then(Value::as_str) == Some("recovered") {
                live.last_event_ms = ts;
            }
            // 活性帧本身不是一次「产出」，但恢复帧在上面已记账。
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

/// 淘汰排序用的「最近活动时刻」：终态、活性帧、最后产出三者取最新。
///
/// 为什么要取最新而不是「有终态就只看终态」：一条台账 hydrate 进来的孤儿行带着
/// 历史终态戳，实时 `recovered` 帧到达后它明明又活了；只按终态戳算就会在
/// `observe` 里的 prune 被当成过期清掉，用户正在看的卡片凭空消失。
fn evict_stamp(live: &Live) -> i64 {
    live.terminal_ms
        .unwrap_or(0)
        .max(liveness_stamp(live))
        .max(live.last_event_ms)
}

fn prune(map: &mut HashMap<String, Live>, now: i64) {
    let max_age = max_age_ms();
    map.retain(|_, live| {
        // 台账补位行（hydrate）由调用方按「重启后还没收口」挑出来写进来，不能刚写完
        // 就被自己的活性 TTL 清掉：那样 hydrate 明明成功，调用方却读不到投影，只能显示
        // 「未知」—— 正是本模块要消灭的「看不到动静」。容量上限仍然生效（见下），
        // 且实时帧一到就会把 from_ledger 撤回 false，内存不会无界增长。
        if live.from_ledger {
            return true;
        }
        now - evict_stamp(live) <= max_age
    });
    let capacity = capacity();
    if map.len() > capacity {
        let mut ages: Vec<(String, i64)> = map
            .iter()
            .map(|(key, live)| (key.clone(), evict_stamp(live)))
            .collect();
        ages.sort_by_key(|(_, stamp)| *stamp);
        let drop_count = map.len() - capacity;
        for (key, _) in ages.into_iter().take(drop_count) {
            map.remove(&key);
        }
    }
}

/// 淘汰排序用的「活性时刻」：终态 > 最近活性帧 > 最后产出。
///
/// 为什么要把活性帧算进来：一条已经跑了 30 小时、刚刚被判红的 run，
/// 若按「最后产出」排序会被淘汰，用户恰好在看的那张卡会凭空消失。
fn liveness_stamp(live: &Live) -> i64 {
    live.last_liveness_ms
        .unwrap_or(0)
        .max(live.last_heartbeat_ms.unwrap_or(0))
}

/// 四件全无观测 = 无证据（§8.2）。
///
/// 与 `harness::liveness::LivenessEvidence::all_unknown` 同一判据，在这里重算一次是
/// 因为 hydrate 帧与历史事件可能只带 `evidence` 不带 `noEvidence` —— 漏标就等于
/// 把「没有证据」显示成「在跑」，正是本轨要消灭的那件事。
fn is_no_evidence_payload(evidence: Option<&Value>) -> bool {
    let Some(e) = evidence else {
        return true;
    };
    let proc_unknown = e
        .get("proc")
        .and_then(Value::as_str)
        .map(|s| s == "unknown")
        .unwrap_or(true);
    let observed = |key: &str| e.get(key).is_some_and(|v| !v.is_null());
    proc_unknown && !observed("log") && !observed("files") && !observed("tool")
}

/// 把一条 Live 的监管字段摊成 JSON 片段（`snapshot` / `latest_snapshot` / `run_cards` 共用）。
fn liveness_fields(live: &Live, now: i64) -> Value {
    json!({
        "runId": live.run_id,
        "kind": live.kind,
        "state": live.state,
        "badge": live.badge,
        "stallCode": live.stall_code,
        "stallReason": live.stall_reason,
        "lastLivenessAtMs": live.last_liveness_ms,
        "lastHeartbeatAtMs": live.last_heartbeat_ms,
        "heartbeatAgeSeconds": live.last_heartbeat_ms.map(|ts| ((now - ts).max(0)) / 1000),
        "evidence": live.evidence,
        // 没有状态轴数据时必须显式给出「未知」，不得让 UI 猜成 running
        "stateKnown": live.state.is_some(),
        "noEvidence": live.no_evidence,
        "fromLedger": live.from_ledger,
    })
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
///
/// 同时懒装 **T5 活性自检循环**（§8.7）：网关启动点不在本轨的文件集内，故沿用本模块
/// 「第一次读取时安装」的范式。单测里不自动起线程 —— 测试直接调 `liveness::tick` /
/// `sweep_once` 显式驱动，避免后台线程与用例互相踩投影。
pub fn ensure_installed(bus: Option<&Arc<EventBus>>) {
    if let Some(bus) = bus {
        install(bus);
    } else if let Some(bus) = crate::events::global_bus() {
        install(&bus);
    }
    #[cfg(not(test))]
    crate::harness::liveness::ensure_supervisor_started();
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
        // 会话投影同样要能被指认到 run：只有 `liveness.runId` 时，
        // `sessions.list` 的消费方（桌面端任务轴 / 手机端进度行）拿不到主语。
        "runId": live.run_id,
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
        // 整条投影的来源徽标（§8.5-3「非实时」）：`from_ledger` 是**投影条目**的属性，
        // 不只是活性轴的——hydrate 进来的条目连 `step/percent` 都来自台账而不是事件流。
        // 顶层给一份、`liveness` 里再留一份（`run_cards`/`snapshot_for_run` 本就摊平返回），
        // 单一真源仍是 `live.from_ledger`，两处只是同一个布尔的两种取景。
        "fromLedger": live.from_ledger,
        // T5（#33）监管轴：状态卡数据合流到 `sessions.list` 的 live 字段里
        "liveness": liveness_fields(live, now),
    }))
}

/// 按 run 读取活性投影（`runs.liveness.get` 的实时补充源）。
pub fn snapshot_for_run(run_id: &str) -> Option<Value> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    let now = now_ms();
    let (key, live) = map
        .iter()
        .find(|(_, live)| live.run_id.as_deref() == Some(run_id))?;
    let mut out = liveness_fields(live, now);
    out["session"] = json!(key);
    out["step"] = json!(live.step);
    out["stepsTotal"] = json!(live.steps_total);
    out["terminal"] = json!(live.terminal);
    Some(out)
}

/// 当前所有带活性轴的投影（会话列表之外的 run 卡片合流点）。
///
/// 只回**已知状态**的条目：没有状态轴的普通会话投影不是监管对象，混进来会让
/// UI 把「没数据」显示成一张空卡。
pub fn run_cards(limit: usize) -> Vec<Value> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    let now = now_ms();
    let mut items: Vec<(i64, Value)> = map
        .iter()
        .filter(|(_, live)| live.state.is_some() || live.run_id.is_some())
        .map(|(key, live)| {
            let stamp = live
                .last_liveness_ms
                .unwrap_or(0)
                .max(live.last_event_ms)
                .max(live.terminal_ms.unwrap_or(0));
            let mut card = liveness_fields(live, now);
            card["session"] = json!(key);
            card["lastEventAtMs"] = json!(if live.last_event_ms > 0 {
                Some(live.last_event_ms)
            } else {
                None
            });
            card["silenceSeconds"] = json!(if live.last_event_ms > 0 {
                Some((now - live.last_event_ms).max(0) / 1000)
            } else {
                None
            });
            (stamp, card)
        })
        .collect();
    items.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    items.truncate(limit.clamp(1, capacity()));
    items.into_iter().map(|(_, card)| card).collect()
}

/// 从持久化台账 hydrate 一条活性投影（§8.5-3）。
///
/// 进程重启后事件流是空的，但台账知道「昨天有什么没收口」。这里写入的投影带
/// `fromLedger=true`，UI 必须显示「来自持久化台账，非实时」；hydrate 失败或
/// 没有台账行时读不到投影 —— 调用方显示「未知」，**不得**显示 idle。
pub fn hydrate_run(card: &Value) {
    let session = card
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let run_id = card.get("runId").and_then(Value::as_str).unwrap_or("");
    if session.is_empty() || run_id.is_empty() {
        // 没有会话键就无处投递；宁可什么都不写，也不造一条没人订阅的孤儿投影
        return;
    }
    let started = card.get("startedAtMs").and_then(Value::as_i64).unwrap_or(0);
    let stamp = card
        .get("endedAtMs")
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
        .unwrap_or_else(|| {
            card.get("lastActivityAtMs")
                .and_then(Value::as_i64)
                .filter(|v| *v > 0)
                .unwrap_or(started)
        });
    let evidence = card.get("evidence").cloned().filter(|v| v.is_object());
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    let live = map.entry(session.to_string()).or_default();
    // 已有更新的事件观测时不得被历史台账行盖掉（事件是事实，hydrate 是补位）
    if live.last_liveness_ms.unwrap_or(0) >= stamp {
        return;
    }
    live.run_id = Some(run_id.to_string());
    live.kind = card.get("kind").and_then(Value::as_str).map(str::to_string);
    live.state = card
        .get("state")
        .and_then(Value::as_str)
        .map(str::to_string);
    live.badge = card
        .get("badge")
        .and_then(Value::as_str)
        .map(str::to_string);
    live.stall_code = card
        .get("stallCode")
        .and_then(Value::as_str)
        .map(str::to_string);
    live.stall_reason = card
        .get("stallReason")
        .and_then(Value::as_str)
        .map(str::to_string);
    live.last_liveness_ms = Some(stamp);
    live.last_heartbeat_ms = card.get("lastHeartbeatAtMs").and_then(Value::as_i64);
    live.step = card.get("step").and_then(Value::as_u64).or(live.step);
    live.steps_total = card
        .get("stepsTotal")
        .and_then(Value::as_u64)
        .or(live.steps_total);
    live.target = card
        .get("target")
        .and_then(Value::as_str)
        .map(str::to_string);
    live.evidence = evidence.clone();
    live.no_evidence = card
        .get("noEvidence")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| is_no_evidence_payload(evidence.as_ref()));
    live.from_ledger = true;
    live.last_kind = "liveness".into();
    if live.state.as_deref() == Some("failed") {
        live.terminal = Some("failed".into());
        live.terminal_ms = Some(stamp);
    } else if live.state.as_deref() == Some("succeeded") {
        live.terminal = Some("done".into());
        live.terminal_ms = Some(stamp);
    }
    prune(&mut map, now_ms());
}

/// 回收（§8.4 reap）：按 run 清掉投影；没有别的活性数据时整条撤下。
pub fn forget_run_projection(run_id: &str) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    let keys: Vec<String> = map
        .iter()
        .filter(|(_, live)| live.run_id.as_deref() == Some(run_id))
        .map(|(key, _)| key.clone())
        .collect();
    for key in keys {
        if let Some(live) = map.get_mut(&key) {
            live.run_id = None;
            live.state = None;
            live.badge = None;
            live.stall_code = None;
            live.stall_reason = None;
            live.evidence = None;
            live.no_evidence = false;
            live.from_ledger = false;
        }
    }
}

/// 最近一次有产出的时间（毫秒）。供 `sessions.list` 在 DB 时间戳与事件时间之间取较新者。
pub fn last_output_ms(session: &str) -> Option<i64> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    let live = map.get(session)?;
    (live.last_event_ms > 0).then_some(live.last_event_ms)
}

/// 「最近在干的那一个」会话投影（手机端 `POST /api/phone/progress` 的数据源）。
///
/// 手机一屏只有一行「桌面此刻在干什么」，所以只取**时间戳最新的一个**会话，
/// 而不是列表。排序键与 [`prune`] 同源（终态时间优先，否则最后产出时间）；
/// 纯噪声事件创建的零时间戳投影不得冒充「最新」——没有任何产出就回 `None`，
/// 由调用方如实映射成 `progress: null`（手机显示「尚未收到任务进度」）。
/// 终态会话（done/failed/cancelled）**也在候选内**：「刚完成」同样是进度真相。
pub fn latest_snapshot() -> Option<Value> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    let (session, live) = map
        .iter()
        .filter(|(_, live)| live.last_event_ms > 0 || live.terminal_ms.is_some())
        .max_by_key(|(_, live)| live.terminal_ms.unwrap_or(live.last_event_ms))?;
    let now = now_ms();
    let last_output = (live.last_event_ms > 0).then_some(live.last_event_ms);
    Some(json!({
        "session": session,
        "known": true,
        // 与 [`snapshot`] 同形：run 主语 + 来源徽标（手机端一行进度同样不能把
        // 台账补位的数据显示成实时数据）。
        "runId": live.run_id,
        "fromLedger": live.from_ledger,
        "lastEventAtMs": last_output,
        "lastKind": live.last_kind,
        "currentTool": live.current_tool,
        "step": live.step,
        "stepsTotal": live.steps_total,
        "percent": live.percent,
        "phase": live.phase,
        "detail": live.detail,
        "silenceSeconds": last_output.map(|ts| ((now - ts).max(0)) / 1000),
        "terminal": live.terminal,
        "terminalMessage": live.terminal_message,
        "terminalAtMs": live.terminal_ms,
        "liveness": liveness_fields(live, now),
    }))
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

    /// `latest_snapshot` 取「时间戳最新的那一个」，且零产出的投影不得冒充最新。
    #[test]
    fn latest_snapshot_picks_most_recent_productive_session() {
        let old = Envelope::new(
            EventType::Progress,
            json!({ "step": 1, "stepsTotal": 2 }),
            "agent:main:webchat:latest-old",
        );
        let mut fresh = Envelope::new(
            EventType::Progress,
            json!({ "step": 7, "stepsTotal": 8, "percent": 87.5 }),
            "agent:main:webchat:latest-new",
        );
        // 显式拉开时间戳，不依赖测试执行速度（同一毫秒会退化为不稳定排序）。
        fresh.ts = old.ts + chrono::Duration::seconds(60);
        // 纯噪声会话：Usage 事件不会推进任何时间戳，不得成为「最新」。
        observe(&Envelope::new(
            EventType::Usage,
            json!({ "tokens": 1 }),
            "agent:main:webchat:latest-noise",
        ));
        observe(&old);
        observe(&fresh);
        let latest = latest_snapshot().expect("有产出就必须给最新投影");
        assert_eq!(latest["session"], "agent:main:webchat:latest-new");
        assert_eq!(latest["step"], 7);
        assert_eq!(latest["stepsTotal"], 8);
        assert_eq!(latest["percent"], 87.5);
        forget("agent:main:webchat:latest-old");
        forget("agent:main:webchat:latest-new");
        forget("agent:main:webchat:latest-noise");
    }

    // ---- T5（#33）活性轴 ----

    fn liveness_env(session: &str, payload: Value) -> Envelope {
        Envelope::run_liveness(session, payload)
    }

    /// 判红帧必须把状态轴带进投影，且**不得**把静默时钟清零
    /// （否则「卡死」事件本身会让卡片看起来「刚动过」）。
    #[test]
    fn stalled_frame_updates_state_without_resetting_silence() {
        let session = "agent:main:webchat:liveness";
        let produced = Envelope::new(
            EventType::ToolCall,
            json!({ "tool": "shell_exec" }),
            session,
        );
        observe(&produced);
        let before = snapshot(session).unwrap();
        let silence_before = before["silenceSeconds"].as_i64().unwrap_or(-1);

        observe(&liveness_env(
            session,
            json!({
                "run_id": "run-1",
                "kind": "background",
                "state": "stalled",
                "badge": "warn",
                "transition": "stalled",
                "code": "RUN_STALLED",
                "reason": "activity_idle=250000ms threshold=100000ms stale=3",
                "evidence": {
                    "proc": "alive",
                    "log": { "mtime_ms": 1, "bytes": 10, "delta": 0 },
                    "files": null,
                    "tool": { "ledger_rows": 0, "delta": 0, "last_state": null },
                    "observed_at": 1
                },
                "at_ms": 1,
            }),
        ));
        let after = snapshot(session).unwrap();
        assert_eq!(after["liveness"]["state"], "stalled");
        assert_eq!(after["liveness"]["badge"], "warn");
        assert_eq!(after["liveness"]["stallCode"], "RUN_STALLED");
        assert_eq!(after["liveness"]["runId"], "run-1");
        assert_eq!(
            after["liveness"]["noEvidence"], false,
            "proc 有观测就不算无证据"
        );
        assert_eq!(after["lastKind"], "liveness");
        assert_eq!(
            after["silenceSeconds"].as_i64().unwrap_or(-2),
            silence_before,
            "判红帧不得刷新产出时钟"
        );
        forget(session);
    }

    /// 四件全无观测 → 投影必须自己算出 `noEvidence=true`（帧里没带这个字段时也一样）。
    #[test]
    fn no_evidence_is_recomputed_from_payload() {
        let session = "agent:main:webchat:no-evidence";
        observe(&liveness_env(
            session,
            json!({
                "run_id": "run-2",
                "state": "running",
                "transition": "stalled",
                "code": "RUN_NO_EVIDENCE",
                "evidence": { "proc": "unknown", "log": null, "files": null, "tool": null }
            }),
        ));
        let snap = snapshot(session).unwrap();
        assert_eq!(snap["liveness"]["noEvidence"], true);
        // 完全没有 evidence 对象时同样按无证据处理（默认值不得是「有证据」）
        assert!(is_no_evidence_payload(None));
        assert!(!is_no_evidence_payload(Some(&json!({ "proc": "alive" }))));
        forget(session);
    }

    /// 恢复帧是唯一允许推进产出时钟的活性帧。
    #[test]
    fn recovered_frame_counts_as_activity() {
        let session = "agent:main:webchat:recovered";
        let mut stalled = Envelope::run_liveness(
            session,
            json!({ "run_id": "run-3", "state": "stalled", "transition": "stalled" }),
        );
        stalled.ts = chrono::Utc::now() - chrono::Duration::seconds(600);
        observe(&stalled);
        let during = snapshot(session).unwrap();
        assert!(during["lastEventAtMs"].is_null(), "判红帧不得制造产出记录");
        observe(&liveness_env(
            session,
            json!({ "run_id": "run-3", "state": "running", "transition": "recovered", "code": "RUN_RECOVERED" }),
        ));
        let back = snapshot(session).unwrap();
        assert!(back["lastEventAtMs"].as_i64().is_some(), "恢复就是一次产出");
        assert_eq!(back["liveness"]["state"], "running");
        assert_eq!(back["liveness"]["stallCode"], "RUN_RECOVERED");
        forget(session);
    }

    /// hydrate：重启后的台账行必须能在投影里读到，并带「非实时」徽标；
    /// 已有的更新事件观测不得被历史行盖掉。
    #[test]
    fn hydrate_fills_projection_without_overriding_fresh_events() {
        let session = "agent:main:webchat:hydrated";
        hydrate_run(&json!({
            "runId": "run-4",
            "sessionId": session,
            "kind": "subagent",
            "state": "failed",
            "badge": "fail",
            "stallCode": "RUN_ORPHANED",
            "stallReason": "engine_restart",
            "startedAtMs": 1_700_000_000_000i64,
            "endedAtMs": 1_700_000_000_500i64,
            "step": null,
            "target": "重启前在跑的任务",
            "evidence": { "proc": "gone", "log": null, "files": null, "tool": null },
            "noEvidence": false,
            "fromLedger": true,
            "live": false,
        }));
        let snap = snapshot(session).expect("hydrate 后必须读得到");
        assert_eq!(snap["liveness"]["fromLedger"], true);
        assert_eq!(snap["liveness"]["runId"], "run-4");
        assert_eq!(snap["liveness"]["state"], "failed");
        assert_eq!(snap["terminal"], "failed", "孤儿在投影里就是终态");
        assert_eq!(snap["step"], Value::Null, "未知步骤保持未知");
        assert!(
            snap["liveness"]["heartbeatAgeSeconds"].is_null(),
            "卡片没带心跳时间时不得伪造新鲜度"
        );

        // 实时帧到达 → 撤销「非实时」徽标
        observe(&liveness_env(
            session,
            json!({ "run_id": "run-4", "state": "running", "transition": "recovered" }),
        ));
        assert_eq!(snapshot(session).unwrap()["liveness"]["fromLedger"], false);

        // 更旧的历史行不得覆盖更新的实时观测
        hydrate_run(&json!({
            "runId": "run-4",
            "sessionId": session,
            "state": "failed",
            "endedAtMs": 1_700_000_000_500i64,
        }));
        assert_eq!(snapshot(session).unwrap()["liveness"]["state"], "running");

        // 缺会话键 / 缺 run id 的卡片直接丢弃（不造孤儿投影）
        hydrate_run(&json!({ "runId": "run-5", "state": "running" }));
        hydrate_run(&json!({ "sessionId": session, "state": "running" }));
        assert_eq!(
            run_cards(10)
                .iter()
                .filter(|c| c["runId"] == "run-5")
                .count(),
            0
        );

        forget_run_projection("run-4");
        let cleared = snapshot(session).unwrap();
        assert_eq!(
            cleared["liveness"]["state"],
            Value::Null,
            "回收后状态轴必须撤下"
        );
        assert_eq!(cleared["liveness"]["fromLedger"], false);
        forget(session);
    }

    /// `run_cards` 只收带活性轴的条目，并按最新活性排序。
    #[test]
    fn run_cards_only_lists_supervised_entries() {
        observe(&Envelope::new(
            EventType::ToolCall,
            json!({ "tool": "read_file" }),
            "agent:main:webchat:plain-session",
        ));
        let mut older = liveness_env(
            "agent:main:webchat:card-old",
            json!({ "run_id": "card-old", "state": "running", "transition": "healthy" }),
        );
        older.ts = chrono::Utc::now() - chrono::Duration::seconds(120);
        observe(&older);
        observe(&liveness_env(
            "agent:main:webchat:card-new",
            json!({ "run_id": "card-new", "state": "stalled", "code": "RUN_STALLED" }),
        ));
        let cards = run_cards(20);
        let ids: Vec<&str> = cards
            .iter()
            .filter_map(|c| c["runId"].as_str())
            .filter(|id| id.starts_with("card-"))
            .collect();
        assert!(ids.contains(&"card-new") && ids.contains(&"card-old"));
        assert_eq!(ids[0], "card-new", "最新的活性条目必须排在最前");
        assert!(
            !cards
                .iter()
                .any(|c| c["session"] == "agent:main:webchat:plain-session"),
            "没有活性轴的普通会话投影不是监管对象"
        );
        forget("agent:main:webchat:plain-session");
        forget("agent:main:webchat:card-old");
        forget("agent:main:webchat:card-new");
    }

    /// 有界性与过期：env 未设置时用默认值，且排序键把活性帧算进来。
    #[test]
    fn bounds_have_documented_defaults() {
        // env 覆盖是有意为之的可配项，因此只在未设置时断言默认值（避免开发机 env 造出假红）
        if std::env::var("MARGUERITE_RUN_REGISTRY_LIMIT").is_err() {
            assert_eq!(capacity(), MAX_SESSIONS);
        }
        if std::env::var("MARGUERITE_RUN_REGISTRY_TTL_HOURS").is_err() {
            assert_eq!(max_age_ms(), DEFAULT_MAX_AGE_MS);
        }
        // 只跑过心跳的条目没有产出记录，但活性时刻要能撑起排序（不被当成零时间戳噪声）
        let mut live = Live {
            last_heartbeat_ms: Some(123),
            ..Live::default()
        };
        assert_eq!(liveness_stamp(&live), 123);
        live.last_liveness_ms = Some(456);
        assert_eq!(liveness_stamp(&live), 456);
    }
}
