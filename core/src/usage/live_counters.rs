//! 长任务实时看板（W4）：run 级实时计数器 + 预算阈值事件 + 终态对账。
//!
//! 数据流：[`crate::usage::record_attributed_with_trace_latency`] 每成功写一条
//! `usage_events` 台账就同步 [`observe`] 一次 —— 计数器与台账**同源同刻**推进，
//! [`finalize`] 时按 run_id 聚合台账与内存快照对账，尾差恒为零，不会出现
//! 「前端计数比账单多一截」的假仪表。
//!
//! 事件：每次 [`observe`] 后向会话发布 `session.event.run_counters`
//! （由 `session.event.*` 通配声明覆盖，无需在 `SUPPORTED_EVENTS` 占位）；
//! 预算阈值（[`BUDGET_WARN_FRACTION`]，默认 80%）与预算耗尽（100%）各发一次
//! `budget.warn` / `budget.exhausted`，一次 run 只发一次。
//!
//! 设计原则：纯进程内有界台账（[`MAX_RUNS`] 上限、优先淘汰已终态的旧 run）、
//! 不依赖侧车、总线未注册（CLI/测试）时静默跳过发布。

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{json, Value};

use crate::events::{global_bus, Envelope};
use crate::model::llm::TokenUsage;

/// 预算预警阈值：已用 token 达到预算的 80% 时发 `budget.warn`。
pub const BUDGET_WARN_FRACTION: f64 = 0.80;

/// 注册表容量上限：超出时优先淘汰已终态且最久未更新的 run，其次淘汰最旧 run。
pub const MAX_RUNS: usize = 256;

/// 一次长任务的实时计数快照。字段与 `usage_events` 台账口径一一对应，
/// [`finalize`] 的对账以台账为准（counters 只是镜像）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RunCounters {
    /// 任务运行标识（与 `usage_events.run_id` 同源）。
    pub run_id: String,
    /// 归属会话键。
    pub session: String,
    /// 最近一次调用的模型（可观测；不参与对账）。
    pub last_model: String,
    /// LLM 调用次数（台账事件条数镜像）。
    pub llm_calls: u64,
    /// 累计输入 token。
    pub prompt_tokens: u64,
    /// 累计输出 token。
    pub completion_tokens: u64,
    /// 累计总 token（provider 口径）。
    pub total_tokens: u64,
    /// 累计服务端缓存命中 token。
    pub cache_read_tokens: u64,
    /// 累计缓存写入 token。
    pub cache_creation_tokens: u64,
    /// 首次记录时间（Unix 毫秒）。
    pub started_at_ms: u64,
    /// 最近更新时间（Unix 毫秒）。
    pub updated_at_ms: u64,
    /// 本次 run 的 token 预算（未设置 = 不做预算告警，字段缺省）。
    pub budget_tokens: Option<u64>,
    /// 80% 预警是否已发（一次 run 至多一次）。
    pub warned_80: bool,
    /// 100% 耗尽是否已发（一次 run 至多一次）。
    pub exhausted_100: bool,
    /// 是否已终态（[`finalize`] 后置位；终态后 [`observe`] 不再推进）。
    pub terminal: bool,
}

impl RunCounters {
    /// 已用 token（当前口径 = total_tokens）。
    pub fn used_tokens(&self) -> u64 {
        self.total_tokens
    }

    /// 预算使用比例（0.0–1.0+）；未设预算返回 `None`。
    pub fn budget_fraction(&self) -> Option<f64> {
        let budget = self.budget_tokens?;
        if budget == 0 {
            return None;
        }
        Some(self.used_tokens() as f64 / budget as f64)
    }

