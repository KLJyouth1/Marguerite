//! 记忆检索的相关性打分与截断规则（**单一事实源**）
//!
//! # 为什么单独一个模块
//!
//! 「什么算相关」曾分散在两处各写一遍：`tiered`（分层召回，默认关闭）用
//! `0.60 余弦 + 0.30 flyhash + 0.10 访问次数` 再叠一道绝对门 `cosine ≥ 0.35`；
//! `long_term::search`（**默认开启**的 prompt 注入路）另有一份同值但独立命名的
//! `SIM_THRESHOLD = 0.35`。两份阈值互不相干，改一处忘一处是结构性的，不是偶然的。
//! 本模块只放**规则本身**，各调用方负责把它套到自己的结果类型上。
//!
//! 实测依据与决策记录见 `docs/prd/2026-10-29-memory-substrate-retrieval-fix.md`。
//!
//! # 规则一：两路证据，**词面优先**，语义只在真有语义时补位
//!
//! 幅度 `rank = fuse(...)`（见 [`fuse`]，供 [`keeps`] 与弱证据标注用），
//! 次序 `先比有无词面证据 → 再比 rank`（[`lexical_first`]）。
//!
//! - 不加权：两路标度不可比（一路是离散重合比例，一路是连续余弦），加权系数
//!   只会变成第二个没人敢调的魔数 —— 那三个从未被测量过的系数正是现成反例。
//! - 不用 RRF（秩倒数融合）：`1/(60+rank)` 把分数压进约 `[0, 0.033]`，规则二的
//!   「不比最佳分差 40%」在那种标度上**无法成立**。这是在评审阶段推翻规格原方案的原因。
//! - **次序也不取大**（被实测推翻的第二版）：只用 `max` 排序时，常驻回归
//!   `memory::recall_probe` 抓到 3 条「朴素关键词基线命中、分层通路漏掉」的查询，
//!   现场都是同一件事——目标条目共享 1 个实词（覆盖率 0.20），却排在 5 条
//!   **零重合**候选之后（其余弦 0.20–0.49）。词面那一路的可信度另有直接读数：
//!   `loose` 精确率 0.400 vs 纯余弦 0.147。
//! - **零重合的候选不得单独成立**（被实测推翻的第三版）。既然余弦压过了词面证据，
//!   下一步自然是「那把它关掉」。实测（[`recall_probe`] 的常驻测量）给出理由：默认后端
//!   在**零词面重合**的句子上根本区分不了「同族改述」和「彻底无关」——
//!   同族改述 p50 **0.137**，异族无关 p50 **0.104**、p90 **0.247**，且
//!   **207/2095（9.9%）的无关对余弦 ≥0.25**。也就是说噪声尾部已经越过信号中位，
//!   **不存在任何一个阈值能把两者分开**；`HARD_FLOOR = 0.15` 就落在这团噪声里面
//!   （回归 `memory::tiered::tests::a_wholly_unrelated_library_injects_nothing`
//!   当初红在那条 0.211，就是纯哈希桶碰撞）。
//!   所以 [`LOCAL_HASH_IS_SEMANTIC`] 为假时，`overlap == 0` 直接记 0 分：
//!   「词面上没关系、又拿不出真语义」的记忆**不该进被缓存的 System 前缀**。
//!   代价是 `hard·paraphrase`（与同族语料零实词重合的改述）从 50% 回到 0%——
//!   而那 50% 是碰运气：同档精确率只有 0.12，等于每投十行错八行。
//!   **这是诚实的空白，不是退步**：这条能力要靠真嵌入模型拿到，翻那个常量即可，
//!   届时常驻测量会先变红、逼改的人签字。
//!
//! 于是次序仍是「有词面证据的在前」；词面档内覆盖率对「重合实词数」单调，
//! 所以那一档就是实测最强的朴素关键词基线的排序。
//!
//! # 规则二：截断只看本轮正证据候选的分布
//!
//! `cutoff = P25(本轮正证据分数)`，`keeps(cutoff, r) = cutoff 存在且 r ≥ cutoff`。
//!
//! 绝对门的失败模式是**饿死**而不是「排错序」：实测中文改写档最佳余弦中位数
//! **0.346**，恰好压在 0.35 门下 —— 于是那一整档什么都不注入，表现是「记忆像不存在」。
//! 分位判据只问「这条在本轮正证据分布里处于什么位置」，不依赖固定的绝对分数线。
//!
//! ⚠️ 这里刻意**没有**数字地板。第一版留了一道 `HARD_FLOOR = 0.15` 用来挡
//! 「整库都不相关」，实测证明它挡错了对象：它按比例设线，于是惩罚**长查询**。
//! 中文查询经双字分词后实词动辄 15–25 个，「共享 1 个实词」这种真证据只有
//! 0.04–0.07 分，整档被它清空（`zh·paraphrase` 100% → 70%）。而「整库都不相关」
//! 本来就不是比例问题——它等于「最好的那条也共享不到任何实词」，也就是
//! `best == 0`，由 [`fuse`] 的零重合闸直接归零。两件事各归其位：**证据看有无，
//! 取舍看相对**。

