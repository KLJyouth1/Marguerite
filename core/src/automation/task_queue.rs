//! 持久任务队列（M2-C6 Persistent Task Queue）
//!
//! 跨会话 Backlog 队列：任务先入队（排队等待），支持 暂停 / 恢复 / 取消，
//! 生命周期由 SQLite 落盘，进程重启后可跨会话恢复延续。
//!
//! 状态机：
//! ```text
//!            enqueue                start               complete
//!   (none) ────────► Queued ───────────► Running ────────────────► Completed
//!                    │  ▲                │  │
//!          pause / cancel │ resume        │  cancel / fail
//!                    ▼  │                ▼  ▼
//!                  Paused ──────────► Cancelled / Failed
//! ```
//! - `pause`：Queued / Running → Paused
//! - `resume`：Paused → Queued（重新排队等待调度）
//! - `cancel`：Queued / Paused / Running → Cancelled（不可逆）
//! - `fail`：Running / Queued → Failed（记录错误）

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// 队列任务状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QueueStatus {
    /// 排队中（Backlog）
    Queued,
    /// 运行中
    Running,
    /// 已暂停
    Paused,
    /// 已取消
    Cancelled,
    /// 已完成
    Completed,
    /// 失败
    Failed,
}

impl QueueStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            QueueStatus::Queued => "queued",
            QueueStatus::Running => "running",
            QueueStatus::Paused => "paused",
            QueueStatus::Cancelled => "cancelled",
            QueueStatus::Completed => "completed",
            QueueStatus::Failed => "failed",
        }
    }

    pub fn from_key(s: &str) -> Result<QueueStatus, String> {
        match s {
            "queued" => Ok(QueueStatus::Queued),
            "running" => Ok(QueueStatus::Running),
            "paused" => Ok(QueueStatus::Paused),
            "cancelled" => Ok(QueueStatus::Cancelled),
            "completed" => Ok(QueueStatus::Completed),
            "failed" => Ok(QueueStatus::Failed),
            _ => Err(format!("未知队列状态 `{s}`，拒绝按 queued 恢复")),
        }
    }

    /// 仍在活跃生命周期中（可继续演进）
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            QueueStatus::Queued | QueueStatus::Running | QueueStatus::Paused
        )
    }
}

/// 队列中的任务
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueItem {
    /// 任务 ID
    pub id: String,
    /// 展示标题
    pub title: String,
    /// 完整目标
    pub goal: String,
    /// 目标模式
    pub mode: String,
    /// 提交会话
    pub session: String,
    /// 状态
    pub status: QueueStatus,
    /// 优先级（数值越小越先调度）
    pub priority: i32,
    /// 创建时间（毫秒）
    pub created_at_ms: i64,
    /// 最近更新时间（毫秒）
    pub updated_at_ms: i64,
    /// 失败原因
    pub error: Option<String>,
    /// 附加元数据（JSON 字符串）
    pub metadata: String,
}

/// 生产 backlog 硬上限：内存与库中的任务总数（含全部状态）不得超过该值。
///
/// `queue.start` 因本进程没有执行器而被明确拒绝，入队任务因此永远不会自行离开
/// Queued 状态 —— 只靠「淘汰终态」给不出任何上界，必须有硬上限 + 可见拒绝，
/// 否则长跑进程里 backlog 随入队次数线性增长（内存与 SQLite 双份）。
pub const MAX_QUEUE_ITEMS: usize = 512;

/// 终态（completed / failed / cancelled）保留条数上限：超出按 `updated_at_ms`
/// 淘汰最老的。活跃任务（queued / running / paused）永不淘汰。
pub const TERMINAL_RETENTION: usize = 128;

/// 入队被拒绝的原因（拒绝必须可见，不得静默丢弃）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueError {
    /// backlog 已达硬上限，且剩余全部是活跃任务（没有可淘汰的终态条目）。
    BacklogFull {
        /// 当前活跃任务数。
        active: usize,
        /// 硬上限。
        cap: usize,
    },
}

impl std::fmt::Display for QueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueueError::BacklogFull { active, cap } => write!(
                f,
                "队列 backlog 已达上限 {cap}（当前 {active} 条全部处于活跃状态，没有可淘汰的终态任务）；请先取消或清理队列任务"
            ),
        }
    }
}

impl std::error::Error for QueueError {}

