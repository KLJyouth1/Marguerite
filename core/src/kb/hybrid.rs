//! 混合检索：BM25 + 向量嵌入 + Reciprocal Rank Fusion（任意路数）
//!
//! 参考 混合检索引擎 的 SQLite+FTS5 混合检索与 外部参考 的多通道检索：
//! - BM25 擅长精确关键词匹配（零依赖，已有）
//! - 向量嵌入擅长语义相似（需要 embedding provider，可插拔）
//! - RRF 融合各路排名，无需调参分数归一化
//!
//! 当 embedding provider 不可用时，自动降级为纯 BM25。
//!
//! **路数是数据不是代码**：[`HybridRetriever::retrieve`] 只是
//! [`HybridRetriever::retrieve_multi`] 在「单条查询」时的特例 —— 一条查询出两条路
//! （`bm25` / `vector`），交给 [`crate::kb::fusion::fuse`]。查询改写（见
//! [`crate::kb::query_rewrite`]）产出 2–3 个形态后，同一个入口自然变成
//! `2 × 形态数` 条路，不需要另一套融合代码。

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::kb::fusion::{self, Route, RRF_K};
use crate::kb::store::KnowledgeBase;
use crate::memory::embedding::Embedding;

/// 第 0 条查询（原查询）的两条路标签。**名称是契约的一部分**：
/// `bm25_rank` / `vector_rank` 只描述这两条路，改写形态走
/// [`HybridResult::contributions`]，因此单查询时的每个字段与旧实现逐字节同义。
const BM25_ROUTE: &str = "bm25";
const VECTOR_ROUTE: &str = "vector";

/// 单检索器最多缓存多少条「查询 → BM25 命中」。
///
/// 知识库是只读热路径，但调用方会反复问同一批问题（计划子步骤、多 Agent 复述）。
/// 缓存键含 `top_k`，因为截断发生在 `retrieve` 内部；容量满即整体清空，
/// 保证内存有界且不引入淘汰策略的复杂度。
const BM25_QUERY_CACHE_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Bm25QueryKey {
    query: String,
    top_k: usize,
}

/// 已定位到 chunk 下标的 BM25 命中；缓存它可跳过下一次全量分词/打分。
#[derive(Debug, Clone)]
struct CachedBm25Hit {
    idx: usize,
    doc_id: String,
    title: String,
    score: f64,
}

/// 混合检索结果（含各路分数与融合分）
#[derive(Debug, Clone)]
pub struct HybridResult {
    pub doc_id: String,
    pub title: String,
    pub chunk: String,
    /// 原查询的 BM25 排名（1-based，0 = 未进入该路 top-k）
    pub bm25_rank: usize,
    /// 原查询的向量排名（1-based，0 = 未进入该路 top-k）
    pub vector_rank: usize,
    /// RRF 融合分数（所有路累加；标度约 `[0, 路数/61]`，**只可排序，不可当相关性**，
    /// 绝对判据见 [`crate::kb::relevance`]）
    pub fused_score: f64,
    /// 原查询 BM25 路的原始分
    pub bm25_score: f64,
    /// 原查询向量路的余弦相似度
    pub vector_score: f64,
    /// 每条命中在**所有路**里的名次（路标签 → 1-based 名次，含原查询那两条）。
    /// 多路召回的唯一可见证据：排障时用它回答「这次命中是原查询给的，还是改写给的」。
    pub contributions: Vec<(String, usize)>,
}

/// 多路召回的回包（结果 + 如实的路线台账）
#[derive(Debug, Clone)]
pub struct MultiRecall {
    pub results: Vec<HybridResult>,
    /// 实际参与融合的路标签（顺序 = 融合输入顺序）
    pub routes: Vec<String>,
    /// 实际参与召回的查询（第 0 条恒为原查询）
    pub queries: Vec<String>,
}

/// 混合检索器
pub struct HybridRetriever {
    kb: KnowledgeBase,
    /// 可选嵌入后端（None 时降级为纯 BM25）
    embedder: Option<std::sync::Arc<dyn Embedding>>,
    /// 文档块的嵌入缓存（chunk_index → embedding）
    embeddings: Vec<Vec<f64>>,
    /// BM25 路权重（对**每个**查询的 BM25 路生效）
    bm25_weight: f64,
    /// 向量路权重（对**每个**查询的向量路生效）
    vector_weight: f64,
    /// BM25 查询缓存。`retrieve_multi` 只读 `&self`，故用 `Mutex` 做内部可变性。
    bm25_cache: Mutex<HashMap<Bm25QueryKey, Vec<CachedBm25Hit>>>,
}

