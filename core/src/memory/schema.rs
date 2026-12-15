//! 记忆域 `memory.db` 的**目标 schema**（工单 #27a · 设计册 ③ 存储契约）
//!
//! # 这块 DDL 为什么单独一个文件
//!
//! 设计册 ③.1 的裁决是「**记忆域内单库同事务**」：一条记忆的 `memory` 行、
//! 两份 FTS 副本、向量行、版本行、台账行必须落在**同一个 SQLite 文件、同一个事务**里。
//! 现状是四套异构存储（SQLite+向量列 / SQLite FTS5 / 三个 JSON 文件 / JSONL），
//! 双写一致性只能靠事后补偿——而补偿窗口正是「记忆有时没记住」的成因
//! （见 `memory/mod.rs:43-61` 的并发纪律注释）。
//!
//! 因此本文件只做三件事，不含任何业务判断：
//! 1. **DDL 常量**：逐条对应设计册 ③.2 / ③.3 / ④.1 / ④.4 / ⑦.4 的建表语句；
//! 2. **幂等建表**（迁移步 M1）：`CREATE ... IF NOT EXISTS`，绝不 DROP 任何旧表；
//! 3. **schema 自述**：把「磁盘上真实的 DDL 文本」读出来做指纹，供迁移与回滚核对
//!    （判 schema 漂移要看 `sqlite_master.sql`，不能只看列存在性——
//!    仓库已为此付过学费，见 `docs/agents/gotchas/04-...md` 的 FTS5 ghost 条目）。
//!
//! # 与旧表的关系
//!
//! 旧库（`marguerite_ltm_gw.db` / `marguerite_experience.db` / `memory_tiered.sqlite` /
//! `short_term.db` / `cross_project_facts.jsonl`）在本模块里**只读**，映射见
//! [`crate::memory::migrate`]。本模块不 ALTER、不 DROP 任何旧表
//! （设计册 ③.4「本册禁止任何 DROP/重建旧表的操作」）。

use rusqlite::{Connection, OptionalExtension};

/// 记忆域 schema 版本。写进 `meta.schema_version`，是迁移台账的锚点。
///
/// 递增规则：新增/改变**任何一张表或索引的语义**就 +1，并在
/// [`crate::persistence::migrations`] 里补一条幂等步；只加 `meta` 键不必递增。
pub const MEMORY_SCHEMA_VERSION: i64 = 1;

/// `meta` 表里记录 schema 版本的键。
pub const SCHEMA_VERSION_KEY: &str = "schema_version";

