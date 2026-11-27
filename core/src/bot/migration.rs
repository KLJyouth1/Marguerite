//! bot 归属列的**可重复执行**迁移：只增列，重复执行为 `Skipped`。
//!
//! 迁移点（全部可空，NULL = 无 bot 的旧数据）：
//! | 台账 | 表 | 列 |
//! |---|---|---|
//! | `sessions.db` | `sessions` | `agent_id` |
//! | `marguerite_ltm_gw.db` | `long_term_memory` | `agent_id` |
//! | `marguerite_short_term.db` | `short_term_sessions` | `agent_id` |
//! | `marguerite_experience.db` | `experience_ledger` | `agent_id` |
//! | `schedule.db` | `reminders` | `agent_id` |
//!
//! 每次 `init()` 都会调用 [`ensure_column`]（幂等）。[`run_all`] 额外把五个台账
//! 一次性迁移并给出「已迁移/跳过 + 行数 + 校验和」，供 doctor / 测试核对；
//! [`report`] 只读，不写库，供 doctor 在体检时展示当前状态。

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use crate::persistence::config::Config;

/// 单列迁移的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnState {
    /// 旧库缺列 → 本次 ALTER 补上。
    Migrated,
    /// 列已存在（含新库直接建表）→ 本次无改动。
    Skipped,
}

/// 一条迁移记录。
#[derive(Debug, Clone, Serialize)]
pub struct ColumnMigration {
    pub store: &'static str,
    pub table: &'static str,
    pub column: &'static str,
    pub state: ColumnState,
}

/// 五个台账的路径集合（测试可注入临时目录，生产用 [`MigrationPaths::default_paths`]）。
#[derive(Debug, Clone)]
pub struct MigrationPaths {
    pub sessions: PathBuf,
    pub long_term: PathBuf,
    pub short_term: PathBuf,
    pub experience: PathBuf,
    pub schedule: PathBuf,
}

impl MigrationPaths {
    /// 生产路径：sessions / schedule 在 `config_dir`，其余在 `data_dir`（与各台账真实入口一致）。
    pub fn default_paths() -> Self {
        let config_dir = Config::config_dir();
        let data_dir = Config::data_dir();
        Self {
            sessions: config_dir.join("sessions.db"),
            long_term: data_dir.join("marguerite_ltm_gw.db"),
            short_term: data_dir.join("marguerite_short_term.db"),
            experience: data_dir.join("marguerite_experience.db"),
            schedule: config_dir.join("schedule.db"),
        }
    }

    /// 仅给出数据目录（sessions 用同一目录，便于测试构造）。
    pub fn from_data_dir(data_dir: &Path) -> Self {
        Self {
            sessions: data_dir.join("sessions.db"),
            long_term: data_dir.join("marguerite_ltm_gw.db"),
            short_term: data_dir.join("marguerite_short_term.db"),
            experience: data_dir.join("marguerite_experience.db"),
            schedule: data_dir.join("schedule.db"),
        }
    }
}

/// 列是否已存在（对普通表与 FTS 虚表都有效）。
pub fn column_present(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    conn.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2 LIMIT 1")
        .map_err(|e| e.to_string())?
        .exists(rusqlite::params![table, column])
        .map_err(|e| e.to_string())
}

/// 幂等补列：缺则 ALTER 并返回 `Migrated`，有则 `Skipped`。重复执行不产生任何改动。
///
/// `table` / `column` 只由本模块内的常量调用，不含用户输入；DDL 同样来自常量。
pub fn ensure_column(
    conn: &Connection,
    store: &'static str,
    table: &'static str,
    column: &'static str,
    ddl: &'static str,
) -> Result<ColumnMigration, String> {
    let present = column_present(conn, table, column)?;
    let state = if present {
        ColumnState::Skipped
    } else {
        match conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {ddl}")) {
            Ok(()) => ColumnState::Migrated,
            Err(e) => {
                // 存在性检查与 ALTER 之间不是原子的：另一个进程可能刚好补上了这一列。
                // 只有列确实存在时才把 duplicate column 视为成功，其余错误照常上抛。
                if column_present(conn, table, column).unwrap_or(false) {
                    ColumnState::Skipped
                } else {
                    return Err(format!("{store}:{table}.{column} 迁移失败: {e}"));
                }
            }
        }
    };
    tracing::debug!(
        store,
        table,
        column,
        state = ?state,
        "bot 归属迁移检查"
    );
    if matches!(state, ColumnState::Migrated) {
        // 只有真正补列时进 info：本函数在每次 open 都会跑，跳过时不该刷屏。
        tracing::info!(store, table, column, "bot 归属迁移：已补列（旧数据保持 NULL）");
    }
    Ok(ColumnMigration {
        store,
        table,
        column,
        state,
    })
}