/// 弱证据标注线：两路都低于它却仍被注入的命中，须带上「这是候选、不是事实」的信号。
///
/// ⚠️ 它**不决定丢弃**（丢弃只由 [`keeps`] 决定）。历史名字叫「余弦门控阈值」，
/// `memory.tiered.status` 沿用该键名以保持口径连续。
pub const WEAK_EVIDENCE: f64 = 0.35;
/// 相对截断分位：从本轮**正证据**候选的分数分布取 P25（最近秩），保留其上候选。
pub const RELATIVE_KEEP_QUANTILE: f64 = 0.25;

/// 默认的本地后端（`LocalEmbedding` / `local-hash`）**是否承载真实语义**。
///
/// 实测为**否**：见模块头「规则一」第三版的三组数（同族改述 p50 0.137 vs
/// 异族无关 p50 0.104、p90 0.247）。它只是特征哈希的重合度，零重合的句子
/// 照样能靠桶碰撞拿到 0.2+。
///
/// ⚠️ 接入真正的嵌入模型（ONNX / 远端 embedding，见 `embedding_real.rs`）时，
/// 把这里翻成 `true` 才会重新允许零词面重合的候选单独进上下文。
/// **别先翻常量再测**：常驻测量
/// [`recall_probe::the_local_hash_channel_carries_no_semantic_signal`] 会先变红，
/// 那个红就是「请签字确认这条判据不再成立」的闸。
pub const LOCAL_HASH_IS_SEMANTIC: bool = false;

/// 路 A：实词覆盖率 = 与查询共享的实词数 / 查询实词数。
///
/// 分母只与**查询**有关，因此层内排序与「按共享实词数降序」完全一致
/// ——那正是实测 70.8%(en) / 100%(zh) 的朴素关键词基线；换成比例只是为了
/// 得到一个能跨查询比较、可交给 [`cutoff`] 的分数。
///
/// 查询没有实词（整句是停用词/标点）时返回 0：此时只能靠语义那一路，
/// 不该因为「查询没内容」而把所有候选都算成满分。
pub fn coverage(query_word_count: usize, shared: usize) -> f64 {
    if query_word_count == 0 {
        0.0
    } else {
        shared as f64 / query_word_count as f64
    }
}

/// 融合两路证据：有词面重合时以 `coverage` 作为幅度；`cosine` 只由调用方
/// 在同覆盖率候选之间做 tie-break。零重合时仍由 [`LOCAL_HASH_IS_SEMANTIC`]
/// 决定语义能否单独成立，默认后端直接记 0。
///
/// 2026-11-03 分位扫描证明 `max(coverage, cosine)` 会让哈希碰撞抬高噪声：
/// P25 的召回恢复但精度只有 0.520，P60 精度到 0.605 却又压低英文改述召回。
/// 因此余弦不再抬高截断幅度，只保留其同分排序价值。
pub fn fuse(overlap: usize, coverage: f64, cosine: f64) -> f64 {
    if overlap > 0 {
        coverage
    } else if LOCAL_HASH_IS_SEMANTIC {
        cosine
    } else {
        0.0
    }
}

