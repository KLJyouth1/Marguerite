//! `memory.db` 的**存储契约**实现：写入管线、双时态失效、台账与版本、无副作用读路径
//! （工单 #27a · 设计册 ③.2 / ③.3 / ⑥.1 / ⑥.2 / ⑥.4）
//!
//! # 三条不可让的纪律（每条都在本文件里有对应的测试）
//!
//! 1. **同库同事务**：`memory` 行、两份 FTS 副本、向量行、版本行、台账行要么一起成功，
//!    要么一起回滚。这是把四套异构存储合成一库的全部理由（设计册 ③.1）。
//! 2. **DELETE 一律改失效标记**：本文件没有「删记忆行」的公开 API，只有
//!    [`MemoryStore::supersede`]（失效 + 留取代者）、[`MemoryStore::invalidate`]、
//!    [`tombstone_row`]（系统清理，索引行物理删、记忆行留 tombstone）与
//!    [`MemoryStore::forget`]（**用户显式忘掉**，唯一即时物理删除通道，设计册 ⑥.4 C4）。
//! 3. **读路径零同步写副作用**：召回命中只进进程内聚合表（[`MemoryStore::record_hit`]），
//!    回合结束后由 [`MemoryStore::flush_access`] 批量落库。现状 `tiered.rs:7-13` 自述旧实现
//!    失败根因之一就是「读路径 touch 写副作用污染稳定性」——同一个坑不踩第二次。

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::memory::importance::{self, ImportanceSrc, Scored};
use crate::memory::segment;
use crate::memory::vector;

/// 默认活跃记忆容量上限（C6 容量闸门）。
///
/// 现成先例：`writeback.rs:42-47` 的 1024 条 jsonl 上限、`experience.rs:22-24` 的 1000 行。
/// 取 4096 是因为本表要同时容纳 session/fact/profile 五类，且清理走 tombstone 而不是硬删；
/// **这是起点而非结论**，可通过 [`MemoryStore::set_capacity`] 调整并落台账。
pub const DEFAULT_CAPACITY: usize = 4096;

/// 单轮时间闸门最多 tombstone 的行数（CST-02 巡检与 RPC 共用）。
///
/// 清理是低频动作，一轮扫完全部候选既不会让库更快变干净，又会在一次调用里
/// 写过多台账；分批推进，下一轮继续。
pub const MAINTENANCE_SWEEP_LIMIT: usize = 256;

/// 一次写入的最小输入。
#[derive(Debug, Clone, Default)]
pub struct NewMemory {
    pub kind: String,
    pub text: String,
    pub context_note: String,
    /// 空 = 由 [`segment::keywords`] 现场抽取。
    pub keywords: String,
    /// `None` = 走规则打分。
    pub importance: Option<f64>,
    pub importance_src: ImportanceSrc,
    pub confidence: Option<f64>,
    pub valid_at: Option<i64>,
    pub tier: Option<String>,
    pub agent_id: Option<String>,
    pub session_key: String,
    pub dedup_key: Option<String>,
    pub provenance: String,
    pub source_ids: Vec<Value>,
    /// 额外 meta 片段（`"a":1,"b":"x"` 形式，不含外层大括号）。
    pub meta_patch: Option<String>,
    /// 影子导入回链（迁移与回滚用，正常写入为 `None`）。
    pub legacy: Option<(String, String)>,
    /// 双时态搬运（M2：旧表的失效/删除留痕原样带过来，不重新裁决）。
    pub invalid_at: Option<i64>,
    pub deleted_at: Option<i64>,
    /// 旧行的原始入库时刻（epoch ms）。搬运必须保留它——
    /// 否则「三年前的偏好」会变成「今天刚写的」，新近度与台账时间线全部失真。
    pub created_at_hint: Option<i64>,
    /// 被取代者的**旧库身份**（`legacy_table#legacy_id`）；由
    /// [`resolve_legacy_pointers`] 在导入完成后翻译成新库 id。
    pub legacy_superseded_by: Option<String>,
    /// 显式指定即跳过 L0 门（用户通过工具说「记住这个」时由调用方置 true）。
    pub force: bool,
}

/// 五种 kind 的封闭集（③.2：不得各自解释）。
pub const KINDS: &[&str] = &["session", "fact", "profile", "reflection", "lesson"];
/// 四种 tier 的封闭集。
pub const TIERS: &[&str] = &["transient", "session", "durable", "permanent"];
/// 六种关联类型（③.3）。
pub const LINK_KINDS: &[&str] = &[
    "supersedes",
    "supports",
    "contradicts",
    "derives",
    "refers",
    "co_occurred",
];

/// 写入裁决的六种动作（⑥.1 的表）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteAction {
    Add,
    Update,
    Supersede,
    Duplicate,
    Noop,
    /// L0 门挡掉的闲聊（零写入、零成本）。
    Rejected,
}

/// 一次写入的完整结果（进台账、进 RPC、进测试断言）。
#[derive(Debug, Clone, Serialize)]
pub struct WriteOutcome {
    pub action: WriteAction,
    /// 落点行 id（`Rejected`/`Noop` 时指向既有行或 0）。
    pub id: i64,
    pub superseded: Vec<i64>,
    pub reason: String,
    pub importance: f64,
    pub importance_src: &'static str,
    /// 向量是否落库（false = 该行走词法路，结果里必须可见）。
    pub vector_written: bool,
    pub signals: Vec<&'static str>,
}

/// 一行的读视图（检索层与 RPC 层的共同载体）。
#[derive(Debug, Clone, Serialize)]
pub struct RowView {
    pub id: i64,
    pub kind: String,
    pub text: String,
    pub context_note: String,
    pub keywords: String,
    pub importance: f64,
    pub importance_src: String,
    pub created_at: i64,
    pub last_accessed_at: i64,
    pub access_count: i64,
    pub strength: f64,
    pub valid_at: Option<i64>,
    pub invalid_at: Option<i64>,
    pub superseded_by: Option<i64>,
    pub source_ids: Value,
    pub tier: String,
    pub agent_id: Option<String>,
    pub session_key: String,
    pub dedup_key: String,
    pub provenance: String,
    pub meta: Value,
}

/// 一次打开的读数（供 `memory.layers.status` 一类的观测面使用）。
#[derive(Debug, Clone, Serialize)]
pub struct StoreStats {
    pub rows_total: i64,
    pub rows_active: i64,
    pub rows_invalid: i64,
    pub rows_tombstoned: i64,
    pub by_kind: HashMap<String, i64>,
    pub by_tier: HashMap<String, i64>,
    pub fts_rows: i64,
    pub trigram_rows: i64,
    pub vector_rows: i64,
    pub links: i64,
    pub ledger_rows: i64,
    pub schema_version: i64,
    pub segmenter: String,
    pub vector_state: String,
    pub vector_reason: Option<&'static str>,
    pub embedding_model: Option<String>,
    pub embedding_semantic: bool,
    pub migration_head: u32,
}

/// 索引完整性读数（FTS ghost 检测）。
///
/// 外部内容表之外的独立 FTS 表不会有「JOIN 不上所以看不见」的问题，但**仍会有孤儿**：
/// 写一半回滚、或手工清库。判据是集合差而不是计数相等——计数相等也可能是
/// 「一边少一条、另一边多一条」。
#[derive(Debug, Clone, Serialize)]
pub struct IndexIntegrity {
    pub active_rows: i64,
    pub fts_rows: i64,
    pub trigram_rows: i64,
    pub vector_rows: i64,
    pub fts_orphans: usize,
    pub trigram_orphans: usize,
    pub missing_from_fts: usize,
    pub raw_match_probe_ok: bool,
}

pub struct MemoryStore {
    db: Connection,
    /// 召回命中的进程内聚合（`id → 本轮命中次数`）。落库由 [`Self::flush_access`] 负责。
    touches: Mutex<HashMap<i64, i64>>,
}

/// 一轮记忆生命周期维护的结果（CST-02：容量闸门 + 时间闸门）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct MaintenanceReport {
    pub capacity: crate::memory::curve::CapacityReport,
    pub sweep: crate::memory::curve::SweepReport,
}

