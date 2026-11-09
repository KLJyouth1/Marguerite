//! 目标循环（Goal Round Driver）—— 上游 harness 二开落地（Track 1）。
//!
//! 对齐 DeepSeek Harness 的 goal 子系统：单一持久化「完成目标」，
//! 支持自治续轮（armed/disarmed）、resume/pause/complete/blocked 状态机，
//! blocked 需目标先经过 MIN_BLOCKED_ROUNDS 轮续轮（rounds_started 达标）方可置为 blocked，
//! 阻止过早「放弃」；阻塞原因由调用方（Agent/驱动）在 blocked_reason 中说明。
//!
//! 语义（与 DSH 对齐）：
//! - create：登记唯一进行中的完成目标（active/armed）；已有 active/paused 目标时报冲突。
//! - get / activation：读取目标与其 armed/disarmed 激活态。
//! - update（edit/pause/resume/complete/blocked）：状态机迁移，每次 revision+1。
//! - 会话恢复/fork 后目标自动 disarmed（armed 为会话级、不落库），
//!   需人工 resume 重新 armed 后才继续自治续轮。
//! - begin_round：续轮驱动——仅在 armed 且 active 且未达 max_goal_rounds 时放行一轮；
//!   race-fenced 预留（`begin_round_at`）：持有修订号与当前一致才耗轮，预留成功
//!   rounds_started+1 且 revision+1，stale 修订号不耗轮（对齐上游 goal-round-driver）。
//!
//! 持久化采用 SQLite（rusqlite bundled），路径默认 ~/.marguerite/goal.db，
//! 测试可用 MARGUERITE_GOAL_DB 环境变量覆盖；单测另须走 `Config::set_config_dir_override`
//! （线程局部），夹具绝不写进真实用户库。

use std::sync::OnceLock;

pub mod runner_guard;

use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

pub const MIN_BLOCKED_ROUNDS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalPhase {
    Active,
    Paused,
    Blocked,
    Complete,
}

impl GoalPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            GoalPhase::Active => "active",
            GoalPhase::Paused => "paused",
            GoalPhase::Blocked => "blocked",
            GoalPhase::Complete => "complete",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "active" => Some(GoalPhase::Active),
            "paused" => Some(GoalPhase::Paused),
            "blocked" => Some(GoalPhase::Blocked),
            "complete" => Some(GoalPhase::Complete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    Armed,
    Disarmed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub revision: u64,
    pub objective: String,
    pub phase: GoalPhase,
    pub rounds_started: u32,
    pub max_goal_rounds: Option<u32>,
    pub blocked_reason: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug)]
pub struct GoalRegistry {
    goal: Option<Goal>,
    armed: bool,
}

impl Default for GoalRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl GoalRegistry {
    pub fn new() -> Self {
        Self {
            goal: None,
            armed: false,
        }
    }

    pub fn get(&self) -> Option<&Goal> {
        self.goal.as_ref()
    }

    pub fn activation(&self) -> Activation {
        if self.armed {
            Activation::Armed
        } else {
            Activation::Disarmed
        }
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }

    fn require_goal(&self) -> Result<&Goal> {
        self.goal
            .as_ref()
            .ok_or_else(|| anyhow!("尚无目标，请先 goal create"))
    }

    /// 状态迁移与 SQLite 写入同成败；失败时恢复内存与 armed，不假报提交成功。
    fn commit(&mut self, goal: Goal, armed: bool) -> Result<Goal> {
        let previous_goal = self.goal.clone();
        let previous_armed = self.armed;
        self.goal = Some(goal.clone());
        self.armed = armed;
        if let Err(error) = self.persist() {
            self.goal = previous_goal;
            self.armed = previous_armed;
            return Err(error);
        }
        Ok(goal)
    }

