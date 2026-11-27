//! 代码智能（CodeIntel）：项目索引 + 混合检索 + 复用清单 + 上下文组装
//!
//! 进程级按 workspace 键控的索引缓存，SQLite 持久化到 `config_dir/codeintel`
//! （受 `OVERRIDE_CONFIG_DIR` 影响，单测可隔离，绝不污染真实数据目录）。

pub mod gateway;
pub mod index;
pub mod repo_map;
pub mod reuse;
pub mod search;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use crate::codeintel::index::{IndexReport, ProjectIndex, Symbol};
use crate::codeintel::repo_map::{RepoMap, DEFAULT_MAX_TOKENS, HARD_MAX_TOKENS};
use crate::codeintel::reuse::{
    ReuseDecisionAudit, ReuseEntry, ReuseReport, ReuseSearchAudit, ReuseStats,
};
use crate::codeintel::search::{search as hybrid_search, SearchHit};
use crate::persistence::config::Config;

/// 前置检查取证窗口：检索后 15 分钟内有效。太短会把「先查后写」的正常节奏切断，
/// 太长会拿上一轮的检索冒充本轮证据。
pub const REUSE_SEARCH_EVIDENCE_MAX_AGE_SECS: i64 = 900;

static INDEXES: OnceLock<Mutex<HashMap<String, Arc<ProjectIndex>>>> = OnceLock::new();
/// repo map 只读派生结果；键含 workspace + focus + 预算 + 索引代数，refresh 即失效。
static REPO_MAPS: OnceLock<Mutex<HashMap<String, (u64, RepoMap)>>> = OnceLock::new();
const REPO_MAP_CACHE_MAX: usize = 64;

fn indexes() -> &'static Mutex<HashMap<String, Arc<ProjectIndex>>> {
    INDEXES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn repo_maps() -> &'static Mutex<HashMap<String, (u64, RepoMap)>> {
    REPO_MAPS.get_or_init(|| Mutex::new(HashMap::new()))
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

    /// 预算内的仓库地图：先看最值得看的文件/符号，不把整仓塞进上下文。
    ///
    /// 首次调用若索引为空，会做一次增量索引；已有索引不重复全扫。
    pub fn repo_map(workspace: &Path, focus: &str, max_tokens: usize) -> anyhow::Result<RepoMap> {
        let idx = acquire(workspace)?;
        if idx.stats()?.0 == 0 {
            idx.refresh()?;
        }
        let budget = max_tokens.clamp(64, HARD_MAX_TOKENS);
        let key = format!(
            "{}|{}|{}",
            idx.workspace().to_string_lossy(),
            focus.trim().to_lowercase(),
            budget
        );
        let generation = idx.generation();
        if let Some((cached_generation, map)) = repo_maps()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
        {
            if *cached_generation == generation {
                let mut hit = map.clone();
                hit.cached = true;
                hit.provenance.cache = "hit".to_string();
                hit.provenance.index_generation = generation;
                return Ok(hit);
            }
        }
        let mut map = crate::codeintel::repo_map::build(&idx, focus, budget)?;
        // 终态盖章只能发生在这一层：`build` 是纯派生，调用方（工具/RPC/会话注入）
        // 都不得自行补 provenance，否则又会出现第二份所有权声明。
        map.provenance.index_generation = generation;
        if map.provenance.cache != "empty" {
            map.provenance.cache = "miss".to_string();
        } else {
            // 空索引不进缓存：否则第二次调用会把它标成 `hit`，与
            // 「空索引不伪造缓存命中」的 provenance 契约矛盾；也会让索引刚
            // 建立后的第一次查询看起来像缓存命中。
            return Ok(map);
        }
        let mut cache = repo_maps().lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= REPO_MAP_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, (generation, map.clone()));
        Ok(map)
    }

    /// 默认预算的仓库地图。
    pub fn repo_map_default(workspace: &Path, focus: &str) -> anyhow::Result<RepoMap> {
        Self::repo_map(workspace, focus, DEFAULT_MAX_TOKENS)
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

#[cfg(test)]
mod tests {
    use super::CodeIntel;

    /// 空索引不能被缓存成 `hit`：否则 provenance 的「空索引不伪造缓存命中」
    /// 承诺会在第二次调用时失效。
    #[test]
    fn empty_repo_map_is_never_reported_as_cache_hit() {
        let root = std::env::temp_dir().join(format!(
            "mq-codeintel-empty-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace");
        let first = CodeIntel::repo_map(&root, "", 256).expect("first empty map");
        let second = CodeIntel::repo_map(&root, "", 256).expect("second empty map");
        assert_eq!(first.provenance.cache, "empty");
        assert_eq!(second.provenance.cache, "empty");
        assert!(!first.cached);
        assert!(!second.cached);
        let _ = std::fs::remove_dir_all(&root);
    }
}