impl MemoryStore {
    /// 打开（或创建）记忆库。生产路径唯一入口（会跑 M2 影子导入）。
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("建记忆目录失败: {e}"))?;
        }
        // **必须在 open 之前**注册 sqlite-vec：`sqlite3_auto_extension` 只在连接创建那一刻
        // 被咨询一次，先 open 再注册 = 这条连接永远拿不到 `vec0`，`memory.db` 建库时会
        // 静默跳过向量表，整条进程只剩 L-fts。详见 [`vector::ensure_extension_registered`]
        // （#27a 第三接力实测：同进程第一个库 `init-failed`、第二个 `ready`）。
        vector::ensure_extension_registered();
        let db = Connection::open(path).map_err(|e| format!("打开 memory.db 失败: {e}"))?;
        // 写盘三件套 + **读回实际生效的 journal 模式**（Windows 上 -wal/-shm 被别的进程
        // 占用时 PRAGMA 会静默返回原模式，只看 execute 成功等于自欺，见 persistence 注释）。
        crate::persistence::apply_sqlite_write_pragmas(&db, "memory.db", "NORMAL");
        crate::persistence::harden_private_file(path).map_err(|e| e.to_string())?;
        Self::bootstrap(db, &crate::persistence::migrations::Options::default())
    }

    /// 直接接管一个已有连接（内存库测试 / 上层已持有句柄时用）。
    ///
    /// **不跑 M2 影子导入**：M2 读的是真实用户数据目录，让用例结果取决于本机攒了
    /// 多少历史记忆，既是慢测试也是 flaky 测试。导入路径由 `migrate` 模块的用例
    /// 用临时旧库自己驱动（那才是可核对的）。
    ///
    /// ⚠️ 向量路取决于**这条连接创建时** sqlite-vec 是否已注册（见 [`Self::open`]）。
    /// 调用方若在本进程第一次注册之前就 open 了连接，这里的建表会如实跳过，
    /// 需要向量路的用例请先调 [`vector::ensure_extension_registered`]。
    pub fn from_connection(db: Connection) -> Result<Self, String> {
        Self::bootstrap(
            db,
            &crate::persistence::migrations::Options::without_import(),
        )
    }

    fn bootstrap(
        db: Connection,
        opts: &crate::persistence::migrations::Options,
    ) -> Result<Self, String> {
        let now = crate::cache::now_ms() as i64;
        let report = crate::persistence::migrations::ensure_memory_db_with(&db, now, opts)?;
        if let Some(failed) = &report.failed {
            // 迁移失败**不阻断进程**（旧路径照常工作），但必须响亮：
            // 一个半成品的新库比没有新库更危险。
            tracing::error!(
                step = %failed.step,
                error = %failed.error,
                "memory.db 迁移未完成；本次只读可用，写入路径请查 migration_failed.json"
            );
        }
        // 默认嵌入模型登记（幂等）：让 `embedding_registry` 从第一行起就有可信口径。
        let spec = vector::current_embedder().model();
        let registered = vector::register_model(&db, &spec, true, now);
        if let Err(e) = registered {
            // 把「迁移停在哪一步」一起报出来：只说「no such table」会让人去查
            // registry 的 DDL，而真凶在更早失败的迁移步上（现场必须自己会说话）。
            let hint = report
                .failed
                .as_ref()
                .map(|f| format!("（迁移未完成于 {}: {}）", f.step, f.error))
                .unwrap_or_default();
            return Err(format!("{e}{hint}"));
        }
        if vector::meta_stamp(&db, vector::VECTOR_MODEL_KEY).is_none() {
            match crate::memory::schema::ddl_of(&db, crate::memory::schema::VEC_TABLE) {
                // 补写表级戳记。**不能**再加 `vector_state().usable()` 这个前置条件：
                // 「缺戳记」本身就是 `Stale` 的判据之一，用它当条件等于自锁——
                // 表永远停在缺戳记状态、向量路永远降级，而且没人报错。
                // 只认维度：维度对不上说明这张表是别的模型建的，交给 M3 重建，不盖章。
                Some(sql) if sql.contains(&format!("float[{}]", spec.dim)) => {
                    vector::stamp_model(&db, &spec)?;
                }
                Some(_) => tracing::warn!(
                    model = %spec.model_id,
                    dim = spec.dim,
                    "memory.db：向量表维度与当前嵌入口径不符，不补戳记（等 M3 重建）"
                ),
                // 向量表不存在 = sqlite-vec 不可用，本来就按 ④.3 的 L-fts 跑，无需戳记。
                None => {}
            }
        }
        // 分词口径戳记（M3 的触发条件）。
        db.execute(
            "INSERT INTO meta (key, value) VALUES ('segment_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![segment::segmenter_version()],
        )
        .map_err(|e| format!("写 segment_version 失败: {e}"))?;
        Ok(Self {
            db,
            touches: Mutex::new(HashMap::new()),
        })
    }

    pub fn conn(&self) -> &Connection {
        &self.db
    }

    /// 当前分词口径与库里记录的是否一致（不一致 = 索引必须重算，见 M3）。
    pub fn segment_version_drift(&self) -> bool {
        vector::meta_stamp(&self.db, "segment_version").as_deref()
            != Some(segment::segmenter_version())
    }

    // ── 写入管线 ────────────────────────────────────────────────

    /// **主写入入口**：extract → 保守 update（DELETE 改失效标记）。
    ///
    /// 顺序：L0 门控 → 同 dedup_key 取活跃行 → [`crate::memory::temporal`] 裁决
    /// → 落地动作 → 索引与台账同事务。
    ///
    /// 模型调用次数：**0**（L0/L2 档）。L1 档的精化由调用方在 `importance` /
    /// `refiner` 上体现，本函数不碰网络（设计册 ⑥.1 的预算 ≤2 次/轮由上层记账）。
    pub fn write(
        &self,
        req: &NewMemory,
        refiner: Option<&dyn importance::Refiner>,
    ) -> Result<WriteOutcome, String> {
        let now = crate::cache::now_ms() as i64;
        self.write_at(req, refiner, now)
    }

    /// 显式传时刻的版本：衰减、有效区间、台账都要能被测试钉住，
    /// 读实时时钟的写入路径只能靠 sleep 或放宽断言（同 `promote::Entry::at` 的取舍）。
    pub fn write_at(
        &self,
        req: &NewMemory,
        refiner: Option<&dyn importance::Refiner>,
        now: i64,
    ) -> Result<WriteOutcome, String> {
        if !KINDS.contains(&req.kind.as_str()) {
            return Err(format!("非法 kind = {}（五值封闭）", req.kind));
        }
        let text = req.text.trim();
        if text.is_empty() {
            return Err("空文本不写入".to_string());
        }
        let scored = self.score_for(req, refiner, text);

        // ── L0 门控（零模型成本，默认生效）────────────────────────
        if !scored.write && !req.force {
            return Ok(WriteOutcome {
                action: WriteAction::Rejected,
                id: 0,
                superseded: Vec::new(),
                reason: format!(
                    "L0 门：重要度 {:.3} < {:.2}，闲聊不入库",
                    scored.score,
                    importance::WRITE_FLOOR
                ),
                importance: scored.score,
                importance_src: scored.src.as_str(),
                vector_written: false,
                signals: scored.signals.clone(),
            });
        }

        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut meta_patch = importance::meta_patch(&scored);
        if let Some(extra) = &req.meta_patch {
            meta_patch.push(',');
            meta_patch.push_str(extra);
        }
        let valid_at = match (req.valid_at, scored.signals.contains(&"amount-or-date")) {
            (Some(v), _) => Some(v),
            (None, true) => Some(now),
            (None, false) => None,
        };
        if valid_at.is_some() && req.valid_at.is_none() {
            meta_patch.push_str(",\"time_inferred\":true");
        }
        if let Some(c) = scored.confidence_value() {
            meta_patch.push_str(&format!(",\"confidence\":{c:.4}"));
        }
        let tier = req
            .tier
            .clone()
            .unwrap_or_else(|| importance::tier_for(scored.score, &req.kind).to_string());
        if !TIERS.contains(&tier.as_str()) {
            return Err(format!("非法 tier = {tier}"));
        }

        // ── 取同 dedup_key 的活跃行做冲突裁决 ─────────────────────
        let mut existing = req
            .dedup_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .map(|k| find_by_dedup_key(&tx, k, req.agent_id.as_deref()))
            .transpose()?
            .unwrap_or_default();
        if existing.is_empty() {
            // 无主题键时的逐字判重（⑥.1 的 DUPLICATE）
            existing = find_exact_active(&tx, text, req.agent_id.as_deref())?;
        }
        if existing.is_empty() {
            // 还是没有 → 看最近窗口里有没有「新句的开头那一句」（③.3 的 supersedes 链）。
            // 命中的行不带主题键，所以后面走 temporal 裁决（SUPERSEDE），不走原地替换。
            existing = find_recent_prefix_active(&tx, text, req.agent_id.as_deref())?;
        }

        // ── **先**跑 temporal 裁决，再谈文本重叠（⑥.4 裁决序：置信→证据→生效时间→id）──
        // 为什么这个顺序是契约的一部分：文本重叠只回答「像不像同一件事」，不回答
        // 「该信谁」。让重叠率先裁决，低置信候选就会把高置信旧事实原地改掉（旧值只留在
        // 版本表里），设计册要的 NOOP（候选落败、不留行）永远到不了。
        let cand_key = req.dedup_key.as_deref().unwrap_or("");
        let verdict = existing.first().map(|_| {
            let candidate = crate::memory::temporal::Fact::new(
                CANDIDATE_FACT_ID, // 占位：裁决只看相对强弱，落库后用真实 id 建链
                subject_of(cand_key),
                predicate_of(cand_key),
                text,
                (valid_at.unwrap_or(now) / 1000).max(0),
                scored.confidence_value().unwrap_or(0.6),
            )
            .with_evidence(
                if req.provenance.is_empty() {
                    "agent"
                } else {
                    &req.provenance
                },
                text,
                now / 1000,
            );
            crate::memory::temporal::resolve(&rows_to_facts(&existing), &candidate)
        });
        // 候选落败 = 旧事实赢 → 既不 UPDATE 也不 ADD，直接送走（NOOP）。
        let candidate_loses = verdict
            .as_ref()
            .is_some_and(|v| v.inserted != Some(CANDIDATE_FACT_ID));

        let mut outcome = WriteOutcome {
            action: WriteAction::Add,
            id: 0,
            superseded: Vec::new(),
            reason: String::new(),
            importance: scored.score,
            importance_src: scored.src.as_str(),
            vector_written: false,
            signals: scored.signals.clone(),
        };

        match existing.first() {
            // 完全同值 → DUPLICATE：不新增，只累计命中（⑥.1）
            Some(prev) if same_value(prev, text) => {
                tx.execute(
                    "UPDATE memory SET meta = json_patch(meta, json_object('repeat_count', COALESCE(json_extract(meta,'$.repeat_count'),0)+1)),
                            last_accessed_at = ?2
                     WHERE id = ?1",
                    rusqlite::params![prev.id, now],
                )
                .map_err(|e| format!("累计重复计数失败: {e}"))?;
                ledger(
                    &tx,
                    now,
                    "write.duplicate",
                    &format!("memory:{}", prev.id),
                    "同 dedup_key 同值，只累计不新增",
                    "{}",
                )?;
                outcome.action = WriteAction::Duplicate;
                outcome.id = prev.id;
                outcome.reason = "duplicate".to_string();
                tx.commit().map_err(|e| e.to_string())?;
                return Ok(outcome);
            }
            // 同 key 且是**修订** → 保守 UPDATE（同主语同谓语才改文本，旧值进 memory_version）
            Some(prev)
                if !candidate_loses
                    && can_conservative_update(
                        prev,
                        text,
                        req.dedup_key.as_deref().unwrap_or(""),
                    ) =>
            {
                let diff = line_diff(&prev.text, text);
                record_version(
                    &tx,
                    &format!("memory:{}", prev.id),
                    "applied",
                    &prev.text,
                    text,
                    &diff,
                    &req.source_ids,
                    scored.confidence_value().unwrap_or(0.6),
                    "agent",
                    "conservative update",
                    now,
                )?;
                let seg = index_text(text, &segment::keywords(text, 8).join(" "));
                tx.execute(
                    "UPDATE memory SET text = ?2, keywords = ?3, meta = ?4, last_accessed_at = last_accessed_at
                     WHERE id = ?1",
                    rusqlite::params![
                        prev.id,
                        text,
                        segment::keywords(text, 8).join(" "),
                        merge_meta(&prev.meta_text, &meta_patch)
                    ],
                )
                .map_err(|e| format!("保守更新失败: {e}"))?;
                tx.execute(
                    "UPDATE memory_fts SET seg_text = ?2 WHERE memory_id = ?1",
                    rusqlite::params![prev.id, seg],
                )
                .map_err(|e| format!("更新词法索引失败: {e}"))?;
                if crate::memory::schema::object_exists(&tx, "memory_trig").unwrap_or(false) {
                    tx.execute(
                        "UPDATE memory_trig SET text = ?2 WHERE memory_id = ?1",
                        rusqlite::params![prev.id, text],
                    )
                    .map_err(|e| format!("更新 trigram 索引失败: {e}"))?;
                }
                // 文本变了，向量必须跟着走；嵌入不可用时旧向量**删除**而不是留着冒充新口径。
                crate::memory::vector::remove(&tx, prev.id)?;
                outcome.vector_written = match crate::memory::vector::current_embedder().embed(text)
                {
                    Some(v) => crate::memory::vector::upsert(
                        &tx,
                        prev.id,
                        &prev_kind(&tx, prev.id)?,
                        &prev_tier(&tx, prev.id)?,
                        &v,
                    )?,
                    None => false,
                };
                outcome.action = WriteAction::Update;
                outcome.id = prev.id;
                outcome.reason =
                    "same subject+predicate & high word overlap → text replaced, old value in memory_version"
                        .to_string();
                ledger(
                    &tx,
                    now,
                    "write.update",
                    &format!("memory:{}", prev.id),
                    &outcome.reason,
                    "{}",
                )?;
                tx.commit().map_err(|e| e.to_string())?;
                return Ok(outcome);
            }
            // 同 key 且值也变了 → 交给 temporal 台账裁决（⑥.4：只失效不删除）
            Some(_) => {
                let verdict = verdict.expect("existing 非空时上面已算过裁决");
                if verdict.kind == crate::memory::temporal::ConflictKind::Duplicate {
                    outcome.action = WriteAction::Duplicate;
                    outcome.id = verdict.winner.map(|w| w as i64).unwrap_or(0);
                    outcome.reason = verdict.reason;
                    tx.commit().map_err(|e| e.to_string())?;
                    return Ok(outcome);
                }
                let inserted = verdict.inserted == Some(CANDIDATE_FACT_ID);
                meta_patch.push_str(&format!(
                    ",\"conflict\":\"{}\"",
                    lowercase_kind(&verdict.kind)
                ));
                let id = insert_row(
                    &tx,
                    req,
                    text,
                    &meta_patch,
                    scored.score,
                    &scored,
                    &tier,
                    valid_at,
                    now,
                )?;
                let superseded = if inserted {
                    apply_supersede(
                        &tx,
                        &verdict.superseded,
                        id,
                        valid_at.unwrap_or(now),
                        now,
                        &verdict.reason,
                    )?
                } else {
                    Vec::new()
                };
                outcome.id = if inserted {
                    id
                } else {
                    verdict.winner.map(|w| w as i64).unwrap_or(0)
                };
                outcome.superseded = superseded;
                outcome.reason = verdict.reason;
                if inserted {
                    outcome.action = if outcome.superseded.is_empty() {
                        WriteAction::Add
                    } else {
                        WriteAction::Supersede
                    };
                    outcome.vector_written = index_row(&tx, id, &req.kind, &tier, text)?;
                } else {
                    // 候选落败：不留行（temporal 已给出胜者），并回滚这一步的 INSERT，
                    // 否则库里会多一条「谁也看不见」的活跃记忆。
                    outcome.action = WriteAction::Noop;
                    tx.execute("DELETE FROM memory WHERE id = ?1", [id])
                        .map_err(|e| e.to_string())?;
                }
                ledger(
                    &tx,
                    now,
                    match outcome.action {
                        WriteAction::Supersede => "write.supersede",
                        WriteAction::Add => "write.add",
                        _ => "write.noop",
                    },
                    &format!("memory:{}", outcome.id),
                    &outcome.reason,
                    &json!({ "superseded": outcome.superseded }).to_string(),
                )?;
                tx.commit().map_err(|e| e.to_string())?;
                return Ok(outcome);
            }
            None => {}
        }

        // ── ADD（含无 dedup_key 的自由文本）───────────────────────
        let id = insert_row(
            &tx,
            req,
            text,
            &meta_patch,
            scored.score,
            &scored,
            &tier,
            valid_at,
            now,
        )?;
        outcome.vector_written = index_row(&tx, id, &req.kind, &tier, text)?;
        outcome.action = WriteAction::Add;
        outcome.id = id;
        outcome.reason = "add".to_string();
        ledger(&tx, now, "write.add", &format!("memory:{id}"), "新行", "{}")?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(outcome)
    }

    fn score_for(
        &self,
        req: &NewMemory,
        refiner: Option<&dyn importance::Refiner>,
        text: &str,
    ) -> ScoredOut {
        let mut s = match req.importance {
            Some(v) => ScoredOut {
                inner: Scored {
                    score: v.clamp(0.0, 1.0),
                    src: req.importance_src,
                    signals: vec!["caller-specified"],
                    refined: None,
                    refine_note: None,
                    write: true,
                },
                confidence: req.confidence,
            },
            None => ScoredOut {
                inner: importance::score(text, refiner),
                confidence: req.confidence,
            },
        };
        if s.confidence.is_none() {
            // 无来源指针的自述给 0.6（与经验层现状同口径），有指针的按指针条数上浮。
            let evidence_bonus = (req.source_ids.len() as f64 * 0.05).min(0.2);
            s.confidence = Some((0.6 + evidence_bonus).min(0.95));
        }
        s
    }

    // ── 失效 / 取代 / 删除 ─────────────────────────────────────

    /// 显式取代（不经过写入管线时也能用）：旧行失效 + 建 `supersedes` 链。
    pub fn supersede(
        &self,
        old_id: i64,
        new_id: i64,
        reason: &str,
        now: i64,
    ) -> Result<(), String> {
        if old_id == new_id {
            return Err("不能取代自己".to_string());
        }
        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        let changed = tx
            .execute(
                "UPDATE memory SET invalid_at = COALESCE(invalid_at, ?2), superseded_by = ?3
                 WHERE id = ?1 AND deleted_at IS NULL",
                rusqlite::params![old_id, now, new_id],
            )
            .map_err(|e| format!("标记失效失败: {e}"))?;
        if changed == 0 {
            return Err(format!("memory:{old_id} 不存在或已 tombstone"));
        }
        add_link(&tx, old_id, new_id, "supersedes", 1.0, reason, now)?;
        ledger(
            &tx,
            now,
            "write.supersede",
            &format!("memory:{old_id}"),
            reason,
            &json!({"by": new_id}).to_string(),
        )?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 只标失效（现实里这件事不再为真，但没有取代者）。「搬家后旧地址失效」就是这一类。
    pub fn invalidate(
        &self,
        id: i64,
        valid_until: i64,
        reason: &str,
        now: i64,
    ) -> Result<(), String> {
        let changed = self
            .db
            .execute(
                "UPDATE memory SET invalid_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                rusqlite::params![id, valid_until],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err(format!("memory:{id} 不存在或已 tombstone"));
        }
        ledger(
            self.conn(),
            now,
            "write.invalidate",
            &format!("memory:{id}"),
            reason,
            "{}",
        )
    }

    /// **用户显式忘掉**：唯一即时物理删除通道（设计册 ⑥.4 C4①）。
    ///
    /// 连带处理：索引行物理删；指向本行的 `superseded_by` 置 NULL 并留台账——
    /// 留着悬空指针会让「谁取代了谁」的链条在 UI 上指向不存在的行。
    pub fn forget(&self, id: i64, reason: &str, now: i64) -> Result<bool, String> {
        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        let present: Option<i64> = tx
            .query_row("SELECT id FROM memory WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if present.is_none() {
            return Ok(false);
        }
        remove_index_rows(&tx, id)?;
        let dangling = tx
            .execute(
                "UPDATE memory SET superseded_by = NULL WHERE superseded_by = ?1",
                [id],
            )
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM memory_link WHERE src = ?1 OR dst = ?1", [id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM memory WHERE id = ?1", [id])
            .map_err(|e| e.to_string())?;
        ledger(
            &tx,
            now,
            "lifecycle.forget",
            &format!("memory:{id}"),
            reason,
            &json!({ "dangling_refs_cleared": dangling }).to_string(),
        )?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    // ── 关联 ──────────────────────────────────────────────────

    pub fn add_link(
        &self,
        src: i64,
        dst: i64,
        kind: &str,
        weight: f64,
        evidence: &str,
        now: i64,
    ) -> Result<(), String> {
        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        add_link(&tx, src, dst, kind, weight, evidence, now)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 沿链扩展一跳（③.3 的检索用法：向量找种子 → 扩展一跳）。
    ///
    /// 只走**活跃**行，且 `contradicts` 不扩展（矛盾邻居一起注入等于把冲突丢给模型）。
    pub fn expand_one_hop(&self, seeds: &[i64], limit: usize) -> Result<Vec<i64>, String> {
        if seeds.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; seeds.len()].join(",");
        let sql = format!(
            "SELECT DISTINCT l.dst FROM memory_link l
             JOIN memory m ON m.id = l.dst
             WHERE l.src IN ({placeholders}) AND l.kind != 'contradicts'
               AND m.deleted_at IS NULL AND m.invalid_at IS NULL AND m.superseded_by IS NULL
             LIMIT ?{}",
            seeds.len() + 1
        );
        let mut stmt = self.db.prepare(&sql).map_err(|e| e.to_string())?;
        let mut params: Vec<&dyn rusqlite::ToSql> =
            seeds.iter().map(|i| i as &dyn rusqlite::ToSql).collect();
        params.push(&limit);
        let ids = stmt
            .query_map(params.as_slice(), |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect();
        Ok(ids)
    }

    // ── 命中聚合与落库（⑥.2.1 无副作用读路径）──────────────────

    /// 记录一次召回命中：**只进内存**，不写库。
    pub fn record_hit(&self, ids: &[i64]) {
        let mut guard = self.touches.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            *guard.entry(*id).or_insert(0) += 1;
        }
    }

    /// 回合结束后批量落库（幂等：同一进程内重复 flush 不会重复累加）。
    ///
    /// 冻结行不更新（C1）；`strength` 走 [`crate::memory::curve::on_hit`]。
    pub fn flush_access(&self, now: i64) -> Result<usize, String> {
        let pending: Vec<(i64, i64)> = {
            let mut guard = self.touches.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().collect()
        };
        if pending.is_empty() {
            return Ok(0);
        }
        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut applied = 0usize;
        for (id, hits) in pending {
            let row: Option<(f64, i64, Option<i64>, Option<i64>)> = tx
                .query_row(
                    "SELECT strength, access_count, invalid_at, superseded_by
                     FROM memory WHERE id = ?1 AND deleted_at IS NULL",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((strength, access, invalid, superseded)) = row else {
                continue;
            };
            let frozen = crate::memory::curve::is_frozen(invalid, superseded);
            // 同一回合命中多次只算一次强度推进（否则一轮召回就能把 strength 顶到上限，
            // 「越用越牢」会变成「越查越牢」）；但 access_count 如实累加命中数。
            let (s, _) = crate::memory::curve::on_hit(strength, access, frozen);
            let a = if frozen {
                access
            } else {
                access.saturating_add(hits.max(1))
            };
            tx.execute(
                "UPDATE memory SET strength = ?2, access_count = ?3, last_accessed_at = ?4 WHERE id = ?1",
                rusqlite::params![id, s, a, now],
            )
            .map_err(|e| format!("落命中计数失败: {e}"))?;
            applied += 1;
        }
        if applied > 0 {
            ledger(
                &tx,
                now,
                "recall.touch",
                "memory.db",
                "回合结束后批量落命中计数",
                &json!({"rows": applied}).to_string(),
            )?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(applied)
    }

    // ── 读路径 ────────────────────────────────────────────────

    pub fn get(&self, id: i64) -> Result<Option<RowView>, String> {
        let mut stmt = self
            .db
            .prepare(&format!("SELECT {} FROM memory WHERE id = ?1", ROW_COLUMNS))
            .map_err(|e| e.to_string())?;
        let row = stmt
            .query_map([id], map_row)
            .map_err(|e| e.to_string())?
            .next()
            .and_then(|x| x.ok());
        Ok(row)
    }

    /// 活跃行列表（按 tier 越持久、创建越晚越前；只给观测面与测试用）。
    pub fn list_active(&self, kind: Option<&str>, limit: usize) -> Result<Vec<RowView>, String> {
        let sql = format!(
            "SELECT {ROW_COLUMNS} FROM memory
             WHERE deleted_at IS NULL AND invalid_at IS NULL AND superseded_by IS NULL
               AND (?1 IS NULL OR kind = ?1)
             ORDER BY created_at DESC, id DESC LIMIT ?2"
        );
        let mut stmt = self.db.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params![kind, limit as i64], map_row)
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect();
        Ok(rows)
    }

    pub fn stats(&self) -> Result<StoreStats, String> {
        let by_kind = group_counts(&self.db, "kind")?;
        let by_tier = group_counts(&self.db, "tier")?;
        let scalar = |sql: &str| -> i64 { self.db.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        let state = vector::vector_state(&self.db);
        let spec = vector::active_model(&self.db)?;
        Ok(StoreStats {
            rows_total: scalar("SELECT COUNT(*) FROM memory"),
            rows_active: scalar("SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL AND invalid_at IS NULL AND superseded_by IS NULL"),
            rows_invalid: scalar("SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL AND (invalid_at IS NOT NULL OR superseded_by IS NOT NULL)"),
            rows_tombstoned: scalar("SELECT COUNT(*) FROM memory WHERE deleted_at IS NOT NULL"),
            by_kind,
            by_tier,
            fts_rows: scalar("SELECT COUNT(*) FROM memory_fts"),
            trigram_rows: if crate::memory::schema::object_exists(&self.db, "memory_trig").unwrap_or(false) { scalar("SELECT COUNT(*) FROM memory_trig") } else { 0 },
            vector_rows: vector::count(&self.db),
            links: scalar("SELECT COUNT(*) FROM memory_link"),
            ledger_rows: scalar("SELECT COUNT(*) FROM memory_ledger"),
            // `meta.value` 是 TEXT 列，rusqlite 不会把 '1' 静默转成整数（严格类型转换，
            // 报 InvalidColumnType 后被 `unwrap_or(0)` 吞掉）——不 CAST 就会永远读到 0，
            // 「schema 版本」这个观测面自己先失真。
            schema_version: scalar(
                "SELECT CAST(COALESCE((SELECT value FROM meta WHERE key = 'schema_version'),'0') AS INTEGER)",
            ),
            segmenter: segment::segmenter_version().to_string(),
            vector_state: state.label().to_string(),
            vector_reason: state.reason(),
            embedding_model: spec.as_ref().map(|s| s.model_id.clone()),
            embedding_semantic: spec.map(|s| s.semantic).unwrap_or(false),
            migration_head: crate::persistence::migrations::head(&self.db).unwrap_or(0),
        })
    }

    /// 索引完整性对账（ghost / orphan / 漏索引）。
    pub fn index_integrity(&self) -> Result<IndexIntegrity, String> {
        let active_ids = id_set(&self.db, "SELECT id FROM memory WHERE deleted_at IS NULL")?;
        let fts_ids = id_set(&self.db, "SELECT memory_id FROM memory_fts")?;
        let trig_ids = id_set(&self.db, "SELECT memory_id FROM memory_trig").unwrap_or_default();
        let raw_probe = self
            .db
            .query_row(
                "SELECT COUNT(*) FROM memory_fts WHERE memory_fts MATCH '记'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .is_ok();
        Ok(IndexIntegrity {
            active_rows: active_ids.len() as i64,
            fts_rows: fts_ids.len() as i64,
            trigram_rows: trig_ids.len() as i64,
            vector_rows: vector::count(&self.db),
            fts_orphans: fts_ids.difference(&active_ids).count(),
            trigram_orphans: trig_ids.difference(&active_ids).count(),
            missing_from_fts: active_ids.difference(&fts_ids).count(),
            raw_match_probe_ok: raw_probe,
        })
    }

    /// 重建索引（M3 的入口；口径换代后必须调它）。
    pub fn rebuild_indexes(
        &self,
        now: i64,
    ) -> Result<crate::memory::migrate::IndexRebuildReport, String> {
        crate::memory::migrate::rebuild_indexes(&self.db, now)
    }

    /// 让向量索引跟上当前嵌入后端（换模型后调用）。
    pub fn sync_vector_index(
        &self,
        batch_limit: Option<usize>,
    ) -> Result<vector::RebuildVectorsReport, String> {
        vector::rebuild_vectors(&self.db, batch_limit, &|| false)
    }

    pub fn set_capacity(&self, max_active: usize, now: i64) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO meta (key, value) VALUES ('capacity', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [max_active.to_string()],
            )
            .map_err(|e| e.to_string())?;
        ledger(
            self.conn(),
            now,
            "config.capacity",
            "memory.db",
            "容量闸门调整",
            &json!({"max_active": max_active}).to_string(),
        )
    }

    pub fn capacity(&self) -> usize {
        vector::meta_stamp(&self.db, "capacity")
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_CAPACITY)
    }

    /// 生命周期维护入口（CST-02）：容量闸门 + 时间闸门各跑一轮。
    ///
    /// 幂等、可重复调用；两条闸门分别落 `lifecycle.capacity` / `lifecycle.sweep`
    /// 台账。生产调用方：网关启动后的低频巡检（`memory::maintenance`）。
    /// 这是内部 Rust API，不是已声明的 JSON-RPC 方法；在此之前这两个函数只有
    /// 单测调用，`set_capacity` 写进去的容量是个没人读的数字。
    pub fn maintain(&self, now_ms: i64) -> Result<MaintenanceReport, String> {
        let capacity = crate::memory::curve::enforce_capacity(&self.db, self.capacity(), now_ms)?;
        let sweep = crate::memory::curve::sweep(&self.db, MAINTENANCE_SWEEP_LIMIT, now_ms)?;
        Ok(MaintenanceReport { capacity, sweep })
    }
}