/// 设计册 ③.2：目标主表 `memory`。
///
/// 列语义**不得由实现各自解释**（③.2 的「列语义规则」表是权威），要点：
/// - `text` 逐字保留原文（宁存原文不乱提炼）；
/// - `kind` 五值封闭，经验三型（pitfall/decision/pattern）折进 `lesson`，子类型进 `meta.expert_kind`；
/// - `importance` 以规则分为主，LLM 精化只进 `meta.importance_refined`；
/// - `valid_at/invalid_at/superseded_by` 是双时态三列——**删除一律改失效标记**；
/// - `tier` 是寿命轴，与「九层注入开关轴」正交；
/// - `deleted_at` 只在「用户显式忘掉」或清理闸门 tombstone 时写。
pub const DDL_MEMORY: &str = "
CREATE TABLE IF NOT EXISTS memory (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  kind             TEXT NOT NULL CHECK (kind IN
                     ('session','fact','profile','reflection','lesson')),
  text             TEXT NOT NULL,
  context_note     TEXT NOT NULL DEFAULT '',
  keywords         TEXT NOT NULL DEFAULT '',
  importance       REAL NOT NULL DEFAULT 0.0,
  importance_src   TEXT NOT NULL DEFAULT 'rule',
  created_at       INTEGER NOT NULL,
  last_accessed_at INTEGER NOT NULL DEFAULT 0,
  access_count     INTEGER NOT NULL DEFAULT 0,
  strength         REAL NOT NULL DEFAULT 1.0,
  valid_at         INTEGER,
  invalid_at       INTEGER,
  superseded_by    INTEGER REFERENCES memory(id),
  source_ids       TEXT NOT NULL DEFAULT '[]',
  tier             TEXT NOT NULL DEFAULT 'durable' CHECK (tier IN
                     ('transient','session','durable','permanent')),
  agent_id         TEXT,
  session_key      TEXT NOT NULL DEFAULT '',
  dedup_key        TEXT NOT NULL DEFAULT '',
  -- 主题键的**主语**（`城市=杭州` → `城市`）。取代判定必须按主语查：
  -- 按完整 `dedup_key` 查，「城市=杭州」和「城市=上海」就是两个互不相干的键，
  -- 两条同时活跃，模型只能自己猜该信哪个——正是设计册 ⑥.4 要修的病
  -- （`memstore::predicate_of` 的注释与此同源）。
  -- 生成列而非运维列：值永远由 `dedup_key` 推导，不存在「写漏了」这种状态。
  subject          TEXT GENERATED ALWAYS AS (
                     CASE
                       WHEN dedup_key = '' THEN NULL
                       WHEN instr(dedup_key, '=') > 1
                         THEN rtrim(substr(dedup_key, 1, instr(dedup_key, '=') - 1))
                       WHEN instr(dedup_key, '=') = 0 THEN dedup_key
                       ELSE NULL
                     END
                   ) STORED,
  provenance       TEXT NOT NULL DEFAULT '',
  meta             TEXT NOT NULL DEFAULT '{}',
  legacy_table     TEXT,
  legacy_id        TEXT,
  deleted_at       INTEGER
);";

/// 主表索引（③.2）。
///
/// `idx_mem_dedup` 刻意是**普通**索引而非 `tiered_memory` 那样的
/// `UNIQUE ... WHERE superseded_by IS NULL`：本表要容纳「同 dedup_key 但不同 agent」
/// 的并行命名空间，取代判定由写入路径（`memstore::decide_duplicate`）显式做，
/// 而不是让唯一约束替我们猜作用域。
pub const DDL_MEMORY_INDEXES: &str = "
CREATE INDEX IF NOT EXISTS idx_mem_kind_active ON memory(kind, invalid_at, superseded_by);
CREATE INDEX IF NOT EXISTS idx_mem_access ON memory(last_accessed_at);
CREATE INDEX IF NOT EXISTS idx_mem_dedup ON memory(dedup_key) WHERE superseded_by IS NULL;
CREATE INDEX IF NOT EXISTS idx_mem_subject ON memory(subject) WHERE superseded_by IS NULL;
CREATE INDEX IF NOT EXISTS idx_mem_valid ON memory(valid_at, invalid_at);
CREATE INDEX IF NOT EXISTS idx_mem_agent ON memory(agent_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_mem_legacy ON memory(legacy_table, legacy_id)
  WHERE legacy_table IS NOT NULL AND legacy_id IS NOT NULL;";

/// 设计册 ③.3：关联表。检索=向量找种子 → 沿链扩展一跳；建链归 sleep-time 批任务。
pub const DDL_MEMORY_LINK: &str = "
CREATE TABLE IF NOT EXISTS memory_link (
  src        INTEGER NOT NULL REFERENCES memory(id),
  dst        INTEGER NOT NULL REFERENCES memory(id),
  kind       TEXT NOT NULL CHECK (kind IN
               ('supersedes','supports','contradicts','derives','refers','co_occurred')),
  weight     REAL NOT NULL DEFAULT 1.0,
  created_at INTEGER NOT NULL,
  evidence   TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (src, dst, kind)
);
CREATE INDEX IF NOT EXISTS idx_link_dst ON memory_link(dst, kind);";

/// 词法主路：jieba（或兜底分词）切完再空格拼接，`unicode61` 只负责按空白切 token。
///
/// 为什么不让 FTS5 自己切：unicode61 把「连续的字母/数字字符」合成一个 token，
/// 汉字属 Lo 类，**整句连续汉字会变成一个巨型 token**（SQLite 官方文档 §4.3.1 直推），
/// 于是 `MATCH '记忆'` 命中不了「我的记忆库」。分词必须在 Rust 侧做完再入库。
///
/// `memory_id UNINDEXED`：主键不能进词项索引，否则 `id`/`agent` 之类表面词
/// 会让谁都命中的一个「内容面」（同 `short_term_sessions_fts` 踩过的坑）。
pub const DDL_MEMORY_FTS: &str = "
CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
  memory_id UNINDEXED, kind UNINDEXED, seg_text, tokenize = 'unicode61');";

