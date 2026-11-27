//! 普通聊天回合的 panic 观察与统一收尾。
//!
//! 这里只负责 `JoinError::is_panic`：业务 `Result::Err`、网络等待/恢复和用户取消
//! 仍由原回合路径处理，不能统一改写成 panic。`chat.rs` 接入时只需把实际回合的
//! `JoinHandle` 交给 [`observe_turn`]，并用 `with_on_exit` 清运行中任务表。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tokio::task::JoinHandle;

use crate::agent::task_checkpoint::CheckpointStore;
use crate::events::{Envelope, EventBus};

/// 后端稳定错误码；前端可按现有 `session.event.error` 契约消费。
pub const TURN_PANIC_CODE: &str = "TURN_PANIC";
pub const TURN_ABORTED_CODE: &str = "TURN_ABORTED";
/// panic 后 checkpoint 的明确终态：不是成功，也不再是 running。
pub const TURN_INTERRUPTED_STATUS: &str = "interrupted";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnObservation {
    /// JoinHandle 正常返回；返回值中的业务 Err 由原路径处理，不在此改判。
    Finished,
    /// JoinError::is_panic() 为 true，已完成统一收尾。
    Panic,
    /// 非 panic 的 JoinError（典型为 abort）；保留给原取消路径处理。
    Cancelled,
}

type FinishAttempt = Box<dyn FnOnce(&str) + Send + 'static>;

pub struct TurnRecovery {
    bus: Arc<EventBus>,
    session: String,
    turn: Option<String>,
    task_id: String,
    task_checkpoint: Option<CheckpointStore>,
    turn_checkpoint_db: Option<PathBuf>,
    finish_attempt: Option<FinishAttempt>,
    on_exit: Option<Box<dyn FnOnce() + Send + 'static>>,
    /// 外部（卡死看门狗）已经发布过真实失败终态时置位；此后迟到的 abort/panic
    /// 收尾不得再补一条会误导用户的 `aborted` 收据。
    terminal_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// 回合启动时刻（RFC3339）。`chat.rs` 在 spawn 回合前构造本对象，故构造时刻
    /// 即回合起点；终态帧用它补齐 `started_at`，与看门狗/业务失败路径同口径。
    started_at: String,
}