/// [`Scored`] + 置信度的组合（写侧的内部类型，不外露以免和 ⑦ 的置信升降混名）。
struct ScoredOut {
    inner: Scored,
    confidence: Option<f64>,
}

impl ScoredOut {
    fn confidence_value(&self) -> Option<f64> {
        self.confidence
    }
}

impl std::ops::Deref for ScoredOut {
    type Target = Scored;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

pub const ROW_COLUMNS: &str = "id, kind, text, context_note, keywords, importance, importance_src,
  created_at, last_accessed_at, access_count, strength, valid_at, invalid_at, superseded_by,
  source_ids, tier, agent_id, session_key, dedup_key, provenance, meta";

/// 行映射（检索层共用同一份列序，避免两处各写一遍 `ROW_COLUMNS` 的下标）。
pub fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RowView> {
    let meta_text: String = r.get(20)?;
    let meta = serde_json::from_str::<Value>(&meta_text).unwrap_or_else(|_| json!({}));
    let source_ids =
        serde_json::from_str::<Value>(&r.get::<_, String>(14)?).unwrap_or_else(|_| json!([]));
    Ok(RowView {
        id: r.get(0)?,
        kind: r.get(1)?,
        text: r.get(2)?,
        context_note: r.get(3)?,
        keywords: r.get(4)?,
        importance: r.get(5)?,
        importance_src: r.get(6)?,
        created_at: r.get(7)?,
        last_accessed_at: r.get(8)?,
        access_count: r.get(9)?,
        strength: r.get(10)?,
        valid_at: r.get(11)?,
        invalid_at: r.get(12)?,
        superseded_by: r.get(13)?,
        source_ids,
        tier: r.get(15)?,
        agent_id: r.get(16)?,
        session_key: r.get(17)?,
        dedup_key: r.get(18)?,
        provenance: r.get(19)?,
        meta,
    })
}

/// 冲突裁决的输入：一条主题键下的活跃行。
struct ActiveRow {
    id: i64,
    text: String,
    meta_text: String,
    dedup_key: String,
    valid_at: Option<i64>,
    confidence: f64,
}

/// 带主题键的**活跃行**（冲突裁决的输入）。
///
/// 按 `memory.subject`（= `dedup_key` 中 `=` 之前的主语）查，而不是按完整
/// `dedup_key` 查。差别就是这次收口要修的那件事：调用方给的键普遍是
/// `城市=杭州` 形态，值一变键就变了，于是「换城市」查不到前一行，
/// 库里同时留着两条活跃事实——设计册 ⑥.4 要治的正是它（[`predicate_of`] 注释同源）。
/// 主语列由 schema 以生成列维护并带偏索引（`idx_mem_subject`），不靠调用方自觉。
fn find_by_dedup_key(
    conn: &Connection,
    key: &str,
    agent_id: Option<&str>,
) -> Result<Vec<ActiveRow>, String> {
    let subject = subject_of(key);
    if subject.is_empty() {
        return Ok(Vec::new());
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, text, meta, dedup_key, valid_at, COALESCE(json_extract(meta,'$.confidence'), 0.6)
             FROM memory
             WHERE subject = ?1 AND deleted_at IS NULL
               AND invalid_at IS NULL AND superseded_by IS NULL
               AND (?2 IS NULL OR agent_id IS ?2)
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![subject, agent_id], |r| {
            Ok(ActiveRow {
                id: r.get(0)?,
                text: r.get(1)?,
                meta_text: r.get(2)?,
                dedup_key: r.get(3)?,
                valid_at: r.get(4)?,
                confidence: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

fn same_value(prev: &ActiveRow, text: &str) -> bool {
    crate::memory::temporal::normalize_part(&prev.text)
        == crate::memory::temporal::normalize_part(text)
}

/// 同一条陈述的**修订**（而非换了个值）的判据。
///
/// 设计册 ⑥.1 允许保守 UPDATE 的条件是「同 dedup_key 或同主语+同谓语」。
/// 但同 key 之下还有两种截然不同的输入：
/// - 「db_url=sqlite:/a.db」→「db_url=sqlite:/a.db?mode=ro」：**同一件事说得更准** → UPDATE；
/// - 「城市=杭州」→「城市=上海」：**事实变了** → 必须 SUPERSEDE，否则「以前住哪」就查不到了
///   （双时态的全部价值在此，⑥.4 C3）。
///
/// 两者用**实词重叠率**区分：重叠够高视为修订。阈值 0.5 = 「一半以上用词还在」，
/// 是一个可单测、可解释的界线，不是从模型里抽出来的印象。
fn is_refinement(prev_text: &str, new_text: &str) -> bool {
    let prev_words = crate::memory::lexical::content_words(prev_text);
    let new_words = crate::memory::lexical::content_words(new_text);
    if new_words.is_empty() {
        return false;
    }
    let shared = crate::memory::lexical::shared_content_words(&prev_words, &new_words) as f64;
    (shared / new_words.len() as f64) >= REFINEMENT_OVERLAP
}

/// 保守 UPDATE 的准入门槛（见 [`is_refinement`]）。
///
/// `cand_key` 是**候选自己带来**的主题键（自由文本写入时为空串）。
fn can_conservative_update(prev: &ActiveRow, text: &str, cand_key: &str) -> bool {
    // ⑥.1 的 UPDATE 条件写得很死：**同 `dedup_key` 或同主语+同谓语**。主语不同即不成立：
    // 没有主题键的自由文本不满足任何一种，因此不得走「原地替换原文」——原文一旦被换掉，
    // 「以前说过什么」就只剩版本表，检索与审计面都不再是双时态（⑥.4 C3）。
    // 自由文本的加长版走 SUPERSEDE（新行 + 旧行失效），键与值也不会被拆散。
    let cand_subject = subject_of(cand_key);
    !cand_subject.is_empty()
        && cand_subject == subject_of(&prev.dedup_key)
        // 新值太短多半是抽取错误，不该把一条长记忆替换成三个字。
        && text.chars().count() >= 8
        && is_refinement(&prev.text, text)
}

/// 前缀取代链的最小长度（字符）：短于一句话的碎片不值得建链。
///
/// 与 [`can_conservative_update`] 的「新值 ≥ 8 字」同一条纪律：太短的行多半是抽取残留，
/// 拿它当「同一条陈述的前半句」会把两条偶然开头相同的记忆并成一条链（静默丢数据）。
pub const PREFIX_CHAIN_MIN_CHARS: usize = 8;

/// 修订重叠阈值：新句实词里至少一半在原句中出现过。
pub const REFINEMENT_OVERLAP: f64 = 0.5;

fn subject_of(key: &str) -> String {
    key.split('=').next().unwrap_or(key).trim().to_string()
}

/// 主题键 `subject=value` 在 temporal 里的谓语。
///
/// 谓语**固定为 `value`**：本表的 `dedup_key` 表达的是「某个主语当前的取值」，
/// 不是自然语言的关系谓词。硬把值的首词当谓语，会把「城市=杭州」拆成
/// 主语「城市」+ 谓语「杭州」——换城市就成了另一个 scope，两条同时活跃，
/// 模型只能自己猜该信哪个（正是设计册 ⑥.4 要修的病）。
fn predicate_of(key: &str) -> &'static str {
    if key.contains('=') {
        "value"
    } else {
        ""
    }
}

fn rows_to_facts(rows: &[ActiveRow]) -> Vec<crate::memory::temporal::Fact> {
    rows.iter()
        .map(|r| {
            crate::memory::temporal::Fact::new(
                r.id as u64,
                subject_of(&r.dedup_key),
                predicate_of(&r.dedup_key),
                &r.text,
                (r.valid_at.unwrap_or(0) / 1000).max(0),
                r.confidence,
            )
        })
        .collect()
}

/// 候选事实在裁决里的临时 id。
///
/// 取 `u64::MAX` 而不是「先看行数再编号」：`memory.id` 是 AUTOINCREMENT 的正整数，
/// 永远碰不到这个值，因此裁决结果里「插入 / 落败」的判定不依赖任何计数。
pub const CANDIDATE_FACT_ID: u64 = u64::MAX;

/// 把 temporal 裁决的失效名单落到 `memory` 表上（只失效不删除，⑥.4）。
fn apply_supersede(
    tx: &Connection,
    losers: &[u64],
    winner_id: i64,
    close_at: i64,
    now: i64,
    reason: &str,
) -> Result<Vec<i64>, String> {
    let mut applied = Vec::new();
    for loser in losers {
        let id = *loser as i64;
        if id == winner_id {
            continue;
        }
        let changed = tx
            .execute(
                "UPDATE memory SET invalid_at = COALESCE(invalid_at, ?2), superseded_by = ?3
                 WHERE id = ?1 AND deleted_at IS NULL",
                rusqlite::params![id, close_at, winner_id],
            )
            .map_err(|e| format!("标记失效失败: {e}"))?;
        if changed > 0 {
            add_link(tx, id, winner_id, "supersedes", 1.0, reason, now)?;
            applied.push(id);
        }
    }
    Ok(applied)
}

fn lowercase_kind(k: &crate::memory::temporal::ConflictKind) -> String {
    format!("{k:?}").to_lowercase()
}

fn merge_meta(base: &str, patch: &str) -> String {
    if patch.is_empty() {
        return base.to_string();
    }
    let trimmed = base.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let body = &trimmed[1..trimmed.len() - 1];
        if body.trim().is_empty() {
            format!("{{{patch}}}")
        } else {
            format!("{{{body},{patch}}}")
        }
    } else {
        format!("{{{patch}}}")
    }
}

fn index_text(text: &str, keywords: &str) -> String {
    let mut seg = segment::segment(text);
    if !keywords.trim().is_empty() {
        // 事实增强 key（④.5）：关键词重复一遍，让「用户记得原词」的查询更容易走词法路。
        seg.push(' ');
        seg.push_str(keywords.trim());
    }
    seg
}

#[allow(clippy::too_many_arguments)]
fn insert_row(
    tx: &Connection,
    req: &NewMemory,
    text: &str,
    meta_patch: &str,
    score: f64,
    scored: &ScoredOut,
    tier: &str,
    valid_at: Option<i64>,
    now: i64,
) -> Result<i64, String> {
    let keywords = if req.keywords.trim().is_empty() {
        segment::keywords(text, 8).join(" ")
    } else {
        req.keywords.clone()
    };
    let source_ids = validate_source_ids(&req.source_ids)?;
    let (legacy_table, legacy_id) = match &req.legacy {
        Some((t, i)) => (Some(t.clone()), Some(i.clone())),
        None => (None, None),
    };
    let provenance = if req.provenance.is_empty() {
        if scored.src == ImportanceSrc::Rule {
            "rule-only".to_string()
        } else {
            format!("model:{}", scored.src.as_str())
        }
    } else {
        req.provenance.clone()
    };
    tx.execute(
        "INSERT INTO memory (kind, text, context_note, keywords, importance, importance_src,
                             created_at, last_accessed_at, access_count, strength,
                             valid_at, source_ids, tier, agent_id, session_key, dedup_key,
                             provenance, meta, legacy_table, legacy_id)
         VALUES (?1,?2,?3,?4,?5,?6,?7,0,0,1.0,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        rusqlite::params![
            req.kind,
            text,
            req.context_note,
            keywords,
            score,
            scored.src.as_str(),
            // 影子导入保留旧行的原始时刻；正常写入用当下。
            req.created_at_hint.unwrap_or(now),
            valid_at,
            source_ids,
            tier,
            req.agent_id,
            req.session_key,
            req.dedup_key.clone().unwrap_or_default(),
            provenance,
            merge_meta("{}", meta_patch),
            legacy_table,
            legacy_id
        ],
    )
    .map_err(|e| format!("写 memory 行失败: {e}"))?;
    Ok(tx.last_insert_rowid())
}

/// 写两份 FTS 副本 + 一条向量。返回向量是否落库。
///
/// 嵌入失败**不回滚**：词法路已写好，这条记忆照样可检索，只是少了语义那一票。
fn index_row(tx: &Connection, id: i64, kind: &str, tier: &str, text: &str) -> Result<bool, String> {
    let seg = index_text(
        text,
        &tx.query_row("SELECT keywords FROM memory WHERE id = ?1", [id], |r| {
            r.get::<_, String>(0)
        })
        .unwrap_or_default(),
    );
    tx.execute(
        "INSERT INTO memory_fts(memory_id, kind, seg_text) VALUES (?1, ?2, ?3)",
        rusqlite::params![id, kind, seg],
    )
    .map_err(|e| format!("写 memory_fts 失败: {e}"))?;
    if crate::memory::schema::object_exists(tx, "memory_trig").unwrap_or(false) {
        tx.execute(
            "INSERT INTO memory_trig(memory_id, text) VALUES (?1, ?2)",
            rusqlite::params![id, text],
        )
        .map_err(|e| format!("写 memory_trig 失败: {e}"))?;
    }
    match crate::memory::vector::current_embedder().embed(text) {
        Some(v) => crate::memory::vector::upsert(tx, id, kind, tier, &v),
        None => Ok(false),
    }
}

/// 物理删三份索引副本（tombstone / forget / M2 回滚共用）。
pub fn remove_index_rows(tx: &Connection, id: i64) -> Result<(), String> {
    if crate::memory::schema::object_exists(tx, "memory_fts").unwrap_or(false) {
        tx.execute("DELETE FROM memory_fts WHERE memory_id = ?1", [id])
            .map_err(|e| e.to_string())?;
    }
    if crate::memory::schema::object_exists(tx, "memory_trig").unwrap_or(false) {
        tx.execute("DELETE FROM memory_trig WHERE memory_id = ?1", [id])
            .map_err(|e| e.to_string())?;
    }
    crate::memory::vector::remove(tx, id)
}

/// 系统清理的 tombstone（C4①：记忆行留痕、索引行物理删）。
pub fn tombstone_row(conn: &Connection, id: i64, reason: &str, now: i64) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let changed = tx
        .execute(
            "UPDATE memory SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            rusqlite::params![id, now],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        // 已经 tombstone 过：幂等，不再动索引。
        return tx.commit().map_err(|e| e.to_string());
    }
    remove_index_rows(&tx, id)?;
    ledger(
        &tx,
        now,
        "lifecycle.tombstone",
        &format!("memory:{id}"),
        reason,
        "{}",
    )?;
    tx.commit().map_err(|e| e.to_string())
}

/// 校验证据指针：**指针不是副本**（③.2）。
///
/// 拒绝两类输入：缺定位字段（无法回链原文）、以及把原文抄进来的条目
/// （`text`/`quote`/`content`）——后者会让记忆库变成轨迹的第二份拷贝，
/// 与「状态真实证据」的回链设计相反。
pub fn validate_source_ids(items: &[Value]) -> Result<String, String> {
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let t = it
            .get("t")
            .and_then(Value::as_str)
            .ok_or_else(|| "source_ids 元素必须带 t 类型标签".to_string())?;
        let locator = match t {
            "ledger" => it.get("id").and_then(Value::as_str).map(|_| "id"),
            "session" => it.get("session").and_then(Value::as_str).map(|_| "session"),
            "harness" => it.get("run_id").and_then(Value::as_str).map(|_| "run_id"),
            "kb" => it.get("doc_id").and_then(Value::as_str).map(|_| "doc_id"),
            "file" => it.get("path").and_then(Value::as_str).map(|_| "path"),
            other => return Err(format!("未知证据指针类型 {other}")),
        };
        locator.ok_or_else(|| format!("证据指针 {t} 缺少定位字段，无法回链原文"))?;
        for forbidden in ["text", "quote", "content", "body"] {
            if it.get(forbidden).is_some() {
                return Err(format!(
                    "证据指针 {t} 带了 {forbidden} 字段：要的是指针不是副本（设计册 ③.2）"
                ));
            }
        }
        out.push(it.clone());
    }
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

/// 追加一条台账（**append-only**，由 trigger 执法）。
pub fn ledger(
    conn: &Connection,
    now: i64,
    op: &str,
    target: &str,
    reason: &str,
    detail: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO memory_ledger (at_ms, op, target, reason, detail) VALUES (?1,?2,?3,?4,?5)",
        rusqlite::params![now, op, target, reason, detail],
    )
    .map_err(|e| format!("写台账失败: {e}"))?;
    Ok(())
}

/// 记一次版本变更（⑦.4）。
#[allow(clippy::too_many_arguments)]
pub fn record_version(
    conn: &Connection,
    scope: &str,
    action: &str,
    base: &str,
    payload: &str,
    diff: &str,
    evidence: &[Value],
    confidence: f64,
    actor: &str,
    note: &str,
    now: i64,
) -> Result<i64, String> {
    let base_hash = crate::tools::layered::sha256_hex(base.as_bytes());
    let payload_hash = crate::tools::layered::sha256_hex(payload.as_bytes());
    let evidence_json = serde_json::to_string(evidence).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO memory_version (scope, action, base_hash, payload_hash, diff, evidence,
                                     confidence, created_at, actor, note)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        rusqlite::params![
            scope,
            action,
            base_hash,
            payload_hash,
            diff,
            evidence_json,
            confidence,
            now,
            actor,
            note
        ],
    )
    .map_err(|e| format!("写版本表失败: {e}"))?;
    Ok(conn.last_insert_rowid())
}

/// 单 hunk 行 diff（≤20 行，与设计册 ⑦.4 的 harness_evo 范式同尺寸）。
pub fn line_diff(a: &str, b: &str) -> String {
    const MAX_LINES: usize = 20;
    let mut out = String::new();
    let mut shown = 0usize;
    for line in a.lines() {
        if shown >= MAX_LINES {
            out.push_str("…(截断)\n");
            break;
        }
        out.push_str("- ");
        out.push_str(line);
        out.push('\n');
        shown += 1;
    }
    for line in b.lines() {
        if shown >= MAX_LINES {
            out.push_str("…(截断)\n");
            break;
        }
        out.push_str("+ ");
        out.push_str(line);
        out.push('\n');
        shown += 1;
    }
    out
}

fn group_counts(conn: &Connection, column: &str) -> Result<HashMap<String, i64>, String> {
    let sql =
        format!("SELECT {column}, COUNT(*) FROM memory WHERE deleted_at IS NULL GROUP BY {column}");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

fn id_set(conn: &Connection, sql: &str) -> Result<BTreeSet<i64>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(ids)
}

/// 生产路径的库位置：`<data_dir>/memory/memory.db`（设计册 ③.1）。
pub fn default_db_path() -> std::path::PathBuf {
    crate::persistence::config::Config::data_dir()
        .join("memory")
        .join("memory.db")
}

/// 建关联（③.3）。六值封闭由表上的 `CHECK` 兜住，这里先给一句人话错误。
pub fn add_link(
    conn: &Connection,
    src: i64,
    dst: i64,
    kind: &str,
    weight: f64,
    evidence: &str,
    now: i64,
) -> Result<(), String> {
    if !LINK_KINDS.contains(&kind) {
        return Err(format!("非法关联类型 {kind}（六值封闭：{LINK_KINDS:?}）"));
    }
    if src == dst {
        return Err("不能和自己建链".to_string());
    }
    conn.execute(
        "INSERT INTO memory_link (src, dst, kind, weight, created_at, evidence)
         VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(src, dst, kind) DO UPDATE SET weight = excluded.weight, evidence = excluded.evidence",
        rusqlite::params![src, dst, kind, weight, now, evidence],
    )
    .map_err(|e| format!("建链 {src}-{kind}->{dst} 失败: {e}"))?;
    Ok(())
}

/// 影子导入的三种结局。M2 的验收断言是「导入条数 == 旧表活跃条数 +
/// **逐条给理由**的差集」，所以这里必须是三态而不是一个布尔。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSlot {
    /// 新搬进来了。
    Imported(i64),
    /// 同一 `(legacy_table, legacy_id)` 已在库里 → 幂等跳过（重跑的正常形态）。
    Existing(i64),
    /// 旧行正文为空 → 不搬，计入差集理由。
    SkippedEmpty,
}

