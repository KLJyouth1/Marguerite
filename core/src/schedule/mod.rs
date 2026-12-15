//! DSH schedule 会话级提醒移植（上游 dsh-schedule 包）
//!
//! 三种触发（对齐上游 ScheduleRecord）：
//! - `after <seconds>`：相对注册时刻的一次性延迟；
//! - `at <ts_ms>`：绝对时刻一次性（必须位于未来，否则 `NotFuture`）；
//! - `every <seconds>`：固定间隔（下限 [`MIN_EVERY_INTERVAL_SECONDS`]，
//!   低于即 `FrequencyTooHigh`）。
//!
//! 状态由台账（SQLite）持有；定时器与提醒是**可弃投影**——`due()` 是纯查询，
//! 扫描驱动可任意重建、错过不补跑（对齐上游「事件日志持有状态，定时器是可弃
//! 投影」）。`every` 重挂载**不枚举积压**：一次性推进到最近一个大于当前时刻
//! 的锚点（对齐上游 `EveryOccurrence` 决策）。
//!
//! 持久化：`<data_dir>/schedule.db`；测试可用 `MARGUERITE_SCHEDULE_DB` 覆盖隔离。

pub mod runner;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 固定间隔提醒的固定下限（秒）——对齐上游 `MIN_EVERY_INTERVAL_SECONDS`。
pub const MIN_EVERY_INTERVAL_SECONDS: u64 = 300;

/// 启动补跑策略：**补一次**（错过的执行合并为一条补发，不枚举积压）。
///
/// 该值是稳定字符串，写进事件载荷与日志，供 UI 展示「错过的那次已补，不会补全部」。
pub const MISSED_CATCH_UP_POLICY: &str = "once";

/// `schedule_runs` 幂等台账的保留天数：超过即删除。
///
/// 台账此前只 INSERT 从不 DELETE —— 每投递一次就多一行，长跑进程里按投递次数
/// 线性增长。幂等性不依赖旧行：一次性提醒一旦 `fired=1` 就不再进 `pending()`，
/// `every` 的 `delivery_key` 含已推进过的 `next_fire_ms`，旧锚点不会再次被 claim。
pub const SCHEDULE_RUNS_RETENTION_DAYS: i64 = 30;

/// `schedule_runs` 保留条数上限（时间窗之外再按条数兜底，只留最近的）。
pub const SCHEDULE_RUNS_MAX_ROWS: i64 = 5_000;

/// 已触发（`fired=1`）一次性提醒的保留天数：超过即删除。
///
/// 未触发的提醒与 `every` 提醒（`fired` 恒为 0）永不清理 —— 它们是活体配置。
pub const FIRED_REMINDERS_RETENTION_DAYS: i64 = 30;

const MS_PER_DAY: i64 = 86_400_000;

/// 清理节流：两次全表清理之间至少间隔这么久。
const PURGE_INTERVAL_MS: i64 = 3_600_000;

/// 一次保留期清理的实际删除量（可观测：证明清理真的发生，而不是静默无操作）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SchedulePurge {
    /// 本次删除的 `schedule_runs` 行数。
    pub runs_deleted: usize,
    /// 本次删除的已触发 `reminders` 行数。
    pub reminders_deleted: usize,
}

/// 一次真正的到期投递（带落库幂等键与补跑标记）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueDelivery {
    /// 触发后的提醒快照（`next_fire_ms` 已推进到未来锚点，仅 `every` 有意义）。
    pub reminder: Reminder,
    /// 落库幂等键：`{reminder_id}@{原 next_fire_ms}`。
    pub delivery_key: String,
    /// 原定触发时刻（幂等键里那个 `next_fire_ms`）。
    pub due_at_ms: i64,
    /// 实际投递时刻。
    pub fired_at_ms: i64,
    /// 是否为「进程停机期间错过、启动时补发」。
    pub missed: bool,
    /// `every` 的下一个未来锚点；一次性为 `None`。
    pub next_fire_ms: Option<i64>,
}

/// 输入错误（对齐上游 `ScheduleInputError` 错误码族）。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScheduleError {
    /// invalid_rule：规则/提示文本无法成为记录
    #[error("无效提醒规则: {0}")]
    InvalidRule(String),
    /// not_future：at 时刻不在未来 / after ≤ 0
    #[error("提醒时刻不在未来")]
    NotFuture,
    /// time_out_of_range：时刻超出可表示范围
    #[error("提醒时刻超出可表示范围")]
    TimeOutOfRange,
    /// frequency_too_high：every 间隔低于 5 分钟下限
    #[error("固定间隔低于下限（{MIN_EVERY_INTERVAL_SECONDS} 秒）")]
    FrequencyTooHigh,
}

/// 触发方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReminderTrigger {
    /// 相对注册时刻的一次性延迟（秒）
    After { seconds: u64 },
    /// 绝对时刻一次性（毫秒时间戳）
    At { ts_ms: i64 },
    /// 固定间隔（秒，≥ 300）
    Every { interval_seconds: u64 },
}

impl ReminderTrigger {
    pub fn kind(&self) -> &'static str {
        match self {
            ReminderTrigger::After { .. } => "after",
            ReminderTrigger::At { .. } => "at",
            ReminderTrigger::Every { .. } => "every",
        }
    }
}

/// 一条持久提醒。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: String,
    pub session: String,
    pub message: String,
    pub trigger: ReminderTrigger,
    pub created_at_ms: i64,
    /// 下次触发时刻（every 重挂载时推进）
    pub next_fire_ms: i64,
    /// 一次性（after/at）触发后置 true；every 恒 false
    pub fired: bool,
    /// bot 归属（NULL = 无 bot 的旧提醒；非空 = 该 bot 的 routine）。
    /// routine 在本实现里**仅是带归属的提醒**：到点写 system 消息，不创建 agent 回合。
    pub agent_id: Option<String>,
}

/// 会话提醒台账。
pub struct ScheduleStore {
    conn: rusqlite::Connection,
    /// 上一次执行保留期清理的时刻（节流用；0 = 本进程尚未清理过）。
    last_purge_ms: i64,
}

impl ScheduleStore {
    /// 打开台账；`None` = 内存库（测试）。
    pub fn open(db_path: Option<PathBuf>) -> Result<Self, String> {
        let conn = match db_path {
            Some(p) => {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                rusqlite::Connection::open(&p).map_err(|e| format!("打开提醒库失败: {e}"))?
            }
            None => rusqlite::Connection::open_in_memory()
                .map_err(|e| format!("创建内存提醒库失败: {e}"))?,
        };
        // 多连接并发（调度 runner / 网关 RPC / CLI）时不要立刻报 locked：
        // 写事务很短，5s 忙等足以避免「恰好同时写」被当成失败。
        let _ = conn.busy_timeout(std::time::Duration::from_secs(SCHEDULE_DB_TIMEOUT_SECS));
        let store = Self {
            conn,
            last_purge_ms: 0,
        };
        store.ensure_schema()?;
        Ok(store)
    }

    /// 默认台账：`<data_dir>/schedule.db`。
    pub fn open_default() -> Result<Self, String> {
        Self::open(Some(schedule_path()))
    }

