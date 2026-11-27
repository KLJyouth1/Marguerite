//! 经验台账：自进化记忆沉淀层
//!
//! 在既有三层记忆（感知 / 短期 / 长期）之上，提供结构化、可检索的「经验」沉淀：
//! - `Pitfall`（踩坑）：稳定签名 + 根因 + 修法 + 是否已验证
//! - `Decision`（决策）：ADR 式 —— 背景 / 决策 / 影响
//! - `Pattern`（解法）：可复用的问题→方案映射
//!
//! 复用 `long_term::LocalEmbedding` 做语义检索（零外部依赖、确定性哈希）。

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::Utc;
use rusqlite::Connection;

use crate::memory::embedding::EmbeddingProvider;
use crate::memory::long_term::LongTermMemory;
use crate::memory::sensory::SensoryMemory;
use crate::types::Message;

/// 经验台账总条数上限：超出后按「最旧 + 未验证优先」裁剪，防 DB 无界增长
/// （每轮会话的每条 ≥20 字符消息都会沉淀为 Pattern）。
const MAX_EXPERIENCE_ROWS: usize = 1000;

/// 重复度加权增益：余弦之外最多叠加这么多分（`scoring::repetition_weight` ∈ [0,1)）。
/// 只在已过余弦门的候选之间调整次序，绝不把低于阈值的不相关项抬进召回。
const REPETITION_GAIN: f64 = 0.15;

/// 经验类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperienceKind {
    /// 踩坑记录
    Pitfall,
    /// 架构 / 设计决策（ADR 式）
    Decision,
    /// 可复用解法模式
    Pattern,
}

impl ExperienceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExperienceKind::Pitfall => "pitfall",
            ExperienceKind::Decision => "decision",
            ExperienceKind::Pattern => "pattern",
        }
    }

    pub fn from_kind_str(s: &str) -> ExperienceKind {
        match s {
            "decision" => ExperienceKind::Decision,
            "pattern" => ExperienceKind::Pattern,
            _ => ExperienceKind::Pitfall,
        }
    }
}

/// 经验条目
#[derive(Debug, Clone)]
pub struct Experience {
    pub id: i64,
    pub kind: ExperienceKind,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub signature: String,
    pub validated: bool,
    pub created_at: String,
    /// 来源：`user` / `agent` / `tool` / `import`（缺省 `agent`）
    pub source: String,
    /// 主体：会话键或 agent id（缺省空串）
    pub actor: String,
    /// 置信度 0..1（缺省 0.6）
    pub confidence: f64,
    /// 状态：`draft` / `active`（缺省 `draft`）
    pub status: String,
    /// 会话键（可选，便于按会话追溯来源）
    pub session_key: String,
    /// bot 归属（NULL = 无 bot 的旧数据/共享数据）
    pub agent_id: Option<String>,
    pub repeat_count: u64,
    // created_at 存首次、last_seen_at 存最近一次重复：时间压缩权重由二者跨度推导，不用实时 now。
    pub last_seen_at: String,
}

impl Experience {
    /// 召回呈现：重复 ≥2 次时带出「已重复 N 次」，单次经验返回空串（向后兼容）。
    pub fn repeat_annotation(&self) -> String {
        if self.repeat_count > 1 {
            format!("（已重复 {} 次）", self.repeat_count)
        } else {
            String::new()
        }
    }
}

/// 写入经验时携带的治理元数据（来源 / 主体 / 置信度 / 状态）。
///
/// 单独成结构是为了让 `record` 的签名保持向后兼容，同时避免
/// `clippy::too_many_arguments`（参数超过 7 个即告警）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExperienceMeta {
    pub source: String,
    pub actor: String,
    pub confidence: f64,
    pub status: String,
    /// 会话键（`memory.save` 的 `sessionKey`）
    pub session_key: String,
}

impl Default for ExperienceMeta {
    fn default() -> Self {
        Self {
            source: "agent".to_string(),
            actor: String::new(),
            confidence: 0.6,
            status: "draft".to_string(),
            session_key: String::new(),
        }
    }
}

impl ExperienceMeta {
    /// 归一化来源/状态/置信度：未知取值退回默认（不因前端多传字段而丢数据）。
    pub fn normalized(mut self) -> Self {
        self.source = match self.source.to_ascii_lowercase().as_str() {
            "user" => "user",
            "tool" => "tool",
            "import" => "import",
            _ => "agent",
        }
        .to_string();
        self.status = match self.status.to_ascii_lowercase().as_str() {
            "active" => "active",
            _ => "draft",
        }
        .to_string();
        if !self.confidence.is_finite() {
            self.confidence = 0.6;
        }
        self.confidence = self.confidence.clamp(0.0, 1.0);
        self
    }
}

/// 经验文档的幂等签名与 bot 归属。
#[derive(Debug, Clone, Copy)]
pub struct ExperienceScope<'a> {
    pub signature: &'a str,
    pub agent_id: Option<&'a str>,
}

/// 经验台账（SQLite 持久化，语义检索）
pub struct ExperienceLedger {
    db_path: PathBuf,
    db: Option<Connection>,
    /// 进程内向量索引（惰性加载）：`(PRAGMA data_version, 行向量)`。
    /// 消除 search 每次全表扫描 + 逐行 split/parse 向量的重复开销；
    /// 本实例 record/mark_validated 就地增量维护，其他连接提交后 data_version
    /// 变化触发全量重建。
    index: RefCell<Option<(i64, Vec<ExpIndexRow>)>>,
}

/// 索引行：与 experience_ledger 表一一对应（向量已解析为 f64）
struct ExpIndexRow {
    id: i64,
    kind: String,
    title: String,
    body: String,
    tags: String,
    signature: String,
    validated: bool,
    created_at: String,
    source: String,
    actor: String,
    confidence: f64,
    status: String,
    session_key: String,
    agent_id: Option<String>,
    repeat_count: u64,
    last_seen_at: String,
    vec: Vec<f64>,
}

impl ExperienceLedger {
    pub fn new(path: &Path) -> Self {
        Self {
            db_path: path.to_path_buf(),
            db: None,
            index: RefCell::new(None),
        }
    }

    pub fn init(&mut self) -> Result<()> {
        let db = Connection::open(&self.db_path)?;
        // 跨进程并发前置条件（WAL + 等锁 5s）：详见 [`crate::memory::tune_connection`]。
        crate::memory::tune_connection(&db)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS experience_ledger (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                tags TEXT DEFAULT '',
                signature TEXT DEFAULT '',
                vector TEXT NOT NULL,
                validated INTEGER DEFAULT 0,
                created_at TEXT NOT NULL,
                source TEXT DEFAULT 'agent',
                actor TEXT DEFAULT '',
                confidence REAL DEFAULT 0.6,
                status TEXT DEFAULT 'draft',
                session_key TEXT DEFAULT '',
                deleted_at TEXT,
                repeat_count INTEGER DEFAULT 1,
                last_seen_at TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_exp_kind ON experience_ledger(kind);
            CREATE INDEX IF NOT EXISTS idx_exp_sig ON experience_ledger(signature);",
        )?;
        Self::migrate_governance_columns(&db)?;
        // 归属迁移（2026-11-03）：只增列，NULL = 无 bot 的旧经验文档。幂等。
        crate::bot::migration::ensure_column(
            &db,
            "marguerite_experience.db",
            "experience_ledger",
            "agent_id",
            "TEXT",
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        db.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_exp_agent ON experience_ledger(agent_id);",
        )?;
        self.db = Some(db);
        Ok(())
    }