impl HybridRetriever {
    /// 创建纯 BM25 检索器（无嵌入后端）
    pub fn new(kb: KnowledgeBase) -> Self {
        Self {
            kb,
            embedder: None,
            embeddings: Vec::new(),
            bm25_weight: 1.0,
            vector_weight: 1.0,
            bm25_cache: Mutex::new(HashMap::new()),
        }
    }

    /// 创建带嵌入后端的混合检索器
    pub fn with_embedder(kb: KnowledgeBase, embedder: std::sync::Arc<dyn Embedding>) -> Self {
        Self {
            kb,
            embedder: Some(embedder),
            embeddings: Vec::new(),
            bm25_weight: 1.0,
            vector_weight: 1.0,
            bm25_cache: Mutex::new(HashMap::new()),
        }
    }

    /// 调整 BM25 / 向量权重（默认各 1.0）
    pub fn with_weights(mut self, bm25: f64, vector: f64) -> Self {
        self.bm25_weight = bm25;
        self.vector_weight = vector;
        self
    }

    /// 知识库引用
    pub fn kb(&self) -> &KnowledgeBase {
        &self.kb
    }

    /// 知识库可变引用。
    ///
    /// 外部可直接增删文档，因此返回前必须失效查询缓存；否则会把旧语料的命中
    /// 当成新语料的结果（这是缓存最容易犯的静默错误）。
    pub fn kb_mut(&mut self) -> &mut KnowledgeBase {
        self.clear_query_cache();
        &mut self.kb
    }