    /// 快照 JSON（`usage.runLive` 与 `session.event.run_counters` 共用同一形状）。
    pub fn to_json(&self) -> Value {
        let fraction = self.budget_fraction();
        json!({
            "runId": self.run_id,
            "run_id": self.run_id,
            "session": self.session,
            "lastModel": self.last_model,
            "last_model": self.last_model,
            "llmCalls": self.llm_calls,
            "llm_calls": self.llm_calls,
            "promptTokens": self.prompt_tokens,
            "prompt_tokens": self.prompt_tokens,
            "completionTokens": self.completion_tokens,
            "completion_tokens": self.completion_tokens,
            "totalTokens": self.total_tokens,
            "total_tokens": self.total_tokens,
            "cacheReadTokens": self.cache_read_tokens,
            "cache_read_tokens": self.cache_read_tokens,
            "cacheCreationTokens": self.cache_creation_tokens,
            "cache_creation_tokens": self.cache_creation_tokens,
            "startedAtMs": self.started_at_ms,
            "started_at_ms": self.started_at_ms,
            "updatedAtMs": self.updated_at_ms,
            "updated_at_ms": self.updated_at_ms,
            "budgetTokens": self.budget_tokens,
            "budget_tokens": self.budget_tokens,
            "budgetFraction": fraction,
            "budget_fraction": fraction,
            "warned80": self.warned_80,
            "warned_80": self.warned_80,
            "exhausted100": self.exhausted_100,
            "exhausted_100": self.exhausted_100,
            "terminal": self.terminal,
        })
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 进程内 run 计数器注册表（有界；见 [`MAX_RUNS`]）。
static REGISTRY: OnceLock<Mutex<BTreeMap<String, RunCounters>>> = OnceLock::new();

fn registry() -> &'static Mutex<BTreeMap<String, RunCounters>> {
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// 锁中毒时的标准收口（与仓库其它 OnceLock<Mutex<..>> 用法一致）。
fn lock(
    map: &Mutex<BTreeMap<String, RunCounters>>,
) -> std::sync::MutexGuard<'_, BTreeMap<String, RunCounters>> {
    map.lock().unwrap_or_else(|e| e.into_inner())
}

/// 淘汰一条 run，保证注册表不超过 [`MAX_RUNS`]：优先淘汰已终态的 run
/// （释放活劢 run 的空间），同为终态时取最久未更新的；无终态时淘汰最旧的。
fn evict_oldest(map: &mut BTreeMap<String, RunCounters>) {
    let victim = map
        .values()
        .min_by_key(|c| (if c.terminal { 0u8 } else { 1u8 }, c.updated_at_ms))
        .map(|c| c.run_id.clone());
    if let Some(id) = victim {
        map.remove(&id);
    }
}

/// 开始（或重置）一次 run 的计数器。预算为 `None` 表示不告警。
/// 返回该 run 的初始快照 JSON。
pub fn start_run(run_id: &str, session: &str, budget_tokens: Option<u64>) -> Value {
    let run_id = run_id.trim();
    if run_id.is_empty() {
        return json!({ "ok": false, "error": "run_id 不能为空" });
    }
    let mut map = lock(registry());
    let counter = RunCounters {
        run_id: run_id.to_string(),
        session: session.trim().to_string(),
        started_at_ms: now_ms(),
        updated_at_ms: now_ms(),
        budget_tokens,
        ..RunCounters::default()
    };
    let snapshot = counter.to_json();
    if map.insert(run_id.to_string(), counter).is_none() && map.len() > MAX_RUNS {
        evict_oldest(&mut map);
    }
    json!({ "ok": true, "counters": snapshot })
}

/// 记录一次真实 LLM 调用：推进计数器、发布 `session.event.run_counters` 与
/// 预算阈值事件。run 未登记（[`start_run`] 未调用）或 run 已终态时为 no-op；
/// 预算未设置时只推进计数，不做阈值判定。
pub fn observe(run_id: Option<&str>, session: &str, model: &str, usage: &TokenUsage) {
    let Some(run_id) = run_id.map(str::trim).filter(|r| !r.is_empty()) else {
        return;
    };
    if usage.total_tokens == 0 && usage.prompt_tokens == 0 && usage.completion_tokens == 0 {
        return;
    }
    let payload = {
        let mut map = lock(registry());
        let Some(counter) = map.get_mut(run_id) else {
            return;
        };
        if counter.terminal {
            return;
        }
        counter.last_model = model.trim().to_string();
        counter.llm_calls += 1;
        counter.prompt_tokens += u64::from(usage.prompt_tokens);
        counter.completion_tokens += u64::from(usage.completion_tokens);
        counter.total_tokens += u64::from(usage.total_tokens);
        counter.cache_read_tokens += u64::from(usage.cache_read_input_tokens);
        counter.cache_creation_tokens += u64::from(usage.cache_creation_input_tokens);
        counter.updated_at_ms = now_ms();

        let mut frame = counter.to_json();
        let mut budget_events: Vec<Value> = Vec::new();
        if counter.budget_tokens.is_some() {
            if let Some(fraction) = counter.budget_fraction() {
                if fraction >= 1.0 && !counter.exhausted_100 {
                    counter.exhausted_100 = true;
                    budget_events.push(json!({
                        "kind": "budget.exhausted",
                        "runId": counter.run_id,
                        "usedTokens": counter.used_tokens(),
                        "budgetTokens": counter.budget_tokens,
                    }));
                } else if fraction >= BUDGET_WARN_FRACTION && !counter.warned_80 {
                    counter.warned_80 = true;
                    budget_events.push(json!({
                        "kind": "budget.warn",
                        "threshold": BUDGET_WARN_FRACTION,
                        "runId": counter.run_id,
                        "usedTokens": counter.used_tokens(),
                        "budgetTokens": counter.budget_tokens,
                    }));
                }
            }
        }
        if !budget_events.is_empty() {
            frame["budgetEvents"] = Value::Array(budget_events.clone());
        }
        let run_session = if counter.session.is_empty() {
            session.trim().to_string()
        } else {
            counter.session.clone()
        };
        // 锁外发布：帧本体 + 各预算事件（各一次，见 warned/exhausted 单发标志）。
        Some((run_session, frame, budget_events))
    };
    let Some((run_session, frame, budget_events)) = payload else {
        return;
    };
    publish(&run_session, frame);
    for event in budget_events {
        publish(&run_session, event);
    }
}

/// 读取一次 run 的当前快照；未登记返回 `None`。
pub fn snapshot(run_id: &str) -> Option<Value> {
    let map = lock(registry());
    map.get(run_id.trim()).map(RunCounters::to_json)
}

/// 读取某会话最近更新的 run 快照（前端只有 session 键时的兜底查询）。
pub fn snapshot_for_session(session: &str) -> Option<Value> {
    let map = lock(registry());
    map.values()
        .filter(|c| c.session == session.trim())
        .max_by_key(|c| c.updated_at_ms)
        .map(RunCounters::to_json)
}

/// 按台账聚合一次 run 的真实总量（`usage_events` 按 run_id）。
/// 台账未初始化返回 `None`（调用方必须显示「无数据」，不得冒充零账）。
fn ledger_run_totals(run_id: &str) -> Option<(u64, u64, u64)> {
    let ledger = super::LEDGER.get()?;
    let conn = ledger.conn_ref().lock().ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT COUNT(*), COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(total_tokens), 0)
             FROM usage_events WHERE run_id = ?1",
        )
        .ok()?;
    let row = stmt
        .query_row([run_id], |row| {
            Ok((
                row.get::<_, i64>(0)?.max(0) as u64,
                row.get::<_, i64>(1)?.max(0) as u64,
                row.get::<_, i64>(2)?.max(0) as u64,
            ))
        })
        .ok()?;
    Some(row)
}

