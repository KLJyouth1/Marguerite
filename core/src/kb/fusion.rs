//! 任意路数的 Reciprocal Rank Fusion（RRF）
//!
//! # 为什么单独一个模块
//!
//! 融合原先写死在 `hybrid.rs` 里，只有 BM25 + 向量两路，`rrf_score(bm25_rank,
//! vector_rank)` 的签名把「两路」钉进了类型里 —— 想加第三路（同一个查询的改写形态、
//! 图谱邻域、时间衰减）就得再抄一遍累加循环。本模块把「路」变成数据而不是代码：
//! 调用方交来 N 条 [`Route`]，这里给出 N 路的 RRF。
//!
//! **N=2 时与旧实现逐结果一致**（同分、同名次、同次序），由
//! [`crate::kb::hybrid::tests`] 里那份「旧算法参照实现」的回归用例钉住。一致性来自
//! 三件事，改动任何一条都会让它失效：
//! 1. 分数式仍是 `Σ weight/(k + rank)`，rank 为 1-based、`0` 表示该路未命中
//!    （未命中的路**不贡献**分母，而不是贡献一个 `1/(k+0)`）；
//! 2. 候选的插入顺序 = 「第 0 路按名次」→「其余路按名次」去重后的顺序；
//! 3. 排序用**稳定**降序 —— 同分者保持插入顺序（旧实现靠 Vec 的 push 顺序达到同样效果）。
//!
//! 标度提醒（决策记录见 `docs/prd/2026-10-29-memory-substrate-retrieval-fix.md`）：
//! `1/(60+rank)` 把分数压进约 `[0, N/61]`，**不能**拿它当「这条到底相不相关」的绝对
//! 判据；绝对判据见 [`crate::kb::relevance`]。RRF 只负责**次序**。

/// RRF 平滑常数 k（Cormack et al. 2009 的标准值 60；从 `hybrid.rs` 原样搬来，
/// 数值不变 —— 改它会直接改变存量排序）。
pub const RRF_K: f64 = 60.0;

/// 一路召回结果。
///
/// `hits` 必须**已按该路自己的分数排好序**（名次 = 下标 + 1），这里只认名次不再排序。
/// `label` 会原样出现在 [`FusedHit::contributions`] 里，供响应如实回报「这条是
/// 哪一路、排第几」——多路召回若只回一个融合总分，排障时无法回答「改写到底有没有帮上忙」。
#[derive(Debug, Clone)]
pub struct Route {
    pub label: String,
    pub hits: Vec<(usize, f64)>,
    pub weight: f64,
}

impl Route {
    /// 以权重 1.0 建一路（与旧 `bm25_weight`/`vector_weight` 的默认值同义）。
    pub fn new(label: impl Into<String>, hits: Vec<(usize, f64)>) -> Self {
        Self {
            label: label.into(),
            hits,
            weight: 1.0,
        }
    }

    pub fn with_weight(mut self, weight: f64) -> Self {
        self.weight = weight;
        self
    }
}

/// 某一路对某条候选的贡献：路标签 + 该路名次（1-based）+ 该路原始分。
#[derive(Debug, Clone)]
pub struct Contribution {
    pub label: String,
    pub rank: usize,
    pub raw: f64,
}

/// 融合后的单条候选。
#[derive(Debug, Clone)]
pub struct FusedHit {
    /// 候选的**内部索引**（本模块不认识文档，只认识调用方给的下标；`hybrid` 用它
    /// 对应 chunk 索引）。
    pub idx: usize,
    pub score: f64,
    pub contributions: Vec<Contribution>,
}

/// N 路 RRF 分数式：`Σ weight/(k + rank)`，`rank == 0` 的路跳过。
///
/// 与旧 `HybridRetriever::rrf_score` 的两路写法**逐项等价**（旧实现就是这两项的和），
/// 这里只把「两项」换成「任意多项」。
pub fn rrf_score(routes: &[(f64, usize)], k: f64) -> f64 {
    let mut score = 0.0;
    for (weight, rank) in routes {
        if *rank > 0 {
            score += weight / (k + *rank as f64);
        }
    }
    score
}