/// 持久任务队列
#[derive(Debug, Default)]
pub struct TaskQueue {
    items: Vec<QueueItem>,
    seq: u64,
    /// 已被保留策略淘汰、但尚未从 SQLite 删除的 id；由 [`TaskQueue::persist`] 落盘删除。
    pruned: Vec<String>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl TaskQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// 入队（排队等待）。返回任务 ID。
    ///
    /// backlog 已达 [`MAX_QUEUE_ITEMS`] 且没有可淘汰的终态任务时**拒绝入队**并返回
    /// [`QueueError::BacklogFull`] —— 不静默丢弃，也不返回「看起来成功」的 id。
    pub fn enqueue(
        &mut self,
        title: impl Into<String>,
        goal: impl Into<String>,
        mode: impl Into<String>,
        session: impl Into<String>,
        priority: i32,
    ) -> Result<String, QueueError> {
        self.enforce_retention();
        if self.items.len() >= MAX_QUEUE_ITEMS {
            let active = self.items.iter().filter(|i| i.status.is_active()).count();
            return Err(QueueError::BacklogFull {
                active,
                cap: MAX_QUEUE_ITEMS,
            });
        }
        self.seq += 1;
        let id = format!("q_{}", self.seq);
        let now = now_ms();
        let title_s = title.into();
        let session_s = session.into();
        self.items.push(QueueItem {
            id: id.clone(),
            title: title_s.clone(),
            goal: goal.into(),
            mode: mode.into(),
            session: session_s.clone(),
            status: QueueStatus::Queued,
            priority,
            created_at_ms: now,
            updated_at_ms: now,
            error: None,
            metadata: "{}".into(),
        });
        // M3-D1 产品事件：任务发起
        crate::events::product::emit(
            crate::events::product::TASK_INITIATED,
            &session_s,
            serde_json::json!({ "task_id": id, "title": title_s, "status": "queued" }),
        );
        Ok(id)
    }

    /// 保留策略：终态任务只保留最近 [`TERMINAL_RETENTION`] 条。
    ///
    /// 返回本次淘汰条数；被淘汰的 id 记入 `pruned`，由 [`Self::persist`] 在同一事务里
    /// 从 SQLite 删除 —— 否则淘汰只发生在内存里，库仍然无界增长。
    pub fn enforce_retention(&mut self) -> usize {
        let mut terminal: Vec<(i64, String)> = self
            .items
            .iter()
            .filter(|i| !i.status.is_active())
            .map(|i| (i.updated_at_ms, i.id.clone()))
            .collect();
        terminal.sort();
        let excess = terminal.len().saturating_sub(TERMINAL_RETENTION);
        if excess == 0 {
            return 0;
        }
        let victims: HashSet<String> = terminal
            .into_iter()
            .take(excess)
            .map(|(_, id)| id)
            .collect();
        let before = self.items.len();
        self.pruned.extend(victims.iter().cloned());
        self.items.retain(|i| !victims.contains(&i.id));
        before - self.items.len()
    }