    /// 幂等迁移：为升级前建库的台账补上治理列。
    ///
    /// SQLite 的 `ALTER TABLE ... ADD COLUMN` 没有 `IF NOT EXISTS`，所以先读
    /// `PRAGMA table_info` 再按差集补齐；重复执行是 no-op，旧库首次启动即完成迁移。
    fn migrate_governance_columns(db: &Connection) -> Result<()> {
        let mut stmt = db.prepare("PRAGMA table_info(experience_ledger)")?;
        let existing: std::collections::HashSet<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        let columns: [(&str, &str); 8] = [
            ("source", "TEXT DEFAULT 'agent'"),
            ("actor", "TEXT DEFAULT ''"),
            ("confidence", "REAL DEFAULT 0.6"),
            ("status", "TEXT DEFAULT 'draft'"),
            ("session_key", "TEXT DEFAULT ''"),
            // 软删标记：NULL = 未删除；时间戳 = 已软删（检索自动排除）
            ("deleted_at", "TEXT"),
            ("repeat_count", "INTEGER DEFAULT 1"),
            ("last_seen_at", "TEXT"),
        ];
        for (name, ddl) in columns {
            if !existing.contains(name) {
                if let Err(e) = db.execute(
                    &format!("ALTER TABLE experience_ledger ADD COLUMN {name} {ddl}"),
                    [],
                ) {
                    // 跨进程并发迁移：两个连接可能同时通过上面的存在性检查。
                    // 后到者会收到 duplicate column；只要列最终存在，迁移目标就已满足。
                    let present_now = crate::bot::migration::column_present(
                        db,
                        "experience_ledger",
                        name,
                    )
                    .map_err(anyhow::Error::msg)?;
                    if !present_now {
                        return Err(e.into());
                    }
                }
            }
        }
        // 旧库回填：last_seen_at 缺省取首次 created_at；repeat_count 缺省 1（ADD COLUMN DEFAULT 已填，此处兜底 NULL）。
        db.execute(
            "UPDATE experience_ledger SET last_seen_at = created_at WHERE last_seen_at IS NULL",
            [],
        )?;
        db.execute(
            "UPDATE experience_ledger SET repeat_count = 1 WHERE repeat_count IS NULL",
            [],
        )?;
        Ok(())
    }

