//! 持久任务队列 RPC（M2-C6）：list / enqueue / start / pause / resume / cancel。
//!
//! 封装 `automation::task_queue` 全局队列，供 WebUI 队列管理视图跨会话操作。

use serde_json::{json, Value};

use crate::automation::task_queue::{self, item_view};

/// `queue.list`：列出全部队列任务（跨会话 Backlog）
pub fn queue_list() -> Value {
    let q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let items: Vec<Value> = q.list().iter().map(|i| item_view(i)).collect();
    json!({ "ok": true, "items": items, "total": items.len() })
}

/// `queue.enqueue`：入队（排队等待）
/// params: { title, goal, mode?, session?, priority? }
pub fn queue_enqueue(params: &Value) -> Value {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("");
    if title.trim().is_empty() {
        return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "title 不可为空" });
    }
    let goal = params.get("goal").and_then(Value::as_str).unwrap_or(title);
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("agent");
    let session = params
        .get("session")
        .and_then(Value::as_str)
        .unwrap_or("default");
    let priority = params.get("priority").and_then(Value::as_i64).unwrap_or(5) as i32;
    let mut q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let id = match q.enqueue(title, goal, mode, session, priority) {
        Ok(id) => id,
        Err(error) => {
            // 拒绝必须可见：backlog 已满时不能返回「看起来成功」的 id。
            return json!({
                "ok": false,
                "code": "QUEUE_BACKLOG_FULL",
                "error": error.to_string(),
                "total": q.len(),
                "cap": task_queue::MAX_QUEUE_ITEMS,
            });
        }
    };
    let item = item_view(q.get(&id).expect("刚入队的任务必须存在"));
    if let Err(error) = q.persist() {
        return json!({
            "ok": false,
            "code": "QUEUE_PERSIST_FAILED",
            "error": format!("任务已写入内存，但持久化失败：{error}"),
            "id": id,
            "item": item,
            "memoryChanged": true,
            "persisted": false,
        });
    }
    json!({ "ok": true, "id": id, "item": item, "persisted": true })
}

fn task_id_of(params: &Value) -> Result<String, &'static str> {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() {
        Err("id 不可为空")
    } else {
        Ok(id.to_string())
    }
}

fn run_op<F>(params: &Value, op: F) -> Value
where
    F: Fn(&mut task_queue::TaskQueue, &str) -> bool,
{
    let id = match task_id_of(params) {
        Ok(id) => id,
        Err(e) => return json!({ "ok": false, "code": "INVALID_REQUEST", "error": e }),
    };
    let mut q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !op(&mut q, &id) {
        return match q.get(&id) {
            Some(item) => json!({
                "ok": false,
                "code": "QUEUE_INVALID_STATE",
                "error": "任务当前状态不允许该操作",
                "item": item_view(item),
            }),
            None => json!({ "ok": false, "code": "QUEUE_NOT_FOUND", "error": "任务不存在" }),
        };
    }
    let item = item_view(q.get(&id).expect("成功操作的任务必须存在"));
    if let Err(error) = q.persist() {
        return json!({
            "ok": false,
            "code": "QUEUE_PERSIST_FAILED",
            "error": format!("任务状态已写入内存，但持久化失败：{error}"),
            "item": item,
            "memoryChanged": true,
            "persisted": false,
        });
    }
    json!({ "ok": true, "item": item, "persisted": true })
}

/// `queue.start`：开始执行
///
/// 本进程没有队列执行器：`TaskQueue::next_pending()` 除自身测试外全仓零消费者，
/// 把任务状态改成 `running` 只是记账，不会有任何东西真的开始跑。此处若沿用
/// `run_op` 返回 `ok:true`，调用方（WebUI「开始」按钮）会提示「已开始」，属于
/// 操作型 RPC 假成功。所以在没有执行器的前提下明确失败，并且不改任何状态。
pub fn queue_start(params: &Value) -> Value {
    let id = match task_id_of(params) {
        Ok(id) => id,
        Err(e) => return json!({ "ok": false, "code": "INVALID_REQUEST", "error": e }),
    };
    let q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Some(item) = q.get(&id) else {
        return json!({ "ok": false, "code": "QUEUE_NOT_FOUND", "error": "任务不存在" });
    };
    json!({
        "ok": false,
        "code": "QUEUE_NO_EXECUTOR",
        "error": "队列没有执行器：本进程不会执行排队任务，标记 running 只是记账、任务不会真的开始。请在会话中直接发起该目标。",
        "item": item_view(item),
    })
}

/// `queue.pause`：暂停
pub fn queue_pause(params: &Value) -> Value {
    run_op(params, task_queue::TaskQueue::pause)
}

/// `queue.resume`：恢复（Paused → Queued 重新排队）
pub fn queue_resume(params: &Value) -> Value {
    run_op(params, task_queue::TaskQueue::resume)
}