    fn ensure_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS reminders (
                   id TEXT PRIMARY KEY,
                   session_id TEXT NOT NULL,
                   message TEXT NOT NULL,
                   trigger_kind TEXT NOT NULL,
                   trigger_value INTEGER NOT NULL,
                   created_at_ms INTEGER NOT NULL,
                   next_fire_ms INTEGER NOT NULL,
                   fired INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE TABLE IF NOT EXISTS schedule_runs (
                   delivery_key TEXT PRIMARY KEY,
                   reminder_id TEXT NOT NULL,
                   session_id TEXT NOT NULL,
                   due_at_ms INTEGER NOT NULL,
                   fired_at_ms INTEGER NOT NULL,
                   missed INTEGER NOT NULL DEFAULT 0,
                   outcome TEXT NOT NULL DEFAULT 'delivered'
                 );
                 CREATE INDEX IF NOT EXISTS idx_schedule_runs_session
                   ON schedule_runs(session_id, fired_at_ms);",
            )
            .map_err(|e| format!("建提醒表失败: {e}"))?;
        // 归属迁移（2026-11-03）：只增列，NULL = 无 bot 的旧提醒。幂等。
        crate::bot::migration::ensure_column(
            &self.conn,
            "schedule.db",
            "reminders",
            "agent_id",
            "TEXT",
        )?;
        self.conn
            .execute_batch("CREATE INDEX IF NOT EXISTS idx_reminders_agent ON reminders(agent_id);")
            .map_err(|e| format!("建归属索引失败: {e}"))
    }

    /// 注册提醒（校验规则，计算 next_fire，落库）。
    pub fn register(
        &mut self,
        session: &str,
        message: &str,
        trigger: ReminderTrigger,
        now_ms: i64,
    ) -> Result<Reminder, ScheduleError> {
        self.register_for_agent(session, message, trigger, now_ms, None)
    }

    /// 注册**归属到某个 bot** 的提醒/routine（仅提醒，不启动 agent 回合）。
    ///
    /// `agent_id=None` 与 [`Self::register`] 逐字节等价（旧提醒行为不变）；
    /// 非空时落库归属，[`Self::due_scoped`] 只在同一 bot 的会话里放行它。
    pub fn register_for_agent(
        &mut self,
        session: &str,
        message: &str,
        trigger: ReminderTrigger,
        now_ms: i64,
        agent_id: Option<&str>,
    ) -> Result<Reminder, ScheduleError> {
        let agent_id = agent_id.map(str::trim).filter(|s| !s.is_empty());
        // 结构性守卫：归属为 A 的 routine 不得指向 key 明确属于 B 的会话。
        // 覆盖显式 agentId 与直接调用 register_for_agent 的两条路径（网关另做会话归属校验）。
        if let Some(owner) = agent_id {
            if let Some(key_owner) = crate::bot::agent_id_from_session_key(session) {
                if key_owner != owner {
                    return Err(ScheduleError::InvalidRule(format!(
                        "routine 归属 {owner} 与目标会话的 bot {key_owner} 不一致"
                    )));
                }
            }
        }
        let msg = message.trim();
        if msg.is_empty() {
            return Err(ScheduleError::InvalidRule("提醒消息不可为空".into()));
        }
        let next_fire_ms = match trigger {
            ReminderTrigger::After { seconds } => {
                if seconds == 0 {
                    return Err(ScheduleError::NotFuture);
                }
                now_ms
                    .checked_add(seconds as i64 * 1000)
                    .ok_or(ScheduleError::TimeOutOfRange)?
            }
            ReminderTrigger::At { ts_ms } => {
                if ts_ms <= now_ms {
                    return Err(ScheduleError::NotFuture);
                }
                ts_ms
            }
            ReminderTrigger::Every { interval_seconds } => {
                if interval_seconds < MIN_EVERY_INTERVAL_SECONDS {
                    return Err(ScheduleError::FrequencyTooHigh);
                }
                now_ms
                    .checked_add(interval_seconds as i64 * 1000)
                    .ok_or(ScheduleError::TimeOutOfRange)?
            }
        };
        let reminder = Reminder {
            id: format!("rem_{}", uuid::Uuid::new_v4()),
            session: session.to_string(),
            message: msg.to_string(),
            trigger,
            created_at_ms: now_ms,
            next_fire_ms,
            fired: false,
            agent_id: agent_id.map(str::to_string),
        };
        let (kind, value) = match trigger {
            ReminderTrigger::After { seconds } => ("after", seconds as i64),
            ReminderTrigger::At { ts_ms } => ("at", ts_ms),
            ReminderTrigger::Every { interval_seconds } => ("every", interval_seconds as i64),
        };
        self.conn
            .execute(
                "INSERT INTO reminders
                   (id, session_id, message, trigger_kind, trigger_value,
                    created_at_ms, next_fire_ms, fired, agent_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)",
                rusqlite::params![
                    reminder.id,
                    reminder.session,
                    reminder.message,
                    kind,
                    value,
                    reminder.created_at_ms,
                    reminder.next_fire_ms,
                    agent_id,
                ],
            )
            .map_err(|e| ScheduleError::InvalidRule(format!("落库失败: {e}")))?;
        // 立刻唤醒独立调度器重算到期点（新提醒不必等满一个轮询间隔）。
        crate::schedule::runner::poke();
        Ok(reminder)
    }

    fn row_to_reminder(row: &rusqlite::Row<'_>) -> rusqlite::Result<Reminder> {
        let kind: String = row.get(2)?;
        let value: i64 = row.get(3)?;
        let trigger = match kind.as_str() {
            "after" => ReminderTrigger::After {
                seconds: value.max(0) as u64,
            },
            "at" => ReminderTrigger::At { ts_ms: value },
            "every" => ReminderTrigger::Every {
                interval_seconds: value.max(0) as u64,
            },
            // 损坏数据：整行作废（上层 filter_map 丢弃，台账其余条目不受影响）
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        Ok(Reminder {
            id: row.get(0)?,
            session: row.get(1)?,
            message: row.get(4)?,
            trigger,
            created_at_ms: row.get(5)?,
            next_fire_ms: row.get(6)?,
            fired: row.get::<_, i64>(7)? != 0,
            agent_id: row
                .get::<_, Option<String>>(8)?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        })
    }

    /// 某会话全部提醒（未触发在前，按下次触发时刻升序）。
    pub fn list(&self, session: &str) -> Vec<Reminder> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, session_id, trigger_kind, trigger_value, message,
                    created_at_ms, next_fire_ms, fired, agent_id
             FROM reminders WHERE session_id = ?1
             ORDER BY fired ASC, next_fire_ms ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let rows = stmt.query_map(rusqlite::params![session], Self::row_to_reminder);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    /// 全部提醒（跨会话；供扫描驱动）。
    pub fn all(&self) -> Vec<Reminder> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, session_id, trigger_kind, trigger_value, message,
                    created_at_ms, next_fire_ms, fired, agent_id
             FROM reminders ORDER BY next_fire_ms ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let rows = stmt.query_map([], Self::row_to_reminder);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    /// 未触发提醒（跨会话；供扫描驱动）。
    ///
    /// `all()` 包含已触发的历史行；调度循环每 tick 只需要未触发项，
    /// 在 SQL 层过滤可避免历史越长扫描越慢。
    fn pending(&self) -> Vec<Reminder> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, session_id, trigger_kind, trigger_value, message,
                    created_at_ms, next_fire_ms, fired, agent_id
             FROM reminders WHERE fired = 0 ORDER BY next_fire_ms ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let rows = stmt.query_map([], Self::row_to_reminder);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    /// 到期提醒（纯查询）：`next_fire_ms <= now && !fired`。
    ///
    /// 副作用（对齐上游投影语义，仅当到期才发生）：
    /// - after/at：置 `fired = true`（一次性）；
    /// - every：`next_fire_ms` 一次性推进到最近一个大于 now 的锚点
    ///   （**不枚举积压**——错过不补跑，对齐上游 EveryOccurrence 决策）。
    pub fn due(&mut self, session: &str, now_ms: i64) -> Vec<Reminder> {
        self.due_scoped(session, None, now_ms)
    }

    /// 到期提醒（**带 bot 归属过滤**）。
    ///
    /// 调用方传入当前会话的 bot 归属：`Some(id)` 只放行 `agent_id = id` 或 NULL 的
    /// 旧提醒；`None`（无 bot 上下文）只放行 NULL。因此 bot B 的会话即使被人误传
    /// 进来，也**不会**触发 bot A 的 routine。
    pub fn due_scoped(
        &mut self,
        session: &str,
        agent_id: Option<&str>,
        now_ms: i64,
    ) -> Vec<Reminder> {
        let scope = crate::bot::RecallScope::from_owner(agent_id);
        let pending = self.list(session);
        let due: Vec<Reminder> = pending
            .iter()
            .filter(|r| {
                !r.fired && r.next_fire_ms <= now_ms && scope.includes(r.agent_id.as_deref())
            })
            .cloned()
            .collect();
        for r in &due {
            match r.trigger {
                ReminderTrigger::Every { interval_seconds } => {
                    let interval_ms = interval_seconds as i64 * 1000;
                    let missed = now_ms.saturating_sub(r.next_fire_ms) / interval_ms;
                    // 最近一个大于 now 的锚点（无积压枚举）
                    let next = r
                        .next_fire_ms
                        .saturating_add((missed + 1).saturating_mul(interval_ms));
                    let _ = self.conn.execute(
                        "UPDATE reminders SET next_fire_ms = ?1 WHERE id = ?2",
                        rusqlite::params![next, r.id],
                    );
                }
                _ => {
                    let _ = self.conn.execute(
                        "UPDATE reminders SET fired = 1 WHERE id = ?1",
                        rusqlite::params![r.id],
                    );
                }
            }
        }
        due
    }

    /// 全部未触发提醒里最早的下次触发时刻（跨会话）。
    ///
    /// 调度循环用它「睡到到期点」而不是固定轮询，把 `next_run` 误差压到
    /// 一次 sleep 唤醒 + 一条 SQL（实测见 `runner` 模块测试）。
    pub fn next_due_at(&self) -> Option<i64> {
        self.pending().into_iter().map(|r| r.next_fire_ms).min()
    }

    /// 到期投递（跨会话、落库幂等）：返回**本次真正抢到**的投递。
    ///
    /// 与 [`due`](Self::due) 的区别：
    /// - 跨会话（`due` 只看一个会话）；
    /// - 每个到期点生成 `delivery_key = {id}@{旧 next_fire_ms}`，先按 CAS 推进
    ///   `fired` / `next_fire_ms`，再把 key 写进 `schedule_runs`（主键去重）。
    ///   因此重复扫描 / 多连接并发 / 重启后重扫都只会投递一次，**去重在数据库**。
    /// - `cutoff_ms` 允许只认「在某个时刻之前就已到期」的项（启动补跑用）。
    /// - `missed` 只影响标记，不改变推进规则。
    pub fn claim_due_at(&mut self, now_ms: i64, cutoff_ms: i64, missed: bool) -> Vec<DueDelivery> {
        // 保留期清理挂在扫描入口（主循环与启动补跑都经过这里），不依赖任何
        // 「记得调用清理」的外部约定。
        let _ = self.purge_if_due(now_ms);
        let due: Vec<Reminder> = self
            .pending()
            .into_iter()
            .filter(|r| r.next_fire_ms <= cutoff_ms)
            .collect();
        if due.is_empty() {
            return Vec::new();
        }
        let tx = match self.conn.transaction() {
            Ok(tx) => tx,
            Err(e) => {
                tracing::warn!(target: "marguerite.schedule", err = %e, "到期扫描事务失败");
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for r in due {
            // 与 `due()` 同一推进规则：一次性 → fired；every → 最近一个未来锚点。
            let (next_fire, fired) = match r.trigger {
                ReminderTrigger::Every { interval_seconds } => {
                    let interval_ms = interval_seconds as i64 * 1000;
                    let missed_cycles = now_ms.saturating_sub(r.next_fire_ms) / interval_ms.max(1);
                    let next = r
                        .next_fire_ms
                        .saturating_add((missed_cycles + 1).saturating_mul(interval_ms));
                    (next, 0)
                }
                _ => (r.next_fire_ms, 1),
            };
            // CAS：只有「仍是未触发、且 next_fire 未被人推进过」才由本次抢到。
            let changed = tx
                .execute(
                    "UPDATE reminders SET fired = ?1, next_fire_ms = ?2
                     WHERE id = ?3 AND fired = 0 AND next_fire_ms = ?4",
                    rusqlite::params![fired, next_fire, r.id, r.next_fire_ms],
                )
                .unwrap_or(0);
            if changed == 0 {
                continue;
            }
            let delivery_key = format!("{}@{}", r.id, r.next_fire_ms);
            let inserted = tx
                .execute(
                    "INSERT OR IGNORE INTO schedule_runs
                       (delivery_key, reminder_id, session_id, due_at_ms, fired_at_ms, missed, outcome)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'delivered')",
                    rusqlite::params![
                        delivery_key,
                        r.id,
                        r.session,
                        r.next_fire_ms,
                        now_ms,
                        if missed { 1 } else { 0 },
                    ],
                )
                .unwrap_or(0);
            if inserted == 0 {
                // 同一到期点已投递过：状态推进已由前一次完成，这里不再产出事件。
                continue;
            }
            let due_at_ms = r.next_fire_ms;
            let is_every = matches!(r.trigger, ReminderTrigger::Every { .. });
            out.push(DueDelivery {
                reminder: Reminder {
                    next_fire_ms: next_fire,
                    fired: fired != 0,
                    ..r
                },
                delivery_key,
                due_at_ms,
                fired_at_ms: now_ms,
                missed,
                next_fire_ms: is_every.then_some(next_fire),
            });
        }
        if let Err(e) = tx.commit() {
            tracing::warn!(target: "marguerite.schedule", err = %e, "到期扫描提交失败");
            return Vec::new();
        }
        out
    }

    /// 常规到期扫描（`cutoff = now`）。
    pub fn claim_due(&mut self, now_ms: i64) -> Vec<DueDelivery> {
        self.claim_due_at(now_ms, now_ms, false)
    }

    /// 可观测：`schedule_runs` 当前行数。
    pub fn runs_count(&self) -> usize {
        self.conn
            .query_row("SELECT COUNT(*) FROM schedule_runs", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|n| n.max(0) as usize)
            .unwrap_or(0)
    }

    /// 可观测：`reminders` 当前行数。
    pub fn reminders_count(&self) -> usize {
        self.conn
            .query_row("SELECT COUNT(*) FROM reminders", [], |row| {
                row.get::<_, i64>(0)
            })
            .map(|n| n.max(0) as usize)
            .unwrap_or(0)
    }

    /// 保留期清理：删除超期的 `schedule_runs` 与已触发的一次性 `reminders`。
    ///
    /// 时钟由调用方给（与 `claim_due_at` 同一口径），不使用墙钟 —— 测试与生产
    /// 走同一条判定线，不会因为「测试数据的时间戳很旧」而被误删。
    pub fn purge_expired(&mut self, now_ms: i64) -> SchedulePurge {
        let runs_cutoff =
            now_ms.saturating_sub(SCHEDULE_RUNS_RETENTION_DAYS.saturating_mul(MS_PER_DAY));
        let fired_cutoff =
            now_ms.saturating_sub(FIRED_REMINDERS_RETENTION_DAYS.saturating_mul(MS_PER_DAY));
        let mut report = SchedulePurge::default();

        report.runs_deleted += self
            .conn
            .execute(
                "DELETE FROM schedule_runs WHERE fired_at_ms < ?1",
                rusqlite::params![runs_cutoff],
            )
            .unwrap_or(0);
        // 条数兜底：只保留 fired_at_ms 最新的 SCHEDULE_RUNS_MAX_ROWS 条。
        report.runs_deleted += self
            .conn
            .execute(
                "DELETE FROM schedule_runs WHERE delivery_key IN (
                     SELECT delivery_key FROM schedule_runs
                      ORDER BY fired_at_ms DESC, delivery_key DESC
                      LIMIT -1 OFFSET ?1
                 )",
                rusqlite::params![SCHEDULE_RUNS_MAX_ROWS],
            )
            .unwrap_or(0);
        report.reminders_deleted += self
            .conn
            .execute(
                "DELETE FROM reminders WHERE fired = 1 AND next_fire_ms < ?1",
                rusqlite::params![fired_cutoff],
            )
            .unwrap_or(0);

        if report.runs_deleted > 0 || report.reminders_deleted > 0 {
            tracing::info!(
                runs_deleted = report.runs_deleted,
                reminders_deleted = report.reminders_deleted,
                "schedule 保留期清理已执行"
            );
        }
        report
    }

    /// 节流版清理：距上次清理不足 [`PURGE_INTERVAL_MS`] 时跳过。
    pub fn purge_if_due(&mut self, now_ms: i64) -> Option<SchedulePurge> {
        if now_ms.saturating_sub(self.last_purge_ms) < PURGE_INTERVAL_MS {
            return None;
        }
        self.last_purge_ms = now_ms;
        Some(self.purge_expired(now_ms))
    }

    /// 启动补跑：只认「进程启动前就已到期」的项，合并且标记 `missed`。
    ///
    /// 语义选择 = [`MISSED_CATCH_UP_POLICY`]（补一次，不补全部）。
    pub fn catch_up_missed(&mut self, now_ms: i64, process_start_ms: i64) -> Vec<DueDelivery> {
        self.claim_due_at(now_ms, process_start_ms.saturating_sub(1), true)
    }

    /// 已投递条数（幂等证据；测试/诊断用）。
    pub fn delivered_count(&self, session: &str) -> usize {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM schedule_runs WHERE session_id = ?1",
                rusqlite::params![session],
                |row| row.get::<_, i64>(0),
            )
            .map(|n| n.max(0) as usize)
            .unwrap_or(0)
    }

    /// 取消提醒；返回是否确实存在并取消。
    pub fn cancel(&mut self, id: &str) -> bool {
        self.conn
            .execute("DELETE FROM reminders WHERE id = ?1", rusqlite::params![id])
            .map(|n| n > 0)
            .unwrap_or(false)
    }
}

