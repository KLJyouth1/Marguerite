//! 计划**步骤级**检查点（长任务断点续跑二期）。
//!
//! 一期 `agent::task_checkpoint` 的 replay 是「整任务重发」；计划路径需要的是
//! **从最后一个成功步骤接着跑**：
//! - 每步完成后落一条步骤记录（stepId / 状态 / 产物路径 / 耗时 / token）；
//! - 进程重启或崩溃后，`resume_run_from_checkpoint` 只把这些步骤补标为 completed，
//!   runner 的 `current_step` 天然跳过 completed ⇒ **不重复执行有副作用的操作**；
//! - 同一条记录同时 append 到 `harness::ledger`（`item_type=plan_checkpoint`），
//!   检查点文件丢了也能从 append-only 台账恢复「哪些步骤真的提交过」。
//!
//! 存储复用 `agent::task_checkpoint::CheckpointStore`（每任务一 JSON、原子写），
//! 不新增数据库/依赖；账本对接走既有 `HarnessLedger::record_item` / `items_for_run`。

use serde_json::{json, Value};

use crate::agent::task_checkpoint::{default_store, CheckpointStore, TaskCheckpoint};
use crate::harness::ledger::{global as ledger_global, ItemRecord};

/// 账本里的条目类型（append-only；恢复时按它筛「已提交的步骤」）。
pub const LEDGER_ITEM_TYPE: &str = "plan_checkpoint";

/// 一条步骤检查点（构造后交给 [`record_step`]）。
#[derive(Debug, Clone)]
pub struct StepCheckpoint<'a> {
    pub run_id: &'a str,
    pub session_id: &'a str,
    pub step_id: &'a str,
    pub status: &'a str,
    /// 该步骤声明的产物路径（`step_target_paths` 的结果）。
    pub artifacts: &'a [String],
    pub elapsed_ms: u64,
    /// token 数；`token_scope` 说明它是「本步增量」还是「整条 run 累计」。
    pub tokens: u64,
    pub token_scope: &'a str,
    pub error: Option<&'a str>,
}

fn step_record(cp: &StepCheckpoint<'_>) -> Value {
    json!({
        "stepId": cp.step_id,
        "status": cp.status,
        "artifacts": cp.artifacts,
        "elapsedMs": cp.elapsed_ms,
        "tokens": cp.tokens,
        "tokenScope": cp.token_scope,
        "error": cp.error,
        "recordedAt": now_ms(),
    })
}

/// 写一条步骤检查点（默认存储；失败只告警，绝不影响主流程）。
pub fn record_step(cp: &StepCheckpoint<'_>) {
    let Ok(store) = default_store() else {
        tracing::warn!(run_id = cp.run_id, "步骤检查点存储不可用，本次跳过");
        return;
    };
    if record_step_in(&store, cp).is_none() {
        tracing::warn!(
            run_id = cp.run_id,
            step_id = cp.step_id,
            "步骤检查点写入失败"
        );
    }
}

/// 指定 store 的写入（单测注入临时目录，避免污染用户数据）。
fn record_step_in(store: &CheckpointStore, cp: &StepCheckpoint<'_>) -> Option<TaskCheckpoint> {
    let mut task = store.get(cp.run_id).unwrap_or_else(|| {
        TaskCheckpoint::new(cp.run_id, cp.session_id, format!("plan {}", cp.run_id))
    });
    // 同一步重试/重复回调只留最后一条，避免恢复时把同一个步骤数成两次。
    task.completed_steps
        .retain(|v| v["stepId"].as_str() != Some(cp.step_id));
    task.completed_steps.push(step_record(cp));
    task.total_steps = task.completed_steps.len() as u64;
    task.status = "running".to_string();
    let saved = store.record(task).ok()?;
    record_ledger(cp);
    Some(saved)
}

/// 账本预留对接：append-only 记一条 `plan_checkpoint`，
/// 供「检查点文件丢失/损坏时仍能判断哪些步骤已提交」。
fn record_ledger(cp: &StepCheckpoint<'_>) {
    let Some(ledger) = ledger_global() else {
        return;
    };
    let ok = cp.status == "completed";
    let mut item = ItemRecord::new(LEDGER_ITEM_TYPE, cp.step_id)
        .with_run(cp.run_id)
        .with_session(cp.session_id)
        .with_metrics(cp.elapsed_ms, 0, cp.tokens, ok);
    if !ok {
        item = item.with_error("STEP_FAILED");
    }
    if let Err(e) = ledger.record_item(item) {
        tracing::warn!(run_id = cp.run_id, step_id = cp.step_id, err = %e, "计划步骤账本写入失败");
    }
}

