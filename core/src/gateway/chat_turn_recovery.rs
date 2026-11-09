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
        }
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
            }),
            &self.session,
        ));
        self.bus.publish(Envelope::sessions_changed(
            &self.session,
            "idle",
            "turn_end",
        ));
    }

    fn close_panic(&mut self) {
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

/// 观察一个真实回合任务；只有 `JoinError::is_panic` 进入 panic 收尾。
pub async fn observe_turn<T>(task: JoinHandle<T>, mut recovery: TurnRecovery) -> TurnObservation
where
    T: Send + 'static,
{
    let mut task = AbortOnDrop(task);
    let observed = match (&mut task.0).await {
        Ok(_) => TurnObservation::Finished,
        Err(error) if error.is_panic() => {
            recovery.close_panic();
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
        .busy_timeout(std::time::Duration::from_secs(5))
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
