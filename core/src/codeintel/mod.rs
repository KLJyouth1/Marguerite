//! 代码智能（CodeIntel）：项目索引 + 混合检索 + 复用清单 + 上下文组装
//!
//! 进程级按 workspace 键控的索引缓存，SQLite 持久化到 `config_dir/codeintel`
//! （受 `OVERRIDE_CONFIG_DIR` 影响，单测可隔离，绝不污染真实数据目录）。

pub mod gateway;
pub mod index;
pub mod reuse;
pub mod search;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use crate::codeintel::index::{IndexReport, ProjectIndex, Symbol};
use crate::codeintel::reuse::{
    ReuseDecisionAudit, ReuseEntry, ReuseReport, ReuseSearchAudit, ReuseStats,
};
use crate::codeintel::search::{search as hybrid_search, SearchHit};
use crate::persistence::config::Config;

/// 前置检查取证窗口：检索后 15 分钟内有效。太短会把「先查后写」的正常节奏切断，
/// 太长会拿上一轮的检索冒充本轮证据。
pub const REUSE_SEARCH_EVIDENCE_MAX_AGE_SECS: i64 = 900;

static INDEXES: OnceLock<Mutex<HashMap<String, Arc<ProjectIndex>>>> = OnceLock::new();

fn indexes() -> &'static Mutex<HashMap<String, Arc<ProjectIndex>>> {
    INDEXES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取（或懒建）workspace 对应的索引。索引库落 `config_dir/codeintel`。
pub fn acquire(workspace: &Path) -> anyhow::Result<Arc<ProjectIndex>> {
    let canonical = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let key = canonical.to_string_lossy().to_string();
    let mut guard = indexes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(idx) = guard.get(&key) {
        return Ok(idx.clone());
    }
    let db_dir = Config::config_dir().join("codeintel");
    let idx = Arc::new(ProjectIndex::open(&canonical, &db_dir)?);
    guard.insert(key, idx.clone());
    Ok(idx)
}

/// 前置检查所需的清单快照：条目总数 + 最近一次检索证据。
#[derive(Debug, Clone)]
pub struct ReuseSnapshot {
    pub entries_total: usize,
    pub latest_search: Option<ReuseSearchAudit>,
}

/// 代码智能门面（供网关 RPC 与工具层复用）
pub struct CodeIntel;

impl CodeIntel {
    /// 刷新（增量）索引
    pub fn index(workspace: &Path) -> anyhow::Result<IndexReport> {
        acquire(workspace)?.refresh()
    }

    /// 混合检索（符号优先 + BM25 文本）
    pub fn search(workspace: &Path, query: &str, limit: usize) -> anyhow::Result<Vec<SearchHit>> {
        let idx = acquire(workspace)?;
        hybrid_search(&idx, query, limit)
    }

    /// 按名称查询符号
    pub fn symbols(workspace: &Path, query: &str, limit: usize) -> anyhow::Result<Vec<Symbol>> {
        acquire(workspace)?.symbols_named(query, limit)
    }

    /// 索引统计（文件 / 符号 / 分块）
    pub fn stats(workspace: &Path) -> anyhow::Result<(usize, usize, usize)> {
        acquire(workspace)?.stats()
    }

    /// 增量重建复用清单（组件 / token / Rust 公共函数与 trait / RPC）。
    pub fn reuse_rebuild(workspace: &Path) -> anyhow::Result<ReuseReport> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| reuse::rebuild(conn, &ws))
    }

    /// 检索复用清单；**每次检索都写审计**（前置检查靠它取证）。
    pub fn reuse_search(
        workspace: &Path,
        query: &str,
        kind: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<ReuseEntry>> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| {
            reuse::ensure_built(conn, &ws)?;
            let keywords = reuse::keywords(query);
            let hits = reuse::search(conn, query, kind, limit)?;
            reuse::record_search(conn, &reuse::workspace_key(&ws), query, &keywords, &hits)?;
            Ok(hits)
        })
    }

    /// 清单统计（未建清单时全 0，不报错）。
    pub fn reuse_stats(workspace: &Path) -> anyhow::Result<ReuseStats> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| {
            reuse::ensure_built(conn, &ws)?;
            reuse::stats(conn)
        })
    }

    /// 前置检查快照：确保清单已建（首次懒建），并取最近 15 分钟内的检索记录。
    pub fn reuse_snapshot(workspace: &Path) -> anyhow::Result<ReuseSnapshot> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| {
            reuse::ensure_built(conn, &ws)?;
            let stats = reuse::stats(conn)?;
            let latest_search = reuse::latest_search(
                conn,
                &reuse::workspace_key(&ws),
                REUSE_SEARCH_EVIDENCE_MAX_AGE_SECS,
            )?;
            Ok(ReuseSnapshot {
                entries_total: stats.entries_total,
                latest_search,
            })
        })
    }

    /// 记录一次前置检查裁决（含被拦截的尝试），供 `code.reuse.decisions` 查询。
    #[allow(clippy::too_many_arguments)]
    pub fn reuse_record_decision(
        workspace: &Path,
        skill: &str,
        decision: &str,
        exemption: &str,
        reason: &str,
        evidence: Option<&ReuseSearchAudit>,
    ) -> anyhow::Result<i64> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| {
            let (query, keywords, hit_count, top_hits) = match evidence {
                Some(e) => (
                    e.query.clone(),
                    e.keywords.clone(),
                    e.hit_count,
                    e.top_hits.clone(),
                ),
                None => (String::new(), Vec::new(), 0, Vec::new()),
            };
            reuse::record_decision(
                conn,
                &reuse::workspace_key(&ws),
                skill,
                decision,
                exemption,
                reason,
                &query,
                &keywords,
                hit_count,
                &top_hits,
            )
        })
    }

    /// 最近 N 条前置检查裁决（审计查询）。
    pub fn reuse_decisions(
        workspace: &Path,
        limit: usize,
    ) -> anyhow::Result<Vec<ReuseDecisionAudit>> {
        let idx = acquire(workspace)?;
        let ws = idx.workspace().to_path_buf();
        idx.with_db(|conn| reuse::decisions(conn, &reuse::workspace_key(&ws), limit))
    }
}
