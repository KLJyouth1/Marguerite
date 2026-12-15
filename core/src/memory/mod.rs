//! 记忆模块：感知、短期与长期记忆
//!
//! 感知记忆：当前会话的上下文存储，纯内存 + SQLite 持久化。
//! 短期记忆：跨会话的全文搜索，使用 SQLite FTS5 实现。
//! 长期记忆：语义向量存储与分层检索（嵌入后端可插拔，默认零依赖特征哈希）。

pub mod behavior;
pub mod candidate;
pub mod compact;
pub mod cross_project;
pub mod curve;
pub mod embedding;
#[cfg(feature = "real-embed")]
pub mod embedding_real;
pub mod experience;
pub mod federated;
pub mod flyhash;
pub mod gateway;
pub mod governance;
pub mod home_memory;
pub mod hooks;
pub mod importance;
pub mod inject;
pub mod layers;
pub mod lexical;
pub mod long_term;
pub mod maintenance;
pub mod memstore;
pub mod migrate;
pub mod pages;
pub mod projection;
pub mod promote;
pub mod recall;
pub mod retrieval;
pub mod retrieval_intent;
pub mod schema;
pub mod scoring;
pub mod segment;
pub mod sensory;
pub mod short_term;
pub mod synapse;
pub mod temporal;
pub mod tiered;
pub mod tiered_store;
pub mod vector;
pub mod writeback;

/// 记忆检索质量的常驻离线回归（夹具 + 棘轮基线，只在 `cargo test` 里编译）。
#[cfg(test)]
mod recall_probe;

/// #27a 基准取证（万级库索引构建 / 检索时延 / 分词与嵌入单次成本；全部 `#[ignore]`）。
#[cfg(test)]
mod bench27a;

/// 记忆库连接策略：**WAL + busy_timeout**，三处（长期 / 短期 / 经验）共用一份。
///
/// # 为什么必须集中一份（2026-11-08）
///
/// 回答「三个 Agent 同时往同一个库写，后写覆盖前写能解决吗」这个问题时实测到：
/// - `long_term_memory` 是 `id AUTOINCREMENT` + 裸 `INSERT`，**没有覆盖**，只有重复堆积；
/// - 但 `long_term` / `short_term` / `experience` 三处都**没有设 `busy_timeout`**
///   （默认 0 = 立即返回 `SQLITE_BUSY`），也没开 WAL（默认 rollback journal 是
///   库级排他锁，读写互斥）。
///
/// 于是本项目真实存在的并发风险不是「后写覆盖前写」，而是**跨进程写到一半直接失败**：
/// 同一台机器上 daemon / GUI / 网关各持一份连接，任意两个同时写，后者拿不到锁就
/// 立刻返回错误；而多数写入点写的是 `if let Ok(...)`，错误被静默吞掉 →
/// 表现为「记忆有时候没记住」，查不出原因。
///
/// 这里把「等锁 5s + WAL（读不挡写）」变成三处共同的前置条件：进程内已有
/// `Mutex`，5s 足够覆盖跨进程的短事务；真等不到仍然失败，但那时是真的写不进去。
/// 跨进程等锁上限（秒）。取值理由：进程内已有 `Mutex` 兜住并发，这里只需覆盖
/// 「另一个进程正在提交短事务」的窗口；再长会让失败路径变成长时间卡顿。
use crate::timeouts::BUSY_TIMEOUT_SECS;

pub(crate) fn tune_connection(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    db.busy_timeout(std::time::Duration::from_secs(BUSY_TIMEOUT_SECS))?;
    // `journal_mode` 返回一行结果，`execute` 会因「不返回行」报错，必须用 `query_row`。
    let _: String = db.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    Ok(())
}

pub use self::candidate::{MemoryCandidate, MemoryRecallLedger};
pub use self::compact::{
    compact_messages, hybrid_retrieve, render_timeline, token_economics, MemoryHit, Observation,
    TokenEconomics,
};
pub use self::embedding::{Embedding, EmbeddingProvider, LocalEmbeddingBackend};
pub use self::experience::{
    Experience, ExperienceKind, ExperienceLedger, ExperienceMeta, ExperienceScope, SelfEvolution,
};
pub use self::federated::{
    ConsolidationReport, CrossProjectBackend, ExperienceBackend, FederatedHit, FederatedMemory,
    FederatedResult, FederatedStats, LayerBackend, MemoryTier, RecallMode, SensoryBackend,
    ShortTermBackend,
};
pub use self::flyhash::{FlyHashIndex, FlyHit, SparseVector, WtaFingerprint, FLY_DIM, WTA_ROUNDS};
pub use self::hooks::{MemoryHookEvent, MemoryHooks};
pub use self::long_term::{
    HierarchicalMemory, LocalEmbedding, LongTermMemory, MemoryItem, RetrievalResult,
};
pub use self::memstore::{MemoryStore, NewMemory, RowView, WriteAction, WriteOutcome};
pub use self::pages::{KnowledgePage, PageStore};
pub use self::retrieval::{RetrievalMode, RetrievalOutcome, Retrieved, SearchRequest};
pub use self::schema::{MEMORY_SCHEMA_VERSION, SCHEMA_VERSION_KEY};
pub use self::sensory::SensoryMemory;
pub use self::short_term::{SessionSummary, ShortTermMemory};
pub use self::synapse::{SynapseEdge, SynapseGraph, SynapseStats};
pub use self::tiered::{MemoryTierVariant, TieredEntry, TieredHit, TieredMemory};
pub use self::vector::{ModelSpec, VectorState};

/// 用同目录临时文件替换目标；Windows 的 `rename` 不能覆盖既有文件。
pub(crate) fn replace_file(tmp: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            #[link_name = "MoveFileExW"]
            fn move_file_ex_w(
                existing_file_name: *const u16,
                new_file_name: *const u16,
                flags: u32,
            ) -> i32;
        }
        use std::os::windows::ffi::OsStrExt;
        let from: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let to: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        const REPLACE_EXISTING_AND_WRITE_THROUGH: u32 = 0x1 | 0x8;
        let replaced = unsafe {
            move_file_ex_w(
                from.as_ptr(),
                to.as_ptr(),
                REPLACE_EXISTING_AND_WRITE_THROUGH,
            )
        };
        if replaced == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(tmp, target)
    }
}