    /// 当前缓存的查询数（排障/回归用；不暴露缓存内容）。
    #[doc(hidden)]
    pub fn cached_query_count(&self) -> usize {
        self.bm25_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    fn clear_query_cache(&self) {
        self.bm25_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// 取 BM25 命中（含 chunk 下标）；同一 `(query, top_k)` 只计算一次。
    ///
    /// 用倒排式的 `text → first idx` 映射替代逐条 `chunks.position()`，
    /// 重复正文仍取第一个下标，与既有语义一致。
    fn cached_bm25_hits(&self, query: &str, top_k: usize, chunks: &[String]) -> Vec<CachedBm25Hit> {
        let key = Bm25QueryKey {
            query: query.to_string(),
            top_k,
        };
        if let Some(hits) = self
            .bm25_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
        {
            return hits;
        }

        let mut index: HashMap<&str, usize> = HashMap::with_capacity(chunks.len());
        for (i, chunk) in chunks.iter().enumerate() {
            index.entry(chunk.as_str()).or_insert(i);
        }
        let mut taken: HashSet<usize> = HashSet::new();
        let hits: Vec<CachedBm25Hit> = self
            .kb
            .retrieve(query, top_k)
            .into_iter()
            .filter_map(|hit| {
                let idx = *index.get(hit.chunk.as_str())?;
                if !taken.insert(idx) {
                    return None;
                }
                Some(CachedBm25Hit {
                    idx,
                    doc_id: hit.doc_id,
                    title: hit.title,
                    score: hit.score,
                })
            })
            .collect();

        let mut cache = self.bm25_cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= BM25_QUERY_CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(key, hits.clone());
        hits
    }

    /// 嵌入后端引用（网关据此如实上报后端名，判断语义路是否真承载语义）
    pub fn embedder(&self) -> Option<&std::sync::Arc<dyn Embedding>> {
        self.embedder.as_ref()
    }

    /// 添加文档并为其生成嵌入（如果有 embedder）
    pub fn add_document(&mut self, title: &str, text: &str) {
        self.clear_query_cache();
        let old_count = self.kb.chunk_count();
        self.kb.add_document(title, text);
        let new_count = self.kb.chunk_count();
        // 为新增的 chunk 生成嵌入
        if let Some(embedder) = &self.embedder {
            let chunks = self.kb.chunk_texts();
            for i in old_count..new_count {
                if let Some(chunk) = chunks.get(i) {
                    self.embeddings.push(embedder.embed(chunk));
                }
            }
        }
    }

    /// 重建全量向量索引（chunk_index -> embedding），供混合检索按需向量化既有语料。
    pub fn reindex_embeddings(&mut self) {
        self.embeddings.clear();
        let Some(embedder) = &self.embedder else {
            return;
        };
        for chunk in self.kb.chunk_texts() {
            self.embeddings.push(embedder.embed(&chunk));
        }
    }

    /// 混合检索：BM25 + 向量 + RRF 融合（单查询 ⇒ 恰两路）。
    ///
    /// 语义与旧实现一致；实现改为委托 [`Self::retrieve_multi`]，两路只是它的特例。
    pub fn retrieve(&self, query: &str, top_k: usize) -> Vec<HybridResult> {
        self.retrieve_multi(&[query.to_string()], top_k).results
    }

    /// 多查询多路召回：每条查询各出「BM25 路 +（有嵌入后端时）向量路」，
    /// 全部喂进 [`fusion::fuse`]。
    ///
    /// 口径约定（务必与旧实现兼容，故写死在这里）：
    /// - `queries[0]` 必须是**原查询**：`bm25_rank`/`bm25_score`/`vector_rank`/
    ///   `vector_score` 四个字段只读原查询那两条路（标签 [`BM25_ROUTE`]/[`VECTOR_ROUTE`]），
    ///   改写形态只经 `fused_score` 与 `contributions` 生效。旧调用方（GUI / webui）
    ///   读的正是这四个字段，所以它们看到的语义**没有变**。
    /// - 名次是各路自身顺序的 1-based 下标；`0` 表示未进入该路。
    /// - 截断发生在融合**之后**（与旧实现同序同位）。
    pub fn retrieve_multi(&self, queries: &[String], top_k: usize) -> MultiRecall {
        let chunks = self.kb.chunk_texts();
        let mut routes: Vec<Route> = Vec::new();
        // chunk 索引 → (doc_id, title)：只从**有文档元信息**的路（BM25 路）填充。
        // 向量独有的候选历史上就没有元信息，旧实现给它 `chunk-N` 当 doc_id、空 title；
        // 这里原样保留该口径（不顺手改契约）。
        let mut meta: HashMap<usize, (String, String)> = HashMap::new();

        for (i, query) in queries.iter().enumerate() {
            let suffix = if i == 0 {
                String::new()
            } else {
                format!("#{i}")
            };

            // ① BM25 路
            // 同一个 chunk 索引在一路里只能占一个名次：两篇文档的正文字节完全相同时，
            // 文本→下标映射会把它们都指向同一个索引，不去重就会让该索引在同一路上被
            // 累加两次（名次 1 + 名次 2 的分都加上）——那是虚增。
            let mut bm25_hits: Vec<(usize, f64)> = Vec::new();
            for hit in self.cached_bm25_hits(query, top_k, &chunks) {
                meta.entry(hit.idx)
                    .or_insert_with(|| (hit.doc_id, hit.title));
                bm25_hits.push((hit.idx, hit.score));
            }
            routes.push(
                Route::new(format!("{BM25_ROUTE}{suffix}"), bm25_hits)
                    .with_weight(self.bm25_weight),
            );

            // ② 向量路（无嵌入后端时整条路不存在 —— 与旧实现「空 HashMap」等价）
            if let Some(embedder) = &self.embedder {
                let query_emb = embedder.embed(query);
                let mut scored: Vec<(usize, f64)> = self
                    .embeddings
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| !e.is_empty() && e.len() == query_emb.len())
                    .map(|(i, e)| (i, cosine_sim_f64(&query_emb, e)))
                    .collect();
                scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                let vector_hits: Vec<(usize, f64)> = scored.into_iter().take(top_k).collect();
                routes.push(
                    Route::new(format!("{VECTOR_ROUTE}{suffix}"), vector_hits)
                        .with_weight(self.vector_weight),
                );
            }
        }

        let fused = fusion::fuse(&routes, RRF_K);
        let mut results: Vec<HybridResult> = fused
            .into_iter()
            .take(top_k)
            .map(|hit| {
                let (bm25_rank, bm25_score) = contribution_of(&hit.contributions, BM25_ROUTE);
                let (vector_rank, vector_score) = contribution_of(&hit.contributions, VECTOR_ROUTE);
                let (doc_id, title) = meta
                    .get(&hit.idx)
                    .cloned()
                    .unwrap_or_else(|| (format!("chunk-{}", hit.idx), String::new()));
                HybridResult {
                    doc_id,
                    title,
                    chunk: chunks.get(hit.idx).cloned().unwrap_or_default(),
                    bm25_rank,
                    vector_rank,
                    fused_score: hit.score,
                    bm25_score,
                    vector_score,
                    contributions: hit
                        .contributions
                        .into_iter()
                        .map(|c| (c.label, c.rank))
                        .collect(),
                }
            })
            .collect();
        // `fuse` 已按分数稳定降序；`take(top_k)` 不破坏次序。这里不再排序，
        // 以免把「同分靠插入顺序」的旧口径改成「同分靠 doc_id」。
        results.shrink_to_fit();
        MultiRecall {
            results,
            routes: routes.iter().map(|r| r.label.clone()).collect(),
            queries: queries.to_vec(),
        }
    }

    /// RRF 分数：`weight / (k + rank)`，rank=0 表示该路未命中。
    ///
    /// 两路的便利封装，委托 [`fusion::rrf_score`]（逐项等价，见
    /// `fusion::tests::generic_rrf_is_bit_identical_to_the_legacy_two_route_formula`）。
    pub fn rrf_score(&self, bm25_rank: usize, vector_rank: usize) -> f64 {
        fusion::rrf_score(
            &[(self.bm25_weight, bm25_rank), (self.vector_weight, vector_rank)],
            RRF_K,
        )
    }
}

/// 取出某条命中的**指定路**名次与原始分；未进该路 → `(0, 0.0)`（与旧实现的
/// `unwrap_or((0, 0.0))` 同义）。
fn contribution_of(contributions: &[fusion::Contribution], label: &str) -> (usize, f64) {
    contributions
        .iter()
        .find(|c| c.label == label)
        .map(|c| (c.rank, c.raw))
        .unwrap_or((0, 0.0))
}

/// 余弦相似度（f64）
fn cosine_sim_f64(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for i in 0..a.len() {
        dot += a[i] * b[i];
        na += a[i].powi(2);
        nb += b[i].powi(2);
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 旧（两路写死）实现的**参照副本**：逐行照搬改造前的 `retrieve`，只用来给回归
    /// 用例当对照。它不进生产代码路径，删掉它等于删掉这条回归判据。
    mod legacy {
        use super::*;
        use std::collections::{HashMap as Map, HashSet};

        #[derive(Debug)]
        pub struct LegacyResult {
            pub doc_id: String,
            pub title: String,
            pub chunk: String,
            pub bm25_rank: usize,
            pub vector_rank: usize,
            pub fused_score: f64,
            pub bm25_score: f64,
            pub vector_score: f64,
        }

        /// 改造前的算法原文（BM25 用 doc_id 建名次表 + 向量用 `chunk-N` 建名次表）。
        pub fn retrieve(retriever: &HybridRetriever, query: &str, top_k: usize) -> Vec<LegacyResult> {
            let bm25_results = retriever.kb.retrieve(query, top_k);
            let bm25_ranked: Map<String, (usize, f64)> = bm25_results
                .iter()
                .enumerate()
                .map(|(i, r)| (r.doc_id.clone(), (i + 1, r.score)))
                .collect();

            let vector_ranked: Map<String, (usize, f64)> =
                if let Some(embedder) = retriever.embedder.as_ref() {
                    let query_emb = embedder.embed(query);
                    let mut scored: Vec<(usize, f64)> = retriever
                        .embeddings
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| !e.is_empty() && e.len() == query_emb.len())
                        .map(|(i, e)| (i, cosine_sim_f64(&query_emb, e)))
                        .collect();
                    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                    scored
                        .into_iter()
                        .take(top_k)
                        .enumerate()
                        .map(|(rank, (chunk_idx, score))| {
                            (format!("chunk-{chunk_idx}"), (rank + 1, score))
                        })
                        .collect()
                } else {
                    Map::new()
                };

            let chunks = retriever.kb.chunk_texts();
            let mut fused: Vec<LegacyResult> = Vec::new();
            let mut seen_chunks: HashSet<usize> = HashSet::new();

            for r in &bm25_results {
                let (bm25_rank, bm25_score) =
                    bm25_ranked.get(&r.doc_id).copied().unwrap_or((0, 0.0));
                let chunk_idx = chunks.iter().position(|c| c == &r.chunk);
                if let Some(idx) = chunk_idx {
                    seen_chunks.insert(idx);
                }
                let (vector_rank, vector_score) = chunk_idx
                    .and_then(|idx| vector_ranked.get(&format!("chunk-{idx}")))
                    .copied()
                    .unwrap_or((0, 0.0));
                let fused_score = retriever.rrf_score(bm25_rank, vector_rank);
                fused.push(LegacyResult {
                    doc_id: r.doc_id.clone(),
                    title: r.title.clone(),
                    chunk: r.chunk.clone(),
                    bm25_rank,
                    vector_rank,
                    fused_score,
                    bm25_score,
                    vector_score,
                });
            }

            for (key, (vrank, vscore)) in &vector_ranked {
                let Some(idx_str) = key.strip_prefix("chunk-") else {
                    continue;
                };
                let Ok(idx) = idx_str.parse::<usize>() else {
                    continue;
                };
                if seen_chunks.contains(&idx) {
                    continue;
                }
                if let Some(chunk) = chunks.get(idx) {
                    let fused_score = retriever.rrf_score(0, *vrank);
                    fused.push(LegacyResult {
                        doc_id: key.clone(),
                        title: String::new(),
                        chunk: chunk.clone(),
                        bm25_rank: 0,
                        vector_rank: *vrank,
                        fused_score,
                        bm25_score: 0.0,
                        vector_score: *vscore,
                    });
                }
            }

            fused.sort_by(|a, b| b.fused_score.partial_cmp(&a.fused_score).unwrap_or(std::cmp::Ordering::Equal));
            fused.truncate(top_k);
            fused
        }
    }

    /// 假嵌入器（2 维、已归一化）：含 `needle` → [1,0]，否则 → [0,1]。
    struct FakeEmbed {
        needle: &'static str,
    }
    impl FakeEmbed {
        fn new(needle: &'static str) -> Self {
            Self { needle }
        }
    }
    impl Embedding for FakeEmbed {
        fn embed(&self, text: &str) -> Vec<f64> {
            if text.contains(self.needle) {
                vec![1.0, 0.0]
            } else {
                vec![0.0, 1.0]
            }
        }
        fn dim(&self) -> usize {
            2
        }
        fn name(&self) -> &'static str {
            "fake-hash"
        }
    }