impl TurnRecovery {
    pub fn new(
        bus: Arc<EventBus>,
        session: impl Into<String>,
        turn: Option<impl Into<String>>,
        task_id: impl Into<String>,
    ) -> Self {
        Self {
            bus,
            session: session.into(),
            turn: turn.map(Into::into),
            task_id: task_id.into(),
            task_checkpoint: None,
            turn_checkpoint_db: None,
            finish_attempt: None,
            on_exit: None,
            terminal_flag: None,
            started_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    /// 接入「终态已由他人发布」的互斥标记（卡死看门狗）。
    ///
    /// 生产调用点是 `gateway/chat.rs`；`core/tests/chat_turn_panic.rs` 用 `#[path]`
    /// 单独 include 本文件，那里不含 chat.rs，于是该方法在该目标里必然「未被使用」。
    /// 不加这个 allow 会让 `--all-targets` 的 dead_code 变成假红。
    #[allow(dead_code)]
    pub fn with_terminal_flag(mut self, flag: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.terminal_flag = Some(flag);
        self
    }

    fn already_terminal(&self) -> bool {
        self.terminal_flag
            .as_ref()
            .is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub fn with_task_checkpoint(mut self, store: CheckpointStore) -> Self {
        self.task_checkpoint = Some(store);
        self
    }

    pub fn with_turn_checkpoint_db(mut self, path: PathBuf) -> Self {
        self.turn_checkpoint_db = Some(path);
        self
    }

    /// 接入现有 `turn_attempts` 落库；保持持久化模块不进入本监督器的依赖面。
    pub fn with_finish_attempt<F>(mut self, finish: F) -> Self
    where
        F: FnOnce(&str) + Send + 'static,
    {
        self.finish_attempt = Some(Box::new(finish));
        self
    }

    /// 所有观察结果都执行；生产接入点用它删除 `ChatRuntimes.tasks` 中的旧句柄。
    pub fn with_on_exit<F>(mut self, exit: F) -> Self
    where
        F: FnOnce() + Send + 'static,
    {
        self.on_exit = Some(Box::new(exit));
        self
    }

    fn close_resources(&mut self, code: &str) {
        // 每一项独立 best-effort：某个持久化收口失败不能阻止其它收口和终态事件。
        if let Some(store) = self.task_checkpoint.take() {
            match store.get(&self.task_id) {
                Some(task) if task.status == "running" => {
                    if store
                        .finalize(&self.task_id, TURN_INTERRUPTED_STATUS)
                        .is_none()
                    {
                        tracing::warn!(
                            task_id = %self.task_id,
                            code,
                            "异常收口时未找到可更新的任务 checkpoint"
                        );
                    }
                }
                Some(_) => {
                    // 已完成/已失败的旧终态不得被迟到的 abort/panic 覆盖。
                }
                None => {
                    tracing::warn!(
                        task_id = %self.task_id,
                        code,
                        "异常收口时未找到可更新的任务 checkpoint"
                    );
                }
            }
        }

        if let (Some(path), Some(turn)) = (self.turn_checkpoint_db.as_deref(), self.turn.as_deref())
        {
            if let Err(error) = interrupt_turn_checkpoint(path, &self.session, turn) {
                tracing::warn!(
                    session = %self.session,
                    turn,
                    error = %error,
                    code,
                    "异常收口回合 checkpoint 失败；仍继续发布终态事件"
                );
            }
        }

        if let Some(finish) = self.finish_attempt.take() {
            finish(code);
        }
        if let Some(report) = crate::agent::energy_budget::finish_turn(&self.session, None) {
            self.bus.publish(Envelope::new(
                crate::events::EventType::Status,
                json!({
                    "kind": "budget.energy",
                    "session_key": &self.session,
                    "key": &self.session,
                    "task_id": &self.task_id,
                    "report": report,
                }),
                &self.session,
            ));
        }
    }

    pub fn close_cancelled(&mut self) {
        // 卡死看门狗已经发布过真实失败终态：这里的 abort 是**收口动作的后果**，
        // 不能再补一条 `reason=aborted`（否则用户先看到「已判定卡死」，
        // 立刻又被覆盖成「已取消」，真实原因丢失）。
        if self.already_terminal() {
            return;
        }
        self.close_resources(TURN_ABORTED_CODE);
        self.bus.publish(Envelope::new(
            crate::events::EventType::Done,
            json!({
                "reason": "aborted",
                "session_key": &self.session,
                "key": &self.session,
                "task_id": &self.task_id,
                "text_snapshot": "",
                "terminal": true,
                "interrupted": true,
                // 与业务失败/看门狗路径对齐：终态帧必须能独立回答「何时开始、
                // 何时结束、原始原因是什么」，前端不必另查数据库。
                "started_at": &self.started_at,
                "finished_at": chrono::Utc::now().to_rfc3339(),
                "raw_error": "turn aborted before completion",
            }),
            &self.session,
        ));
        self.bus.publish(Envelope::sessions_changed(
            &self.session,
            "idle",
            "turn_end",
        ));
    }

    fn close_panic(&mut self, raw_error: &str) {
        if self.already_terminal() {
            return;
        }
        self.close_resources(TURN_PANIC_CODE);
        self.bus.publish(Envelope::error_structured(
            &self.session,
            TURN_PANIC_CODE,
            "回合执行异常中断，已安全收口；可重新发送或重试。",
            json!({
                "task_id": self.task_id,
                "turn": self.turn,
                "terminal": true,
                "interrupted": true,
                "error_class": "panic",
                "started_at": &self.started_at,
                "finished_at": chrono::Utc::now().to_rfc3339(),
                "raw_error": raw_error,
            }),
        ));
        self.bus.publish(Envelope::sessions_changed(
            &self.session,
            "error",
            "turn_end",
        ));
    }
}

/// 外层监督被 abort 时同步中止内层回合；正常结束后 abort 已完成句柄是 no-op。
/// 没有这层包装，嵌套 spawn 会让 `chat.abort` 只杀监督者、实际回合脱离继续运行。
struct AbortOnDrop<T>(JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 读取 panic payload 的文本形态，供终态帧 `raw_error` 使用。
///
/// `panic!("...")` 的 payload 是 `&str` / `String`；`panic_any(42)` 等非字符串
/// payload 明确标注类型，不返回空串（空串会被读成「没有错误」）。
fn panic_payload_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// 观察一个真实回合任务；只有 `JoinError::is_panic` 进入 panic 收尾。
pub async fn observe_turn<T>(task: JoinHandle<T>, mut recovery: TurnRecovery) -> TurnObservation
where
    T: Send + 'static,
{
    let mut task = AbortOnDrop(task);
    let observed = match (&mut task.0).await {
        Ok(_) => TurnObservation::Finished,
        Err(error) if error.is_panic() => {
            // 取真实 panic payload 作为 raw_error，不编造占位文本；非字符串 payload
            //（如 `panic_any(42)`）明确标注类型，避免把空串当「无错误」。
            let raw_error = panic_payload_text(error.into_panic());
            recovery.close_panic(&raw_error);
            TurnObservation::Panic
        }
        Err(_) => {
            recovery.close_cancelled();
            TurnObservation::Cancelled
        }
    };
    if let Some(on_exit) = recovery.on_exit.take() {
        on_exit();
    }
    observed
}

/// 与现有 `turn_checkpoint::db_path` 同路径规则，供 `chat.rs` 一行接入。
pub fn default_turn_checkpoint_db() -> PathBuf {
    if let Ok(path) = std::env::var("MARGUERITE_TURN_CHECKPOINT_DB") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    crate::persistence::config::Config::config_dir().join("turn-checkpoints.db")
}

/// 将指定回合的 running 行收口为 interrupted。
///
/// 独立连接是必要的：现有 `TurnCheckpointStore` 只暴露 `complete(completed)`，把 panic
/// 标成 completed 会谎称成功。这里只更新仍处 running 的同一 `(session, turn)`，不创建
/// 新行、不改 fence、不覆盖 completed；SQLite 自身的 busy timeout 处理并发写入。
fn interrupt_turn_checkpoint(db_path: &Path, session: &str, turn: &str) -> Result<(), String> {
    let connection = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_secs(BUSY_TIMEOUT_SECS))
        .map_err(|e| e.to_string())?;
    let now_ms = crate::agent::task_checkpoint::now_ms() as i64;
    connection
        .execute(
            "UPDATE turn_checkpoints
             SET status = ?1, updated_at_ms = ?2
             WHERE session_id = ?3 AND turn = ?4 AND status = 'running'",
            rusqlite::params![TURN_INTERRUPTED_STATUS, now_ms, session, turn],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 恢复库的锁等待上限（秒）。
use crate::timeouts::BUSY_TIMEOUT_SECS;

#[cfg(test)]
mod tests {
    use super::*;

    fn recovery(bus: Arc<EventBus>) -> TurnRecovery {
        TurnRecovery::new(bus, "sess", Some("turn-1"), "task-1")
    }

    #[test]
    fn cancelled_terminal_carries_timing_and_raw_error() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("sess.done");
        let mut r = recovery(Arc::clone(&bus));
        r.close_cancelled();
        let env = rx.try_recv().expect("应发布 done 终态帧");
        assert_eq!(env.r#type, crate::events::EventType::Done);
        assert_eq!(env.payload["terminal"].as_bool(), Some(true));
        assert_eq!(env.payload["reason"].as_str(), Some("aborted"));
        assert!(env.payload["started_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
        assert!(env.payload["finished_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
        assert_eq!(
            env.payload["raw_error"].as_str(),
            Some("turn aborted before completion")
        );
    }

    #[test]
    fn panic_terminal_carries_panic_payload_as_raw_error() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("sess.error");
        let mut r = recovery(Arc::clone(&bus));
        r.close_panic("boom: index out of bounds");
        let env = rx.try_recv().expect("应发布 error 终态帧");
        assert_eq!(env.r#type, crate::events::EventType::Error);
        assert_eq!(env.payload["terminal"].as_bool(), Some(true));
        assert_eq!(env.payload["error_class"].as_str(), Some("panic"));
        assert_eq!(
            env.payload["raw_error"].as_str(),
            Some("boom: index out of bounds")
        );
        assert!(env.payload["started_at"].as_str().is_some());
        assert!(env.payload["finished_at"].as_str().is_some());
    }

    #[test]
    fn panic_payload_text_reads_str_and_string() {
        assert_eq!(panic_payload_text(Box::new("boom")), "boom");
        assert_eq!(panic_payload_text(Box::new(String::from("bang"))), "bang");
        assert_eq!(
            panic_payload_text(Box::new(7u32)),
            "non-string panic payload"
        );
    }
}
