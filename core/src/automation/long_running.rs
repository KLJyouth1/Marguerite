//! 长时任务调度器（E 期 automation/ 差异能力）。
//!
//! 提供 7×24 持续运行能力，对齐 nexustar-api `long_running_scheduler.py`：
//! - 注册长时任务（重构/迁移/全量/7x24 等）
//! - 心跳保活、检查点保存（可恢复状态快照）
//! - 超时检测：心跳超 `heartbeat_interval_s * 3` → paused
//! - 自动续跑：paused 且有 checkpoint 且未达 max_retries → resumed（retry+1）
//! - 跨会话恢复：启动时把 running 但心跳超时的任务转 paused 等待续跑
//!
//! 设计为内存态、同步、离线可测；持久化钩子（SQLite）作为后续增量接入。

use std::collections::{BTreeMap, HashMap};

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::orchestration::task_state::{BlockedCode, BlockedOn};

/// 最大重试次数
pub const MAX_RETRIES: u32 = 5;
/// 心跳超时倍数（心跳超 `interval * 此值` 视为超时）
pub const HEARTBEAT_TIMEOUT_MULTIPLIER: i64 = 3;
/// 默认最长运行小时数（7 天）
pub const DEFAULT_MAX_DURATION_HOURS: f64 = 168.0;
/// 静默三档·第一档：产出静默 600s 记为 quiet。
///
/// 只记录、不打扰——任务可能只是在跑一个很长的步骤。三档是给人排查用的，
/// **不得**为了「看得出效果」把阈值调成几秒。
pub const QUIET_LOG_SECS: i64 = 600;
/// 静默三档·第二档：静默 900s 记为 poke，必须落到 `blockedOn` 让用户看见。
pub const QUIET_POKE_SECS: i64 = 900;
/// 静默三档·第三档：静默 1800s 记为 stuck，必须落到 `blockedOn`。
pub const QUIET_STUCK_SECS: i64 = 1800;
/// 终态长任务默认保留条数（按 started_at_ms 保留最新启动的 N 条，仅清理 completed/failed）。
pub const DEFAULT_TERMINAL_TASK_RETENTION: usize = 500;
/// 单个长任务默认保留的 checkpoint 条数（末尾最新恢复点必须保留）。
pub const DEFAULT_CHECKPOINT_RETENTION: usize = 50;
/// 终态长任务默认保留天数：超过此天数的 completed/failed 行按时间窗清理。
///
/// 与条数上限 [`DEFAULT_TERMINAL_TASK_RETENTION`] **并存**（取更严格者）：
/// 条数上限管「有多少行」，时间窗管「行有多老」，两者互不替代。
pub const DEFAULT_TERMINAL_RETENTION_DAYS: i64 = 30;
/// 一天的毫秒数（时间窗换算用）。
const MS_PER_DAY: i64 = 86_400_000;
/// SQLite 淘汰删除的分批 id 数，兼容较小的 SQL 变量上限。
const SQLITE_DELETE_BATCH_SIZE: usize = 500;

/// 合法阶段
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// 分析
    Analyze,
    /// 规划
    Plan,
    /// 执行
    Execute,
    /// 聚合
    Aggregate,
    /// 精炼
    Refine,
}

impl Stage {
    /// 阶段名
    pub fn as_str(&self) -> &'static str {
        match self {
            Stage::Analyze => "analyze",
            Stage::Plan => "plan",
            Stage::Execute => "execute",
            Stage::Aggregate => "aggregate",
            Stage::Refine => "refine",
        }
    }
}

/// 任务状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    /// 待运行
    Pending,
    /// 运行中
    Running,
    /// 已暂停（等待续跑）
    Paused,
    /// 已完成
    Completed,
    /// 已失败
    Failed,
    /// 已恢复
    Resumed,
    /// 已中断（上次运行未完成，重启后被标记；可对外展示）
    Interrupted,
}

impl TaskStatus {
    /// 状态名（snake_case，供 RPC/前端展示）
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Pending => "pending",
            TaskStatus::Running => "running",
            TaskStatus::Paused => "paused",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Resumed => "resumed",
            TaskStatus::Interrupted => "interrupted",
        }
    }
}

/// 静默档位（阈值见 [`QUIET_LOG_SECS`] / [`QUIET_POKE_SECS`] / [`QUIET_STUCK_SECS`]）。
///
/// 为什么分档而不是一个 bool：排查「任务是不是卡住了」需要区分「刚安静」「该提醒」
/// 「该判死」。档位必须能从事件里读出来（见 [`task_view_at`]），不能只写在注释里。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SilenceLevel {
    /// 有产出 / 未静默
    Active,
    /// 静默 ≥600s：只记录
    Quiet,
    /// 静默 ≥900s：poke，必须落到 `blockedOn`
    Poke,
    /// 静默 ≥1800s：stuck，必须落到 `blockedOn`
    Stuck,
}

impl SilenceLevel {
    /// 线上稳定词（不新造状态词）。
    pub fn as_str(self) -> &'static str {
        match self {
            SilenceLevel::Active => "active",
            SilenceLevel::Quiet => "quiet",
            SilenceLevel::Poke => "poke",
            SilenceLevel::Stuck => "stuck",
        }
    }

    /// 按静默秒数归档（边界含等于：600 即 quiet，900 即 poke，1800 即 stuck）。
    pub fn from_silence_seconds(secs: i64) -> Self {
        if secs >= QUIET_STUCK_SECS {
            Self::Stuck
        } else if secs >= QUIET_POKE_SECS {
            Self::Poke
        } else if secs >= QUIET_LOG_SECS {
            Self::Quiet
        } else {
            Self::Active
        }
    }

    /// poke / stuck 必须在界面上可见（quiet 只记录，不打扰）。
    pub fn needs_attention(self) -> bool {
        matches!(self, Self::Poke | Self::Stuck)
    }
}

/// 静默快照：**双信号**——静默时长（输出信号）× 进程是否还活着（存活信号）。
///
/// 为什么必须是两个信号：只看心跳，会把「活着但卡住」当成健康（心跳是独立循环，
/// 不代表有产出）；只看静默，会把「进程已死」当成「还在慢慢跑」。这与 05 Foreman
/// 的 `stream.jsonl` 最后事件时间 + pid 存活同形，但**不抄它 poke 只打印的缺陷**：
/// 这里 poke/stuck 必须经 [`Self::blocked_on`] 落到 `blockedOn` 上。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SilenceSnapshot {
    /// 档位
    pub level: SilenceLevel,
    /// 距最后一次产出的秒数
    pub silent_seconds: i64,
    /// 心跳仍新鲜且任务在跑 = 进程还活着
    pub process_alive: bool,
}

impl SilenceSnapshot {
    /// poke/stuck 落到 `BlockedOn`（走既有七码，不新造状态词）。
    ///
    /// - 进程活着但没输出 → `tool_retry`（还在跑，等待下一次产出）
    /// - 进程已死 → `resource`（需要资源重启，`reason=process_gone`）
    ///
    /// quiet 返回 `None`：只记录，不阻塞。
    pub fn blocked_on(&self) -> Option<BlockedOn> {
        if !self.level.needs_attention() {
            return None;
        }
        let mut params = BTreeMap::new();
        params.insert(
            "silent_seconds".to_string(),
            self.silent_seconds.to_string(),
        );
        if self.process_alive {
            Some(BlockedOn {
                code: BlockedCode::ToolRetry,
                params,
            })
        } else {
            params.insert("reason".to_string(), "process_gone".to_string());
            Some(BlockedOn {
                code: BlockedCode::Resource,
                params,
            })
        }
    }
}

/// 卡住后的下一步动作（只描述决策，不执行模型/工具）。
///
/// 「知道卡住」与「怎么接着干」之间缺的就是这一段：静默快照只回答「是不是卡了」，
/// 这里把卡住翻译成可执行的下一步，供上层直接照做。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StuckAction {
    /// 进程还活着：催一下，等下一次产出（状态不变，poke 已由 blockedOn 表达）
    Poke,
    /// 进程已死：转 paused，交给 `resume_from_checkpoint` 从检查点续跑
    PauseForResume,
    /// 进程已死且重试次数耗尽：转 paused 但不再自动续跑，等人处置
    Exhausted,
}

/// 一次「卡住 → 下一步」的处置建议。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StuckRecovery {
    pub task_id: String,
    /// 距最后一次产出的秒数（判定依据，非心跳）
    pub silent_seconds: i64,
    /// 心跳是否新鲜
    pub process_alive: bool,
    pub action: StuckAction,
    /// 续跑应从哪个阶段接上（无检查点 = analyze）
    pub resume_stage: Stage,
    pub retry_count: u32,
    pub max_retries: u32,
}

/// 任务检查点（可恢复状态快照）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    /// 阶段
    pub stage: Stage,
    /// 状态快照
    pub state: serde_json::Value,
    /// 时间戳（毫秒）
    pub timestamp_ms: i64,
}

/// 长时任务条目
#[derive(Debug, Clone)]
pub struct LongRunningTask {
    /// 任务 id
    pub task_id: String,
    /// 目标描述
    pub goal: String,
    /// 启动时间（毫秒）
    pub started_at_ms: i64,
    /// 最后心跳（毫秒）
    pub last_heartbeat_ms: i64,
    /// 最后一次可见产出的时刻（毫秒）——静默档位的「输出」信号。
    ///
    /// 心跳只代表进程还活着，**不得**刷新它；否则「活着但没输出」永远测不出来。
    /// 检查点会刷新它（见 [`LongRunningTask::save_checkpoint`]），其它真实输出
    /// 请调用 [`LongRunningTask::note_output`]。该字段不入库：重启后 running 任务
    /// 一律转 `Interrupted`，静默判定不参与恢复。
    pub last_output_ms: i64,
    /// 状态
    pub status: TaskStatus,
    /// 检查点列表
    pub checkpoints: Vec<Checkpoint>,
    /// 心跳间隔（秒）
    pub heartbeat_interval_s: i64,
    /// 最长运行小时数
    pub max_duration_hours: f64,
    /// 已重试次数
    pub retry_count: u32,
    /// 最大重试次数
    pub max_retries: u32,
}