    fn cosine_fixture_kb() -> KnowledgeBase {
        let mut kb = KnowledgeBase::new();
        kb.add_document("A", "alpha alpha alpha");
        kb.add_document("B", "beta beta beta");
        kb
    }

    /// **回归断言（任务要求）**：`queries.len() == 1`（即 N=2 路）时，新的通用融合必须
    /// 与改造前的两路实现**逐结果一致** —— 条数、次序、doc_id、两个名次、两个原始分、
    /// 融合分（逐位浮点）全部相同。
    ///
    /// 覆盖 4 种语料形状 × 多种 top_k：无嵌入后端（只有 BM25 一路）、有嵌入后端但查询
    /// 零命中、两路都有命中且部分重叠、只走向量能命中的查询。
    #[test]
    fn two_way_fusion_is_result_for_result_identical_to_the_legacy_implementation() {
        let cases_no_embedder = ["alpha", "beta", "alpha beta", "gamma"];
        for query in cases_no_embedder {
            let retriever = HybridRetriever::new(cosine_fixture_kb());
            for top_k in [1usize, 2, 3, 10] {
                let legacy = legacy::retrieve(&retriever, query, top_k);
                let now = retriever.retrieve(query, top_k);
                assert_eq!(
                    now.len(),
                    legacy.len(),
                    "查询 {query:?} top_k={top_k} 条数变了: {now:?} vs {legacy:?}"
                );
                for (n, l) in now.iter().zip(&legacy) {
                    assert_eq!(n.doc_id, l.doc_id, "doc_id 口径变了: {query:?} {top_k}");
                    assert_eq!(n.title, l.title);
                    assert_eq!(n.chunk, l.chunk);
                    assert_eq!(n.bm25_rank, l.bm25_rank, "bm25 名次: {query:?} {top_k}");
                    assert_eq!(n.vector_rank, l.vector_rank, "向量名次: {query:?} {top_k}");
                    assert_eq!(n.bm25_score.to_bits(), l.bm25_score.to_bits());
                    assert_eq!(n.vector_score.to_bits(), l.vector_score.to_bits());
                    assert_eq!(
                        n.fused_score.to_bits(),
                        l.fused_score.to_bits(),
                        "融合分变了（排序语义被动过）: {query:?} top_k={top_k}"
                    );
                }
            }
        }

        let cases_with_embedder = ["alpha beta", "alpha", "beta", "gamma", "alpha gamma"];
        for query in cases_with_embedder {
            let mut retriever = HybridRetriever::with_embedder(
                cosine_fixture_kb(),
                std::sync::Arc::new(FakeEmbed::new("alpha")),
            );
            retriever.reindex_embeddings();
            for top_k in [1usize, 2, 3, 10] {
                let legacy = legacy::retrieve(&retriever, query, top_k);
                let now = retriever.retrieve(query, top_k);
                assert_eq!(now.len(), legacy.len(), "{query:?} top_k={top_k}");
                for (n, l) in now.iter().zip(&legacy) {
                    assert_eq!(n.doc_id, l.doc_id, "{query:?} {top_k} 的 doc_id 口径变了");
                    assert_eq!(n.bm25_rank, l.bm25_rank);
                    assert_eq!(n.vector_rank, l.vector_rank);
                    assert_eq!(n.bm25_score.to_bits(), l.bm25_score.to_bits());
                    assert_eq!(n.vector_score.to_bits(), l.vector_score.to_bits());
                    assert_eq!(n.fused_score.to_bits(), l.fused_score.to_bits());
                }
            }
        }
    }

