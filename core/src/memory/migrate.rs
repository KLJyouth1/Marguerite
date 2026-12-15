//! 旧记忆库 → `memory.db` 的**渐进迁移**（工单 #27a · 设计册 ③.4 的 M0–M5）
//!
//! # 六步的分工
//!
//! | 步 | 名称 | 写什么 | 怎么退 |
//! |---|---|---|---|
//! | M0 | 预检 | 什么都不写（只读统计） | 不需要退 |
//! | M1 | 建新库 | `memory.db` 幂等建表 + `meta.schema_version` | 删文件即回退 |
//! | M2 | 影子导入 | 旧表/旧 JSON → `memory`（带 `legacy_table/legacy_id` 回链） | 按回链删除导入行 |
//! | M3 | 索引重建 | jieba FTS5 回填 + trigram + 向量批嵌入 | 清空索引副本，重跑即可 |
//! | M4 | 灰度切读 | 只写灰度配置（默认关），读路径按 `hash(session)%100` 分桶 | 关 flag 即回退 |
//! | M5 | 观察期与停写 | 记录双写窗口起点；**旧表转只读由人工确认后才做** | 撤掉窗口标记 |
//!
//! # 三条硬约束（写在这里而不是注释里）
//!
//! 1. **禁 DROP 旧表**：所有删除动作都过 [`crate::persistence::migrations::drop_owned_table`]，
//!    它对 [`LEGACY_TABLES`](crate::persistence::migrations::LEGACY_TABLES) 直接报错。
//! 2. **任一步失败不留半成品**：失败点、原因、行数快照写进
//!    `<data_dir>/memory/migration_failed.json`（设计册 ③.4 的失败处理契约），
//!    并且**迁移序列当场停止**（见 `persistence::migrations::apply`）。
//! 3. **绝不静默丢数据**：M2 的差集必须逐条给出理由（空正文 / 已导入 / 读不出），
//!    读不出的旧库记 `error` 而不是跳过。

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::memory::importance::ImportanceSrc;
use crate::memory::memstore::{self, ImportSlot, NewMemory};
use crate::memory::schema;
use crate::memory::segment;
use crate::memory::vector;
use crate::persistence::migrations;

/// 五个旧记忆源的位置（测试可注入临时目录）。
#[derive(Debug, Clone)]
pub struct LegacyPaths {
    pub long_term: PathBuf,
    pub experience: PathBuf,
    /// `user.json` / `feedback.json` / `auto.json` 的目录（`memory/recall.rs:237-243`）。
    pub recall_dir: PathBuf,
    /// `cross_project_facts.jsonl`（`memory/writeback.rs:17-22`）。
    pub cross_project: PathBuf,
}

impl LegacyPaths {
    /// 生产路径：与各台账的真实入口一致（`Config::data_dir()` / `Config::config_dir()`）。
    pub fn default_paths() -> Self {
        let data = crate::persistence::config::Config::data_dir();
        let config = crate::persistence::config::Config::config_dir();
        Self {
            long_term: data.join("marguerite_ltm_gw.db"),
            experience: data.join("marguerite_experience.db"),
            recall_dir: data.join("memory"),
            cross_project: config
                .join("memory")
                .join(crate::memory::writeback::FACT_FILE),
        }
    }

    /// 全部落在同一个目录（集成测试与临时库勘察用）。
    pub fn from_data_dir(dir: &Path) -> Self {
        Self {
            long_term: dir.join("marguerite_ltm_gw.db"),
            experience: dir.join("marguerite_experience.db"),
            recall_dir: dir.join("memory"),
            cross_project: dir.join("memory").join(crate::memory::writeback::FACT_FILE),
        }
    }

    /// M2 实际会读的四个源（`tiered_memory` 刻意**不并入**，见 ADR 候选 2）。
    pub fn all(&self) -> Vec<(&'static str, PathBuf)> {
        vec![
            ("marguerite_ltm_gw.db", self.long_term.clone()),
            ("marguerite_experience.db", self.experience.clone()),
            ("recall/user.json", self.recall_dir.join("user.json")),
            (
                "recall/feedback.json",
                self.recall_dir.join("feedback.json"),
            ),
            ("recall/auto.json", self.recall_dir.join("auto.json")),
            ("cross_project_facts.jsonl", self.cross_project.clone()),
        ]
    }
}

/// 一个旧库的只读统计（M0）。
#[derive(Debug, Clone, Serialize)]
pub struct StoreStat {
    pub name: String,
    pub path: String,
    pub present: bool,
    /// 表/文件读得出行数 = true。
    pub readable: bool,
    pub rows_total: i64,
    pub rows_active: i64,
    /// `sqlite_master` 里的建表 SQL 前缀（schema 指纹；文件类给字节数）。
    pub fingerprint: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PreflightReport {
    pub stores: Vec<StoreStat>,
    /// 任一行数读取失败 → 整个迁移**拒绝启动**（设计册 M0 断言）。
    pub ok: bool,
    pub refused_reason: Option<String>,
}

/// M0：只读预检。不建表、不写文件、不碰旧库的写锁。
pub fn preflight(paths: &LegacyPaths) -> PreflightReport {
    let mut stores = Vec::new();
    let mut refused: Option<String> = None;
    for (name, path) in paths.all() {
        let stat = stat_of(name, &path);
        if let Some(err) = &stat.error {
            refused.get_or_insert_with(|| format!("{name}: {err}"));
        }
        stores.push(stat);
    }
    PreflightReport {
        ok: refused.is_none(),
        refused_reason: refused,
        stores,
    }
}

fn stat_of(name: &str, path: &Path) -> StoreStat {
    let present = path.exists();
    if !present {
        return StoreStat {
            name: name.to_string(),
            path: path.display().to_string(),
            present: false,
            readable: true,
            rows_total: 0,
            rows_active: 0,
            fingerprint: String::new(),
            error: None,
        };
    }
    let is_db = name.ends_with(".db");
    if is_db {
        match Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            Ok(conn) => {
                let table = if name.contains("ltm") {
                    "long_term_memory"
                } else {
                    "experience_ledger"
                };
                let ddl: Option<String> = conn
                    .query_row(
                        "SELECT sql FROM sqlite_master WHERE name = ?1",
                        [table],
                        |r| r.get::<_, Option<String>>(0),
                    )
                    .ok()
                    .flatten();
                let Some(ddl) = ddl else {
                    return StoreStat {
                        name: name.to_string(),
                        path: path.display().to_string(),
                        present: true,
                        readable: false,
                        rows_total: 0,
                        rows_active: 0,
                        fingerprint: String::new(),
                        error: Some(format!("表 {table} 不存在（旧库结构不认识，不敢猜）")),
                    };
                };
                let total = count(&conn, &format!("SELECT COUNT(*) FROM {table}"));
                let active_sql = match table {
                    "experience_ledger" => {
                        format!("SELECT COUNT(*) FROM {table} WHERE deleted_at IS NULL")
                    }
                    _ => format!("SELECT COUNT(*) FROM {table}"),
                };
                let active = count(&conn, &active_sql);
                StoreStat {
                    name: name.to_string(),
                    path: path.display().to_string(),
                    present: true,
                    readable: total >= 0,
                    rows_total: total.max(0),
                    rows_active: active.max(0),
                    fingerprint: ddl.chars().take(160).collect(),
                    error: if total < 0 {
                        Some(format!("读行数失败: {total}"))
                    } else {
                        None
                    },
                }
            }
            Err(e) => StoreStat {
                name: name.to_string(),
                path: path.display().to_string(),
                present: true,
                readable: false,
                rows_total: 0,
                rows_active: 0,
                fingerprint: String::new(),
                error: Some(format!("打不开（只读）: {e}")),
            },
        }
    } else if name.ends_with(".jsonl") {
        match std::fs::read_to_string(path) {
            Ok(raw) => StoreStat {
                name: name.to_string(),
                path: path.display().to_string(),
                present: true,
                readable: true,
                rows_total: raw.lines().filter(|l| !l.trim().is_empty()).count() as i64,
                rows_active: raw
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .filter(|l| !l.contains("\"superseded_by\":"))
                    .count() as i64,
                fingerprint: format!("bytes={}", raw.len()),
                error: None,
            },
            Err(e) => StoreStat {
                name: name.to_string(),
                path: path.display().to_string(),
                present: true,
                readable: false,
                rows_total: 0,
                rows_active: 0,
                fingerprint: String::new(),
                error: Some(format!("读不出: {e}")),
            },
        }
    } else {
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let entries = serde_json::from_str::<Value>(&raw)
                    .ok()
                    .and_then(|v| v.as_object().map(|o| o.len() as i64));
                match entries {
                    Some(n) => StoreStat {
                        name: name.to_string(),
                        path: path.display().to_string(),
                        present: true,
                        readable: true,
                        rows_total: n,
                        rows_active: n,
                        fingerprint: format!("bytes={}", raw.len()),
                        error: None,
                    },
                    None => StoreStat {
                        name: name.to_string(),
                        path: path.display().to_string(),
                        present: true,
                        readable: false,
                        rows_total: 0,
                        rows_active: 0,
                        fingerprint: String::new(),
                        error: Some(
                            "JSON 解析失败或不是对象（不当作空处理，那等于丢数据）".to_string(),
                        ),
                    },
                }
            }
            Err(e) => StoreStat {
                name: name.to_string(),
                path: path.display().to_string(),
                present: true,
                readable: false,
                rows_total: 0,
                rows_active: 0,
                fingerprint: String::new(),
                error: Some(format!("读不出: {e}")),
            },
        }
    }
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0))
        .unwrap_or(-1)
}