impl LongRunningTask {
    /// 构造任务（状态 Running，记录启动心跳）
    pub fn new(task_id: &str, goal: &str, heartbeat_interval_s: i64) -> Self {
        let now = Utc::now().timestamp_millis();
        Self {
            task_id: task_id.to_string(),
            goal: goal.to_string(),
            started_at_ms: now,
            last_heartbeat_ms: now,
            last_output_ms: now,
            status: TaskStatus::Running,
            checkpoints: Vec::new(),
            heartbeat_interval_s: heartbeat_interval_s.max(1),
            max_duration_hours: DEFAULT_MAX_DURATION_HOURS,
            retry_count: 0,
            max_retries: MAX_RETRIES,
        }
    }

    /// 发送心跳（更新最后心跳时间）
    pub fn heartbeat(&mut self) {
        self.last_heartbeat_ms = Utc::now().timestamp_millis();
    }

    /// 保存检查点（仅保留最近 [`DEFAULT_CHECKPOINT_RETENTION`] 条）
    pub fn save_checkpoint(&mut self, stage: Stage, state: serde_json::Value) {
        let now = Utc::now().timestamp_millis();
        self.checkpoints.push(Checkpoint {
            stage,
            state,
            timestamp_ms: now,
        });
        self.truncate_checkpoints(DEFAULT_CHECKPOINT_RETENTION);
        // 检查点就是真实产出：静默档位的「输出」信号随之刷新（心跳不刷新）。
        self.note_output(now);
    }

    /// 删除最旧检查点，但至少保留末尾一条（最新恢复点绝不能被裁掉）。
    fn truncate_checkpoints(&mut self, retention: usize) -> usize {
        let excess = self.checkpoints.len().saturating_sub(retention.max(1));
        if excess > 0 {
            self.checkpoints.drain(..excess);
        }
        excess
    }

    /// 记录一次可见产出（有输出但还没到检查点时调用）。
    ///
    /// 只允许时间前进，乱序的旧时间戳不得把静默时长改小。
    pub fn note_output(&mut self, now_ms: i64) {
        if now_ms > self.last_output_ms {
            self.last_output_ms = now_ms;
        }
    }

    /// 心跳是否超时（now_ms - last_heartbeat_ms > interval_s * 倍数 * 1000ms）
    /// 注意：右侧须把「秒×倍数」换算成毫秒，与左侧 now_ms/last_heartbeat_ms 同单位。
    /// 秒必须乘 1000 换算成毫秒；漏掉会导致 90ms 无心跳即误判超时。
    pub fn is_heartbeat_stale(&self, now_ms: i64) -> bool {
        now_ms - self.last_heartbeat_ms
            > self.heartbeat_interval_s * HEARTBEAT_TIMEOUT_MULTIPLIER * 1000
    }

    /// 距最后一次产出的秒数（不为负）。
    pub fn silence_seconds(&self, now_ms: i64) -> i64 {
        (now_ms - self.last_output_ms).max(0) / 1000
    }

    /// 进程存活信号：心跳仍新鲜，且任务处于 running / resumed。
    ///
    /// 这是「进程已死」与「活着但没输出」两条分支的判据：心跳陈旧 = 已死。
    pub fn process_alive(&self, now_ms: i64) -> bool {
        matches!(self.status, TaskStatus::Running | TaskStatus::Resumed)
            && !self.is_heartbeat_stale(now_ms)
    }

    /// 双信号静默快照（输出 × 存活）。
    ///
    /// 终态（completed / failed / interrupted）一律 `Active`：任务已经结束，
    /// 不该再被标成 stuck。
    pub fn silence_snapshot(&self, now_ms: i64) -> SilenceSnapshot {
        let silent_seconds = self.silence_seconds(now_ms);
        let level = match self.status {
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Interrupted => {
                SilenceLevel::Active
            }
            _ => SilenceLevel::from_silence_seconds(silent_seconds),
        };
        SilenceSnapshot {
            level,
            silent_seconds,
            process_alive: self.process_alive(now_ms),
        }
    }

    /// 最新检查点
    pub fn latest_checkpoint(&self) -> Option<&Checkpoint> {
        self.checkpoints.last()
    }
}

/// 长时任务调度器
#[derive(Debug)]
pub struct LongRunningScheduler {
    /// 任务表
    pub tasks: HashMap<String, LongRunningTask>,
    /// completed/failed 任务保留上限（运行中/暂停等状态不参与淘汰）
    terminal_task_retention: usize,
    /// 终态任务保留天数；`None` = 时间窗关闭（只按条数上限淘汰）。
    ///
    /// 生产单例 [`global`] 设为 [`DEFAULT_TERMINAL_RETENTION_DAYS`]；关闭态只给
    /// 「只验条数上限」的夹具用，避免真实时钟把 1970 年播种的终态行全裁掉。
    terminal_retention_days: Option<i64>,
    /// 每个任务保留的最近 checkpoint 上限（至少 1，保护最新恢复点）
    checkpoint_retention: usize,
}

impl Default for LongRunningScheduler {
    fn default() -> Self {
        Self {
            tasks: HashMap::new(),
            terminal_task_retention: DEFAULT_TERMINAL_TASK_RETENTION,
            terminal_retention_days: None,
            checkpoint_retention: DEFAULT_CHECKPOINT_RETENTION,
        }
    }
}

#[derive(Default)]
struct RetentionChanges {
    removed_task_ids: Vec<String>,
    trimmed_checkpoint_task_ids: Vec<String>,
    removed_checkpoints: usize,
}

impl LongRunningScheduler {
    /// 创建空调度器
    pub fn new() -> Self {
        Self::default()
    }

    /// 裁剪 checkpoint 与超额终态任务（无参包装：真实时钟）。
    ///
    /// 只自动清理 completed/failed。本类型没有 cancelled 状态，interrupted 仍可能需要
    /// 人工追溯，因此与 pending/running/paused/resumed 一样不参与自动淘汰。
    ///
    /// 生产入口一律经 [`Self::enforce_retention_at`] / [`Self::persist_quiet_at`] 走真实
    /// 时钟；本包装只保留给既有回归用例（`checkpoint_retention_is_bounded_*` 直接调用它）。
    #[cfg(test)]
    fn enforce_retention(&mut self) -> RetentionChanges {
        self.enforce_retention_at(Utc::now().timestamp_millis())
    }

    /// 带注入时钟的保留清理（测试用固定 `now_ms`，避免墙钟口径做判据）。
    fn enforce_retention_at(&mut self, now_ms: i64) -> RetentionChanges {
        let mut changes = RetentionChanges::default();
        let checkpoint_limit = self.checkpoint_retention.max(1);
        for task in self.tasks.values_mut() {
            let excess = task.checkpoints.len().saturating_sub(checkpoint_limit);
            if excess > 0 {
                task.checkpoints.drain(..excess);
                changes.removed_checkpoints += excess;
                changes
                    .trimmed_checkpoint_task_ids
                    .push(task.task_id.clone());
            }
        }

        let task_limit = self.terminal_task_retention.max(1);
        // 时间窗先跑：超期终态行直接出局，剩下的才轮到条数上限（两者并存，取更严格者）。
        let expired_ids = self.expired_terminal_task_ids(now_ms);
        for id in &expired_ids {
            self.tasks.remove(id);
        }
        let mut terminal: Vec<&LongRunningTask> = self
            .tasks
            .values()
            .filter(|task| matches!(task.status, TaskStatus::Completed | TaskStatus::Failed))
            .collect();
        // 最旧在前；时间相同时以 task_id 保证删除集合稳定，不依赖 HashMap 迭代顺序。
        terminal.sort_by(|a, b| {
            (a.started_at_ms, a.last_heartbeat_ms, &a.task_id).cmp(&(
                b.started_at_ms,
                b.last_heartbeat_ms,
                &b.task_id,
            ))
        });
        let excess = terminal.len().saturating_sub(task_limit);
        let mut removed_ids: Vec<String> = terminal[..excess]
            .iter()
            .map(|task| task.task_id.clone())
            .collect();
        for id in &removed_ids {
            self.tasks.remove(id);
        }
        if !removed_ids.is_empty() || !expired_ids.is_empty() || changes.removed_checkpoints > 0 {
            tracing::info!(
                terminal_tasks_removed = removed_ids.len(),
                expired_tasks_removed = expired_ids.len(),
                checkpoints_removed = changes.removed_checkpoints,
                terminal_task_limit = task_limit,
                checkpoint_limit,
                "长任务台账保留策略已裁剪旧记录"
            );
        }
        removed_ids.extend(expired_ids);
        changes.removed_task_ids = removed_ids;
        changes
    }

