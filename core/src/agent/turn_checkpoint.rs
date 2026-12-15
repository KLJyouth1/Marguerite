//! 回合级断点：转录 + pending tool call + 副作用序号（fence CAS 落库）。
//!
//! # 为什么需要
//!
//! 长任务有步骤级 checkpoint（`plan::checkpoint`），但**聊天回合**没有：
//! tool call 已发出、结果未回时进程被杀，只能整轮重试（副作用可能执行两次）
//! 或整任务重发。本模块把回合内的「已确定的转录 + 正在执行的那次调用」落成
//! 一份可恢复的断点。
//!
//! 对齐 Rakazo `TurnCheckpoint` 的三要素：
//! - `messages`：本轮已确定的模型转录（含已完成的 assistant / tool 片段）；
//! - `batch`：当前工具批次（全部调用 + 已完成结果 + 下一个待执行下标）；
//! - `effects`：本轮每次**外写**的序号与**与现有工具账本同源**的幂等键。
//!
//! # 恢复语义
//!
//! - 从 checkpoint 继续：恢复转录与批次，只执行未完成的调用，不重跑已完成的轮次；
//! - 已发生的副作用不重放：对非幂等写，恢复时先查 `tools::reliability` 账本；
//!   只有账本明确 `completed` 才允许走「复用结果」路径（由账本层返回缓存，不会真派发），
//!   其余（`started` / `unknown` / 无记录）一律产出 `TOOL_OUTCOME_UNKNOWN` 明确标记；
//! - pending 调用要么完成、要么标记 unknown，绝不静默重放。
//!
//! # fence
//!
//! 每一行 checkpoint 带单调 `fence`；写入是 CAS（`WHERE fence = 自己持有值`）。
//! 恢复/接管会把 fence 抬高，旧 writer 的迟到写入得到 [`SaveOutcome::StaleFence`]，
//! 不会覆盖更新的一轮状态。
//!
//! 存储：`<config_dir>/turn-checkpoints.db`（`MARGUERITE_TURN_CHECKPOINT_DB` 可隔离）。

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;

use crate::types::Message;

/// 一条可序列化的转录消息（`types::Message` 没有 serde，这里做显式线格式，
/// 避免为了 checkpoint 去改公共消息模型的派生契约）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum CheckpointMessage {
    User {
        content: String,
        timestamp: String,
    },
    Assistant {
        content: String,
        thinking: Option<String>,
        timestamp: String,
    },
    System {
        content: String,
        timestamp: String,
    },
    Tool {
        name: String,
        input: String,
        output: String,
        timestamp: String,
        elapsed_ms: Option<u64>,
    },
}

impl From<&Message> for CheckpointMessage {
    fn from(m: &Message) -> Self {
        let ts = m.timestamp().to_rfc3339();
        match m {
            Message::User { content, .. } => CheckpointMessage::User {
                content: content.clone(),
                timestamp: ts,
            },
            Message::Assistant {
                content, thinking, ..
            } => CheckpointMessage::Assistant {
                content: content.clone(),
                thinking: thinking.clone(),
                timestamp: ts,
            },
            Message::System { content, .. } => CheckpointMessage::System {
                content: content.clone(),
                timestamp: ts,
            },
            Message::Tool {
                name,
                input,
                output,
                elapsed_ms,
                ..
            } => CheckpointMessage::Tool {
                name: name.clone(),
                input: input.clone(),
                output: output.clone(),
                timestamp: ts,
                elapsed_ms: *elapsed_ms,
            },
        }
    }
}

fn parse_ts(raw: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|t| t.with_timezone(&chrono::Utc))
        .unwrap_or_else(|_| chrono::Utc::now())
}

impl CheckpointMessage {
    pub fn to_message(&self) -> Message {
        match self {
            CheckpointMessage::User { content, timestamp } => Message::User {
                content: content.clone(),
                timestamp: parse_ts(timestamp),
            },
            CheckpointMessage::Assistant {
                content,
                thinking,
                timestamp,
            } => Message::Assistant {
                content: content.clone(),
                thinking: thinking.clone(),
                timestamp: parse_ts(timestamp),
            },
            CheckpointMessage::System { content, timestamp } => Message::System {
                content: content.clone(),
                timestamp: parse_ts(timestamp),
            },
            CheckpointMessage::Tool {
                name,
                input,
                output,
                timestamp,
                elapsed_ms,
            } => Message::Tool {
                name: name.clone(),
                input: input.clone(),
                output: output.clone(),
                timestamp: parse_ts(timestamp),
                elapsed_ms: *elapsed_ms,
            },
        }
    }
}

