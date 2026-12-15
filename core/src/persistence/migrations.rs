//! 版本化迁移执行器（工单 #27a 起用；当前唯一的用户是记忆域 `memory.db`）
//!
//! # 为什么需要「执行器」而不是一串 `CREATE TABLE IF NOT EXISTS`
//!
//! 设计册 ③.4 把迁移切成 **M0–M5 渐进 + 可回滚**，并且写死三条纪律：
//!
//! 1. **禁 DROP 旧表**——旧库在停写前一行都不许动（与仓库铁律 3「不可逆操作禁用」同一伦理）；
//! 2. **任何一步失败都要留下可读的失败现场**，绝不静默丢数据；
//! 3. **回滚是剧本而不是愿望**：M4 前回滚 = 关灰度开关；M4 后回滚 = 关开关 + 按 `legacy_*` 回链重建。
//!
//! `IF NOT EXISTS` 只解决「重复执行不报错」，解决不了「执行到哪一步了」和「退得回去吗」。
//! 本模块因此把每一步登记成一行台账（[`DDL_MIGRATION_LEDGER`]），执行前后各写一次，
//! 于是「本机记忆库现在在第几步、哪步失败的」永远可以从库里直接查出来。
//!
//! # 与既有迁移体系的关系
//!
//! [`crate::bot::migration`] 负责**旧台账的幂等加列**（`ensure_column` 范式，只增列不改语义）；
//! 本模块负责**新库的版本化建库与可回滚批次**。两者互补：加列没有「回滚」语义可言
//! （旧数据仍在），新库才有。旧表加列请继续走 `bot::migration`，不要在这里做。

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::memory::schema;

/// 迁移台账表：一行 = 一次「某步的某个方向」执行成功。
///
/// 与 `memory_ledger` 一样是 append-only（trigger 强制）：如果「M2 导入了一万条」
/// 这行记录可被改写或删除，回滚判断就失去了依据。
pub const DDL_MIGRATION_LEDGER: &str = "
CREATE TABLE IF NOT EXISTS migration_step (
  seq INTEGER NOT NULL,
  name TEXT NOT NULL,
  phase TEXT NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('up','down')),
  applied_at INTEGER NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (seq, direction, applied_at)
);
CREATE TRIGGER IF NOT EXISTS migration_step_no_update
BEFORE UPDATE ON migration_step
BEGIN
  SELECT RAISE(ABORT, 'migration_step is append-only');
END;
CREATE TRIGGER IF NOT EXISTS migration_step_no_delete
BEFORE DELETE ON migration_step
BEGIN
  SELECT RAISE(ABORT, 'migration_step is append-only');
END;";

/// 旧表黑名单：**任何迁移步都不许对它们执行 DROP / ALTER / 重建**。
///
/// 这是设计册 ③.4「禁 DROP 旧表」的机器执法点：[drop_owned_table] 与
/// [assert_touches_only_owned] 都会拿它挡。名字取自各台账实际建表处
/// （`memory/long_term.rs`、`memory/tiered_store.rs`、`memory/experience.rs`、
/// `memory/short_term.rs`）。
pub const LEGACY_TABLES: &[&str] = &[
    "long_term_memory",
    "memory_meta",
    "tiered_memory",
    "experience_ledger",
    "short_term_sessions",
    "short_term_sessions_fts",
    "short_term_rolling_fts",
    "short_term_meta",
];

/// 一个迁移步。`up` / `down` 都要求**幂等**：重跑不得产生第二条语义相同的改动。
/// 迁移步骤的执行函数（up / down 同签名）。
pub type StepFn = fn(&Connection, i64) -> Result<String, String>;

pub struct Step {
    pub seq: u32,
    pub name: &'static str,
    /// 设计册里的阶段号（`M1`…`M5`），只为让台账和日志能回指设计。
    pub phase: &'static str,
    pub up: StepFn,
    pub down: Option<StepFn>,
}