/// 检查点里已完成的步骤 id（去重）；存储不可用时回退账本。
pub fn completed_step_ids(run_id: &str) -> Vec<String> {
    let Ok(store) = default_store() else {
        return ledger_completed_step_ids(run_id);
    };
    // 检查点文件只保留每步最新记录；这些步骤必须以文件为准，不能被账本里的
    // 历史成功记录重新标成完成（例如「成功 → 重试失败」）。
    let recorded_step_ids: Vec<String> = store
        .get(run_id)
        .map(|task| {
            task.completed_steps
                .iter()
                .filter_map(|step| step["stepId"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut ids = completed_step_ids_in(&store, run_id);
    // 账本 append-only：只补足检查点文件里没有记录的步骤；文件损坏/丢失时仍能恢复。
    for sid in ledger_completed_step_ids(run_id) {
        if !recorded_step_ids.contains(&sid) && !ids.contains(&sid) {
            ids.push(sid);
        }
    }
    ids
}

fn completed_step_ids_in(store: &CheckpointStore, run_id: &str) -> Vec<String> {
    let Some(task) = store.get(run_id) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = Vec::new();
    for step in &task.completed_steps {
        if step["status"].as_str() != Some("completed") {
            continue;
        }
        let Some(sid) = step["stepId"].as_str() else {
            continue;
        };
        if !ids.iter().any(|x| x == sid) {
            ids.push(sid.to_string());
        }
    }
    ids
}

fn ledger_completed_step_ids(run_id: &str) -> Vec<String> {
    let Some(ledger) = ledger_global() else {
        return Vec::new();
    };
    let Ok(items) = ledger.items_for_run(run_id) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = Vec::new();
    for item in items {
        if item.item_type != LEDGER_ITEM_TYPE || item.name.is_empty() {
            continue;
        }
        // items_for_run 按自增 id 升序返回：同一步以最后一次状态为准。
        // 否则「成功 → 重试失败」会被历史成功记录误判为可跳过。
        if item.ok {
            if !ids.iter().any(|x| x == &item.name) {
                ids.push(item.name);
            }
        } else if let Some(pos) = ids.iter().position(|x| x == &item.name) {
            ids.remove(pos);
        }
    }
    ids
}

/// 步骤记录详情（单测/诊断用）：返回某 run 的全部步骤 JSON。
pub fn step_records(run_id: &str) -> Vec<Value> {
    let Ok(store) = default_store() else {
        return Vec::new();
    };
    store
        .get(run_id)
        .map(|cp| cp.completed_steps)
        .unwrap_or_default()
}

/// 运行收口时同步检查点终态（`succeeded` / `partial` / `failed` / `cancelled`）。
pub fn finalize(run_id: &str, status: &str) {
    let Ok(store) = default_store() else {
        return;
    };
    let _ = store.finalize(run_id, status);
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_store() -> (std::path::PathBuf, CheckpointStore) {
        let n = SEQ.fetch_add(1, AtomicOrdering::SeqCst);
        let dir = std::env::temp_dir().join(format!("mgt-plan-ckpt-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = CheckpointStore::open(&dir).expect("临时 checkpoint 目录可创建");
        (dir, store)
    }

    #[test]
    fn record_step_carries_id_status_artifacts_elapsed_and_tokens() {
        let (dir, store) = temp_store();
        let artifacts = vec!["output.html".to_string(), "presentation.pptx".to_string()];
        let cp = StepCheckpoint {
            run_id: "run-ckpt",
            session_id: "sess-ckpt",
            step_id: "step-2",
            status: "completed",
            artifacts: &artifacts,
            elapsed_ms: 1234,
            tokens: 5678,
            token_scope: "step",
            error: None,
        };
        record_step_in(&store, &cp).expect("步骤检查点应写入");
        let task = store.get("run-ckpt").expect("应能读回");
        assert_eq!(task.session_id, "sess-ckpt");
        let rec = &task.completed_steps[0];
        assert_eq!(rec["stepId"], "step-2");
        assert_eq!(rec["status"], "completed");
        assert_eq!(rec["artifacts"][0], "output.html");
        assert_eq!(rec["elapsedMs"], 1234);
        assert_eq!(rec["tokens"], 5678);
        assert_eq!(rec["tokenScope"], "step");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn completed_ids_skip_failed_and_dedupe_retried_step() {
        let (dir, store) = temp_store();
        let none: Vec<String> = Vec::new();
        for (sid, status) in [
            ("step-1", "completed"),
            ("step-2", "failed"),
            ("step-1", "completed"),
        ] {
            let cp = StepCheckpoint {
                run_id: "run-dedupe",
                session_id: "s",
                step_id: sid,
                status,
                artifacts: &none,
                elapsed_ms: 0,
                tokens: 0,
                token_scope: "step",
                error: (status == "failed").then_some("boom"),
            };
            record_step_in(&store, &cp).expect("写入应成功");
        }
        let ids = completed_step_ids_in(&store, "run-dedupe");
        assert_eq!(
            ids,
            vec!["step-1".to_string()],
            "失败步骤不算完成，重试不重复"
        );
        let task = store.get("run-dedupe").unwrap();
        assert_eq!(task.completed_steps.len(), 2, "同一步重试只留最后一条");
        let _ = std::fs::remove_dir_all(dir);
    }
}