    /// 同上一件事，但从「分数式」而不是「整个算法」的角度钉：单查询时
    /// `fused_score` 必须严格等于两路旧式之和。
    #[test]
    fn single_query_fused_score_is_the_sum_of_the_two_legacy_terms() {
        let mut retriever = HybridRetriever::with_embedder(
            cosine_fixture_kb(),
            std::sync::Arc::new(FakeEmbed::new("alpha")),
        );
        retriever.reindex_embeddings();
        for hit in retriever.retrieve("alpha beta", 10) {
            let expected = retriever.rrf_score(hit.bm25_rank, hit.vector_rank);
            assert_eq!(hit.fused_score.to_bits(), expected.to_bits(), "{hit:?}");
        }
    }

    /// 多路（>2）确实能被表达 —— 这是本次改造的目的：第三、第四条路来自查询形态，
    /// 而 `bm25_rank`/`vector_rank` 的口径**不变**（仍只读原查询那两条路）。
    #[test]
    fn extra_query_routes_move_the_fused_score_without_redefining_the_legacy_fields() {
        let mut kb = KnowledgeBase::new();
        kb.add_document("target", "kx7 只在改写形态里出现的那个记号");
        // 两条干扰文档：让原查询的向量路（查询→[0,1]）把 top_k 占满，
        // 目标（[1,0]）才挤不进去 —— 这样 `vector_rank=0` 才是**真的没进榜**，
        // 而不是「进了榜但恰好没分」。
        kb.add_document("distract-a", "别的记号 与查询无关的一段中文");
        kb.add_document("distract-b", "另一段完全无关的说明文字");

        let mut retriever =
            HybridRetriever::with_embedder(kb, std::sync::Arc::new(FakeEmbed::new("kx7")));
        retriever.reindex_embeddings();

        // 原查询刻意与目标**零 token 重叠**：CJK 走单字 + 双字切分，
        // 若写成「为什么没有 kx9 这个东西」，单字「个」与目标里的「那个」同字，
        // BM25 就会命中，前提不成立。换成「为什么没有 kx9 呢」才是真的召不到。
        let raw = "为什么没有 kx9 呢".to_string();
        let variant = "kx7 记号 是什么".to_string();
        let single = retriever.retrieve(&raw, 2);
        assert!(
            single.iter().all(|h| !h.chunk.contains("kx7")),
            "夹具前提：原查询自己召不到目标: {single:?}"
        );

        let multi = retriever.retrieve_multi(&[raw.clone(), variant], 2);
        assert_eq!(multi.routes.len(), 4, "两条查询 × 两路: {:?}", multi.routes);
        assert_eq!(multi.queries.len(), 2);
        let target = multi
            .results
            .iter()
            .find(|h| h.chunk.contains("kx7"))
            .expect("改写形态应把目标召回");
        // 原查询那两路里没有它 → 两个 legacy 字段仍是 0（口径未被改写污染），
        // 但改写那两条路给了它名次并进了 fused_score。
        assert_eq!(target.bm25_rank, 0, "bm25_rank 只描述原查询的路");
        assert_eq!(target.vector_rank, 0, "vector_rank 只描述原查询的路");
        assert!(target.fused_score > 0.0, "融合分应体现改写那两路的贡献");
        let labels: Vec<&str> = target.contributions.iter().map(|(l, _)| l.as_str()).collect();
        assert!(
            labels.contains(&"bm25#1"),
            "贡献台账应列出变体路: {labels:?}"
        );
        assert_eq!(target.title, "target", "文档元信息应随 BM25 变体路带回来");
    }

