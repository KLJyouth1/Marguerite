//! 检索栈：jieba FTS5 + trigram + sqlite-vec 双路 → RRF → 三因子加权 → 可选重排
//! （工单 #27a · 设计册 ④）
//!
//! # 一句话栈（④.1）
//!
//! `memory.db` 单库：**jieba 分词的 FTS5(bm25)** + **trigram 兜底** + **vec0 向量**
//! 各取 top-50 → **RRF(k=60)** 融合 → **三因子（新近/重要/频率）加权 boost** →
//! 可选重排 top-10~20 → 交回 3–8 条。
//!
//! RRF 复用 [`crate::kb::fusion`] 那份既有实现（`RRF_K = 60.0` 是本仓现成常量，
//! 不是新加的魔数；它已有一份「N=2 与旧两路实现逐位浮点一致」的回归钉住）。
//! 本模块只加两层：候选身份映射（下标 ↔ `memory.id`）与三因子加权，**不重写融合数学**。
//!
//! # 降级三档（④.3，绝不静默）
//!
//! | 档 | 触发 | 读数 |
//! |---|---|---|
//! | L-full | 词法与向量都可用 | `mode=hybrid` |
//! | L-fts | 无嵌入 / 嵌入产出失败 / vec0 装载失败 / 向量 stale | `mode=fts-only, reason=<...>` |
//! | L-like | FTS5 也异常（虚表缺失/损坏、口径不一致），或短查询无法被 trigram 服务 | `mode=like-scan, reason=<...>` |
//!
//! 每次降级都同时出现在 [`RetrievalOutcome::mode`]、`reason`、`notes` 三处；
//! RPC 层（#27d）与 UI「当前为降级模式」徽标读的就是这几个字段。
//!
//! # 语义盲区必须显式（④.2 末条）
//!
//! 默认嵌入是特征哈希，`memory/scoring.rs:80` 的 `LOCAL_HASH_IS_SEMANTIC = false`。
//! 所以结果里 [`RetrievalOutcome::semantic`] 如实标 `false`，
//! `embedding_model` 给出真实后端名——不允许「hybrid」这个词暗示「真的懂语义」。

use std::time::Instant;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use crate::kb::fusion::{fuse, Route, RRF_K};
use crate::memory::curve;
use crate::memory::memstore::{map_row, RowView};
use crate::memory::schema;
use crate::memory::segment;
use crate::memory::vector;

/// 每路召回的候选数（④.1 的 top-50）。
pub const ROUTE_TOP_K: usize = 50;
/// 注入条数下限（④.5）。
pub const INJECT_MIN: usize = 3;
/// 注入条数上限（④.5：「检索到 ≠ 用得好」，超过 8 条只会稀释上下文）。
pub const INJECT_MAX: usize = 8;
// 上下限关系是编译期事实：由编译器替测试断言（运行期 assert 恒真会被 clippy 拦下）。
const _: () = assert!(INJECT_MIN <= INJECT_MAX);
/// 重排窗口（④.1 的 top-10~20）。
pub const RERANK_WINDOW: usize = 20;
/// 频率项权重上限（④.2「w_f ≤ 0.10 且只调序」）。
pub const FREQUENCY_WEIGHT_CAP: f64 = 0.10;
/// L-like 兜底一次最多带多少个词元（见 [`like_scan`]）。
pub const LIKE_TERM_CAP: usize = 8;
/// 向量路的 cosine 距离上限（vec0 的 `distance` 在 `distance_metric=cosine` 下即
/// `1 − cos θ`，取值 `[0, 2]`）。
///
/// 为什么要有这一档：KNN 的语义是「最近的 k 个」，**不是**「够近的那些」。库里只要
/// 有一行，任何查询都能从向量路拿到候选，融合层便再也分不清「像」和「只有这一条」。
///
/// 阈值 **0.70** 来自本次实测（默认 512 维特征哈希后端，`vec_memory`，
/// 读数见 `D:/temp/memory-upgrade/bench-27a.md` 的「向量距离分档」表）：
/// - 同主题改述（8 主题 × 8 尾巴交叉，56 对）：0.155 – 0.292；
/// - 跨主题（同一万级语料，392 对）：0.564 – 0.77，其中 p50 0.68；
/// - 「完全不相干的一句话」撞「库里唯一一条」：0.761 —— 旧阈值 0.85 挡不住它，
///   于是任何查询都能从向量路兜回一条噪声（正是本常量要治的病）；
/// - 长短悬殊的同主题（8 字查询 vs 45 字文档）：0.829 —— 哈希后端按词元重叠算相似度，
///   文档越长稀释越狠，这类改述本来就归词法路负责（jieba FTS5 命中同一批词元）。
///
/// 所以这一档是**噪声闸门**而不是语义判据：默认后端 `LOCAL_HASH_IS_SEMANTIC = false`，
/// [`RetrievalOutcome::semantic`] 如实标 false。与 `retrieval_weights` 同一诚实纪律：
/// **这是起点而不是结论**，未经中文标注集回归。
pub const VEC_MAX_COSINE_DISTANCE: f64 = 0.70;

/// 检索档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RetrievalMode {
    /// 词法 + 向量双路 RRF。
    Hybrid,
    /// 纯词法（jieba FTS5，trigram 视查询长度参与）。
    FtsOnly,
    /// 原文 LIKE 扫描（最后防线）。
    LikeScan,
    /// 没有任何可用路（空库 / schema 未就绪 / 空查询）。
    Unavailable,
}

impl RetrievalMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RetrievalMode::Hybrid => "hybrid",
            RetrievalMode::FtsOnly => "fts-only",
            RetrievalMode::LikeScan => "like-scan",
            RetrievalMode::Unavailable => "unavailable",
        }
    }
}

/// 重排接缝（④.3 末段：默认关，绝不阻塞主检索）。
///
/// 与 [`crate::memory::importance::Refiner`] 同一定位：记忆层不认识模型与网关，
/// 谁要重排谁把实现传进来；返回 `None` = 本次不可用 → 回退 RRF 序并标 `rerank=off/failed`。
pub trait Reranker {
    fn rerank(&self, query: &str, candidates: &[(i64, &str)]) -> Option<Vec<i64>>;
}

/// 一次检索的输入。
pub struct SearchRequest<'a> {
    pub query: &'a str,
    pub top_k: usize,
    /// `None` = 全部 kind。
    pub kinds: Option<&'a [&'a str]>,
    pub agent_id: Option<&'a str>,
    /// 双时态：默认只给「现在为真」的行；审计视图传 true。
    pub include_invalid: bool,
    /// 关掉向量路做 A/B 对照（评测剧本要用）。
    pub allow_vector: bool,
    pub reranker: Option<&'a dyn Reranker>,
    /// 每路候选上限（默认 [`ROUTE_TOP_K`]；基准测试调它取曲线）。
    pub route_top_k: usize,
}