    /// 按时间窗应清理的终态任务 id（`now_ms` 由调用方注入）。
    ///
    /// 锚点取 `last_heartbeat_ms` —— 任务最后一次存活信号，最接近「何时终结」。
    /// `terminal_retention_days` 为 `None`（或 ≤0）时时间窗关闭，返回空集：只按条数
    /// 上限淘汰。`now_ms` 早于锚点（时钟回拨）时差值为负，不会被误判为超期。
    fn expired_terminal_task_ids(&self, now_ms: i64) -> Vec<String> {
        let Some(days) = self.terminal_retention_days else {
            return Vec::new();
        };
        if days <= 0 {
            return Vec::new();
        }
        let window_ms = days.saturating_mul(MS_PER_DAY);
        let mut ids: Vec<String> = self
            .tasks
            .values()
            .filter(|task| matches!(task.status, TaskStatus::Completed | TaskStatus::Failed))
            .filter(|task| now_ms.saturating_sub(task.last_heartbeat_ms) > window_ms)
            .map(|task| task.task_id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// 当前内存状态下将被淘汰的终态任务 id（条数上限 + 时间窗）。
    ///
    /// `persist(&self)` 不能直接改 HashMap，但必须跳过这些行，否则刚删除的任务会在
    /// 同一次 upsert 中被写回；正常变更路径则由 [`Self::persist_quiet`] 先真正移除。
    fn stale_terminal_task_ids_at(&self, now_ms: i64) -> std::collections::HashSet<String> {
        let limit = self.terminal_task_retention.max(1);
        // 超期行无论是否在保留条数内都要删；条数上限只对剩下的终态行排序取余。
        let expired: std::collections::HashSet<String> =
            self.expired_terminal_task_ids(now_ms).into_iter().collect();
        let mut terminal: Vec<&LongRunningTask> = self
            .tasks
            .values()
            .filter(|task| {
                matches!(task.status, TaskStatus::Completed | TaskStatus::Failed)
                    && !expired.contains(&task.task_id)
            })
            .collect();
        terminal.sort_by(|a, b| {
            (b.started_at_ms, b.last_heartbeat_ms, &b.task_id).cmp(&(
                a.started_at_ms,
                a.last_heartbeat_ms,
                &a.task_id,
            ))
        });
        let mut ids: std::collections::HashSet<String> = terminal
            .iter()
            .skip(limit)
            .map(|task| task.task_id.clone())
            .collect();
        ids.extend(expired);
        ids
    }

    /// 注册长时任务，返回 task_id
    pub fn register(&mut self, goal: &str, heartbeat_interval_s: i64) -> String {
        // 同一毫秒可能注册多个任务；时间戳不是唯一键，碰撞会覆盖在途任务。
        let id = format!("lrt-{}", uuid::Uuid::new_v4());
        let task = LongRunningTask::new(&id, goal, heartbeat_interval_s);
        self.tasks.insert(id.clone(), task);
        self.persist_quiet();
        id
    }

    /// 获取任务
    pub fn get(&self, id: &str) -> Option<&LongRunningTask> {
        self.tasks.get(id)
    }

    /// 心跳保活
    pub fn heartbeat(&mut self, id: &str) -> Result<()> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        t.heartbeat();
        Ok(())
    }

    /// 保存检查点
    pub fn save_checkpoint(
        &mut self,
        id: &str,
        stage: Stage,
        state: serde_json::Value,
    ) -> Result<()> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        t.save_checkpoint(stage, state);
        self.persist_quiet();
        Ok(())
    }

    /// 超时检测：把心跳超时的 running 任务转 paused，返回被暂停的任务 id。
    pub fn timeout_detect(&mut self, now_ms: i64) -> Vec<String> {
        let mut paused = Vec::new();
        for t in self.tasks.values_mut() {
            if t.status == TaskStatus::Running && t.is_heartbeat_stale(now_ms) {
                t.status = TaskStatus::Paused;
                paused.push(t.task_id.clone());
            }
        }
        if !paused.is_empty() {
            self.persist_quiet();
        }
        paused
    }

    /// 自动续跑：paused 且有检查点且未达 max_retries → Resumed（retry+1）。
    pub fn resume(&mut self, id: &str) -> Result<()> {
        self.resume_from_checkpoint(id).map(|_| ())
    }

    /// 自动续跑并返回「从哪个检查点接着干」。
    ///
    /// 判据：`paused` **或 `interrupted`**（两者都表示「不在跑」）+ 有检查点 +
    /// 未达重试上限。审计 CTL-08：重启恢复会把上次 Running 一律标成 `Interrupted`，
    /// 而此处只认 `paused` → 带检查点的中断任务永远无法续跑。
    pub fn resume_from_checkpoint(&mut self, id: &str) -> Result<Checkpoint> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        if !matches!(t.status, TaskStatus::Paused | TaskStatus::Interrupted) {
            return Err(anyhow!(
                "任务非 paused/interrupted 状态，无法续跑: {:?}",
                t.status
            ));
        }
        let checkpoint = t
            .latest_checkpoint()
            .cloned()
            .ok_or_else(|| anyhow!("无检查点，无法续跑"))?;
        if t.retry_count >= t.max_retries {
            return Err(anyhow!("已达最大重试次数 {}", t.max_retries));
        }
        t.retry_count += 1;
        t.status = TaskStatus::Resumed;
        t.heartbeat();
        self.persist_quiet();
        Ok(checkpoint)
    }

    /// 卡住处置：把 `SilenceLevel::Stuck` 翻译成下一步动作。
    ///
    /// - 进程还活着 → `Poke`，状态不动（心跳新鲜，杀进程只会把能跑的任务弄死）；
    /// - 进程已死 → 转 `Paused`，返回 `PauseForResume`（重试耗尽则 `Exhausted`），
    ///   这样既有的 [`Self::resume_from_checkpoint`] 就能接管，而不是永远停在 Running。
    ///
    /// 只认静默档位，不重复实现阈值；返回按 task_id 排序，保证可测与可复现。
    pub fn recover_stuck(&mut self, now_ms: i64) -> Vec<StuckRecovery> {
        let mut recovered = Vec::new();
        let mut changed = false;
        for t in self.tasks.values_mut() {
            if !matches!(t.status, TaskStatus::Running | TaskStatus::Resumed) {
                continue;
            }
            let snapshot = t.silence_snapshot(now_ms);
            if snapshot.level != SilenceLevel::Stuck {
                continue;
            }
            let resume_stage = t
                .latest_checkpoint()
                .map(|checkpoint| checkpoint.stage)
                .unwrap_or(Stage::Analyze);
            let action = if snapshot.process_alive {
                StuckAction::Poke
            } else {
                t.status = TaskStatus::Paused;
                changed = true;
                if t.retry_count >= t.max_retries {
                    StuckAction::Exhausted
                } else {
                    StuckAction::PauseForResume
                }
            };
            recovered.push(StuckRecovery {
                task_id: t.task_id.clone(),
                silent_seconds: snapshot.silent_seconds,
                process_alive: snapshot.process_alive,
                action,
                resume_stage,
                retry_count: t.retry_count,
                max_retries: t.max_retries,
            });
        }
        if changed {
            self.persist_quiet();
        }
        recovered.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        recovered
    }

    /// 显式暂停：running/resumed → paused（心跳保活停止，等待续跑）
    pub fn pause(&mut self, id: &str) -> Result<()> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        if !matches!(t.status, TaskStatus::Running | TaskStatus::Resumed) {
            return Err(anyhow!(
                "任务非 running/resumed 状态，无法暂停: {:?}",
                t.status
            ));
        }
        t.status = TaskStatus::Paused;
        self.persist_quiet();
        Ok(())
    }

    /// 标记完成
    pub fn complete(&mut self, id: &str) -> Result<()> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        t.status = TaskStatus::Completed;
        self.persist_quiet();
        Ok(())
    }

    /// 标记失败
    pub fn fail(&mut self, id: &str) -> Result<()> {
        let t = self
            .tasks
            .get_mut(id)
            .ok_or_else(|| anyhow!("未找到长时任务: {id}"))?;
        t.status = TaskStatus::Failed;
        self.persist_quiet();
        Ok(())
    }

    /// 列出所有任务
    pub fn list(&self) -> Vec<&LongRunningTask> {
        self.tasks.values().collect()
    }

    /// 跨会话恢复：启动时把 running 但心跳超时的任务转 paused 等待续跑。
    pub fn restore_on_startup(&mut self, now_ms: i64) -> Vec<String> {
        self.timeout_detect(now_ms)
    }

    /// 启动恢复：上次未完成（running）的长任务在重启后视为中断，
    /// 一次性标记为 `Interrupted` 并持久化，供上层展示/人工处置。
    pub fn recover_unfinished_on_startup(&mut self) -> Vec<String> {
        let mut interrupted = Vec::new();
        for t in self.tasks.values_mut() {
            if t.status == TaskStatus::Running {
                t.status = TaskStatus::Interrupted;
                interrupted.push(t.task_id.clone());
            }
        }
        if !interrupted.is_empty() {
            self.persist_quiet();
        }
        interrupted
    }

    /// 查询未完成的长任务（非 completed/failed/interrupted），供上层展示待办。
    pub fn unfinished(&self) -> Vec<&LongRunningTask> {
        self.tasks
            .values()
            .filter(|t| {
                matches!(
                    t.status,
                    TaskStatus::Pending
                        | TaskStatus::Running
                        | TaskStatus::Paused
                        | TaskStatus::Resumed
                )
            })
            .collect()
    }
}

/// 全局长时任务调度器单例（网关/引擎/工具共用；进程内跨会话保活）。
pub fn global() -> &'static std::sync::Mutex<LongRunningScheduler> {
    static S: std::sync::OnceLock<std::sync::Mutex<LongRunningScheduler>> =
        std::sync::OnceLock::new();
    S.get_or_init(|| {
        let mut s = LongRunningScheduler::new();
        // 生产台账开启终态时间窗（`new()` 默认关闭，只给「只验条数上限」的夹具用）：
        // 只靠条数上限时，一张久未变动的库会把最老的终态行一直留着。
        s.terminal_retention_days = Some(DEFAULT_TERMINAL_RETENTION_DAYS);
        // 启动恢复：跨会话把 running 但心跳超时的任务转 paused（内存态恢复，
        // 同时从 SQLite 拉回已完成/未完成任务，保证 RPC 列表跨重启完整）。
        if let Err(e) = s.restore_from_sqlite() {
            tracing::warn!(err = %e, "长时任务 SQLite 恢复失败（继续内存态运行）");
        }
        std::sync::Mutex::new(s)
    })
}

// ---------------------------------------------------------------------------
// SQLite 持久化（跨会话恢复；rusqlite bundled，无外部依赖）
// ---------------------------------------------------------------------------