/// 一次模型请求的工具调用（与 `model::llm::ToolCall` 对应的稳定快照）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingCall {
    pub id: Option<String>,
    pub name: String,
    pub arguments: String,
}

/// 已完成调用的结果快照（`output` 是**原始**文本，不含 `[工具错误]` 前缀）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolOutcome {
    pub call: PendingCall,
    pub ok: bool,
    pub output: String,
    pub code: Option<String>,
    /// 结果来源：`true` = 恢复时由未知/账本路径产出，不是本次真正执行。
    pub replayed: bool,
}

/// 当前工具批次的进度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchState {
    pub calls: Vec<PendingCall>,
    pub done: Vec<ToolOutcome>,
    /// 下一个待执行的调用下标（等于 `calls.len()` 表示全部执行完、尚未回灌转录）。
    pub next_index: usize,
    /// 本轮的思考链（DeepSeek thinking 模式要求多轮回传）。
    pub thinking: Option<String>,
}

/// 一次外写的副作用序号（幂等键与 `tools::reliability` 同源）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectOccurrence {
    pub seq: u64,
    pub tool: String,
    pub call_id: Option<String>,
    /// `tools::reliability::idempotency_key(scope, tool, args)` 的同一份键。
    pub idem_key: String,
}

/// 回合断点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnCheckpoint {
    pub session: String,
    pub turn: String,
    pub task_id: String,
    pub fence: u64,
    pub status: String,
    pub round: u32,
    pub messages: Vec<CheckpointMessage>,
    pub batch: Option<BatchState>,
    pub effects: Vec<EffectOccurrence>,
    pub updated_at_ms: i64,
}

impl TurnCheckpoint {
    pub const RUNNING: &'static str = "running";
    pub const COMPLETED: &'static str = "completed";

    pub(crate) fn empty(session: &str, turn: &str, task_id: &str, fence: u64) -> Self {
        Self {
            session: session.to_string(),
            turn: turn.to_string(),
            task_id: task_id.to_string(),
            fence,
            status: Self::RUNNING.to_string(),
            round: 0,
            messages: Vec::new(),
            batch: None,
            effects: Vec::new(),
            updated_at_ms: 0,
        }
    }
}

/// 认领结果。
#[derive(Debug, Clone)]
pub enum Claim {
    /// 全新回合：拿到 fence，后续写入用这个值。
    Fresh { fence: u64 },
    /// 有未完成断点：已接管（fence 抬高），调用方按 `checkpoint` 续跑。
    Resumed { checkpoint: Box<TurnCheckpoint> },
    /// 该回合此前已 completed：不续跑（按新回合处理，且不再写断点）。
    Completed,
    /// 另一个 writer 已接管（fence 不匹配）：**不**抢写，本次不落断点。
    Stale,
}

/// 写入结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// 迟到写入：fence 已过期 / 回合已结束 / 已被接管，写入被拒绝。
    StaleFence,
    Failed,
}

/// 断点库（SQLite）。
pub struct TurnCheckpointStore {
    conn: rusqlite::Connection,
}

fn db_path() -> PathBuf {
    if let Ok(p) = std::env::var("MARGUERITE_TURN_CHECKPOINT_DB") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    crate::persistence::config::Config::config_dir().join("turn-checkpoints.db")
}