/// 兜底辅路：trigram。2 字以下查询与专名漏检的保险丝（调研B §4.2 路线 B）。
///
/// 代价是索引膨胀（每 3 字符一个 token）与「<3 字查询不命中」——所以它是**辅路**，
/// 主路仍是分词后的 `memory_fts`；两者都异常时才退 `LIKE` 扫描（④.3 L-like）。
pub const DDL_MEMORY_TRIGRAM: &str = "
CREATE VIRTUAL TABLE IF NOT EXISTS memory_trig USING fts5(
  memory_id UNINDEXED, text, tokenize = 'trigram');";

/// 设计册 ④.4：嵌入模型注册表。**模型/维度/口径**三者共同构成一条向量的可比性前提。
///
/// `prefix_instruction` 也是版本的一部分：同一个权重、加了不同的检索指令前缀，
/// 产出的向量空间不通用。缺了这一列，「换 prompt」就会重演「换分词不换维度」
/// 那种静默口径漂移（`memory/long_term.rs:37-48` 的教训）。
pub const DDL_EMBEDDING_REGISTRY: &str = "
CREATE TABLE IF NOT EXISTS embedding_registry (
  model_id TEXT PRIMARY KEY,
  dim INTEGER NOT NULL,
  version TEXT NOT NULL,
  runtime TEXT NOT NULL,
  quant TEXT NOT NULL,
  prefix_instruction TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  active INTEGER NOT NULL DEFAULT 0
);";