/// 长时任务数据库路径（`~/.marguerite/long_running.db`；测试可用 `MARGUERITE_LONG_RUNNING_DB` 覆盖）
pub fn sqlite_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MARGUERITE_LONG_RUNNING_DB") {
        if !p.trim().is_empty() {
            return std::path::PathBuf::from(p);
        }
    }
    crate::persistence::config::Config::config_dir().join("long_running.db")
}

/// 打开（自动建目录 + 建表）
fn open_db() -> Result<rusqlite::Connection> {
    let path = sqlite_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let db = rusqlite::Connection::open(&path)?;
    // 日志模式与同步级别（真机事故 2026-10-23 的根因）：
    // 默认 `journal_mode=DELETE` + `synchronous=FULL` 时，每条语句都是一次独立事务并
    // fsync。long_running 表累计 8279 条后，`persist()` 的全量重写实测 **49.5s**
    //（同库同数据改 WAL/NORMAL 仅 0.22s）。这条路径在 `orchestrate.run` 的请求
    // 处理里同步执行 → 发送蜂群后 RPC 数十秒到数分钟不返回，前端表现为
    // 「确认发送没反应」，两个 slow-dispatch worker 也会被一起占满。
    // WAL 允许读写并发、NORMAL 只在小概率掉电时丢最后一批事务（长任务台账可重建），
    // 换来全量重写亚秒级。busy_timeout 让并发写等待而不是立刻 SQLITE_BUSY。
    let _: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.busy_timeout(std::time::Duration::from_secs(BUSY_TIMEOUT_SECS))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS long_running_tasks (
            task_id TEXT PRIMARY KEY,
            goal TEXT NOT NULL,
            status TEXT NOT NULL,
            started_at_ms INTEGER NOT NULL,
            last_heartbeat_ms INTEGER NOT NULL,
            heartbeat_interval_s INTEGER NOT NULL,
            max_duration_hours REAL NOT NULL,
            retry_count INTEGER NOT NULL,
            max_retries INTEGER NOT NULL,
            checkpoints_json TEXT NOT NULL,
            updated_at_ms INTEGER NOT NULL
        );",
    )?;
    Ok(db)
}

fn status_str(s: TaskStatus) -> &'static str {
    s.as_str()
}

fn status_from_str(s: &str) -> Result<TaskStatus> {
    match s {
        "pending" => Ok(TaskStatus::Pending),
        "running" => Ok(TaskStatus::Running),
        "paused" => Ok(TaskStatus::Paused),
        "completed" => Ok(TaskStatus::Completed),
        "failed" => Ok(TaskStatus::Failed),
        "resumed" => Ok(TaskStatus::Resumed),
        "interrupted" => Ok(TaskStatus::Interrupted),
        _ => Err(anyhow!("未知长时任务状态 `{s}`，拒绝按 pending 恢复")),
    }
}

fn checkpoint_json(cps: &[Checkpoint]) -> String {
    serde_json::to_string(cps).unwrap_or_else(|_| "[]".to_string())
}

fn checkpoint_from_json(s: &str) -> Vec<Checkpoint> {
    // 解析失败不能静默降级成空断点：那会让「任务有断点但恢复不了」看起来像
    // 「本来没有断点」。只读路径不改库，原始记录仍在 SQLite 里可人工抢救。
    serde_json::from_str(s).unwrap_or_else(|error| {
        tracing::warn!(
            error = %error,
            raw_len = s.len(),
            "长任务断点反序列化失败，本次按空断点恢复（原始记录仍保留在库中）"
        );
        Vec::new()
    })
}

impl LongRunningScheduler {
    /// 持久化全部任务到 SQLite（幂等 upsert）。
    ///
    /// **单事务批量写入**：此前是逐行 autocommit —— 每行一次隐式事务 + fsync，
    /// 台账涨到数千条后单次重写要几十秒（见 [`open_db`] 的实测数据）。所有行共用
    /// 一条事务后只剩一次提交，全量重写在 WAL 下 <0.3s。
    pub fn persist(&self) -> Result<()> {
        self.persist_inner_at(Utc::now().timestamp_millis(), &[])
    }

    /// `pruned_task_ids` 是已从内存移除、需要在同一事务里删除的行。
    ///
    /// `now_ms` 同时决定「哪些行按保留策略该被淘汰」与 `updated_at_ms` 口径，
    /// 两者必须同源，否则注入时钟的用例会出现「按注入时钟淘汰、按墙钟写时间戳」。
    fn persist_inner_at(&self, now_ms: i64, pruned_task_ids: &[String]) -> Result<()> {
        let mut db = open_db()?;
        let now = now_ms;
        let mut deleted_tasks = self.stale_terminal_task_ids_at(now_ms);
        deleted_tasks.extend(pruned_task_ids.iter().cloned());
        let tx = db.transaction()?;
        for t in self.tasks.values() {
            if deleted_tasks.contains(&t.task_id) {
                continue;
            }
            let checkpoint_limit = self.checkpoint_retention.max(1);
            let checkpoint_start = t.checkpoints.len().saturating_sub(checkpoint_limit);
            let checkpoints = checkpoint_json(&t.checkpoints[checkpoint_start..]);
            tx.execute(
                "INSERT INTO long_running_tasks
                    (task_id, goal, status, started_at_ms, last_heartbeat_ms,
                     heartbeat_interval_s, max_duration_hours, retry_count, max_retries,
                     checkpoints_json, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(task_id) DO UPDATE SET
                    goal=excluded.goal, status=excluded.status,
                    started_at_ms=excluded.started_at_ms, last_heartbeat_ms=excluded.last_heartbeat_ms,
                    heartbeat_interval_s=excluded.heartbeat_interval_s,
                    max_duration_hours=excluded.max_duration_hours,
                    retry_count=excluded.retry_count, max_retries=excluded.max_retries,
                    checkpoints_json=excluded.checkpoints_json, updated_at_ms=excluded.updated_at_ms",
                rusqlite::params![
                    t.task_id,
                    t.goal,
                    status_str(t.status),
                    t.started_at_ms,
                    t.last_heartbeat_ms,
                    t.heartbeat_interval_s,
                    t.max_duration_hours,
                    t.retry_count,
                    t.max_retries,
                    checkpoints,
                    now,
                ],
            )?;
        }
        // 只删除本轮明确淘汰的 id。不能按「库里存在、内存不存在」做 NOT IN 全量删除：
        // 新建但尚未 restore 的调度器可能只持有少量任务，那会误删其他仍需保留的记录。
        tx.commit()?;
        let ids: Vec<String> = deleted_tasks.into_iter().collect();
        let deleted_rows = self.delete_sqlite_tasks(&ids)?;
        if deleted_rows > 0 {
            tracing::info!(deleted_rows, "长任务持久化已删除淘汰的 SQLite 行");
        }
        Ok(())
    }

    fn delete_sqlite_tasks(&self, task_ids: &[String]) -> Result<usize> {
        if task_ids.is_empty() {
            return Ok(0);
        }
        let mut db = open_db()?;
        let tx = db.transaction()?;
        let mut deleted_rows = 0usize;
        for batch in task_ids.chunks(SQLITE_DELETE_BATCH_SIZE) {
            let placeholders = vec!["?"; batch.len()].join(",");
            let sql = format!("DELETE FROM long_running_tasks WHERE task_id IN ({placeholders})");
            deleted_rows += tx.execute(&sql, rusqlite::params_from_iter(batch.iter()))?;
        }
        tx.commit()?;
        Ok(deleted_rows)
    }

    /// 启动裁剪只更新确实超长的 checkpoint JSON；不重写其他列、不把解析失败的
    /// 原始 JSON 静默替换成 `[]`（那些任务没有成功反序列化出可裁剪的 Vec）。
    fn update_trimmed_checkpoints(&self, task_ids: &[String]) -> Result<()> {
        let mut db = open_db()?;
        let tx = db.transaction()?;
        for id in task_ids {
            let Some(task) = self.tasks.get(id) else {
                continue;
            };
            tx.execute(
                "UPDATE long_running_tasks SET checkpoints_json = ?1 WHERE task_id = ?2",
                rusqlite::params![checkpoint_json(&task.checkpoints), id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 从 SQLite 恢复全部任务（跨会话恢复；内存态为空时加载，已有则不覆盖）。
    pub fn restore_from_sqlite(&mut self) -> Result<()> {
        self.restore_from_sqlite_at(Utc::now().timestamp_millis())
    }

    /// 带注入时钟的恢复（启动保留清理用 `now_ms` 判定时间窗）。
    pub fn restore_from_sqlite_at(&mut self, now_ms: i64) -> Result<()> {
        let db = open_db()?;
        let mut stmt = db.prepare(
            "SELECT task_id, goal, status, started_at_ms, last_heartbeat_ms,
                    heartbeat_interval_s, max_duration_hours, retry_count, max_retries,
                    checkpoints_json
             FROM long_running_tasks",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, f64>(6)?,
                row.get::<_, u32>(7)?,
                row.get::<_, u32>(8)?,
                row.get::<_, String>(9)?,
            ))
        })?;
        for row in rows {
            let (
                task_id,
                goal,
                status,
                started,
                heartbeat,
                interval,
                max_hours,
                retry,
                max_retries,
                cps,
            ) = row?;
            if self.tasks.contains_key(&task_id) {
                continue; // 不覆盖内存中已在运行的任务
            }
            let status = status_from_str(&status)?;
            self.tasks.insert(
                task_id.clone(),
                LongRunningTask {
                    task_id,
                    goal,
                    started_at_ms: started,
                    last_heartbeat_ms: heartbeat,
                    // 静默字段不入库：重启后 running 一律转 Interrupted，
                    // 这里用最后心跳兜底，只保证内存对象自洽。
                    last_output_ms: heartbeat,
                    status,
                    checkpoints: checkpoint_from_json(&cps),
                    heartbeat_interval_s: interval,
                    max_duration_hours: max_hours,
                    retry_count: retry,
                    max_retries,
                },
            );
        }
        // 后续恢复/保留清理会重新打开同一 SQLite 库；先释放语句和连接
        // （`rows` 已在上面的 for 循环中消耗，无需再 drop）。
        drop(stmt);
        drop(db);
        // 跨会话恢复语义：上次未完成（running）的长任务在重启后标记为中断。
        if self
            .tasks
            .values()
            .any(|task| task.status == TaskStatus::Running)
        {
            self.recover_unfinished_on_startup();
        }
        // 旧版本积累的超额终态任务 / 超长 checkpoints 在启动时也要收敛；否则仅靠
        // 后续新写入，历史大行仍会在每次全量 upsert 中被反复读取和序列化。
        let changes = self.enforce_retention_at(now_ms);
        if !changes.removed_task_ids.is_empty() {
            self.delete_sqlite_tasks(&changes.removed_task_ids)?;
        }
        if !changes.trimmed_checkpoint_task_ids.is_empty() {
            self.update_trimmed_checkpoints(&changes.trimmed_checkpoint_task_ids)?;
        }
        Ok(())
    }

    /// 便捷：先执行有界保留，再持久化当前状态（供 RPC/runner 变更后调用）。
    pub fn persist_quiet(&mut self) {
        self.persist_quiet_at(Utc::now().timestamp_millis())
    }

    /// 带注入时钟的 `persist_quiet`（测试用固定 `now_ms`）。
    pub fn persist_quiet_at(&mut self, now_ms: i64) {
        let changes = self.enforce_retention_at(now_ms);
        if let Err(e) = self.persist_inner_at(now_ms, &changes.removed_task_ids) {
            tracing::warn!(err = %e, "长时任务持久化失败（忽略，继续内存态）");
        }
    }
}

/// 任务只读画像（供 RPC 与前端展示）
pub fn task_view(t: &LongRunningTask) -> serde_json::Value {
    task_view_at(t, Utc::now().timestamp_millis())
}

/// 带静默档位的只读画像（`now_ms` 由调用方给：同一列表内所有任务用同一时刻口径）。
///
/// 档位、静默秒数、阈值、进程存活全部进 payload——用户与前端**从事件里读**，
/// 不需要去读常量注释。poke/stuck 额外带 `blockedOn`（键不存在 = 未阻塞）。
pub fn task_view_at(t: &LongRunningTask, now_ms: i64) -> serde_json::Value {
    let snapshot = t.silence_snapshot(now_ms);
    let mut view = serde_json::json!({
        "taskId": t.task_id,
        "goal": t.goal,
        "status": t.status.as_str(),
        "startedAtMs": t.started_at_ms,
        "lastHeartbeatMs": t.last_heartbeat_ms,
        "heartbeatIntervalS": t.heartbeat_interval_s,
        "maxDurationHours": t.max_duration_hours,
        "retryCount": t.retry_count,
        "maxRetries": t.max_retries,
        "silentSeconds": snapshot.silent_seconds,
        "silenceLevel": snapshot.level.as_str(),
        "processAlive": snapshot.process_alive,
        "silenceThresholdsS": {
            "quiet": QUIET_LOG_SECS,
            "poke": QUIET_POKE_SECS,
            "stuck": QUIET_STUCK_SECS,
        },
        "checkpoints": t.checkpoints.iter().map(|c| serde_json::json!({
            "stage": c.stage.as_str(),
            "state": c.state,
            "timestampMs": c.timestamp_ms,
        })).collect::<Vec<_>>(),
    });
    if let Some(blocked) = snapshot.blocked_on() {
        if let Ok(value) = serde_json::to_value(&blocked) {
            view["blockedOn"] = value;
        }
    }
    view
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 长任务库的锁等待上限（秒）。
use crate::timeouts::BUSY_TIMEOUT_SECS;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 本模块全部测试共享进程级 SQLite 持久化：`sqlite_persist_and_restore_roundtrip`
    /// 会通过 `MARGUERITE_LONG_RUNNING_DB` 环境变量切换库路径，而其余测试的
    /// `register()` 内部 `persist_quiet()` 也会落库（默认配置目录或环境变量指向的临时库），
    /// 并行执行会互相污染（恢复计数偏差 / 心跳误判）。统一串行化保证确定性。
    fn lock_tests() -> tokio::sync::MutexGuard<'static, ()> {
        crate::tests::test_serialization::lock_blocking()
    }

    /// 落库用例的隔离入口（沿用 task_queue / trust / goal 的 `with_temp_db` 约定）。
    ///
    /// ⚠️ **凡调用 `register()` / `persist()` / `restore_from_sqlite()` 的用例，必须先调用本函数**：
    /// `sqlite_path()` 在未设 `MARGUERITE_LONG_RUNNING_DB` 时的回退是真实
    /// `Config::config_dir()`，开箱跑一次 `cargo test --lib` 就会往用户真实
    /// `~/.marguerite/long_running.db` 塞夹具任务（2026-11-26 实测 14,718 行，
    /// failed 1,436 / interrupted 5,206）。纯内存用例（只碰 `LongRunningTask`）不受此约束。
    fn with_temp_db(
        tag: &str,
    ) -> (
        std::path::PathBuf,
        std::path::PathBuf,
        crate::tests::test_serialization::EnvVarGuard,
    ) {
        let tmp = crate::tests::test_serialization::unique_temp_path(tag);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("lrt.db");
        let guard = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_LONG_RUNNING_DB",
            db_path.as_os_str(),
        );
        (tmp, db_path, guard)
    }