/// **影子导入专用写入**（M2）。
///
/// 与 [`MemoryStore::write_at`] 分开是刻意的：导入必须「旧库里有什么就搬什么」。
/// 让 L0 门或 temporal 裁决插手，M2 的行数对账就不成立了——你会看到「少了一千条」
/// 而分不清是被门挡了还是搬丢了。
///
/// 返回 [`ImportSlot`]（`Ok(None)` 的语义模糊会毁掉行数对账，所以是三态）。
pub fn import_at(conn: &Connection, req: &NewMemory, now: i64) -> Result<ImportSlot, String> {
    if !KINDS.contains(&req.kind.as_str()) {
        return Err(format!("非法 kind = {}", req.kind));
    }
    let text = req.text.trim();
    if text.is_empty() {
        return Ok(ImportSlot::SkippedEmpty);
    }
    let Some((legacy_table, legacy_id)) = req.legacy.clone() else {
        return Err("影子导入必须带 legacy 回链".to_string());
    };
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let exists: Option<i64> = tx
        .query_row(
            "SELECT id FROM memory WHERE legacy_table = ?1 AND legacy_id = ?2",
            rusqlite::params![legacy_table, legacy_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = exists {
        return Ok(ImportSlot::Existing(id));
    }
    let score = req.importance.unwrap_or(0.5).clamp(0.0, 1.0);
    let inner = Scored {
        score,
        src: req.importance_src,
        signals: vec!["legacy-import"],
        refined: None,
        refine_note: None,
        write: true,
    };
    let scored = ScoredOut {
        inner,
        confidence: req.confidence.or(Some(0.6)),
    };
    let mut meta_patch = format!(
        "\"score_source\":\"{}\",\"imported\":true",
        req.importance_src.as_str()
    );
    if let Some(c) = scored.confidence {
        meta_patch.push_str(&format!(",\"confidence\":{c:.4}"));
    }
    if let Some(extra) = &req.meta_patch {
        meta_patch.push(',');
        meta_patch.push_str(extra);
    }
    if let Some(pending) = &req.legacy_superseded_by {
        meta_patch.push_str(&format!(",\"pending_superseded\":\"{pending}\""));
    }
    let tier = req
        .tier
        .clone()
        .unwrap_or_else(|| importance::tier_for(score, &req.kind).to_string());
    let id = insert_row(
        &tx,
        req,
        text,
        &meta_patch,
        score,
        &scored,
        &tier,
        req.valid_at,
        now,
    )?;
    // 旧库的双时态留痕**原样搬运**（superseded_by 由后续翻译指针，deleted_at 保留 tombstone）
    tx.execute(
        "UPDATE memory SET invalid_at = ?2, deleted_at = ?3 WHERE id = ?1",
        rusqlite::params![id, req.invalid_at, req.deleted_at],
    )
    .map_err(|e| e.to_string())?;
    // tombstone 行**只留证据、不进索引**（设计册 ⑥.4 C4）：旧库 deleted_at 的行搬进来后
    // 如果照样写 FTS/向量，词法路就会把用户已经删掉的东西再端出来一次。
    if req.deleted_at.is_none() {
        index_row(&tx, id, &req.kind, &tier, text)?;
    }
    ledger(
        &tx,
        now,
        "migrate.import",
        &format!("memory:{id}"),
        &format!("影子导入自 {legacy_table}#{legacy_id}"),
        "{}",
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(ImportSlot::Imported(id))
}

/// 把导入时留下的 `meta.pending_superseded`（旧库身份）翻译成**新库 id**。
///
/// 为什么需要第二趟：旧表的 `superseded_by` 指向更晚的 id，而导入是按 id 升序进行的，
/// 写第一趟时目标行还不存在。留空指针等于把「谁取代了谁」这条链剪断——
/// 双时态台账的价值全在链上，所以宁可多跑一趟，也不要静默丢关系。
pub fn resolve_legacy_pointers(conn: &Connection, now: i64) -> Result<usize, String> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, meta FROM memory
                 WHERE meta LIKE '%pending_superseded%' AND deleted_at IS NULL",
            )
            .map_err(|e| e.to_string())?;
        let it = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        it.filter_map(|x| x.ok()).collect()
    };
    let mut resolved = 0usize;
    for (id, meta) in rows {
        let Some(pending) = serde_json::from_str::<Value>(&meta).ok().and_then(|v| {
            v.get("pending_superseded")
                .and_then(|x| x.as_str().map(str::to_string))
        }) else {
            continue;
        };
        let Some((table, legacy_id)) = pending.split_once('#') else {
            continue;
        };
        let target: Option<i64> = conn
            .query_row(
                "SELECT id FROM memory WHERE legacy_table = ?1 AND legacy_id = ?2",
                rusqlite::params![table, legacy_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(target_id) = target else {
            continue; // 取代者没被导入（例如它只存在于已丢弃的表）：下一趟再试
        };
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE memory SET superseded_by = ?2 WHERE id = ?1 AND superseded_by IS NULL",
            rusqlite::params![id, target_id],
        )
        .map_err(|e| e.to_string())?;
        let cleaned = json!({"pending_superseded": null});
        tx.execute(
            "UPDATE memory SET meta = json_patch(meta, ?2) WHERE id = ?1",
            rusqlite::params![id, cleaned.to_string()],
        )
        .map_err(|e| e.to_string())?;
        add_link(
            &tx,
            id,
            target_id,
            "supersedes",
            1.0,
            "legacy superseded_by",
            now,
        )?;
        ledger(
            &tx,
            now,
            "migrate.link",
            &format!("memory:{id}"),
            "翻译旧库取代指针",
            "{}",
        )?;
        tx.commit().map_err(|e| e.to_string())?;
        resolved += 1;
    }
    Ok(resolved)
}

/// 无主题键时的**逐字**候选查询（同 agent 作用域、仅活跃行）。
///
/// 本表没有 UNIQUE 约束，DUPLICATE 判重只能靠查询（同 long_term 的教训——N 个 Agent
/// 各写一遍同一条事实，检索窗口会被一句话占满，看着丰富实则信息量为 1）。
fn find_exact_active(
    conn: &Connection,
    text: &str,
    agent_id: Option<&str>,
) -> Result<Vec<ActiveRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, text, meta, dedup_key, valid_at, COALESCE(json_extract(meta,'$.confidence'), 0.6)
             FROM memory
             WHERE deleted_at IS NULL AND invalid_at IS NULL AND superseded_by IS NULL
               AND (?2 IS NULL OR agent_id IS ?2)
               AND (text = ?1 OR text = ?3)
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let trimmed = text.trim();
    let rows = stmt
        .query_map(rusqlite::params![text, agent_id, trimmed], |r| {
            Ok(ActiveRow {
                id: r.get(0)?,
                text: r.get(1)?,
                meta_text: r.get(2)?,
                dedup_key: r.get(3)?,
                valid_at: r.get(4)?,
                confidence: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 无主题键时的**前缀取代链**候选：最近的「新句开头那一句」是哪一行。
///
/// 「第一条需要被忘掉的事实」再写一遍并加补充说明 → 这是同一条陈述被加长，
/// 必须建 `supersedes` 链（③.3、⑥.4 C3），并排留两条活跃行等于让模型自己猜该信哪条。
///
/// 刻意**只做前缀**、不猜主题键：猜键会把不相干的句子折成一条（静默丢数据），
/// 而前缀是逐字可核对的关系（`governance.rs:11-16`「自由文本不猜主题」同一纪律）。
/// 比较不带 COLLATE：前缀关系要求**原文逐字**一致，大小写不同的两句话不是同一句的加长版。
///
/// 为什么必须限定回看窗口：这条查询的谓词（`length` + `substr`）用不上任何索引，
/// 写成整表扫就是「每写一行扫一遍库」= O(n²)。本次实测（10k 行、debug 构建）
/// 全表版把写入拖到 **17.5 ms/行**，而窗口版把这条的代价钉在 O(window)。
/// 取代链本质是近期行为（同一件事刚被说得更完整），窗口外的旧行由
/// 容量/时间闸门（⑥.4 C2/C6）管，不参与建链。
fn find_recent_prefix_active(
    conn: &Connection,
    text: &str,
    agent_id: Option<&str>,
) -> Result<Vec<ActiveRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, text, meta, dedup_key, valid_at, COALESCE(json_extract(meta,'$.confidence'), 0.6)
             FROM memory
             WHERE id > (SELECT COALESCE(MAX(id), 0) - ?3 FROM memory)
               AND deleted_at IS NULL AND invalid_at IS NULL AND superseded_by IS NULL
               AND (?2 IS NULL OR agent_id IS ?2)
               AND length(text) >= ?4 AND length(text) < length(?1)
               AND substr(?1, 1, length(text)) = text
             ORDER BY id DESC
             LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![
                text,
                agent_id,
                PREFIX_CHAIN_LOOKBACK,
                PREFIX_CHAIN_MIN_CHARS as i64
            ],
            |r| {
                Ok(ActiveRow {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    meta_text: r.get(2)?,
                    dedup_key: r.get(3)?,
                    valid_at: r.get(4)?,
                    confidence: r.get(5)?,
                })
            },
        )
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 前缀建链的回看窗口（按 id 倒序的最近多少行）。
///
/// 这是**代价闸门**而不是语义边界：窗口取 256 时，每写一行的额外代价与库大小无关。
/// 未经真实会话流量标定，与 [`PREFIX_CHAIN_MIN_CHARS`] 一起进台账可被后续工单调整。
pub const PREFIX_CHAIN_LOOKBACK: i64 = 256;

fn prev_kind(tx: &Connection, id: i64) -> Result<String, String> {
    tx.query_row("SELECT kind FROM memory WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|e| e.to_string())
}

fn prev_tier(tx: &Connection, id: i64) -> Result<String, String> {
    tx.query_row("SELECT tier FROM memory WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> MemoryStore {
        // 注册必须早于 open：`sqlite3_auto_extension` 追认不了已打开的连接，
        // 顺序颠倒时向量表在这条内存库上永远建不起来（本文件靠 `from_connection`，
        // 拿不到 [`MemoryStore::open`] 里的保险）。
        crate::memory::vector::ensure_extension_registered();
        let c = Connection::open_in_memory().expect("in-memory");
        crate::memory::tune_connection(&c).expect("pragma");
        MemoryStore::from_connection(c).expect("bootstrap")
    }

    fn req(kind: &str, text: &str) -> NewMemory {
        NewMemory {
            kind: kind.to_string(),
            text: text.to_string(),
            ..Default::default()
        }
    }

    fn explicit(text: &str) -> NewMemory {
        NewMemory {
            kind: "fact".to_string(),
            text: text.to_string(),
            importance: Some(0.8),
            importance_src: ImportanceSrc::User,
            force: true,
            ..Default::default()
        }
    }

    #[test]
    fn opening_the_store_builds_every_contracted_object() {
        let s = store();
        let st = s.stats().unwrap();
        assert_eq!(
            st.schema_version,
            crate::memory::schema::MEMORY_SCHEMA_VERSION
        );
        assert_eq!(st.migration_head, 50, "M1–M5 都应登记完成");
        assert!(st.rows_total == 0);
        assert!(s.index_integrity().unwrap().raw_match_probe_ok);
    }

    #[test]
    fn l0_gate_rejects_chitchat_and_writes_nothing() {
        let s = store();
        let out = s
            .write_at(&req("session", "今天天气不错啊"), None, 1_000)
            .unwrap();
        assert_eq!(out.action, WriteAction::Rejected);
        assert_eq!(s.stats().unwrap().rows_total, 0, "闲聊必须零写入");
        assert_eq!(
            s.stats().unwrap().ledger_rows,
            0,
            "被挡掉的写入也不该污染台账"
        );
    }

    #[test]
    fn explicit_and_signal_bearing_text_is_written_with_indexes() {
        let s = store();
        let out = s
            .write_at(
                &explicit("项目数据库用 SQLite FTS5 做中文全文检索"),
                None,
                2_000,
            )
            .unwrap();
        assert_eq!(out.action, WriteAction::Add);
        let row = s.get(out.id).unwrap().expect("行存在");
        assert_eq!(row.kind, "fact");
        assert_eq!(row.tier, "durable", "0.8 分 ≥ Promote 线");
        assert_eq!(s.stats().unwrap().fts_rows, 1, "词法索引必须同事务落库");
        assert!(
            s.stats().unwrap().vector_rows >= 1,
            "默认哈希后端在位时向量也应落库"
        );
        // 中文分词生效：改述词查询能走词法路命中这条
        let seg = s
            .conn()
            .query_row(
                "SELECT seg_text FROM memory_fts WHERE memory_id = ?1",
                [out.id],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert!(
            seg.split_whitespace().count() > 3,
            "整句成单 token 就是回归：{seg}"
        );
    }

    #[test]
    fn duplicate_text_bumps_repeat_count_instead_of_stacking_rows() {
        let s = store();
        let text = "网关只监听回环地址 127.0.0.1，不开放公网";
        let a = s.write_at(&explicit(text), None, 3_000).unwrap();
        let b = s.write_at(&explicit(text), None, 4_000).unwrap();
        assert_eq!(b.action, WriteAction::Duplicate);
        assert_eq!(a.id, b.id, "同一条事实不得占两行");
        let rep: i64 = s
            .conn()
            .query_row(
                "SELECT COALESCE(json_extract(meta,'$.repeat_count'),0) FROM memory WHERE id = ?1",
                [a.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rep, 1);
        assert_eq!(s.stats().unwrap().rows_total, 1);
    }

    #[test]
    fn same_key_refinement_updates_in_place_and_versions_the_old_value() {
        let s = store();
        let key = "db_url=sqlite:/data/app.db";
        let a = s.write_at(&with_key(key), None, 5_000).unwrap();
        let b = s
            .write_at(
                &with_key("db_url=sqlite:/data/app.db?mode=readonly"),
                None,
                6_000,
            )
            .unwrap();
        assert_eq!(b.action, WriteAction::Update, "{b:?}");
        assert_eq!(a.id, b.id, "修订应原地更新而不是新增一行");
        let versions = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM memory_version WHERE scope = ?1",
                [format!("memory:{}", a.id)],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(versions, 1, "旧值必须进版本表");
        let still_there = s.get(a.id).unwrap().unwrap().text.contains("readonly");
        assert!(still_there);
    }

    #[test]
    fn changed_value_supersedes_instead_of_deleting() {
        // 双时态的核心：事实变了要留旧事实，「以前住哪」是合法问题（⑥.4 C3）。
        let s = store();
        let old = s.write_at(&with_key("城市=杭州"), None, 7_000).unwrap();
        let news = s.write_at(&with_key("城市=北京"), None, 8_000).unwrap();
        assert_eq!(news.action, WriteAction::Supersede, "{news:?}");
        assert_ne!(old.id, news.id);
        let prev = s.get(old.id).unwrap().expect("旧行仍在库中");
        assert!(prev.invalid_at.is_some(), "旧行必须被标失效而不是删除");
        assert_eq!(prev.superseded_by, Some(news.id));
        assert_eq!(s.stats().unwrap().rows_total, 2);
        assert_eq!(s.stats().unwrap().rows_active, 1);
        // 建链（③.3）
        let links: i64 = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM memory_link WHERE kind = 'supersedes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 1);
    }

    #[test]
    fn temporal_adjudication_can_send_the_candidate_away() {
        // 低置信候选撞高置信旧事实 → 旧事实赢，候选不插入（temporal 裁决序）。
        let s = store();
        let strong = NewMemory {
            confidence: Some(0.9),
            ..with_key("主数据库=postgres")
        };
        let a = s.write_at(&strong, None, 9_000).unwrap();
        let weak = NewMemory {
            confidence: Some(0.2),
            importance: Some(0.9),
            ..with_key("主数据库=mysql")
        };
        let b = s.write_at(&weak, None, 10_000).unwrap();
        assert_eq!(b.action, WriteAction::Noop, "{b:?}");
        assert_eq!(b.id, a.id, "应回报真正的胜者");
        assert_eq!(s.get(a.id).unwrap().unwrap().superseded_by, None);
        assert_eq!(s.stats().unwrap().rows_total, 1);
    }

    #[test]
    fn invalid_source_pointer_is_refused_and_leaves_no_partial_row() {
        let s = store();
        let mut r = explicit("证据指针必须是回链而不是副本");
        // 缺定位字段
        r.source_ids = vec![json!({"t": "ledger"})];
        let err = s.write_at(&r, None, 11_000).expect_err("必须拒绝");
        assert!(err.contains("定位字段"), "{err}");
        assert_eq!(s.stats().unwrap().rows_total, 0, "失败不得留下半成品行");
        assert_eq!(s.stats().unwrap().fts_rows, 0);

        // 把原文抄进指针
        let mut r2 = explicit("第二条");
        r2.source_ids =
            vec![json!({"t": "session", "session": "s1", "turn": 3, "quote": "整段原文"})];
        assert!(s.write_at(&r2, None, 12_000).is_err());
        assert_eq!(s.stats().unwrap().rows_total, 0);

        // 合法指针
        let mut r3 = explicit("第三条");
        r3.source_ids = vec![
            json!({"t": "session", "session": "s1", "turn": 3}),
            json!({"t": "ledger", "id": "tool_ledger:abc"}),
            json!({"t": "file", "path": "docs/x.md", "mtime_ms": 1}),
        ];
        let ok = s.write_at(&r3, None, 13_000).unwrap();
        assert_eq!(ok.action, WriteAction::Add);
        assert_eq!(
            s.get(ok.id)
                .unwrap()
                .unwrap()
                .source_ids
                .as_array()
                .map(Vec::len),
            Some(3)
        );
    }

    #[test]
    fn user_forget_is_the_only_immediate_physical_delete_channel() {
        let s = store();
        let a = s
            .write_at(&explicit("第一条需要被忘掉的事实"), None, 14_000)
            .unwrap();
        let b = s
            .write_at(
                &explicit("第一条需要被忘掉的事实 补充说明，用于建立取代链"),
                None,
                15_000,
            )
            .unwrap();
        assert_ne!(a.action, b.action);
        assert!(s.forget(a.id, "用户显式要求", 16_000).unwrap());
        assert!(s.get(a.id).unwrap().is_none(), "物理删除后行不应存在");
        let ops: Vec<String> = s
            .conn()
            .prepare("SELECT op FROM memory_ledger")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(ops.iter().any(|o| o == "lifecycle.forget"), "{ops:?}");
        assert_eq!(
            s.index_integrity().unwrap().fts_orphans,
            0,
            "忘掉的行不得留索引僵尸"
        );
    }

    #[test]
    fn tombstone_keeps_the_row_and_drops_the_index_rows() {
        let s = store();
        let a = s
            .write_at(&explicit("会话级记忆，将来由时间闸门清理"), None, 17_000)
            .unwrap();
        assert_eq!(s.stats().unwrap().fts_rows, 1);
        tombstone_row(s.conn(), a.id, "test", 18_000).unwrap();
        let row = s.get(a.id).unwrap().expect("记忆行留 tombstone");
        assert!(!row.text.is_empty(), "原文仍在（合规导出需要）");
        let st = s.stats().unwrap();
        assert_eq!(st.rows_tombstoned, 1);
        assert_eq!(
            st.fts_rows, 0,
            "索引不留 tombstone（否则词法会继续命中已删条目）"
        );
        assert_eq!(st.vector_rows, 0);
        // 幂等
        tombstone_row(s.conn(), a.id, "test", 19_000).unwrap();
        assert_eq!(s.stats().unwrap().rows_tombstoned, 1);
    }

    #[test]
    fn recall_read_path_writes_nothing_until_flush() {
        // 设计册 ⑥.2.1 的核心断言：**同一查询序列 → 同一排序（touch 前）**。
        let s = store();
        let a = s
            .write_at(&explicit("召回副作用回归：第一条"), None, 20_000)
            .unwrap();
        let b = s
            .write_at(&explicit("召回副作用回归：第二条补充内容"), None, 21_000)
            .unwrap();
        let before = s.get(a.id).unwrap().unwrap();
        s.record_hit(&[a.id, b.id, a.id]);
        let during = s.get(a.id).unwrap().unwrap();
        assert_eq!(
            during.access_count, before.access_count,
            "读路径不得同步写库"
        );
        assert_eq!(during.last_accessed_at, before.last_accessed_at);
        assert_eq!(during.strength, before.strength);
        let flushed = s.flush_access(22_000).unwrap();
        assert_eq!(flushed, 2);
        let after = s.get(a.id).unwrap().unwrap();
        assert_eq!(after.access_count, 2, "聚合后的命中数一次性落库");
        assert!(after.strength > before.strength, "命中让曲线变牢");
        assert_eq!(after.last_accessed_at, 22_000);
        // 再 flush 一次没有待落数据 → 不重复累加（幂等）
        assert_eq!(s.flush_access(23_000).unwrap(), 0);
        assert_eq!(s.get(a.id).unwrap().unwrap().access_count, 2);
    }

    #[test]
    fn frozen_rows_do_not_gain_strength_on_hit() {
        // C1：失效即冻结
        let s = store();
        let old = s.write_at(&with_key("语言=中文"), None, 24_000).unwrap();
        let news = s
            .write_at(&with_key("语言=英文为主的专业表述"), None, 25_000)
            .unwrap();
        assert_eq!(news.action, WriteAction::Supersede);
        s.record_hit(&[old.id]);
        s.flush_access(26_000).unwrap();
        let frozen = s.get(old.id).unwrap().unwrap();
        assert_eq!(frozen.access_count, 0, "失效行不再累计命中");
        assert_eq!(frozen.strength, 1.0);
    }

    #[test]
    fn links_are_typed_and_one_hop_expansion_skips_contradictions() {
        let s = store();
        let a = s
            .write_at(&explicit("关联测试根条目"), None, 27_000)
            .unwrap();
        let b = s
            .write_at(&explicit("被支持的条目内容说明"), None, 28_000)
            .unwrap();
        let c = s
            .write_at(&explicit("与之矛盾的条目内容"), None, 29_000)
            .unwrap();
        s.add_link(a.id, b.id, "supports", 1.0, "同 run", 30_000)
            .unwrap();
        s.add_link(a.id, c.id, "contradicts", 1.0, "同主题冲突", 30_000)
            .unwrap();
        let hop = s.expand_one_hop(&[a.id], 10).unwrap();
        assert_eq!(
            hop,
            vec![b.id],
            "contradicts 不得一起注入（把冲突丢给模型）"
        );
        // 重复建链幂等（PRIMARY KEY (src,dst,kind)）
        s.add_link(a.id, b.id, "supports", 2.0, "同 run", 31_000)
            .unwrap();
        let n: i64 = s
            .conn()
            .query_row("SELECT COUNT(*) FROM memory_link", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
        assert!(
            s.add_link(a.id, b.id, "relates", 1.0, "", 32_000)
                .is_err_and(|e| e.contains("非法") || e.contains("CHECK")),
            "六值封闭"
        );
    }

    #[test]
    fn ledger_is_append_only_through_the_store() {
        let s = store();
        let a = s.write_at(&explicit("台账回归条目"), None, 33_000).unwrap();
        assert!(a.id > 0);
        let tamper = s
            .conn()
            .execute("UPDATE memory_ledger SET op = 'tampered' WHERE id = 1", []);
        assert!(tamper.is_err(), "台账必须拒绝改写");
    }

    #[test]
    fn capacity_gate_and_index_integrity_report_truthfully() {
        let s = store();
        for i in 0..5 {
            s.write_at(
                &NewMemory {
                    kind: "session".to_string(),
                    text: format!("会话片段 {i}，这是一条足够长以便通过门控的句子"),
                    importance: Some(0.9),
                    force: true,
                    ..Default::default()
                },
                None,
                40_000 + i,
            )
            .unwrap();
        }
        let integ = s.index_integrity().unwrap();
        assert_eq!(
            (
                integ.active_rows,
                integ.fts_rows,
                integ.missing_from_fts,
                integ.fts_orphans
            ),
            (5, 5, 0, 0)
        );
        let cap = crate::memory::curve::enforce_capacity(s.conn(), 2, 60_000).unwrap();
        assert_eq!(cap.tombstoned, 3);
        let after = s.index_integrity().unwrap();
        assert_eq!(after.active_rows, 2);
        assert_eq!(after.fts_rows, 2, "容量闸门同样不得留索引僵尸");
    }

    fn with_key(key: &str) -> NewMemory {
        let (k, v) = key.split_once('=').unwrap_or((key, ""));
        NewMemory {
            kind: "fact".to_string(),
            text: key.to_string(),
            importance: Some(0.8),
            importance_src: ImportanceSrc::User,
            dedup_key: Some(format!("{k}={v}")),
            force: true,
            ..Default::default()
        }
    }
}