/// 融合任意路数。
///
/// - 候选集合 = 所有路出现过的下标并集；
/// - 名次按各**路自己的顺序**（第 `i` 个元素名次 `i+1`）；
/// - 同分保持插入顺序（`sort_by` 是稳定排序），插入顺序规则见模块头第 2 条；
/// - 不在这里做 top-k 截断：调用方可能需要先看全量再决定（`hybrid` 自己截）。
pub fn fuse(routes: &[Route], k: f64) -> Vec<FusedHit> {
    let mut order: Vec<usize> = Vec::new();
    let mut acc: std::collections::HashMap<usize, (f64, Vec<Contribution>)> =
        std::collections::HashMap::new();

    for route in routes {
        for (pos, (idx, raw)) in route.hits.iter().enumerate() {
            if !order.contains(idx) {
                order.push(*idx);
            }
            let entry = acc.entry(*idx).or_insert_with(|| (0.0, Vec::new()));
            entry.0 += route.weight / (k + (pos + 1) as f64);
            entry.1.push(Contribution {
                label: route.label.clone(),
                rank: pos + 1,
                raw: *raw,
            });
        }
    }

    let mut fused: Vec<FusedHit> = order
        .into_iter()
        .map(|idx| {
            let (score, contributions) = acc.remove(&idx).unwrap_or((0.0, Vec::new()));
            FusedHit {
                idx,
                score,
                contributions,
            }
        })
        .collect();
    fused.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    fused
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两路 RRF 的**逐项等价**：对 `(bm25_rank, vector_rank) ∈ 0..=4 × 0..=4` 的每一种
    /// 组合，通用的 [`rrf_score`] 必须给出与旧写法 `a/(k+r1) + b/(k+r2)` 完全相同
    /// （逐位浮点，不是近似）的结果。排序语义的任何偷偷改动都会在这里变红。
    #[test]
    fn generic_rrf_is_bit_identical_to_the_legacy_two_route_formula() {
        for r1 in 0..5usize {
            for r2 in 0..5usize {
                let legacy = {
                    let mut s = 0.0;
                    if r1 > 0 {
                        s += 1.0 / (RRF_K + r1 as f64);
                    }
                    if r2 > 0 {
                        s += 1.0 / (RRF_K + r2 as f64);
                    }
                    s
                };
                let generic = rrf_score(&[(1.0, r1), (1.0, r2)], RRF_K);
                assert_eq!(generic.to_bits(), legacy.to_bits(), "ranks=({r1},{r2})");
            }
        }
    }

    /// N=2 的融合次序：第 0 路（BM25）整体先入 Vec，故与仅出现在第 1 路的候选**同分**时，
    /// 旧的「BM25 命中在前」次序必须原样保留。
    #[test]
    fn two_way_fusion_keeps_route_zero_first_on_a_tie() {
        // 候选 7 只进第 0 路（名次 2）；候选 9 只进第 1 路（名次 2）→ 同分。
        let routes = vec![
            Route::new("bm25", vec![(7usize, 3.0)]),
            Route::new("vector", vec![(9usize, 0.9)]),
        ];
        let fused = fuse(&routes, RRF_K);
        assert_eq!(fused.len(), 2, "{fused:?}");
        assert!(
            (fused[0].score - fused[1].score).abs() < 1e-15,
            "两条同名次候选应同分: {fused:?}"
        );
        assert_eq!(
            fused[0].idx, 7,
            "第 0 路的候选必须先于第 1 路（与旧实现一致）"
        );
        assert_eq!(fused[1].idx, 9);
    }

    /// 三路及以上：全部命中同一路的候选，必须严格压过只进两路的候选（旧的两路写法
    /// 表达不了这个形状）。
    #[test]
    fn three_way_fusion_sums_every_route_it_appears_in() {
        let routes = vec![
            Route::new("bm25", vec![(0usize, 9.0), (1usize, 8.0)]),
            Route::new("bm25#1", vec![(0usize, 7.0)]),
            Route::new("vector", vec![(0usize, 0.9), (1usize, 0.8)]),
        ];
        let fused = fuse(&routes, RRF_K);
        assert_eq!(fused[0].idx, 0, "三路都在的候选应排第一");
        assert_eq!(fused[0].contributions.len(), 3);
        assert_eq!(
            fused[0].score,
            rrf_score(&[(1.0, 1), (1.0, 1), (1.0, 1)], RRF_K),
            "三路名次 1/1/1 的分应等于三次单项相加"
        );
        assert_eq!(fused[1].idx, 1);
        assert_eq!(fused[1].contributions.len(), 2);
        assert!(fused[0].score > fused[1].score);
    }

    /// 权重仍然是每路独立可设（旧 `with_weights` 的语义搬到 N 路上）。
    #[test]
    fn per_route_weight_scales_only_that_route() {
        let unweighted = fuse(&[Route::new("a", vec![(0usize, 1.0)])], RRF_K);
        let halved = fuse(
            &[Route::new("a", vec![(0usize, 1.0)]).with_weight(0.5)],
            RRF_K,
        );
        assert!((halved[0].score * 2.0 - unweighted[0].score).abs() < 1e-15);
    }

    /// 空路 / 空列表：不得凭空造出候选（旧实现对 `HashMap::new()` 的向量路同样给 0 条）。
    #[test]
    fn empty_routes_fuse_to_nothing() {
        assert!(fuse(&[], RRF_K).is_empty());
        assert!(fuse(&[Route::new("bm25", Vec::new())], RRF_K).is_empty());
    }
}
