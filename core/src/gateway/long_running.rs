//! 长时任务 RPC：列出 / 暂停 / 续跑 / 手动保存检查点。
//!
//! 封装 `automation::long_running` 的全局台账，给前端「后台任务」面板
//! 提供生命周期操控。所有操作在台账不可用时返回结构化错误。

use serde_json::{json, Value};

use crate::automation::long_running::{self, Stage};

/// `long_running.list`：列出全部长时任务（含检查点、静默档位与心跳状态）
pub fn long_running_list() -> Value {
    let g = long_running::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // 同一列表用同一时刻口径，避免逐条取 now 时同批任务的静默秒数互相错位。
    let now = chrono::Utc::now().timestamp_millis();
    let tasks: Vec<Value> = g
        .list()
        .iter()
        .map(|t| long_running::task_view_at(t, now))
        .collect();
    json!({ "ok": true, "tasks": tasks })
}

fn saved_task(g: &long_running::LongRunningScheduler, task_id: &str) -> Value {
    let Some(task) = g.get(task_id) else {
        return json!({ "ok": false, "code": "LONG_RUNNING_NOT_FOUND", "error": "任务不存在" });
    };
    let view = long_running::task_view_at(task, chrono::Utc::now().timestamp_millis());
    if let Err(error) = g.persist() {
        return json!({
            "ok": false,
            "code": "LONG_RUNNING_PERSIST_FAILED",
            "error": format!("任务状态已写入内存，但持久化失败：{error}"),
            "task": view,
            "memoryChanged": true,
            "persisted": false,
        });
    }
    json!({ "ok": true, "task": view, "persisted": true })
}

/// `long_running.pause`：显式暂停（running/resumed → paused，等待续跑）
pub fn long_running_pause(params: &Value) -> Value {
    let task_id = params.get("taskId").and_then(Value::as_str).unwrap_or("");
    if task_id.is_empty() {
        return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "taskId 不可为空" });
    }
    let mut g = long_running::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match g.pause(task_id) {
        Ok(()) => saved_task(&g, task_id),
        Err(e) => {
            json!({ "ok": false, "code": "LONG_RUNNING_INVALID_STATE", "error": e.to_string() })
        }
    }
}

/// `long_running.resume`：从检查点续跑（paused → resumed，retry+1）
pub fn long_running_resume(params: &Value) -> Value {
    let task_id = params.get("taskId").and_then(Value::as_str).unwrap_or("");
    if task_id.is_empty() {
        return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "taskId 不可为空" });
    }
    let mut g = long_running::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match g.resume(task_id) {
        Ok(()) => saved_task(&g, task_id),
        Err(e) => {
            json!({ "ok": false, "code": "LONG_RUNNING_INVALID_STATE", "error": e.to_string() })
        }
    }
}

/// `long_running.checkpoint`：手动保存检查点（stage 可选，默认 execute）
pub fn long_running_checkpoint(params: &Value) -> Value {
    let task_id = params.get("taskId").and_then(Value::as_str).unwrap_or("");
    if task_id.is_empty() {
        return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "taskId 不可为空" });
    }
    let stage = match params
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("execute")
    {
        "analyze" => Stage::Analyze,
        "plan" => Stage::Plan,
        "aggregate" => Stage::Aggregate,
        "refine" => Stage::Refine,
        "execute" => Stage::Execute,
        other => {
            return json!({
                "ok": false,
                "code": "INVALID_REQUEST",
                "error": format!("stage='{other}' 非法；合法值: analyze|plan|execute|aggregate|refine"),
            })
        }
    };
    let state = params.get("state").cloned().unwrap_or_else(|| json!({}));
    let mut g = long_running::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match g.save_checkpoint(task_id, stage, state) {
        Ok(()) => saved_task(&g, task_id),
        Err(e) => {
            json!({ "ok": false, "code": "LONG_RUNNING_INVALID_STATE", "error": e.to_string() })
        }
    }
}