/// 台账路径：`<config_dir>/schedule.db`；`MARGUERITE_SCHEDULE_DB` 可覆盖（测试隔离）。
pub fn schedule_path() -> PathBuf {
    if let Ok(p) = std::env::var("MARGUERITE_SCHEDULE_DB") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    crate::persistence::config::Config::config_dir().join("schedule.db")
}

/// 斜杠命令执行面（v7 接线点 3）：解析 → 执行 → 返回展示文本。
///
/// REPL / 前端处理器共用；纯同步、失败不 panic（返回错误文本）。
///
/// 挂在 `schedule` 模块下是历史原因（v7 先接的提醒族），但按函数名它就是斜杠命令的
/// **统一**执行面，`/games`、`/usage`、`/pet` 三族也在这里落到各自引擎，而非另起一条平行链路：
/// - `Games` → [`crate::games::catalog`] / [`crate::games::run_game`]（seed=0，确定性）
/// - `Usage` → [`crate::usage::query`] / [`crate::usage::daily`] /
///   [`crate::usage::tightest_budget_snapshot`]（与网关 `usage.query` / `usage.daily` 同源，
///   所以控制台和终端读数必然是同一个真相）
/// - `Pet` → [`crate::assistant::companion`]（终端与桌宠气泡读同一份台账）
///
/// 其余四族（modlens / market / router / sidebar）经各自 RPC 面提供，不走这条臂 ——
/// 落到这里如实返回「不由本执行面处理」，不伪造成已执行。
pub fn execute_slash(session: &str, input: &str) -> String {
    let cmd = match crate::cli::dslash::parse_dslash(input) {
        Ok(cmd) => cmd,
        Err(e) => return e.to_string(),
    };
    match cmd.payload {
        crate::cli::dslash::DshSlashPayload::Schedule(sched) => execute_cmd(session, &sched),
        crate::cli::dslash::DshSlashPayload::Games(games) => games_text(&games),
        crate::cli::dslash::DshSlashPayload::Usage(scope) => usage_text(scope),
        crate::cli::dslash::DshSlashPayload::Pet(act) => pet_text(act),
        _ => "该命令不由 schedule 执行面处理".to_string(),
    }
}

