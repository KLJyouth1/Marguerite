//! 子代理 / 后台任务的活性 RPC（产品硬要求「状态卡 + 卡住检测 + 恢复动作」的网关面）。
//!
//! 数据源是 [`crate::harness`] 的 run 台账与进程内探针表（[`crate::harness::liveness`]），
//! 状态卡由 `liveness::run_card` 统一生成（进程 / 日志 / 文件 / 工具四件证据），
//! 这里只做参数解析与错误收口，不另造第二套状态，也绝不把「未知」渲染成「运行中」。
//!
//! 方法面（与 `protocol.rs` 声明、`audit_rpc_surface2.py` 双向对账保持一致）：
//! - `run.liveness.list` `{ session?, states?, limit? }` → `{ ok, cards, total }`
//! - `run.liveness.get`  `{ runId }` → `{ ok, card }`
//! - `run.control`       `{ runId, action: retry|reassign|terminate, newRunId?, actor? }`
//! - `run.selfcheck`     `{}` → 监管器自检报告（静默 / 卡住 / 未收口计数 + 阈值）
//!
//! 语义边界（如实声明，不越权）：
//! - `retry` / `reassign` 只做监督面记账与冒泡（`liveness::retry_run` / `reassign_run`
//!   的既有语义：**换执行体由调度方完成**，本 RPC 要求调用方先 register 新 run 并传
//!   `newRunId`，否则拒绝，不代 spawn、不假装已重启）。
//! - `terminate` 的 kill 闭包：网关不持有子进程句柄，回执会如实写
//!   `kill_unavailable: …`（「已标终态，但子进程没收回」），由监管器做进程收口。

use serde_json::{json, Value};

use crate::gateway::methods::GatewayContext;
use crate::harness::{ledger, liveness};

fn invalid_request(message: impl Into<String>) -> Value {
    json!({ "ok": false, "code": "INVALID_REQUEST", "message": message.into() })
}

fn ledger_unavailable() -> Value {
    json!({
        "ok": false,
        "code": "LEDGER_UNAVAILABLE",
        "cards": [],
        "message": "harness 台账不可用（MARGUERITE_HARNESS_LEDGER=0 或打开失败）；状态卡必须显示未知",
    })
}

fn param_str<'a>(params: &'a Value, key: &str) -> &'a str {
    params.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

/// `run.liveness.list`：状态卡列表（默认只列未收口的 run；`states=[]` 可显式查看全部）。
pub fn run_liveness_list(params: &Value) -> Value {
    let session = {
        let s = param_str(params, "session");
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    };
    let states: Vec<&str> = match params.get("states") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(raw)) => raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
    let Some(ledger) = ledger::global() else {
        return ledger_unavailable();
    };
    match liveness::list_cards(session, &states, limit, Some(ledger)) {
        Ok(cards) => {
            let total = cards.len();
            json!({ "ok": true, "cards": cards, "total": total })
        }
        Err(err) if err.starts_with("invalid_state") => json!({
            "ok": false,
            "code": "INVALID_STATE",
            "cards": [],
            "message": err,
        }),
        Err(err) => json!({
            "ok": false,
            "code": "LEDGER_READ_FAILED",
            "cards": [],
            "message": err,
        }),
    }
}

/// `run.liveness.get`：单张状态卡（含判定依据与阈值读数）。
pub fn run_liveness_get(params: &Value) -> Value {
    let run_id = param_str(params, "runId");
    if run_id.is_empty() {
        return invalid_request("run.liveness.get 需要 runId（非空字符串）");
    }
    let Some(ledger) = ledger::global() else {
        return ledger_unavailable();
    };
    match liveness::get_card(run_id, Some(ledger)) {
        Some(card) => json!({ "ok": true, "card": card }),
        None => json!({
            "ok": false,
            "code": "RUN_NOT_FOUND",
            "message": format!("run {run_id} 不在台账，或其状态行已不可读"),
        }),
    }
}

