//! 向量路：sqlite-vec（vec0）+ 嵌入**版本注册表**（工单 #27a · 设计册 ④.1 / ④.4）
//!
//! # 许可与链接方式（设计册的硬约束）
//!
//! `sqlite-vec` 是 MIT/Apache-2.0 的单文件 C 扩展，官方 Rust crate 把源码 vendored 进来、
//! 用 `cc` 在**构建期静态链接**，再经 `sqlite3_auto_extension()` 注册进 bundled SQLite。
//! 因此 Tauri/Windows 产物里**没有额外的 DLL**，不存在「打包环境禁用扩展 / 路径丢失」这一类风险
//! （调研B §2.2）。本文件是该注册动作的唯一落点。
//!
//! # 为什么「换模型 = 换表」，以及为什么按**表级**而不是**行级**打戳
//!
//! vec0 的维度写死在建表语句里（`embedding float[512]`），换不同维度的模型只能建新表。
//! 设计册 ④.4 要求「每条向量行带 model_id」——本表用**表级戳记**（`meta.vector_model_id`）
//! 等价实现并更强：一张表在任意时刻只承载一个模型（维度约束使然），因此
//! 「行里再存一份 model_id」既不能进 `WHERE`（vec0 的 auxiliary 列不参与约束），
//! 也不会比表级戳记多检测出任何状态。戳记失配 → 整表判 stale → 自动降 L-fts。
//!
//! # 诚实边界（必须能在结果里看见）
//!
//! 默认嵌入后端是**特征哈希**，不是语义模型（`memory/scoring.rs:80` 的
//! `LOCAL_HASH_IS_SEMANTIC = false` 同源）。[`HashEmbedder`] 提供确定性的 512 维投影，
//! 让 vec0 这条路**在离线、无权重、零下载**的前提下也能跑通并产出真实测得的数据；
//! 但它的召回**不承载真实语义**，所以 [`ModelSpec::semantic`] 恒为 `false`，
//! 检索结果必须把 `semantic=false` 一起交出去。真语义后端通过 [`set_embedder`]
//! 注入（`real-embed` + bge-small-zh 一类），registry 里另立一行、切 `active` 指针。
//! 这条接缝不碰网关：谁注入了什么，`embedding_registry` 与检索响应里都看得见。

use std::sync::{Arc, Mutex, Once, OnceLock};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::memory::lexical;

/// 设计册 ④.1 的向量维度（bge-small-zh-v1.5）。注入别的模型时以注入方为准。
pub const DEFAULT_VEC_DIM: usize = 512;

/// 默认（无模型）注册项的标识。
pub const HASH_MODEL_ID: &str = "marguerite-hash-512";

/// 建表时按分区最小规模决定是否 `partition key`。
///
/// vec0 官方警告：每个分区值应有 100+ 向量，否则 oversharding 反而变慢。
/// 五个 kind × 100 是「分区有意义」的最小账，低于它就不分区（宁可不加速，不要减速）。
pub const PARTITION_MIN_ROWS_PER_KIND: i64 = 100;

/// 非分区表上做 `kind` 过滤时的多取倍率（见 [`search_knn`] 的形态分支）。
/// 4× 是「一条 auxiliary 过滤最多滤掉四分之三」的经验上限，写死成常量而不是
/// 无界放大：L-like 那档已经说明「扫全表换召回」不是本设计要的东西。
pub const AUX_FILTER_OVERFETCH: usize = 4;

/// 一条嵌入模型注册项（= 设计册 ④.4 `embedding_registry` 的一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelSpec {
    pub model_id: String,
    pub dim: usize,
    pub version: String,
    /// `hash512` | `ort-cpu-int8` | `ort-cuda-fp16`
    pub runtime: String,
    /// `none` | `int8` | `binary`
    pub quant: String,
    /// 检索指令前缀。**它也是版本的一部分**：同权重不同前缀 = 不同向量空间。
    pub prefix_instruction: String,
    /// 该后端是否承载真实语义（默认哈希后端 = false，必须如实上报）。
    pub semantic: bool,
}

impl ModelSpec {
    /// 默认离线注册项：特征哈希 512 维。
    pub fn hash_default() -> Self {
        Self {
            model_id: HASH_MODEL_ID.to_string(),
            dim: DEFAULT_VEC_DIM,
            version: lexical::TOKENIZER_VERSION.to_string(),
            runtime: "hash512".to_string(),
            quant: "none".to_string(),
            prefix_instruction: String::new(),
            semantic: false,
        }
    }
}