/// 设计册 ⑦.4：版本表（变更前后内容哈希 + diff + 证据指针）。
pub const DDL_MEMORY_VERSION: &str = "
CREATE TABLE IF NOT EXISTS memory_version (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  scope TEXT NOT NULL,
  action TEXT NOT NULL,
  base_hash TEXT NOT NULL,
  payload_hash TEXT NOT NULL,
  diff TEXT NOT NULL,
  evidence TEXT NOT NULL,
  confidence REAL NOT NULL DEFAULT 0.0,
  created_at INTEGER NOT NULL,
  actor TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_version_scope ON memory_version(scope, created_at);";

/// 设计册 ⑦.4：动作台账（写入/取代/清理/召回批次/迁移），**append-only**。
///
/// append-only 由 trigger 强制（与 `harness/ledger.rs` 同族做法）：
/// 「清理了多少条」这类数字如果可被事后改写，整个可核对链条就废了。
pub const DDL_MEMORY_LEDGER: &str = "
CREATE TABLE IF NOT EXISTS memory_ledger (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at_ms INTEGER NOT NULL,
  op TEXT NOT NULL,
  target TEXT NOT NULL,
  reason TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_ledger_op ON memory_ledger(op, at_ms);
CREATE TRIGGER IF NOT EXISTS memory_ledger_no_update
BEFORE UPDATE ON memory_ledger
BEGIN
  SELECT RAISE(ABORT, 'memory_ledger is append-only');
END;
CREATE TRIGGER IF NOT EXISTS memory_ledger_no_delete
BEFORE DELETE ON memory_ledger
BEGIN
  SELECT RAISE(ABORT, 'memory_ledger is append-only');
END;";

/// 设计册 ④.2：排序权重表。**只读常量表**（可写配置面等中文标注集就绪后再开）。
///
/// 每行带 `source` 与 `updated_at`，是为了让「这个 0.40 从哪来」永远可回答——
/// 现状 `tiered.rs:7-13` 已经有一次「三系数从未被测量、是魔数」的推翻记录。
pub const DDL_RETRIEVAL_WEIGHTS: &str = "
CREATE TABLE IF NOT EXISTS retrieval_weights (
  kind TEXT PRIMARY KEY,
  w_relevance REAL NOT NULL,
  w_recency REAL NOT NULL,
  w_importance REAL NOT NULL,
  w_frequency REAL NOT NULL,
  source TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);";

/// 通用 `meta` 表（口径戳记的家）。与 `long_term` 的 `memory_meta` 同族思路。
pub const DDL_META: &str = "
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);";

/// 向量虚表的 DDL（④.1）。**维度写死在建表语句里 → 换模型 = 新表**。
///
/// `partition key`：vec0 按值内部分片加速选择性查询；官方警告每分区需
/// 100+ 向量，否则 oversharding 反而变慢。记忆库里 `session`/`fact` 通常够，
/// `reflection` 可能不够——所以分片键是否启用由 [`vec0_ddl`] 按实际分布决定，
/// 而不是无条件照抄设计稿。
///
/// ⚠️ **语法按链接的那版 sqlite-vec 实测生成，不是照抄设计稿**。设计册 ④.1 写的是
/// 表级 `partition key = kind`（sqlite-vec 0.2 起的写法）；本仓 `core/Cargo.toml` 锁
/// **0.1.9**，其构造函数只认**列后缀** `<name> <text|integer> partition key`
/// （`sqlite-vec.c: vec0_parse_partition_key_definition`），照抄 0.2 写法会当场报
/// `could not parse table option 'partition key = kind'`，整条向量路建不起来。
/// 分区形态同时决定 `kind` 能不能进 `WHERE`：分区键列可以，auxiliary 列（`+kind`）
/// 在 KNN 查询里被 vec0 直接判为非法约束（`sqlite-vec.c:5582`）——检索侧的分支据此走。
pub fn vec0_ddl(table: &str, dim: usize, partition_on_kind: bool) -> String {
    // 表名只来自本模块常量，不接收用户输入；仍做一次形状校验，防止将来有人把
    // RPC 参数直接接到这里（DDL 拼接是注入的经典入口）。
    if !is_safe_ident(table) || !(4..=4096).contains(&dim) {
        return String::new();
    }
    let kind_column = if partition_on_kind {
        "kind TEXT partition key"
    } else {
        "+kind TEXT"
    };
    format!(
        "CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING vec0(
  memory_id INTEGER PRIMARY KEY,
  embedding float[{dim}] distance_metric=cosine,
  {kind_column},
  +tier TEXT
);"
    )
}

/// 默认向量表名（维度写死在表内，切模型走「建新表 + 切 active」而非改这张表）。
pub const VEC_TABLE: &str = "vec_memory";

fn is_safe_ident(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// 一次建库的产物：每张表是「新建」还是「已存在」，供 M1 断言与日志使用。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaStatus {
    /// 本次真正新建的对象（`CREATE ... IF NOT EXISTS` 之前不存在）。
    pub created: Vec<String>,
    /// 已存在、本次未改动的对象。
    pub present: Vec<String>,
    /// 库里 `meta.schema_version` 的当前值。
    pub schema_version: i64,
    /// trigram 分词器是否可用（SQLite < 3.34 会缺；缺了就少一条兜底路，必须可见）。
    pub trigram_available: bool,
}

impl SchemaStatus {
    /// 人类可读的一行摘要（进 info 日志，不进水区）。
    pub fn summary(&self) -> String {
        format!(
            "memory.db schema v{}：新建 {} 项、已存在 {} 项、trigram={}",
            self.schema_version,
            self.created.len(),
            self.present.len(),
            if self.trigram_available {
                "ok"
            } else {
                "unavailable"
            }
        )
    }
}