/// `/pet` 展示文本（#89 桌宠 ⇄ 助理桥）。
///
/// 互动走 [`crate::workbench::pet::interact`]（与网关 `pet.action` 同一个台账），
/// 陪伴视图与主动搭话走 [`crate::assistant::companion`]。终端里 `working` 恒 `false` ——
///  REPL 不知道自己是不是在跑 agent，把「在忙」编出来就是假状态；网关侧才有真运行态。
fn pet_text(act: crate::cli::dslash::PetAction) -> String {
    use crate::assistant::companion as c;
    use crate::cli::dslash::PetAction;
    match act {
        PetAction::Pet | PetAction::Feed => {
            let which = if matches!(act, PetAction::Feed) {
                "feed"
            } else {
                "pet"
            };
            match crate::workbench::pet::interact(which) {
                Ok(v) => format!(
                    "{}：心情 {} · 能量 {} · 好感度 {}",
                    if which == "feed" {
                        "已投喂"
                    } else {
                        "已互动"
                    },
                    v.mood,
                    v.energy,
                    v.affection
                ),
                Err(e) => format!("互动失败: {e}"),
            }
        }
        PetAction::Status => {
            let v = crate::workbench::pet::status();
            format!(
                "心情 {} · 能量 {} · 好感度 {}",
                v.mood, v.energy, v.affection
            )
        }
        PetAction::Companion => {
            let view = c::companion_view(false);
            let mut lines = vec![format!(
                "陪伴（{}）：能量 {} · 好感度 {}",
                view.affect_label, view.energy, view.affection
            )];
            if view.facts.is_empty() {
                lines.push("  没有可依据的事实，所以没有内容可报。".to_string());
            } else {
                for f in &view.facts {
                    lines.push(format!("  · {}（出处 {}）", f.text, f.source));
                }
            }
            for n in &view.notes {
                lines.push(format!("  ! {n}"));
            }
            lines.push(format!("  气泡：{}", view.bubble));
            lines.join("\n")
        }
        PetAction::Nudge => match c::ask_once(false) {
            c::Decision::Fire(n) => format!("该说：{}（出处 {}）", n.text, n.source),
            c::Decision::Skip(reason) => format!("不说：{}", reason.explain()),
        },
        PetAction::Auto(on) => {
            let mut policy = c::load_policy();
            policy.enabled = on;
            match c::save_policy(&policy) {
                Ok(()) => format!(
                    "自动主动搭话已{}（间隔 {} 秒 · 活跃 {}–{} 点 · 每日上限 {} 条）",
                    if on { "开启" } else { "关闭" },
                    policy.min_interval_secs,
                    policy.active_start_hour,
                    policy.active_end_hour,
                    policy.max_per_day
                ),
                Err(e) => format!("策略写入失败: {e}"),
            }
        }
    }
}