    /// 可观测：当前 backlog 条数（含全部状态）。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 可观测：当前活跃（queued / running / paused）任务数。
    pub fn active_len(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_active()).count()
    }

    /// 开始执行：Queued → Running
    pub fn start(&mut self, id: &str) -> bool {
        self.transition(
            id,
            |s| matches!(s, QueueStatus::Queued),
            QueueStatus::Running,
            None,
        )
    }

    /// 暂停：Queued / Running → Paused
    pub fn pause(&mut self, id: &str) -> bool {
        let i = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        match i.status {
            QueueStatus::Queued | QueueStatus::Running => {
                i.status = QueueStatus::Paused;
                i.updated_at_ms = now_ms();
                true
            }
            _ => false,
        }
    }

    /// 恢复：Paused → Queued（重新排队）
    pub fn resume(&mut self, id: &str) -> bool {
        let i = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        if i.status == QueueStatus::Paused {
            i.status = QueueStatus::Queued;
            i.updated_at_ms = now_ms();
            true
        } else {
            false
        }
    }

    /// 取消：Queued / Paused / Running → Cancelled（不可逆）
    pub fn cancel(&mut self, id: &str) -> bool {
        let i = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        if i.status.is_active() {
            i.status = QueueStatus::Cancelled;
            i.updated_at_ms = now_ms();
            // M3-D1 产品事件：任务取消
            crate::events::product::emit(
                crate::events::product::TASK_CANCELLED,
                &i.session,
                serde_json::json!({ "task_id": id }),
            );
            true
        } else {
            false
        }
    }

    /// 完成：Running → Completed
    pub fn complete(&mut self, id: &str) -> bool {
        let session = self
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.session.clone());
        let ok = self.transition(
            id,
            |s| s == QueueStatus::Running,
            QueueStatus::Completed,
            None,
        );
        if ok {
            // M3-D1 产品事件：任务完成
            crate::events::product::emit(
                crate::events::product::TASK_COMPLETED,
                &session.unwrap_or_default(),
                serde_json::json!({ "task_id": id, "status": "completed" }),
            );
        }
        ok
    }

    /// 失败：Running / Queued → Failed
    pub fn fail(&mut self, id: &str, err: impl Into<String>) -> bool {
        let msg = err.into();
        let session = self
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.session.clone());
        let i = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        match i.status {
            QueueStatus::Running | QueueStatus::Queued => {
                i.status = QueueStatus::Failed;
                i.error = Some(msg.clone());
                i.updated_at_ms = now_ms();
                // M3-D1 产品事件：任务失败
                crate::events::product::emit(
                    crate::events::product::TASK_FAILED,
                    &session.unwrap_or_default(),
                    serde_json::json!({ "task_id": id, "error": msg }),
                );
                true
            }
            _ => false,
        }
    }

    fn transition(
        &mut self,
        id: &str,
        from: impl Fn(QueueStatus) -> bool,
        to: QueueStatus,
        err: Option<String>,
    ) -> bool {
        let i = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => i,
            None => return false,
        };
        if from(i.status) {
            i.status = to;
            i.error = err;
            i.updated_at_ms = now_ms();
            true
        } else {
            false
        }
    }

    /// 下一个待调度任务（优先级最高 → 队列最老；仅 Queued）
    pub fn next_pending(&self) -> Option<&QueueItem> {
        self.items
            .iter()
            .filter(|i| i.status == QueueStatus::Queued)
            .min_by_key(|i| (i.priority, i.created_at_ms, i.id.clone()))
    }

    /// 调整调度顺序：与相邻待调度（Queued）任务交换优先级。
    /// `up=true` 上移一步（提高优先级、往前插队）；`up=false` 下移一步（让位）。
    /// 仅对 Queued 任务且存在相邻 Queued 时生效；返回是否发生交换。
    pub fn move_step(&mut self, id: &str, up: bool) -> bool {
        let mut order: Vec<(String, i32, i64)> = self
            .items
            .iter()
            .filter(|i| i.status == QueueStatus::Queued)
            .map(|i| (i.id.clone(), i.priority, i.created_at_ms))
            .collect();
        // 调度序 =（优先级, 入队时间, id），与 next_pending / list 三者口径完全一致。
        // 少了 id 这一级时，同优先级且同毫秒入队的两条任务会按「插入顺序」参与
        // 相邻判定，而列表与 next_pending 按 id 排序 —— 用户点「上移」换到的
        // 可能不是界面上它上面那条。
        order.sort_by_key(|(id, p, c)| (*p, *c, id.clone()));
        if order.is_empty() {
            return false;
        }
        let pos = order
            .iter()
            .position(|(oid, _, _)| oid == id)
            .unwrap_or(usize::MAX);
        if pos == usize::MAX {
            return false;
        }
        let target = if up {
            pos.checked_sub(1).unwrap_or(usize::MAX)
        } else {
            if pos + 1 >= order.len() {
                usize::MAX
            } else {
                pos + 1
            }
        };
        if target == usize::MAX {
            return false;
        }
        let cur = order[pos].clone();
        let other = order[target].clone();
        if cur.0 == other.0 {
            return false;
        }
        for i in self
            .items
            .iter_mut()
            .filter(|i| i.id == cur.0 || i.id == other.0)
        {
            if i.status != QueueStatus::Queued {
                return false;
            }
        }

        // 同优先级时互换 priority 不会改变调度序（排序键 (priority, created_at, id)
        // 完全相等），若只互换就返回 true，前端「上移/下移」在默认入队参数
        // （queue.enqueue 的 priority 默认 5，全部任务同档）下点了没反应。
        // 这里按「目标调度序」对全部 Queued 重编号：只改排序值，不改任何任务
        // 的相对先后，也不改非 Queued 任务。
        if cur.1 == other.1 {
            let mut ids: Vec<String> = order.iter().map(|(id, _, _)| id.clone()).collect();
            ids.swap(pos, target);
            let now = now_ms();
            for (rank, id) in ids.iter().enumerate() {
                if let Some(item) = self.items.iter_mut().find(|i| &i.id == id) {
                    item.priority = rank as i32;
                    item.updated_at_ms = now;
                }
            }
            return true;
        }

        let i1 = self.items.iter_mut().find(|i| i.id == cur.0).unwrap();
        i1.priority = other.1;
        i1.updated_at_ms = now_ms();
        let i2 = self.items.iter_mut().find(|i| i.id == other.0).unwrap();
        i2.priority = cur.1;
        i2.updated_at_ms = now_ms();
        true
    }

    /// 批量重排：一次提交整个目标调度序（拖拽落定的终局顺序）。
    ///
    /// `ordered_ids` 必须恰好覆盖当前全部 Queued 任务（不重复、不遗漏、无未知 id），
    /// 否则整体拒绝（返回 false，不写任何任务），避免出现「半个新顺序」的中间态。
    /// 通过校验后按传入下标把 Queued 任务的 priority 重编为 0..n-1 并刷新 updated_at_ms，
    /// 使 [`Self::list`] / [`Self::next_pending`] 的渲染序与调度序精确等于传入顺序；
    /// 非 Queued 任务一律不动。priority 字段即由此承担「持久化顺序列」的角色，
    /// 经 [`Self::persist`] 落盘、[`Self::restore`] 回读后顺序不变。
    pub fn reorder(&mut self, ordered_ids: &[String]) -> bool {
        let current: HashSet<&str> = self
            .items
            .iter()
            .filter(|i| i.status == QueueStatus::Queued)
            .map(|i| i.id.as_str())
            .collect();
        let incoming: HashSet<&str> = ordered_ids.iter().map(String::as_str).collect();
        if incoming.len() != ordered_ids.len() || incoming != current {
            return false;
        }
        let now = now_ms();
        for (rank, id) in ordered_ids.iter().enumerate() {
            if let Some(item) = self.items.iter_mut().find(|i| &i.id == id) {
                item.priority = rank as i32;
                item.updated_at_ms = now;
            }
        }
        true
    }

    /// 全部任务（调度顺序：优先级 → 入队时间 → id）
    ///
    /// 与 [`Self::next_pending`] 使用同一排序键。前端队列表格按此顺序渲染，
    /// 「下一个执行」标识（渲染序第一个 Queued）才等于真实调度决策，而非仅仅
    /// 是渲染顺序的假象；「上移/下移」也因此在界面上真实可见。
    pub fn list(&self) -> Vec<&QueueItem> {
        let mut v: Vec<&QueueItem> = self.items.iter().collect();
        v.sort_by_key(|i| (i.priority, i.created_at_ms, i.id.clone()));
        v
    }

    /// 按 id 取任务
    pub fn get(&self, id: &str) -> Option<&QueueItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