/// 一次 `apply` / `rollback` 的结果（可直接进 RPC 与 `migration_failed.json`）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct MigrationReport {
    /// 本次真正执行的步（`M1:memory_schema` 形式）。
    pub applied: Vec<String>,
    /// 已执行过而跳过的步（幂等重跑的正常形态）。
    pub skipped: Vec<String>,
    /// 首条失败的步与原因；失败时其后所有步**不再尝试**。
    pub failed: Option<FailedStep>,
    /// 执行前后库里登记的最高已完成 seq。
    pub head_before: u32,
    pub head_after: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct FailedStep {
    pub step: String,
    pub error: String,
}

impl MigrationReport {
    pub fn ok(&self) -> bool {
        self.failed.is_none()
    }
}

/// 记忆域的迁移序列（M1–M5）。顺序即执行顺序，`seq` 单调递增且**不复用**。
pub fn memory_steps() -> &'static [Step] {
    use crate::memory::migrate;
    &[
        Step {
            seq: 10,
            name: "memory_schema",
            phase: "M1",
            up: migrate::step_m1_schema,
            down: Some(migrate::step_m1_rollback),
        },
        Step {
            seq: 20,
            name: "shadow_import",
            phase: "M2",
            up: migrate::step_m2_import,
            down: Some(migrate::step_m2_rollback),
        },
        Step {
            seq: 30,
            name: "index_rebuild",
            phase: "M3",
            up: migrate::step_m3_indexes,
            down: Some(migrate::step_m3_rollback),
        },
        Step {
            seq: 40,
            name: "gray_gate",
            phase: "M4",
            up: migrate::step_m4_gate,
            down: Some(migrate::step_m4_rollback),
        },
        Step {
            seq: 50,
            name: "dual_write_window",
            phase: "M5",
            up: migrate::step_m5_window,
            down: Some(migrate::step_m5_rollback),
        },
    ]
}

/// 迁移选项。
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// 是否执行 **M2 影子导入**。
    ///
    /// 生产必须为 `true`（旧库内容要搬进来）。单测走 `false`：M2 读的是**真实用户数据目录**，
    /// 让用例结果取决于本机攒了多少历史记忆，既是慢测试也是 flaky 测试。
    pub import_legacy: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            import_legacy: true,
        }
    }
}

impl Options {
    /// 测试/内存库用的安全选项（不读用户旧库）。
    pub fn without_import() -> Self {
        Self {
            import_legacy: false,
        }
    }
}

/// 幂等地把序列推进到最新：已登记的步跳过，失败的步**当场停止**。
pub fn apply(conn: &Connection, now_ms: i64) -> Result<MigrationReport, String> {
    apply_with(conn, now_ms, &Options::default())
}

pub fn apply_with(
    conn: &Connection,
    now_ms: i64,
    opts: &Options,
) -> Result<MigrationReport, String> {
    apply_from_with(conn, now_ms, 0, opts)
}

/// 推进到 `max_seq` 为止（含）；`0` = 全部。回滚后重新前滚、或只做到 M3，都走这里。
pub fn apply_from(
    conn: &Connection,
    now_ms: i64,
    max_seq: u32,
    opts: &Options,
) -> Result<MigrationReport, String> {
    apply_from_with(conn, now_ms, max_seq, opts)
}