/// `queue.cancel`：取消
pub fn queue_cancel(params: &Value) -> Value {
    run_op(params, task_queue::TaskQueue::cancel)
}

/// `queue.move`：调整调度顺序（上移/下移一步），仅对排队中任务生效。
/// params: { id, direction: "up" | "down" }
pub fn queue_move(params: &Value) -> Value {
    let id = match task_id_of(params) {
        Ok(id) => id,
        Err(e) => return json!({ "ok": false, "code": "INVALID_REQUEST", "error": e }),
    };
    let dir = params
        .get("direction")
        .and_then(Value::as_str)
        .unwrap_or("");
    let up = match dir {
        "up" => true,
        "down" => false,
        _ => {
            return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "direction 须为 up/down" })
        }
    };
    let mut q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !q.move_step(&id, up) {
        return match q.get(&id) {
            Some(item) => json!({
                "ok": false,
                "code": "QUEUE_INVALID_STATE",
                "error": "任务不可移动（仅排队中且存在相邻任务时可调整）",
                "item": item_view(item),
            }),
            None => json!({ "ok": false, "code": "QUEUE_NOT_FOUND", "error": "任务不存在" }),
        };
    }
    let item = item_view(q.get(&id).expect("成功移动的任务必须存在"));
    if let Err(error) = q.persist() {
        return json!({
            "ok": false,
            "code": "QUEUE_PERSIST_FAILED",
            "error": format!("调度顺序已写入内存，但持久化失败：{error}"),
            "item": item,
            "memoryChanged": true,
            "persisted": false,
        });
    }
    json!({ "ok": true, "item": item, "persisted": true })
}

/// `queue.reorder`：批量重排调度顺序（拖拽落定的终局顺序，一次提交整个有序 id 列表）。
/// params: { ordered_ids: string[] } —— 必须恰好覆盖当前全部 Queued 任务。
pub fn queue_reorder(params: &Value) -> Value {
    let ordered_ids: Vec<String> = match params.get("ordered_ids").and_then(Value::as_array) {
        Some(arr) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect(),
        None => {
            return json!({ "ok": false, "code": "INVALID_REQUEST", "error": "ordered_ids 须为字符串数组" });
        }
    };
    let mut q = task_queue::global()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !q.reorder(&ordered_ids) {
        return json!({
            "ok": false,
            "code": "QUEUE_INVALID_REORDER",
            "error": "重排失败：ordered_ids 必须恰好覆盖当前全部排队中任务（不重复、不遗漏、无未知 id）",
        });
    }
    let items: Vec<Value> = q.list().iter().map(|i| item_view(i)).collect();
    if let Err(error) = q.persist() {
        return json!({
            "ok": false,
            "code": "QUEUE_PERSIST_FAILED",
            "error": format!("调度顺序已写入内存，但持久化失败：{error}"),
            "items": items,
            "memoryChanged": true,
            "persisted": false,
        });
    }
    json!({ "ok": true, "items": items, "persisted": true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_serialization::{lock_blocking, unique_temp_path, EnvVarGuard};

    /// 回归（操作型 RPC 假成功）：本进程没有队列执行器，`queue.start` 不得
    /// 把状态改成 running 后返回 `ok:true` —— 那会让前端弹「已开始」，而任务
    /// 永远不会被执行（`TaskQueue::next_pending()` 全仓只有测试引用）。
    #[test]
    fn start_refuses_instead_of_marking_running_without_executor() {
        let _g = lock_blocking();
        let dir = unique_temp_path("queue_rpc_start_no_executor");
        std::fs::create_dir_all(&dir).unwrap();
        let _env = EnvVarGuard::set("MARGUERITE_QUEUE_DB", dir.join("queue.db").as_os_str());

        let enqueued = queue_enqueue(&json!({ "title": "不该假装跑起来", "goal": "g" }));
        assert_eq!(enqueued["ok"], true, "入队应成功: {enqueued}");
        let id = enqueued["id"].as_str().expect("任务 id").to_string();

        let started = queue_start(&json!({ "id": id }));
        assert_eq!(
            started["ok"], false,
            "没有执行器时返回 ok 就是假成功，调用方会据此提示「已开始」: {started}"
        );
        assert_eq!(started["code"], "QUEUE_NO_EXECUTOR", "{started}");

        // 状态不得被伪装成 running：失败的操作不能留下「已开始」的痕迹。
        let listed = queue_list();
        let item = listed["items"]
            .as_array()
            .expect("items")
            .iter()
            .find(|i| i["id"] == json!(id))
            .cloned()
            .expect("任务仍在队列里");
        assert_eq!(
            item["status"], "queued",
            "拒绝启动后状态必须保持排队: {item}"
        );
    }
}