/// 嵌入后端接缝（同步、确定性；与 `memory::embedding::Embedding` 的区别是
/// 这里产出 vec0 需要的 `f32` 并自带模型身份）。
pub trait Embedder: Send + Sync {
    fn model(&self) -> ModelSpec;
    /// 返回 `None` = 这次嵌入不可用（模型加载失败 / 空文本）。
    /// 调用方**不得**把失败当零向量塞进索引——那会让该行永远「谁都不像」。
    fn embed(&self, text: &str) -> Option<Vec<f32>>;
}

/// 零依赖特征哈希嵌入（默认后端）。
///
/// 口径：[`lexical::tokens`] 词元 → FNV-1a 哈希到 `dim` 个桶，按词元出现次数累加
/// （`1 + ln tf`，抑制长文档），子线性后 L2 归一化，使 vec0 的 cosine 距离即点积距离。
/// **确定性**（同输入同向量）是它能进单测与基准的前提；它也**不是语义**模型。
pub struct HashEmbedder {
    dim: usize,
}

impl HashEmbedder {
    pub fn new(dim: usize) -> Self {
        Self {
            dim: dim.clamp(16, 4096),
        }
    }
}

impl Default for HashEmbedder {
    fn default() -> Self {
        Self::new(DEFAULT_VEC_DIM)
    }
}

impl Embedder for HashEmbedder {
    fn model(&self) -> ModelSpec {
        ModelSpec {
            model_id: format!("marguerite-hash-{}", self.dim),
            dim: self.dim,
            ..ModelSpec::hash_default()
        }
    }

    fn embed(&self, text: &str) -> Option<Vec<f32>> {
        let tokens = lexical::tokens(text);
        if tokens.is_empty() {
            return None;
        }
        let mut counts: Vec<f64> = vec![0.0; self.dim];
        for tk in &tokens {
            let h = fnv1a64(tk.as_str());
            let idx = (h % self.dim as u64) as usize;
            // 符号位让不同词元的碰撞倾向于相消而不是叠加，减少「谁都相似」的假阳性。
            let sign = if (h >> 63) & 1 == 1 { 1.0 } else { -1.0 };
            counts[idx] += sign;
        }
        let norm = counts.iter().map(|x| x * x).sum::<f64>().sqrt();
        if norm <= f64::EPSILON {
            return None;
        }
        Some(counts.iter().map(|x| (x / norm) as f32).collect())
    }
}

fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn embedder_cell() -> &'static Mutex<Arc<dyn Embedder>> {
    static E: OnceLock<Mutex<Arc<dyn Embedder>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Arc::new(HashEmbedder::default())))
}

/// 当前生效的嵌入后端。
pub fn current_embedder() -> Arc<dyn Embedder> {
    embedder_cell()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// 注入真实模型后端（`real-embed` 的 bge-small-zh、或测试用的确定性替身）。
///
/// 注入即改变向量口径，因此调用方**必须**随后跑 [`crate::memory::memstore::MemoryStore::sync_vector_index`]：
/// 维度/模型失配的旧向量会被判 stale 并降级为 L-fts，直到重建追平。
pub fn set_embedder(e: Arc<dyn Embedder>) {
    *embedder_cell().lock().unwrap_or_else(|e| e.into_inner()) = e;
}

/// 复位为默认哈希后端（测试之间互不串扰用）。
pub fn reset_embedder() {
    set_embedder(Arc::new(HashEmbedder::default()));
}

/// 把扩展注册进进程内的 SQLite（幂等）。
///
/// ⚠️ **调用时机是硬契约：必须在 `Connection::open*` 之前。**
/// `sqlite3_auto_extension` 是进程级动作，但它只在**连接创建的那一刻**被 SQLite 咨询一次：
/// 注册之前就已经打开的连接，永远看不见 `vec0`/`vec_version()`，之后也补不上
/// （`SELECT vec_version()` 在那条连接上恒定失败）。
/// 本次实测踩过这条：`MemoryStore::open` 里先 open 连接、再到 `extension_available()` 才注册，
/// 于是**同进程第一个** `memory.db` 拿不到向量表，`vector_state` 一路 `init-failed`，
/// 检索永久停在 L-fts；同进程的第二个库（重建基准）却是 `ready`。
/// 生产里网关只开一次 `memory.db` = 向量路对整条进程生命周期静默缺席。
/// 注册本身不给既有库加行为，只有建 vec0 表才会，而建表只发生在 `memory.db`。
pub fn ensure_extension_registered() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute::<
            *const (),
            unsafe extern "C" fn(
                *mut rusqlite::ffi::sqlite3,
                *mut *const std::os::raw::c_char,
                *const rusqlite::ffi::sqlite3_api_routines,
            ) -> std::os::raw::c_int,
        >(
            sqlite_vec::sqlite3_vec_init as *const ()
        )));
    });
}