// ---------------------------------------------------------------------------
// SQLite 持久化（跨会话 Backlog 保留；rusqlite bundled）
// ---------------------------------------------------------------------------

/// 队列库路径（`~/.marguerite/task_queue.db`；测试可用 `MARGUERITE_QUEUE_DB` 覆盖）
pub fn sqlite_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MARGUERITE_QUEUE_DB") {
        if !p.trim().is_empty() {
            return std::path::PathBuf::from(p);
        }
    }
    crate::persistence::config::Config::config_dir().join("task_queue.db")
}

mod db {
    pub fn open() -> Result<rusqlite::Connection, Box<dyn std::error::Error + Send + Sync>> {
        let path = super::sqlite_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let db = rusqlite::Connection::open(&path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS queue_items (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                goal TEXT NOT NULL,
                mode TEXT NOT NULL,
                session TEXT NOT NULL,
                status TEXT NOT NULL,
                priority INTEGER NOT NULL,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                error TEXT,
                metadata TEXT NOT NULL
            );",
        )?;
        Ok(db)
    }
}

impl TaskQueue {
    /// 持久化全部任务到 SQLite（单事务批量 upsert + 删除已被保留策略淘汰的行）。
    pub fn persist(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = db::open()?;
        let tx = conn.transaction()?;
        {
            let mut upsert = tx.prepare(
                "INSERT INTO queue_items
                    (id, title, goal, mode, session, status, priority,
                     created_at_ms, updated_at_ms, error, metadata)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                    title=excluded.title, goal=excluded.goal, mode=excluded.mode,
                    session=excluded.session, status=excluded.status, priority=excluded.priority,
                    created_at_ms=excluded.created_at_ms, updated_at_ms=excluded.updated_at_ms,
                    error=excluded.error, metadata=excluded.metadata",
            )?;
            for i in &self.items {
                upsert.execute(rusqlite::params![
                    i.id,
                    i.title,
                    i.goal,
                    i.mode,
                    i.session,
                    i.status.as_str(),
                    i.priority,
                    i.created_at_ms,
                    i.updated_at_ms,
                    i.error,
                    i.metadata
                ])?;
            }
            if !self.pruned.is_empty() {
                let mut del = tx.prepare("DELETE FROM queue_items WHERE id = ?1")?;
                for id in &self.pruned {
                    del.execute(rusqlite::params![id])?;
                }
            }
        }
        tx.commit()?;
        self.pruned.clear();
        Ok(())
    }