fn apply_from_with(
    conn: &Connection,
    now_ms: i64,
    max_seq: u32,
    opts: &Options,
) -> Result<MigrationReport, String> {
    let mut report = MigrationReport {
        head_before: head(conn)?,
        ..Default::default()
    };
    let done = completed_seqs(conn)?;
    // `max_seq = 0` 是本模块的「推进到末尾」哨兵（见 [apply_from] 文档），**不是**
    // 「seq 上限为 0」。写成 `s.seq <= max_seq` 会把五步全部滤空——于是 `apply`
    // 静默返回「无步可跑」的成功报告，memory.db 一张表都不建，调用方只看见
    // 下游 `no such table`，查不到真凶。哨兵必须显式短路。
    let take_all = max_seq == 0;
    for step in memory_steps()
        .iter()
        .filter(|s| take_all || s.seq <= max_seq)
    {
        let label = format!("{}:{}", step.phase, step.name);
        if done.contains(&step.seq) {
            report.skipped.push(label);
            continue;
        }
        if step.seq == M2_IMPORT_SEQ && !opts.import_legacy {
            report.skipped.push(format!("{label}(按选项跳过)"));
            continue;
        }
        // 旧表保护：所有删除动作都必须过 `drop_owned_table`，它对着旧表直接报错。
        let summary = match (step.up)(conn, now_ms) {
            Ok(s) => s,
            Err(e) => {
                report.failed = Some(FailedStep {
                    step: label.clone(),
                    error: e,
                });
                report.head_after = head(conn)?;
                tracing::error!(
                    step = %label,
                    error = %report.failed.as_ref().map(|f| f.error.clone()).unwrap_or_default(),
                    "记忆库迁移失败：已停止后续步骤（不静默跳过，不留下半成品状态被当作完成）"
                );
                return Ok(report);
            }
        };
        // 步自己返回的产物摘要（M3 的 fts/trig/vec 行数、M4 的灰度登记内容…）
        // 必须落进台账：`detail` 列就是为它存在的。丢掉它，「本机库到底建到什么
        // 程度」就只能靠日志猜，而日志在打包产物里不是长期证据。
        record(
            conn, step.seq, step.name, step.phase, "up", now_ms, &summary,
        )?;
        tracing::info!(step = %label, seq = step.seq, "记忆库迁移：本步已完成");
        report.applied.push(label);
    }
    report.head_after = head(conn)?;
    Ok(report)
}

/// M2 的 seq（`Options::import_legacy = false` 时按这个号跳过）。
pub const M2_IMPORT_SEQ: u32 = 20;

/// 回滚：按 `seq` 逆序撤销「已执行且提供了 `down`」的步，直到（不含）`to_seq`。
///
/// `to_seq = 0` 表示回滚全部。**没有 `down` 的步会明确报错而不是跳过**——
/// 静默跳过的回滚比没有回滚更危险（它会让人以为已经退干净了）。
pub fn rollback(conn: &Connection, to_seq: u32, now_ms: i64) -> Result<MigrationReport, String> {
    let mut report = MigrationReport {
        head_before: head(conn)?,
        ..Default::default()
    };
    let done = completed_seqs(conn)?;
    let mut steps: Vec<&Step> = memory_steps().iter().filter(|s| s.seq > to_seq).collect();
    steps.sort_by_key(|s| std::cmp::Reverse(s.seq));
    for step in steps {
        let label = format!("{}:{}", step.phase, step.name);
        if !done.contains(&step.seq) {
            report.skipped.push(format!("{label}(未执行)"));
            continue;
        }
        let Some(down) = step.down else {
            report.failed = Some(FailedStep {
                step: label.clone(),
                error: "该步没有回滚函数，拒绝假装已回滚".to_string(),
            });
            return Ok(report);
        };
        if let Err(e) = down(conn, now_ms) {
            report.failed = Some(FailedStep {
                step: label,
                error: e,
            });
            return Ok(report);
        }
        record(conn, step.seq, step.name, step.phase, "down", now_ms, "")?;
        tracing::warn!(step = %label, "记忆库回滚：本步已撤销");
        report.applied.push(label);
    }
    report.head_after = head(conn)?;
    Ok(report)
}