impl<'a> SearchRequest<'a> {
    pub fn new(query: &'a str) -> Self {
        Self {
            query,
            top_k: INJECT_MAX,
            kinds: None,
            agent_id: None,
            include_invalid: false,
            allow_vector: true,
            reranker: None,
            route_top_k: ROUTE_TOP_K,
        }
    }
}

/// 单条命中。
#[derive(Debug, Clone, Serialize)]
pub struct Retrieved {
    pub id: i64,
    pub kind: String,
    pub tier: String,
    pub text: String,
    pub created_at: i64,
    pub valid_at: Option<i64>,
    pub invalid_at: Option<i64>,
    pub importance: f64,
    pub confidence: Option<f64>,
    pub source_ids: Value,
    /// 最终分（四项加权和，[0,1] 内）。
    pub score: f64,
    /// 四个可解释分量（④.2 要求四项各自归一后相加）。
    pub factors: Factors,
    /// 每一路给它排第几（排障时回答「向量/兜底到底有没有帮上忙」）。
    pub routes: Vec<RouteRank>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Factors {
    pub relevance: f64,
    pub recency: f64,
    pub importance: f64,
    pub frequency: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteRank {
    pub label: String,
    pub rank: usize,
    pub raw: f64,
}

/// 一次检索的完整读数。
#[derive(Debug, Clone, Serialize)]
pub struct RetrievalOutcome {
    pub hits: Vec<Retrieved>,
    pub mode: RetrievalMode,
    /// 降级原因（`None` = 未降级）。
    pub reason: Option<&'static str>,
    /// 嵌入后端是否承载真实语义（默认哈希 = false）。
    pub semantic: bool,
    pub embedding_model: Option<String>,
    pub segmenter: String,
    /// 每一路拿到多少候选（某路为 0 通常意味着查询太短或该路未启用，可直接判断）。
    pub route_sizes: Vec<(String, usize)>,
    /// 时间感知扩展出的窗口（④.5）；「上次/以前」这类只放开历史、不给绝对区间。
    pub temporal_window: Option<(i64, i64)>,
    pub rerank: &'static str,
    pub notes: Vec<String>,
    pub elapsed_us: u128,
}

impl Retrieved {
    /// 命中行的曲线保留度（观测面复用，避免各处重算）。
    pub fn retention(&self, now: i64) -> f64 {
        curve::retention(now, self.created_at, &self.kind, &self.tier, 0, 1.0)
    }
}

/// 注入用格式（④.5）：每条前缀 `[YYYY-MM-DD · kind · 置信]`。
///
/// 时间戳与置信**必须**一起给模型——这是「knowledge-update 检索 62.8% <
/// 全上下文 71.8%」短板上检索侧唯一能补偿的部分（调研B §5.2-5）。
pub fn render_for_injection(outcome: &RetrievalOutcome) -> String {
    outcome
        .hits
        .iter()
        .map(|h| {
            let stamp = date_label(h.valid_at.unwrap_or(h.created_at));
            let conf = h
                .confidence
                .map(|c| format!("{c:.2}"))
                .unwrap_or_else(|| "—".to_string());
            format!("[{stamp} · {} · 置信 {conf}] {}", h.kind, h.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// epoch ms → `YYYY-MM-DD`（UTC）。
fn date_label(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Utc
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "?".to_string())
}

/// 主入口：在**同一个 store 连接**上跑完三档降级。**零写副作用**。
pub fn search(
    conn: &Connection,
    req: &SearchRequest<'_>,
    now: i64,
) -> Result<RetrievalOutcome, String> {
    let started = Instant::now();
    let mut notes: Vec<String> = Vec::new();
    let query = req.query.trim();
    let spec = vector::active_model(conn)?;
    let semantic = spec.as_ref().map(|s| s.semantic).unwrap_or(false);
    let embedding_model = spec.as_ref().map(|s| s.model_id.clone());

    if query.is_empty() {
        return Ok(RetrievalOutcome {
            hits: Vec::new(),
            mode: RetrievalMode::Unavailable,
            reason: Some("empty-query"),
            semantic,
            embedding_model,
            segmenter: segment::segmenter_version().to_string(),
            route_sizes: Vec::new(),
            temporal_window: None,
            rerank: "off",
            notes: vec!["空查询不检索（避免把整库按 id 顺序灌进上下文）".to_string()],
            elapsed_us: started.elapsed().as_micros(),
        });
    }

    // ── 时间感知扩展（④.5）：先算，两路都要用 ────────────────────
    let window = temporal_window(query, now);
    // 约定：`from == i64::MIN` 表示「问的是历史」→ 放开失效行，但不加时间下界。
    let history_query = window.map(|w| w.0 == i64::MIN).unwrap_or(false);
    if window.is_some() {
        notes.push(if history_query {
            "时间词（上次/之前/…）→ 放开失效行，不加绝对下界".to_string()
        } else {
            "时间词 → 叠加 valid_at 下界".to_string()
        });
    }
    let include_invalid = req.include_invalid || history_query;

    let mut routes: Vec<Route> = Vec::new();
    let mut ids: Vec<i64> = Vec::new();
    let mut route_sizes: Vec<(String, usize)> = Vec::new();

    // ── 词法路 ────────────────────────────────────────────────
    let fts_present = schema::object_exists(conn, "memory_fts")?;
    let trig_present = schema::object_exists(conn, "memory_trig")?;
    let mut fts_broken = !fts_present;
    if fts_broken {
        notes.push("memory_fts 虚表不存在 → 词法主路不可用".to_string());
    } else {
        match lexical_route(conn, query, req, include_invalid, window) {
            Ok(Lexical::Both(primary, trigram)) => {
                push_route("fts", &primary, &mut routes, &mut ids, &mut route_sizes);
                push_route("trig", &trigram, &mut routes, &mut ids, &mut route_sizes);
            }
            Ok(Lexical::Primary(hits)) => {
                push_route("fts", &hits, &mut routes, &mut ids, &mut route_sizes)
            }
            Ok(Lexical::Trigram(hits)) => {
                push_route("trig", &hits, &mut routes, &mut ids, &mut route_sizes)
            }
            Ok(Lexical::None) => {
                route_sizes.push(("fts".to_string(), 0));
                route_sizes.push(("trig".to_string(), 0));
            }
            Err(e) => {
                fts_broken = true;
                notes.push(format!("词法路异常，转 LIKE 扫描: {e}"));
            }
        }
    }
    if !trig_present && !fts_broken {
        notes.push("memory_trig 不存在：2 字以下与专名漏检少一条保险丝".to_string());
    }

    // ── 向量路 ────────────────────────────────────────────────
    let state = vector::vector_state(conn);
    let mut embedder_refused = false;
    if !req.allow_vector {
        route_sizes.push(("vec".to_string(), 0));
        notes.push("向量路按请求关闭（A/B 对照）".to_string());
    } else if state.usable() {
        match vector::current_embedder().embed(query) {
            Some(q) => {
                let kind_filter = req
                    .kinds
                    .filter(|k| k.len() == 1)
                    .and_then(|k| k.first())
                    .copied();
                match vector::search_knn(conn, &q, req.route_top_k, kind_filter) {
                    Ok(hits) => {
                        // **KNN 永远返回 k 个邻居**，哪怕一个都不相关——它给的是「最近的」
                        // 而不是「够近的」。不卡距离，库里只要有一行，任何查询都能从向量路
                        // 捞回一条噪声（实测：拿不相干的主题查一条 512 维哈希向量也能出结果）。
                        let kept: Vec<i64> = hits
                            .iter()
                            .filter(|(_, d)| *d <= VEC_MAX_COSINE_DISTANCE)
                            .map(|(id, _)| *id)
                            .collect();
                        let cut = hits.len() - kept.len();
                        if cut > 0 {
                            notes.push(format!(
                                "向量路按距离阈值滤掉 {cut} 条（cosine distance > {VEC_MAX_COSINE_DISTANCE}）"
                            ));
                        }
                        push_route("vec", &kept, &mut routes, &mut ids, &mut route_sizes)
                    }
                    Err(e) => {
                        route_sizes.push(("vec".to_string(), 0));
                        notes.push(format!("向量路失败: {e}"));
                    }
                }
            }
            None => {
                embedder_refused = true;
                route_sizes.push(("vec".to_string(), 0));
                notes.push("嵌入后端对当前查询产出失败".to_string());
            }
        }
    } else {
        route_sizes.push(("vec".to_string(), 0));
        notes.push(format!("向量路不可用（{}）", state.label()));
    }

    // ── 模式判定（④.3）────────────────────────────────────────
    //
    // 档位说的是「**哪条路可用**」，不是「这条路捞到了几条」。用候选数当档位有两个
    // 后果：空库上一次正常查询会被报成 `unavailable`（其实一切正常），以及
    // 「FTS 好着、只是没查到」和「FTS 虚表坏了」在 RPC 与 UI 上长得一模一样。
    let has_vec = route_sizes.iter().any(|(l, n)| l == "vec" && *n > 0);
    let short_query = !segment::trigram_can_serve(query);
    let mut mode = if fts_broken {
        RetrievalMode::LikeScan
    } else if has_vec {
        RetrievalMode::Hybrid
    } else {
        RetrievalMode::FtsOnly
    };
    let mut reason: Option<&'static str> = if fts_broken {
        Some("fts-unavailable")
    } else if !req.allow_vector {
        Some("vector-disabled-by-request")
    } else if embedder_refused {
        // 表在位、扩展在位，是**后端自己对这条查询产不出向量**（换模型未就位 /
        // 权重加载失败）→ ④.3 的 `model-missing`，不是 `vec-table-missing`。
        Some("model-missing")
    } else {
        state.reason()
    };

    // 词法一条没中 + （虚表坏了 或 短查询 trigram 服务不了）→ L-like 兜底。
    // 注意：**长查询没命中不走全表扫描**，那真的是库里没有，扫出来的只会是噪声。
    if routes.is_empty() && (fts_broken || short_query) {
        let hits = like_scan(conn, query, req, include_invalid, window)?;
        push_route("like", &hits, &mut routes, &mut ids, &mut route_sizes);
        if !hits.is_empty() {
            mode = RetrievalMode::LikeScan;
            reason = Some(if fts_broken {
                "fts-unavailable"
            } else {
                "short-query"
            });
        }
    }

    // ── 融合（RRF k=60）+ 三因子加权 ──────────────────────────
    let fused: Vec<(i64, f64, Vec<RouteRank>)> = fuse(&routes, RRF_K)
        .into_iter()
        .map(|f| {
            (
                ids[f.idx],
                f.score,
                f.contributions
                    .into_iter()
                    .map(|c| RouteRank {
                        label: c.label,
                        rank: c.rank,
                        raw: c.raw,
                    })
                    .collect(),
            )
        })
        .collect();
    let rows = load_rows(
        conn,
        &fused.iter().map(|(id, _, _)| *id).collect::<Vec<_>>(),
        req,
        include_invalid,
        window,
    )?;
    let mut hits = rank(&rows, &fused, now, conn)?;
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });

    // ── 可选重排（失败绝不阻塞）────────────────────────────────
    let mut rerank_state = "off";
    if let Some(rr) = req.reranker {
        let head: Vec<(i64, &str)> = hits
            .iter()
            .take(RERANK_WINDOW)
            .map(|h| (h.id, h.text.as_str()))
            .collect();
        match rr.rerank(query, &head) {
            Some(order) if !order.is_empty() => {
                let mut pool: std::collections::HashMap<i64, Retrieved> = hits
                    .into_iter()
                    .take(RERANK_WINDOW)
                    .map(|h| (h.id, h))
                    .collect();
                let mut reordered: Vec<Retrieved> =
                    order.iter().filter_map(|id| pool.remove(id)).collect();
                // 重排没覆盖到的候选保留在尾部（不丢召回）。
                let mut tail: Vec<Retrieved> = pool.into_values().collect();
                tail.sort_by_key(|h| h.id);
                reordered.extend(tail);
                hits = reordered;
                rerank_state = "on";
            }
            Some(_) => {
                rerank_state = "failed";
                notes.push("重排返回空序，沿用 RRF 结果".to_string());
            }
            None => {
                rerank_state = "failed";
                notes.push("重排不可用（模型/超时/配额），静默回退 RRF 序".to_string());
            }
        }
    }
    hits.truncate(req.top_k.max(1));

    Ok(RetrievalOutcome {
        hits,
        mode,
        reason,
        semantic,
        embedding_model,
        segmenter: segment::segmenter_version().to_string(),
        route_sizes,
        temporal_window: window.filter(|w| w.0 != i64::MIN),
        rerank: rerank_state,
        notes,
        elapsed_us: started.elapsed().as_micros(),
    })
}

/// 把一路命中并进候选表（`ids` 首次出现顺序 = `fusion::fuse` 的插入顺序约定）。
fn push_route(
    label: &str,
    hits: &[i64],
    routes: &mut Vec<Route>,
    ids: &mut Vec<i64>,
    sizes: &mut Vec<(String, usize)>,
) {
    sizes.push((label.to_string(), hits.len()));
    if hits.is_empty() {
        return;
    }
    let mapped: Vec<(usize, f64)> = hits
        .iter()
        .map(|id| match ids.iter().position(|x| x == id) {
            Some(pos) => pos,
            None => {
                ids.push(*id);
                ids.len() - 1
            }
        })
        .enumerate()
        // `raw` 用名次倒数而不是各路的原始分：RRF 只认名次（fusion.rs 的标度提醒）。
        .map(|(rank0, idx)| (idx, 1.0 / (rank0 as f64 + 1.0)))
        .collect();
    routes.push(Route {
        label: label.to_string(),
        hits: mapped,
        weight: 1.0,
    });
}

enum Lexical {
    Primary(Vec<i64>),
    Trigram(Vec<i64>),
    Both(Vec<i64>, Vec<i64>),
    None,
}

/// 词法路：AND 优先（精度），0 命中退 OR（召回），trigram 并行做子串兜底。
///
/// OR 兜底**带重合度闸门**：查询有 ≥3 个实词时，候选至少要和其中 2 个词共现才算命中。
/// 没有这道闸门，「完全不存在的一个主题描述」会靠一个「存在」把「已存在的条目内容说明」
/// 捞回来——OR 的本意是「别因为一个词没切对就全丢」，不是「沾一个字就端上来」。
fn lexical_route(
    conn: &Connection,
    query: &str,
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
) -> Result<Lexical, String> {
    let terms = segment::searchable_terms(query);
    let min_overlap = if terms.len() >= 3 { 2 } else { 1 };
    let mut primary: Vec<i64> = Vec::new();
    if let Some(expr) = segment::build_match(query, segment::MatchMode::And) {
        primary = fts_query(conn, &expr, req, include_invalid, window, &terms, 1)?;
    }
    if primary.is_empty() {
        if let Some(expr) = segment::build_match(query, segment::MatchMode::Or) {
            primary = fts_query(
                conn,
                &expr,
                req,
                include_invalid,
                window,
                &terms,
                min_overlap,
            )?;
        }
    }
    // trigram 只对 ≥3 字符查询有效（实测 2 字查询恒不命中）。
    let trigram = if segment::trigram_can_serve(query) {
        trigram_query(conn, query, req, include_invalid, window).unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(match (primary.is_empty(), trigram.is_empty()) {
        (false, false) => Lexical::Both(primary, trigram),
        (false, true) => Lexical::Primary(primary),
        (true, false) => Lexical::Trigram(trigram),
        (true, true) => Lexical::None,
    })
}

/// 词法主查询。JOIN 回 `memory` 才能套用 kind/agent/双时态过滤
/// （FTS 表里的 `kind` 是 UNINDEXED 副本，只用于展示，不作为唯一真源）。
///
/// `terms` + `min_overlap`：把候选的**实际共现词元数**算出来再筛。BM25 的序在这里不可靠
/// （词短、语料小、没有 idf 训练），闸门用「几个词真的在索引里」这种可核对的判据。
fn fts_query(
    conn: &Connection,
    expr: &str,
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
    terms: &[String],
    min_overlap: usize,
) -> Result<Vec<i64>, String> {
    let mut sql = String::from(
        "SELECT f.memory_id, f.seg_text FROM memory_fts f JOIN memory m ON m.id = f.memory_id
         WHERE memory_fts MATCH ?1 AND m.deleted_at IS NULL",
    );
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(expr.to_string())];
    push_filters(&mut sql, &mut args, req, include_invalid, window);
    sql.push_str(" ORDER BY bm25(memory_fts) LIMIT ?");
    args.push(Box::new(req.route_top_k.max(1) as i64));
    let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a.as_ref()).collect();
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params.as_slice(), |r| {
            let id: i64 = r.get(0)?;
            let seg: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            Ok((id, seg))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .filter(|(_, seg)| min_overlap <= 1 || overlap_terms(seg, terms) >= min_overlap)
        .map(|(id, _)| id)
        .collect();
    Ok(rows)
}

/// `seg_text`（空格拼接的分词结果）里出现了多少个查询词元。
fn overlap_terms(seg_text: &str, terms: &[String]) -> usize {
    if terms.is_empty() {
        return 0;
    }
    let padded = format!(" {seg_text} ");
    terms
        .iter()
        .filter(|t| padded.contains(&format!(" {t} ")))
        .count()
}

fn trigram_query(
    conn: &Connection,
    query: &str,
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
) -> Result<Vec<i64>, String> {
    let needle: String = query.chars().filter(|c| !c.is_whitespace()).collect();
    let expr = format!("\"{}\"", needle.replace('"', "\"\""));
    let mut sql = String::from(
        "SELECT t.memory_id FROM memory_trig t JOIN memory m ON m.id = t.memory_id
         WHERE memory_trig MATCH ?1 AND m.deleted_at IS NULL",
    );
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(expr)];
    push_filters(&mut sql, &mut args, req, include_invalid, window);
    sql.push_str(" LIMIT ?");
    args.push(Box::new(req.route_top_k.max(1) as i64));
    let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a.as_ref()).collect();
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params.as_slice(), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 追加过滤条件。**列名与占位符都由代码生成**，值一律走参数绑定。
fn push_filters(
    sql: &mut String,
    args: &mut Vec<Box<dyn rusqlite::ToSql>>,
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
) {
    if !include_invalid {
        sql.push_str(" AND m.invalid_at IS NULL AND m.superseded_by IS NULL");
    }
    if let Some(kinds) = req.kinds.filter(|k| !k.is_empty()) {
        let marks = vec!["?"; kinds.len()].join(",");
        sql.push_str(&format!(" AND m.kind IN ({marks})"));
        for k in kinds {
            args.push(Box::new(k.to_string()));
        }
    }
    if let Some(agent) = req.agent_id {
        sql.push_str(" AND m.agent_id = ?");
        args.push(Box::new(agent.to_string()));
    }
    if let Some((from, _)) = window.filter(|w| w.0 > i64::MIN) {
        sql.push_str(" AND COALESCE(m.valid_at, m.created_at) >= ?");
        args.push(Box::new(from));
    }
}

/// L-like 兜底：原文 LIKE 扫描（10 万条规模可接受，设计册 ④.3）。
///
/// **按词元扫，不是把整条查询当一个子串扫**。整串扫描要求用户打出的字面量与原文逐字
/// 一致（含空格与语序），实测连「原文扫描 防线」这种两个词的说法都命中不了自己写下的
/// 句子——那等于兜底路形同虚设。改成「命中词元数」排序，既保留兜底能力，又不把
/// 全表平铺给模型。词元数封顶 [`LIKE_TERM_CAP`]，防一条超长查询生成上万个 OR 分支。
fn like_scan(
    conn: &Connection,
    query: &str,
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
) -> Result<Vec<i64>, String> {
    let mut terms = segment::searchable_terms(query);
    terms.sort();
    terms.dedup();
    terms.truncate(LIKE_TERM_CAP);
    if terms.is_empty() {
        let bare = query.trim();
        if bare.is_empty() {
            return Ok(Vec::new());
        }
        terms.push(bare.to_string());
    }
    // 显式编号 ?1..?n：SELECT 的计分表达式与 WHERE 的过滤条件引用**同一批**参数，
    // 一次绑定即可；`push_filters` 的匿名 ? 会接着往后排，不冲突。
    let score = terms
        .iter()
        .enumerate()
        .map(|(i, _)| {
            format!(
                "(CASE WHEN m.text LIKE ?{} ESCAPE '\\' THEN 1 ELSE 0 END)",
                i + 1
            )
        })
        .collect::<Vec<_>>()
        .join(" + ");
    let marks = terms
        .iter()
        .enumerate()
        .map(|(i, _)| format!("m.text LIKE ?{} ESCAPE '\\'", i + 1))
        .collect::<Vec<_>>()
        .join(" OR ");
    let mut sql = format!(
        "SELECT m.id, ({score}) AS overlap FROM memory m WHERE m.deleted_at IS NULL AND ({marks})"
    );
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = terms
        .iter()
        .map(|t| Box::new(segment::like_pattern(t)) as Box<dyn rusqlite::ToSql>)
        .collect();
    push_filters(&mut sql, &mut args, req, include_invalid, window);
    sql.push_str(" ORDER BY overlap DESC, m.created_at DESC LIMIT ?");
    args.push(Box::new(req.route_top_k.max(1) as i64));
    let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a.as_ref()).collect();
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params.as_slice(), |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 取回候选行，并在这里**第二次**套用过滤条件。
///
/// 为什么必须再套一次：词法路与 LIKE 路都在 SQL 里 `JOIN memory` 过滤，而 vec0 的
/// KNN 只认向量列与分区键——`agent_id`、双时态标记、tier 全都进不了它的 `WHERE`。
/// 不过这一道，「归属隔离」和「默认不给出失效行」两条契约就会从向量这条路漏掉：
/// KNN 永远返回 k 个邻居，它不知道也不关心那行属于谁、还算不算数。
fn load_rows(
    conn: &Connection,
    ids: &[i64],
    req: &SearchRequest<'_>,
    include_invalid: bool,
    window: Option<(i64, i64)>,
) -> Result<Vec<RowView>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let marks = vec!["?"; ids.len()].join(",");
    let mut sql = format!(
        "SELECT {} FROM memory m WHERE m.id IN ({marks})",
        crate::memory::memstore::ROW_COLUMNS
    );
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = ids
        .iter()
        .map(|i| Box::new(*i) as Box<dyn rusqlite::ToSql>)
        .collect();
    sql.push_str(" AND m.deleted_at IS NULL");
    push_filters(&mut sql, &mut args, req, include_invalid, window);
    let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a.as_ref()).collect();
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params.as_slice(), map_row)
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 三因子加权（④.2 公式）。
///
/// ```text
/// score = w_r·norm(RRF) + w_n·recency + w_i·importance + w_f·frequency
/// ```
/// 四项各自 min-max 归一到 [0,1]（GA 原文要求，否则 importance 会碾压其余项），
/// 频率项权重封顶 [`FREQUENCY_WEIGHT_CAP`] 且只调序。归一在**候选集内**做，
/// 所以分数**不可跨查询比较**——这是 RRF 的固有性质（`kb/fusion.rs` 的「标度提醒」），
/// 本模块不假装它有绝对意义。
fn rank(
    rows: &[RowView],
    fused: &[(i64, f64, Vec<RouteRank>)],
    now: i64,
    conn: &Connection,
) -> Result<Vec<Retrieved>, String> {
    let rrf: Vec<f64> = fused.iter().map(|(_, s, _)| *s).collect();
    let (r_min, r_max) = min_max(&rrf);
    let imp: Vec<f64> = rows.iter().map(|r| r.importance).collect();
    let (i_min, i_max) = min_max(&imp);
    let freq: Vec<f64> = rows.iter().map(|r| frequency_signal(r, now)).collect();
    let (f_min, f_max) = min_max(&freq);
    let by_id: std::collections::HashMap<i64, &(i64, f64, Vec<RouteRank>)> =
        fused.iter().map(|f| (f.0, f)).collect();

    let mut out = Vec::with_capacity(rows.len());
    for (pos, row) in rows.iter().enumerate() {
        let (id, rrf_score, route_ranks) = by_id
            .get(&row.id)
            .map(|x| (x.0, x.1, x.2.clone()))
            .unwrap_or((row.id, 0.0, Vec::new()));
        let w = schema::weights_for(conn, &row.kind);
        let relevance = norm(rrf_score, r_min, r_max);
        // recency **按天**：同一天内的多次召回不得让排序来回抖动（⑥.2.1）。
        let recency = curve::retention(
            now,
            if row.last_accessed_at > 0 {
                row.last_accessed_at
            } else {
                row.created_at
            },
            &row.kind,
            &row.tier,
            row.access_count,
            row.strength,
        );
        let importance = norm(row.importance, i_min, i_max);
        let frequency = norm(freq.get(pos).copied().unwrap_or(0.0), f_min, f_max);
        let score = w.w_relevance * relevance
            + w.w_recency * recency
            + w.w_importance * importance
            + w.w_frequency.min(FREQUENCY_WEIGHT_CAP) * frequency;
        out.push(Retrieved {
            id,
            kind: row.kind.clone(),
            tier: row.tier.clone(),
            text: row.text.clone(),
            created_at: row.created_at,
            valid_at: row.valid_at,
            invalid_at: row.invalid_at,
            importance: row.importance,
            confidence: row.meta.get("confidence").and_then(Value::as_f64),
            source_ids: row.source_ids.clone(),
            score,
            factors: Factors {
                relevance,
                recency,
                importance,
                frequency,
            },
            routes: route_ranks,
        });
    }
    Ok(out)
}