    /// 从 SQLite 恢复全部任务（已有 id 不覆盖）。
    pub fn restore(&mut self) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let rows: Vec<QueueItem> = {
            let conn = db::open()?;
            let mut stmt = conn.prepare(
                "SELECT id, title, goal, mode, session, status, priority,
                        created_at_ms, updated_at_ms, error, metadata
                 FROM queue_items",
            )?;
            let mapped = stmt.query_map([], |row| {
                let raw_status = row.get::<_, String>(5)?;
                let status = QueueStatus::from_key(&raw_status).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        5,
                        rusqlite::types::Type::Text,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, error)),
                    )
                })?;
                Ok(QueueItem {
                    id: row.get::<_, String>(0)?,
                    title: row.get::<_, String>(1)?,
                    goal: row.get::<_, String>(2)?,
                    mode: row.get::<_, String>(3)?,
                    session: row.get::<_, String>(4)?,
                    status,
                    priority: row.get::<_, i32>(6)?,
                    created_at_ms: row.get::<_, i64>(7)?,
                    updated_at_ms: row.get::<_, i64>(8)?,
                    error: row.get::<_, Option<String>>(9)?,
                    metadata: row.get::<_, String>(10)?,
                })
            })?;
            let mut v = Vec::new();
            for row in mapped {
                v.push(row?);
            }
            v
        };
        let mut loaded = 0;
        for i in rows {
            if !self.items.iter().any(|x| x.id == i.id) {
                if let Ok(n) = i.id.trim_start_matches("q_").parse::<u64>() {
                    self.seq = self.seq.max(n);
                }
                self.items.push(i);
                loaded += 1;
            }
        }
        // 恢复后立刻套用保留策略并把淘汰项从库里删掉 —— 否则重启只是把无界增长
        // 从内存搬进 SQLite，磁盘侧依旧线性增长。
        if self.enforce_retention() > 0 {
            self.persist()?;
        }
        Ok(loaded)
    }
}

// ---------------------------------------------------------------------------
// 全局单例（网关 RPC / 前端队列视图用）
// ---------------------------------------------------------------------------

static QUEUE: OnceLock<Mutex<TaskQueue>> = OnceLock::new();

/// 进程级全局任务队列
pub fn global() -> &'static Mutex<TaskQueue> {
    QUEUE.get_or_init(|| Mutex::new(TaskQueue::new()))
}

/// 启动时恢复跨会话 Backlog（由 `main::run_main` 在进入 CLI/TUI/网关前调用一次；
/// 幂等，失败留下可观测日志）。
pub fn restore_global() -> usize {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    match g.restore() {
        Ok(count) => count,
        Err(error) => {
            tracing::warn!(%error, "任务队列恢复失败，本次按空队列启动");
            0
        }
    }
}