/// 扩展是否真的可用（不可用时 `vec_version()` 查询会失败——**以实测为准，不猜**）。
pub fn extension_available(conn: &Connection) -> bool {
    ensure_extension_registered();
    conn.query_row("SELECT vec_version()", [], |r| r.get::<_, String>(0))
        .is_ok()
}

/// 向量索引的可用性状态（设计册 ④.3 的降级判据来源）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorState {
    /// vec0 就绪且维度/模型与 active 注册项一致 → 可走 L-full。
    Ready,
    /// 没有嵌入后端可产出向量。
    NoEmbedder,
    /// 扩展加载失败（vec_version 不可用）。
    InitFailed,
    /// 表不存在（未启用向量路）。
    Missing,
    /// 表存在但承载的是别的模型 → 只走 FTS，并在结果里标 `vector-stale`。
    Stale {
        table_model: String,
        active_model: String,
    },
}

impl VectorState {
    pub fn usable(&self) -> bool {
        matches!(self, VectorState::Ready)
    }
    /// 降级原因标签（进 `meta.retrieval_reason`，RPC 与 UI 同源）。
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            VectorState::Ready => None,
            VectorState::NoEmbedder => Some("model-missing"),
            VectorState::InitFailed => Some("vec-init-failed"),
            VectorState::Missing => Some("vec-table-missing"),
            VectorState::Stale { .. } => Some("vector-stale"),
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            VectorState::Ready => "ready",
            VectorState::NoEmbedder => "no-embedder",
            VectorState::InitFailed => "init-failed",
            VectorState::Missing => "missing",
            VectorState::Stale { .. } => "stale",
        }
    }
}

/// `meta` 里记向量表身份的键。
pub const VECTOR_MODEL_KEY: &str = "vector_model_id";
pub const VECTOR_DIM_KEY: &str = "vector_dim";

/// 登记模型（幂等）。`activate = true` 时把它设为唯一 active 行。
pub fn register_model(
    conn: &Connection,
    spec: &ModelSpec,
    activate: bool,
    now_ms: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO embedding_registry
           (model_id, dim, version, runtime, quant, prefix_instruction, created_at, active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(model_id) DO UPDATE SET
           dim = excluded.dim, version = excluded.version, runtime = excluded.runtime,
           quant = excluded.quant, prefix_instruction = excluded.prefix_instruction,
           active = MAX(active, excluded.active)",
        rusqlite::params![
            spec.model_id,
            spec.dim as i64,
            spec.version,
            spec.runtime,
            spec.quant,
            spec.prefix_instruction,
            now_ms,
            if activate { 1 } else { 0 }
        ],
    )
    .map_err(|e| format!("登记嵌入模型失败: {e}"))?;
    if activate {
        set_active_model(conn, &spec.model_id)?;
    }
    Ok(())
}