/// M1：幂等建库。只建本域自己的对象，**不触碰任何旧表**。
///
/// 顺序有讲究：
/// 1. 先建 `meta`（版本戳记的家）；
/// 2. 再建 `memory` 主表 + 索引（其余表都引用它的 id）；
/// 3. 然后 `memory_link` / 版本表 / 台账 / 权重表 / registry；
/// 4. 最后 FTS 虚表与 vec0 虚表——trigram 可能因 SQLite 版本过旧而失败、
///    vec0 可能因扩展没编进来而失败，两者**都不阻断建库**（它们是加速路而非主路），
///    但会如实记进 [`SchemaStatus`] 与 `vector::vector_state`，检索侧据此走 ④.3 的降级档。
pub fn ensure_memory_schema(conn: &Connection, now_ms: i64) -> Result<SchemaStatus, String> {
    let mut status = SchemaStatus::default();

    let batches: &[(&str, &str)] = &[
        ("meta", DDL_META),
        ("memory", DDL_MEMORY),
        ("memory[index]", DDL_MEMORY_INDEXES),
        ("memory_link", DDL_MEMORY_LINK),
        ("memory_version", DDL_MEMORY_VERSION),
        ("memory_ledger", DDL_MEMORY_LEDGER),
        ("embedding_registry", DDL_EMBEDDING_REGISTRY),
        ("retrieval_weights", DDL_RETRIEVAL_WEIGHTS),
        ("memory_fts", DDL_MEMORY_FTS),
    ];
    for (name, ddl) in batches {
        let existed = object_exists(conn, name)?;
        conn.execute_batch(ddl)
            .map_err(|e| format!("建表 {name} 失败: {e}"))?;
        if existed {
            status.present.push((*name).to_string());
        } else {
            status.created.push((*name).to_string());
        }
    }

    // trigram 兜底：单独试，失败只记账不失败（虚表不存在时检索路径自动少一路）。
    let trig_existed = object_exists(conn, "memory_trig")?;
    match conn.execute_batch(DDL_MEMORY_TRIGRAM) {
        Ok(()) => {
            status.trigram_available = true;
            if trig_existed {
                status.present.push("memory_trig".to_string());
            } else {
                status.created.push("memory_trig".to_string());
            }
        }
        Err(e) => {
            status.trigram_available = false;
            tracing::warn!(
                error = %e,
                "memory.db：trigram 兜底虚表建不起来（SQLite 版本或编译开关），短查询只剩 LIKE 扫描"
            );
        }
    }

    let vec_existed = object_exists(conn, VEC_TABLE)?;
    seed_retrieval_weights(conn, now_ms)?;

    // 向量虚表：设计册 ③.1 把它算作 `memory.db` 的契约对象之一，所以**建库就建**，
    // 而不是等第一次写入。失败（扩展没编进来 / DDL 被引擎拒）只记账不阻断——
    // 那正是 ④.3 的 L-fts 档，绝不能拿假表假数据顶上。
    match crate::memory::vector::ensure_default_vec_table(conn) {
        Ok(false) => tracing::warn!(
            "memory.db：sqlite-vec 扩展不可用，向量路本次不建表（检索自动降级 L-fts）"
        ),
        Err(e) => tracing::warn!(error = %e, "memory.db：vec0 虚表建不起来，向量路降级"),
        Ok(true) => {
            if vec_existed {
                status.present.push(VEC_TABLE.to_string());
            } else {
                status.created.push(VEC_TABLE.to_string());
            }
        }
    }

    // 版本戳记：缺则写、有则核对。**不静默改**旧库的版本号——旧版本号高于本程序
    // 支持的版本时如实报错，让调用方决定是回滚还是升级程序（降级跑会读到不懂的 schema）。
    let stored: Option<i64> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            [SCHEMA_VERSION_KEY],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| format!("读 meta.schema_version 失败: {e}"))?
        .and_then(|v| v.parse::<i64>().ok());
    match stored {
        None => {
            conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)",
                rusqlite::params![SCHEMA_VERSION_KEY, MEMORY_SCHEMA_VERSION.to_string()],
            )
            .map_err(|e| format!("写 meta.schema_version 失败: {e}"))?;
            status.schema_version = MEMORY_SCHEMA_VERSION;
        }
        Some(v) if v > MEMORY_SCHEMA_VERSION => {
            return Err(format!(
                "memory.db 的 schema 版本 {v} 高于本程序支持的 {MEMORY_SCHEMA_VERSION}，\
                 拒绝按旧口径读写（升级程序或从备份回滚，不得改库凑数）"
            ));
        }
        Some(v) => {
            if v < MEMORY_SCHEMA_VERSION {
                conn.execute(
                    "UPDATE meta SET value = ?2 WHERE key = ?1",
                    rusqlite::params![SCHEMA_VERSION_KEY, MEMORY_SCHEMA_VERSION.to_string()],
                )
                .map_err(|e| format!("升级 meta.schema_version 失败: {e}"))?;
            }
            status.schema_version = MEMORY_SCHEMA_VERSION;
        }
    }
    Ok(status)
}