    pub fn create(&mut self, objective: &str, max_goal_rounds: Option<u32>) -> Result<Goal> {
        if let Some(g) = &self.goal {
            if matches!(g.phase, GoalPhase::Active | GoalPhase::Paused) {
                return Err(anyhow!(
                    "已有进行中的目标（{}），请先 complete/pause 后再创建",
                    g.id
                ));
            }
        }
        let trimmed = objective.trim();
        if trimmed.is_empty() {
            return Err(anyhow!("目标不可为空"));
        }
        let now = Utc::now().timestamp_millis();
        let goal = Goal {
            id: format!("goal-{now}-{}", uuid::Uuid::new_v4()),
            revision: 1,
            objective: trimmed.to_string(),
            phase: GoalPhase::Active,
            rounds_started: 0,
            max_goal_rounds,
            blocked_reason: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.commit(goal, true)
    }

    pub fn edit(&mut self, objective: &str) -> Result<Goal> {
        let g = self.require_goal()?.clone();
        let trimmed = objective.trim();
        if trimmed.is_empty() {
            return Err(anyhow!("目标不可为空"));
        }
        let updated = Goal {
            objective: trimmed.to_string(),
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, self.armed)
    }

    pub fn pause(&mut self) -> Result<Goal> {
        let g = self.require_goal()?.clone();
        if g.phase != GoalPhase::Active {
            return Err(anyhow!("仅 active 目标可暂停，当前为 {}", g.phase.as_str()));
        }
        let updated = Goal {
            phase: GoalPhase::Paused,
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, false)
    }

    pub fn resume(&mut self) -> Result<Goal> {
        let g = self.require_goal()?.clone();
        let updated = Goal {
            phase: GoalPhase::Active,
            blocked_reason: None,
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, true)
    }

    pub fn complete(&mut self) -> Result<Goal> {
        let g = self.require_goal()?.clone();
        let updated = Goal {
            phase: GoalPhase::Complete,
            blocked_reason: None,
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, false)
    }

    pub fn block(&mut self, reason: &str) -> Result<Goal> {
        let trimmed = reason.trim();
        if trimmed.is_empty() {
            return Err(anyhow!("阻塞原因不可为空"));
        }
        let g = self.require_goal()?.clone();
        if g.rounds_started < MIN_BLOCKED_ROUNDS {
            return Err(anyhow!(
                "blocked 需至少经过 {MIN_BLOCKED_ROUNDS} 轮续轮（当前 roundsStarted={}），暂不置为 blocked",
                g.rounds_started
            ));
        }
        let updated = Goal {
            phase: GoalPhase::Blocked,
            blocked_reason: Some(trimmed.to_string()),
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, false)
    }

    pub fn can_continue(&self) -> bool {
        let Some(g) = &self.goal else {
            return false;
        };
        if !self.armed || g.phase != GoalPhase::Active {
            return false;
        }
        match g.max_goal_rounds {
            Some(cap) => g.rounds_started < cap,
            None => true,
        }
    }

    /// 预留一轮续轮（race-fenced，对齐上游 goal-round-driver）：
    ///
    /// 仅当持有修订号 `expected_revision` 与当前目标一致时才消耗轮次——
    /// 目标已被他人修改（stale 修订号）时不耗轮、返回 false。预留成功
    /// 本身是一次状态变更：`rounds_started+1` 且 `revision+1`，因此两个
    /// 驱动以同一修订号并发预留时只有一个成功（不双耗）。
    pub fn begin_round_at(&mut self, expected_revision: u64) -> bool {
        let Some(g) = &self.goal else {
            return false;
        };
        if g.revision != expected_revision {
            return false; // stale：目标已被他人修改
        }
        if !self.can_continue() {
            return false;
        }
        let g = self.goal.clone().unwrap();
        let updated = Goal {
            rounds_started: g.rounds_started + 1,
            revision: g.revision + 1,
            updated_at_ms: Utc::now().timestamp_millis(),
            ..g
        };
        self.commit(updated, self.armed).is_ok()
    }

    /// 预留一轮续轮（以当前修订号；单驱动兼容入口）。
    pub fn begin_round(&mut self) -> bool {
        let Some(rev) = self.revision() else {
            return false;
        };
        self.begin_round_at(rev)
    }

    /// 当前修订号（无目标返回 None）。
    pub fn revision(&self) -> Option<u64> {
        self.goal.as_ref().map(|g| g.revision)
    }

    /// 持有修订号是否已过期（目标被他人修改）。无目标时任何持有号都视为过期。
    pub fn is_stale(&self, revision: u64) -> bool {
        self.goal.as_ref().is_none_or(|g| g.revision != revision)
    }
}

pub fn sqlite_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MARGUERITE_GOAL_DB") {
        if !p.trim().is_empty() {
            return std::path::PathBuf::from(p);
        }
    }
    crate::persistence::config::Config::config_dir().join("goal.db")
}