/// 执行一条已解析的 `/schedule` 子命令（against 默认台账）。
fn execute_cmd(session: &str, cmd: &crate::cli::dslash::ScheduleCmd) -> String {
    let mut store = match ScheduleStore::open_default() {
        Ok(s) => s,
        Err(e) => return format!("提醒台账打开失败: {e}"),
    };
    let now_ms = chrono::Utc::now().timestamp_millis();
    // bot 归属：`agent:<id>:` 会话键即归属（旧会话键解析为 None，行为不变）。
    let owner = crate::bot::agent_id_from_session_key(session);
    match cmd {
        crate::cli::dslash::ScheduleCmd::List => {
            let items = store.list(session);
            if items.is_empty() {
                return "暂无提醒。".to_string();
            }
            let mut lines = vec![format!("提醒（{}）：", items.len())];
            for r in items {
                let state = if r.fired { "已触发" } else { "待触发" };
                lines.push(format!(
                    "[{}] {} {} — {}（{}）",
                    r.id,
                    r.trigger.kind(),
                    r.message,
                    state,
                    chrono::DateTime::from_timestamp_millis(r.next_fire_ms)
                        .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                        .unwrap_or_else(|| r.next_fire_ms.to_string())
                ));
            }
            lines.join("\n")
        }
        crate::cli::dslash::ScheduleCmd::After { seconds, message } => {
            match store.register_for_agent(
                session,
                message,
                ReminderTrigger::After { seconds: *seconds },
                now_ms,
                owner,
            ) {
                Ok(r) => format!("已注册提醒 {}：{} 秒后「{}」", r.id, seconds, r.message),
                Err(e) => format!("注册失败: {e}"),
            }
        }
        crate::cli::dslash::ScheduleCmd::At { iso, message } => {
            let ts = match chrono::DateTime::parse_from_rfc3339(iso) {
                Ok(t) => t.timestamp_millis(),
                Err(_) => {
                    return format!("时刻解析失败（需要 RFC3339，如 2026-08-22T10:00:00Z）: {iso}")
                }
            };
            match store.register_for_agent(
                session,
                message,
                ReminderTrigger::At { ts_ms: ts },
                now_ms,
                owner,
            ) {
                Ok(r) => format!("已注册提醒 {}：{}「{}」", r.id, iso, r.message),
                Err(e) => format!("注册失败: {e}"),
            }
        }
        crate::cli::dslash::ScheduleCmd::Every { seconds, message } => {
            match store.register_for_agent(
                session,
                message,
                ReminderTrigger::Every {
                    interval_seconds: *seconds,
                },
                now_ms,
                owner,
            ) {
                Ok(r) => format!("已注册提醒 {}：每 {} 秒「{}」", r.id, seconds, r.message),
                Err(e) => format!("注册失败: {e}"),
            }
        }
        crate::cli::dslash::ScheduleCmd::Cancel { id } => {
            if store.cancel(id) {
                format!("已取消提醒 {id}。")
            } else {
                format!("未找到提醒 {id}。")
            }
        }
    }
}

/// `/games` 展示文本：目录出自 [`crate::games::catalog`]（单一事实源），
/// 对局直接交给引擎；引擎报错时如实回显，不兜底成「已启动」。
fn games_text(cmd: &crate::cli::dslash::GamesCmd) -> String {
    use crate::cli::dslash::GamesCmd;
    match cmd {
        GamesCmd::List => {
            let games = crate::games::catalog();
            let mut lines = vec![format!("已实装小游戏（{}）：", games.len())];
            for g in games {
                lines.push(format!("  {:<10} {:<16}（{}）", g.id, g.name, g.controls));
            }
            lines.push(
                "玩法：/games play <id> <动作...>（如 /games play tictactoe 0 3 1 4 2）"
                    .to_string(),
            );
            lines.join("\n")
        }
        GamesCmd::Play { game_id, moves } => {
            let refs: Vec<&str> = moves.iter().map(String::as_str).collect();
            match crate::games::run_game(game_id, &refs) {
                Ok(board) => board,
                Err(e) => format!("玩法错误：{e}"),
            }
        }
    }
}

/// `/usage` 展示文本：读数全部出自进程级用量台账，与 `usage.query` / `usage.daily`
/// RPC 同一处取。台账空 / 不可用时**如实写明**，不把「查无记录」印成「0 token 已消费」。
fn usage_text(scope: crate::cli::dslash::UsageScope) -> String {
    use crate::cli::dslash::UsageScope;
    crate::usage::init();
    match scope {
        UsageScope::Day => range_text("今日", "today", 1),
        UsageScope::Week => range_text("近 7 天", "last_7_calendar_days", 7),
        UsageScope::Month => range_text("近 30 天", "last_30_calendar_days", 30),
        UsageScope::Balance => budget_text(),
        UsageScope::Heatmap => heatmap_text(),
    }
}

/// 日 / 周 / 月三档共用：汇总行 + 覆盖度如实外显 + 逐日明细（最多列最近 7 天）。
fn range_text(label: &str, preset: &str, days: u32) -> String {
    let q = crate::usage::query(&serde_json::json!({
        "range": { "preset": preset },
        "include": { "days": false, "models": false, "sessions": false },
    }));
    let mut out = format!("用量（{label}）：\n{}", totals_line(&q["totals"]));
    out.push_str(&coverage_note(&q["coverage"]));
    let rows = daily_rows(crate::usage::daily(days));
    if !rows.is_empty() {
        out.push_str("\n逐日：\n");
        let start = rows.len().saturating_sub(7);
        for r in &rows[start..] {
            out.push_str(&format!(
                "  {}  {} tokens / {} 次\n",
                day_label(r["day"].as_i64().unwrap_or(0)),
                r["total_tokens"].as_i64().unwrap_or(0),
                r["calls"].as_i64().unwrap_or(0),
            ));
        }
        if start > 0 {
            out.push_str(&format!("  （另有 {start} 天有记录）\n"));
        }
    }
    out
}

fn daily_rows(v: serde_json::Value) -> Vec<serde_json::Value> {
    v["days"].as_array().cloned().unwrap_or_default()
}

/// 汇总行。`eventCount == 0` 走「没有记录」而不是把一串 0 印给用户——
/// 一串 0 与「从没统计过」在界面上长得一样，却是两件事。
fn totals_line(t: &serde_json::Value) -> String {
    let events = t["eventCount"].as_i64().unwrap_or(0);
    if events == 0 {
        return "这段时间台账里没有任何用量记录。".to_string();
    }
    let usd = t["costNanos"].as_i64().unwrap_or(0) as f64 / 1_000_000_000.0;
    format!(
        "tokens={}（输入 {} / 输出 {} · 缓存读 {} / 写 {}）· 调用 {events} 次 · 会话 {} 个 · 估算 ${usd:.6}（内置价目估算，非账单）",
        t["totalTokens"].as_i64().unwrap_or(0),
        t["inputTokens"].as_i64().unwrap_or(0),
        t["outputTokens"].as_i64().unwrap_or(0),
        t["cacheReadTokens"].as_i64().unwrap_or(0),
        t["cacheWriteTokens"].as_i64().unwrap_or(0),
        t["sessionCount"].as_i64().unwrap_or(0),
    )
}

/// 覆盖度注记：`ledger_unavailable` / `ledger_query_failed` 必须让用户看得见，
/// 否则空读数会被读成「确实没消耗」。
fn coverage_note(c: &serde_json::Value) -> String {
    let status = c["status"].as_str().unwrap_or("complete");
    let reasons: Vec<&str> = c["reasonCodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(serde_json::Value::as_str)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if status == "complete" && reasons.is_empty() {
        return String::new();
    }
    if reasons.contains(&"ledger_unavailable") {
        "\n（用量台账不可用：以上不代表没有消耗）".to_string()
    } else if reasons.contains(&"ledger_query_failed") {
        "\n（用量台账查询失败：读数不完整）".to_string()
    } else {
        format!("\n（覆盖度 {status}：{}）", reasons.join(","))
    }
}

fn day_label(day_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(day_ms)
        .map(|t| t.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| day_ms.to_string())
}

const DAY_MS: i64 = 86_400_000;