/// 单个来源的导入对账。
#[derive(Debug, Clone, Serialize)]
pub struct SourceImport {
    pub source: String,
    pub legacy_rows: i64,
    pub legacy_active: i64,
    pub imported: usize,
    pub already_present: usize,
    pub skipped_empty: usize,
    /// `legacy_active - imported`，必须逐条能归类到下面两个计数之一。
    pub diff: i64,
    pub diff_explained: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportReport {
    pub sources: Vec<SourceImport>,
    pub total_imported: usize,
    pub pointers_resolved: usize,
    pub elapsed_ms: u64,
}

/// M2：影子导入。
///
/// 每个来源单独成段，任何一段失败只标该段的 `error`（**不回滚已导入的部分**——
/// 重跑幂等，且旧表从未被改动，这是「可回滚」的真正含义）。
pub fn shadow_import(
    conn: &Connection,
    paths: &LegacyPaths,
    now: i64,
) -> Result<ImportReport, String> {
    let started = std::time::Instant::now();
    let pre = preflight(paths);
    if !pre.ok {
        // 设计册 M0 断言：任一行数读取失败 → 整个迁移拒绝启动，不留半成品。
        write_failure(
            conn,
            "M0",
            pre.refused_reason.as_deref().unwrap_or("预检失败"),
            &serde_json::to_value(&pre).unwrap_or(Value::Null),
        )?;
        return Err(format!(
            "M0 预检未通过，迁移拒绝启动：{}",
            pre.refused_reason.unwrap_or_default()
        ));
    }
    let mut report = ImportReport::default();
    report
        .sources
        .push(import_long_term(conn, &paths.long_term, now)?);
    report
        .sources
        .push(import_experience(conn, &paths.experience, now)?);
    for file in ["user.json", "feedback.json", "auto.json"] {
        report.sources.push(import_recall_json(
            conn,
            &paths.recall_dir.join(file),
            file,
            now,
        )?);
    }
    report
        .sources
        .push(import_cross_project(conn, &paths.cross_project, now)?);
    report.pointers_resolved = memstore::resolve_legacy_pointers(conn, now)?;
    for s in report.sources.iter_mut() {
        s.diff = s.legacy_active - s.imported as i64 - s.already_present as i64;
        // 差集能被 skipped_empty 解释完 = 可核对；否则就是真实缺口，必须显式不达标。
        s.diff_explained = s.diff <= 0 || s.diff as usize <= s.skipped_empty;
        report.total_imported += s.imported;
    }
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    let detail = serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string());
    memstore::ledger(
        conn,
        now,
        "migrate.import",
        "memory.db",
        "M2 影子导入完成",
        &detail,
    )?;
    tracing::info!(
        imported = report.total_imported,
        sources = report.sources.len(),
        elapsed_ms = report.elapsed_ms,
        "记忆迁移 M2：影子导入完成（旧表未改动）"
    );
    Ok(report)
}

fn new_req(kind: &str, text: String, table: &str, legacy_id: String) -> NewMemory {
    NewMemory {
        kind: kind.to_string(),
        text,
        importance: Some(0.5),
        importance_src: ImportanceSrc::Rule,
        confidence: Some(0.6),
        provenance: format!("imported:{table}"),
        legacy: Some((table.to_string(), legacy_id)),
        // 导入不受 L0 门管辖（旧库里已有的内容一律原样搬运）
        force: true,
        ..Default::default()
    }
}

fn rfc3339_to_ms(raw: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|d| d.timestamp_millis())
}

fn record(slot: ImportSlot, s: &mut SourceImport) {
    match slot {
        ImportSlot::Imported(_) => s.imported += 1,
        ImportSlot::Existing(_) => s.already_present += 1,
        ImportSlot::SkippedEmpty => s.skipped_empty += 1,
    }
}

fn blank_source(name: &str) -> SourceImport {
    SourceImport {
        source: name.to_string(),
        legacy_rows: 0,
        legacy_active: 0,
        imported: 0,
        already_present: 0,
        skipped_empty: 0,
        diff: 0,
        diff_explained: true,
        error: None,
    }
}

