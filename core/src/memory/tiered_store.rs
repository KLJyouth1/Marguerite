//! 分层记忆的 SQLite 持久化与并发写入。
//!
//! 每次写入都在 `BEGIN IMMEDIATE` 后重新读快照，再执行同一份 D6 裁决；
//! 因此去重、聚类与冲突判定不会被两个连接的过期内存视图穿透。

use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Result};
use rusqlite::{Connection, ErrorCode};

use crate::memory::governance;
use crate::memory::tiered::{write_key, MemoryTierVariant, TieredEntry, TieredMemory, TieredWrite};

pub(crate) const MAX_PER_TIER: usize = 512;
const MAX_BUSY_RETRIES: usize = 40;

pub(crate) struct TieredStore {
    db: Connection,
    memory: TieredMemory,
    data_version: i64,
    /// 治理开关（来源/取代/遗忘）。关闭时一行 schema 都不加、读写路径不变。
    governance: bool,
}

impl TieredStore {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Self::open_with_governance(path, governance::feature_enabled())
    }

    /// 显式传入治理开关：用例需要在「开 / 关」两侧取证，不能依赖进程环境变量。
    pub(crate) fn open_with_governance(path: &Path, governance_enabled: bool) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_millis(25))?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS tiered_memory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tier TEXT NOT NULL CHECK(tier = 'long'),
                text TEXT NOT NULL,
                meta TEXT NOT NULL,
                dedup_key TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                access_count INTEGER NOT NULL DEFAULT 0,
                last_access INTEGER NOT NULL DEFAULT 0,
                cluster_id INTEGER NOT NULL,
                superseded_by INTEGER,
                conflict_winner INTEGER,
                conflict_reason TEXT
             );
             CREATE INDEX IF NOT EXISTS idx_tiered_cluster ON tiered_memory(cluster_id);
             CREATE INDEX IF NOT EXISTS idx_tiered_active ON tiered_memory(superseded_by);
             CREATE UNIQUE INDEX IF NOT EXISTS idx_tiered_active_dedup
                ON tiered_memory(dedup_key) WHERE superseded_by IS NULL;",
        )?;
        // 治理列只在开关打开时补：关闭时**不写任何 schema**（与引入本模块前一致）。
        if governance_enabled {
            governance::ensure_schema(&db)?;
        }
        crate::persistence::harden_private_file(path)?;
        let memory = load_memory(&db)?;
        let data_version = current_data_version(&db)?;
        Ok(Self {
            db,
            memory,
            data_version,
            governance: governance_enabled,
        })
    }

    pub(crate) fn memory(&self) -> &TieredMemory {
        &self.memory
    }

    fn refresh(&mut self) -> Result<()> {
        let version = current_data_version(&self.db)?;
        if version != self.data_version {
            self.memory = load_memory(&self.db)?;
            self.data_version = version;
        }
        Ok(())
    }

    pub(crate) fn snapshot(&mut self) -> Result<&TieredMemory> {
        self.refresh()?;
        Ok(&self.memory)
    }

    pub(crate) fn recall(
        &mut self,
        query: &str,
        top_k: usize,
    ) -> Result<Vec<crate::memory::tiered::TieredHit>> {
        self.refresh()?;
        let mut hits = self.memory.progressive_retrieve(query, top_k);
        if self.governance {
            // 只降级、不删除：下调等级乘进命中分后按同一排序口径重排；
            // 同时把本轮命中回写进库，让遗忘策略的 hit_count / last_hit 有真实来源。
            let ranks = governance::rank_map(&self.db)?;
            governance::apply_rank(&mut hits, &ranks);
            governance::record_hits(&self.db, &hits, crate::cache::now_ms())?;
        }
        Ok(hits)
    }

    /// 审计召回：**包含**被取代的历史行（默认召回只给活跃行）。
    ///
    /// 只读、不写命中计数：审计视图不应该反过来改变遗忘策略的输入。
    /// 治理开关关闭时同样可用 —— 它不依赖新增列，读的是表里既有的取代留痕。
    pub(crate) fn recall_including_superseded(
        &self,
        query: &str,
        top_k: usize,
    ) -> Result<Vec<crate::memory::tiered::TieredHit>> {
        let mut all = load_memory_with_superseded(&self.db)?;
        Ok(all.progressive_retrieve(query, top_k))
    }

    /// 审计读：来源、取代关系、降级等级。开关关闭时返回空表（治理列不存在）。
    pub(crate) fn governance_audit(&self) -> Result<Vec<governance::GovernanceRow>> {
        if !self.governance {
            return Ok(Vec::new());
        }
        governance::audit_rows(&self.db)
    }

    /// 维护入口：按确定性遗忘策略下调活跃行等级（只降不升、永不删除）。
    ///
    /// `now_ms` 由调用方注入；开关关闭时是 no-op（返回空报告）。
    pub(crate) fn maintain(&mut self, now_ms: u64) -> Result<governance::MaintenanceReport> {
        if !self.governance {
            return Ok(governance::MaintenanceReport::default());
        }
        governance::maintain(&self.db, now_ms)
    }

    #[cfg(test)]
    pub(crate) fn test_db(&self) -> &Connection {
        &self.db
    }

    fn begin_immediate_with_retry(&self) -> Result<usize> {
        let mut retries = 0usize;
        loop {
            match self.db.execute_batch("BEGIN IMMEDIATE") {
                Ok(()) => return Ok(retries),
                Err(error) if is_busy(&error) && retries < MAX_BUSY_RETRIES => {
                    retries += 1;
                    tracing::info!(retries, %error, "tiered SQLite BUSY，等待后重试");
                    #[cfg(test)]
                    {
                        eprintln!("SQLITE_BUSY_RETRY attempt={retries} error={error}");
                        busy_threads()
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(std::thread::current().id());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// 写入一条记忆。`provenance` 为 `Some` 且治理开关打开时，写入携带来源列、
    /// 并对同主题键的旧行做「取代而不覆盖」；否则与引入治理前完全一致。
    pub(crate) fn remember(
        &mut self,
        text: &str,
        meta: &str,
        provenance: Option<&governance::Provenance>,
    ) -> Result<TieredWrite> {
        let governed = self.governance && provenance.is_some();
        let topic = if governed {
            governance::topic_key(text)
        } else {
            None
        };
        let retries = self.begin_immediate_with_retry()?;
        let result = (|| -> Result<(TieredMemory, TieredWrite)> {
            let mut memory = load_memory(&self.db)?;
            let outcome = memory.remember_long_term(text, meta);
            if outcome.inserted {
                let entry = memory
                    .get(outcome.id)
                    .cloned()
                    .ok_or_else(|| anyhow!("新记忆 id={} 未进入活跃池", outcome.id))?;
                if let Some(provenance) = provenance.filter(|_| governed) {
                    self.db.execute(
                        "INSERT INTO tiered_memory (
                            id, tier, text, meta, dedup_key, created_at, access_count,
                            last_access, cluster_id, superseded_by, conflict_winner, conflict_reason,
                            source, at_ms, confidence, topic_key, governance_rank
                         ) VALUES (?1, 'long', ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, ?10,
                                   ?11, ?12, ?13, ?14, ?15)",
                        rusqlite::params![
                            entry.id,
                            entry.text,
                            entry.meta,
                            write_key(text),
                            entry.created_at,
                            entry.access_count,
                            entry.last_access,
                            entry.cluster_id,
                            entry.conflict_reason.as_ref().map(|_| entry.id),
                            entry.conflict_reason,
                            provenance.source,
                            provenance.at_ms as i64,
                            provenance.confidence.as_str(),
                            topic.as_deref().unwrap_or(""),
                            governance::UNRANKED,
                        ],
                    )?;
                } else {
                    self.db.execute(
                        "INSERT INTO tiered_memory (
                            id, tier, text, meta, dedup_key, created_at, access_count,
                            last_access, cluster_id, superseded_by, conflict_winner, conflict_reason
                         ) VALUES (?1, 'long', ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, ?10)",
                        rusqlite::params![
                            entry.id,
                            entry.text,
                            entry.meta,
                            write_key(text),
                            entry.created_at,
                            entry.access_count,
                            entry.last_access,
                            entry.cluster_id,
                            entry.conflict_reason.as_ref().map(|_| entry.id),
                            entry.conflict_reason,
                        ],
                    )?;
                }
                if let Some(old_id) = outcome.superseded {
                    let updated = self.db.execute(
                        "UPDATE tiered_memory
                         SET superseded_by = ?1, conflict_winner = ?1, conflict_reason = ?2
                         WHERE id = ?3",
                        rusqlite::params![outcome.id, outcome.reason, old_id],
                    )?;
                    if updated != 1 {
                        return Err(anyhow!(
                            "冲突审计必须更新旧记录 id={old_id} 恰好一行，实际 {updated}"
                        ));
                    }
                }
                // 同主题键取代：显式 `key = value` 的 key 相同即视为同一主题，
                // 即使两段文本的词面/近邻证据不足以让 `tiered` 判成同族。
                if governed {
                    if let Some(topic) = &topic {
                        let reason = format!(
                            "治理取代：同主题键「{topic}」由 id={} 取代（旧行保留供审计）",
                            outcome.id
                        );
                        let replaced =
                            governance::supersede_topic(&self.db, topic, outcome.id, &reason)?;
                        memory.drop_ids(&replaced);
                    }
                    let now_ms = provenance
                        .map(|p| p.at_ms)
                        .unwrap_or_else(crate::cache::now_ms);
                    governance::maintain(&self.db, now_ms)?;
                }
                for old_id in &outcome.evicted {
                    self.db
                        .execute("DELETE FROM tiered_memory WHERE id = ?1", [old_id])?;
                }
            }
            self.db.execute_batch("COMMIT")?;
            Ok((memory, outcome))
        })();

        match result {
            Ok((memory, mut outcome)) => {
                self.memory = memory;
                self.data_version = current_data_version(&self.db)?;
                outcome.busy_retries = retries;
                Ok(outcome)
            }
            Err(error) => match self.db.execute_batch("ROLLBACK") {
                Ok(()) => Err(error),
                Err(rollback) => Err(anyhow!("{error}; ROLLBACK 也失败：{rollback}")),
            },
        }
    }
}

fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(code.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

fn current_data_version(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA data_version", [], |row| row.get(0))?)
}

#[cfg(test)]
fn busy_threads() -> &'static std::sync::Mutex<std::collections::HashSet<std::thread::ThreadId>> {
    static THREADS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<std::thread::ThreadId>>,
    > = std::sync::OnceLock::new();
    THREADS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn load_memory(db: &Connection) -> Result<TieredMemory> {
    let entries = load_entries(db, true)?;
    Ok(TieredMemory::restore_long(
        entries,
        next_id(db)?,
        MAX_PER_TIER,
    ))
}

/// 审计视图专用：连被取代的历史行一起恢复（默认召回永远看不到它们）。
fn load_memory_with_superseded(db: &Connection) -> Result<TieredMemory> {
    let entries = load_entries(db, false)?;
    Ok(TieredMemory::restore_long(
        entries,
        next_id(db)?,
        MAX_PER_TIER,
    ))
}

fn load_entries(db: &Connection, active_only: bool) -> Result<Vec<TieredEntry>> {
    let sql = if active_only {
        "SELECT id, text, meta, created_at, access_count, last_access, cluster_id,
                conflict_reason, superseded_by
         FROM tiered_memory
         WHERE superseded_by IS NULL AND tier = 'long'
         ORDER BY id"
    } else {
        "SELECT id, text, meta, created_at, access_count, last_access, cluster_id,
                conflict_reason, superseded_by
         FROM tiered_memory
         WHERE tier = 'long'
         ORDER BY id"
    };
    let entries = db
        .prepare(sql)?
        .query_map([], |row| {
            Ok(TieredEntry {
                id: row.get::<_, i64>(0)? as u64,
                tier: MemoryTierVariant::LongTerm,
                text: row.get(1)?,
                meta: row.get(2)?,
                created_at: row.get(3)?,
                access_count: row.get::<_, i64>(4)? as u64,
                last_access: row.get(5)?,
                cluster_id: row.get::<_, i64>(6)? as u64,
                superseded_by: row.get::<_, Option<i64>>(8)?.map(|id| id as u64),
                conflict_reason: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entries)
}

fn next_id(db: &Connection) -> Result<u64> {
    let max_id: i64 = db.query_row(
        "SELECT COALESCE(MAX(id), 0) FROM tiered_memory",
        [],
        |row| row.get(0),
    )?;
    let sequence: i64 = db.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence WHERE name = 'tiered_memory'",
        [],
        |row| row.get(0),
    )?;
    Ok(max_id.max(sequence).saturating_add(1) as u64)
}

#[cfg(test)]
mod tests {
    use super::{busy_threads, TieredStore};
    use crate::memory::tiered::MemoryTierVariant;
    use rusqlite::Connection;
    use std::path::PathBuf;
    use std::sync::{Arc, Barrier};
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-tiered-store-{name}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建隔离测试目录");
        dir
    }

    #[test]
    fn near_duplicate_is_rejected_on_the_real_persistent_write_path() {
        let dir = temp_dir("near-dup");
        let mut store = TieredStore::open(&dir.join("tiered.sqlite")).expect("打开记忆库");
        let first = store
            .remember(
                "deployment requires running verify script before packaging desktop application",
                "s1",
                None,
            )
            .expect("第一次写入");
        let second = store
            .remember(
                "deployment requires running the verify script before packaging the desktop application",
                "s1",
                None,
            )
            .expect("近似重复写入应完成裁决");
        assert!(first.inserted);
        assert!(!second.inserted, "近似重复不得再占一行：{second:?}");
        assert_eq!(second.duplicate_of, Some(first.id));
        assert_eq!(store.memory.len(MemoryTierVariant::LongTerm), 1);
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    #[test]
    fn related_but_distinct_memories_share_a_cluster_without_being_deduplicated() {
        let dir = temp_dir("cluster");
        let mut store = TieredStore::open(&dir.join("tiered.sqlite")).expect("打开记忆库");
        let first = store
            .remember(
                "gateway approval card folds after reconnect and needs persistent state",
                "s1",
                None,
            )
            .expect("第一条同族记忆");
        let second = store
            .remember(
                "approval card folding after gateway reconnect should preserve session state",
                "s1",
                None,
            )
            .expect("第二条同族记忆");
        assert!(first.inserted && second.inserted, "同族不等于重复");
        assert_eq!(second.cluster_id, first.cluster_id, "同族应共享 cluster_id");
        assert_eq!(store.memory.len(MemoryTierVariant::LongTerm), 2);
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    #[test]
    fn conflicting_values_keep_one_active_row_and_persist_the_decision_reason() {
        let dir = temp_dir("conflict");
        let mut store = TieredStore::open(&dir.join("tiered.sqlite")).expect("打开记忆库");
        let first = store
            .remember("deploy_target = windows desktop production", "s1", None)
            .expect("旧值");
        let second = store
            .remember("deploy_target = linux server production", "s1", None)
            .expect("冲突新值");
        assert!(second.inserted, "较新的冲突值应成为保留项：{second:?}");
        assert_eq!(second.superseded, Some(first.id));
        assert!(
            second.reason.contains("写入较晚"),
            "审计理由不完整：{}",
            second.reason
        );

        let (superseded_by, winner, reason): (Option<u64>, Option<u64>, String) = store
            .db
            .query_row(
                "SELECT superseded_by, conflict_winner, conflict_reason FROM tiered_memory WHERE id = ?1",
                [first.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("读取旧记录审计字段");
        assert_eq!(superseded_by, Some(second.id));
        assert_eq!(winner, Some(second.id));
        assert!(reason.contains("保留"), "必须写明保留哪条：{reason}");
        assert!(reason.contains("deploy_target"), "必须写明冲突键：{reason}");
        let active: i64 = store
            .db
            .query_row(
                "SELECT COUNT(*) FROM tiered_memory WHERE superseded_by IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("统计活跃记录");
        assert_eq!(active, 1, "冲突后只能有一条活跃值");
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    /// 历史值允许回切：唯一键只约束活跃行，不能撞上已取代的审计行。
    #[test]
    fn a_historical_value_can_be_written_back_after_a_conflict() {
        let dir = temp_dir("conflict-rollback");
        let mut store = TieredStore::open(&dir.join("tiered.sqlite")).expect("打开记忆库");
        store
            .remember("deploy_target = windows desktop production", "s1", None)
            .expect("写入 Windows");
        store
            .remember("deploy_target = linux server production", "s1", None)
            .expect("切到 Linux");
        let third = store
            .remember("deploy_target = windows desktop production", "s1", None)
            .expect("回切 Windows 不得撞历史唯一键");
        assert!(third.inserted, "{third:?}");
        let active_text: String = store
            .db
            .query_row(
                "SELECT text FROM tiered_memory WHERE superseded_by IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("读取回切后的活跃值");
        assert!(active_text.contains("windows"), "{active_text}");
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    #[test]
    fn reopen_restores_long_term_memory_and_recall() {
        let dir = temp_dir("reopen");
        let path = dir.join("tiered.sqlite");
        let text = "release checklist requires full verification before packaging";
        {
            let mut store = TieredStore::open(&path).expect("首次打开记忆库");
            let outcome = store
                .remember(text, "release", None)
                .expect("写入待重启记忆");
            assert!(outcome.inserted);
        }
        {
            let mut store = TieredStore::open(&path).expect("模拟新进程重新打开");
            assert_eq!(store.memory.len(MemoryTierVariant::LongTerm), 1);
            let hits = store.memory.recall(MemoryTierVariant::LongTerm, text, 5);
            assert_eq!(hits.len(), 1, "重启后必须仍能召回：{hits:?}");
            assert_eq!(hits[0].entry.text, text);
        }
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    #[test]
    fn a_second_connection_refreshes_before_recall() {
        let dir = temp_dir("cross-connection-read");
        let path = dir.join("tiered.sqlite");
        let text = "cross connection readers must observe committed memory";
        let mut writer = TieredStore::open(&path).expect("写连接");
        let mut reader = TieredStore::open(&path).expect("读连接");
        writer.remember(text, "s1", None).expect("提交写入");
        let hits = reader.recall(text, 5).expect("另一连接召回前刷新");
        assert_eq!(hits.len(), 1, "读连接不得长期使用陈旧快照：{hits:?}");
        assert_eq!(hits[0].entry.text, text);
        drop(reader);
        drop(writer);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    #[test]
    fn two_connections_retry_real_sqlite_busy_without_losing_or_duplicating_a_key() {
        let dir = temp_dir("busy");
        let path = dir.join("tiered.sqlite");
        let text = "shared memory key survives concurrent writers";
        let store_a = TieredStore::open(&path).expect("连接 A");
        let store_b = TieredStore::open(&path).expect("连接 B");
        let blocker = Connection::open(&path).expect("阻塞连接");
        blocker
            .busy_timeout(Duration::from_millis(25))
            .expect("设置阻塞连接 busy_timeout");
        blocker
            .execute_batch("BEGIN IMMEDIATE")
            .expect("先持有 SQLite 写锁，制造真实 BUSY");
        busy_threads()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();

        let barrier = Arc::new(Barrier::new(3));
        let barrier_a = Arc::clone(&barrier);
        let text_a = text.to_string();
        let writer_a = std::thread::spawn(move || {
            let mut store = store_a;
            barrier_a.wait();
            store.remember(&text_a, "concurrent", None)
        });
        let barrier_b = Arc::clone(&barrier);
        let text_b = text.to_string();
        let writer_b = std::thread::spawn(move || {
            let mut store = store_b;
            barrier_b.wait();
            store.remember(&text_b, "concurrent", None)
        });
        barrier.wait();
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            let observed = busy_threads()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len();
            if observed >= 2 || std::time::Instant::now() >= deadline {
                eprintln!("SQLITE_BUSY_OBSERVED threads={observed}");
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        blocker.execute_batch("COMMIT").expect("释放写锁");

        let a = writer_a
            .join()
            .expect("连接 A 不得 panic")
            .expect("连接 A 写入");
        let b = writer_b
            .join()
            .expect("连接 B 不得 panic")
            .expect("连接 B 写入");
        eprintln!(
            "SQLITE_CONCURRENT A inserted={} retries={} id={} reason={}",
            a.inserted, a.busy_retries, a.id, a.reason
        );
        eprintln!(
            "SQLITE_CONCURRENT B inserted={} retries={} id={} reason={}",
            b.inserted, b.busy_retries, b.id, b.reason
        );
        assert_eq!(
            usize::from(a.inserted) + usize::from(b.inserted),
            1,
            "同一 key 只能插入一次"
        );
        assert_eq!(a.id, b.id, "两次写入必须收敛到同一保留记录");
        assert!(
            a.busy_retries > 0 && b.busy_retries > 0,
            "两个连接都必须实际走到 BUSY 重试路径：A={} B={}",
            a.busy_retries,
            b.busy_retries
        );
        let rows: i64 = blocker
            .query_row("SELECT COUNT(*) FROM tiered_memory", [], |row| row.get(0))
            .expect("并发后统计行数");
        assert_eq!(rows, 1, "并发写同一 key 不丢不重");
        drop(blocker);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }
}