/// 权重种子（④.2 起点值）。只在**缺行**时写入，已有行绝不覆盖：
/// 观察到的漂移（例如有人手工调过）比设计起点更值得保留。
fn seed_retrieval_weights(conn: &Connection, now_ms: i64) -> Result<(), String> {
    for row in DEFAULT_RETRIEVAL_WEIGHTS {
        conn.execute(
            "INSERT INTO retrieval_weights
               (kind, w_relevance, w_recency, w_importance, w_frequency, source, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(kind) DO NOTHING",
            rusqlite::params![
                row.kind,
                row.w_relevance,
                row.w_recency,
                row.w_importance,
                row.w_frequency,
                row.source,
                now_ms
            ],
        )
        .map_err(|e| format!("写权重种子 {} 失败: {e}", row.kind))?;
    }
    Ok(())
}

/// 一行权重（结构与表列一一对应，RPC 观测面直接序列化它）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeightRow {
    pub kind: &'static str,
    pub w_relevance: f64,
    pub w_recency: f64,
    pub w_importance: f64,
    pub w_frequency: f64,
    pub source: &'static str,
}

/// 设计册 ④.2 的权重起点值。
///
/// ⚠️ **起点而非结论**：这些数没有经过自建中文标注集回归（设计册 P5 要求），
/// `source` 字段因此统一写 `design-2026-12-03#4.2 (unmeasured start)`——
/// 任何人从 RPC 里看到权重，同时也看到「它还没被测量过」这个事实。
/// 频率项一律 `≤ 0.10` 且只调序（④.2 表）。
pub const DEFAULT_RETRIEVAL_WEIGHTS: &[WeightRow] = &[
    WeightRow {
        kind: "session",
        w_relevance: 0.30,
        w_recency: 0.40,
        w_importance: 0.30,
        w_frequency: 0.10,
        source: WEIGHT_SOURCE,
    },
    WeightRow {
        kind: "fact",
        w_relevance: 0.40,
        w_recency: 0.10,
        w_importance: 0.50,
        w_frequency: 0.10,
        source: WEIGHT_SOURCE,
    },
    WeightRow {
        kind: "profile",
        w_relevance: 0.40,
        w_recency: 0.10,
        w_importance: 0.50,
        w_frequency: 0.10,
        source: WEIGHT_SOURCE,
    },
    WeightRow {
        kind: "reflection",
        w_relevance: 0.40,
        w_recency: 0.10,
        w_importance: 0.50,
        w_frequency: 0.10,
        source: WEIGHT_SOURCE,
    },
    WeightRow {
        kind: "lesson",
        w_relevance: 0.40,
        w_recency: 0.10,
        w_importance: 0.50,
        w_frequency: 0.10,
        source: WEIGHT_SOURCE,
    },
];

pub const WEIGHT_SOURCE: &str = "design-2026-12-03#4.2 (unmeasured start)";