impl TurnCheckpointStore {
    /// 打开断点库；`None` = 内存库（测试）。
    pub fn open(path: Option<PathBuf>) -> Result<Self, String> {
        let conn = match path {
            Some(p) => {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                rusqlite::Connection::open(&p).map_err(|e| format!("打开回合断点库失败: {e}"))?
            }
            None => rusqlite::Connection::open_in_memory()
                .map_err(|e| format!("创建内存回合断点库失败: {e}"))?,
        };
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("设置回合断点库 busy timeout 失败: {e}"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS turn_checkpoints (
               session_id TEXT NOT NULL,
               turn TEXT NOT NULL,
               task_id TEXT NOT NULL,
               fence INTEGER NOT NULL,
               status TEXT NOT NULL,
               round INTEGER NOT NULL DEFAULT 0,
               messages_json TEXT NOT NULL,
               batch_json TEXT,
               effects_json TEXT NOT NULL DEFAULT '[]',
               updated_at_ms INTEGER NOT NULL,
               PRIMARY KEY (session_id, turn)
             );
             CREATE INDEX IF NOT EXISTS idx_turn_checkpoints_status
               ON turn_checkpoints(status, updated_at_ms);",
        )
        .map_err(|e| format!("建回合断点表失败: {e}"))?;
        Ok(Self { conn })
    }

    /// 默认库：`<config_dir>/turn-checkpoints.db`。
    pub fn open_default() -> Result<Self, String> {
        Self::open(Some(db_path()))
    }

    fn now_ms(&self) -> i64 {
        crate::agent::task_checkpoint::now_ms() as i64
    }