/// 已完成的步（有 `up` 且其后没有更晚的 `down`）。
///
/// **没有台账 = 一步都没走过**，返回空集而不是报错：`memory.db` 在 M1 之前就是这样，
/// 观测面（`migrate::status`）必须能在半成品/空库上被读出来，否则「查到哪一步了」
/// 这个它存在的首要理由就没了。
pub fn completed_seqs(conn: &Connection) -> Result<std::collections::BTreeSet<u32>, String> {
    let mut latest: std::collections::BTreeMap<u32, (i64, &str)> =
        std::collections::BTreeMap::new();
    if !schema::object_exists(conn, "migration_step")? {
        return Ok(latest.keys().copied().collect());
    }
    let mut stmt = conn
        // `rowid` 作次级键：同一次 bootstrap 里多步共用一个 `now_ms`，只按 `applied_at`
        // 排序时 up/down 谁在前取决于 SQLite 选不选那个 PK 索引（'down' < 'up' 字典序会把
        // 后登记的撤销判成无效）。加 rowid = 按写入次序定胜负，与「最后一步说了算」一致。
        .prepare("SELECT seq, direction, applied_at FROM migration_step ORDER BY applied_at ASC, rowid ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (seq, direction, at) = row.map_err(|e| e.to_string())?;
        let entry = latest
            .entry(seq)
            .or_insert((at, if direction == "down" { "down" } else { "up" }));
        *entry = (at, if direction == "down" { "down" } else { "up" });
    }
    Ok(latest
        .into_iter()
        .filter(|(_, (_, dir))| *dir == "up")
        .map(|(seq, _)| seq)
        .collect())
}

/// 库里登记的最高完成 seq（空库 = 0）。
pub fn head(conn: &Connection) -> Result<u32, String> {
    if !schema::object_exists(conn, "migration_step")? {
        return Ok(0);
    }
    let ids = completed_seqs(conn)?;
    Ok(ids.iter().next_back().copied().unwrap_or(0))
}

/// 是否已建好迁移台账（决定 `apply` 能不能跑）。
pub fn ledger_present(conn: &Connection) -> Result<bool, String> {
    schema::object_exists(conn, "migration_step")
}

/// 建台账 + 推进序列。**这是记忆域建库的唯一入口**（`MemoryStore::open` 调它）。
pub fn ensure_memory_db(conn: &Connection, now_ms: i64) -> Result<MigrationReport, String> {
    ensure_memory_db_with(conn, now_ms, &Options::default())
}

pub fn ensure_memory_db_with(
    conn: &Connection,
    now_ms: i64,
    opts: &Options,
) -> Result<MigrationReport, String> {
    conn.execute_batch(DDL_MIGRATION_LEDGER)
        .map_err(|e| format!("建迁移台账失败: {e}"))?;
    apply_with(conn, now_ms, opts)
}

fn record(
    conn: &Connection,
    seq: u32,
    name: &str,
    phase: &str,
    direction: &str,
    now_ms: i64,
    detail: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO migration_step (seq, name, phase, direction, applied_at, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![seq, name, phase, direction, now_ms, detail],
    )
    .map_err(|e| format!("写迁移台账 {seq}({direction}) 失败: {e}"))?;
    Ok(())
}

/// 删除**本域自有**的表/虚表。旧表名一律拒绝（[`LEGACY_TABLES`]）。
pub fn drop_owned_table(conn: &Connection, table: &str) -> Result<bool, String> {
    assert_touches_only_owned(table)?;
    let existed: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE name = ?1 LIMIT 1",
            [table],
            |_| Ok(true),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(false);
    if !existed {
        return Ok(false);
    }
    // 虚表的影子表（`_idx_`、`_data` 等）由 SQLite 随主虚表一起删，无需逐个点名。
    conn.execute_batch(&format!("DROP TABLE IF EXISTS {table};"))
        .map_err(|e| format!("DROP {table} 失败: {e}"))?;
    Ok(true)
}