fn import_long_term(conn: &Connection, path: &Path, now: i64) -> Result<SourceImport, String> {
    let mut s = blank_source("long_term_memory");
    if !path.exists() {
        return Ok(s);
    }
    let db = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("只读打开长期记忆库失败: {e}"))?;
    let mut stmt = db
        .prepare("SELECT id, content, meta, timestamp, agent_id FROM long_term_memory ORDER BY id")
        .map_err(|e| format!("读 long_term_memory 失败: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
    s.legacy_rows = rows.len() as i64;
    s.legacy_active = rows.len() as i64;
    for (id, content, meta, ts, agent) in rows {
        let mut req = new_req("fact", content, "long_term_memory", id.to_string());
        req.agent_id = agent;
        req.created_at_hint = rfc3339_to_ms(&ts);
        if !meta.trim().is_empty() {
            req.meta_patch = Some(format!("\"legacy_meta\":{}", json!(meta)));
        }
        record(memstore::import_at(conn, &req, now)?, &mut s);
    }
    Ok(s)
}

fn import_experience(conn: &Connection, path: &Path, now: i64) -> Result<SourceImport, String> {
    let mut s = blank_source("experience_ledger");
    if !path.exists() {
        return Ok(s);
    }
    let db = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("只读打开经验台账失败: {e}"))?;
    // 旧 kind 三型（pitfall/decision/pattern）**映射进 lesson**，子类型进 meta.expert_kind
    // （设计册 ③.2 kind 行：避免第二次分裂 kind 轴）。
    let mut stmt = db
        .prepare(
            "SELECT id, kind, title, body, tags, signature, validated, confidence, session_key,
                    created_at, deleted_at, agent_id
             FROM experience_ledger ORDER BY id",
        )
        .map_err(|e| format!("读 experience_ledger 失败: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                r.get::<_, i64>(6)?,
                r.get::<_, f64>(7)?,
                r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                r.get::<_, String>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<String>>(11)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
    s.legacy_rows = rows.len() as i64;
    s.legacy_active = rows.iter().filter(|r| r.10.is_none()).count() as i64;
    for (
        id,
        expert_kind,
        title,
        body,
        tags,
        signature,
        validated,
        confidence,
        session_key,
        created,
        deleted,
        agent,
    ) in rows
    {
        let text = if title.trim().is_empty() {
            body
        } else {
            format!("{title}\n{body}")
        };
        let mut req = new_req("lesson", text, "experience_ledger", id.to_string());
        req.kind = "lesson".to_string();
        req.tier = Some("permanent".to_string());
        req.confidence = Some(confidence.clamp(0.0, 1.0));
        req.session_key = session_key;
        req.agent_id = agent;
        req.dedup_key = (!signature.trim().is_empty()).then(|| signature.clone());
        req.importance_src = ImportanceSrc::Rule;
        req.created_at_hint = rfc3339_to_ms(&created);
        req.deleted_at = deleted
            .as_deref()
            .and_then(rfc3339_to_ms)
            .or(deleted.as_deref().map(|_| now));
        let mut patch = format!(
            "\"expert_kind\":{},\"validated\":{},\"tags\":{}",
            json!(expert_kind),
            validated != 0,
            json!(tags)
        );
        if req.deleted_at.is_some() {
            patch.push_str(",\"legacy_deleted\":true");
        }
        req.meta_patch = Some(patch);
        record(memstore::import_at(conn, &req, now)?, &mut s);
    }
    Ok(s)
}

/// `memory/recall.rs` 的三个 JSON KV 文件 → `kind='profile'`（ADR 候选 2）。
fn import_recall_json(
    conn: &Connection,
    path: &Path,
    file: &str,
    now: i64,
) -> Result<SourceImport, String> {
    let mut s = blank_source(&format!("recall/{file}"));
    if !path.exists() {
        return Ok(s);
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读 {file} 失败: {e}"))?;
    let mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(now);
    let map: Value =
        serde_json::from_str(&raw).map_err(|e| format!("{file} 解析失败（不当作空处理）: {e}"))?;
    let Some(obj) = map.as_object() else {
        return Err(format!("{file} 不是 JSON 对象，拒绝猜测结构"));
    };
    s.legacy_rows = obj.len() as i64;
    s.legacy_active = obj.len() as i64;
    for (key, value) in obj {
        let text = match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let legacy_id = format!("{file}#{key}");
        let mut req = new_req("profile", text, "recall_json", legacy_id);
        // 文件路径写进 source_ids（设计册 M2：**指针不是副本**，原文件保留只读一个版本周期）
        req.source_ids =
            vec![json!({"t": "file", "path": path.display().to_string(), "mtime_ms": mtime})];
        req.dedup_key = Some(format!("recall.{file}.{key}"));
        record(memstore::import_at(conn, &req, now)?, &mut s);
    }
    Ok(s)
}

/// `cross_project_facts.jsonl` → `kind='fact'`；`superseded_by` 走两趟翻译。
fn import_cross_project(conn: &Connection, path: &Path, now: i64) -> Result<SourceImport, String> {
    let mut s = blank_source("cross_project_facts.jsonl");
    if !path.exists() {
        return Ok(s);
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读跨项目事实库失败: {e}"))?;
    let mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(now);
    let lines: Vec<Value> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    if lines.is_empty() && !raw.trim().is_empty() {
        return Err("cross_project_facts.jsonl 一行都解析不出来（不当作空文件跳过）".to_string());
    }
    s.legacy_rows = lines.len() as i64;
    s.legacy_active = lines
        .iter()
        .filter(|l| l.get("superseded_by").is_none())
        .count() as i64;
    for line in &lines {
        let Some(id) = line.get("id").and_then(Value::as_i64) else {
            s.skipped_empty += 1;
            continue;
        };
        let text = line
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut req = new_req("fact", text, "cross_project_facts", id.to_string());
        req.importance = line
            .get("importance")
            .and_then(Value::as_f64)
            .map(|v| v.clamp(0.0, 1.0));
        req.valid_at = line.get("created_at_ms").and_then(Value::as_i64);
        req.dedup_key = line.get("key").and_then(Value::as_str).map(str::to_string);
        req.source_ids =
            vec![json!({"t": "file", "path": path.display().to_string(), "mtime_ms": mtime})];
        let mut patch = json!({
            "legacy_tier": line.get("tier").and_then(Value::as_str).unwrap_or(""),
            "legacy_source": line.get("source").and_then(Value::as_str).unwrap_or(""),
            "project": line.get("project").and_then(Value::as_str).unwrap_or(""),
        })
        .to_string();
        patch = patch[1..patch.len() - 1].to_string();
        req.meta_patch = Some(patch);
        if let Some(sb) = line.get("superseded_by").and_then(Value::as_i64) {
            req.legacy_superseded_by = Some(format!("cross_project_facts#{sb}"));
        }
        record(memstore::import_at(conn, &req, now)?, &mut s);
    }
    Ok(s)
}

// ── M3：索引重建 ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct IndexRebuildReport {
    pub rows: i64,
    pub fts_rows: i64,
    pub trigram_rows: i64,
    pub vector_rows: i64,
    pub segmenter: String,
    pub vector_state: String,
    pub vector_embedded: usize,
    pub vector_failed: usize,
    /// 分词口径是否与库中记录不一致（true = 这次就是在换代）。
    pub tokenizer_was_stale: bool,
    /// 中文是否真的被切开（**不再是整句成单 token**，设计册 27-A 验收项）。
    pub chinese_tokenization_ok: bool,
    /// ≥20 条中文样例查询的新旧命中差集是否可解释。
    pub probe_queries: usize,
    pub probe_hits: usize,
}

/// M3：回填索引。
///
/// ⚠️ `'rebuild'` **造不出分词结果**——它只会照抄内容表的列值。口径换代必须由 Rust 侧
/// 逐行重算 `seg_text`（现成教训：`memory/short_term.rs:669-673`）。本函数就是这么做的。
pub fn rebuild_indexes(conn: &Connection, now: i64) -> Result<IndexRebuildReport, String> {
    let started = std::time::Instant::now();
    let tokenizer_was_stale =
        schema_meta(conn, "segment_version").as_deref() != Some(segment::segmenter_version());
    // 清空副本再逐行重算：增量补会漏掉「词元变了但文本没变」的行，那正是换代的全部意义。
    conn.execute("DELETE FROM memory_fts", [])
        .map_err(|e| e.to_string())?;
    if schema::object_exists(conn, "memory_trig")? {
        conn.execute("DELETE FROM memory_trig", [])
            .map_err(|e| e.to_string())?;
    }
    let rows: Vec<(i64, String, String, String)> = {
        let mut stmt = conn
            .prepare("SELECT id, text, keywords, kind FROM memory ORDER BY id")
            .map_err(|e| e.to_string())?;
        let it = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|e| e.to_string())?;
        it.filter_map(|x| x.ok()).collect()
    };
    let tombstoned = id_set(conn, "SELECT id FROM memory WHERE deleted_at IS NOT NULL")?;
    let mut fts_written = 0i64;
    let mut trig_written = 0i64;
    {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        for (id, text, keywords, kind) in &rows {
            if tombstoned.contains(id) {
                continue; // tombstone 不留索引僵尸（⑥.4 C4）
            }
            let seg = if keywords.trim().is_empty() {
                segment::segment(text)
            } else {
                format!("{} {}", segment::segment(text), keywords.trim())
            };
            tx.execute(
                "INSERT INTO memory_fts(memory_id, kind, seg_text) VALUES (?1,?2,?3)",
                rusqlite::params![id, kind, seg],
            )
            .map_err(|e| format!("回填 memory_fts 失败: {e}"))?;
            fts_written += 1;
            if schema::object_exists(&tx, "memory_trig")? {
                tx.execute(
                    "INSERT INTO memory_trig(memory_id, text) VALUES (?1,?2)",
                    rusqlite::params![id, text],
                )
                .map_err(|e| format!("回填 memory_trig 失败: {e}"))?;
                trig_written += 1;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    // 向量批嵌入（换模型/首次建库都从这里过）
    let vec = vector::rebuild_vectors(conn, None, &|| false)?;
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('segment_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [segment::segmenter_version()],
    )
    .map_err(|e| e.to_string())?;
    let probe = probe_chinese_queries(conn);
    let report = IndexRebuildReport {
        rows: rows.len() as i64,
        fts_rows: fts_written,
        trigram_rows: trig_written,
        vector_rows: vector::count(conn),
        segmenter: segment::segmenter_version().to_string(),
        vector_state: vec.state.label().to_string(),
        vector_embedded: vec.embedded,
        vector_failed: vec.failed,
        tokenizer_was_stale,
        chinese_tokenization_ok: segment::sanity_check(),
        probe_queries: probe.0,
        probe_hits: probe.1,
    };
    // 内容台账只记**真的动过什么**：空库上一次重建写了 0 行，也记一条，
    // 等于让「被挡掉的写入不该污染台账」这类断言失去可核对性。
    // 迁移步自己的产物（含本行的完整报告）由 `migration_step.detail` 承载。
    if fts_written + trig_written + vec.embedded as i64 > 0 {
        memstore::ledger(
            conn,
            now,
            "migrate.index",
            "memory.db",
            "M3 索引重建（Rust 侧重算 seg_text）",
            &serde_json::to_string(&report).unwrap_or_default(),
        )?;
    }
    tracing::info!(
        rows = report.rows,
        fts = report.fts_rows,
        vec = report.vector_rows,
        state = %report.vector_state,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "记忆迁移 M3：索引重建完成"
    );
    Ok(report)
}

/// ≥20 条中文样例查询命中数（设计册 M3 的断言：新旧命中差值可解释）。
fn probe_chinese_queries(conn: &Connection) -> (usize, usize) {
    let probes = [
        "记忆",
        "分词",
        "检索",
        "向量",
        "失效",
        "取代",
        "画像",
        "经验",
        "教训",
        "会话",
        "数据库",
        "网关",
        "令牌",
        "缓存",
        "命中",
        "候选",
        "排序",
        "阈值",
        "迁移",
        "回滚",
        "索引",
        "证据",
    ];
    let mut hit = 0usize;
    for p in probes {
        let expr = match segment::build_match(p, segment::MatchMode::Or) {
            Some(e) => e,
            None => continue,
        };
        let ok = conn
            .query_row(
                "SELECT COUNT(*) FROM memory_fts WHERE memory_fts MATCH ?1",
                [expr],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
        if ok {
            hit += 1;
        }
    }
    (probes.len(), hit)
}

fn schema_meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

fn id_set(conn: &Connection, sql: &str) -> Result<std::collections::BTreeSet<i64>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(ids)
}

// ── M4：灰度切读（开关 + 稳定分桶 + 回退留痕）───────────────────

/// 灰度总开关（默认 **false**：新库建好、索引建好，但读路径仍走旧实现）。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_MEMORY_V2";
/// 灰度比例 0..=100（默认 0；flag 开了也要显式给比例）。
pub const GRAY_PCT_ENV: &str = "MARGUERITE_FEATURE_MEMORY_V2_PCT";
/// 双写观察期长度（天，默认 14 = 设计册「≥2 周」的下界）。
pub const DUAL_WRITE_DAYS_ENV: &str = "MARGUERITE_FEATURE_MEMORY_V2_DUAL_WRITE_DAYS";

/// FNV-1a → 0..100 的稳定分桶（同 `gateway/prompt_experiment.rs:80-92` 的口径；
/// 这里独立实现而不是引用网关：记忆层不应依赖网关模块，方向反过来才对）。
pub fn stable_bucket(session: &str) -> u8 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in session.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 100) as u8
}

fn env_flag_on(name: &str) -> bool {
    std::env::var(name)
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "on" | "yes"
            )
        })
        .unwrap_or(false)
}

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