    fn row_to_checkpoint(row: &rusqlite::Row<'_>) -> rusqlite::Result<TurnCheckpoint> {
        fn parse_json<T: DeserializeOwned>(raw: &str, column: usize) -> rusqlite::Result<T> {
            serde_json::from_str(raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    column,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        }

        let messages_json: String = row.get(6)?;
        let batch_json: Option<String> = row.get(COL_BATCH_JSON)?;
        let effects_json: String = row.get(COL_EFFECTS_JSON)?;
        Ok(TurnCheckpoint {
            session: row.get(0)?,
            turn: row.get(1)?,
            task_id: row.get(2)?,
            fence: row.get::<_, i64>(3)? as u64,
            status: row.get(4)?,
            round: row.get::<_, i64>(5)? as u32,
            messages: parse_json(&messages_json, 6)?,
            batch: batch_json
                .as_deref()
                .map(|raw| parse_json(raw, COL_BATCH_JSON))
                .transpose()?,
            effects: parse_json(&effects_json, COL_EFFECTS_JSON)?,
            updated_at_ms: row.get(9)?,
        })
    }

    /// 读取某回合断点（不存在/损坏 → None）。
    pub fn load(&self, session: &str, turn: &str) -> Option<TurnCheckpoint> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT session_id, turn, task_id, fence, status, round,
                        messages_json, batch_json, effects_json, updated_at_ms
                 FROM turn_checkpoints WHERE session_id = ?1 AND turn = ?2",
            )
            .ok()?;
        let mut rows = stmt
            .query_map(rusqlite::params![session, turn], Self::row_to_checkpoint)
            .ok()?;
        rows.next().and_then(|r| r.ok())
    }

    /// 认领某回合：全新 → `Fresh`；有未完成断点 → 抬高 fence 并 `Resumed`。
    ///
    /// fence CAS 保证「同一回合被两个 writer 同时恢复」时只有一个接管成功。
    pub fn claim(&mut self, session: &str, turn: &str, task_id: &str) -> Claim {
        // 顺手清理 7 天前的旧行（completed 与早已无人重试的 running），避免无限增长。
        let cutoff = self.now_ms() - 7 * 24 * 3600 * 1000;
        let _ = self.conn.execute(
            "DELETE FROM turn_checkpoints WHERE updated_at_ms < ?1",
            rusqlite::params![cutoff],
        );
        let Some(existing) = self.load(session, turn) else {
            let fence = self.now_ms().max(1) as u64;
            let cp = TurnCheckpoint::empty(session, turn, task_id, fence);
            let ok = self
                .conn
                .execute(
                    "INSERT INTO turn_checkpoints
                       (session_id, turn, task_id, fence, status, round,
                        messages_json, batch_json, effects_json, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, '[]', NULL, '[]', ?6)",
                    rusqlite::params![
                        cp.session,
                        cp.turn,
                        cp.task_id,
                        fence as i64,
                        TurnCheckpoint::RUNNING,
                        cp.updated_at_ms.max(self.now_ms()),
                    ],
                )
                .is_ok();
            return if ok {
                Claim::Fresh { fence }
            } else {
                Claim::Stale
            };
        };
        if existing.status != TurnCheckpoint::RUNNING {
            return Claim::Completed;
        }
        let new_fence = (existing.fence + 1).max(self.now_ms().max(1) as u64);
        let changed = self
            .conn
            .execute(
                "UPDATE turn_checkpoints SET fence = ?1, task_id = ?2, updated_at_ms = ?3
                 WHERE session_id = ?4 AND turn = ?5 AND fence = ?6 AND status = ?7",
                rusqlite::params![
                    new_fence as i64,
                    task_id,
                    self.now_ms(),
                    session,
                    turn,
                    existing.fence as i64,
                    TurnCheckpoint::RUNNING,
                ],
            )
            .unwrap_or(0);
        if changed == 0 {
            return Claim::Stale;
        }
        let mut cp = existing;
        cp.fence = new_fence;
        cp.task_id = task_id.to_string();
        Claim::Resumed {
            checkpoint: Box::new(cp),
        }
    }

    /// 保存（CAS：只允许持有当前 fence 的 writer 且回合仍在 running）。
    pub fn save(&self, cp: &TurnCheckpoint) -> SaveOutcome {
        let messages = match serde_json::to_string(&cp.messages) {
            Ok(v) => v,
            Err(_) => return SaveOutcome::Failed,
        };
        let batch = cp
            .batch
            .as_ref()
            .and_then(|b| serde_json::to_string(b).ok());
        let effects = match serde_json::to_string(&cp.effects) {
            Ok(v) => v,
            Err(_) => return SaveOutcome::Failed,
        };
        match self.conn.execute(
            "UPDATE turn_checkpoints
             SET task_id = ?1, round = ?2, messages_json = ?3, batch_json = ?4,
                 effects_json = ?5, updated_at_ms = ?6
             WHERE session_id = ?7 AND turn = ?8 AND fence = ?9 AND status = ?10",
            rusqlite::params![
                cp.task_id,
                cp.round as i64,
                messages,
                batch,
                effects,
                self.now_ms(),
                cp.session,
                cp.turn,
                cp.fence as i64,
                TurnCheckpoint::RUNNING,
            ],
        ) {
            Ok(n) if n > 0 => SaveOutcome::Saved,
            Ok(_) => SaveOutcome::StaleFence,
            Err(_) => SaveOutcome::Failed,
        }
    }

    /// 标记回合完成（同一 fence 才能结束；迟到 writer 被拒）。
    pub fn complete(&self, cp: &TurnCheckpoint) -> SaveOutcome {
        let messages = serde_json::to_string(&cp.messages).unwrap_or_else(|_| "[]".into());
        match self.conn.execute(
            "UPDATE turn_checkpoints
             SET status = ?1, round = ?2, messages_json = ?3, effects_json = ?4,
                 updated_at_ms = ?5
             WHERE session_id = ?6 AND turn = ?7 AND fence = ?8 AND status = ?9",
            rusqlite::params![
                TurnCheckpoint::COMPLETED,
                cp.round as i64,
                messages,
                serde_json::to_string(&cp.effects).unwrap_or_else(|_| "[]".into()),
                self.now_ms(),
                cp.session,
                cp.turn,
                cp.fence as i64,
                TurnCheckpoint::RUNNING,
            ],
        ) {
            Ok(n) if n > 0 => SaveOutcome::Saved,
            Ok(_) => SaveOutcome::StaleFence,
            Err(_) => SaveOutcome::Failed,
        }
    }

    /// 所有未完成断点（启动诊断：告诉用户「有几轮可续跑」）。
    pub fn list_running(&self) -> Vec<TurnCheckpoint> {
        let mut stmt = match self.conn.prepare(
            "SELECT session_id, turn, task_id, fence, status, round,
                    messages_json, batch_json, effects_json, updated_at_ms
             FROM turn_checkpoints WHERE status = ?1
             ORDER BY updated_at_ms ASC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(
            rusqlite::params![TurnCheckpoint::RUNNING],
            Self::row_to_checkpoint,
        );
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// 诊断用单行摘要（不含转录）：`(session, turn, pending, effects, updated_at_ms)`。
    pub fn pending_summary(&self, session: &str, turn: &str) -> Option<serde_json::Value> {
        let cp = self.load(session, turn)?;
        Some(json!({
            "session": cp.session,
            "turn": cp.turn,
            "fence": cp.fence,
            "round": cp.round,
            "pending": cp.batch.as_ref().map(|b| b.calls.len().saturating_sub(b.next_index)).unwrap_or(NO_CALLS),
            "done_in_batch": cp.batch.as_ref().map(|b| b.done.len()).unwrap_or(NO_CALLS),
            "effects": cp.effects.len(),
            "status": cp.status,
        }))
    }
}

/// 进程级共享断点库（`None` = 单测或打开失败，静默跳过断点）。
pub type SharedTurnCheckpoint = Arc<Mutex<TurnCheckpointStore>>;

/// 生产用共享实例；单测环境返回 `None`，避免把测试回合写进用户真实库
/// （需要验证断点逻辑的测试应显式 `TurnCheckpointStore::open(temp)`）。
pub fn default_context() -> Option<SharedTurnCheckpoint> {
    static CTX: OnceLock<Option<SharedTurnCheckpoint>> = OnceLock::new();
    CTX.get_or_init(|| {
        if cfg!(test) {
            return None;
        }
        match TurnCheckpointStore::open_default() {
            Ok(store) => Some(Arc::new(Mutex::new(store))),
            Err(e) => {
                tracing::warn!(
                    target: "marguerite.turn_checkpoint",
                    err = %e,
                    "回合断点库打开失败：本轮不落断点（不阻断对话）"
                );
                None
            }
        }
    })
    .clone()
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 检查点表的列下标（与 SELECT 顺序绑定）。
const COL_BATCH_JSON: usize = 7;
const COL_EFFECTS_JSON: usize = 8;
/// 缺失批次时的计数缺省：没有未完成/已完成调用。
const NO_CALLS: usize = 0;

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated() -> PathBuf {
        // 并行测试同毫秒会撞目录（Windows 还会复用 PID）：用进程内自增序号保证唯一。
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "mgt_turn_cp_{}_{}_{}",
            std::process::id(),
            crate::agent::task_checkpoint::now_ms(),
            n
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("turn-checkpoints.db")
    }

    fn sample_messages() -> Vec<CheckpointMessage> {
        vec![
            CheckpointMessage::User {
                content: "开始".into(),
                timestamp: "2026-11-03T00:00:00Z".into(),
            },
            CheckpointMessage::Assistant {
                content: String::new(),
                thinking: Some("先写文件".into()),
                timestamp: "2026-11-03T00:00:01Z".into(),
            },
        ]
    }

    #[test]
    fn save_and_resume_roundtrip() {
        let db = isolated();
        let mut store = TurnCheckpointStore::open(Some(db)).unwrap();
        let Claim::Fresh { fence } = store.claim("s1", "turn-2", "t1") else {
            panic!("首次认领应是 Fresh");
        };
        let mut cp = TurnCheckpoint::empty("s1", "turn-2", "t1", fence);
        cp.messages = sample_messages();
        cp.batch = Some(BatchState {
            calls: vec![PendingCall {
                id: Some("call_1".into()),
                name: "write_file".into(),
                arguments: "{\"path\":\"a.txt\"}".into(),
            }],
            done: Vec::new(),
            next_index: 0,
            thinking: Some("先写文件".into()),
        });
        cp.effects = vec![EffectOccurrence {
            seq: 1,
            tool: "write_file".into(),
            call_id: Some("call_1".into()),
            idem_key: "deadbeefdeadbeef".into(),
        }];
        cp.round = 1;
        assert_eq!(store.save(&cp), SaveOutcome::Saved);

        let resumed = match store.claim("s1", "turn-2", "t1") {
            Claim::Resumed { checkpoint } => checkpoint,
            other => panic!("应有未完成断点，实得 {other:?}"),
        };
        assert_eq!(resumed.messages.len(), 2);
        assert_eq!(resumed.batch.as_ref().unwrap().next_index, 0);
        assert_eq!(resumed.batch.as_ref().unwrap().calls.len(), 1, "pending=1");
        assert_eq!(resumed.effects.len(), 1);
        assert!(resumed.fence > fence, "接管必须抬高 fence");
    }

    /// 负样本：旧 writer 的迟到写入必须被拒，不能覆盖接管后的状态。
    #[test]
    fn stale_fence_write_is_rejected() {
        let db = isolated();
        let mut store = TurnCheckpointStore::open(Some(db)).unwrap();
        let Claim::Fresh { fence: old } = store.claim("s1", "turn-3", "t1") else {
            panic!("Fresh");
        };
        let mut stale = TurnCheckpoint::empty("s1", "turn-3", "t1", old);
        stale.messages = sample_messages();
        assert_eq!(store.save(&stale), SaveOutcome::Saved);

        // 另一个 writer 接管
        let Claim::Resumed { checkpoint } = store.claim("s1", "turn-3", "t1") else {
            panic!("Resumed");
        };
        let mut fresh = checkpoint.clone();
        fresh.round = 7;
        fresh.messages = vec![CheckpointMessage::User {
            content: "接管后".into(),
            timestamp: "2026-11-03T00:00:02Z".into(),
        }];
        assert_eq!(store.save(&fresh), SaveOutcome::Saved);

        // 旧 writer 迟到写入 → 拒绝
        stale.round = 99;
        assert_eq!(store.save(&stale), SaveOutcome::StaleFence);
        let after = store.load("s1", "turn-3").unwrap();
        assert_eq!(after.fence, fresh.fence);
        assert_eq!(after.round, 7, "旧 writer 不得覆盖新状态");
        assert_eq!(after.messages.len(), 1);
    }

    #[test]
    fn completed_turn_is_not_resumed() {
        let db = isolated();
        let mut store = TurnCheckpointStore::open(Some(db)).unwrap();
        let Claim::Fresh { fence } = store.claim("s1", "turn-4", "t1") else {
            panic!("Fresh");
        };
        let cp = TurnCheckpoint::empty("s1", "turn-4", "t1", fence);
        assert_eq!(store.complete(&cp), SaveOutcome::Saved);
        assert!(matches!(
            store.claim("s1", "turn-4", "t1"),
            Claim::Completed
        ));
        assert!(store.list_running().is_empty());
        // 迟到的完成/保存都不得让已完成回合复活
        assert_eq!(store.save(&cp), SaveOutcome::StaleFence);
    }

    #[test]
    fn corrupt_checkpoint_payload_is_not_resumed_as_empty_history() {
        let db = isolated();
        let mut store = TurnCheckpointStore::open(Some(db)).unwrap();
        let Claim::Fresh { fence } = store.claim("s1", "turn-corrupt", "t1") else {
            panic!("Fresh");
        };
        let cp = TurnCheckpoint::empty("s1", "turn-corrupt", "t1", fence);
        assert_eq!(store.save(&cp), SaveOutcome::Saved);
        store
            .conn
            .execute(
                "UPDATE turn_checkpoints SET messages_json = '{broken', effects_json = '{also broken'
                 WHERE session_id = 's1' AND turn = 'turn-corrupt'",
                [],
            )
            .unwrap();
        assert!(store.load("s1", "turn-corrupt").is_none());
        assert!(matches!(
            store.claim("s1", "turn-corrupt", "t1"),
            Claim::Stale
        ));
    }

    #[test]
    fn message_roundtrip_preserves_tool_and_thinking() {
        let msgs = [
            Message::User {
                content: "hi".into(),
                timestamp: chrono::Utc::now(),
            },
            Message::Tool {
                name: "read_file".into(),
                input: "{\"path\":\"x\"}".into(),
                output: "body".into(),
                timestamp: chrono::Utc::now(),
                elapsed_ms: Some(12),
            },
        ];
        let encoded: Vec<CheckpointMessage> = msgs.iter().map(Into::into).collect();
        let restored: Vec<Message> = encoded.iter().map(CheckpointMessage::to_message).collect();
        match &restored[1] {
            Message::Tool {
                name,
                output,
                elapsed_ms,
                ..
            } => {
                assert_eq!(name, "read_file");
                assert_eq!(output, "body");
                assert_eq!(*elapsed_ms, Some(12));
            }
            other => panic!("应还原为 Tool：{other:?}"),
        }
    }
}