    /// 隔离入口自身的守卫：`sqlite_path()` 必须读 `MARGUERITE_LONG_RUNNING_DB`。
    ///
    /// 若该读取被删掉或改名，上面所有 `with_temp_db` 用例会安静地改写到真实
    /// `~/.marguerite/long_running.db` 却仍然全绿 —— 所以这里单独钉死，让漂移立刻见红。
    #[test]
    fn sqlite_path_honors_env_override() {
        let _g = lock_tests();
        let (tmp, db_path, _db_env) = with_temp_db("long-running-env-guard");
        assert_eq!(sqlite_path(), db_path);
        assert_ne!(
            db_path,
            crate::persistence::config::Config::config_dir().join("long_running.db")
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn register_creates_running_task() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-register");
        let mut s = LongRunningScheduler::new();
        let id = s.register("全量迁移", 30);
        let t = s.get(&id).unwrap();
        assert_eq!(t.status, TaskStatus::Running);
        assert_eq!(t.goal, "全量迁移");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn heartbeat_updates_timestamp() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-heartbeat");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        // 推进任务时间：直接改 started 较早，再 heartbeat
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms -= 1000;
        let before = s.get(&id).unwrap().last_heartbeat_ms;
        s.heartbeat(&id).unwrap();
        let after = s.get(&id).unwrap().last_heartbeat_ms;
        assert!(after >= before);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn save_and_latest_checkpoint() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-checkpoint");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        s.save_checkpoint(&id, Stage::Plan, json!({"step": 1}))
            .unwrap();
        s.save_checkpoint(&id, Stage::Execute, json!({"step": 2}))
            .unwrap();
        let cp = s.get(&id).unwrap().latest_checkpoint().unwrap();
        assert_eq!(cp.stage, Stage::Execute);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn timeout_detect_pauses_stale_running() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-timeout-pause");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30); // interval=30s, timeout=90s
        let now = Utc::now().timestamp_millis();
        // 把最后心跳推到 200 秒前 → 超时
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms = now - 200_000;
        let paused = s.timeout_detect(now);
        assert_eq!(paused, vec![id.clone()]);
        assert_eq!(s.get(&id).unwrap().status, TaskStatus::Paused);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn timeout_detect_keeps_fresh_running() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-timeout-fresh");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        let now = Utc::now().timestamp_millis();
        // 心跳就在当前 → 不超时
        let paused = s.timeout_detect(now);
        assert!(paused.is_empty());
        assert_eq!(s.get(&id).unwrap().status, TaskStatus::Running);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resume_from_paused_with_checkpoint() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-resume-checkpoint");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        let now = Utc::now().timestamp_millis();
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms = now - 200_000;
        s.timeout_detect(now);
        s.save_checkpoint(&id, Stage::Execute, json!({"p": 1}))
            .unwrap();
        s.resume(&id).unwrap();
        let t = s.get(&id).unwrap();
        assert_eq!(t.status, TaskStatus::Resumed);
        assert_eq!(t.retry_count, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resume_rejects_no_checkpoint() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-resume-no-checkpoint");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        let now = Utc::now().timestamp_millis();
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms = now - 200_000;
        s.timeout_detect(now);
        // 无 checkpoint → 拒绝
        assert!(s.resume(&id).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resume_rejects_max_retries() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-resume-max-retries");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        let now = Utc::now().timestamp_millis();
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms = now - 200_000;
        s.timeout_detect(now);
        s.save_checkpoint(&id, Stage::Execute, json!({})).unwrap();
        let t = s.tasks.get_mut(&id).unwrap();
        t.retry_count = t.max_retries; // 已达上限
        assert!(s.resume(&id).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 审计 CTL-08：重启后 Running → Interrupted；带检查点的中断任务必须可续跑，
    /// 否则 `long_running.resume` 对这些任务永远报「非 paused」。
    #[test]
    fn resume_accepts_interrupted_task_with_checkpoint() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-resume-interrupted");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        s.save_checkpoint(&id, Stage::Execute, json!({"cursor": 3}))
            .unwrap();
        s.tasks.get_mut(&id).unwrap().status = TaskStatus::Interrupted;

        let checkpoint = s
            .resume_from_checkpoint(&id)
            .expect("中断且带检查点的任务必须可续跑");
        assert_eq!(checkpoint.stage, Stage::Execute);
        let t = s.get(&id).unwrap();
        assert_eq!(t.status, TaskStatus::Resumed);
        assert_eq!(t.retry_count, 1, "续跑必须计入一次重试");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn recover_stuck_pokes_alive_and_pauses_dead() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-recover-stuck");
        let mut s = LongRunningScheduler::new();
        let alive = s.register("活着但没输出", 30);
        let dead = s.register("进程已死", 30);
        let now = Utc::now().timestamp_millis();
        for id in [alive.as_str(), dead.as_str()] {
            let t = s.tasks.get_mut(id).unwrap();
            t.last_output_ms = now - (QUIET_STUCK_SECS + 10) * 1000;
        }
        // 活着：心跳新鲜；已死：心跳同时陈旧（双信号必须分开判）。
        s.tasks.get_mut(&dead).unwrap().last_heartbeat_ms = now - 200_000;

        let recovered = s.recover_stuck(now);
        assert_eq!(recovered.len(), 2);

        let alive_rec = recovered.iter().find(|r| r.task_id == alive).unwrap();
        assert_eq!(alive_rec.action, StuckAction::Poke);
        assert!(alive_rec.process_alive);
        assert_eq!(s.get(&alive).unwrap().status, TaskStatus::Running);

        let dead_rec = recovered.iter().find(|r| r.task_id == dead).unwrap();
        assert_eq!(dead_rec.action, StuckAction::PauseForResume);
        assert!(!dead_rec.process_alive);
        assert_eq!(s.get(&dead).unwrap().status, TaskStatus::Paused);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn recover_stuck_then_resume_from_last_checkpoint() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-recover-resume");
        let mut s = LongRunningScheduler::new();
        let id = s.register("死掉但有检查点", 30);
        s.save_checkpoint(&id, Stage::Execute, json!({ "step": 7 }))
            .unwrap();
        let now = Utc::now().timestamp_millis();
        {
            let t = s.tasks.get_mut(&id).unwrap();
            t.last_output_ms = now - (QUIET_STUCK_SECS + 5) * 1000;
            t.last_heartbeat_ms = now - 200_000;
        }

        let recovered = s.recover_stuck(now);
        assert_eq!(recovered[0].action, StuckAction::PauseForResume);
        assert_eq!(recovered[0].resume_stage, Stage::Execute);

        let checkpoint = s.resume_from_checkpoint(&id).unwrap();
        assert_eq!(checkpoint.stage, Stage::Execute);
        assert_eq!(checkpoint.state["step"], json!(7));
        let t = s.get(&id).unwrap();
        assert_eq!(t.status, TaskStatus::Resumed);
        assert_eq!(t.retry_count, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn recover_stuck_exhausts_retries_without_auto_resume() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-exhausted");
        let mut s = LongRunningScheduler::new();
        let id = s.register("重试耗尽", 30);
        s.save_checkpoint(&id, Stage::Refine, json!({})).unwrap();
        let now = Utc::now().timestamp_millis();
        {
            let t = s.tasks.get_mut(&id).unwrap();
            t.last_output_ms = now - (QUIET_STUCK_SECS + 5) * 1000;
            t.last_heartbeat_ms = now - 200_000;
            t.retry_count = t.max_retries;
        }

        let recovered = s.recover_stuck(now);
        assert_eq!(recovered[0].action, StuckAction::Exhausted);
        assert_eq!(s.get(&id).unwrap().status, TaskStatus::Paused);
        assert!(
            s.resume_from_checkpoint(&id).is_err(),
            "重试耗尽不得再自动续跑"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn complete_and_fail_transitions() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-terminal");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        s.complete(&id).unwrap();
        assert_eq!(s.get(&id).unwrap().status, TaskStatus::Completed);
        s.fail(&id).unwrap();
        assert_eq!(s.get(&id).unwrap().status, TaskStatus::Failed);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn restore_on_startup_pauses_stale() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-restore-on-startup");
        let mut s = LongRunningScheduler::new();
        let id = s.register("x", 30);
        let now = Utc::now().timestamp_millis();
        s.tasks.get_mut(&id).unwrap().last_heartbeat_ms = now - 200_000;
        let restored = s.restore_on_startup(now);
        assert_eq!(restored, vec![id]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 批量持久化回归：台账库必须是 WAL + synchronous=NORMAL。
    ///
    /// 事故背景（2026-10-23 真机）：表里累计 8279 条后，`persist()` 在
    /// DELETE 日志 + FULL 同步下逐行 autocommit，一次全量重写耗时 **49.5s**
    ///（同数据 WAL/NORMAL 仅 0.22s）。该重写发生在 `orchestrate.run` 的请求路径上，
    /// 于是「确认发送」后前端数十秒到数分钟收不到任何响应，slow-dispatch 的两个
    /// worker 也被占满。这里锁死日志模式，避免以后为了「省事」把 PRAGMA 删掉又把
    /// 延迟带回来。
    #[test]
    fn sqlite_uses_wal_and_writes_all_tasks() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-wal");

        {
            let mut s = LongRunningScheduler::new();
            for i in 0..120 {
                s.register(&format!("批量任务 {i}"), 30);
            }
        }

        let db = open_db().unwrap();
        let mode: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            mode.to_lowercase(),
            "wal",
            "长任务台账必须用 WAL；DELETE+FULL 的逐行 autocommit 会随行数退化到分钟级"
        );
        let rows: i64 = db
            .query_row("SELECT COUNT(*) FROM long_running_tasks", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 120, "单事务批量 upsert 必须写全全部任务");
        drop(db);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sqlite_persist_and_restore_roundtrip() {
        let _g = lock_tests();
        // 临时目录 + 环境变量隔离（sqlite_path 支持 MARGUERITE_LONG_RUNNING_DB 覆盖），
        // 验证「注册→持久化→新调度器恢复」跨会话语义。
        let (tmp, db_path, _db_env) = with_temp_db("long-running-roundtrip");

        // 第一代调度器：注册 + 检查点 + 持久化
        {
            let mut s = LongRunningScheduler::new();
            let id = s.register("全量迁移", 30);
            s.save_checkpoint(&id, Stage::Plan, serde_json::json!({"step": 1}))
                .unwrap();
            s.persist().unwrap();
            assert!(db_path.exists(), "持久化后 db 应存在");
        }

        // 第二代调度器：恢复应看到同一任务与检查点（跨会话）
        {
            let mut s2 = LongRunningScheduler::new();
            s2.restore_from_sqlite().unwrap();
            assert_eq!(s2.tasks.len(), 1, "恢复后应有 1 个任务");
            let t = s2.tasks.values().next().unwrap();
            assert_eq!(t.goal, "全量迁移");
            assert_eq!(t.latest_checkpoint().map(|c| c.stage), Some(Stage::Plan));
            assert_eq!(t.checkpoints.len(), 1);
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sqlite_restore_rejects_unknown_status_and_does_not_skip_it() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-unknown-status");
        {
            let mut s = LongRunningScheduler::new();
            s.register("不能变成 pending", 30);
        }
        let db = open_db().unwrap();
        db.execute("UPDATE long_running_tasks SET status = 'mystery'", [])
            .unwrap();
        drop(db);

        let mut restored = LongRunningScheduler::new();
        let err = restored
            .restore_from_sqlite()
            .expect_err("未知状态不得被 flatten 跳过或改成 pending");
        assert!(err.to_string().contains("未知长时任务状态"), "{err}");
        assert!(restored.tasks.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sqlite_restart_recovers_running_to_interrupted() {
        let _g = lock_tests();
        // 写入一个 running 任务 → 模拟重启（重新打开 DB）→ 恢复到 interrupted。
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-recover");

        let running_id;
        {
            let mut s = LongRunningScheduler::new();
            running_id = s.register("全量迁移", 30); // status = Running，register 内部已持久化
            s.persist().unwrap();
            assert_eq!(s.get(&running_id).unwrap().status, TaskStatus::Running);
        }

        // 第二代（模拟应用重启）：重新打开 DB 并恢复
        {
            let mut s2 = LongRunningScheduler::new();
            s2.restore_from_sqlite().unwrap();
            let t = s2.get(&running_id).unwrap();
            assert_eq!(
                t.status,
                TaskStatus::Interrupted,
                "重启后上次未完成的 running 任务应标记为 interrupted"
            );
            // 查询接口：interrupted 任务不应出现在未完成列表
            assert!(
                !s2.unfinished().iter().any(|x| x.task_id == running_id),
                "中断任务不应算作未完成"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 三档边界：600 quiet / 900 poke / 1800 stuck（边界含等于）。
    /// 用时间戳位移造静默，不 sleep、不改阈值——三档是给人排查用的，不是演示用的。
    #[test]
    fn silence_levels_follow_600_900_1800_boundaries() {
        let now = Utc::now().timestamp_millis();
        let cases = [
            (0, SilenceLevel::Active),
            (599, SilenceLevel::Active),
            (600, SilenceLevel::Quiet),
            (899, SilenceLevel::Quiet),
            (900, SilenceLevel::Poke),
            (1799, SilenceLevel::Poke),
            (1800, SilenceLevel::Stuck),
            (7200, SilenceLevel::Stuck),
        ];
        for (secs, expected) in cases {
            let mut t = LongRunningTask::new("lrt-boundary", "x", 30);
            t.last_output_ms = now - secs * 1000;
            t.last_heartbeat_ms = now;
            let snapshot = t.silence_snapshot(now);
            assert_eq!(snapshot.level, expected, "{secs}s 应归档为 {expected:?}");
            // quiet 只记录；poke/stuck 必须落到 blockedOn。
            assert_eq!(
                snapshot.blocked_on().is_some(),
                expected.needs_attention(),
                "{secs}s 的 blockedOn 可见性不符合档位"
            );
        }
    }

    /// poke 必须真落地：不是日志，而是 `blockedOn` + `silent_seconds`。
    #[test]
    fn silence_poke_lands_on_blocked_on_with_silent_seconds() {
        let now = Utc::now().timestamp_millis();
        let mut t = LongRunningTask::new("lrt-poke", "x", 30);
        t.last_output_ms = now - 900_000;
        t.last_heartbeat_ms = now; // 进程活着

        let snapshot = t.silence_snapshot(now);
        assert_eq!(snapshot.level, SilenceLevel::Poke);
        let blocked = snapshot.blocked_on().expect("poke 必须落到 blockedOn");
        assert_eq!(blocked.code, BlockedCode::ToolRetry);
        assert_eq!(
            blocked.params.get("silent_seconds").map(String::as_str),
            Some("900")
        );
        // 形状对齐：参数键必须已在码表里声明，不新造。
        for key in blocked.params.keys() {
            assert!(
                BlockedCode::ToolRetry.param_keys().contains(&key.as_str()),
                "未声明的参数键: {key}"
            );
        }

        // 事件可见：档位 / 秒数 / 阈值 / blockedOn 全在 payload 里。
        let view = task_view_at(&t, now);
        assert_eq!(view["silenceLevel"], "poke");
        assert_eq!(view["silentSeconds"], 900);
        assert_eq!(view["processAlive"], true);
        assert_eq!(view["blockedOn"]["code"], "tool_retry");
        assert_eq!(view["blockedOn"]["params"]["silent_seconds"], "900");
        assert_eq!(view["silenceThresholdsS"]["quiet"], QUIET_LOG_SECS);
        assert_eq!(view["silenceThresholdsS"]["poke"], QUIET_POKE_SECS);
        assert_eq!(view["silenceThresholdsS"]["stuck"], QUIET_STUCK_SECS);
    }

    /// 反向用例①：进程已死与「活着但没输出」必须走不同分支，不得合并成「超时」。
    #[test]
    fn silence_distinguishes_alive_but_quiet_from_dead_process() {
        let now = Utc::now().timestamp_millis();

        let mut alive = LongRunningTask::new("lrt-alive", "x", 30);
        alive.last_output_ms = now - 1_000_000; // 静默 1000s → poke
        alive.last_heartbeat_ms = now; // 心跳新鲜 = 活着
        let alive_snap = alive.silence_snapshot(now);
        assert!(alive_snap.process_alive);
        assert_eq!(alive_snap.level, SilenceLevel::Poke);
        assert_eq!(
            alive_snap.blocked_on().expect("poke 要可见").code,
            BlockedCode::ToolRetry
        );

        let mut dead = LongRunningTask::new("lrt-dead", "x", 30);
        dead.last_output_ms = now - 1_000_000;
        // 心跳 300s 前，超过 30s*3 → 进程已死
        dead.last_heartbeat_ms = now - 300_000;
        let dead_snap = dead.silence_snapshot(now);
        assert!(!dead_snap.process_alive);
        let blocked = dead_snap.blocked_on().expect("stuck/poke 要可见");
        assert_eq!(blocked.code, BlockedCode::Resource);
        assert_eq!(
            blocked.params.get("reason").map(String::as_str),
            Some("process_gone")
        );
        assert!(
            blocked
                .params
                .keys()
                .all(|k| BlockedCode::Resource.param_keys().contains(&k.as_str())),
            "resource 参数键必须已在码表里声明"
        );

        // 同样静默 1000s，两个分支的码不同。
        assert_ne!(
            alive_snap.blocked_on().map(|b| b.code),
            dead_snap.blocked_on().map(|b| b.code)
        );
    }

    /// 终态任务不再判静默（已完成/失败/中断不该被标成 stuck）。
    #[test]
    fn silence_terminal_task_stays_active() {
        let now = Utc::now().timestamp_millis();
        let mut t = LongRunningTask::new("lrt-done", "x", 30);
        t.last_output_ms = now - 5_000_000;
        t.last_heartbeat_ms = now - 5_000_000;
        t.status = TaskStatus::Completed;
        let snapshot = t.silence_snapshot(now);
        assert_eq!(snapshot.level, SilenceLevel::Active);
        assert!(snapshot.blocked_on().is_none());
    }

    fn seed_task(scheduler: &mut LongRunningScheduler, id: &str, status: TaskStatus, at_ms: i64) {
        let mut task = LongRunningTask::new(id, id, 30);
        task.started_at_ms = at_ms;
        task.last_heartbeat_ms = at_ms;
        task.status = status;
        scheduler.tasks.insert(id.to_string(), task);
    }

    fn sqlite_task_ids() -> std::collections::HashSet<String> {
        let db = open_db().unwrap();
        let mut stmt = db
            .prepare("SELECT task_id FROM long_running_tasks")
            .unwrap();
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|row| row.unwrap())
            .collect();
        ids
    }

    fn sqlite_checkpoint_states(task_id: &str) -> Vec<serde_json::Value> {
        let db = open_db().unwrap();
        let raw: String = db
            .query_row(
                "SELECT checkpoints_json FROM long_running_tasks WHERE task_id = ?1",
                [task_id],
                |row| row.get(0),
            )
            .unwrap();
        let checkpoints = checkpoint_from_json(&raw);
        checkpoints
            .into_iter()
            .map(|checkpoint| checkpoint.state)
            .collect()
    }

    #[test]
    fn terminal_retention_prunes_only_completed_and_failed_and_deletes_sqlite_rows() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-terminal-retention");
        let mut s = LongRunningScheduler::new();
        s.terminal_task_retention = 2;

        for i in 0..4 {
            let status = if i % 2 == 0 {
                TaskStatus::Completed
            } else {
                TaskStatus::Failed
            };
            seed_task(&mut s, &format!("terminal-{i}"), status, 1_000 + i);
        }
        let protected = [
            ("pending", TaskStatus::Pending),
            ("running", TaskStatus::Running),
            ("paused", TaskStatus::Paused),
            ("resumed", TaskStatus::Resumed),
            ("interrupted", TaskStatus::Interrupted),
        ];
        for (id, status) in protected {
            seed_task(&mut s, id, status, 500);
        }

        s.persist().unwrap();
        let db_after_direct_persist = sqlite_task_ids();
        assert!(!db_after_direct_persist.contains("terminal-0"));
        assert!(!db_after_direct_persist.contains("terminal-1"));
        assert_eq!(
            s.tasks.len(),
            9,
            "直接 persist(&self) 不改内存，但必须删除超额 SQLite 行"
        );

        s.persist_quiet();

        assert_eq!(
            s.tasks
                .values()
                .filter(|task| matches!(task.status, TaskStatus::Completed | TaskStatus::Failed))
                .count(),
            2,
            "终态任务只保留最新 2 条"
        );
        for (id, _) in protected {
            assert!(s.tasks.contains_key(id), "活跃/中断任务不得被清理: {id}");
        }
        assert!(!s.tasks.contains_key("terminal-0"));
        assert!(!s.tasks.contains_key("terminal-1"));
        assert!(s.tasks.contains_key("terminal-2"));
        assert!(s.tasks.contains_key("terminal-3"));

        let db_ids = sqlite_task_ids();
        assert!(!db_ids.contains("terminal-0"));
        assert!(!db_ids.contains("terminal-1"));
        assert!(db_ids.contains("terminal-2"));
        assert!(db_ids.contains("terminal-3"));
        for (id, _) in protected {
            assert!(
                db_ids.contains(id),
                "SQLite 中的活跃/中断任务不得被删除: {id}"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn startup_retention_deletes_old_rows_and_pruned_tasks_do_not_revive() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-retention-restart");

        {
            let mut source = LongRunningScheduler::new();
            for i in 0..4 {
                seed_task(
                    &mut source,
                    &format!("old-terminal-{i}"),
                    TaskStatus::Completed,
                    10_000 + i,
                );
            }
            seed_task(&mut source, "still-running", TaskStatus::Running, 20_000);
            source.persist().unwrap();
        }

        {
            let mut restarted = LongRunningScheduler::new();
            restarted.terminal_task_retention = 2;
            restarted.restore_from_sqlite().unwrap();
            assert!(!restarted.tasks.contains_key("old-terminal-0"));
            assert!(!restarted.tasks.contains_key("old-terminal-1"));
            assert!(restarted.tasks.contains_key("old-terminal-2"));
            assert!(restarted.tasks.contains_key("old-terminal-3"));
            assert_eq!(
                restarted.get("still-running").unwrap().status,
                TaskStatus::Interrupted,
                "既有重启恢复语义不能被保留策略改变"
            );
        }

        // 第二次独立恢复模拟再次重启：已删除的 SQLite 行不得被全量 upsert 复活。
        let mut again = LongRunningScheduler::new();
        again.terminal_task_retention = 2;
        again.restore_from_sqlite().unwrap();
        assert_eq!(again.tasks.len(), 3, "2 个较新终态 + 1 个 interrupted");
        assert!(!again.tasks.contains_key("old-terminal-0"));
        assert!(!again.tasks.contains_key("old-terminal-1"));
        assert_eq!(sqlite_task_ids().len(), 3);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn startup_prunes_large_terminal_backlog_in_batches() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-retention-batches");
        let total = 1_005usize;

        {
            let mut source = LongRunningScheduler::new();
            source.terminal_task_retention = total;
            for i in 0..total {
                seed_task(
                    &mut source,
                    &format!("backlog-{i:04}"),
                    TaskStatus::Failed,
                    1_000 + i as i64,
                );
            }
            source.persist().unwrap();
            assert_eq!(sqlite_task_ids().len(), total);
        }

        {
            let mut restarted = LongRunningScheduler::new();
            restarted.terminal_task_retention = 100;
            restarted.restore_from_sqlite().unwrap();
            assert_eq!(restarted.tasks.len(), 100);
            assert!(restarted.tasks.contains_key("backlog-0905"));
            assert!(restarted.tasks.contains_key("backlog-1004"));
            assert!(!restarted.tasks.contains_key("backlog-0904"));
        }
        assert_eq!(sqlite_task_ids().len(), 100);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn startup_checkpoint_prune_does_not_overwrite_corrupt_raw_payload() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-corrupt-checkpoint-prune");
        let trimmed_id = "trimmed-checkpoints";
        let corrupt_id = "corrupt-checkpoints";

        {
            let mut source = LongRunningScheduler::new();
            seed_task(&mut source, trimmed_id, TaskStatus::Paused, 1_000);
            for seq in 0..20 {
                source
                    .tasks
                    .get_mut(trimmed_id)
                    .unwrap()
                    .save_checkpoint(Stage::Execute, json!({"seq": seq}));
            }
            seed_task(&mut source, corrupt_id, TaskStatus::Paused, 2_000);
            source.persist().unwrap();
        }
        let corrupt_raw = "{this-is-not-valid-json";
        {
            let db = open_db().unwrap();
            db.execute(
                "UPDATE long_running_tasks SET checkpoints_json = ?1 WHERE task_id = ?2",
                rusqlite::params![corrupt_raw, corrupt_id],
            )
            .unwrap();
        }

        let mut restarted = LongRunningScheduler::new();
        restarted.checkpoint_retention = 5;
        restarted.restore_from_sqlite().unwrap();
        assert_eq!(restarted.get(trimmed_id).unwrap().checkpoints.len(), 5);
        assert!(restarted.get(corrupt_id).unwrap().checkpoints.is_empty());

        let db = open_db().unwrap();
        let raw_after: String = db
            .query_row(
                "SELECT checkpoints_json FROM long_running_tasks WHERE task_id = ?1",
                [corrupt_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            raw_after, corrupt_raw,
            "未成功解析的原始断点不得被清理逻辑覆盖"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 时间窗：超过保留天数的终态行必须从内存与 SQLite 一起清理，未超期的必须留下。
    ///
    /// 时钟是**注入**的固定值（不用墙钟做判据）；条数上限放到最大，让时间窗单独说话。
    #[test]
    fn expired_terminal_rows_are_purged_and_fresh_rows_survive() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-retention-window");
        let now = 1_800_000_000_000i64;
        let mut s = LongRunningScheduler::new();
        s.terminal_retention_days = Some(DEFAULT_TERMINAL_RETENTION_DAYS);
        s.terminal_task_retention = DEFAULT_TERMINAL_TASK_RETENTION;

        seed_task(
            &mut s,
            "expired-completed",
            TaskStatus::Completed,
            now - 31 * MS_PER_DAY,
        );
        seed_task(
            &mut s,
            "expired-failed",
            TaskStatus::Failed,
            now - 400 * MS_PER_DAY,
        );
        seed_task(
            &mut s,
            "fresh-completed",
            TaskStatus::Completed,
            now - 29 * MS_PER_DAY,
        );
        seed_task(&mut s, "fresh-failed", TaskStatus::Failed, now - MS_PER_DAY);
        // 非终态再老也不参与淘汰（interrupted/paused 同理）。
        seed_task(
            &mut s,
            "old-but-running",
            TaskStatus::Running,
            now - 400 * MS_PER_DAY,
        );

        s.persist_quiet_at(now);

        for id in ["expired-completed", "expired-failed"] {
            assert!(
                !s.tasks.contains_key(id),
                "超过保留天数的终态行必须被清理: {id}"
            );
        }
        for id in ["fresh-completed", "fresh-failed", "old-but-running"] {
            assert!(
                s.tasks.contains_key(id),
                "未超期或非终态的行不得被清理: {id}"
            );
        }

        let db_ids = sqlite_task_ids();
        assert!(
            !db_ids.contains("expired-completed"),
            "清理必须落库：超期终态行要从 SQLite 删除"
        );
        assert!(
            !db_ids.contains("expired-failed"),
            "清理必须落库：超期终态行要从 SQLite 删除"
        );
        assert!(db_ids.contains("fresh-completed"));
        assert!(db_ids.contains("fresh-failed"));
        assert!(db_ids.contains("old-but-running"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 时间窗与条数上限并存：时间窗只清超期行，条数上限仍对未超期行生效。
    ///
    /// 第一段证明「超期行被清、未超期行一条不少」（条数上限放到最大，只让时间窗说话）；
    /// 第二段证明时间窗跑完之后条数上限照旧收敛未超期行（两者互不替代）。
    #[test]
    fn time_window_and_count_cap_coexist_without_over_pruning() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-retention-window-cap");
        let now = 1_800_000_000_000i64;
        let mut s = LongRunningScheduler::new();
        s.terminal_retention_days = Some(DEFAULT_TERMINAL_RETENTION_DAYS);
        s.terminal_task_retention = DEFAULT_TERMINAL_TASK_RETENTION;

        seed_task(
            &mut s,
            "expired",
            TaskStatus::Completed,
            now - 400 * MS_PER_DAY,
        );
        for i in 0..4 {
            seed_task(
                &mut s,
                &format!("fresh-{i}"),
                TaskStatus::Completed,
                now - (5 - i) * MS_PER_DAY,
            );
        }

        s.persist_quiet_at(now);

        assert!(!s.tasks.contains_key("expired"), "超期行必须被时间窗清掉");
        for i in 0..4 {
            assert!(
                s.tasks.contains_key(&format!("fresh-{i}")),
                "未超期且在保留条数内的行不得被时间窗裁掉: fresh-{i}"
            );
        }
        let db_ids = sqlite_task_ids();
        assert_eq!(db_ids.len(), 4, "超期行必须落库删除，其余 4 行必须留下");
        assert!(!db_ids.contains("expired"));

        // 条数上限仍然生效：把上限收紧到 2，最旧的未超期行必须被裁掉。
        s.terminal_task_retention = 2;
        s.persist_quiet_at(now);
        assert_eq!(s.tasks.len(), 2, "条数上限必须继续约束未超期行");
        assert!(s.tasks.contains_key("fresh-2"));
        assert!(s.tasks.contains_key("fresh-3"));
        assert!(!s.tasks.contains_key("fresh-0"));
        assert!(!s.tasks.contains_key("fresh-1"));
        assert_eq!(sqlite_task_ids().len(), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 启动恢复：历史库里超期的终态行必须被时间窗收敛并落库删除。
    #[test]
    fn startup_restore_purges_expired_terminal_rows_with_injected_clock() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-retention-window-startup");
        let now = 1_800_000_000_000i64;

        {
            // 源调度器关闭时间窗：模拟旧版本写下的历史行（它们从未被时间窗看过）。
            let mut source = LongRunningScheduler::new();
            seed_task(
                &mut source,
                "expired-completed",
                TaskStatus::Completed,
                now - 31 * MS_PER_DAY,
            );
            seed_task(
                &mut source,
                "fresh-completed",
                TaskStatus::Completed,
                now - 29 * MS_PER_DAY,
            );
            seed_task(
                &mut source,
                "still-running",
                TaskStatus::Running,
                now - 400 * MS_PER_DAY,
            );
            source.persist_quiet_at(now);
            assert_eq!(sqlite_task_ids().len(), 3, "源库必须写下 3 行");
        }

        let mut restarted = LongRunningScheduler::new();
        restarted.terminal_retention_days = Some(DEFAULT_TERMINAL_RETENTION_DAYS);
        restarted.restore_from_sqlite_at(now).unwrap();

        assert!(!restarted.tasks.contains_key("expired-completed"));
        assert!(restarted.tasks.contains_key("fresh-completed"));
        assert!(restarted.tasks.contains_key("still-running"));

        let db_ids = sqlite_task_ids();
        assert!(!db_ids.contains("expired-completed"), "启动清理必须落库");
        assert!(db_ids.contains("fresh-completed"));
        assert!(db_ids.contains("still-running"));
        assert_eq!(db_ids.len(), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn checkpoint_retention_is_bounded_and_always_keeps_latest_recovery_point() {
        let _g = lock_tests();
        let (tmp, _db_path, _db_env) = with_temp_db("long-running-checkpoint-retention");
        let task_id = "checkpoint-heavy";

        let mut s = LongRunningScheduler::new();
        seed_task(&mut s, task_id, TaskStatus::Paused, 1_000);
        for seq in 0..(DEFAULT_CHECKPOINT_RETENTION + 25) {
            s.tasks
                .get_mut(task_id)
                .unwrap()
                .save_checkpoint(Stage::Execute, json!({"seq": seq}));
        }
        {
            let task = s.get(task_id).unwrap();
            assert_eq!(task.checkpoints.len(), DEFAULT_CHECKPOINT_RETENTION);
            assert_eq!(
                task.latest_checkpoint().unwrap().state["seq"],
                (DEFAULT_CHECKPOINT_RETENTION + 24) as i64
            );
            assert_eq!(task.checkpoints.first().unwrap().state["seq"], 25);
        }
        s.persist().unwrap();
        assert_eq!(sqlite_checkpoint_states(task_id).len(), 50);

        // 模拟旧库/更小保留配置：启动恢复时裁剪到 10 条，并把裁剪后的 JSON 写回。
        let mut restarted = LongRunningScheduler::new();
        restarted.checkpoint_retention = 10;
        restarted.restore_from_sqlite().unwrap();
        let task = restarted.get(task_id).unwrap();
        assert_eq!(task.checkpoints.len(), 10);
        assert_eq!(
            task.latest_checkpoint().unwrap().state["seq"],
            74,
            "最新恢复点绝不能丢"
        );
        assert_eq!(task.checkpoints.first().unwrap().state["seq"], 65);
        let stored = sqlite_checkpoint_states(task_id);
        assert_eq!(
            stored.len(),
            10,
            "恢复时的裁剪必须删除 SQLite 中的旧 checkpoint"
        );
        assert_eq!(stored.last().unwrap()["seq"], 74);

        // 保留上限配置为 0 也不能把唯一恢复点清空。
        let mut zero_limit = LongRunningScheduler::new();
        zero_limit.checkpoint_retention = 0;
        zero_limit.restore_from_sqlite().unwrap();
        zero_limit.enforce_retention();
        assert_eq!(zero_limit.get(task_id).unwrap().checkpoints.len(), 1);
        assert_eq!(
            zero_limit
                .get(task_id)
                .unwrap()
                .latest_checkpoint()
                .unwrap()
                .state["seq"],
            74
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