/// 这个会话是否读新库。
pub fn v2_read_enabled(session_key: &str) -> bool {
    if !env_flag_on(FEATURE_ENV) {
        return false;
    }
    let pct = env_num(GRAY_PCT_ENV, 0).min(100) as u8;
    stable_bucket(session_key) < pct
}

/// 灰度决策的完整读数（供 `system.health` 与 #27d 的 RPC）。
#[derive(Debug, Clone, Serialize)]
pub struct GateStatus {
    pub flag_on: bool,
    pub pct: u8,
    pub bucket: u8,
    pub enabled_for_session: bool,
    pub dual_write_days: u64,
    /// 新库当前状态（读新库前必须知道它到底建好没有）。
    pub migration_head: u32,
    pub rows_active: i64,
}

pub fn gate_status(conn: &Connection, session_key: &str) -> GateStatus {
    GateStatus {
        flag_on: env_flag_on(FEATURE_ENV),
        pct: env_num(GRAY_PCT_ENV, 0).min(100) as u8,
        bucket: stable_bucket(session_key),
        enabled_for_session: v2_read_enabled(session_key),
        dual_write_days: env_num(DUAL_WRITE_DAYS_ENV, 14),
        migration_head: migrations::head(conn).unwrap_or(0),
        rows_active: count(conn, "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL AND invalid_at IS NULL AND superseded_by IS NULL").max(0),
    }
}