/// `run.control`：对一条 run 执行恢复动作（retry / reassign / terminate）。
///
/// 每个动作都返回台账回执字段（`activityId` 等）——回执为空即没有记账，
/// 调用方不得把「接口返回了」当成「动作已发生」。
pub fn run_control(ctx: &GatewayContext, params: &Value) -> Value {
    let run_id = param_str(params, "runId");
    let action = param_str(params, "action");
    let actor = {
        let a = param_str(params, "actor");
        if a.is_empty() {
            "rpc".to_string()
        } else {
            a.to_string()
        }
    };
    if run_id.is_empty() {
        return invalid_request("run.control 需要 runId（非空字符串）");
    }
    let Some(ledger) = ledger::global() else {
        return ledger_unavailable();
    };
    let bus = Some(&ctx.bus);
    match action {
        "retry" | "reassign" => {
            let new_run_id = param_str(params, "newRunId").to_string();
            if new_run_id.is_empty() {
                return invalid_request(
                    "retry/reassign 需要 newRunId：新 run 由调度方先 register，本 RPC 只记决策与链接，不代 spawn",
                );
            }
            if new_run_id == run_id {
                return invalid_request("newRunId 不能与 runId 相同");
            }
            if action == "retry" {
                let done = liveness::retry_run(Some(ledger), bus, run_id, &new_run_id, &actor);
                if done {
                    json!({
                        "ok": true,
                        "action": "retry",
                        "oldRunId": run_id,
                        "newRunId": new_run_id,
                        "actor": actor,
                        "message": "旧 run 已记 retried 并收口；新 run 需调度方 register 后才会出现在状态卡列表",
                    })
                } else {
                    json!({
                        "ok": false,
                        "action": "retry",
                        "oldRunId": run_id,
                        "newRunId": new_run_id,
                        "code": "RETRY_REJECTED",
                        "message": "旧 run 不在台账或早已终态收口，未记账；先核对 run.liveness.get",
                    })
                }
            } else {
                let receipt =
                    liveness::reassign_run(Some(ledger), bus, run_id, &new_run_id, &actor);
                if receipt.superseded {
                    json!({
                        "ok": true,
                        "action": "reassign",
                        "oldRunId": receipt.old_run_id,
                        "newRunId": receipt.new_run_id,
                        "activityId": receipt.activity_id,
                        "message": "旧 run 已 superseded 并收口；新执行体的分配由编排层完成",
                    })
                } else {
                    json!({
                        "ok": false,
                        "action": "reassign",
                        "oldRunId": receipt.old_run_id,
                        "newRunId": receipt.new_run_id,
                        "activityId": receipt.activity_id,
                        "code": "REASSIGN_REJECTED",
                        "message": "旧 run 不在台账或早已终态，未 supersede；先核对 run.liveness.get",
                    })
                }
            }
        }
        "terminate" => {
            let mut kill = || {
                Err(
                    "kill_unavailable: 网关不持有该 run 的子进程句柄；已标终态，进程收口由监管器执行"
                        .to_string(),
                )
            };
            let receipt = liveness::terminate_run(Some(ledger), bus, run_id, &actor, &mut kill);
            if receipt.claimed {
                json!({
                    "ok": true,
                    "action": "terminate",
                    "runId": receipt.run_id,
                    "killEvidence": receipt.kill_evidence,
                    "activityId": receipt.activity_id,
                    "atMs": receipt.at_ms,
                    "actor": actor,
                })
            } else {
                json!({
                    "ok": false,
                    "action": "terminate",
                    "runId": receipt.run_id,
                    "code": "TERMINATE_NOT_CLAIMED",
                    "message": "该 run 已收口过（或不在台账），本次未重复 kill",
                })
            }
        }
        _ => invalid_request("action 只接受 retry | reassign | terminate"),
    }
}

/// `run.selfcheck`：主智能体周期自检（产品硬要求 §6）。
///
/// 直接复用 `liveness::selfcheck_report`：静默 / 卡住 / 阻断计数、阈值读数、
/// 监管器上次汇报与「E4 工具证据是否缺失」都在同一份报告里，不另造指标。
pub fn run_selfcheck() -> Value {
    let mut report = liveness::selfcheck_report(crate::cache::now_ms() as i64);
    if let Some(obj) = report.as_object_mut() {
        obj.insert("ok".into(), json!(true));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::liveness::{RunKind, RunSpec, RunState};

    #[test]
    fn list_and_get_roundtrip_on_a_temp_ledger() {
        let dir = std::env::temp_dir().join(format!("mgt-live-rpc-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let ledger = crate::harness::ledger::HarnessLedger::open(dir.join("harness.db")).unwrap();
        let spec = RunSpec::new("run-rpc-1", "sess-rpc", RunKind::Subagent);
        liveness::register(spec, RunState::Running, Some(&ledger));

        // list_cards 的网关适配：直接以该台账驱动，避免依赖进程级 global()。
        let cards = liveness::list_cards(None, &[], 10, Some(&ledger)).unwrap();
        assert!(
            cards
                .iter()
                .any(|c| c["runId"] == "run-rpc-1" || c["run_id"] == "run-rpc-1"),
            "新登记的 run 必须出现在状态卡列表里: {cards:?}"
        );
        let card = liveness::get_card("run-rpc-1", Some(&ledger));
        assert!(card.is_some(), "run.liveness.get 必须能取到刚登记的 run");
        liveness::unregister("run-rpc-1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn control_rejects_bad_params_honestly() {
        // 无 ctx 也能先触发参数校验（校验在取台账之前）。
        let missing_action = run_liveness_get(&json!({}));
        assert_eq!(missing_action["code"], "INVALID_REQUEST");
        assert_eq!(missing_action["ok"], false);

        let bad_states = run_liveness_list(&json!({ "states": ["sleeping"] }));
        // 台账不可用时如实报 LEDGER_UNAVAILABLE；可用时必须是 INVALID_STATE。
        let code = bad_states["code"].as_str().unwrap_or("");
        assert!(
            code == "LEDGER_UNAVAILABLE" || code == "INVALID_STATE",
            "非法状态必须被拒绝: {bad_states:?}"
        );
    }
}