/// 频率信号：命中次数的对数（不读 `last_accessed_at` 的绝对值，避免
/// 「同一天内两次查询分数不同」这种不可复现的抖动）。
fn frequency_signal(row: &RowView, _now: i64) -> f64 {
    (1.0 + row.access_count.max(0) as f64).ln()
}

fn min_max(xs: &[f64]) -> (f64, f64) {
    let mut lo = f64::MAX;
    let mut hi = f64::MIN;
    for x in xs {
        if x.is_finite() {
            lo = lo.min(*x);
            hi = hi.max(*x);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 0.0);
    }
    (lo, hi)
}

fn norm(x: f64, lo: f64, hi: f64) -> f64 {
    if hi - lo < 1e-12 {
        // 候选集只有 1 条、或全部分数相同 → 给中位而不是 0/1，
        // 否则「唯一命中」会被自己的归一化抹成 0 分。
        return 0.5;
    }
    ((x - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// 时间感知扩展（④.5）。
///
/// 返回 `(from, to)`（epoch ms）。`from == i64::MIN` 是内部约定：
/// 「问的是历史」→ 放开失效行，但**不加**时间下界（区间无从推断，硬编一个只会造假）。
pub fn temporal_window(query: &str, now: i64) -> Option<(i64, i64)> {
    const HISTORY_MARKERS: &[&str] = &["上次", "之前", "以前", "当初", "当时", "曾经", "原来"];
    if HISTORY_MARKERS.iter().any(|m| query.contains(m)) {
        return Some((i64::MIN, now));
    }
    if query.contains("上个月") || query.contains("上月") {
        return Some((now - 31 * curve::DAY_MS, now));
    }
    if query.contains("上周") {
        return Some((now - 7 * curve::DAY_MS, now));
    }
    if query.contains("昨天") || query.contains("昨晚") {
        return Some((now - curve::DAY_MS, now));
    }
    if query.contains("去年") {
        return Some((now - 365 * curve::DAY_MS, now));
    }
    const PRESENT_MARKERS: &[&str] = &["现在", "目前", "今年", "这个月", "本周"];
    if PRESENT_MARKERS.iter().any(|m| query.contains(m)) {
        return Some((now - 365 * curve::DAY_MS, now));
    }
    None
}

/// 给 UI/RPC 的一行摘要（不含原文，避免把整库文本灌进日志）。
pub fn outcome_summary(o: &RetrievalOutcome) -> Value {
    json!({
        "mode": o.mode.as_str(),
        "reason": o.reason,
        "semantic": o.semantic,
        "embedding": o.embedding_model,
        "segmenter": o.segmenter,
        "routes": o.route_sizes.iter().map(|(l, n)| json!({"route": l, "hits": n})).collect::<Vec<_>>(),
        "rerank": o.rerank,
        "hits": o.hits.len(),
        "elapsedUs": o.elapsed_us,
        "temporalWindow": o.temporal_window.map(|(f, t)| json!({"from": f, "to": t})),
        "notes": o.notes,
    })
}

/// 只读入口（测试与将来的 RPC 臂）：不产生任何写副作用。
pub fn search_simple(
    conn: &Connection,
    query: &str,
    top_k: usize,
) -> Result<RetrievalOutcome, String> {
    let req = SearchRequest {
        top_k,
        ..SearchRequest::new(query)
    };
    search(conn, &req, crate::cache::now_ms() as i64)
}

/// 单条命中是否值得注入（④.5 的 3–8 条纪律由调用方截断，这里只给判据）。
pub fn is_confident(hit: &Retrieved) -> bool {
    hit.score > 0.05 || hit.importance >= 0.7
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::memstore::{MemoryStore, NewMemory};
    use crate::memory::vector::ModelSpec;
    use std::sync::Arc;

    fn store() -> MemoryStore {
        // 刻意**不**在这里 reset 全局嵌入后端：默认后端从进程启动就是哈希版，唯一换
        // 后端的用例自带还原。测试并行跑在同一进程里，谁在别人换后端的窗口里 reset，
        // 谁的用例就会假红。
        // 注册则要早于 open（`sqlite3_auto_extension` 追认不了已打开的连接）：
        // 否则本文件的 L-full 用例只在「别人恰好先注册过」时才绿。
        crate::memory::vector::ensure_extension_registered();
        let c = Connection::open_in_memory().expect("in-memory");
        crate::memory::tune_connection(&c).expect("pragma");
        MemoryStore::from_connection(c).expect("bootstrap")
    }

    fn write(s: &MemoryStore, kind: &str, text: &str, at: i64) -> i64 {
        s.write_at(
            &NewMemory {
                kind: kind.to_string(),
                text: text.to_string(),
                importance: Some(0.8),
                force: true,
                ..Default::default()
            },
            None,
            at,
        )
        .expect("write")
        .id
    }

    fn keyed(s: &MemoryStore, key: &str, text: &str, at: i64) -> i64 {
        s.write_at(
            &NewMemory {
                kind: "fact".to_string(),
                text: text.to_string(),
                importance: Some(0.8),
                dedup_key: Some(key.to_string()),
                force: true,
                ..Default::default()
            },
            None,
            at,
        )
        .expect("write")
        .id
    }

    #[test]
    fn chinese_paraphrase_hits_through_the_lexical_route() {
        let s = store();
        let id = write(
            &s,
            "fact",
            "项目数据库改用 SQLite FTS5 做中文全文检索",
            1_000,
        );
        let out = search(s.conn(), &SearchRequest::new("中文全文检索怎么弄"), 2_000).unwrap();
        assert_eq!(out.hits.first().map(|h| h.id), Some(id), "{:?}", out.hits);
        assert!(
            matches!(out.mode, RetrievalMode::Hybrid | RetrievalMode::FtsOnly),
            "{:?}",
            out.mode
        );
        assert!(!out.semantic, "默认哈希后端不得宣称语义");
        assert!(out.hits[0].routes.iter().any(|r| r.label == "fts"));
    }

    #[test]
    fn rrf_rewards_candidates_hit_by_both_routes() {
        // 两路都命中的排在前 = RRF 的定义性收益（调研B §1.3）。
        let s = store();
        let both = write(
            &s,
            "fact",
            "记忆检索的融合排序使用 reciprocal rank fusion",
            3_000,
        );
        let lexical_only = write(
            &s,
            "session",
            "记忆检索今天聊了很久但内容完全不同没有融合这件事",
            4_000,
        );
        let out = search(s.conn(), &SearchRequest::new("记忆检索 融合"), 5_000).unwrap();
        let ids: Vec<i64> = out.hits.iter().map(|h| h.id).collect();
        assert!(
            ids.contains(&both) && ids.contains(&lexical_only),
            "{ids:?}"
        );
        assert_eq!(ids[0], both, "双路命中者应居首：{ids:?}");
        let top = &out.hits[0];
        assert!(top.factors.relevance > 0.0 && top.score > 0.0, "{top:?}");
        assert!(!top.routes.is_empty());
    }

    #[test]
    fn rrf_formula_is_the_contracted_one() {
        // 手工核对：两路都是 rank1 → 2/(60+1)；单路 rank1 → 1/61。
        let both = crate::kb::fusion::rrf_score(&[(1.0, 1), (1.0, 1)], RRF_K);
        let single = crate::kb::fusion::rrf_score(&[(1.0, 1)], RRF_K);
        assert!((both - 2.0 / 61.0).abs() < 1e-12);
        assert!((single - 1.0 / 61.0).abs() < 1e-12);
        assert_eq!(both, single * 2.0);
    }

    #[test]
    fn frequency_term_is_capped() {
        let s = store();
        let a = write(&s, "fact", "频繁命中的条目内容说明文字", 6_000);
        let b = write(&s, "fact", "从没命中的条目内容说明文字", 7_000);
        s.conn()
            .execute(
                "UPDATE memory SET access_count = 500, strength = 32 WHERE id = ?1",
                [a],
            )
            .unwrap();
        let out = search(s.conn(), &SearchRequest::new("条目内容说明文字"), 8_000).unwrap();
        let w = schema::weights_for(s.conn(), "fact");
        assert!(
            w.w_frequency <= FREQUENCY_WEIGHT_CAP + 1e-9,
            "频率项封顶：{w:?}"
        );
        let fa = out.hits.iter().find(|h| h.id == a).expect("a 在结果里");
        let fb = out.hits.iter().find(|h| h.id == b).expect("b 在结果里");
        assert!(fa.factors.frequency >= fb.factors.frequency);
        let gap = (fa.score - fb.score).abs();
        assert!(gap <= 1.0, "分数必须在同一量纲内：{gap}");
        assert!(
            fa.factors.relevance > 0.0 && fa.factors.relevance <= 1.0,
            "归一后 relevance ∈ (0,1]"
        );
    }

    #[test]
    fn superseded_history_is_hidden_by_default_and_visible_on_request() {
        let s = store();
        let old = keyed(&s, "城市=杭州", "城市=杭州", 9_000);
        let news = keyed(&s, "城市=上海", "城市=上海", 10_000);
        assert_ne!(old, news);
        let now_hits = search(s.conn(), &SearchRequest::new("城市"), 11_000).unwrap();
        let ids: Vec<i64> = now_hits.hits.iter().map(|h| h.id).collect();
        assert!(
            ids.contains(&news) && !ids.contains(&old),
            "默认不得给出失效行：{ids:?}"
        );
        let req_hist = SearchRequest {
            include_invalid: true,
            ..SearchRequest::new("城市")
        };
        let hist = search(s.conn(), &req_hist, 12_000).unwrap();
        let ids: Vec<i64> = hist.hits.iter().map(|h| h.id).collect();
        assert!(
            ids.contains(&old) && ids.contains(&news),
            "审计视图应能看到历史：{ids:?}"
        );
    }

    #[test]
    fn embedder_failure_degrades_to_fts_only_with_a_reason() {
        let s = store();
        write(&s, "fact", "嵌入不可用时也必须能搜到这条记忆", 13_000);
        // 只对**本用例的措辞**返回 None：全局嵌入后端是进程级状态，恒失败的替身会把
        // 同时在跑的任何用例打进降级分支（假红）。
        struct Refusing {
            fallback: crate::memory::vector::HashEmbedder,
        }
        impl crate::memory::vector::Embedder for Refusing {
            fn model(&self) -> ModelSpec {
                ModelSpec {
                    model_id: "refusing".into(),
                    dim: 512,
                    version: "x".into(),
                    runtime: "none".into(),
                    quant: "none".into(),
                    prefix_instruction: String::new(),
                    semantic: false,
                }
            }
            fn embed(&self, t: &str) -> Option<Vec<f32>> {
                if t.contains("嵌入不可用") {
                    None
                } else {
                    self.fallback.embed(t)
                }
            }
        }
        vector::set_embedder(Arc::new(Refusing {
            fallback: crate::memory::vector::HashEmbedder::default(),
        }));
        let out = search(s.conn(), &SearchRequest::new("嵌入不可用这条记忆"), 14_000).unwrap();
        assert_eq!(out.mode, RetrievalMode::FtsOnly, "{:?}", out.mode);
        assert_eq!(out.reason, Some("model-missing"), "{:?}", out.reason);
        assert!(
            out.hits.iter().any(|h| h.text.contains("嵌入不可用")),
            "词法路仍要给出结果"
        );
        assert!(out.route_sizes.iter().any(|(l, n)| l == "vec" && *n == 0));
        vector::reset_embedder();
        assert!(
            vector::current_embedder().embed("嵌入不可用").is_some(),
            "必须还原默认后端，否则污染同进程的其它用例"
        );
    }

    #[test]
    fn missing_fts_table_falls_back_to_like_scan() {
        let s = store();
        let id = write(&s, "fact", "词法虚表损坏时的最后一道防线是原文扫描", 15_000);
        s.conn()
            .execute_batch("DROP TABLE memory_fts; DROP TABLE memory_trig;")
            .unwrap();
        let out = search(s.conn(), &SearchRequest::new("原文扫描 防线"), 16_000).unwrap();
        assert_eq!(out.mode, RetrievalMode::LikeScan, "{:?}", out.mode);
        assert_eq!(out.reason, Some("fts-unavailable"));
        assert!(
            out.hits.iter().any(|h| h.id == id),
            "LIKE 扫描必须仍能给出结果"
        );
        assert!(out
            .notes
            .iter()
            .any(|n| n.contains("memory_fts 虚表不存在")));
    }

    #[test]
    fn long_query_that_simply_does_not_match_does_not_trigger_a_scan() {
        // 全表 LIKE 是**兜底**而不是默认：长查询没命中就该老实返回空。
        let s = store();
        write(&s, "fact", "已存在的条目内容说明", 17_000);
        let out = search(
            s.conn(),
            &SearchRequest::new("完全不存在的一个主题描述"),
            18_000,
        )
        .unwrap();
        assert!(out.hits.is_empty(), "{:?}", out.hits);
        assert_ne!(out.mode, RetrievalMode::LikeScan);
        assert!(!out.route_sizes.iter().any(|(l, _)| l == "like"));
    }

    #[test]
    fn stale_vector_stamp_reports_vector_stale() {
        let s = store();
        write(&s, "fact", "换模型期间的记忆需要降级但不报错", 19_000);
        vector::register_model(
            s.conn(),
            &ModelSpec {
                model_id: "bge-m3".into(),
                dim: 1024,
                version: "v1".into(),
                runtime: "ort-cpu-int8".into(),
                quant: "int8".into(),
                prefix_instruction: String::new(),
                semantic: true,
            },
            true,
            20_000,
        )
        .unwrap();
        let out = search(s.conn(), &SearchRequest::new("降级但不报错"), 21_000).unwrap();
        assert_eq!(out.mode, RetrievalMode::FtsOnly);
        assert_eq!(out.reason, Some("vector-stale"), "{:?}", out.reason);
        assert!(!out.hits.is_empty());
    }

    #[test]
    fn reranker_can_reorder_and_its_failure_never_blocks() {
        let s = store();
        let a = write(&s, "lesson", "第一条需要重排的候选内容", 22_000);
        let b = write(&s, "lesson", "第二条需要重排的候选内容", 23_000);
        struct Reversed;
        impl Reranker for Reversed {
            fn rerank(&self, _q: &str, c: &[(i64, &str)]) -> Option<Vec<i64>> {
                Some(c.iter().rev().map(|(id, _)| *id).collect())
            }
        }
        struct Broken;
        impl Reranker for Broken {
            fn rerank(&self, _q: &str, _c: &[(i64, &str)]) -> Option<Vec<i64>> {
                None
            }
        }
        let req = SearchRequest {
            reranker: Some(&Reversed),
            ..SearchRequest::new("需要重排的候选内容")
        };
        let out = search(s.conn(), &req, 24_000).unwrap();
        assert_eq!(out.rerank, "on");
        assert_eq!(out.hits.len(), 2);
        assert_eq!(out.hits.first().map(|h| h.id), Some(b), "重排序应生效");
        let req2 = SearchRequest {
            reranker: Some(&Broken),
            ..SearchRequest::new("需要重排的候选内容")
        };
        let out2 = search(s.conn(), &req2, 25_000).unwrap();
        assert_eq!(out2.rerank, "failed");
        assert_eq!(out2.hits.len(), out.hits.len(), "重排失败不得丢召回");
        assert_eq!(
            out2.hits.first().map(|h| h.id),
            Some(a),
            "回退必须恢复重排前的顺序（不是随便给个序）"
        );
    }

    #[test]
    fn temporal_expansion_is_observable_and_honest() {
        let s = store();
        let past = write(&s, "session", "上次用的数据库是 postgres", 26_000);
        // 让那条「上次」的记忆失效（模拟被取代），历史查询仍应取到
        s.conn()
            .execute("UPDATE memory SET invalid_at = 30000 WHERE id = ?1", [past])
            .unwrap();
        let out = search(
            s.conn(),
            &SearchRequest::new("上次用的数据库是什么"),
            27_000,
        )
        .unwrap();
        assert!(
            out.hits.iter().any(|h| h.id == past),
            "「上次」必须能取到失效行"
        );
        assert!(
            out.temporal_window.is_none(),
            "只放开历史时不得谎报绝对区间"
        );
        assert_eq!(
            temporal_window("上个月交付了什么", 1_700_000_000_000),
            Some((1_700_000_000_000 - 31 * curve::DAY_MS, 1_700_000_000_000))
        );
        assert_eq!(temporal_window("随便说一句", 1), None);
    }

    #[test]
    fn ranking_is_stable_across_repeated_queries() {
        // ⑥.2.1：同一查询序列 → 同一排序（读路径无写副作用）
        let s = store();
        for (i, t) in [
            "记忆检索的第一条候选内容说明",
            "记忆检索的第二条候选内容说明",
            "记忆检索的第三条候选内容说明",
        ]
        .iter()
        .enumerate()
        {
            write(&s, "fact", t, 30_000 + i as i64);
        }
        let first = search(s.conn(), &SearchRequest::new("记忆检索候选"), 31_000).unwrap();
        let second = search(s.conn(), &SearchRequest::new("记忆检索候选"), 31_001).unwrap();
        let ids1: Vec<i64> = first.hits.iter().map(|h| h.id).collect();
        let ids2: Vec<i64> = second.hits.iter().map(|h| h.id).collect();
        assert_eq!(ids1, ids2, "排序不得被读路径自身改动");
        let sc1: Vec<f64> = first.hits.iter().map(|h| h.score).collect();
        let sc2: Vec<f64> = second.hits.iter().map(|h| h.score).collect();
        assert_eq!(sc1, sc2);
        assert_eq!(
            search(s.conn(), &SearchRequest::new("记忆检索候选"), 31_500)
                .unwrap()
                .hits
                .len(),
            ids1.len()
        );
        // 显式 flush 命中后，排序**允许**变化（这正是 ADR 候选 6 的新语义）
        s.record_hit(&ids1);
        s.flush_access(60_000 * 86_400_000).unwrap();
        let after = search(
            s.conn(),
            &SearchRequest::new("记忆检索候选"),
            60_001 * 86_400_000,
        )
        .unwrap();
        let ids3: Vec<i64> = after.hits.iter().map(|h| h.id).collect();
        assert_eq!(ids3.len(), ids1.len(), "命中不得把候选丢出结果集");
        assert!(after.hits.iter().all(|h| h.factors.frequency > 0.0));
    }

    #[test]
    fn injection_format_carries_date_kind_and_confidence() {
        let s = store();
        write(&s, "fact", "注入格式需要时间戳与类别前缀", 40_000);
        let out = search(s.conn(), &SearchRequest::new("注入格式需要时间戳"), 41_000).unwrap();
        let rendered = render_for_injection(&out);
        assert!(rendered.contains("· fact ·"), "{rendered}");
        assert!(rendered.contains("置信"), "{rendered}");
        assert_eq!(date_label(1_700_000_000_000).len(), 10);
    }

    #[test]
    fn empty_query_and_empty_store_never_dump_the_database() {
        let s = store();
        let out = search(s.conn(), &SearchRequest::new("   "), 42_000).unwrap();
        assert_eq!(out.mode, RetrievalMode::Unavailable);
        assert_eq!(out.reason, Some("empty-query"));
        assert!(out.hits.is_empty());
        let out2 = search(
            s.conn(),
            &SearchRequest::new("库里根本没有的一个词组"),
            43_000,
        )
        .unwrap();
        assert!(out2.hits.is_empty());
        let summary = outcome_summary(&out2);
        assert_eq!(summary["mode"], "fts-only");
        assert!(summary["segmenter"].as_str().unwrap().contains("jieba"));
    }

    #[test]
    fn agent_scope_and_kind_filter_narrow_results() {
        let s = store();
        let mine = s
            .write_at(
                &NewMemory {
                    kind: "fact".into(),
                    text: "归属隔离的记忆条目内容".into(),
                    importance: Some(0.8),
                    force: true,
                    agent_id: Some("bot-a".into()),
                    ..Default::default()
                },
                None,
                44_000,
            )
            .unwrap()
            .id;
        let other = s
            .write_at(
                &NewMemory {
                    kind: "fact".into(),
                    text: "归属隔离的记忆条目内容别人的版本".into(),
                    importance: Some(0.8),
                    force: true,
                    agent_id: Some("bot-b".into()),
                    ..Default::default()
                },
                None,
                45_000,
            )
            .unwrap()
            .id;
        assert_ne!(mine, other);
        let req = SearchRequest {
            agent_id: Some("bot-a"),
            ..SearchRequest::new("归属隔离记忆条目内容")
        };
        let out = search(s.conn(), &req, 46_000).unwrap();
        let ids: Vec<i64> = out.hits.iter().map(|h| h.id).collect();
        assert!(ids.contains(&mine) && !ids.contains(&other), "{ids:?}");
        let kinds = ["lesson"];
        let req2 = SearchRequest {
            kinds: Some(&kinds),
            ..SearchRequest::new("归属隔离记忆条目内容")
        };
        assert!(
            search(s.conn(), &req2, 47_000).unwrap().hits.is_empty(),
            "kind 过滤必须生效"
        );
    }

    #[test]
    fn short_query_falls_back_to_like_when_lexical_fails() {
        // 实测：2 字查询在 trigram 上恒不命中；若 FTS 词面也没接住，
        // LIKE 兜底必须补上（设计册 ④.3 L-like）。
        let s = store();
        let id = write(&s, "session", "窗台上有一只暹罗猫", 48_000);
        s.conn()
            .execute_batch("DROP TABLE memory_fts; DROP TABLE memory_trig;")
            .unwrap();
        let out = search(s.conn(), &SearchRequest::new("猫"), 49_000).unwrap();
        assert_eq!(out.mode, RetrievalMode::LikeScan);
        assert_eq!(out.hits.first().map(|h| h.id), Some(id), "{:?}", out.hits);
    }

    #[test]
    fn vector_only_hit_is_still_returned_when_lexical_misses() {
        // 语义/向量路的独立价值：词面零重合时只有向量能捞上来（默认哈希后端下
        // 也能构造同向量的情况，用同词根的文本近似模拟）。
        let s = store();
        let id = write(&s, "fact", "sqlite vec0 向量近邻检索", 50_000);
        let req = SearchRequest {
            allow_vector: true,
            ..SearchRequest::new("sqlite vec0 向量近邻检索 补充描述")
        };
        let out = search(s.conn(), &req, 51_000).unwrap();
        assert!(out.hits.iter().any(|h| h.id == id));
        assert!(
            out.route_sizes.iter().any(|(l, n)| l == "vec" && *n > 0),
            "{:?}",
            out.route_sizes
        );
    }
}
