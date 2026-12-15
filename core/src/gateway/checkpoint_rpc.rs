//! P2-11 checkpoint RPC（Rust 侧本地实现，不依赖 Python 侧车）。
//!
//! 与 Python 侧 `tasks.checkpoint.list/abandon` 同名同语义，这样控制台在
//! 侧车离线/刚重启时也能列出被中断的长任务、放弃它们，而不会拿到 501。
//!
//! `tasks.checkpoint.replay` 在 Rust 侧**明确不支持**（见该函数文档）：checkpoint
//! 只存 `session_id` / `title`（用户消息前 80 字，已被截断），没有可重发的原始输入，
//! 也没有任何消费者会去重放一个 `queued_for_replay` 状态位。

use serde_json::{json, Value};

use crate::agent::task_checkpoint::{default_store, TaskCheckpoint};

fn view(cp: &TaskCheckpoint) -> Value {
    serde_json::to_value(cp).unwrap_or(Value::Null)
}

fn turn_view(cp: &crate::agent::turn_checkpoint::TurnCheckpoint) -> Value {
    let pending = cp
        .batch
        .as_ref()
        .map(|batch| batch.calls.len().saturating_sub(batch.next_index))
        .unwrap_or(0);
    json!({
        "session": cp.session,
        "turn": cp.turn,
        "round": cp.round,
        "status": cp.status,
        "pending": pending,
        "effects": cp.effects.len(),
        "messages": cp.messages.len(),
        "updated_at_ms": cp.updated_at_ms,
        "reason": "execution_interrupted",
        "context_preserved": true,
        "resume_method": "chat.retry",
    })
}

/// `tasks.checkpoint.list`：列出重启后仍在飞的 checkpoint。
pub fn checkpoint_list() -> Value {
    let store = match default_store() {
        Ok(s) => s,
        Err(e) => {
            return json!({ "ok": false, "error": format!("checkpoint store unavailable: {e}") })
        }
    };
    let interrupted = store.list_interrupted();
    let items: Vec<Value> = interrupted.iter().map(view).collect();
    let (turn_checkpoints, turn_checkpoint_error) =
        match crate::agent::turn_checkpoint::TurnCheckpointStore::open_default() {
            Ok(turn_store) => (
                turn_store
                    .list_running()
                    .iter()
                    .map(turn_view)
                    .collect::<Vec<_>>(),
                Value::Null,
            ),
            Err(error) => (Vec::new(), json!(error)),
        };
    json!({
        "ok": true,
        "interrupted": items,
        "count": items.len(),
        "phase": 1,
        "replay_supported": false,
        "turn_checkpoints": turn_checkpoints,
        "turn_checkpoint_error": turn_checkpoint_error,
    })
}

/// `tasks.checkpoint.abandon`：params { taskId }。
pub fn checkpoint_abandon(params: &Value) -> Value {
    let task_id = params
        .get("taskId")
        .and_then(Value::as_str)
        .or_else(|| params.get("task_id").and_then(Value::as_str))
        .unwrap_or("");
    if task_id.is_empty() {
        return json!({ "ok": false, "error": "taskId 不可为空" });
    }
    let store = match default_store() {
        Ok(s) => s,
        Err(e) => {
            return json!({ "ok": false, "error": format!("checkpoint store unavailable: {e}") })
        }
    };
    match store.abandon(task_id) {
        Some(cp) => json!({ "ok": true, "checkpoint": view(&cp) }),
        None => json!({ "ok": false, "error": "checkpoint 不存在" }),
    }
}

/// `tasks.checkpoint.replay`：params { taskId } —— **明确不支持**。
///
/// 真实重放要用原始 prompt 重新发起整任务，而 checkpoint 只存 `session_id` 与
/// `title`（`title` 是用户消息前 80 字，已截断），没有可重发的输入；只把状态改成
/// `queued_for_replay` 也没有任何消费者会去重发（全仓库 0 处 re-issue）。
/// 旧实现回 `{ok:true, replay_semantics:"reset_and_reissue"}` 是纯粹的假成功。
/// 恢复请用 [`checkpoint_abandon`] 放弃，或按会话历史重新发起任务。
pub fn checkpoint_replay(params: &Value) -> Value {
    let task_id = params
        .get("taskId")
        .and_then(Value::as_str)
        .or_else(|| params.get("task_id").and_then(Value::as_str))
        .unwrap_or("");
    if task_id.is_empty() {
        return json!({ "ok": false, "error": "taskId 不可为空" });
    }
    json!({
        "ok": false,
        "error": {
            "code": "TASK_REPLAY_UNSUPPORTED",
            "message": "checkpoint 不含可重发的原始输入，也没有消费者会重放；请放弃（abandon）或重新发起任务",
        }
    })
}