/// 切换 active 指针（设计册 ④.4「追平后原子切 active」的那一步）。
pub fn set_active_model(conn: &Connection, model_id: &str) -> Result<(), String> {
    let known: Option<String> = conn
        .query_row(
            "SELECT model_id FROM embedding_registry WHERE model_id = ?1",
            [model_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if known.is_none() {
        return Err(format!("模型 {model_id} 未登记，不能设为 active"));
    }
    conn.execute_batch("UPDATE embedding_registry SET active = 0;")
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE embedding_registry SET active = 1 WHERE model_id = ?1",
        [model_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 当前 active 模型（无注册行 = `None`，调用方决定是否登记默认项）。
pub fn active_model(conn: &Connection) -> Result<Option<ModelSpec>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT model_id, dim, version, runtime, quant, prefix_instruction
             FROM embedding_registry WHERE active = 1 ORDER BY created_at DESC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let row = stmt
        .query_map([], |r| {
            let model_id: String = r.get(0)?;
            let runtime: String = r.get(3)?;
            Ok(ModelSpec {
                model_id: model_id.clone(),
                dim: r.get::<_, i64>(1)? as usize,
                version: r.get(2)?,
                quant: r.get(4)?,
                runtime: runtime.clone(),
                prefix_instruction: r.get(5)?,
                semantic: !(runtime.starts_with("hash") || model_id.starts_with("marguerite-hash")),
            })
        })
        .map_err(|e| e.to_string())?
        .next()
        .and_then(|x| x.ok());
    Ok(row)
}

/// 列出全部注册项（供观测面）。
pub fn list_models(conn: &Connection) -> Vec<(ModelSpec, bool, i64)> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT model_id, dim, version, runtime, quant, prefix_instruction, active, created_at
         FROM embedding_registry ORDER BY created_at",
    ) else {
        return Vec::new();
    };
    let rows = stmt
        .query_map([], |r| {
            let model_id: String = r.get(0)?;
            let runtime: String = r.get(3)?;
            Ok((
                ModelSpec {
                    model_id: model_id.clone(),
                    dim: r.get::<_, i64>(1)? as usize,
                    version: r.get(2)?,
                    quant: r.get(4)?,
                    runtime: runtime.clone(),
                    prefix_instruction: r.get(5)?,
                    semantic: !(runtime.starts_with("hash")
                        || model_id.starts_with("marguerite-hash")),
                },
                r.get::<_, i64>(6)? != 0,
                r.get(7)?,
            ))
        })
        .map(|it| it.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();
    rows
}

/// 建 vec0 表（幂等）。返回是否可用。
///
/// 表名固定 [`crate::memory::schema::VEC_TABLE`]；分区键只在语料规模够得上时才建
/// （[`PARTITION_MIN_ROWS_PER_KIND] 的注释）。
pub fn ensure_vec_table(
    conn: &Connection,
    dim: usize,
    partition_on_kind: bool,
) -> Result<bool, String> {
    if !extension_available(conn) {
        return Ok(false);
    }
    let ddl =
        crate::memory::schema::vec0_ddl(crate::memory::schema::VEC_TABLE, dim, partition_on_kind);
    if ddl.is_empty() {
        return Err(format!("非法的 vec0 DDL 参数（dim = {dim}）"));
    }
    match conn.execute_batch(&ddl) {
        Ok(()) => Ok(true),
        Err(e) => {
            tracing::warn!(error = %e, dim, "memory.db：vec0 虚表建不起来，向量路本次不可用");
            Err(format!("建 vec0 表失败: {e}"))
        }
    }
}

/// 按**当前注册口径**建默认向量表（建库路径 M1 调用；换模型由 [`rebuild_vectors`] 负责换形）。
///
/// 维度取自 active 注册项（没有注册项就用默认哈希后端的 512），分区形态取自
/// [`should_partition`]——空库按设计稿先分区，等语料进来后由 M3 重建时重新判定。
/// 返回 `false` = sqlite-vec 扩展不可用，**调用方必须把向量路当作缺席**（④.3 L-fts）。
pub fn ensure_default_vec_table(conn: &Connection) -> Result<bool, String> {
    let dim = active_model(conn)?
        .map(|s| s.dim)
        .unwrap_or(DEFAULT_VEC_DIM)
        .clamp(4, 4096);
    let partition = should_partition(conn, dim);
    ensure_vec_table(conn, dim, partition)
}

/// 现存的向量表是不是**分区表**（决定 `kind` 能不能进 `WHERE`）。
///
/// 判据用 `sqlite_master.sql` 而不是 `meta` 里的一个键：本模块的口径纪律就是
/// 「schema 漂移要看真实 DDL 文本」，多存一份状态只会多出一种「两边不一致」的坏状态。
fn vec_table_is_partitioned(conn: &Connection) -> bool {
    crate::memory::schema::ddl_of(conn, crate::memory::schema::VEC_TABLE)
        .map(|sql| sql.to_ascii_lowercase().contains("partition key"))
        .unwrap_or(false)
}

/// 向量索引的就绪状态（表级戳记 vs active 模型）。
pub fn vector_state(conn: &Connection) -> VectorState {
    if !extension_available(conn) {
        return VectorState::InitFailed;
    }
    if !crate::memory::schema::object_exists(conn, crate::memory::schema::VEC_TABLE)
        .unwrap_or(false)
    {
        return VectorState::Missing;
    }
    let table_model: Option<String> = meta_stamp(conn, VECTOR_MODEL_KEY);
    let active = active_model(conn).ok().flatten();
    match (table_model, active) {
        (Some(t), Some(a)) if t != a.model_id => VectorState::Stale {
            table_model: t,
            active_model: a.model_id,
        },
        (None, Some(a)) => VectorState::Stale {
            table_model: "(缺戳记)".to_string(),
            active_model: a.model_id,
        },
        _ => VectorState::Ready,
    }
}

/// 读 `meta` 里的一个文本戳记（表级口径身份的家）。
pub fn meta_stamp(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

/// 写 `meta` 戳记（幂等覆盖）。
pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 把向量表的身份钉死成某个模型（表级戳记，见模块头「为什么按表级打戳」）。
pub fn stamp_model(conn: &Connection, spec: &ModelSpec) -> Result<(), String> {
    set_meta(conn, VECTOR_MODEL_KEY, &spec.model_id)?;
    set_meta(conn, VECTOR_DIM_KEY, &spec.dim.to_string())
}

/// 写入/更新一条向量（同事务内由 `memstore` 调用）。
///
/// 返回 `false` = 该条没有向量（嵌入不可用 / 向量路缺席 / 口径 stale），
/// **不阻塞写路径**（设计册 ④.1）。
///
/// ⚠️ vec0 **不实现 SQLite 的冲突解决位**：`INSERT OR REPLACE` 在 0.1.9 里照样按
/// 「主键重复」报错（`sqlite-vec.c:4304`），所谓 upsert 只能是**先删后插**。
/// 两步必须在同一事务里，否则中途失败会留下「行被删了但新向量没写进去」的静默丢向量。
pub fn upsert(
    conn: &Connection,
    memory_id: i64,
    kind: &str,
    tier: &str,
    vec: &[f32],
) -> Result<bool, String> {
    if vector_state(conn) != VectorState::Ready {
        return Ok(false);
    }
    let bytes = encode(vec);
    conn.execute("DELETE FROM vec_memory WHERE memory_id = ?1", [memory_id])
        .map_err(|e| format!("覆盖 vec_memory 旧行失败: {e}"))?;
    conn.execute(
        "INSERT INTO vec_memory(memory_id, embedding, kind, tier) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![memory_id, bytes, kind, tier],
    )
    .map_err(|e| format!("写 vec_memory 失败: {e}"))?;
    Ok(true)
}

/// 删除向量行（tombstone / forget 时索引不留僵尸，设计册 ⑥.4 C4）。
pub fn remove(conn: &Connection, memory_id: i64) -> Result<(), String> {
    if !crate::memory::schema::object_exists(conn, crate::memory::schema::VEC_TABLE)
        .unwrap_or(false)
    {
        return Ok(());
    }
    conn.execute("DELETE FROM vec_memory WHERE memory_id = ?1", [memory_id])
        .map_err(|e| format!("删 vec_memory 行失败: {e}"))?;
    Ok(())
}

/// KNN 检索。
///
/// `kind` 的过滤位置**取决于表的真实形态**（`vec_table_is_partitioned`）：
/// - 分区表 → 下推到 `WHERE`（vec0 只为分区键和向量列建约束能力）；
/// - 非分区表（`kind` 是 `+kind` auxiliary 列）→ vec0 会直接判
///   「An illegal WHERE constraint was provided on a vec0 auxiliary column」，
///   只能多取一批再在 Rust 侧过滤。多取的倍率写死在 [`AUX_FILTER_OVERFETCH`]，
///   它是**召回率的诚实折损**（top-k 再过滤必然可能少于 k 条），不是静默兜底：
///   想让过滤回到下推，就把表建成分区表（M3 重建会按语料规模自动改形）。
pub fn search_knn(
    conn: &Connection,
    query: &[f32],
    k: usize,
    kind_filter: Option<&str>,
) -> Result<Vec<(i64, f64)>, String> {
    if query.is_empty() || k == 0 || vector_state(conn) != VectorState::Ready {
        return Ok(Vec::new());
    }
    let bytes = encode(query);
    let pushdown = kind_filter.is_some() && vec_table_is_partitioned(conn);
    let fetch_k = match kind_filter {
        Some(_) if !pushdown => k.saturating_mul(AUX_FILTER_OVERFETCH).max(k),
        _ => k,
    };
    // 三个分支各自 prepare + 绑定参数（`params!` 的形状不同，没法共用一个闭包）。
    // 每支都用 `let` 收束：QueryMap 借了 stmt，写成尾表达式会让临时量活过 stmt 的作用域。
    let rows: Vec<(i64, f64)> = match (kind_filter, pushdown) {
        (Some(kind), true) => {
            let sql = format!(
                "SELECT memory_id, distance FROM {t} WHERE embedding MATCH ?1 AND k = ?2 AND kind = ?3 ORDER BY distance",
                t = crate::memory::schema::VEC_TABLE
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let hits = stmt
                .query_map(rusqlite::params![bytes, fetch_k as i64, kind], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
                })
                .map_err(|e| e.to_string())?
                .filter_map(|x| x.ok())
                .collect();
            hits
        }
        (Some(kind), false) => {
            // auxiliary 列可读不可约束：把 `kind` 一起选出来，回到 Rust 侧过滤。
            let sql = format!(
                "SELECT memory_id, distance, kind FROM {t} WHERE embedding MATCH ?1 AND k = ?2 ORDER BY distance",
                t = crate::memory::schema::VEC_TABLE
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let hits = stmt
                .query_map(rusqlite::params![bytes, fetch_k as i64], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?
                .filter_map(|x| x.ok())
                .filter(|(_, _, owner)| owner == kind)
                .map(|(id, dist, _)| (id, dist))
                .collect();
            hits
        }
        (None, _) => {
            let sql = format!(
                "SELECT memory_id, distance FROM {t} WHERE embedding MATCH ?1 AND k = ?2 ORDER BY distance",
                t = crate::memory::schema::VEC_TABLE
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let hits = stmt
                .query_map(rusqlite::params![bytes, fetch_k as i64], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
                })
                .map_err(|e| e.to_string())?
                .filter_map(|x| x.ok())
                .collect();
            hits
        }
    };
    Ok(rows.into_iter().take(k).collect())
}

fn encode(v: &[f32]) -> Vec<u8> {
    // vec0 接受小端 f32 的裸 BLOB（zerocopy 路径，不是 JSON —— 后者慢 2.5× 以上，
    // 是调研B §2.3 里那份「1.7s」反例基准的成因之一）。
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// 表内向量行数。
pub fn count(conn: &Connection) -> i64 {
    if !crate::memory::schema::object_exists(conn, crate::memory::schema::VEC_TABLE)
        .unwrap_or(false)
    {
        return 0;
    }
    conn.query_row(
        &format!("SELECT COUNT(*) FROM {}", crate::memory::schema::VEC_TABLE),
        [],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

/// 清空向量表（重建/回滚用；**只动本域自有的向量表**）。
pub fn clear(conn: &Connection) -> Result<(), String> {
    if crate::memory::schema::object_exists(conn, crate::memory::schema::VEC_TABLE).unwrap_or(false)
    {
        conn.execute(
            &format!("DELETE FROM {}", crate::memory::schema::VEC_TABLE),
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 全库重嵌入（M3 / 换模型重建）。
///
/// - 分批：`batch_limit` 控制一次最多重算多少行（sleep-time 限速，防抢 CPU）；
/// - 幂等：按 `memory_id` `INSERT OR REPLACE`，重跑不产生重复；
/// - 失败**不丢数据**：嵌入失败的行留空（向量缺失 → 该行走词法路），计数如实返回。
pub struct RebuildVectorsReport {
    pub scanned: usize,
    pub embedded: usize,
    pub skipped_no_text: usize,
    pub failed: usize,
    pub state: VectorState,
    pub model_id: String,
    pub dim: usize,
}

/// 重建的停止条件：`should_stop` 每批检查一次，返回 true 就中断（可中断可续跑）。
pub fn rebuild_vectors(
    conn: &Connection,
    batch_limit: Option<usize>,
    should_stop: &dyn Fn() -> bool,
) -> Result<RebuildVectorsReport, String> {
    let embedder = current_embedder();
    let spec = embedder.model();
    let rows: Vec<(i64, String, String, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, text, kind, tier FROM memory
                 WHERE deleted_at IS NULL
                 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let it = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|e| e.to_string())?;
        it.filter_map(|x| x.ok()).collect()
    };

    // 维度/身份变了 → 先把旧表整张换掉（表名不变、内容重算），避免出现
    // 「一半向量是 512 维、一半是 384 维」这种永远对不上的库。
    let existing_dim: Option<usize> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            [VECTOR_DIM_KEY],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok());
    let table_present =
        crate::memory::schema::object_exists(conn, crate::memory::schema::VEC_TABLE)
            .unwrap_or(false);
    // 「换口径就换表」判据是**真实 DDL 文本**：维度、以及 `kind` 到底是分区键还是
    // auxiliary 列（后者决定过滤能不能下推）。只比 `meta` 里的维度会漏掉形态漂移，
    // 于是「语料长大了该转分区」这句话永远兑现不了。
    let want_partition = should_partition(conn, spec.dim);
    let shape_matches = crate::memory::schema::ddl_of(conn, crate::memory::schema::VEC_TABLE)
        .map(|sql| {
            sql.to_ascii_lowercase().contains("partition key") == want_partition
                && sql.contains(&format!("float[{}]", spec.dim))
        })
        .unwrap_or(false);
    if table_present && (existing_dim != Some(spec.dim) || !shape_matches) {
        crate::persistence::migrations::drop_owned_table(conn, crate::memory::schema::VEC_TABLE)
            .map_err(|e| e.to_string())?;
    }
    let partition = want_partition;
    if !ensure_vec_table(conn, spec.dim, partition).map_err(|e| e.to_string())? {
        return Ok(RebuildVectorsReport {
            scanned: rows.len(),
            embedded: 0,
            skipped_no_text: 0,
            failed: 0,
            state: vector_state(conn),
            model_id: spec.model_id,
            dim: spec.dim,
        });
    }
    register_model(conn, &spec, true, crate::cache::now_ms() as i64)?;
    stamp_model(conn, &spec)?;

    let mut scanned = 0usize;
    let mut embedded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for (id, text, kind, tier) in rows {
        // 批上限与中断条件**都要**每行查一次：把 `should_stop` 关在 `if let Some(limit)`
        // 里面，等于「不限量就没有中断」——无界全库重嵌入恰恰是最需要能中断的那一种。
        if scanned >= batch_limit.unwrap_or(usize::MAX) {
            break;
        }
        if scanned > 0 && should_stop() {
            break;
        }
        scanned += 1;
        if text.trim().is_empty() {
            skipped += 1;
            continue;
        }
        match embedder.embed(&text) {
            Some(v) if v.len() == spec.dim => {
                if upsert(conn, id, &kind, &tier, &v)? {
                    embedded += 1;
                } else {
                    failed += 1;
                }
            }
            Some(v) => {
                tracing::warn!(
                    got = v.len(),
                    want = spec.dim,
                    "嵌入后端产出的维度与注册口径不符，该行不写向量"
                );
                failed += 1;
            }
            None => skipped += 1,
        }
    }
    Ok(RebuildVectorsReport {
        scanned,
        embedded,
        skipped_no_text: skipped,
        failed,
        state: vector_state(conn),
        model_id: spec.model_id,
        dim: spec.dim,
    })
}

/// 分区判定：语料足够、且**每个 kind 都够**才开（否则 oversharding 反而慢）。
fn should_partition(conn: &Connection, _dim: usize) -> bool {
    let kinds: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT kind) FROM memory WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if kinds == 0 {
        // 空库：按设计稿默认分区（首批数据进来后由 rebuild 重新判定）。
        return true;
    }
    rows / kinds >= PARTITION_MIN_ROWS_PER_KIND
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        // 先注册再开连接：`sqlite3_auto_extension` 对**已打开**的连接无效，
        // 顺序反过来时本模块的用例就只在「别的测试碰巧先注册过」时才绿（flaky 的根）。
        ensure_extension_registered();
        let c = Connection::open_in_memory().expect("in-memory");
        crate::memory::tune_connection(&c).expect("pragma");
        crate::memory::schema::ensure_memory_schema(&c, 1).expect("schema");
        c
    }

    #[test]
    fn hash_embedder_is_deterministic_normalized_and_dim_stable() {
        let e = HashEmbedder::default();
        let a = e.embed("记忆升级需要双路召回").expect("非空");
        let b = e.embed("记忆升级需要双路召回").expect("非空");
        assert_eq!(a, b, "同输入必须同向量（否则基准与测试都不可复现）");
        assert_eq!(a.len(), DEFAULT_VEC_DIM);
        let norm = a.iter().map(|x| (x * x) as f64).sum::<f64>().sqrt();
        assert!((norm - 1.0).abs() < 1e-3, "必须 L2 归一，实际 = {norm}");
        assert!(e.embed("").is_none(), "空文本不得伪装成零向量");
        let other = e
            .embed("完全不同的主题 sqlite migration 回滚")
            .expect("非空");
        assert_ne!(a, other, "不同输入不得撞成同一个向量");
    }

    #[test]
    fn registry_roundtrip_and_active_switch() {
        let c = db();
        let spec = ModelSpec::hash_default();
        register_model(&c, &spec, true, 10).unwrap();
        let extra = ModelSpec {
            model_id: "bge-small-zh-v1.5".to_string(),
            dim: 512,
            version: "v1.5".to_string(),
            runtime: "ort-cpu-int8".to_string(),
            quant: "int8".to_string(),
            prefix_instruction: "为这个句子生成表示以用于检索相关文章：".to_string(),
            semantic: true,
        };
        register_model(&c, &extra, false, 20).unwrap();
        assert_eq!(active_model(&c).unwrap().unwrap().model_id, spec.model_id);
        set_active_model(&c, "bge-small-zh-v1.5").unwrap();
        let act = active_model(&c).unwrap().expect("有 active");
        assert_eq!(act.model_id, "bge-small-zh-v1.5");
        assert!(act.semantic, "ort 运行时必须被认成语义后端");
        assert_eq!(list_models(&c).len(), 2);
        // 未登记模型不得成为 active
        assert!(set_active_model(&c, "nope").is_err());
        // 幂等重登记不产生第二行
        register_model(&c, &spec, false, 30).unwrap();
        assert_eq!(list_models(&c).len(), 2);
    }

    #[test]
    fn active_registry_matches_the_injected_embedder() {
        reset_embedder();
        let c = db();
        let r = rebuild_vectors(&c, None, &|| false).expect("rebuild");
        assert_eq!(r.model_id, current_embedder().model().model_id);
        assert_eq!(r.dim, DEFAULT_VEC_DIM);
        assert_eq!(vector_state(&c), VectorState::Ready);
    }

    #[test]
    fn knn_returns_nearest_first_and_honours_kind_partition() {
        reset_embedder();
        let c = db();
        let texts = [
            ("SQLite FTS5 中文分词与记忆检索", "fact"),
            ("今天会议决定改用 postgres", "session"),
            ("记忆库需要双时态失效标记", "fact"),
        ];
        let e = current_embedder();
        for (i, (t, kind)) in texts.iter().enumerate() {
            let id = i as i64 + 1;
            c.execute(
                "INSERT INTO memory (id, kind, text, created_at) VALUES (?1, ?2, ?3, 1)",
                rusqlite::params![id, kind, t],
            )
            .unwrap();
            let v = e.embed(t).expect("embed");
            assert!(upsert(&c, id, kind, "durable", &v).unwrap());
        }
        let q = e.embed("中文分词怎么做").expect("embed");
        let hits = search_knn(&c, &q, 3, None).unwrap();
        assert_eq!(hits.len(), 3, "全分区 KNN 应拿到三条");
        let fact_only = search_knn(&c, &q, 3, Some("fact")).unwrap();
        assert!(
            fact_only.iter().all(|(id, _)| *id != 2),
            "kind 过滤必须排掉 session 行：{fact_only:?}"
        );
        assert_eq!(search_knn(&c, &q, 3, Some("lesson")).unwrap().len(), 0);
        assert_eq!(search_knn(&c, &[], 3, None).unwrap().len(), 0);
    }

    #[test]
    fn stale_stamp_forces_the_vector_path_off() {
        reset_embedder();
        let c = db();
        rebuild_vectors(&c, None, &|| false).unwrap();
        assert!(vector_state(&c).usable());
        // 把 active 指向另一个模型（模拟换模型、重建未追平）
        let other = ModelSpec {
            model_id: "bge-m3".to_string(),
            dim: 1024,
            version: "v1".to_string(),
            runtime: "ort-cpu-int8".to_string(),
            quant: "int8".to_string(),
            prefix_instruction: String::new(),
            semantic: true,
        };
        register_model(&c, &other, true, 5).unwrap();
        let state = vector_state(&c);
        assert!(
            matches!(state, VectorState::Stale { .. }),
            "换模型后必须判 stale：{state:?}"
        );
        assert_eq!(state.reason(), Some("vector-stale"));
        // stale 时既不写也不查，**而不是拿旧口径向量冒充可比数据**
        let q = current_embedder().embed("任意查询").expect("embed");
        assert_eq!(search_knn(&c, &q, 3, None).unwrap().len(), 0);
        assert!(!upsert(&c, 99, "fact", "durable", &q).unwrap());
    }

    #[test]
    fn rebuild_is_interruptible_and_idempotent() {
        reset_embedder();
        let c = db();
        for i in 1..=20i64 {
            c.execute(
                "INSERT INTO memory (id, kind, text, created_at) VALUES (?1,'fact',?2,1)",
                rusqlite::params![i, format!("第 {i} 条记忆需要被嵌入向量索引")],
            )
            .unwrap();
        }
        let partial = rebuild_vectors(&c, Some(5), &|| false).unwrap();
        assert_eq!(partial.scanned, 5, "batch_limit 必须真的限批");
        assert_eq!(count(&c), 5);
        let rest = rebuild_vectors(&c, None, &|| false).unwrap();
        assert_eq!(rest.scanned, 20);
        assert_eq!(count(&c), 20, "重跑必须补齐而不是翻倍");
        let stop_now = rebuild_vectors(&c, None, &|| true).unwrap();
        assert_eq!(stop_now.scanned, 1, "should_stop 必须能在首批前中断");
        assert_eq!(count(&c), 20, "中断不得破坏既有向量");
    }

    #[test]
    fn remove_leaves_no_zombie_vector_row() {
        reset_embedder();
        let c = db();
        c.execute(
            "INSERT INTO memory (id, kind, text, created_at) VALUES (1,'fact','甲',1)",
            [],
        )
        .unwrap();
        let v = current_embedder().embed("甲").expect("embed");
        upsert(&c, 1, "fact", "durable", &v).unwrap();
        assert_eq!(count(&c), 1);
        remove(&c, 1).unwrap();
        assert_eq!(count(&c), 0, "索引里的僵尸行会继续被词法命中，是实际缺陷源");
        remove(&c, 1).unwrap(); // 幂等
    }
}