/// 生效权重（读取侧的 owned 版本：库里的 `kind`/`source` 是文本列，可能是运维手改的，
/// 不能塞进 `&'static str`）。
#[derive(Debug, Clone, PartialEq)]
pub struct WeightConfig {
    pub kind: String,
    pub w_relevance: f64,
    pub w_recency: f64,
    pub w_importance: f64,
    pub w_frequency: f64,
    /// 这条权重的来历：`db` = 库里已有行；其余是设计起点常量。
    pub source: String,
}

impl From<WeightRow> for WeightConfig {
    fn from(r: WeightRow) -> Self {
        Self {
            kind: r.kind.to_string(),
            w_relevance: r.w_relevance,
            w_recency: r.w_recency,
            w_importance: r.w_importance,
            w_frequency: r.w_frequency,
            source: r.source.to_string(),
        }
    }
}

/// 读取某 kind 的生效权重；库里缺行时回落到设计起点值（`source` 如实区分）。
pub fn weights_for(conn: &Connection, kind: &str) -> WeightConfig {
    let fallback = DEFAULT_RETRIEVAL_WEIGHTS
        .iter()
        .find(|r| r.kind == kind)
        .or_else(|| DEFAULT_RETRIEVAL_WEIGHTS.first())
        .copied()
        .map(WeightConfig::from)
        .unwrap_or(WeightConfig {
            kind: kind.to_string(),
            w_relevance: 0.40,
            w_recency: 0.10,
            w_importance: 0.50,
            w_frequency: 0.10,
            source: WEIGHT_SOURCE.to_string(),
        });
    conn.query_row(
        "SELECT kind, w_relevance, w_recency, w_importance, w_frequency, source
         FROM retrieval_weights WHERE kind = ?1",
        [kind],
        |r| {
            Ok(WeightConfig {
                kind: r.get(0)?,
                w_relevance: r.get(1)?,
                w_recency: r.get(2)?,
                w_importance: r.get(3)?,
                w_frequency: r.get(4)?,
                source: r.get(5)?,
            })
        },
    )
    .unwrap_or(fallback)
}

/// 对象是否已存在（普通表、虚表、索引都算）。
pub fn object_exists(conn: &Connection, name: &str) -> Result<bool, String> {
    conn.prepare("SELECT 1 FROM sqlite_master WHERE name = ?1 LIMIT 1")
        .map_err(|e| e.to_string())?
        .exists(rusqlite::params![name])
        .map_err(|e| e.to_string())
}