/// `/usage balance`：本仓**没有**上游账户接口，只有已配置预算的实测快照。
/// 因此这条给的是「预算剩余」，并明说余额要接账户系统才能给——不编造货币数字。
fn budget_text() -> String {
    match crate::usage::tightest_budget_snapshot() {
        None => "未配置任何预算：台账里没有 budget 记录。\n\
                 账户余额需接入上游账户系统后才能给出，这里不猜数字。"
            .to_string(),
        Some(s) => {
            let who = if s.session.is_empty() {
                "（未归属会话）"
            } else {
                s.session.as_str()
            };
            format!(
                "最紧预算（会话 {who}）：tokens {}/{} · usd ${:.4}/${:.4} · 剩余 {:.0}%\n\
                 注：这是本地预算阈值的实测剩余，不是账户余额；余额需接入上游账户系统。",
                s.tokens_used,
                s.tokens_cap,
                s.usd_used,
                s.usd_cap,
                s.remaining_ratio * 100.0
            )
        }
    }
}

/// `/usage heatmap`：13 周 × 7 天的字符热力图，数据出自 `usage.daily(90)`
/// （UTC 日界聚合，与逐日明细同口径）。
///
/// 没记录的日子照样占格（`.`），今天之后的格子留空——只画「有数据的格子」会让
/// 稀疏台账看起来像满格台账。分档用整数比较，避免同级读数在不同运行里跳字。
fn heatmap_text() -> String {
    let rows = daily_rows(crate::usage::daily(90));
    if rows.is_empty() {
        return "热力图（近 13 周）：台账为空，没有任何一天的用量记录。".to_string();
    }
    let mut by_day: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
    for r in &rows {
        let day = (r["day"].as_i64().unwrap_or(0) / DAY_MS) * DAY_MS;
        *by_day.entry(day).or_insert(0) += r["total_tokens"].as_i64().unwrap_or(0);
    }
    let max = *by_day.values().max().unwrap_or(&0);
    let today = (chrono::Utc::now().timestamp_millis() / DAY_MS) * DAY_MS;
    let days_since_epoch = today / DAY_MS;
    // 1970-01-01 是周四 → Monday=0 的星期序
    let weekday_of_today = (days_since_epoch + 3).rem_euclid(7);
    let grid_start = (days_since_epoch - weekday_of_today - 12 * 7) * DAY_MS;

    let mut out = String::from("热力图（近 13 周 · UTC 日界 · 数据源 usage.daily(90)）：\n");
    out.push_str("        M T W T F S S\n");
    for w in 0..13i64 {
        let mut cells = String::new();
        for d in 0..7i64 {
            let day_ms = grid_start + (w * 7 + d) * DAY_MS;
            let cell = if day_ms > today {
                ' '
            } else {
                shade(by_day.get(&day_ms).copied().unwrap_or(0), max)
            };
            if d > 0 {
                cells.push(' ');
            }
            cells.push(cell);
        }
        out.push_str(&format!("w{w:02}     {cells}\n"));
    }
    out.push_str(&format!(
        "图例 . 无记录 · : ≤25% · + ≤50% · # ≤75% · @ >75%（峰值 {max} tokens/日）"
    ));
    out
}