/// 新路径超时/异常 → **当场回退旧路径**，且回退原因必须落台账（设计册 M4：不得静默）。
pub fn record_fallback(
    conn: &Connection,
    session_key: &str,
    reason: &str,
    now: i64,
) -> Result<(), String> {
    memstore::ledger(
        conn,
        now,
        "gray.fallback",
        &format!("session:{session_key}"),
        reason,
        &gate_status(conn, session_key).to_value_string(),
    )
}

impl GateStatus {
    fn to_value_string(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

// ── 失败现场 ──────────────────────────────────────────────────

/// 写 `<data_dir>/memory/migration_failed.json`（设计册 ③.4 的失败处理契约）。
///
/// 原子写走 `persistence::write_json_atomic`：半截的失败报告等于没有失败报告。
pub fn write_failure(
    conn: &Connection,
    step: &str,
    reason: &str,
    detail: &Value,
) -> Result<(), String> {
    let payload = json!({
        "ok": false,
        "step": step,
        "reason": reason,
        "atMs": crate::cache::now_ms(),
        "snapshot": {
            "memoryRows": count(conn, "SELECT COUNT(*) FROM memory").max(0),
            "migrationHead": migrations::head(conn).unwrap_or(0),
            "segmenter": schema_meta(conn, "segment_version").unwrap_or_default(),
        },
        "detail": detail.clone(),
    });
    let path = failure_path();
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            // 连失败现场都放不下去（磁盘满/权限），也必须留下日志——
            // 「失败报告写不出去」本身是一次失败，不能静默。
            tracing::error!(error = %e, path = %dir.display(), "创建迁移失败现场目录失败");
        }
    }
    crate::persistence::write_json_atomic(
        &path,
        &serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
    .map_err(|e| format!("写 migration_failed.json 失败: {e}"))?;
    tracing::error!(step, reason, path = %path.display(), "记忆迁移失败现场已落盘");
    Ok(())
}

#[cfg(test)]
thread_local! {
    static FAILURE_PATH_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// 单测隔离钩子：让失败现场落到用例自己的临时目录（并行用例互不覆盖，
/// 也不再往用户真实数据目录写测试残留）。
#[cfg(test)]
pub(crate) fn set_failure_path_override(path: PathBuf) {
    FAILURE_PATH_OVERRIDE.with(|slot| *slot.borrow_mut() = Some(path));
}

pub fn failure_path() -> PathBuf {
    #[cfg(test)]
    if let Some(path) = FAILURE_PATH_OVERRIDE.with(|slot| slot.borrow().clone()) {
        return path;
    }
    default_db_dir().join("migration_failed.json")
}

/// `<data_dir>/memory/`（新库与它的侧文件的家）。
pub fn default_db_dir() -> PathBuf {
    memstore::default_db_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("memory"))
}

// ── 迁移步（给 `persistence::migrations` 注册）─────────────────

/// M1：建新库。
pub fn step_m1_schema(conn: &Connection, now: i64) -> Result<String, String> {
    let st = schema::ensure_memory_schema(conn, now)?;
    Ok(st.summary())
}

/// M1 回滚：删掉本域自建对象（**旧表一个都不碰**）。
pub fn step_m1_rollback(conn: &Connection, _now: i64) -> Result<String, String> {
    let mut dropped = Vec::new();
    for t in [
        "memory_fts",
        "memory_trig",
        schema::VEC_TABLE,
        "memory_link",
        "memory_version",
        "memory_ledger",
        "embedding_registry",
        "retrieval_weights",
        "memory",
        "meta",
    ] {
        if migrations::drop_owned_table(conn, t)? {
            dropped.push(t);
        }
    }
    Ok(format!("dropped {}", dropped.join(",")))
}

/// M2：影子导入（先跑 M0 预检，不通过就整步失败）。
pub fn step_m2_import(conn: &Connection, now: i64) -> Result<String, String> {
    let report = shadow_import(conn, &LegacyPaths::default_paths(), now)?;
    let unexplained: Vec<String> = report
        .sources
        .iter()
        .filter(|s| !s.diff_explained || s.error.is_some())
        .map(|s| format!("{}:diff={}", s.source, s.diff))
        .collect();
    if !unexplained.is_empty() {
        write_failure(
            conn,
            "M2",
            "差集无法逐条解释",
            &serde_json::to_value(&report).unwrap_or(Value::Null),
        )?;
        return Err(format!("M2 行数对账不通过: {}", unexplained.join("; ")));
    }
    Ok(format!(
        "imported={} in {}ms, pointers={}",
        report.total_imported, report.elapsed_ms, report.pointers_resolved
    ))
}

/// M2 回滚：只删「有旧库回链」的行 + 它们的索引副本；用户新写的记忆一行不动。
///
/// 旧表在 M2 里**只被读过**，所以回滚不需要重建任何东西——这正是
/// 「影子导入 + 回链」比「原地改造」好在哪儿：退得回去，且退得起。
pub fn step_m2_rollback(conn: &Connection, now: i64) -> Result<String, String> {
    let ids: Vec<i64> = {
        let mut stmt = conn
            .prepare("SELECT id FROM memory WHERE legacy_table IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let it = stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        it.filter_map(|x| x.ok()).collect()
    };
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for id in &ids {
        memstore::remove_index_rows(&tx, *id)?;
    }
    let deleted = tx
        .execute("DELETE FROM memory WHERE legacy_table IS NOT NULL", [])
        .map_err(|e| e.to_string())?;
    // 导入期间建起的取代链也一并撤掉（它们只连接导入行，不留悬空边）。
    tx.execute(
        "DELETE FROM memory_link WHERE src NOT IN (SELECT id FROM memory) OR dst NOT IN (SELECT id FROM memory)",
        [],
    )
    .map_err(|e| e.to_string())?;
    memstore::ledger(
        &tx,
        now,
        "migrate.rollback",
        "memory.db",
        "M2 影子导入回滚（旧表从未被改动）",
        &json!({ "deleted": deleted }).to_string(),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(format!("deleted {deleted} imported rows"))
}

/// M3：索引重建。
pub fn step_m3_indexes(conn: &Connection, now: i64) -> Result<String, String> {
    let r = rebuild_indexes(conn, now)?;
    if !r.chinese_tokenization_ok {
        write_failure(
            conn,
            "M3",
            "分词自检失败（中文仍可能整句成单 token）",
            &serde_json::to_value(&r).unwrap_or(Value::Null),
        )?;
        return Err("M3 自检：jieba 分词未生效".to_string());
    }
    Ok(format!(
        "fts={} trig={} vec={} probes={}/{}",
        r.fts_rows, r.trigram_rows, r.vector_rows, r.probe_hits, r.probe_queries
    ))
}

/// M3 回滚：清空索引副本（重跑 M3 即可再来）。
pub fn step_m3_rollback(conn: &Connection, now: i64) -> Result<String, String> {
    conn.execute("DELETE FROM memory_fts", [])
        .map_err(|e| e.to_string())?;
    if schema::object_exists(conn, "memory_trig")? {
        conn.execute("DELETE FROM memory_trig", [])
            .map_err(|e| e.to_string())?;
    }
    vector::clear(conn)?;
    conn.execute(
        "DELETE FROM meta WHERE key IN ('segment_version','vector_model_id','vector_dim')",
        [],
    )
    .map_err(|e| e.to_string())?;
    memstore::ledger(
        conn,
        now,
        "migrate.rollback",
        "memory.db",
        "M3 索引回滚（内容行保留）",
        "{}",
    )
    .map(|_| "indexes cleared".to_string())
}

/// M4：登记灰度配置（**默认关**，且不改任何数据）。
pub fn step_m4_gate(conn: &Connection, _now: i64) -> Result<String, String> {
    for (k, v) in [
        ("gray_flag_env", FEATURE_ENV),
        ("gray_pct_env", GRAY_PCT_ENV),
        ("gray_pct_default", "0"),
        ("gray_bucket_fnv", "1"),
    ] {
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![k, v],
        )
        .map_err(|e| e.to_string())?;
    }
    // 灰度配置只是 4 行 `meta`，没碰任何记忆内容 → 记进版本化台账
    // （`migration_step.detail`），不占内容台账的名额。
    Ok("gray gate registered (off; meta=gray_flag_env,gray_pct_env,gray_pct_default,gray_bucket_fnv)".to_string())
}

pub fn step_m4_rollback(conn: &Connection, now: i64) -> Result<String, String> {
    conn.execute("DELETE FROM meta WHERE key IN ('gray_flag_env','gray_pct_env','gray_pct_default','gray_bucket_fnv')", [])
        .map_err(|e| e.to_string())?;
    memstore::ledger(
        conn,
        now,
        "migrate.rollback",
        "memory.db",
        "M4 灰度登记撤销",
        "{}",
    )
    .map(|_| "gate removed".to_string())
}

/// M5：开双写观察窗口（只写起点标记；**旧表转只读需要人工确认后再做**）。
pub fn step_m5_window(conn: &Connection, now: i64) -> Result<String, String> {
    let days = env_num(DUAL_WRITE_DAYS_ENV, 14);
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('dual_write_since', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [now.to_string()],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('dual_write_days', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [days.to_string()],
    )
    .map_err(|e| e.to_string())?;
    // 与 M4 同理：开窗口只是写了两行 `meta`，没动任何记忆内容 →
    // 记进版本化台账（`migration_step.detail`），不占内容台账的名额。
    Ok(format!("dual write window {days}d since {now}"))
}

pub fn step_m5_rollback(conn: &Connection, now: i64) -> Result<String, String> {
    conn.execute(
        "DELETE FROM meta WHERE key IN ('dual_write_since','dual_write_days')",
        [],
    )
    .map_err(|e| e.to_string())?;
    memstore::ledger(
        conn,
        now,
        "migrate.rollback",
        "memory.db",
        "M5 观察窗口撤销（旧表一直在写）",
        "{}",
    )
    .map(|_| "window removed".to_string())
}

/// 迁移状态总览（#27d 的 RPC 直接给这个结构）。
#[derive(Debug, Clone, Serialize)]
pub struct MigrationStatus {
    pub head: u32,
    pub steps: Vec<String>,
    pub schema_version: i64,
    pub gate: GateStatus,
    pub preflight: PreflightReport,
    pub failure_site: Option<Value>,
}

pub fn status(conn: &Connection, session_key: &str) -> Result<MigrationStatus, String> {
    let head = migrations::head(conn)?;
    let done = migrations::completed_seqs(conn)?;
    let steps = migrations::memory_steps()
        .iter()
        .map(|s| {
            format!(
                "{}:{}:{}",
                s.seq,
                s.phase,
                if done.contains(&s.seq) {
                    "done"
                } else {
                    "pending"
                }
            )
        })
        .collect();
    let failure_site = std::fs::read_to_string(failure_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    Ok(MigrationStatus {
        head,
        steps,
        schema_version: schema_meta(conn, schema::SCHEMA_VERSION_KEY)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        gate: gate_status(conn, session_key),
        preflight: preflight(&LegacyPaths::default_paths()),
        failure_site,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Connection {
        // 失败现场文件按用例隔离（并行用例曾互相覆盖出假红）。
        let dir =
            std::env::temp_dir().join(format!("mgt-migrate-failure-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).ok();
        set_failure_path_override(dir.join("migration_failed.json"));
        // M3 的行数对账把 `vec_memory` 也算进契约对象，注册必须早于开连接。
        crate::memory::vector::ensure_extension_registered();
        let c = Connection::open_in_memory().expect("in-memory");
        crate::memory::tune_connection(&c).expect("pragma");
        schema::ensure_memory_schema(&c, 1_000).expect("schema");
        c
    }

    fn fake_legacy(dir: &Path) -> LegacyPaths {
        let paths = LegacyPaths::from_data_dir(dir);
        // 长期记忆库
        let ltm = Connection::open(&paths.long_term).unwrap();
        ltm.execute_batch(
            "CREATE TABLE long_term_memory (id INTEGER PRIMARY KEY AUTOINCREMENT, content TEXT, meta TEXT, vector TEXT, timestamp TEXT, agent_id TEXT);",
        )
        .unwrap();
        for c in ["用户偏好深色主题", "项目数据库用 SQLite", "   "] {
            ltm.execute(
                "INSERT INTO long_term_memory (content, meta, vector, timestamp, agent_id) VALUES (?1,'s1','0.1,0.2','2026-11-08T10:00:00+00:00','bot-a')",
                [c],
            )
            .unwrap();
        }
        drop(ltm);
        // 经验台账
        let exp = Connection::open(&paths.experience).unwrap();
        exp.execute_batch(
            "CREATE TABLE experience_ledger (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, title TEXT, body TEXT, tags TEXT, signature TEXT, vector TEXT, validated INTEGER, created_at TEXT, source TEXT, actor TEXT, confidence REAL, status TEXT, session_key TEXT, deleted_at TEXT, repeat_count INTEGER, last_seen_at TEXT, agent_id TEXT);",
        )
        .unwrap();
        exp.execute(
            "INSERT INTO experience_ledger (kind,title,body,tags,signature,vector,validated,created_at,source,actor,confidence,status,session_key,deleted_at,repeat_count,agent_id)
             VALUES ('pitfall','网关令牌泄漏','不要把令牌写进日志','sec','sig-1','0.1',1,'2026-11-08T10:00:00+00:00','agent','',0.7,'validated','s1',NULL,2,'bot-a')",
            [],
        )
        .unwrap();
        exp.execute(
            "INSERT INTO experience_ledger (kind,title,body,tags,signature,vector,validated,created_at,source,actor,confidence,status,session_key,deleted_at,repeat_count,agent_id)
             VALUES ('decision','已删除的经验','正文','tags','sig-2','0.1',0,'2026-11-09T10:00:00+00:00','agent','',0.6,'draft','s1','2026-11-10T10:00:00+00:00',1,NULL)",
            [],
        )
        .unwrap();
        drop(exp);
        // recall 三 JSON
        std::fs::create_dir_all(&paths.recall_dir).unwrap();
        std::fs::write(
            paths.recall_dir.join("user.json"),
            serde_json::json!({"name": "小竹", "city": "杭州"}).to_string(),
        )
        .unwrap();
        std::fs::write(paths.recall_dir.join("feedback.json"), "{}").unwrap();
        // 跨项目事实库（含一条被取代的记录）
        std::fs::write(
            &paths.cross_project,
            concat!(
                "{\"id\":1,\"key\":\"db=sqlite\",\"project\":\"p\",\"source\":\"tiered\",\"text\":\"项目用 SQLite\",\"tier\":\"cross_project\",\"importance\":0.6,\"created_at_ms\":1700000000000,\"superseded_by\":2}\n",
                "{\"id\":2,\"key\":\"db=postgres\",\"project\":\"p\",\"source\":\"tiered\",\"text\":\"项目改用 Postgres\",\"tier\":\"cross_project\",\"importance\":0.7,\"created_at_ms\":1700100000000}\n",
            ),
        )
        .unwrap();
        paths
    }

    fn tempdir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "marg_migrate_{tag}_{}_{line}",
            std::process::id(),
            line = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_micros())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn preflight_counts_every_legacy_store_read_only() {
        let dir = tempdir("pre");
        let paths = fake_legacy(&dir);
        let report = preflight(&paths);
        assert!(report.ok, "{:?}", report.refused_reason);
        let ltm = report
            .stores
            .iter()
            .find(|s| s.name.contains("ltm"))
            .unwrap();
        assert_eq!((ltm.rows_total, ltm.rows_active), (3, 3));
        let exp = report
            .stores
            .iter()
            .find(|s| s.name.contains("experience"))
            .unwrap();
        assert_eq!(
            (exp.rows_total, exp.rows_active),
            (2, 1),
            "deleted_at 行不算活跃"
        );
        let user = report
            .stores
            .iter()
            .find(|s| s.name == "recall/user.json")
            .unwrap();
        assert_eq!(user.rows_total, 2);
        let jsonl = report
            .stores
            .iter()
            .find(|s| s.name.contains("jsonl"))
            .unwrap();
        assert_eq!((jsonl.rows_total, jsonl.rows_active), (2, 1));
        // 旧库一个字节都没变（只读）
        let ltm_check = Connection::open(&paths.long_term).unwrap();
        let n: i64 = ltm_check
            .query_row("SELECT COUNT(*) FROM long_term_memory", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn preflight_refuses_to_start_on_an_unreadable_store() {
        // 设计册 M0：任一行数读取失败 → 整个迁移拒绝启动，不留半成品
        let dir = tempdir("refuse");
        let paths = LegacyPaths::from_data_dir(&dir);
        std::fs::create_dir_all(&paths.recall_dir).unwrap();
        std::fs::write(paths.recall_dir.join("user.json"), b"{ not json").unwrap();
        let report = preflight(&paths);
        assert!(!report.ok, "{:?}", report);
        let c = store();
        let err = shadow_import(&c, &paths, 2_000).expect_err("必须拒绝启动");
        assert!(err.contains("预检"), "{err}");
        // 且没有留下半导入的行
        assert_eq!(count(&c, "SELECT COUNT(*) FROM memory"), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shadow_import_maps_each_legacy_shape_and_is_idempotent() {
        let dir = tempdir("imp");
        let paths = fake_legacy(&dir);
        let c = store();
        let report = shadow_import(&c, &paths, 3_000).expect("import");
        assert!(
            report.sources.iter().all(|s| s.error.is_none()),
            "{:?}",
            report.sources
        );
        // 2 条有效长期记忆（第 3 条正文空白）+ 2 条经验 + 2 条画像 + 2 条事实
        assert_eq!(report.total_imported, 8, "{:?}", report.sources);
        let by_kind = c
            .prepare("SELECT kind, COUNT(*) FROM memory GROUP BY kind ORDER BY kind")
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            by_kind,
            vec![
                ("fact".to_string(), 4),
                ("lesson".to_string(), 2),
                ("profile".to_string(), 2)
            ],
            "kind 映射必须按设计册（经验三型折进 lesson）"
        );
        // 经验子类型进 meta.expert_kind，不分裂 kind 轴
        let expert: String = c
            .query_row("SELECT COALESCE(json_extract(meta,'$.expert_kind'),'') FROM memory WHERE kind='lesson' LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(expert, "pitfall");
        // 导入行也进了 FTS 索引（M2 之后必须能被 M3 直接验证）。
        //
        // 原断言是 `>= 8`（= 导入行数），它与设计册冲突，故按文档改测：
        // - ③.4 M2 明令「`superseded_by`/`deleted_at` **原样搬运**」→ 旧库里那条已删经验
        //   以 tombstone 形态进新库（所以 total_imported = 8 是对的）；
        // - ⑥.4 C4 明令系统删除语义 = tombstone「**FTS/vec 行物理删**，索引不留僵尸」，
        //   且同文件 `tombstone_keeps_the_row_and_drops_the_index_rows` 与
        //   `index_integrity().fts_orphans` 都把这条钉成契约。
        // 两者合起来：8 行里有 1 行带 deleted_at → 可索引行数只有 7。若照 `>= 8` 修代码，
        // 等于把「用户已删的经验重新被词法路召回」钉成期望行为（静默复活已删数据）。
        let importable = count(&c, "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL");
        assert_eq!(importable, 7, "8 行导入里有一行是旧库 tombstone");
        assert_eq!(count(&c, "SELECT COUNT(*) FROM memory_fts"), importable);
        assert_eq!(
            count(
                &c,
                "SELECT COUNT(*) FROM memory_fts f JOIN memory m ON m.id = f.memory_id WHERE m.deleted_at IS NOT NULL"
            ),
            0,
            "tombstone 行不得进索引（⑥.4 C4）"
        );
        // 幂等重跑
        let again = shadow_import(&c, &paths, 4_000).unwrap();
        assert_eq!(again.total_imported, 0, "重跑不得重复导入");
        assert_eq!(count(&c, "SELECT COUNT(*) FROM memory"), 8);
        assert_eq!(
            count(&c, "SELECT COUNT(*) FROM memory_fts"),
            importable,
            "幂等重跑也不得重复写索引"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_imports_carry_file_pointers_not_copies() {
        let dir = tempdir("ptr");
        let paths = fake_legacy(&dir);
        let c = store();
        shadow_import(&c, &paths, 5_000).unwrap();
        let raw: String = c
            .query_row(
                "SELECT source_ids FROM memory WHERE dedup_key = 'recall.user.json.city'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v[0]["t"], "file");
        assert!(v[0]["path"].as_str().unwrap().contains("user.json"));
        assert!(v[0]["mtime_ms"].is_number());
        assert!(v[0].get("text").is_none(), "指针里不得带原文副本");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn supersede_pointers_are_translated_in_a_second_pass() {
        let dir = tempdir("sup");
        let paths = fake_legacy(&dir);
        let c = store();
        let report = shadow_import(&c, &paths, 6_000).unwrap();
        assert!(
            report.pointers_resolved >= 1,
            "{:?}",
            report.pointers_resolved
        );
        let row: Option<i64> = c
            .query_row(
                "SELECT superseded_by FROM memory WHERE legacy_table = 'cross_project_facts' AND legacy_id = '1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(row.is_some(), "旧库的取代链必须在翻译后接上");
        let target = row.unwrap();
        let target_legacy: String = c
            .query_row(
                "SELECT legacy_id FROM memory WHERE id = ?1",
                [target],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(target_legacy, "2", "必须指向真正的取代者");
        let links: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memory_link WHERE kind='supersedes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deleted_legacy_rows_keep_their_tombstone_and_are_not_searchable() {
        let dir = tempdir("del");
        let paths = fake_legacy(&dir);
        let c = store();
        shadow_import(&c, &paths, 7_000).unwrap();
        let (deleted, fts): (Option<i64>, i64) = c
            .query_row(
                "SELECT m.deleted_at, (SELECT COUNT(*) FROM memory_fts f WHERE f.memory_id = m.id)
                 FROM memory m WHERE m.legacy_table = 'experience_ledger' AND m.legacy_id = '2'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(deleted.is_some(), "旧库 deleted_at 必须原样搬运");
        assert_eq!(fts, 0, "tombstone 行不进索引（否则词法仍会命中已删条目）");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rebuild_indexes_recomputes_tokens_instead_of_copying_columns() {
        let c = store();
        // 先塞一行「旧口径」：seg_text 是整句未切分的（正是历史缺陷的形状）
        c.execute(
            "INSERT INTO memory (id, kind, text, keywords, created_at) VALUES (1,'fact','我的记忆库用的是本地分词','',1)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO memory_fts(memory_id, kind, seg_text) VALUES (1,'fact','我的记忆库用的是本地分词')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO meta (key,value) VALUES ('segment_version','stale-v0')",
            [],
        )
        .unwrap();
        let before = c
            .query_row(
                "SELECT COUNT(*) FROM memory_fts WHERE memory_fts MATCH '记忆'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(before, 0, "前置：未切词的整句在 FTS 里搜不到");
        let report = rebuild_indexes(&c, 8_000).unwrap();
        assert!(report.tokenizer_was_stale, "必须识别出口径换代");
        assert!(report.chinese_tokenization_ok);
        assert_eq!(report.fts_rows, 1);
        let after = c
            .query_row(
                "SELECT COUNT(*) FROM memory_fts WHERE memory_fts MATCH '记忆'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(after, 1, "M3 之后中文必须可检索");
        assert!(
            report.probe_queries >= 20,
            "样例查询集必须 ≥20 条（设计册 M3）"
        );
    }

    #[test]
    fn migration_steps_run_and_roll_back_in_order() {
        let c = store();
        // 手动执行步序列。刻意**不调 `step_m2_import`**：它按 `LegacyPaths::default_paths()`
        // 读的是真实用户数据目录——用例结果取决于本机攒了多少历史记忆，既慢又 flaky，
        // 失败时还会往用户目录写 migration_failed.json。M2 的可核对性由上面
        // `shadow_import_*` 三个用例用临时旧库证明；真库对账是下面的 `#[ignore]` 取证用例。
        step_m1_schema(&c, 1).unwrap();
        step_m3_indexes(&c, 3).unwrap();
        step_m4_gate(&c, 4).unwrap();
        step_m5_window(&c, 5).unwrap();
        assert!(schema::object_exists(&c, "memory").unwrap());
        assert!(schema::object_exists(&c, "memory_fts").unwrap());
        let removed = step_m2_rollback(&c, 6).unwrap();
        assert!(removed.starts_with("deleted"), "{removed}");
        step_m3_rollback(&c, 7).unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM memory_fts"), 0);
        assert!(count(&c, "SELECT COUNT(*) FROM memory") >= 0);
        step_m4_rollback(&c, 8).unwrap();
        step_m5_rollback(&c, 9).unwrap();
        assert_eq!(schema_meta(&c, "dual_write_since"), None);
        // 旧表保护仍然生效
        assert!(migrations::drop_owned_table(&c, "long_term_memory").is_err());
    }

    #[test]
    fn gray_gate_is_off_by_default_and_bucketing_is_stable() {
        let c = store();
        step_m1_schema(&c, 1).unwrap();
        step_m4_gate(&c, 2).unwrap();
        let st = gate_status(&c, "agent:main:webchat:xyz");
        assert!(!st.enabled_for_session, "默认必须关（未标注集前不得放量）");
        assert_eq!(st.pct, 0);
        // 同一会话永远同一桶
        assert_eq!(stable_bucket("abc"), stable_bucket("abc"));
        assert_ne!(stable_bucket("a"), stable_bucket("b"));
        // 回退留痕不得静默
        record_fallback(&c, "s1", "新路径超时 53ms > 50ms", 3).unwrap();
        let ops: Vec<String> = c
            .prepare("SELECT op FROM memory_ledger")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(ops.iter().any(|o| o == "gray.fallback"), "{ops:?}");
    }

    #[test]
    fn failure_site_is_written_and_readable() {
        let c = store();
        write_failure(
            &c,
            "M2",
            "差集无法逐条解释",
            &json!({"source": "long_term_memory"}),
        )
        .unwrap();
        let raw = std::fs::read_to_string(failure_path()).expect("失败现场必须落盘");
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["step"], "M2");
        assert_eq!(v["reason"], "差集无法逐条解释");
        assert!(v["snapshot"]["memoryRows"].is_number());
        // 清理：只删自己刚写的那个文件
        std::fs::remove_file(failure_path()).ok();
    }

    /// **本机真实旧库**的 M2 行数对账取证（`#[ignore]`，显式运行）。
    ///
    /// 设计册 27-A 验收：「迁移前后行数对账报告」+「导入条数 == 旧表活跃条数 +
    /// 逐条给理由的差集」。旧库全程**只读**，目标是一个临时内存库，不写用户任何文件。
    #[test]
    #[ignore = "读本机真实旧记忆库，显式运行取证"]
    fn real_legacy_import_report() {
        let paths = LegacyPaths::default_paths();
        let pre = preflight(&paths);
        for st in &pre.stores {
            println!(
                "M0 {name}: present={present} total={total} active={active} err={err:?}",
                name = st.name,
                present = st.present,
                total = st.rows_total,
                active = st.rows_active,
                err = st.error
            );
        }
        assert!(pre.ok, "本机旧库预检必须通过：{:?}", pre.refused_reason);
        let c = store();
        let report = shadow_import(&c, &paths, 1_760_000_000_000).expect("M2 导入");
        for src in &report.sources {
            println!(
                "M2 {src}: legacy={legacy}/{active} imported={imported} existing={existing} empty={empty} diff={diff} explained={explained}",
                src = src.source,
                legacy = src.legacy_rows,
                active = src.legacy_active,
                imported = src.imported,
                existing = src.already_present,
                empty = src.skipped_empty,
                diff = src.diff,
                explained = src.diff_explained
            );
        }
        println!(
            "M2 total imported={} pointers_resolved={} elapsed_ms={}",
            report.total_imported, report.pointers_resolved, report.elapsed_ms
        );
        assert!(
            report.sources.iter().all(|s| s.diff_explained),
            "差集必须逐条可解释：{:?}",
            report.sources
        );
        // 索引必须跟上（否则新库不可检索）
        let r = rebuild_indexes(&c, 1_760_000_000_000).unwrap();
        println!(
            "M3 fts={} trig={} vec={} probes={}/{} tokenization_ok={}",
            r.fts_rows,
            r.trigram_rows,
            r.vector_rows,
            r.probe_hits,
            r.probe_queries,
            r.chinese_tokenization_ok
        );
        assert!(r.chinese_tokenization_ok);
    }

    #[test]
    fn status_reports_the_six_step_ledger() {
        let c = store();
        let st = status(&c, "s1").unwrap();
        assert_eq!(st.steps.len(), 5);
        assert!(st
            .steps
            .iter()
            .all(|s| s.contains(":pending") || s.contains(":done")));
        assert!(st.preflight.stores.len() >= 4);
    }
}