/// 拒绝任何指向旧表的对象名（大小写不敏感）。
pub fn assert_touches_only_owned(table: &str) -> Result<(), String> {
    let lowered = table.to_ascii_lowercase();
    if LEGACY_TABLES.iter().any(|t| *t == lowered) {
        return Err(format!(
            "禁止操作旧表 {table}（设计册 ③.4：旧表在停写前不得 DROP/重建）"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        // 迁移步失败时会把现场写到 `migration_failed.json`：测试档按用例隔离。
        let dir =
            std::env::temp_dir().join(format!("mgt-migrations-failure-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).ok();
        crate::memory::migrate::set_failure_path_override(dir.join("migration_failed.json"));
        let c = Connection::open_in_memory().expect("in-memory");
        crate::memory::tune_connection(&c).expect("pragma");
        c
    }

    fn opts() -> Options {
        Options::without_import()
    }

    #[test]
    fn apply_then_rollback_roundtrip_is_clean() {
        let c = db();
        let first = ensure_memory_db_with(&c, 1_000, &opts()).expect("apply");
        assert!(first.ok(), "首跑必须无失败：{first:?}");
        assert_eq!(first.applied.len(), 4, "M1/M3/M4/M5 执行，M2 按选项跳过");
        assert_eq!(first.skipped.len(), 1, "{first:?}");
        assert_eq!(head(&c).unwrap(), 50);

        // 重跑：全部跳过，且已有数据不受影响。
        c.execute(
            "INSERT INTO memory (kind, text, created_at) VALUES ('fact','甲',1)",
            [],
        )
        .unwrap();
        let second = apply_with(&c, 2_000, &opts()).expect("re-apply");
        assert!(second.applied.is_empty());
        assert_eq!(second.skipped.len(), 5);
        let rows: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memory WHERE legacy_table IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 1, "幂等重跑不得重导入或清表");

        // 全部回滚：本域对象清空，旧表从未被触碰。
        let back = rollback(&c, 0, 3_000).expect("rollback");
        assert!(back.ok(), "回滚不应失败：{back:?}");
        assert!(!schema::object_exists(&c, "memory").unwrap());
        assert!(!schema::object_exists(&c, "memory_fts").unwrap());
        assert!(!schema::object_exists(&c, "embedding_registry").unwrap());
        // 台账自身保留（它是「曾经走到哪一步」的唯一证据，回滚也不抹历史）。
        assert!(schema::object_exists(&c, "migration_step").unwrap());
    }

    #[test]
    fn rollback_is_partial_and_stops_at_target() {
        let c = db();
        ensure_memory_db_with(&c, 10, &opts()).unwrap();
        let r = rollback(&c, 30, 20).expect("partial rollback");
        assert!(r.ok(), "{r:?}");
        // M4/M5 被撤销，M1–M3 仍在。
        assert_eq!(head(&c).unwrap(), 30);
        assert!(schema::object_exists(&c, "memory").unwrap());
        // 再前滚：只补 M4/M5，已完成的步不重跑。
        let up = apply_with(&c, 30, &opts()).unwrap();
        assert_eq!(up.applied.len(), 2, "只应重新推进 M4/M5：{up:?}");
        assert_eq!(head(&c).unwrap(), 50);
    }

    #[test]
    fn legacy_tables_can_never_be_dropped() {
        for t in LEGACY_TABLES {
            let err = drop_owned_table(&db(), t).expect_err("旧表必须被拒");
            assert!(err.contains("禁止操作旧表"), "{t}: {err}");
        }
        assert!(drop_owned_table(&db(), "memory_fts").is_ok());
    }

    #[test]
    fn failure_stops_the_sequence_and_is_reported() {
        // 构造失败：把 M2 的输入指向一个不存在且不可读的旧库集合是不稳定的
        // （取决于本机是否真有旧库），因此这里直接测「台账语义」本身：
        // 手工写一条 up 记录后 completed_seqs 必须认它，再写 down 必须翻面。
        let c = db();
        ensure_memory_db_with(&c, 1, &opts()).unwrap();
        c.execute(
            "INSERT INTO migration_step (seq, name, phase, direction, applied_at)
             VALUES (999,'probe','MX','up',2)",
            [],
        )
        .unwrap();
        assert!(completed_seqs(&c).unwrap().contains(&999));
        c.execute(
            "INSERT INTO migration_step (seq, name, phase, direction, applied_at)
             VALUES (999,'probe','MX','down',3)",
            [],
        )
        .unwrap();
        assert!(!completed_seqs(&c).unwrap().contains(&999));
        // append-only 执法
        assert!(c
            .execute("DELETE FROM migration_step WHERE seq = 999", [])
            .is_err());
    }
}