/// 终态一次 run：置 terminal、与 usage 台账对账并发布最后一帧。
///
/// 对账口径：以台账为准（`ledgerCalls` / `ledgerPromptTokens` / `ledgerTotalTokens`），
/// `tailDelta*` = 计数器 − 台账。因为 [`observe`] 只在台账写入成功后被调用，
/// 正常路径尾差恒为 0；非 0 即「计数器与台账脱钩」的真实缺陷信号，前端可据此标红。
pub fn finalize(run_id: &str) -> Value {
    let run_id = run_id.trim();
    let payload = {
        let mut map = lock(registry());
        let Some(counter) = map.get_mut(run_id) else {
            return json!({ "ok": false, "error": format!("run `{run_id}` 未登记") });
        };
        counter.terminal = true;
        counter.updated_at_ms = now_ms();
        let mut payload = counter.to_json();
        let reconciliation = match ledger_run_totals(run_id) {
            Some((calls, prompt, total)) => {
                let delta_calls = i64::try_from(counter.llm_calls).unwrap_or(i64::MAX)
                    - i64::try_from(calls).unwrap_or(i64::MAX);
                let delta_prompt = i64::try_from(counter.prompt_tokens).unwrap_or(i64::MAX)
                    - i64::try_from(prompt).unwrap_or(i64::MAX);
                let delta_total = i64::try_from(counter.total_tokens).unwrap_or(i64::MAX)
                    - i64::try_from(total).unwrap_or(i64::MAX);
                json!({
                    "ledgerAvailable": true,
                    "ledgerCalls": calls,
                    "ledgerPromptTokens": prompt,
                    "ledgerTotalTokens": total,
                    "tailDeltaCalls": delta_calls,
                    "tailDeltaPromptTokens": delta_prompt,
                    "tailDeltaTotalTokens": delta_total,
                    "zeroTailDelta": delta_calls == 0 && delta_prompt == 0 && delta_total == 0,
                })
            }
            None => json!({
                "ledgerAvailable": false,
                "reason": "usage 台账未初始化：无账可对，不冒充零尾差",
            }),
        };
        payload["reconciliation"] = reconciliation.clone();
        payload["kind"] = json!("run_finalized");
        (counter.session.clone(), payload)
    };
    let (session, payload) = payload;
    let session = if session.is_empty() {
        run_id.to_string()
    } else {
        session
    };
    publish(&session, payload.clone());
    json!({ "ok": true, "counters": payload })
}