/// 两条命中之间的**证据优先级**（降序）：先比「有没有词面证据」，再比幅度。
///
/// 词面档内覆盖率对「重合实词数」单调，所以这一档就是实测最强的朴素关键词基线的顺序；
/// 零重合那档整体排在后面，且在默认后端下幅度为 0、过不了 [`cutoff`]——
/// 次序里保留它，是为了 [`LOCAL_HASH_IS_SEMANTIC`] 翻真之后这条兜底路自然生效，
/// 不必再改排序代码。
/// 调用方在此之后还应接一个确定性 tie-break（id / 时间戳），因为命中集合会进 System 前缀。
pub fn lexical_first(
    a_overlap: usize,
    a_rank: f64,
    b_overlap: usize,
    b_rank: f64,
) -> std::cmp::Ordering {
    let class = |o: usize| u8::from(o > 0);
    class(b_overlap).cmp(&class(a_overlap)).then(
        b_rank
            .partial_cmp(&a_rank)
            .unwrap_or(std::cmp::Ordering::Equal),
    )
}

/// 零证据噪声口径：低于该值的候选分视为无证据（同 `pages.rs` 的噪声过滤阈值）。
/// hash 碎噪声会压低分位线，让截断失效；真实语义噪声实测从 0.014 起（见
/// `recall_probe` 档位分布注释），0.01 口径只挡碎噪声、不伤弱证据。
pub const ZERO_EVIDENCE_EPSILON: f64 = 0.01;

/// 本轮候选的 P25 截断线（最近秩）。只统计正证据；没有正证据时返回 `None`。
///
/// 与 `0.60 × best` 不同，这里使用候选分布本身：同样的最佳分，候选尾部形状不同，
/// 截断线就不同。零证据候选（含哈希碎噪声，见 [`ZERO_EVIDENCE_EPSILON`]）不参与分位
/// 计算，避免大量零证据把截断线压成零。
pub fn cutoff(scores: &[f64]) -> Option<f64> {
    let mut positive: Vec<f64> = scores
        .iter()
        .copied()
        .filter(|score| score.is_finite() && *score > ZERO_EVIDENCE_EPSILON)
        .collect();
    if positive.is_empty() {
        return None;
    }
    positive.sort_by(f64::total_cmp);
    let rank = (RELATIVE_KEEP_QUANTILE * positive.len() as f64).ceil() as usize;
    positive
        .get(rank.saturating_sub(1).min(positive.len() - 1))
        .copied()
}

/// 一条候选是否该注入：本轮存在正证据分位线，且候选位于该线之上。
pub fn keeps(cutoff: Option<f64>, rank: f64) -> bool {
    cutoff.is_some_and(|line| rank > 0.0 && rank >= line)
}

/// 是否该标成弱证据。
pub fn is_weak(rank: f64) -> bool {
    rank < WEAK_EVIDENCE
}

/// 额外重复次数的半饱和点：多记 4 次时重复项达 0.5。
const REP_HALF_SATURATION: f64 = 4.0;
/// 首末时间跨度的半饱和点（天）：跨度 30 天时时间项达 0.5。
const SPAN_HALF_SATURATION_DAYS: f64 = 30.0;
/// 跨度为 0 时仍保留的重复权重比例：重复本身即熟练度，不必跨天才有加分。
const SPAN_BASE: f64 = 0.5;

/// 重复度→时间压缩权重：把「这件事做过 N 次、首末跨了多长时间」沉淀成熟练度加分。
///
/// 只由**已落盘**的 `repeat_count` / `created_at` / `last_seen_at` 推导，刻意不取实时
/// `now`，也不读访问计数 —— 对同一存储状态恒定，命中集合进 System 前缀时次序稳定
/// （见 [`lexical_first`] 尾注的确定性 tie-break 纪律）。
///
/// 值域 `[0, 1)`：`repeat_count ≤ 1` 记 0（单次经验不改变既有纯余弦排序）；对额外
/// 重复次数与首末跨度均单调递增，两端用半饱和有理式收口，防无界放大或溢出。
pub fn repetition_weight(repeat_count: u64, created_at: &str, last_seen_at: &str) -> f64 {
    if repeat_count <= 1 {
        return 0.0;
    }
    let extra = (repeat_count - 1) as f64;
    let rep_term = extra / (extra + REP_HALF_SATURATION);
    let span_days = repetition_span_days(created_at, last_seen_at);
    let span_term = span_days / (span_days + SPAN_HALF_SATURATION_DAYS);
    rep_term * (SPAN_BASE + (1.0 - SPAN_BASE) * span_term)
}