fn shade(tokens: i64, max: i64) -> char {
    if tokens <= 0 {
        return '.';
    }
    if max <= 0 {
        return ':';
    }
    let quarter = tokens * 4;
    if quarter <= max {
        ':'
    } else if quarter <= max * 2 {
        '+'
    } else if quarter <= max * 3 {
        '#'
    } else {
        '@'
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 调度库的锁等待上限（秒）。
const SCHEDULE_DB_TIMEOUT_SECS: u64 = 5;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::OnceLock;

    /// 测试串行锁（与 goal 同策略：DB 路径为进程级环境变量，测试需互斥）
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    fn lock_tests() -> std::sync::MutexGuard<'static, ()> {
        LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
    }

    fn isolated_db(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mgt_schedule_{name}_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("schedule.db")
    }

    const NOW: i64 = 1_700_000_000_000;

    /// 回归：`schedule_runs` 与已触发的一次性提醒必须有保留期（天数 + 条数）。
    ///
    /// 旧实现两张表都只 INSERT / UPDATE 从不 DELETE：每投递一次多一行 `schedule_runs`，
    /// 每个一次性提醒触发后永久留在 `reminders` 里，长跑进程按投递次数线性增长。
    #[test]
    fn schedule_runs_and_fired_reminders_are_purged_by_retention() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("purge"))).unwrap();

        // 1) 一次性提醒：注册 → 到点投递（fired=1）→ 落一行 schedule_runs。
        let old_now = NOW - (SCHEDULE_RUNS_RETENTION_DAYS + 5) * MS_PER_DAY;
        let r = store
            .register(
                "s1",
                "老提醒",
                ReminderTrigger::After { seconds: 60 },
                old_now,
            )
            .unwrap();
        let delivered = store.claim_due_at(old_now + 60_000, old_now + 60_000, false);
        assert_eq!(delivered.len(), 1, "老提醒必须先真的投递一次");
        let old_key = delivered[0].delivery_key.clone();
        assert_eq!(store.runs_count(), 1);
        assert_eq!(store.reminders_count(), 1);

        // 2) 条数上限：直接灌超过上限的 schedule_runs 行（时间戳在窗口内）。
        {
            let conn = &store.conn;
            let tx = conn.unchecked_transaction().unwrap();
            for i in 0..(SCHEDULE_RUNS_MAX_ROWS + 50) {
                tx.execute(
                    "INSERT OR IGNORE INTO schedule_runs
                       (delivery_key, reminder_id, session_id, due_at_ms, fired_at_ms, missed, outcome)
                     VALUES (?1, ?2, 's1', ?3, ?3, 0, 'delivered')",
                    rusqlite::params![format!("flood-{i}"), r.id, NOW - 1_000],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        assert!(
            store.runs_count() > SCHEDULE_RUNS_MAX_ROWS as usize,
            "前置条件：灌入后必须超过条数上限"
        );

        // 3) 一次清理必须把超期行与超额行都清掉。
        store.purge_expired(NOW);
        assert_eq!(
            store.reminders_count(),
            0,
            "已触发且超过保留天数的一次性提醒必须被清理"
        );
        assert!(
            store.runs_count() <= SCHEDULE_RUNS_MAX_ROWS as usize,
            "schedule_runs 必须受条数上限约束，实际 {} 行（上限 {}）",
            store.runs_count(),
            SCHEDULE_RUNS_MAX_ROWS
        );
        let old_still_there: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM schedule_runs WHERE delivery_key = ?1",
                rusqlite::params![old_key],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            old_still_there, 0,
            "超过保留天数的 schedule_runs 行必须按时间窗删除，不能只靠条数上限兜底"
        );

        // 4) 活体配置永不误删：未触发提醒与 every 提醒必须保留。
        let live = store
            .register(
                "s1",
                "未来提醒",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        let every = store
            .register(
                "s1",
                "周期提醒",
                ReminderTrigger::Every {
                    interval_seconds: 600,
                },
                NOW,
            )
            .unwrap();
        store.purge_expired(NOW);
        assert!(store.list("s1").iter().any(|x| x.id == live.id));
        assert!(store.list("s1").iter().any(|x| x.id == every.id));
    }

    #[test]
    fn register_after_fires_once() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("after"))).unwrap();
        let r = store
            .register(
                "s1",
                "休息提醒",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        assert_eq!(r.next_fire_ms, NOW + 60_000);
        assert!(store.due("s1", NOW + 59_999).is_empty());
        let fired = store.due("s1", NOW + 60_000);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, r.id);
        // 一次性：再次 due 不再触发
        assert!(store.due("s1", NOW + 120_000).is_empty());
    }

    #[test]
    fn register_at_requires_future() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("at"))).unwrap();
        assert_eq!(
            store
                .register("s1", "过去", ReminderTrigger::At { ts_ms: NOW - 1 }, NOW)
                .unwrap_err(),
            ScheduleError::NotFuture
        );
        let r = store
            .register("s1", "未来", ReminderTrigger::At { ts_ms: NOW + 5 }, NOW)
            .unwrap();
        assert!(store.due("s1", NOW + 5).iter().any(|x| x.id == r.id));
    }

    #[test]
    fn register_after_zero_rejected() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("after0"))).unwrap();
        assert_eq!(
            store
                .register("s1", "x", ReminderTrigger::After { seconds: 0 }, NOW)
                .unwrap_err(),
            ScheduleError::NotFuture
        );
    }

    #[test]
    fn register_every_enforces_min_interval() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("every_min"))).unwrap();
        assert_eq!(
            store
                .register(
                    "s1",
                    "x",
                    ReminderTrigger::Every {
                        interval_seconds: 299
                    },
                    NOW
                )
                .unwrap_err(),
            ScheduleError::FrequencyTooHigh
        );
        store
            .register(
                "s1",
                "x",
                ReminderTrigger::Every {
                    interval_seconds: MIN_EVERY_INTERVAL_SECONDS,
                },
                NOW,
            )
            .unwrap();
    }

    #[test]
    fn every_rearms_without_backlog_enumeration() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("every_rearm"))).unwrap();
        let r = store
            .register(
                "s1",
                "打卡",
                ReminderTrigger::Every {
                    interval_seconds: MIN_EVERY_INTERVAL_SECONDS,
                },
                NOW,
            )
            .unwrap();
        let interval_ms = MIN_EVERY_INTERVAL_SECONDS as i64 * 1000;
        // 错过 3 个周期：due 只触发一次，且 next 直接跳到最近一个未来锚点（不补跑）
        let fired = store.due("s1", NOW + interval_ms * 3 + 10);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, r.id);
        let after = store.list("s1");
        assert_eq!(after.len(), 1);
        assert!(!after[0].fired, "every 不置 fired");
        assert_eq!(
            after[0].next_fire_ms,
            NOW + interval_ms * 4,
            "不枚举积压，锚点对齐"
        );
    }

    #[test]
    fn cancel_removes_reminder() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("cancel"))).unwrap();
        let r = store
            .register("s1", "x", ReminderTrigger::After { seconds: 60 }, NOW)
            .unwrap();
        assert!(store.cancel(&r.id));
        assert!(!store.cancel(&r.id));
        assert!(store.list("s1").is_empty());
        assert!(store.due("s1", NOW + 60_000).is_empty());
    }

    #[test]
    fn persistence_survives_reopen() {
        let _g = lock_tests();
        let db = isolated_db("persist");
        {
            let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
            store
                .register("s1", "持久", ReminderTrigger::After { seconds: 60 }, NOW)
                .unwrap();
        }
        let mut store = ScheduleStore::open(Some(db)).unwrap();
        let due = store.due("s1", NOW + 60_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].message, "持久");
    }

    #[test]
    fn empty_message_rejected() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("empty"))).unwrap();
        assert!(matches!(
            store.register("s1", "  ", ReminderTrigger::After { seconds: 60 }, NOW),
            Err(ScheduleError::InvalidRule(_))
        ));
    }

    #[test]
    fn sessions_isolated() {
        let _g = lock_tests();
        let mut store = ScheduleStore::open(Some(isolated_db("iso"))).unwrap();
        store
            .register("a", "x", ReminderTrigger::After { seconds: 60 }, NOW)
            .unwrap();
        store
            .register("b", "y", ReminderTrigger::After { seconds: 60 }, NOW)
            .unwrap();
        assert_eq!(store.list("a").len(), 1);
        assert_eq!(store.due("a", NOW + 60_000).len(), 1);
        assert!(store.due("b", NOW).is_empty());
    }

    #[test]
    fn execute_slash_registers_lists_and_cancels() {
        let _g = lock_tests();
        let db = isolated_db("slash");
        std::env::set_var("MARGUERITE_SCHEDULE_DB", db.to_string_lossy().to_string());
        let out = execute_slash("s1", "/schedule after 600 喝水");
        assert!(out.contains("已注册提醒"), "{out}");
        assert!(out.contains("喝水"));
        let list = execute_slash("s1", "/schedule list");
        assert!(list.contains("喝水"), "{list}");
        // 取首条提醒 id 并取消
        let id = list
            .lines()
            .nth(1)
            .and_then(|l| l.split_whitespace().next())
            .map(|s| s.trim_start_matches('[').trim_end_matches(']').to_string())
            .expect("应有提醒行");
        let cancel = execute_slash("s1", &format!("/schedule cancel {id}"));
        assert!(cancel.contains("已取消"), "{cancel}");
        assert!(execute_slash("s1", "/schedule list").contains("暂无提醒"));
        std::env::remove_var("MARGUERITE_SCHEDULE_DB");
    }

    #[test]
    fn execute_slash_reports_errors() {
        let _g = lock_tests();
        let db = isolated_db("slash_err");
        std::env::set_var("MARGUERITE_SCHEDULE_DB", db.to_string_lossy().to_string());
        assert!(
            execute_slash("s1", "/schedule every 60 太快").contains("下限"),
            "低于 5 分钟应报 FrequencyTooHigh"
        );
        assert!(execute_slash("s1", "/schedule at 不是时刻 x").contains("解析失败"));
        assert!(execute_slash("s1", "/schedule foobar").contains("无效子命令"));
        std::env::remove_var("MARGUERITE_SCHEDULE_DB");
    }

    /// `/games` 目录臂：条目数与 `games::catalog()` 一致（单一事实源，不许执行器自己数）
    #[test]
    fn execute_slash_games_lists_the_catalog() {
        let out = execute_slash("s1", "/games");
        assert!(out.contains("已实装小游戏（3）"), "got: {out}");
        for id in ["2048", "tictactoe", "snake"] {
            assert!(out.contains(id), "目录里应能看到 {id}：{out}");
        }
    }

    /// 尾参必须真的走到引擎：<动作...> 与直接调 `run_game` 必须同串。
    /// 此前 `GamesCmd::Play` 只有 game_id，`/games play tictactoe 0 3 1 4 2` 的落子
    /// 在解析层就被丢掉——执行器无论怎么写都只会拿到空动作。
    #[test]
    fn execute_slash_games_play_passes_moves_to_engine() {
        let via_engine = crate::games::run_game("tictactoe", &["0", "3", "1", "4", "2"]).unwrap();
        let out = execute_slash("s1", "/games play tictactoe 0 3 1 4 2");
        assert!(out.contains("X 获胜"), "got: {out}");
        assert_eq!(out, via_engine, "执行器不得自己拼一份棋局文本");

        let via_engine = crate::games::run_game("2048", &["left", "up"]).unwrap();
        let out = execute_slash("s1", "/games play 2048 left up");
        assert_eq!(out, via_engine, "方向串同样必须到达引擎");
        assert!(out.contains("得分"), "got: {out}");
    }

    /// 未知游戏：如实报错，不兜底成「已启动」
    #[test]
    fn execute_slash_games_reports_failure_honestly() {
        let out = execute_slash("s1", "/games play none 0");
        assert!(out.contains("玩法错误"), "got: {out}");
        assert!(out.contains("未知游戏"), "got: {out}");
    }

    /// `/usage` 三档范围臂：落到真实台账读数（不再是「不由本执行面处理」）
    #[test]
    fn execute_slash_usage_renders_each_range() {
        for (input, label) in [
            ("/usage", "用量（今日）"),
            ("/usage week", "用量（近 7 天）"),
            ("/usage month", "用量（近 30 天）"),
        ] {
            let out = execute_slash("s1", input);
            assert!(out.contains(label), "got: {out}");
            assert!(
                !out.contains("不由本执行面处理"),
                "{input} 不该落到未接线分支：{out}"
            );
        }
    }

    /// 记一笔再读，证明这条臂接的是**活台账**而不是格式化模板：
    /// 断言的是「有实测读数」，不是 `ok:true`。
    #[test]
    fn execute_slash_usage_reflects_a_recorded_event() {
        crate::usage::init();
        crate::usage::record_attributed(
            None,
            "mgt-slash-usage",
            "deepseek-chat",
            &crate::model::llm::TokenUsage {
                prompt_tokens: 111,
                completion_tokens: 22,
                total_tokens: 133,
                cache_read_input_tokens: 0,
                cache_creation_input_tokens: 0,
                cache_reported: false,
                reasoning_tokens: 0,
            },
        );
        let out = execute_slash("s1", "/usage");
        assert!(out.contains("tokens="), "记录后应给实测读数：{out}");
        assert!(
            !out.contains("没有任何用量记录"),
            "刚记了一笔却仍报空台账，说明这条臂没读台账：{out}"
        );
        assert!(out.contains("估算 $"), "got: {out}");
    }

    /// 热力图必须真渲染成 13 周 × 7 天网格（能力表里这条此前只有 WebUI 组件在画）
    #[test]
    fn execute_slash_usage_heatmap_renders_a_week_grid() {
        crate::usage::init();
        crate::usage::record_attributed(
            None,
            "mgt-slash-heatmap",
            "deepseek-chat",
            &crate::model::llm::TokenUsage {
                prompt_tokens: 50,
                completion_tokens: 50,
                total_tokens: 100,
                cache_read_input_tokens: 0,
                cache_creation_input_tokens: 0,
                cache_reported: false,
                reasoning_tokens: 0,
            },
        );
        let out = execute_slash("s1", "/usage heatmap");
        assert!(out.contains("热力图（近 13 周"), "got: {out}");
        let rows: Vec<&str> = out
            .lines()
            .filter(|l| {
                let mut c = l.chars();
                c.next() == Some('w') && c.next().is_some_and(|d| d.is_ascii_digit())
            })
            .collect();
        assert_eq!(rows.len(), 13, "应恰好 13 个周行：{out}");
        for r in &rows {
            // 前缀 "wNN" + 5 空格 = 8 列，其后 7 格 × 单字符 + 6 个分隔空格
            assert_eq!(r.chars().count(), 8 + 13, "每行必须铺满 13 格：{r}");
        }
        assert!(out.contains("图例"), "got: {out}");
        assert!(!out.contains("台账为空"), "已有记录却报空台账：{out}");
    }

    /// `/usage balance`：本仓没有账户接口，只能给预算实测——**不得**编货币数字
    #[test]
    fn execute_slash_usage_balance_does_not_invent_currency() {
        let out = execute_slash("s1", "/usage balance");
        assert!(out.contains("预算"), "余额必须交代成预算口径：{out}");
        assert!(out.contains("账户"), "必须说明余额需接上游账户系统：{out}");
        if out.contains("未配置任何预算") {
            assert!(!out.contains('$'), "无预算配置却印了金额，那是编的：{out}");
        }
    }

    /// bot routine 归属：落库行可查、只在发起它的 bot 会话里触发、重启后仍在。
    #[test]
    fn bot_routine_is_owned_and_scoped_to_its_session() {
        let _g = lock_tests();
        let db = isolated_db("bot_routine");
        let mut store = ScheduleStore::open(Some(db.clone())).unwrap();
        let r_a = store
            .register_for_agent(
                "agent:bot-a:webchat:1",
                "A 的例行",
                ReminderTrigger::After { seconds: 60 },
                NOW,
                Some("bot-a"),
            )
            .unwrap();
        let r_b = store
            .register_for_agent(
                "agent:bot-b:webchat:1",
                "B 的例行",
                ReminderTrigger::After { seconds: 60 },
                NOW,
                Some("bot-b"),
            )
            .unwrap();
        let r_legacy = store
            .register(
                "legacy-session",
                "旧提醒",
                ReminderTrigger::After { seconds: 60 },
                NOW,
            )
            .unwrap();
        assert_eq!(r_a.agent_id.as_deref(), Some("bot-a"));
        assert_eq!(r_b.agent_id.as_deref(), Some("bot-b"));
        assert_eq!(r_legacy.agent_id, None, "旧 register 必须保持无 bot");

        // 结构性守卫：A 的 routine 不得指向 key 明确属于 B 的会话。
        assert!(
            store
                .register_for_agent(
                    "agent:bot-b:webchat:1",
                    "错位 routine",
                    ReminderTrigger::After { seconds: 60 },
                    NOW,
                    Some("bot-a"),
                )
                .is_err(),
            "归属与目标会话的 bot 不一致时必须拒绝"
        );

        // 落库行可查：session_id 与 agent_id 都在。
        let conn = rusqlite::Connection::open(&db).unwrap();
        let (session, owner): (String, Option<String>) = conn
            .query_row(
                "SELECT session_id, agent_id FROM reminders WHERE id = ?1",
                rusqlite::params![r_a.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(session, "agent:bot-a:webchat:1");
        assert_eq!(owner.as_deref(), Some("bot-a"));
        println!(
            "ROUTINE_ROW reminder_id={} session={} agent_id={:?}",
            r_a.id, session, owner
        );

        // A 的提醒只在 A 的上下文触发；用 B 的身份跑 A 的会话 → 0。
        let fired_a = store.due_scoped("agent:bot-a:webchat:1", Some("bot-a"), NOW + 60_000);
        let crossed = store.due_scoped("agent:bot-a:webchat:1", Some("bot-b"), NOW + 60_000);
        println!(
            "ROUTINE_FIRE fired_a={} crossed_b={}",
            fired_a.len(),
            crossed.len()
        );
        assert_eq!(fired_a.len(), 1, "A 的 routine 应在 A 的会话触发");
        assert_eq!(fired_a[0].id, r_a.id);
        assert_eq!(fired_a[0].agent_id.as_deref(), Some("bot-a"));
        assert!(
            crossed.is_empty(),
            "bot B 的身份不得触发 bot A 的 routine：{crossed:?}"
        );

        // 旧提醒行为不变：无 bot 上下文照常触发。
        let legacy = store.due("legacy-session", NOW + 60_000);
        assert_eq!(legacy.len(), 1, "旧提醒必须保持原行为");
        assert_eq!(legacy[0].agent_id, None);

        // 重启后三类归属都在、数量正确。
        drop(store);
        let mut reopened = ScheduleStore::open(Some(db)).unwrap();
        let all = reopened.all();
        println!(
            "ROUTINE_REOPEN all={} bot_a={} bot_b={} legacy_null={}",
            all.len(),
            all.iter()
                .filter(|r| r.agent_id.as_deref() == Some("bot-a"))
                .count(),
            all.iter()
                .filter(|r| r.agent_id.as_deref() == Some("bot-b"))
                .count(),
            all.iter().filter(|r| r.agent_id.is_none()).count()
        );
        assert_eq!(all.len(), 3, "重启后提醒一条不许丢");
        let count = |id: &str| {
            all.iter()
                .filter(|r| r.agent_id.as_deref() == Some(id))
                .count()
        };
        assert_eq!(count("bot-a"), 1, "bot-a 的 routine 必须仍在");
        assert_eq!(count("bot-b"), 1, "bot-b 的 routine 必须仍在");
        assert_eq!(
            all.iter().filter(|r| r.agent_id.is_none()).count(),
            1,
            "无 bot 的旧提醒必须仍是 NULL"
        );
        let a = reopened.due_scoped("agent:bot-a:webchat:1", Some("bot-a"), NOW + 120_000);
        assert!(a.is_empty(), "一次性提醒触发后重启不得重复触发");
    }
}