/// 磁盘上真实的 DDL 文本（schema 指纹的原料）。
///
/// 为什么读 `sqlite_master.sql` 而不是「列存在性」：外部内容 FTS 表不能 ALTER，
/// 历史缺陷（`session_id` 参与索引）从列存在性上完全看不出来，只有 DDL 文本能证明
/// 「这一份索引是哪一代口径建的」。
pub fn ddl_of(conn: &Connection, name: &str) -> Option<String> {
    conn.query_row(
        "SELECT sql FROM sqlite_master WHERE name = ?1",
        [name],
        |r| r.get::<_, Option<String>>(0),
    )
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_memory() -> Connection {
        // 早于 open 注册 sqlite-vec：`ensure_schema_creates_every_contracted_object`
        // 断言的是「契约对象齐不齐」，把 `vec_memory` 的缺席留给连接创建顺序决定就是假绿。
        crate::memory::vector::ensure_extension_registered();
        let db = Connection::open_in_memory().expect("in-memory sqlite");
        crate::memory::tune_connection(&db).expect("pragma");
        db
    }

    #[test]
    fn ensure_schema_creates_every_contracted_object() {
        let db = in_memory();
        let st = ensure_memory_schema(&db, 1_700_000_000_000).expect("schema");
        for name in [
            "meta",
            "memory",
            "memory_link",
            "memory_fts",
            "memory_version",
            "memory_ledger",
            "embedding_registry",
            "retrieval_weights",
            VEC_TABLE,
        ] {
            assert!(object_exists(&db, name).unwrap(), "缺少契约对象 {name}");
        }
        assert_eq!(st.schema_version, MEMORY_SCHEMA_VERSION);
        assert!(st.created.iter().any(|n| n == "memory"));
    }

    #[test]
    fn ensure_schema_is_idempotent_and_keeps_rows() {
        let db = in_memory();
        ensure_memory_schema(&db, 1).unwrap();
        db.execute(
            "INSERT INTO memory (kind, text, created_at) VALUES ('fact','甲',10)",
            [],
        )
        .unwrap();
        let again = ensure_memory_schema(&db, 2).unwrap();
        assert!(again.created.iter().all(|n| n != "memory"));
        assert!(again.present.iter().any(|n| n == "memory"));
        let rows: i64 = db
            .query_row("SELECT COUNT(*) FROM memory", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "重复建库不得清空已有记忆");
    }

    #[test]
    fn ledger_is_append_only() {
        let db = in_memory();
        ensure_memory_schema(&db, 5).unwrap();
        db.execute(
            "INSERT INTO memory_ledger (at_ms, op, target, reason) VALUES (5,'insert','memory:1','t')",
            [],
        )
        .unwrap();
        let upd = db.execute(
            "UPDATE memory_ledger SET reason = 'tampered' WHERE id = 1",
            [],
        );
        assert!(upd.is_err(), "台账必须拒绝 UPDATE（否则清理数字可被改写）");
        let del = db.execute("DELETE FROM memory_ledger WHERE id = 1", []);
        assert!(del.is_err(), "台账必须拒绝 DELETE");
    }

    #[test]
    fn weights_seeded_once_and_readable() {
        let db = in_memory();
        ensure_memory_schema(&db, 9).unwrap();
        ensure_memory_schema(&db, 10).unwrap();
        let n: i64 = db
            .query_row("SELECT COUNT(*) FROM retrieval_weights", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, DEFAULT_RETRIEVAL_WEIGHTS.len() as i64, "种子必须幂等");
        let w = weights_for(&db, "session");
        assert!((w.w_recency - 0.40).abs() < 1e-9);
        assert!(w.w_frequency <= 0.10 + 1e-9, "频率项封顶 0.10");
    }

    #[test]
    fn vec0_ddl_rejects_unsafe_ident_and_bad_dim() {
        assert!(vec0_ddl("vec_memory; DROP TABLE memory", 512, false).is_empty());
        assert!(vec0_ddl("vec_memory", 0, false).is_empty());
        let ddl = vec0_ddl("vec_memory", 512, true);
        assert!(ddl.contains("float[512] distance_metric=cosine"));
        assert!(ddl.contains("kind TEXT partition key"));
        assert!(!vec0_ddl("vec_memory", 512, false).contains("partition key"));
    }

    /// 断言对象是**链接进来的那版 sqlite-vec 认不认**，不是「我们以为的语法」。
    /// 上一版这里钉的是 0.2 的表级 `partition key = kind`，测试绿、建表红——
    /// 因为 DDL 从没真的在引擎上跑过一次。
    #[test]
    fn vec0_ddl_is_accepted_by_the_linked_engine() {
        for partition in [true, false] {
            let db = in_memory();
            let ddl = vec0_ddl("vec_probe", 64, partition);
            db.execute_batch(&ddl).unwrap_or_else(|e| {
                panic!("vec0 拒收本模块生成的 DDL（partition={partition}）: {e}\n{ddl}")
            });
            // 幂等重跑不得报错（建库每次开库都会走一遍）。
            db.execute_batch(&ddl)
                .unwrap_or_else(|e| panic!("vec0 DDL 重跑失败: {e}"));
            let kind_column = if partition { "kind" } else { "+kind" };
            assert!(ddl.contains(kind_column), "分区形态与列声明不符: {ddl}");
        }
        // 建库路径真的把 vec 表建出来了（扩展在位时）。
        let db = in_memory();
        ensure_memory_schema(&db, 7).unwrap();
        assert!(
            object_exists(&db, VEC_TABLE).unwrap(),
            "vec0 扩展可用时，建库必须把向量表建出来（否则向量路永远缺席且无人报错）"
        );
        assert_eq!(crate::memory::vector::vector_state(&db).label(), "ready");
    }
}