/// 任务视图（供 RPC / WebUI）
pub fn item_view(i: &QueueItem) -> serde_json::Value {
    serde_json::json!({
        "id": i.id,
        "title": i.title,
        "goal": i.goal,
        "mode": i.mode,
        "session": i.session,
        "status": i.status.as_str(),
        "priority": i.priority,
        "created_at_ms": i.created_at_ms,
        "updated_at_ms": i.updated_at_ms,
        "error": i.error,
        "metadata": i.metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SQLite 测试依赖进程级环境变量 + 全局态，串行执行。
    static QUEUE_TESTS_LOCK: Mutex<()> = Mutex::new(());

    /// 串行化别名：新测试统一用 `lock_tests()`。
    fn lock_tests() -> std::sync::MutexGuard<'static, ()> {
        QUEUE_TESTS_LOCK.lock().unwrap()
    }

    /// 返回 (db 路径, 环境变量守卫)。守卫 Drop 时清除 `MARGUERITE_QUEUE_DB` 覆盖。
    fn with_temp_db(
        tag: &str,
    ) -> (
        std::path::PathBuf,
        crate::tests::test_serialization::EnvVarGuard,
    ) {
        let dir =
            std::env::temp_dir().join(format!("marguerite_queue_t_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("queue.db");
        let guard = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_QUEUE_DB",
            path.as_os_str(),
        );
        (path, guard)
    }

    /// 回归：backlog 必须有硬上限，且满载拒绝必须可见（不静默丢弃）。
    ///
    /// 旧实现 `items` 只 push 从不淘汰，且 `queue.start` 因无执行器被拒绝 —— 入队任务
    /// 永远停在 Queued，backlog 随入队次数线性增长（内存与 SQLite 双份）。
    #[test]
    fn backlog_is_bounded_and_full_refusal_is_visible() {
        let mut q = TaskQueue::new();
        for _ in 0..MAX_QUEUE_ITEMS {
            q.enqueue("t", "g", "agent", "s", 5).unwrap();
        }
        assert_eq!(q.len(), MAX_QUEUE_ITEMS, "前置条件：灌满硬上限");
        assert_eq!(
            q.active_len(),
            MAX_QUEUE_ITEMS,
            "前置条件：全部处于活跃状态，无可淘汰项"
        );

        let refused = q.enqueue("溢出", "g", "agent", "s", 5);
        assert_eq!(
            refused,
            Err(QueueError::BacklogFull {
                active: MAX_QUEUE_ITEMS,
                cap: MAX_QUEUE_ITEMS,
            }),
            "backlog 满载必须明确拒绝，而不是静默丢弃或继续增长"
        );
        assert_eq!(q.len(), MAX_QUEUE_ITEMS, "拒绝入队不得改变队列长度");
    }

    /// 回归：终态任务必须按条数上限淘汰，且淘汰项要从 SQLite 里真的删掉。
    #[test]
    fn terminal_items_are_evicted_and_deleted_from_sqlite() {
        let _g = lock_tests();
        let (db, _env) = with_temp_db("terminal_retention");

        let mut q = TaskQueue::new();
        let mut ids = Vec::new();
        for _ in 0..(TERMINAL_RETENTION + 20) {
            let id = q.enqueue("t", "g", "agent", "s", 5).unwrap();
            q.start(&id);
            q.complete(&id);
            ids.push(id);
        }
        // `enqueue` 本身就会先套一次保留策略，所以循环结束时终态只超出 1 条。
        assert_eq!(
            q.enforce_retention(),
            1,
            "超出保留条数的终态任务必须被淘汰（enqueue 已增量淘汰其余部分）"
        );
        assert_eq!(q.len(), TERMINAL_RETENTION);
        assert!(q.get(&ids[0]).is_none(), "最老的终态任务必须被淘汰");

        q.persist().unwrap();
        let conn = rusqlite::Connection::open(&db).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            rows as usize, TERMINAL_RETENTION,
            "被淘汰的终态任务必须从 SQLite 删除，否则磁盘侧仍无界增长"
        );
    }

    /// 回归：恢复后必须立刻套用保留策略并回写库，不能把无界增长搬进磁盘。
    #[test]
    fn restore_applies_retention_and_rewrites_db() {
        let _g = lock_tests();
        let (db, _env) = with_temp_db("restore_retention");

        let mut q = TaskQueue::new();
        for _ in 0..(TERMINAL_RETENTION + 15) {
            let id = q.enqueue("t", "g", "agent", "s", 5).unwrap();
            q.start(&id);
            q.fail(&id, "boom");
        }
        q.persist().unwrap();

        let mut restored = TaskQueue::new();
        restored.restore().unwrap();
        assert_eq!(
            restored.len(),
            TERMINAL_RETENTION,
            "恢复后必须套用保留策略，实际 {} 条（上限 {}）",
            restored.len(),
            TERMINAL_RETENTION
        );
        let conn = rusqlite::Connection::open(&db).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows as usize, TERMINAL_RETENTION);
    }

    #[test]
    fn enqueue_lists_backlog() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        let a = q.enqueue("整理文档", "t1", "agent", "s1", 5).unwrap();
        let b = q.enqueue("生成报告", "t2", "executor", "s1", 1).unwrap();
        assert_eq!(q.len(), 2);
        assert_ne!(a, b);
        assert_eq!(q.get(&a).unwrap().status, QueueStatus::Queued);
        // priority 1 的先进
        assert_eq!(q.next_pending().unwrap().id, b);
    }

    #[test]
    fn lifecycle_start_pause_resume_cancel() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        let id = q.enqueue("x", "g", "agent", "s", 1).unwrap();
        assert!(q.start(&id));
        assert_eq!(q.get(&id).unwrap().status, QueueStatus::Running);
        assert!(q.pause(&id));
        assert_eq!(q.get(&id).unwrap().status, QueueStatus::Paused);
        // 暂停状态下 start 失败
        assert!(!q.start(&id));
        assert!(q.resume(&id));
        assert_eq!(q.get(&id).unwrap().status, QueueStatus::Queued);
        assert!(q.cancel(&id));
        assert_eq!(q.get(&id).unwrap().status, QueueStatus::Cancelled);
        // Cancelled 后不可再演进
        assert!(!q.start(&id));
        assert!(!q.pause(&id));
        assert!(!q.cancel(&id));
    }

    #[test]
    fn complete_and_fail() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        let ok = q.enqueue("ok", "g", "agent", "s", 0).unwrap();
        assert!(q.start(&ok));
        assert!(q.complete(&ok));
        assert_eq!(q.get(&ok).unwrap().status, QueueStatus::Completed);

        let bad = q.enqueue("bad", "g", "agent", "s", 0).unwrap();
        assert!(q.start(&bad));
        assert!(q.fail(&bad, "磁盘不足"));
        assert_eq!(q.get(&bad).unwrap().status, QueueStatus::Failed);
        assert_eq!(q.get(&bad).unwrap().error.as_deref(), Some("磁盘不足"));
    }

    #[test]
    fn unknown_id_operations_fail() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        assert!(!q.start("q_zzz"));
        assert!(!q.pause("q_zzz"));
        assert!(!q.resume("q_zzz"));
        assert!(!q.cancel("q_zzz"));
        assert!(!q.complete("q_zzz"));
        assert!(!q.fail("q_zzz", "e"));
        assert!(q.next_pending().is_none());
    }

    #[test]
    fn next_pending_prefers_priority_then_oldest() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        q.enqueue("low", "g", "agent", "s", 9).unwrap();
        q.enqueue("high", "g", "agent", "s", 1).unwrap();
        q.enqueue("mid", "g", "agent", "s", 5).unwrap();
        assert_eq!(q.next_pending().unwrap().title, "high");
        // 已完成的不参与调度
        let done = q.enqueue("done", "g", "agent", "s", 0).unwrap();
        assert!(q.start(&done));
        assert!(q.complete(&done));
        assert_eq!(q.next_pending().unwrap().title, "high");
    }

    #[test]
    fn move_step_reorders_queued_priority() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let mut q = TaskQueue::new();
        let a = q.enqueue("a", "g", "agent", "s", 3).unwrap();
        let b = q.enqueue("b", "g", "agent", "s", 2).unwrap();
        let c = q.enqueue("c", "g", "agent", "s", 1).unwrap();
        assert_eq!(q.next_pending().unwrap().id, c);
        // b 上移一步 → b 与 c 交换优先级，b 成为最优先
        assert!(q.move_step(&b, true));
        assert_eq!(q.next_pending().unwrap().id, b);
        // a 上移一步 → a 与 c 交换优先级，a 领先于 c
        assert!(q.move_step(&a, true));
        assert_eq!(q.next_pending().unwrap().id, b);
        // 最优先的 b 不能再上移
        assert!(!q.move_step(&b, true));
        assert_eq!(q.next_pending().unwrap().id, b);
        // b 下移一步 → 让位于 a
        assert!(q.move_step(&b, false));
        assert_eq!(q.next_pending().unwrap().id, a);
        // 不存在/非 Queued 的任务不可调整顺序
        assert!(!q.move_step("q_zzz", true));
        let done = q.enqueue("done", "g", "agent", "s", 0).unwrap();
        assert!(q.start(&done));
        assert!(q.complete(&done));
        assert!(!q.move_step(&done, true));
    }

    /// 回归：默认入队参数（priority 全为 5）下「上移/下移」必须真实生效。
    ///
    /// 只互换 priority 的话：同档任务互换后排序键完全不变，函数却返回 true，
    /// 前端点击后队列纹丝不动，也没有任何错误提示。
    #[test]
    fn move_step_works_when_all_queued_share_priority() {
        let _g = lock_tests();
        let mut q = TaskQueue::new();
        let a = q.enqueue("a", "g", "agent", "s", 5).unwrap();
        let _b = q.enqueue("b", "g", "agent", "s", 5).unwrap();
        let c = q.enqueue("c", "g", "agent", "s", 5).unwrap();
        assert_eq!(q.next_pending().unwrap().id, a, "同档按入队顺序 FIFO");

        // c 上移一步 → 排到 b 之前，仍在 a 之后
        assert!(q.move_step(&c, true));
        assert_eq!(q.next_pending().unwrap().id, a);
        // 再上移一步 → c 成为最优先
        assert!(q.move_step(&c, true));
        assert_eq!(
            q.next_pending().unwrap().id,
            c,
            "同档上移必须真实改变调度序"
        );
        // 列表顺序（前端队列表格的渲染序）必须跟着变，否则用户看到「点了没用」
        assert_eq!(q.list()[0].id, c, "队列表格的首行必须是新的最优先任务");
        // 已最优先，不能再上移
        assert!(!q.move_step(&c, true));
        // 下移一步 → 让位于 a
        assert!(q.move_step(&c, false));
        assert_eq!(q.next_pending().unwrap().id, a);
    }

    /// 回归：同优先级且同毫秒入队时，「上移」必须按界面显示的相邻关系移动。
    ///
    /// 旧实现的内部排序键少了 id 一级，于是按插入顺序判定相邻；而列表与
    /// next_pending 按 id 排序。两条任务同毫秒入队时会换错对象，甚至
    /// 在最上面那条上返回「不可移动」。
    #[test]
    fn move_step_uses_same_order_as_list_when_timestamps_tie() {
        let _g = lock_tests();
        let mut q = TaskQueue::new();
        // 插入顺序 q_2 → q_10，但字典序 q_10 < q_2，两者 created_at 完全相同
        for id in ["q_2", "q_10"] {
            q.items.push(QueueItem {
                id: id.to_string(),
                title: id.to_string(),
                goal: String::new(),
                mode: "agent".to_string(),
                session: "s".to_string(),
                status: QueueStatus::Queued,
                priority: 5,
                created_at_ms: 1_000,
                updated_at_ms: 1_000,
                error: None,
                metadata: "{}".to_string(),
            });
        }
        assert_eq!(q.list()[0].id, "q_10", "列表口径按 id 破同毫秒");
        assert!(
            q.move_step("q_2", true),
            "q_2 在列表里排第二，上移必须可执行"
        );
        assert_eq!(q.list()[0].id, "q_2", "上移后必须成为列表首行");
    }

    /// 批量重排：恰好覆盖全部 Queued 时按传入顺序重编，持久化后回读顺序不变。
    #[test]
    fn reorder_rewrites_order_and_survives_restore() {
        let _g = lock_tests();
        let (path, _db_env) = with_temp_db("queue-reorder-persist");
        {
            let mut q = TaskQueue::new();
            let a = q.enqueue("a", "g", "agent", "s", 5).unwrap();
            let b = q.enqueue("b", "g", "agent", "s", 5).unwrap();
            let c = q.enqueue("c", "g", "agent", "s", 5).unwrap();
            // 非 Queued 任务不参与重排、不被改动
            let running = q.enqueue("run", "g", "agent", "s", 9).unwrap();
            assert!(q.start(&running));
            // 拖拽终局：c 提到最前，b 次之，a 垫底
            assert!(q.reorder(&[c.clone(), b.clone(), a.clone()]));
            assert_eq!(q.next_pending().unwrap().id, c);
            let listed: Vec<&str> = q
                .list()
                .iter()
                .filter(|i| i.status == QueueStatus::Queued)
                .map(|i| i.id.as_str())
                .collect();
            assert_eq!(listed, vec![c.as_str(), b.as_str(), a.as_str()]);
            assert_eq!(q.get(&running).unwrap().priority, 9, "非 Queued 任务不动");
            q.persist().unwrap();
        }
        // 重启回读：调度序必须与重排后完全一致（刷新不丢、重启不丢）
        let mut restored = TaskQueue::new();
        restored.restore().unwrap();
        let ids: Vec<&str> = restored
            .list()
            .iter()
            .filter(|i| i.status == QueueStatus::Queued)
            .map(|i| i.id.as_str())
            .collect();
        assert_eq!(ids, vec!["q_3", "q_2", "q_1"]);
        assert_eq!(restored.next_pending().unwrap().id, "q_3");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// 拒绝不完整/越界的重排请求：重复、遗漏、未知 id 一律整体不动。
    #[test]
    fn reorder_rejects_incomplete_or_unknown_sets() {
        let _g = lock_tests();
        let mut q = TaskQueue::new();
        let a = q.enqueue("a", "g", "agent", "s", 5).unwrap();
        let b = q.enqueue("b", "g", "agent", "s", 5).unwrap();
        let original: Vec<String> = q.list().iter().map(|i| i.id.clone()).collect();
        // 遗漏 b
        assert!(!q.reorder(std::slice::from_ref(&a)));
        // 重复 a
        assert!(!q.reorder(&[a.clone(), a.clone()]));
        // 未知 id
        assert!(!q.reorder(&[a.clone(), b.clone(), "q_zzz".into()]));
        // 空请求（当前有 Queued，不允许清空）
        assert!(!q.reorder(&[]));
        let after: Vec<String> = q.list().iter().map(|i| i.id.clone()).collect();
        assert_eq!(after, original, "非法重排必须整体不动");
    }

    #[test]
    fn persists_and_restores_across_sessions() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let (path, _db_env) = with_temp_db("p1");
        {
            let mut q = TaskQueue::new();
            let id = q
                .enqueue("跨会话任务", "goal1", "bloom", "sess_a", 3)
                .unwrap();
            assert!(q.pause(&id));
            q.persist().unwrap();
        }
        let mut q2 = TaskQueue::new();
        let n = q2.restore().unwrap();
        assert_eq!(n, 1);
        let item = q2.get("q_1").unwrap();
        assert_eq!(item.title, "跨会话任务");
        assert_eq!(item.status, QueueStatus::Paused); // 暂停态跨会话保留
                                                      // 恢复后可继续生命周期
        assert!(q2.resume("q_1"));
        assert_eq!(q2.get("q_1").unwrap().status, QueueStatus::Queued);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn restore_rejects_unknown_status_instead_of_requeueing_it() {
        let _g = lock_tests();
        let (path, _db_env) = with_temp_db("queue-unknown-status");
        {
            let mut q = TaskQueue::new();
            q.enqueue("不能悄悄重排", "goal", "agent", "s", 0).unwrap();
            q.persist().unwrap();
        }
        let conn = db::open().unwrap();
        conn.execute("UPDATE queue_items SET status = 'mystery'", [])
            .unwrap();
        drop(conn);

        let mut restored = TaskQueue::new();
        let err = restored.restore().expect_err("未知状态必须使恢复失败");
        assert!(format!("{err:?}").contains("未知队列状态"), "{err:?}");
        assert!(restored.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn persists_running_and_completed() {
        let _g = QUEUE_TESTS_LOCK.lock().unwrap();
        let (path, _db_env) = with_temp_db("p2");
        {
            let mut q = TaskQueue::new();
            let a = q.enqueue("run", "g", "agent", "s", 0).unwrap();
            let b = q.enqueue("done", "g", "agent", "s", 0).unwrap();
            assert!(q.start(&a));
            assert!(q.start(&b));
            assert!(q.complete(&b));
            q.persist().unwrap();
        }
        let mut q2 = TaskQueue::new();
        q2.restore().unwrap();
        assert_eq!(q2.get("q_1").unwrap().status, QueueStatus::Running);
        assert_eq!(q2.get("q_2").unwrap().status, QueueStatus::Completed);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