    fn db(&self) -> Result<&Connection> {
        self.db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("ExperienceLedger not initialized"))
    }

    /// 记录一条经验（默认治理元数据）；`signature` 相同则更新而非重复插入（幂等防重）
    pub fn record(
        &mut self,
        kind: ExperienceKind,
        title: &str,
        body: &str,
        tags: &[String],
        signature: &str,
    ) -> Result<i64> {
        self.record_meta(
            kind,
            title,
            body,
            tags,
            signature,
            &ExperienceMeta::default(),
        )
    }

    /// 记录一条经验并落库治理元数据（来源 / 主体 / 置信度 / 状态）。
    pub fn record_meta(
        &mut self,
        kind: ExperienceKind,
        title: &str,
        body: &str,
        tags: &[String],
        signature: &str,
        meta: &ExperienceMeta,
    ) -> Result<i64> {
        self.record_meta_scoped(
            kind,
            title,
            body,
            tags,
            meta,
            ExperienceScope {
                signature,
                agent_id: None,
            },
        )
    }

    /// 记录一条**归属到某个 bot** 的记忆文档。
    ///
    /// 唯一键从「全局 signature」收紧为「**(agent_id, signature)**」：同名/同内容的
    /// 文档在不同 bot 下各自独立，互不覆盖（`agent_id=None` 仍是旧的全局语义）。
    pub fn record_meta_scoped(
        &mut self,
        kind: ExperienceKind,
        title: &str,
        body: &str,
        tags: &[String],
        meta: &ExperienceMeta,
        scope: ExperienceScope<'_>,
    ) -> Result<i64> {
        let ExperienceScope {
            signature,
            agent_id,
        } = scope;
        let meta = meta.clone().normalized();
        let agent_id = agent_id.map(str::trim).filter(|s| !s.is_empty());
        let agent_key = agent_id.unwrap_or("");
        let db = self.db()?;
        let vec = EmbeddingProvider::global().embed(&format!("{title} {body}"));
        let vector = vec
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let now = Utc::now().to_rfc3339();
        let tags_str = tags.join(",");

        // 幂等：同一归属下的相同 signature 则更新（不同 bot 的相同 signature 各自独立）。
        if !signature.is_empty() {
            if let Ok(existing) = db.query_row(
                "SELECT id FROM experience_ledger
                 WHERE signature = ?1 AND COALESCE(agent_id, '') = ?2 LIMIT 1",
                rusqlite::params![signature, agent_key],
                |r| r.get::<_, i64>(0),
            ) {
                db.execute(
                    "UPDATE experience_ledger SET kind=?1, title=?2, body=?3, tags=?4, vector=?5,
                        source=?6, actor=?7, confidence=?8, status=?9, session_key=?10, agent_id=?11, deleted_at=NULL,
                        repeat_count=COALESCE(repeat_count, 1)+1, last_seen_at=?12
                     WHERE id=?13",
                    rusqlite::params![
                        kind.as_str(),
                        title,
                        body,
                        tags_str,
                        vector,
                        meta.source,
                        meta.actor,
                        meta.confidence,
                        meta.status,
                        meta.session_key,
                        agent_id,
                        now,
                        existing
                    ],
                )?;
                // 索引已加载时原地替换该行（向量/正文/治理字段已变）
                if let Ok(mut idx) = self.index.try_borrow_mut() {
                    if let Some((_, rows)) = idx.as_mut() {
                        if let Some(row) = rows.iter_mut().find(|r| r.id == existing) {
                            row.kind = kind.as_str().to_string();
                            row.title = title.to_string();
                            row.body = body.to_string();
                            row.tags = tags_str.clone();
                            row.repeat_count = row.repeat_count.saturating_add(1);
                            row.last_seen_at = now.clone();
                            row.source = meta.source.clone();
                            row.actor = meta.actor.clone();
                            row.confidence = meta.confidence;
                            row.status = meta.status.clone();
                            row.session_key = meta.session_key.clone();
                            row.agent_id = agent_id.map(str::to_string);
                            row.vec = vec;
                        }
                    }
                }
                return Ok(existing);
            }
        }

        db.execute(
            "INSERT INTO experience_ledger (kind, title, body, tags, signature, vector, validated, created_at, source, actor, confidence, status, session_key, agent_id, repeat_count, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1, ?14)",
            rusqlite::params![
                kind.as_str(),
                title,
                body,
                tags_str,
                signature,
                vector,
                now,
                meta.source,
                meta.actor,
                meta.confidence,
                meta.status,
                meta.session_key,
                agent_id,
                now
            ],
        )?;
        let id = db.last_insert_rowid();
        // 有界：超出总条数上限则裁剪最旧 / 最不有价值的条目（防 DB 无界增长）。
        let pruned = self.prune_over_cap()?;
        if pruned > 0 {
            // DB 行已删除：进程内索引与库不一致 → 作废，下次 search 全量重建。
            *self.index.borrow_mut() = None;
        } else if let Ok(mut idx) = self.index.try_borrow_mut() {
            // 索引已加载时增量追加（复用刚算出的向量）
            if let Some((_, rows)) = idx.as_mut() {
                rows.push(ExpIndexRow {
                    id,
                    kind: kind.as_str().to_string(),
                    title: title.to_string(),
                    body: body.to_string(),
                    tags: tags_str.clone(),
                    signature: signature.to_string(),
                    validated: false,
                    created_at: now.clone(),
                    source: meta.source.clone(),
                    actor: meta.actor.clone(),
                    confidence: meta.confidence,
                    status: meta.status.clone(),
                    session_key: meta.session_key.clone(),
                    agent_id: agent_id.map(str::to_string),
                    repeat_count: 1,
                    last_seen_at: now,
                    vec,
                });
            }
        }
        Ok(id)
    }

    /// 超出总条数上限时裁剪：优先删除最久未再出现的**未验证**条目，仍超则删最久未出现的条目。
    ///
    /// `created_at` 现在是「首次出现」而非「最近活跃」，故排序用 `last_seen_at` 兜底
    /// `created_at`：否则反复命中的经验会因首次时间老而先被裁掉（与重复度加权相反）。
    /// 返回删除条数（0 表示未超限）。已 `mark_validated` 的高价值经验在容量足够时
    /// 不会被优先删除。调用后由调用方负责作废进程内索引。
    fn prune_over_cap(&self) -> Result<usize> {
        let db = self.db()?;
        let total: i64 = db.query_row(
            "SELECT COUNT(*) FROM experience_ledger WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        let total = total.max(0) as usize;
        if total <= MAX_EXPERIENCE_ROWS {
            return Ok(0);
        }
        let mut excess = total - MAX_EXPERIENCE_ROWS;
        let mut removed = 0usize;
        // 第一轮：最久未再出现的未验证条目（least-valuable）。
        removed += db.execute(
            "DELETE FROM experience_ledger WHERE id IN (
                SELECT id FROM experience_ledger WHERE validated = 0 AND deleted_at IS NULL
                ORDER BY COALESCE(last_seen_at, created_at) ASC, id ASC LIMIT ?1
             )",
            rusqlite::params![excess as i64],
        )?;
        excess = excess.saturating_sub(removed);
        if excess > 0 {
            // 第二轮：仍超限则删最久未出现的条目（含已验证）。
            removed += db.execute(
                "DELETE FROM experience_ledger WHERE id IN (
                    SELECT id FROM experience_ledger WHERE deleted_at IS NULL
                    ORDER BY COALESCE(last_seen_at, created_at) ASC, id ASC LIMIT ?1
                 )",
                rusqlite::params![excess as i64],
            )?;
        }
        Ok(removed)
    }

    /// 语义检索（低于阈值视为无相关；无 bot 上下文只看旧共享行）
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Experience>> {
        self.search_scoped(query, limit, crate::bot::RecallScope::Legacy)
    }

    /// 按 bot 归属检索：`Legacy` 只返回 `agent_id IS NULL` 的旧文档；
    /// `Bot(id)` 返回 `NULL + 本 bot`，**绝不命中其他 bot 的文档**。
    pub fn search_scoped(
        &self,
        query: &str,
        limit: usize,
        scope: crate::bot::RecallScope<'_>,
    ) -> Result<Vec<Experience>> {
        const SIM_THRESHOLD: f64 = 0.25;
        let provider = EmbeddingProvider::global();
        let qvec = provider.embed(query);
        // 索引失效检测：data_version 变化（其他连接提交了写）→ 全量重建。
        // 本实例自己的 record 已就地增量维护。
        let version = self.db_data_version().unwrap_or(-1);
        let need_load = match self.index.borrow().as_ref() {
            Some((v, _)) => *v != version,
            None => true,
        };
        if need_load {
            let rows = self.load_index_rows()?;
            *self.index.borrow_mut() = Some((version, rows));
        }
        let index = self.index.borrow();
        let rows = &index.as_ref().expect("索引刚加载").1;

        let mut scored = Vec::new();
        for row in rows {
            // bot 归属过滤：不属于当前作用域的行连打分都不做。
            if !scope.includes(row.agent_id.as_deref()) {
                continue;
            }
            let cosine = provider.cosine(&qvec, &row.vec);
            // 相关性门仍只看余弦：重复度只在已过门的候选之间加权排序，不放宽阈值。
            if cosine >= SIM_THRESHOLD {
                let repetition = crate::memory::scoring::repetition_weight(
                    row.repeat_count,
                    &row.created_at,
                    &row.last_seen_at,
                );
                let rank = cosine + REPETITION_GAIN * repetition;
                let mut exp = Experience {
                    id: row.id,
                    kind: ExperienceKind::from_kind_str(&row.kind),
                    title: row.title.clone(),
                    body: row.body.clone(),
                    tags: if row.tags.is_empty() {
                        Vec::new()
                    } else {
                        row.tags.split(',').map(|s| s.to_string()).collect()
                    },
                    signature: row.signature.clone(),
                    validated: row.validated,
                    created_at: row.created_at.clone(),
                    source: row.source.clone(),
                    actor: row.actor.clone(),
                    confidence: row.confidence,
                    status: row.status.clone(),
                    session_key: row.session_key.clone(),
                    agent_id: row.agent_id.clone(),
                    repeat_count: row.repeat_count,
                    last_seen_at: row.last_seen_at.clone(),
                };
                // 召回呈现：把「已重复 N 次」前置（注入端正文只取前 200 字，附在末尾会被截掉）。
                let annotation = exp.repeat_annotation();
                if !annotation.is_empty() {
                    exp.body.insert_str(0, &annotation);
                }
                scored.push((rank, exp));
            }
        }
        // 确定性 tie-break（id 升序）：命中集合会进 System 前缀，同分次序必须稳定。
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.id.cmp(&b.1.id))
        });
        scored.truncate(limit);
        Ok(scored.into_iter().map(|(_, e)| e).collect())
    }

    /// 当前连接的 PRAGMA data_version：其他连接提交写时递增（本连接自己的写不增）。
    fn db_data_version(&self) -> Result<i64> {
        let db = self.db()?;
        Ok(db.query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    /// 从 DB 全量加载并解析索引行（维度不符的旧向量跳过，与旧逐行检索逻辑一致）。
    fn load_index_rows(&self) -> Result<Vec<ExpIndexRow>> {
        let db = self.db()?;
        let dim = EmbeddingProvider::global().dim();
        let mut stmt = db.prepare(
            "SELECT id, kind, title, body, tags, vector, signature, validated, created_at,
                    source, actor, confidence, status, session_key, agent_id, repeat_count, last_seen_at
             FROM experience_ledger WHERE deleted_at IS NULL",
        )?;
        let iter = stmt.query_map([], |row| {
            let raw_vec: String = row.get(5)?;
            let created_at: String = row.get(8)?;
            let last_seen_at: String = row
                .get::<_, Option<String>>(16)?
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| created_at.clone());
            Ok((
                ExpIndexRow {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    title: row.get(2)?,
                    body: row.get(3)?,
                    tags: row.get(4)?,
                    signature: row.get(6)?,
                    validated: row.get::<_, i64>(7)? != 0,
                    created_at,
                    source: row
                        .get::<_, Option<String>>(9)?
                        .unwrap_or_else(|| "agent".to_string()),
                    actor: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
                    confidence: row.get::<_, Option<f64>>(11)?.unwrap_or(0.6),
                    status: row
                        .get::<_, Option<String>>(12)?
                        .unwrap_or_else(|| "draft".to_string()),
                    session_key: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
                    agent_id: row
                        .get::<_, Option<String>>(14)?
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    repeat_count: row.get::<_, Option<i64>>(15)?.unwrap_or(1).max(1) as u64,
                    last_seen_at,
                    vec: Vec::new(),
                },
                raw_vec,
            ))
        })?;
        let mut rows = Vec::new();
        for item in iter {
            let (mut row, raw_vec) = item?;
            let vec: Vec<f64> = raw_vec
                .split(',')
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            if vec.len() != dim {
                continue;
            }
            row.vec = vec;
            rows.push(row);
        }
        Ok(rows)
    }

    /// 按类型列出（最新在前）
    pub fn list_by_kind(&self, kind: ExperienceKind, limit: usize) -> Result<Vec<Experience>> {
        let db = self.db()?;
        let mut stmt = db.prepare(&format!(
            "SELECT {EXPERIENCE_COLUMNS}
             FROM experience_ledger WHERE kind = ?1 AND deleted_at IS NULL
             ORDER BY created_at DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(
            rusqlite::params![kind.as_str(), limit as i64],
            row_to_experience,
        )?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 列出最近条目（全类型，最新在前；网关 `memory.list` 默认路径）
    pub fn list_recent(&self, limit: usize) -> Result<Vec<Experience>> {
        let db = self.db()?;
        let mut stmt = db.prepare(&format!(
            "SELECT {EXPERIENCE_COLUMNS}
             FROM experience_ledger WHERE deleted_at IS NULL
             ORDER BY created_at DESC LIMIT ?1"
        ))?;
        let rows = stmt.query_map([limit as i64], row_to_experience)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 管理面分页查询：按 kind / status 过滤（`None` = 不过滤），最新在前。
    pub fn list_entries(
        &self,
        kind: Option<&str>,
        status: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Experience>> {
        use rusqlite::types::Value as SqlValue;
        let db = self.db()?;
        let mut sql = format!("SELECT {EXPERIENCE_COLUMNS} FROM experience_ledger");
        let mut conds: Vec<&str> = vec!["deleted_at IS NULL"];
        let mut binds: Vec<SqlValue> = Vec::new();
        if let Some(k) = kind.filter(|k| !k.is_empty()) {
            conds.push("kind = ?");
            binds.push(SqlValue::Text(k.to_string()));
        }
        if let Some(s) = status.filter(|s| !s.is_empty()) {
            conds.push("status = ?");
            binds.push(SqlValue::Text(s.to_string()));
        }
        if !conds.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conds.join(" AND "));
        }
        sql.push_str(" ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?");
        binds.push(SqlValue::Integer(limit.max(1) as i64));
        binds.push(SqlValue::Integer(offset as i64));
        let mut stmt = db.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(binds), row_to_experience)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 按 id 取单条（管理面 validate / delete 回读用；已软删的条目视为不存在）。
    pub fn get(&self, id: i64) -> Result<Option<Experience>> {
        let db = self.db()?;
        let mut stmt = db.prepare(&format!(
            "SELECT {EXPERIENCE_COLUMNS} FROM experience_ledger
             WHERE id = ?1 AND deleted_at IS NULL"
        ))?;
        let mut rows = stmt.query_map([id], row_to_experience)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// 标记某条经验已验证（踩坑闭环：修法被真实运行验证通过）
    pub fn mark_validated(&mut self, id: i64) -> Result<()> {
        self.set_validated(id, true).map(|_| ())
    }

    /// 设置验证状态；返回是否真的存在该条目（未知 id 不谎称成功）。
    pub fn set_validated(&mut self, id: i64, validated: bool) -> Result<bool> {
        let db = self.db()?;
        let flag: i64 = if validated { 1 } else { 0 };
        let changed = db.execute(
            "UPDATE experience_ledger SET validated = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            rusqlite::params![flag, id],
        )?;
        // 低频管理动作：索引直接作废，下次 search 重建
        *self.index.borrow_mut() = None;
        Ok(changed > 0)
    }

    /// 软删单条：写入 `deleted_at` 时间戳（检索/列表自动排除），返回删除时间。
    ///
    /// `Ok(None)` = 条目不存在或已删除（调用方据此返回 `NOT_FOUND`）。
    pub fn soft_delete(&mut self, id: i64) -> Result<Option<String>> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let changed = db.execute(
            "UPDATE experience_ledger SET deleted_at = ?1
             WHERE id = ?2 AND deleted_at IS NULL",
            rusqlite::params![now, id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        *self.index.borrow_mut() = None;
        Ok(Some(now))
    }

    /// 批量软删：返回 `(实际删除数, 不存在的 id 列表)`。
    pub fn delete_ids(&mut self, ids: &[i64]) -> Result<(usize, Vec<i64>)> {
        let mut deleted = 0usize;
        let mut missing: Vec<i64> = Vec::new();
        for id in ids {
            match self.soft_delete(*id)? {
                Some(_) => deleted += 1,
                None => missing.push(*id),
            }
        }
        Ok((deleted, missing))
    }

    /// 未删除条目总数（经验层计数；软删条目不计入）。
    pub fn count(&self) -> Result<usize> {
        let db = self.db()?;
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM experience_ledger WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    /// 已软删条目数。
    pub fn count_deleted(&self) -> Result<usize> {
        let db = self.db()?;
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM experience_ledger WHERE deleted_at IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    /// 待验证（`validated = 0` 且未删除）条目数。
    pub fn count_pending_validation(&self) -> Result<usize> {
        let db = self.db()?;
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM experience_ledger
             WHERE validated = 0 AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    /// 按类型统计未删除条目数（管理面板概览）。
    pub fn count_by_kind(&self, kind: ExperienceKind) -> Result<usize> {
        let db = self.db()?;
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM experience_ledger
             WHERE kind = ?1 AND deleted_at IS NULL",
            rusqlite::params![kind.as_str()],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }
}

/// 管理面查询列（顺序必须与 [`row_to_experience`] 的下标一致）。
const EXPERIENCE_COLUMNS: &str =
    "id, kind, title, body, tags, signature, validated, created_at, source, actor, confidence, status, session_key, agent_id, repeat_count, last_seen_at";

/// 统一行映射：治理列用 `Option` 读取，兼容迁移前遗留的 NULL 值。
fn row_to_experience(row: &rusqlite::Row<'_>) -> rusqlite::Result<Experience> {
    let created_at: String = row.get(7)?;
    let last_seen_at: String = row
        .get::<_, Option<String>>(15)?
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| created_at.clone());
    Ok(Experience {
        id: row.get(0)?,
        kind: ExperienceKind::from_kind_str(&row.get::<_, String>(1)?),
        title: row.get(2)?,
        body: row.get(3)?,
        tags: row
            .get::<_, String>(4)?
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        signature: row.get(5)?,
        validated: row.get::<_, i64>(6)? != 0,
        created_at,
        source: row
            .get::<_, Option<String>>(8)?
            .unwrap_or_else(|| "agent".to_string()),
        actor: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
        confidence: row.get::<_, Option<f64>>(10)?.unwrap_or(0.6),
        status: row
            .get::<_, Option<String>>(11)?
            .unwrap_or_else(|| "draft".to_string()),
        session_key: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
        agent_id: row
            .get::<_, Option<String>>(13)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        repeat_count: row.get::<_, Option<i64>>(14)?.unwrap_or(1).max(1) as u64,
        last_seen_at,
    })
}

/// 把早期主对话使用的 `data_dir/memory/experience.db` 并入统一权威库。
///
/// 只导入权威库中不存在的 `(agent_id, signature)`；冲突时保留权威库版本，
/// 不用旧库覆盖新数据。完成后旧文件改名保留为 `experience.migrated.db`
/// （若已存在则追加时间戳），不会删除。任一步失败都保留原文件并向上返回错误。
pub fn migrate_legacy_experience_db(data_dir: &Path) -> Result<Option<PathBuf>> {
    let legacy_path = data_dir.join("memory").join("experience.db");
    if !legacy_path.is_file() {
        return Ok(None);
    }

    let canonical_path = data_dir.join("marguerite_experience.db");
    // 两个库都先走既有幂等迁移，保证 governance / agent_id 列齐全。
    let mut legacy = ExperienceLedger::new(&legacy_path);
    legacy.init()?;
    let mut canonical = ExperienceLedger::new(&canonical_path);
    canonical.init()?;

    let imported = {
        let db = canonical.db()?;
        let legacy_text = legacy_path.to_string_lossy().to_string();
        db.execute(
            "ATTACH DATABASE ?1 AS legacy_experience",
            rusqlite::params![legacy_text],
        )?;
        let imported = db.execute(
            "INSERT INTO main.experience_ledger (
                kind, title, body, tags, signature, vector, validated, created_at,
                source, actor, confidence, status, session_key, deleted_at, agent_id, repeat_count, last_seen_at
             )
             SELECT old.kind, old.title, old.body, old.tags, old.signature, old.vector,
                    old.validated, old.created_at, old.source, old.actor, old.confidence,
                    old.status, old.session_key, old.deleted_at, old.agent_id, old.repeat_count, old.last_seen_at
             FROM legacy_experience.experience_ledger AS old
             WHERE old.signature = '' OR NOT EXISTS (
                 SELECT 1 FROM main.experience_ledger AS current
                 WHERE current.signature = old.signature
                   AND COALESCE(current.agent_id, '') = COALESCE(old.agent_id, '')
                   AND current.deleted_at IS NULL
             )",
            [],
        )?;
        db.execute("DETACH DATABASE legacy_experience", [])?;
        imported
    };
    drop(legacy);
    drop(canonical);

    let mut backup = legacy_path.with_extension("migrated.db");
    if backup.exists() {
        backup = legacy_path.with_extension(format!("migrated-{}.db", crate::cache::now_ms()));
    }
    std::fs::rename(&legacy_path, &backup)?;
    tracing::info!(imported, backup = %backup.display(), "旧经验库已并入权威库并保留迁移备份");
    Ok(Some(backup))
}

/// 自进化编排器：沉淀 + 召回闭环
///
/// - 沉淀（`consolidate_session`）：把会话有价值内容提升为长期记忆 + 经验台账
/// - 召回（`recall`）：执行前先读历史经验，让 Agent 越用越聪明
pub struct SelfEvolution {
    pub ledger: ExperienceLedger,
    pub long_term: LongTermMemory,
}

impl SelfEvolution {
    pub fn new(ledger: ExperienceLedger, long_term: LongTermMemory) -> Self {
        Self { ledger, long_term }
    }

    /// 会话沉淀：长期记忆 + 经验台账双重固化
    ///
    /// 返回沉淀条数。幂等（同内容按签名去重），可安全周期调用。
    pub fn consolidate_session(&mut self, sensory: &SensoryMemory) -> Result<usize> {
        let mut n = self.long_term.consolidate(sensory)?;
        for msg in sensory.get_all_messages() {
            let (role, content) = match msg {
                Message::User { content, .. } => ("user", content.clone()),
                Message::Assistant { content, .. } => ("assistant", content.clone()),
                Message::System { content, .. } => ("system", content.clone()),
                Message::Tool { output, .. } => ("tool", output.clone()),
            };
            if content.chars().count() < 20 {
                continue; // 过短内容不值得沉淀
            }
            let sig = format!("msg:{:x}", simple_hash(&content));
            self.ledger.record(
                ExperienceKind::Pattern,
                &format!("{role} 发言"),
                &content,
                &[role.to_string()],
                &sig,
            )?;
            n += 1;
        }
        Ok(n)
    }

    /// 召回与查询相关的经验（自进化：执行前先读历史）
    pub fn recall(&self, query: &str, limit: usize) -> Result<Vec<Experience>> {
        self.ledger.search(query, limit)
    }
}

/// 轻量 FNV-1a 哈希（用于经验签名，零依赖）
fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Message;
    use chrono::Utc;

    fn temp_ledger(name: &str) -> (ExperienceLedger, PathBuf) {
        let p = std::env::temp_dir().join(format!("mgt_exp_{name}_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let mut l = ExperienceLedger::new(&p);
        l.init().unwrap();
        (l, p)
    }

    #[test]
    fn test_record_and_search() {
        let (mut l, p) = temp_ledger("search");
        l.record(
            ExperienceKind::Pitfall,
            "Tauri 全局快捷键注册",
            "on_shortcut 返回 Result 不可链式，需在 setup 内注册并带 handler",
            &["tauri".into(), "shortcut".into()],
            "sig:tauri-shortcut",
        )
        .unwrap();

        let results = l.search("tauri 快捷键 注册", 5).unwrap();
        assert!(!results.is_empty());
        assert_eq!(results[0].kind, ExperienceKind::Pitfall);
        assert!(results[0].body.contains("on_shortcut"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_record_idempotent_by_signature() {
        let (mut l, p) = temp_ledger("idem");
        let id1 = l
            .record(
                ExperienceKind::Pattern,
                "复用 LocalEmbedding",
                "经验台账应复用 long_term 的特征哈希嵌入",
                &["memory".into()],
                "sig:reuse-embed",
            )
            .unwrap();
        let id2 = l
            .record(
                ExperienceKind::Pattern,
                "复用 LocalEmbedding（修订）",
                "经验台账应复用 long_term 的特征哈希嵌入（含 dim()）",
                &["memory".into(), "refactor".into()],
                "sig:reuse-embed",
            )
            .unwrap();
        // 同签名应更新而非新增
        assert_eq!(id1, id2);
        assert_eq!(l.count().unwrap(), 1);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_search_no_match_below_threshold() {
        let (mut l, p) = temp_ledger("nomatch");
        l.record(
            ExperienceKind::Decision,
            "Cargo.toml 约束",
            "Phase C 放开 Cargo.toml 约束以引入 GUI 依赖",
            &["build".into()],
            "sig:cargo",
        )
        .unwrap();
        let results = l.search("披萨 烘焙 番茄", 5).unwrap();
        assert!(results.is_empty());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_mark_validated() {
        let (mut l, p) = temp_ledger("valid");
        let id = l
            .record(
                ExperienceKind::Pitfall,
                "Image::from_path 需 image-png feature",
                "Tauri Image 的 PNG 解码被 feature 门控，需开启 image-png",
                &["tauri".into()],
                "sig:image-png",
            )
            .unwrap();
        assert!(!l.search("image png feature", 1).unwrap()[0].validated);
        l.mark_validated(id).unwrap();
        assert!(l.search("image png feature", 1).unwrap()[0].validated);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_list_by_kind() {
        let (mut l, p) = temp_ledger("kind");
        l.record(ExperienceKind::Pitfall, "P1", "x", &[], "s1")
            .unwrap();
        l.record(ExperienceKind::Decision, "D1", "y", &[], "s2")
            .unwrap();
        l.record(ExperienceKind::Pattern, "Pa1", "z", &[], "s3")
            .unwrap();
        assert_eq!(
            l.list_by_kind(ExperienceKind::Pitfall, 10).unwrap().len(),
            1
        );
        assert_eq!(
            l.list_by_kind(ExperienceKind::Decision, 10).unwrap().len(),
            1
        );
        assert_eq!(
            l.list_by_kind(ExperienceKind::Pattern, 10).unwrap().len(),
            1
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_consolidate_session() {
        let tmp = std::env::temp_dir().join(format!("mgt_exp_cons_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let ldb = tmp.join("ledger.db");
        let lt = tmp.join("ltm.db");
        let _ = std::fs::remove_file(&ldb);
        let _ = std::fs::remove_file(&lt);

        let mut ledger = ExperienceLedger::new(&ldb);
        ledger.init().unwrap();
        let mut long_term = LongTermMemory::new(&lt);
        long_term.init().unwrap();
        let mut evo = SelfEvolution::new(ledger, long_term);

        let mut sensory = SensoryMemory::new("sess-1");
        let now = Utc::now();
        sensory
            .add_message(Message::User {
                content: "如何配置 Tauri 的全局快捷键与托盘".to_string(),
                timestamp: now,
            })
            .unwrap();
        sensory
            .add_message(Message::Assistant {
                content: "在 setup 内用 global_shortcut().on_shortcut 注册，托盘用 TrayIconBuilder"
                    .to_string(),
                timestamp: now,
                thinking: None,
            })
            .unwrap();

        let n = evo.consolidate_session(&sensory).unwrap();
        assert!(n >= 2, "应至少沉淀 2 条（用户+助手）");
        let recalled = evo.recall("Tauri 托盘 全局快捷键", 10).unwrap();
        assert!(!recalled.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_index_reflects_record_upsert() {
        // 索引加载后按签名 upsert：必须原地替换（新正文可检索、旧正文不可见）
        let tmp = std::env::temp_dir().join(format!("exp_idx_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let dbp = tmp.join("ledger.db");
        let _ = std::fs::remove_file(&dbp);
        let mut l = ExperienceLedger::new(&dbp);
        l.init().unwrap();
        l.record(
            ExperienceKind::Pitfall,
            "坑",
            "旧内容：同步阻塞 tokio worker",
            &[],
            "sig-1",
        )
        .unwrap();
        assert!(!l.search("tokio worker", 5).unwrap().is_empty()); // 触发索引加载
        l.record(
            ExperienceKind::Pitfall,
            "坑",
            "新内容：spawn_blocking 卸载阻塞调用",
            &[],
            "sig-1",
        )
        .unwrap();
        let hits = l.search("spawn_blocking", 5).unwrap();
        assert!(
            hits.iter().any(|e| e.body.contains("新内容")),
            "upsert 后索引应反映新正文"
        );
        assert!(hits.iter().all(|e| !e.body.contains("旧内容")));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ledger_bounded_by_cap() {
        // B3 回归：每轮会话把每条 ≥20 字符消息沉淀为 Pattern；无上限时 DB 无界增长。
        let (mut l, p) = temp_ledger("cap");
        let n = MAX_EXPERIENCE_ROWS + 50;
        for i in 0..n {
            l.record(
                ExperienceKind::Pattern,
                &format!("p{i}"),
                &format!("内容 {i} 用于验证台账有界裁剪"),
                &[],
                &format!("sig-{i}"),
            )
            .unwrap();
        }
        assert_eq!(
            l.count().unwrap(),
            MAX_EXPERIENCE_ROWS,
            "台账条数应被上限约束"
        );
        let recent = l.list_recent(5).unwrap();
        assert!(
            recent.iter().any(|e| e.title == format!("p{}", n - 1)),
            "最新条目不得被裁剪"
        );
        let all = l.list_recent(MAX_EXPERIENCE_ROWS + 100).unwrap();
        assert!(all.iter().all(|e| e.title != "p0"), "最旧条目应被裁剪");
        let _ = std::fs::remove_file(&p);
    }

    /// 关闭 `memory.auto_capture_enabled` 后：显式写入路径（`memory.save` 的底层
    /// `record`）**仍然落库** —— 该开关只约束「自动捕获」，不约束用户显式意图。
    #[test]
    fn explicit_record_ignores_auto_capture_switch() {
        let cfg_dir = std::env::temp_dir().join(format!(
            "mgt_exp_acoff_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&cfg_dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(cfg_dir.clone());
        let mut cfg = crate::persistence::config::Config::default();
        cfg.memory.auto_capture_enabled = false;
        cfg.save().unwrap();
        let loaded = crate::persistence::config::Config::load().unwrap();
        assert!(!loaded.memory.auto_capture_enabled, "开关必须落盘为 false");

        let (mut l, p) = temp_ledger("explicit_ac");
        let id = l
            .record(
                ExperienceKind::Pitfall,
                "显式写入",
                "自动捕获关闭时，用户显式保存的记忆仍必须落库。",
                &[],
                "sig:explicit",
            )
            .unwrap();
        assert!(l.get(id).unwrap().is_some(), "显式写入不应被开关拦住");
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir_all(&cfg_dir);
    }

    #[test]
    fn test_governance_meta_is_persisted_and_filterable() {
        let (mut l, p) = temp_ledger("gov");
        let meta = ExperienceMeta {
            source: "user".to_string(),
            actor: "sess-42".to_string(),
            confidence: 0.91,
            status: "active".to_string(),
            session_key: "sess:42".to_string(),
        };
        let id = l
            .record_meta(
                ExperienceKind::Decision,
                "治理字段",
                "来源/主体/置信度/状态必须落库，管理面才能按状态过滤。",
                &["gov".into()],
                "sig:gov",
                &meta,
            )
            .unwrap();
        let row = l.get(id).unwrap().expect("条目存在");
        assert_eq!(row.source, "user");
        assert_eq!(row.actor, "sess-42");
        assert!((row.confidence - 0.91).abs() < 1e-9);
        assert_eq!(row.status, "active");
        assert_eq!(row.session_key, "sess:42");

        let hits = l
            .list_entries(Some("decision"), Some("active"), 50, 0)
            .unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].id, id);
        // 不匹配的过滤条件返回空（不是忽略过滤条件）
        assert!(l
            .list_entries(Some("decision"), Some("draft"), 50, 0)
            .unwrap()
            .is_empty());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_validate_and_delete_unknown_ids() {
        let (mut l, p) = temp_ledger("govdel");
        let id = l
            .record(
                ExperienceKind::Pitfall,
                "待验证",
                "内容用于验证 memory.validate / memory.delete 的真实写入。",
                &[],
                "sig:gov-del",
            )
            .unwrap();
        assert!(l.set_validated(id, true).unwrap());
        assert!(l.get(id).unwrap().unwrap().validated);
        assert!(
            !l.set_validated(id + 9999, true).unwrap(),
            "未知 id 不得谎称成功"
        );

        let (deleted, missing) = l.delete_ids(&[id, id + 9999]).unwrap();
        assert_eq!(deleted, 1);
        assert_eq!(missing, vec![id + 9999]);
        assert!(l.get(id).unwrap().is_none(), "软删后按 id 读取应视为不存在");
        assert_eq!(l.count_deleted().unwrap(), 1);
        let _ = std::fs::remove_file(&p);
    }

    /// 软删：检索/列表立即不可见，但行仍保留（`deleted_at` 可追溯）。
    #[test]
    fn test_soft_delete_hides_from_search_and_lists() {
        let (mut l, p) = temp_ledger("softdel");
        let id = l
            .record(
                ExperienceKind::Pitfall,
                "软删探针",
                "这条经验用于验证软删后检索不到，但数据库行仍可被统计。",
                &[],
                "sig:soft-del",
            )
            .unwrap();
        assert!(!l.search("软删探针", 5).unwrap().is_empty());
        let deleted_at = l.soft_delete(id).unwrap().expect("首次软删应成功");
        assert!(!deleted_at.is_empty());
        assert!(l.soft_delete(id).unwrap().is_none(), "重复软删不得谎称成功");
        assert!(
            l.search("软删探针", 5).unwrap().is_empty(),
            "软删后检索不到"
        );
        assert!(l.list_recent(10).unwrap().is_empty(), "软删后列表不返回");
        assert!(l.list_entries(None, None, 10, 0).unwrap().is_empty());
        assert_eq!(l.count().unwrap(), 0);
        assert_eq!(l.count_deleted().unwrap(), 1);
        let _ = std::fs::remove_file(&p);
    }

    /// 幂等迁移：升级前建库（无治理列）→ init 自动补列，重复 init 不报错。
    #[test]
    fn test_governance_columns_migrate_idempotently() {
        let p = std::env::temp_dir().join(format!(
            "mgt_exp_legacy_{}_{}.db",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        {
            let db = Connection::open(&p).unwrap();
            db.execute_batch(
                "CREATE TABLE experience_ledger (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    body TEXT NOT NULL,
                    tags TEXT DEFAULT '',
                    signature TEXT DEFAULT '',
                    vector TEXT NOT NULL,
                    validated INTEGER DEFAULT 0,
                    created_at TEXT NOT NULL
                );",
            )
            .unwrap();
        }
        let mut l = ExperienceLedger::new(&p);
        l.init().unwrap();
        // 再次 init：列已存在，迁移必须是 no-op（不是 duplicate column 报错）
        l.init().unwrap();
        let id = l
            .record(
                ExperienceKind::Pattern,
                "旧库",
                "旧库迁移后仍可正常写入并读出治理字段默认值。",
                &[],
                "sig:legacy",
            )
            .unwrap();
        let row = l.get(id).unwrap().unwrap();
        assert_eq!(row.source, "agent");
        assert_eq!(row.status, "draft");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_ledger_prune_keeps_validated() {
        // 裁剪应「最旧 + 未验证优先」：已验证的高价值经验在容量充足时不被删除。
        let (mut l, p) = temp_ledger("capvalid");
        let keep = l
            .record(
                ExperienceKind::Pitfall,
                "重要踩坑",
                "已验证的根因与修法",
                &[],
                "sig-keep",
            )
            .unwrap();
        l.mark_validated(keep).unwrap();
        for i in 0..(MAX_EXPERIENCE_ROWS + 50) {
            l.record(
                ExperienceKind::Pattern,
                &format!("p{i}"),
                &format!("填充内容 {i}"),
                &[],
                &format!("s{i}"),
            )
            .unwrap();
        }
        let all = l.list_recent(MAX_EXPERIENCE_ROWS + 100).unwrap();
        assert!(
            all.iter().any(|e| e.id == keep),
            "已验证条目不应被裁剪: {} 条",
            all.len()
        );
        let _ = std::fs::remove_file(&p);
    }

    /// 裁剪按「最近出现」排序：创建最早但仍在反复命中的条目不得先被裁掉。
    ///
    /// 反例即旧行为：`created_at` 保留首次时间后，若仍按它排序，重复越多的条目反而
    /// 越早被删 —— 与重复度加权方向相反。
    #[test]
    fn prune_keeps_a_repeated_entry_whose_first_seen_is_oldest() {
        let (mut l, p) = temp_ledger("caprepeat");
        let hot = l
            .record(
                ExperienceKind::Pattern,
                "热点",
                "反复命中的正文",
                &[],
                "sig-hot",
            )
            .unwrap();
        for i in 0..(MAX_EXPERIENCE_ROWS + 10) {
            l.record(
                ExperienceKind::Pattern,
                &format!("f{i}"),
                &format!("填充内容 {i}"),
                &[],
                &format!("s{i}"),
            )
            .unwrap();
            if i % 200 == 0 {
                l.record(
                    ExperienceKind::Pattern,
                    "热点",
                    "反复命中的正文",
                    &[],
                    "sig-hot",
                )
                .unwrap();
            }
        }
        assert!(
            l.get(hot).unwrap().is_some(),
            "创建最早但最近仍在命中的条目不应被裁剪"
        );
        let _ = std::fs::remove_file(&p);
    }

    /// 同名文档在不同 bot 下各自独立：唯一键 = (agent_id, signature)，互不覆盖。
    #[test]
    fn same_named_documents_are_independent_per_bot() {
        let (mut l, p) = temp_ledger("bot_docs");
        let meta = ExperienceMeta::default();
        let id_a = l
            .record_meta_scoped(
                ExperienceKind::Pattern,
                "同名文档",
                "同一份内容：bot-a 的版本",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:same",
                    agent_id: Some("bot-a"),
                },
            )
            .unwrap();
        let id_b = l
            .record_meta_scoped(
                ExperienceKind::Pattern,
                "同名文档",
                "同一份内容：bot-b 的版本",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:same",
                    agent_id: Some("bot-b"),
                },
            )
            .unwrap();
        assert_ne!(id_a, id_b, "不同 bot 不得共享同一行");
        assert_eq!(l.count().unwrap(), 2, "同名文档应各存一份");

        // 同一 bot 同签名 → 更新而不是新增。
        let id_a2 = l
            .record_meta_scoped(
                ExperienceKind::Pattern,
                "同名文档",
                "同一份内容：bot-a 的修订版",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:same",
                    agent_id: Some("bot-a"),
                },
            )
            .unwrap();
        assert_eq!(id_a, id_a2);
        assert_eq!(l.count().unwrap(), 2, "同一归属下的重复写入必须幂等");

        let a = l
            .search_scoped("同一份内容", 10, crate::bot::RecallScope::Bot("bot-a"))
            .unwrap();
        let b = l
            .search_scoped("同一份内容", 10, crate::bot::RecallScope::Bot("bot-b"))
            .unwrap();
        let legacy = l.search("同一份内容", 10).unwrap();
        println!(
            "CROSS_HIT experience A={:?} B={:?} LEGACY_COUNT={}",
            a.iter()
                .map(|e| (e.title.as_str(), e.agent_id.as_deref()))
                .collect::<Vec<_>>(),
            b.iter()
                .map(|e| (e.title.as_str(), e.agent_id.as_deref()))
                .collect::<Vec<_>>(),
            legacy.len()
        );
        assert!(
            a.iter().all(|e| e.agent_id.as_deref() == Some("bot-a")),
            "bot-a 检索混入了别人的文档: {a:?}"
        );
        assert!(a.iter().any(|e| e.title == "同名文档"));
        assert!(
            b.iter().all(|e| e.agent_id.as_deref() == Some("bot-b")),
            "bot-b 检索混入了别人的文档: {b:?}"
        );

        // 旧上下文（Legacy）看不到任何 bot 文档。
        assert!(
            legacy.is_empty(),
            "无 bot 的旧上下文不得看到 bot 私有文档"
        );

        let _ = std::fs::remove_file(&p);
    }

    /// 旧共享文档（agent_id=NULL）在两种上下文都可见；迁移后行数与检索不变。
    #[test]
    fn legacy_shared_documents_stay_visible_after_migration() {
        let (mut l, p) = temp_ledger("bot_legacy_docs");
        let id = l
            .record(
                ExperienceKind::Decision,
                "旧共享决策",
                "旧共享决策正文：无 bot 归属",
                &[],
                "sig:legacy-shared",
            )
            .unwrap();
        assert_eq!(l.get(id).unwrap().unwrap().agent_id, None);
        assert!(!l.search("旧共享决策", 10).unwrap().is_empty());
        assert!(!l
            .search_scoped("旧共享决策", 10, crate::bot::RecallScope::Bot("bot-a"))
            .unwrap()
            .is_empty());
        assert!(!l
            .search_scoped("旧共享决策", 10, crate::bot::RecallScope::Bot("bot-b"))
            .unwrap()
            .is_empty());
        let _ = std::fs::remove_file(&p);
    }

    /// 重启后每个 bot 的文档仍在、数量正确。
    #[test]
    fn bot_documents_survive_reopen() {
        let p = std::env::temp_dir().join(format!(
            "mgt_exp_bot_reopen_{}_{}.db",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let meta = ExperienceMeta::default();
        {
            let mut l = ExperienceLedger::new(&p);
            l.init().unwrap();
            l.record_meta_scoped(
                ExperienceKind::Pattern,
                "A 文档一",
                "bot-a 记忆一",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:a1",
                    agent_id: Some("bot-a"),
                },
            )
            .unwrap();
            l.record_meta_scoped(
                ExperienceKind::Pattern,
                "A 文档二",
                "bot-a 记忆二",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:a2",
                    agent_id: Some("bot-a"),
                },
            )
            .unwrap();
            l.record_meta_scoped(
                ExperienceKind::Pattern,
                "B 文档一",
                "bot-b 记忆一",
                &[],
                &meta,
                ExperienceScope {
                    signature: "sig:b1",
                    agent_id: Some("bot-b"),
                },
            )
            .unwrap();
        }
        let mut reopened = ExperienceLedger::new(&p);
        reopened.init().unwrap();
        assert_eq!(reopened.count().unwrap(), 3, "重启后总行数必须保持 3");
        let a = reopened
            .search_scoped("bot-a 记忆", 10, crate::bot::RecallScope::Bot("bot-a"))
            .unwrap();
        assert_eq!(
            a.iter()
                .filter(|e| e.agent_id.as_deref() == Some("bot-a"))
                .count(),
            2,
            "bot-a 的两条文档必须在: {a:?}"
        );
        let b = reopened
            .search_scoped("bot-b 记忆", 10, crate::bot::RecallScope::Bot("bot-b"))
            .unwrap();
        println!(
            "MEMORY_REOPEN experience total={} a_own={} b_own={}",
            reopened.count().unwrap(),
            a.iter()
                .filter(|e| e.agent_id.as_deref() == Some("bot-a"))
                .count(),
            b.iter()
                .filter(|e| e.agent_id.as_deref() == Some("bot-b"))
                .count()
        );
        assert_eq!(
            b.iter()
                .filter(|e| e.agent_id.as_deref() == Some("bot-b"))
                .count(),
            1
        );
        let _ = std::fs::remove_file(&p);
    }

    /// 去重递增：同签名再次记录 repeat_count +1，首次 created_at 保留，last_seen_at 刷新。
    #[test]
    fn dedup_increments_repeat_count_and_preserves_first_seen() {
        let (mut l, p) = temp_ledger("repeat_inc");
        let id = l
            .record(
                ExperienceKind::Pattern,
                "重复解法",
                "第一次的正文内容",
                &[],
                "sig:repeat",
            )
            .unwrap();
        let first = l.get(id).unwrap().unwrap();
        assert_eq!(first.repeat_count, 1);
        assert_eq!(
            first.created_at, first.last_seen_at,
            "首次创建两时间戳应一致"
        );

        let id2 = l
            .record(
                ExperienceKind::Pattern,
                "重复解法",
                "第二次的正文内容",
                &[],
                "sig:repeat",
            )
            .unwrap();
        assert_eq!(id, id2, "同签名仍是同一行");
        let second = l.get(id).unwrap().unwrap();
        assert_eq!(second.repeat_count, 2, "去重必须 +1 而非抹掉");
        assert_eq!(
            second.created_at, first.created_at,
            "首次创建时间不得被覆盖"
        );
        let created = chrono::DateTime::parse_from_rfc3339(&second.created_at).unwrap();
        let seen = chrono::DateTime::parse_from_rfc3339(&second.last_seen_at).unwrap();
        assert!(seen >= created, "最近重复时间应刷新且不早于首次");

        l.record(
            ExperienceKind::Pattern,
            "重复解法",
            "第三次",
            &[],
            "sig:repeat",
        )
        .unwrap();
        assert_eq!(l.get(id).unwrap().unwrap().repeat_count, 3);
        assert_eq!(l.count().unwrap(), 1, "递增不新增行");
        let _ = std::fs::remove_file(&p);
    }

    /// 召回呈现：高重复经验正文带出「已重复 N 次」，单次经验不带（向后兼容）。
    #[test]
    fn search_surfaces_repeat_annotation_only_for_repeats() {
        let (mut l, p) = temp_ledger("repeat_annot");
        l.record(
            ExperienceKind::Pitfall,
            "高频坑",
            "spawn_blocking 卸载阻塞",
            &[],
            "sig:hot",
        )
        .unwrap();
        l.record(
            ExperienceKind::Pitfall,
            "高频坑",
            "spawn_blocking 卸载阻塞",
            &[],
            "sig:hot",
        )
        .unwrap();
        l.record(
            ExperienceKind::Pitfall,
            "一次性坑",
            "只出现一次的正文",
            &[],
            "sig:cold",
        )
        .unwrap();
        let hot = l.search("spawn_blocking 卸载阻塞", 5).unwrap();
        let hot_hit = hot
            .iter()
            .find(|e| e.signature == "sig:hot")
            .expect("高频坑应召回");
        assert_eq!(hot_hit.repeat_count, 2);
        assert!(
            hot_hit.body.starts_with("（已重复 2 次）"),
            "标注须前置，否则注入端 200 字截断会把它切掉: {}",
            hot_hit.body
        );
        let cold = l.search("只出现一次的正文", 5).unwrap();
        let cold_hit = cold
            .iter()
            .find(|e| e.signature == "sig:cold")
            .expect("一次性坑应召回");
        assert_eq!(cold_hit.repeat_count, 1);
        assert!(!cold_hit.body.contains("已重复"), "单次经验不得带重复标注");
        let _ = std::fs::remove_file(&p);
    }

    /// 排序接入：向量完全相同（同题同文 → 余弦同分）时，重复者靠重复权重排在前面。
    #[test]
    fn repeated_entry_outranks_an_identical_single_entry() {
        let (mut l, p) = temp_ledger("repeat_order");
        l.record(
            ExperienceKind::Pattern,
            "同一解法",
            "相同的正文内容",
            &[],
            "sig:once",
        )
        .unwrap();
        for _ in 0..2 {
            l.record(
                ExperienceKind::Pattern,
                "同一解法",
                "相同的正文内容",
                &[],
                "sig:twice",
            )
            .unwrap();
        }
        let hits = l.search("相同的正文内容", 5).unwrap();
        let order: Vec<&str> = hits.iter().map(|e| e.signature.as_str()).collect();
        assert_eq!(
            order.first().copied(),
            Some("sig:twice"),
            "余弦同分时重复者应在前: {order:?}"
        );
        let _ = std::fs::remove_file(&p);
    }

    /// 前缀稳定 + 无读侧副作用：多次召回不偷偷 +1、不改时间戳，次序逐次一致。
    #[test]
    fn recall_is_side_effect_free_and_order_stable() {
        let (mut l, p) = temp_ledger("repeat_stable");
        let id = l
            .record(
                ExperienceKind::Pattern,
                "稳定经验",
                "可重复召回的正文",
                &[],
                "sig:stable",
            )
            .unwrap();
        l.record(
            ExperienceKind::Pattern,
            "稳定经验",
            "可重复召回的正文",
            &[],
            "sig:stable",
        )
        .unwrap();
        let before = l.get(id).unwrap().unwrap();
        assert_eq!(before.repeat_count, 2);
        let r1 = l.search("可重复召回的正文", 5).unwrap();
        let r2 = l.search("可重复召回的正文", 5).unwrap();
        let r3 = l.search("可重复召回的正文", 5).unwrap();
        let ids = |v: &[Experience]| v.iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(&r1), ids(&r2));
        assert_eq!(ids(&r2), ids(&r3));
        let after = l.get(id).unwrap().unwrap();
        assert_eq!(
            after.repeat_count, before.repeat_count,
            "召回不得递增 repeat_count"
        );
        assert_eq!(after.created_at, before.created_at);
        assert_eq!(
            after.last_seen_at, before.last_seen_at,
            "召回不得改 last_seen_at"
        );
        let _ = std::fs::remove_file(&p);
    }

    /// 旧库兼容：无 repeat_count/last_seen_at 列 → init 迁移补列并回填（count=1、last_seen=created）。
    #[test]
    fn legacy_db_migrates_repetition_columns() {
        let p = std::env::temp_dir().join(format!(
            "mgt_exp_rep_legacy_{}_{}.db",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let old_created = "2025-01-01T00:00:00+00:00";
        {
            let db = Connection::open(&p).unwrap();
            db.execute_batch(
                "CREATE TABLE experience_ledger (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    body TEXT NOT NULL,
                    tags TEXT DEFAULT '',
                    signature TEXT DEFAULT '',
                    vector TEXT NOT NULL,
                    validated INTEGER DEFAULT 0,
                    created_at TEXT NOT NULL
                );",
            )
            .unwrap();
            db.execute(
                "INSERT INTO experience_ledger (kind, title, body, signature, vector, created_at)
                 VALUES ('pattern', '旧经验', '旧正文', 'sig:old', '0', ?1)",
                rusqlite::params![old_created],
            )
            .unwrap();
        }
        let mut l = ExperienceLedger::new(&p);
        l.init().unwrap();
        l.init().unwrap(); // 幂等：重复 init 不报错
        let row = l
            .list_recent(10)
            .unwrap()
            .into_iter()
            .find(|e| e.signature == "sig:old")
            .expect("旧行应在");
        assert_eq!(row.repeat_count, 1, "旧行回填 repeat_count=1");
        assert_eq!(
            row.last_seen_at, old_created,
            "旧行 last_seen_at 回填为 created_at"
        );
        assert_eq!(row.created_at, old_created);
        // 迁移后对旧签名再记一次：递增且保留旧的首次时间。
        l.record(ExperienceKind::Pattern, "旧经验", "新正文", &[], "sig:old")
            .unwrap();
        let after = l.get(row.id).unwrap().unwrap();
        assert_eq!(after.repeat_count, 2);
        assert_eq!(after.created_at, old_created, "迁移后首次时间仍保留");
        let _ = std::fs::remove_file(&p);
    }
}