/// 五个台账的迁移定义（名称、表、列）。
const TARGETS: [(&str, &str, &str); 5] = [
    ("sessions", "sessions", "agent_id"),
    ("long_term", "long_term_memory", "agent_id"),
    ("short_term", "short_term_sessions", "agent_id"),
    ("experience", "experience_ledger", "agent_id"),
    ("schedule", "reminders", "agent_id"),
];

fn path_for<'a>(paths: &'a MigrationPaths, store: &str) -> &'a Path {
    match store {
        "sessions" => &paths.sessions,
        "long_term" => &paths.long_term,
        "short_term" => &paths.short_term,
        "experience" => &paths.experience,
        "schedule" => &paths.schedule,
        _ => &paths.sessions,
    }
}

/// 统计会话键与登记 owner 不一致的行；普通会话允许显式绑定，不计冲突。
fn session_ownership_conflicts(conn: &Connection) -> Result<u64, String> {
    let mut stmt = conn
        .prepare(
            "SELECT session_id, agent_id FROM sessions
             WHERE agent_id IS NOT NULL AND trim(agent_id) <> ''",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut conflicts = 0u64;
    for row in rows {
        let (session, owner) = row.map_err(|e| e.to_string())?;
        if let Some(key_owner) = crate::bot::agent_id_from_session_key(&session) {
            if key_owner != owner.trim() {
                conflicts += 1;
            }
        }
    }
    Ok(conflicts)
}

/// 只读报告：各台账「数据库是否存在 / 列是否存在」及会话归属冲突数，不执行任何 DDL。
pub fn report() -> Value {
    report_at(&MigrationPaths::default_paths())
}

/// 只读报告（指定路径）。
pub fn report_at(paths: &MigrationPaths) -> Value {
    let mut stores = Vec::new();
    let mut pending = 0usize;
    let mut ownership_conflicts = 0u64;
    for (store, table, column) in TARGETS {
        let path = path_for(paths, store);
        let row = if !path.exists() {
            json!({
                "store": store,
                "path": path.display().to_string(),
                "state": "missing_db",
                "detail": "数据库尚未创建；首次 init 时会建表并直接带列",
            })
        } else {
            let present = Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| e.to_string())
            .and_then(|conn| {
                let present = column_present(&conn, table, column)?;
                if store == "sessions" && present {
                    ownership_conflicts = session_ownership_conflicts(&conn)?;
                }
                Ok(present)
            });
            match present {
                Ok(true) => json!({
                    "store": store,
                    "path": path.display().to_string(),
                    "state": "already_present",
                    "table": table,
                    "column": column,
                }),
                Ok(false) => {
                    pending += 1;
                    json!({
                        "store": store,
                        "path": path.display().to_string(),
                        "state": "pending_migration",
                        "table": table,
                        "column": column,
                    })
                }
                Err(e) => json!({
                    "store": store,
                    "path": path.display().to_string(),
                    "state": "error",
                    "detail": e,
                }),
            }
        };
        stores.push(row);
    }
    json!({
        "ok": pending == 0 && ownership_conflicts == 0,
        "pending": pending,
        "ownership_conflicts": ownership_conflicts,
        "stores": stores,
    })
}

/// 执行全部归属迁移（五个台账各自 `init()`），返回状态 + 行数 + 校验和。
///
/// 幂等证据就是「第二次调用后 `states` 全为 `skipped`、`rows`/`checksum` 与第一次相同」。
pub fn run_all() -> Value {
    run_all_at(&MigrationPaths::default_paths())
}