    #[test]
    fn test_cosine_sim() {
        let a = [1.0f64, 0.0, 0.0];
        let b = [1.0f64, 0.0, 0.0];
        assert!((cosine_sim_f64(&a, &b) - 1.0).abs() < 1e-6);

        let c = [0.0f64, 1.0, 0.0];
        assert!((cosine_sim_f64(&a, &c) - 0.0).abs() < 1e-6);

        let d = [1.0f64, 1.0, 0.0];
        let sim = cosine_sim_f64(&a, &d);
        assert!((sim - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.001);
    }

    #[test]
    fn test_rrf_score() {
        let retriever = HybridRetriever::new(KnowledgeBase::new());
        // 两路都命中
        let s1 = retriever.rrf_score(1, 1);
        // 只 BM25 命中
        let s2 = retriever.rrf_score(1, 0);
        // 只向量命中
        let s3 = retriever.rrf_score(0, 1);
        assert!(s1 > s2);
        assert!(s1 > s3);
        assert!(s2 > 0.0);
        assert!(s3 > 0.0);
        // 都未命中
        assert_eq!(retriever.rrf_score(0, 0), 0.0);
    }

    /// 热路径缓存：同一 `(query, top_k)` 只计算一次；`top_k` 不同不串用；
    /// 新增文档后必须失效，否则会返回旧语料的结果。
    #[test]
    fn query_cache_reuses_identical_queries_and_invalidates_on_mutation() {
        let mut kb = KnowledgeBase::new();
        kb.add_document("alpha", "alpha alpha 缓存命中锚点");
        let mut retriever = HybridRetriever::new(kb);

        let first = retriever.retrieve("alpha", 3);
        assert_eq!(retriever.cached_query_count(), 1);
        let second = retriever.retrieve("alpha", 3);
        assert_eq!(retriever.cached_query_count(), 1, "同键不应重复计算");
        assert_eq!(first.len(), second.len());
        assert_eq!(first[0].doc_id, second[0].doc_id);
        assert_eq!(first[0].bm25_score.to_bits(), second[0].bm25_score.to_bits());

        let _ = retriever.retrieve("alpha", 2);
        assert_eq!(retriever.cached_query_count(), 2, "top_k 是缓存键的一部分");

        retriever.add_document("beta", "beta 独有检索词 qzbeta");
        assert_eq!(retriever.cached_query_count(), 0, "新增文档必须失效缓存");
        let fresh = retriever.retrieve("qzbeta", 3);
        assert!(
            fresh.iter().any(|hit| hit.doc_id == "doc_1"),
            "失效后应能检索到新文档: {fresh:?}"
        );
    }

    /// 通过 `kb_mut()` 直接改知识库也要失效缓存（这是外部最常用的改动入口）。
    #[test]
    fn kb_mut_invalidates_query_cache() {
        let mut kb = KnowledgeBase::new();
        kb.add_document("alpha", "alpha 原始内容");
        let mut retriever = HybridRetriever::new(kb);
        let _ = retriever.retrieve("alpha", 1);
        assert_eq!(retriever.cached_query_count(), 1);

        retriever
            .kb_mut()
            .add_document("beta", "beta 新内容 qznew");
        assert_eq!(retriever.cached_query_count(), 0);
        let fresh = retriever.retrieve("qznew", 2);
        assert!(!fresh.is_empty(), "改动后必须看到新语料");
    }

    #[test]
    fn test_bm25_fallback_retrieval() {
        let mut kb = KnowledgeBase::new();
        kb.add_document(
            "rust",
            "Rust is a systems programming language with ownership.",
        );
        kb.add_document(
            "go",
            "Go is a concurrent programming language with goroutines.",
        );
        kb.add_document(
            "python",
            "Python is a scripting language popular for data science.",
        );

        let retriever = HybridRetriever::new(kb);
        let results = retriever.retrieve("systems programming", 2);
        assert!(!results.is_empty());
        // 无 embedder 时 vector_rank 全为 0
        assert!(results.iter().all(|r| r.vector_rank == 0));
        assert!(results[0].bm25_rank > 0);
    }

    /// 回归守卫：RRF 融合必须给每个命中**自己的**向量排名，且不得重复行。
    ///
    /// 历史缺陷：BM25 回路对每条命中都抓「第一个任意 `chunk-*` 条目」的排名 →
    /// 所有命中共享同一向量排名（且取决于 HashMap 迭代顺序）；向量回路又用
    /// `doc_id` 口径判重（与 `chunk-N` 永不相等）→ 每个向量 chunk 都成重复行。
    #[test]
    fn fusion_uses_each_hits_own_vector_rank_without_duplicates() {
        let mut kb = KnowledgeBase::new();
        kb.add_document("A", "alpha alpha alpha");
        kb.add_document("B", "beta beta beta");
        let mut r = HybridRetriever::with_embedder(kb, std::sync::Arc::new(FakeEmbed::new("alpha")));
        r.reindex_embeddings();

        // query 同时含 alpha 与 beta → BM25 命中 A、B；向量只与 A 的 chunk 相似。
        let results = r.retrieve("alpha beta", 10);
        let a = results.iter().find(|x| x.title == "A").expect("应命中 A");
        let b = results.iter().find(|x| x.title == "B").expect("应命中 B");

        // 各自用自己的向量排名：A 相似度最高排 1，B 排 2 —— 绝不共享同一个排名。
        assert_eq!(a.vector_rank, 1, "A 应是向量排名第一");
        assert_eq!(b.vector_rank, 2, "B 应取自己的向量排名，而非借用 A 的");
        assert_ne!(
            a.vector_rank, b.vector_rank,
            "两个命中不得共享同一个向量排名（旧缺陷）"
        );

        // 无重复 chunk（旧缺陷会产出重复行）。
        let mut chunks: Vec<&str> = results.iter().map(|x| x.chunk.as_str()).collect();
        chunks.sort();
        let before = chunks.len();
        chunks.dedup();
        assert_eq!(chunks.len(), before, "结果不得包含重复 chunk：{results:?}");
    }

    /// **有意的偏离（不是「偷偷改」）**：旧实现的 BM25 名次表按 `doc_id` 建键，
    /// 一篇文档的两个 chunk 同时进 top-k 时，后写的那条覆盖前一条，于是两个 chunk
    /// 拿到**同一个** BM25 名次与同一个原始分。新实现按 chunk 建键，各用自己的名次。
    ///
    /// 这一条与上一条回归用例并不矛盾：上面钉的是「同一文档只有一个 chunk 进榜」这一
    /// 常见形状逐结果一致；这里是唯一被修掉的位置，因为它不是排序风格而是名次表口径
    /// 错误（同分覆盖 → 名次取决于返回顺序，且原始分被张冠李戴）。修掉它，
    /// `relevance::grade` 才能按 chunk 得到可解释的覆盖率。
    #[test]
    fn two_chunks_of_one_document_get_their_own_bm25_rank() {
        let mut kb = KnowledgeBase::new();
        // 两段（空行分段）都含同一个高频词 qmarker，都会进 BM25 top-k；
        // 第一段出现两次、第二段一次 —— **词频不同**，两段的原始分才可能不同
        // （若两段词频与长度都相同，BM25 分数按定义就是同一个数，测不出归属）。
        let body = "共享记号 qmarker 的第一段说明，再补一个 qmarker。\n\n共享记号 qmarker 的第二段说明。";
        kb.add_document("dual", body);
        kb.add_document("other", "完全无关的另一段。");

        let retriever = HybridRetriever::new(kb);
        let hits = retriever.retrieve("共享记号 qmarker", 5);
        let mine: Vec<&HybridResult> = hits.iter().filter(|h| h.doc_id == "doc_0").collect();
        assert_eq!(mine.len(), 2, "同一篇文档的两个 chunk 都应在榜: {hits:?}");
        assert_ne!(
            mine[0].bm25_rank, mine[1].bm25_rank,
            "两个 chunk 不得共用同一个 BM25 名次（旧实现的同分覆盖）"
        );
        assert_ne!(
            mine[0].bm25_score.to_bits(),
            mine[1].bm25_score.to_bits(),
            "原始分应各自归属自己的 chunk"
        );
    }
}