/// 发布一帧 `session.event.run_counters`（总线未注册时静默跳过）。
fn publish(session: &str, payload: Value) {
    if let Some(bus) = global_bus() {
        bus.publish(Envelope::new(
            crate::events::EventType::RunCounters,
            payload,
            session,
        ));
    }
}

/// `usage.runLive` RPC：按 `runId`（优先）或 `session`（最近更新）取实时快照。
pub fn rpc_run_live(params: &Value) -> Value {
    let run_id = params
        .get("runId")
        .or_else(|| params.get("run_id"))
        .and_then(Value::as_str);
    let session = params.get("session").and_then(Value::as_str);
    let counters = match (run_id, session) {
        (Some(run_id), _) => snapshot(run_id),
        (None, Some(session)) => snapshot_for_session(session),
        (None, None) => None,
    };
    match counters {
        Some(counters) => json!({ "ok": true, "counters": counters }),
        None => json!({
            "ok": true,
            "counters": Value::Null,
            "reason": "该 run/session 没有登记中的实时计数器（未开始或已淘汰）",
        }),
    }
}

/// 测试专用：清空进程内注册表（全局状态，测试必须先复位再断言）。
#[cfg(test)]
pub(crate) fn reset_for_tests() {
    lock(registry()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(prompt: u32, completion: u32) -> TokenUsage {
        TokenUsage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            total_tokens: prompt + completion,
            ..TokenUsage::default()
        }
    }

    /// 进程内注册表是全局状态，而测试并行执行：一个用例清表会抹掉另一个用例
    /// 刚登记的 run。本模块的测试因此必须串行——开头调用 `serial_reset()`，
    /// 返回的守卫持有到用例结束。锁若被恐慌的用例污染，照常取出继续用。
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial_reset() -> std::sync::MutexGuard<'static, ()> {
        let guard = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        reset_for_tests();
        guard
    }

    #[test]
    fn start_and_observe_advance_counters() {
        let _serial = serial_reset();
        start_run("run-obs-1", "ws.s1", Some(1_000));
        observe(
            Some("run-obs-1"),
            "ws.s1",
            "deepseek-v4-flash",
            &usage(100, 20),
        );
        let snap = snapshot("run-obs-1").expect("run 已登记");
        assert_eq!(snap["llmCalls"], 1);
        assert_eq!(snap["totalTokens"], 120);
        assert_eq!(snap["lastModel"], "deepseek-v4-flash");
        assert_eq!(snap["terminal"], false);
    }

    #[test]
    fn observe_without_registered_run_is_noop() {
        let _serial = serial_reset();
        observe(Some("run-ghost"), "ws.s1", "m", &usage(10, 5));
        assert_eq!(snapshot("run-ghost"), None);
        // 未带 run_id 的调用（普通对话路径）也不登记、不报错。
        observe(None, "ws.s1", "m", &usage(10, 5));
    }

    #[test]
    fn budget_warn_fires_once_at_80_percent() {
        let _serial = serial_reset();
        start_run("run-warn", "ws.s1", Some(100));
        // 80 token = 80% → 第一帧带 budget.warn
        observe(Some("run-warn"), "ws.s1", "m", &usage(60, 20));
        let snap = snapshot("run-warn").expect("run 已登记");
        assert_eq!(snap["warned80"], true);
        assert_eq!(snap["exhausted100"], false);
        // 继续用量但未到 100%：不再重复发 warn（warned 已置位，无新事件）
        observe(Some("run-warn"), "ws.s1", "m", &usage(5, 5));
        let snap = snapshot("run-warn").expect("run 已登记");
        assert_eq!(snap["warned80"], true);
        assert_eq!(snap["totalTokens"], 90);
    }

    #[test]
    fn budget_exhausted_fires_at_100_percent() {
        let _serial = serial_reset();
        start_run("run-exh", "ws.s1", Some(100));
        observe(Some("run-exh"), "ws.s1", "m", &usage(70, 30));
        let snap = snapshot("run-exh").expect("run 已登记");
        assert_eq!(snap["exhausted100"], true);
        let fraction = snap["budgetFraction"].as_f64().expect("比例应为数");
        assert!((fraction - 1.0).abs() < 1e-9);
    }

    #[test]
    fn no_budget_means_no_threshold_fields_fired() {
        let _serial = serial_reset();
        start_run("run-nobudget", "ws.s1", None);
        observe(Some("run-nobudget"), "ws.s1", "m", &usage(500, 500));
        let snap = snapshot("run-nobudget").expect("run 已登记");
        assert_eq!(snap["budgetTokens"], Value::Null);
        assert_eq!(snap["warned80"], false);
        assert_eq!(snap["exhausted100"], false);
    }

    #[test]
    fn finalize_marks_terminal_and_reconciles_zero_tail_delta() {
        let _serial = serial_reset();
        start_run("run-final", "ws.s1", None);
        observe(Some("run-final"), "ws.s1", "m", &usage(30, 12));
        let out = finalize("run-final");
        assert_eq!(out["ok"], true);
        assert_eq!(out["counters"]["terminal"], true);
        // 并行测试可能已初始化全局 LEDGER（进程内共享）。本测试未为 run-final 写过任何
        // 台账行，observe 也只推进计数器 —— 台账总计恒为 0，对账应如实报出尾差
        // （= 本次 observe 的用量），不冒充零尾差。
        let recon = out["counters"]["reconciliation"].clone();
        match recon["ledgerAvailable"].as_bool() {
            Some(true) => {
                assert_eq!(
                    recon["ledgerTotalTokens"], 0,
                    "本测试未向台账写 run-final 行"
                );
                assert_eq!(recon["tailDeltaTotalTokens"], 42, "尾差必须等于计数器用量");
                assert_eq!(recon["zeroTailDelta"], false);
            }
            _ => {
                assert!(
                    recon["reason"].as_str().is_some(),
                    "无台账时必须说明原因，不得冒充零尾差"
                );
            }
        }
        // 终态后 observe 不再推进。
        let before = snapshot("run-final").unwrap()["totalTokens"]
            .as_u64()
            .unwrap();
        observe(Some("run-final"), "ws.s1", "m", &usage(1, 1));
        let after = snapshot("run-final").unwrap()["totalTokens"]
            .as_u64()
            .unwrap();
        assert_eq!(before, after, "终态 run 不得再推进计数");
    }

    #[test]
    fn finalize_unknown_run_reports_error() {
        let _serial = serial_reset();
        let out = finalize("run-never-started");
        assert_eq!(out["ok"], false);
    }

    #[test]
    fn snapshot_for_session_returns_latest_run() {
        let _serial = serial_reset();
        start_run("run-a", "ws.session-1", None);
        start_run("run-b", "ws.session-1", None);
        observe(Some("run-b"), "ws.session-1", "m", &usage(10, 10));
        let snap = snapshot_for_session("ws.session-1").expect("会话有 run");
        assert_eq!(snap["runId"], "run-b");
    }

    #[test]
    fn rpc_run_live_accepts_run_id_and_session() {
        let _serial = serial_reset();
        start_run("run-rpc", "ws.s9", None);
        let by_run = rpc_run_live(&json!({ "runId": "run-rpc" }));
        assert_eq!(by_run["ok"], true);
        assert_eq!(by_run["counters"]["runId"], "run-rpc");
        let by_session = rpc_run_live(&json!({ "session": "ws.s9" }));
        assert_eq!(by_session["counters"]["runId"], "run-rpc");
        let missing = rpc_run_live(&json!({}));
        assert_eq!(missing["counters"], Value::Null);
        assert!(missing["reason"].as_str().is_some(), "空结果必须给原因");
    }

    #[test]
    fn registry_is_bounded_and_evicts_oldest() {
        let _serial = serial_reset();
        for i in 0..(MAX_RUNS + 8) {
            start_run(&format!("run-evict-{i}"), "ws.s1", None);
        }
        let map = lock(registry());
        assert!(
            map.len() <= MAX_RUNS,
            "注册表必须有界：len={} > {MAX_RUNS}",
            map.len()
        );
    }
}