/// 执行全部归属迁移（指定路径；测试隔离入口）。
pub fn run_all_at(paths: &MigrationPaths) -> Value {
    let mut stores = Vec::new();
    let mut rows = serde_json::Map::new();
    let mut schema_parts: Vec<String> = Vec::new();

    for (store, table, column) in TARGETS {
        let path = path_for(paths, store);
        let existed = path.exists();
        let present_before = existed
            && Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .ok()
                .and_then(|conn| column_present(&conn, table, column).ok())
                .unwrap_or(false);

        let (state, count, schema) = match store {
            "sessions" => {
                let mut mgr = crate::persistence::session::SessionManager::new(path);
                mgr.init()
                    .map_err(|e| e.to_string())
                    .unwrap_or_else(|e| tracing::warn!(err = %e, "sessions 迁移失败"));
                let count = mgr.list_all_sessions().map(|v| v.len()).unwrap_or(0);
                (
                    present_before,
                    count,
                    table_schema(path, table),
                )
            }
            "long_term" => {
                let mut m = crate::memory::long_term::LongTermMemory::new(path);
                if let Err(e) = m.init() {
                    tracing::warn!(err = %e, "long_term 迁移失败");
                }
                (
                    present_before,
                    m.count().unwrap_or(0),
                    table_schema(path, table),
                )
            }
            "short_term" => {
                let mut m = crate::memory::short_term::ShortTermMemory::new(path);
                if let Err(e) = m.init() {
                    tracing::warn!(err = %e, "short_term 迁移失败");
                }
                (
                    present_before,
                    m.session_count().unwrap_or(0),
                    table_schema(path, table),
                )
            }
            "experience" => {
                let mut l = crate::memory::experience::ExperienceLedger::new(path);
                if let Err(e) = l.init() {
                    tracing::warn!(err = %e, "experience 迁移失败");
                }
                (
                    present_before,
                    l.count().unwrap_or(0),
                    table_schema(path, table),
                )
            }
            "schedule" => {
                let count = match crate::schedule::ScheduleStore::open(Some(path.to_path_buf())) {
                    Ok(store) => store.all().len(),
                    Err(e) => {
                        tracing::warn!(err = %e, "schedule 迁移失败");
                        0
                    }
                };
                (
                    present_before,
                    count,
                    table_schema(path, table),
                )
            }
            _ => (present_before, 0, String::new()),
        };

        let state = if state {
            ColumnState::Skipped
        } else if existed {
            ColumnState::Migrated
        } else {
            // 新库：建表语句直接带列，没有“迁移”这回事，如实报跳过。
            ColumnState::Skipped
        };
        // 无论哪个分支，迁移后都必须真的有这一列；否则报告“成功”就是假绿。
        let present_after = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()
            .and_then(|conn| column_present(&conn, table, column).ok())
            .unwrap_or(false);

        rows.insert(store.to_string(), json!(count));
        // 指纹只覆盖「行数 + 表结构」：迁移状态（migrated/skipped）本身不参与，
        // 否则第二次运行会换一个 checksum，"无实质改动"就无从证明。
        schema_parts.push(format!("{store}:{table}:{schema}"));
        stores.push(json!({
            "store": store,
            "path": path.display().to_string(),
            "table": table,
            "column": column,
            "state": if present_after {
                match state {
                    ColumnState::Migrated => "migrated",
                    ColumnState::Skipped => "skipped",
                }
            } else {
                "column_missing_after_init"
            },
            "rows": count,
        }));
    }

    // 校验和覆盖「行数 + 表结构」：第二次运行行数与结构都必须与第一次逐字相同。
    let fingerprint = schema_parts.join("|");
    let checksum = fnv_hex(&format!(
        "{}|{}",
        serde_json::to_string(&rows).unwrap_or_default(),
        fingerprint
    ));
    json!({
        "ok": stores.iter().all(|s| s["state"] != "column_missing_after_init"),
        "stores": stores,
        "rows": rows,
        "schemaFingerprint": checksum,
        "checksum": checksum,
    })
}