/// 首末时间跨度（天）：解析失败或时间回退一律记 0（防御性，绝不 panic）。
fn repetition_span_days(created_at: &str, last_seen_at: &str) -> f64 {
    let secs = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|dt| dt.timestamp())
    };
    match (secs(created_at), secs(last_seen_at)) {
        (Some(first), Some(last)) => (last - first).max(0) as f64 / 86_400.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_is_relative_to_the_query_only() {
        assert_eq!(coverage(4, 4), 1.0);
        assert_eq!(coverage(4, 2), 0.5);
        assert_eq!(coverage(0, 0), 0.0, "空查询不得给满分");
    }

    /// 融合幅度的两条分支，按「有无词面证据」拆开钉住。
    ///
    /// 零重合那格是本轮修复的核心：**它随 [`LOCAL_HASH_IS_SEMANTIC`] 换档**，
    /// 所以写成条件断言。判「语义通道到底有没有语义」的证据在
    /// [`recall_probe::the_local_hash_channel_carries_no_semantic_signal`]，不在这里。
    #[test]
    fn fuse_is_gated_on_lexical_evidence_not_a_weighted_sum() {
        // 有词面证据：覆盖率定幅度；余弦只在调用方做同覆盖率 tie-break。
        assert_eq!(fuse(2, 0.4, 0.9), 0.4);
        assert_eq!(fuse(2, 0.8, 0.3), 0.8);
        if LOCAL_HASH_IS_SEMANTIC {
            assert!(fuse(0, 0.0, 0.474) > 0.0, "真有语义时零重合也可以有分");
        } else {
            assert_eq!(fuse(0, 0.0, 0.474), 0.0, "哈希碰撞不得凭余弦单独进上下文");
        }
    }

    /// 整库拿不出词面证据 → 没有分位线 → 一条都不注入（宁缺毋滥）。
    #[test]
    fn a_library_with_no_best_score_injects_nothing() {
        assert_eq!(cutoff(&[0.0, 0.0]), None);
        assert!(
            !keeps(None, 0.0),
            "最佳分为 0 时「至少给一条」就是把无关文本倒进 System 前缀"
        );
        assert!(
            keeps(cutoff(&[0.2]), 0.2),
            "最好的那条永远不会被自己的截断线挡掉"
        );
    }

    #[test]
    fn cutoff_is_the_nearest_rank_p25_of_positive_candidates() {
        // 0.01 现在被 [`ZERO_EVIDENCE_EPSILON`] 挡在正证据分布外（不参与分位）；
        // 第二行的「噪声占位」改用 0.02（> ε）以保持 6 个正候选 → P25 最近秩第 2 位 = 0.6。
        assert_eq!(cutoff(&[0.01, 0.7, 0.8, 0.9, 1.0]), Some(0.7));
        assert_eq!(cutoff(&[0.02, 0.6, 0.7, 0.8, 0.9, 1.0]), Some(0.6));
        assert_eq!(cutoff(&[0.0, 0.2, 0.4]), Some(0.2));
        assert_eq!(cutoff(&[f64::NAN, 0.0]), None);
    }

    /// 本次修复的正面断言：**一个词面命中不得被零重合的余弦压掉**。
    /// 实测漏掉的三条查询全是这个形状（目标覆盖 0.20，噪声余弦 0.20–0.49）。
    #[test]
    fn one_shared_content_word_outranks_a_zero_overlap_semantic_match() {
        let lexical = (1usize, 0.20f64);
        let semantic = (0usize, 0.49f64);
        assert_eq!(
            lexical_first(lexical.0, lexical.1, semantic.0, semantic.1),
            std::cmp::Ordering::Less,
            "降序比较里词面档应排在语义档之前"
        );
        // 档内仍按幅度：两条语义补位之间，余弦高的在前
        assert_eq!(lexical_first(0, 0.30, 0, 0.45), std::cmp::Ordering::Greater);
        // 两条词面之间按覆盖率（等价于按重合词数）
        assert_eq!(lexical_first(3, 0.60, 1, 0.20), std::cmp::Ordering::Less);
    }

    /// 饿死回归：最佳分只有 0.346（实测中文改写档中位数）时，绝对门会丢掉**全部**，
    /// 相对截断必须留下最好的那条。
    #[test]
    fn a_best_score_under_the_old_gate_is_not_starved() {
        let best = 0.346;
        assert!(
            best < WEAK_EVIDENCE,
            "夹具前提：这一档的最佳分本就低于旧绝对门"
        );
        let line = cutoff(&[best]);
        assert_eq!(line, Some(best), "单一正证据的分位线就是它自己");
        assert!(keeps(line, best));
    }

    /// 已退休的数字地板，只留在这里作对照（决策记录见模块头「规则二」）。
    const RETIRED_HARD_FLOOR: f64 = 0.15;

    /// 地板已删除的**前提**：1/20 这种「共享一个实词的长查询」必须能注入。
    ///
    /// 这条断言就是当初 `HARD_FLOOR = 0.15` 被实测推翻的原因——它按比例设线，
    /// 于是中文双字分词后动辄 15–25 个实词的查询里，最弱的真证据（1 个共享实词）
    /// 恰好落在地板之下（`zh·paraphrase` 100% → 70%）。谁想把数字地板加回来，
    /// 先让这一条过。
    #[test]
    fn one_shared_word_in_a_long_query_is_still_kept() {
        let weak = coverage(20, 1);
        assert!(
            weak < RETIRED_HARD_FLOOR,
            "夹具前提：这条证据本来就低于旧地板"
        );
        assert!(
            keeps(cutoff(&[weak]), weak),
            "最好的那条不得被自己的截断线挡掉"
        );
    }

    /// 单次经验（含防御性的 0）不加分：既有纯余弦排序对未重复条目保持不变。
    #[test]
    fn repetition_weight_is_zero_without_repeats() {
        let t = "2026-01-01T00:00:00+00:00";
        assert_eq!(repetition_weight(1, t, t), 0.0);
        assert_eq!(repetition_weight(0, t, t), 0.0);
    }

    /// 有界 `[0,1)` + 对重复次数与时间跨度双向单调；极端计数不溢出/不 NaN。
    #[test]
    fn repetition_weight_is_bounded_and_monotonic() {
        let first = "2026-01-01T00:00:00+00:00";
        let last_short = "2026-01-08T00:00:00+00:00";
        let last_long = "2026-06-01T00:00:00+00:00";
        // 重复越多权重越高
        let w2 = repetition_weight(2, first, last_short);
        let w5 = repetition_weight(5, first, last_short);
        let w50 = repetition_weight(50, first, last_short);
        assert!(w2 > 0.0 && w2 < w5 && w5 < w50, "{w2} {w5} {w50}");
        // 跨度越长权重越高
        assert!(repetition_weight(5, first, last_long) > repetition_weight(5, first, last_short));
        // 跨度为 0 仍因重复而加分（重复本身即熟练度）
        assert!(repetition_weight(5, first, first) > 0.0);
        // 有界且有限，u64::MAX 不溢出
        for n in [2u64, 10, 1_000, u64::MAX] {
            let w = repetition_weight(n, first, last_long);
            assert!(w.is_finite() && (0.0..1.0).contains(&w), "n={n} w={w}");
        }
    }

    /// 压缩确定性 = 前缀稳定：同一存储状态逐位相同；解析失败/时间回退退化为跨度 0。
    #[test]
    fn repetition_weight_is_deterministic_and_prefix_stable() {
        let first = "2026-01-01T00:00:00+00:00";
        let last = "2026-03-01T00:00:00+00:00";
        let a = repetition_weight(7, first, last);
        let b = repetition_weight(7, first, last);
        assert_eq!(
            a.to_bits(),
            b.to_bits(),
            "不依赖实时 now / 访问次数，必须逐位恒定"
        );
        let bad = repetition_weight(7, "not-a-date", last);
        assert!(bad.is_finite() && (0.0..1.0).contains(&bad));
        // 时间回退（last 早于 first）与跨度 0 等价，不产生负权重
        assert_eq!(
            repetition_weight(7, last, first),
            repetition_weight(7, first, first)
        );
    }
}