fn open_db() -> Result<rusqlite::Connection> {
    let path = sqlite_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let db = rusqlite::Connection::open(&path)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS goals (
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            objective TEXT NOT NULL,
            phase TEXT NOT NULL,
            rounds_started INTEGER NOT NULL,
            max_goal_rounds INTEGER,
            blocked_reason TEXT,
            created_at_ms INTEGER NOT NULL,
            updated_at_ms INTEGER NOT NULL
        );",
    )?;
    Ok(db)
}

impl GoalRegistry {
    pub fn persist(&self) -> Result<()> {
        let Some(g) = &self.goal else {
            return Ok(());
        };
        let db = open_db()?;
        db.execute(
            "INSERT INTO goals
                (id, revision, objective, phase, rounds_started, max_goal_rounds,
                 blocked_reason, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                revision=excluded.revision, objective=excluded.objective,
                phase=excluded.phase, rounds_started=excluded.rounds_started,
                max_goal_rounds=excluded.max_goal_rounds, blocked_reason=excluded.blocked_reason,
                created_at_ms=excluded.created_at_ms, updated_at_ms=excluded.updated_at_ms",
            rusqlite::params![
                g.id,
                g.revision,
                g.objective,
                g.phase.as_str(),
                g.rounds_started,
                g.max_goal_rounds,
                g.blocked_reason,
                g.created_at_ms,
                g.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn restore_from_sqlite(&mut self) -> Result<()> {
        let db = open_db()?;
        let mut stmt = db.prepare(
            "SELECT id, revision, objective, phase, rounds_started, max_goal_rounds,
                    blocked_reason, created_at_ms, updated_at_ms
             FROM goals ORDER BY updated_at_ms DESC LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let phase_name = row.get::<_, String>(3)?;
            let phase = GoalPhase::from_name(&phase_name)
                .ok_or_else(|| anyhow!("目标数据库包含未知阶段：{phase_name}"))?;
            self.goal = Some(Goal {
                id: row.get(0)?,
                revision: row.get(1)?,
                objective: row.get(2)?,
                phase,
                rounds_started: row.get(4)?,
                max_goal_rounds: row.get(5)?,
                blocked_reason: row.get(6)?,
                created_at_ms: row.get(7)?,
                updated_at_ms: row.get(8)?,
            });
        }
        self.armed = false;
        Ok(())
    }

}

pub fn global() -> &'static std::sync::Mutex<GoalRegistry> {
    static S: OnceLock<std::sync::Mutex<GoalRegistry>> = OnceLock::new();
    S.get_or_init(|| {
        let mut r = GoalRegistry::new();
        if let Err(e) = r.restore_from_sqlite() {
            tracing::warn!(err = %e, "目标 SQLite 恢复失败（继续内存态运行）");
        }
        std::sync::Mutex::new(r)
    })
}

pub fn goal_view(g: &Goal, armed: bool) -> serde_json::Value {
    serde_json::json!({
        "id": g.id,
        "revision": g.revision,
        "objective": g.objective,
        "phase": g.phase.as_str(),
        "roundsStarted": g.rounds_started,
        "maxGoalRounds": g.max_goal_rounds,
        "blockedReason": g.blocked_reason,
        "activation": if armed { "armed" } else { "disarmed" },
        "createdAtMs": g.created_at_ms,
        "updatedAtMs": g.updated_at_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    fn lock_tests() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK
            .get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// 隔离夹具：注入**线程局部**配置目录覆盖后，注册表读写只落临时目录。
    ///
    /// 此前这里用进程级环境变量 MARGUERITE_GOAL_DB 隔离，并行测试与未加锁的
    /// 用例（如 `runner_guard` 的测试）会漏写真实用户库——真实 goal.db 因此
    /// 积累了 978 行夹具目标，进程重启后 `restore_from_sqlite` 把最新一行
    /// 夹具当成当前目标，导致每次交互式请求都以 `not_armed` 终止。
    fn isolated_db(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_goal_test_{}_{}_{}",
            tag,
            std::process::id(),
            Utc::now().timestamp_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        dir.join("goal.db")
    }

    #[test]
    fn create_sets_active_armed() {
        let _g = lock_tests();
        isolated_db("create");
        let mut r = GoalRegistry::new();
        let g = r.create("重构部署流水线", None).unwrap();
        assert_eq!(g.phase, GoalPhase::Active);
        assert_eq!(g.revision, 1);
        assert!(r.is_armed());
    }

    #[test]
    fn create_rejects_empty_objective() {
        let _g = lock_tests();
        isolated_db("empty");
        let mut r = GoalRegistry::new();
        assert!(r.create("   ", None).is_err());
    }

    #[test]
    fn create_conflicts_with_active_goal() {
        let _g = lock_tests();
        isolated_db("conflict");
        let mut r = GoalRegistry::new();
        r.create("A", None).unwrap();
        assert!(r.create("B", None).is_err());
    }

    #[test]
    fn create_allowed_after_complete() {
        let _g = lock_tests();
        isolated_db("recreate");
        let mut r = GoalRegistry::new();
        r.create("A", None).unwrap();
        r.complete().unwrap();
        assert!(r.create("B", None).is_ok());
    }

    #[test]
    fn edit_bumps_revision_and_keeps_id() {
        let _g = lock_tests();
        isolated_db("edit");
        let mut r = GoalRegistry::new();
        let g = r.create("旧目标", None).unwrap();
        let e = r.edit("新目标").unwrap();
        assert_eq!(e.id, g.id);
        assert_eq!(e.revision, 2);
        assert_eq!(e.objective, "新目标");
    }

    #[test]
    fn pause_resume_complete_transitions() {
        let _g = lock_tests();
        isolated_db("transitions");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        assert_eq!(r.pause().unwrap().phase, GoalPhase::Paused);
        assert!(!r.is_armed());
        assert_eq!(r.resume().unwrap().phase, GoalPhase::Active);
        assert!(r.is_armed());
        assert_eq!(r.complete().unwrap().phase, GoalPhase::Complete);
        assert!(!r.is_armed());
    }

    #[test]
    fn pause_only_from_active() {
        let _g = lock_tests();
        isolated_db("pause_guard");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        r.pause().unwrap();
        assert!(r.pause().is_err());
    }

    #[test]
    fn block_requires_min_rounds() {
        let _g = lock_tests();
        isolated_db("block");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        for _ in 0..MIN_BLOCKED_ROUNDS {
            let err = r.block("网络不通").unwrap_err();
            assert!(err.to_string().contains("暂不置为 blocked"));
            assert!(r.begin_round(), "每轮都应可续轮");
        }
        let g = r.block("网络不通").unwrap();
        assert_eq!(g.phase, GoalPhase::Blocked);
        assert_eq!(g.blocked_reason.as_deref(), Some("网络不通"));
        assert!(!r.is_armed());
    }

    #[test]
    fn block_rejects_empty_reason() {
        let _g = lock_tests();
        isolated_db("block_empty");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        assert!(r.block("  ").is_err());
    }

    #[test]
    fn disarm_blocks_continuation_until_resume() {
        let _g = lock_tests();
        isolated_db("disarm");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        assert!(r.can_continue());
        r.disarm();
        assert!(!r.can_continue());
        assert!(!r.begin_round());
        r.resume().unwrap();
        assert!(r.can_continue());
        assert!(r.begin_round());
    }

    #[test]
    fn begin_round_respects_max_rounds() {
        let _g = lock_tests();
        isolated_db("maxrounds");
        let mut r = GoalRegistry::new();
        r.create("x", Some(2)).unwrap();
        assert!(r.begin_round());
        assert!(r.begin_round());
        assert!(!r.begin_round());
        assert_eq!(r.get().unwrap().rounds_started, 2);
        assert!(!r.can_continue());
    }

    #[test]
    fn begin_round_blocked_when_not_active() {
        let _g = lock_tests();
        isolated_db("round_not_active");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        r.pause().unwrap();
        assert!(!r.begin_round());
    }

    #[test]
    fn begin_round_at_stale_revision_does_not_consume_round() {
        let _g = lock_tests();
        isolated_db("stale_round");
        let mut r = GoalRegistry::new();
        let g = r.create("x", None).unwrap();
        let snapshot = g.revision; // 1
                                   // 另一个驱动已消耗一轮（修订号推进）
        assert!(r.begin_round());
        // 本驱动仍持旧修订号：stale → 不耗轮（race-fenced 不双耗）
        assert!(!r.begin_round_at(snapshot));
        assert_eq!(r.get().unwrap().rounds_started, 1, "stale 预留不得双耗");
        assert!(r.is_stale(snapshot), "旧修订号应判为过期");
        // 持当前修订号：成功
        let current = r.revision().unwrap();
        assert!(r.begin_round_at(current));
        assert_eq!(r.get().unwrap().rounds_started, 2);
        assert!(!r.is_stale(r.revision().unwrap()));
    }

    #[test]
    fn begin_round_bumps_revision_as_reservation() {
        let _g = lock_tests();
        isolated_db("rev_bump");
        let mut r = GoalRegistry::new();
        r.create("x", None).unwrap();
        assert_eq!(r.revision(), Some(1));
        assert!(r.begin_round());
        assert_eq!(r.revision(), Some(2), "预留轮次 = 修订号 +1（race-fenced）");
        assert_eq!(r.get().unwrap().rounds_started, 1);
    }

    #[test]
    fn is_stale_without_goal() {
        let _g = lock_tests();
        isolated_db("stale_none");
        let r = GoalRegistry::new();
        assert!(r.is_stale(0), "无目标时任何持有号都过期");
        assert_eq!(r.revision(), None);
    }

    #[test]
    fn goal_ids_remain_unique_across_immediate_recreation() {
        let _g = lock_tests();
        isolated_db("unique_ids");
        let mut r = GoalRegistry::new();
        let mut ids = std::collections::HashSet::new();
        for index in 0..16 {
            let goal = r.create(&format!("目标 {index}"), None).unwrap();
            assert!(ids.insert(goal.id), "目标 id 不得因同毫秒创建而碰撞");
            r.complete().unwrap();
        }
    }

    #[test]
    fn unknown_sqlite_phase_is_an_error_not_active_goal() {
        let _g = lock_tests();
        let db = isolated_db("unknown_phase");
        let mut r = GoalRegistry::new();
        r.create("真实阶段", None).unwrap();
        let connection = open_db().unwrap();
        connection
            .execute("UPDATE goals SET phase = 'unexpected'", [])
            .unwrap();
        drop(connection);
        let mut restored = GoalRegistry::new();
        assert!(restored.restore_from_sqlite().is_err());
        assert!(restored.get().is_none(), "损坏阶段不得恢复成 Active");
        assert_eq!(GoalPhase::from_name("unexpected"), None);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn persistence_failure_rolls_back_memory_and_armed_state() {
        let _g = lock_tests();
        let db = isolated_db("commit_rollback");
        let bad_db = db.parent().unwrap().join("database-is-a-directory");
        std::fs::create_dir_all(&bad_db).unwrap();
        let _bad = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_GOAL_DB",
            bad_db.as_os_str(),
        );

        let mut fresh = GoalRegistry::new();
        assert!(fresh.create("不能落盘", None).is_err());
        assert!(fresh.get().is_none());
        assert!(!fresh.is_armed());
        drop(_bad);

        let mut existing = GoalRegistry::new();
        existing.create("先落盘", None).unwrap();
        let _bad_again = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_GOAL_DB",
            bad_db.as_os_str(),
        );
        assert!(existing.pause().is_err());
        assert_eq!(existing.get().unwrap().phase, GoalPhase::Active);
        assert!(existing.is_armed());
        drop(_bad_again);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn sqlite_persist_and_restore_roundtrip_disarmed() {
        let _g = lock_tests();
        let db = isolated_db("roundtrip");
        {
            let mut r = GoalRegistry::new();
            let g = r.create("跨会话目标", Some(5)).unwrap();
            r.begin_round();
            r.persist().unwrap();
            assert!(db.exists());
            assert_eq!(g.revision, 1);
        }
        {
            let mut r2 = GoalRegistry::new();
            r2.restore_from_sqlite().unwrap();
            let g = r2.get().expect("恢复后应有目标");
            assert_eq!(g.objective, "跨会话目标");
            assert_eq!(g.max_goal_rounds, Some(5));
            assert_eq!(g.rounds_started, 1);
            assert_eq!(g.phase, GoalPhase::Active);
            assert!(!r2.is_armed());
            assert!(!r2.can_continue());
        }
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }
}