/// 表结构指纹：列名 + 类型（按 `PRAGMA table_info` 顺序）。库/表缺失时为空串。
fn table_schema(path: &Path, table: &str) -> String {
    let Ok(conn) = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return String::new();
    };
    let Ok(mut stmt) = conn.prepare("SELECT name, type FROM pragma_table_info(?1)") else {
        return String::new();
    };
    let Ok(iter) = stmt.query_map(rusqlite::params![table], |r| {
        Ok(format!(
            "{} {}",
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?
        ))
    }) else {
        return String::new();
    };
    iter.filter_map(Result::ok).collect::<Vec<_>>().join(",")
}

/// FNV-1a 64 位（与仓库其他指纹同族，零依赖、确定性）。
fn fnv_hex(input: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_legacy(path: &Path, sql: &str) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    /// 旧库（五张表都没有 agent_id）→ 跑两次：第一次全部 migrated，第二次全部 skipped，
    /// 行数与校验和逐字相同。
    #[test]
    fn migration_is_idempotent_and_reports_migrated_then_skipped() {
        let dir = std::env::temp_dir().join(format!(
            "mgt_bot_mig_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = MigrationPaths::from_data_dir(&dir);

        seed_legacy(
            &paths.sessions,
            "CREATE TABLE sessions (
                session_id TEXT PRIMARY KEY, summary TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'Ready', message_count INTEGER DEFAULT 0,
                tokens_used INTEGER DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );
             INSERT INTO sessions VALUES ('legacy-1','旧会话一','idle',2,10,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z');
             INSERT INTO sessions VALUES ('legacy-2','旧会话二','idle',1,5,'2026-01-01T00:00:00Z','2026-01-03T00:00:00Z');",
        );
        seed_legacy(
            &paths.long_term,
            "CREATE TABLE long_term_memory (
                id INTEGER PRIMARY KEY AUTOINCREMENT, content TEXT NOT NULL,
                meta TEXT DEFAULT '', vector TEXT NOT NULL, timestamp TEXT NOT NULL
             );
             INSERT INTO long_term_memory (content, meta, vector, timestamp)
                VALUES ('旧记忆一','m','0,0','2026-01-01T00:00:00Z'),
                       ('旧记忆二','m','0,0','2026-01-02T00:00:00Z');",
        );
        seed_legacy(
            &paths.short_term,
            "CREATE TABLE short_term_sessions (
                session_id TEXT PRIMARY KEY, summary TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'Ready', message_count INTEGER DEFAULT 0,
                tokens_used INTEGER DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );
             INSERT INTO short_term_sessions VALUES ('s-1','旧摘要一','Ready',2,0,'2026-01-01T00:00:00Z','2026-01-01T00:00:00Z');
             INSERT INTO short_term_sessions VALUES ('s-2','旧摘要二','Ready',1,0,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z');",
        );
        seed_legacy(
            &paths.experience,
            "CREATE TABLE experience_ledger (
                id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, title TEXT NOT NULL,
                body TEXT NOT NULL, tags TEXT DEFAULT '', signature TEXT DEFAULT '',
                vector TEXT NOT NULL, validated INTEGER DEFAULT 0, created_at TEXT NOT NULL
             );
             INSERT INTO experience_ledger (kind,title,body,vector,created_at)
                VALUES ('pitfall','旧经验一','内容一','0,0','2026-01-01T00:00:00Z'),
                       ('decision','旧经验二','内容二','0,0','2026-01-02T00:00:00Z');",
        );
        seed_legacy(
            &paths.schedule,
            "CREATE TABLE reminders (
                id TEXT PRIMARY KEY, session_id TEXT NOT NULL, message TEXT NOT NULL,
                trigger_kind TEXT NOT NULL, trigger_value INTEGER NOT NULL,
                created_at_ms INTEGER NOT NULL, next_fire_ms INTEGER NOT NULL,
                fired INTEGER NOT NULL DEFAULT 0
             );
             INSERT INTO reminders VALUES ('r-1','legacy-1','旧提醒一','after',60,1,60001,0);
             INSERT INTO reminders VALUES ('r-2','legacy-2','旧提醒二','at',2,70000,70000,0);",
        );

        let first = run_all_at(&paths);
        assert_eq!(first["ok"], true, "首次迁移必须成功: {first}");
        let first_states: Vec<&str> = first["stores"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["state"].as_str().unwrap())
            .collect();
        assert_eq!(
            first_states,
            ["migrated", "migrated", "migrated", "migrated", "migrated"],
            "旧库五张表都应报 migrated: {first}"
        );
        let first_rows = first["rows"].clone();
        let first_sum = first["checksum"].as_str().unwrap().to_string();
        println!(
            "MIGRATION_RUN1 states={first_states:?} rows={first_rows} checksum={first_sum}"
        );
        assert_eq!(first_rows["sessions"], 2);
        assert_eq!(first_rows["long_term"], 2);
        assert_eq!(first_rows["short_term"], 2);
        assert_eq!(first_rows["experience"], 2);
        assert_eq!(first_rows["schedule"], 2);

        // 第二次：全部 skipped，行数与校验和逐字相同（无实质改动）。
        let second = run_all_at(&paths);
        let second_states: Vec<&str> = second["stores"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["state"].as_str().unwrap())
            .collect();
        assert_eq!(
            second_states,
            ["skipped", "skipped", "skipped", "skipped", "skipped"],
            "第二次必须是纯跳过: {second}"
        );
        println!(
            "MIGRATION_RUN2 states={second_states:?} rows={} checksum={}",
            second["rows"], second["checksum"]
        );
        assert_eq!(second["rows"], first_rows, "行数不得因迁移而变化");
        assert_eq!(
            second["checksum"], first_sum,
            "表结构+行数校验和必须与第一次相同"
        );

        // 迁移后旧数据仍在（没有清库、没有硬塞给默认 bot）。
        let conn = Connection::open(&paths.sessions).unwrap();
        let null_owner: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE agent_id IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(null_owner, 2, "旧会话必须保持 agent_id = NULL");
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 2, "旧会话一条不许丢");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 只读报告：旧库报 pending，迁移后报 already_present；报告本身不落任何 DDL。
    #[test]
    fn report_is_read_only_and_reflects_state() {
        let dir = std::env::temp_dir().join(format!(
            "mgt_bot_report_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = MigrationPaths::from_data_dir(&dir);
        seed_legacy(
            &paths.sessions,
            "CREATE TABLE sessions (
                session_id TEXT PRIMARY KEY, summary TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'Ready', message_count INTEGER DEFAULT 0,
                tokens_used INTEGER DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );",
        );

        let before = report_at(&paths);
        assert_eq!(before["pending"], 1, "仅 sessions 存在且缺列: {before}");
        let sessions_state = &before["stores"][0]["state"];
        assert_eq!(sessions_state, "pending_migration");
        // 只读报告不得给旧库补列。
        let present = {
            let conn = Connection::open(&paths.sessions).unwrap();
            column_present(&conn, "sessions", "agent_id").unwrap()
        };
        assert!(!present, "report() 只读，不得执行 DDL");

        run_all_at(&paths);
        let after = report_at(&paths);
        assert_eq!(after["pending"], 0, "迁移后不应再有 pending: {after}");
        assert_eq!(after["stores"][0]["state"], "already_present");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 报告不仅看列是否存在，还要曝光既有的「会话键 = A、agent_id = B」错位归属。
    #[test]
    fn report_counts_session_key_owner_conflicts() {
        let dir = std::env::temp_dir().join(format!(
            "mgt_bot_conflict_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = MigrationPaths::from_data_dir(&dir);
        run_all_at(&paths);
        let conn = Connection::open(&paths.sessions).unwrap();
        for (session, owner) in [
            ("agent:bot-a:webchat:ok", "bot-a"),
            ("agent:bot-a:webchat:bad", "bot-b"),
            ("plain-legacy-explicit", "bot-b"),
        ] {
            conn.execute(
                "INSERT INTO sessions
                    (session_id, summary, state, message_count, tokens_used, created_at, updated_at, agent_id)
                 VALUES (?1, '归属测试', 'idle', 0, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', ?2)",
                rusqlite::params![session, owner],
            )
            .unwrap();
        }

        let report = report_at(&paths);
        assert_eq!(
            report["ownership_conflicts"].as_u64(),
            Some(1),
            "只有 agent 键与登记 owner 不一致的行才算冲突: {report}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
