//! 记忆**检索意图** → 检索预算的确定性路由（P0·新增模块，默认关闭）。
//!
//! # 与 `crate::intent` 的区别（别把两者混成一个）
//!
//! `crate::intent::Classifier` 回答的是「这轮是解释 / 修复 / 构建 / 检索……」——
//! 它决定**任务类型与工具面**。本模块只回答「这轮该不该取记忆、取哪几层、取多少」——
//! 它决定**记忆面**。两者可以同时命中：一句「上次那个修复方案为什么失败」既是
//! `Fix` 任务，也是 `Recall + Debug` 的检索意图。
//!
//! # 外部依据（2026-11-02 扫描，详见 `docs/research/2026-11-02-memory-neuro-scan.md`）
//!
//! - DoorDash SIGIR 2026：意图不做「赢者通吃」单标签，而是输出**有序多意图集合**，
//!   再由可配置的确定性消歧层裁决；
//! - LeanMem（arXiv 2608.03463）：按 query 动态选择记忆类型（profile / event / record）
//!   与检索预算，而不是所有查询共用一条流水线；
//! - mem0 `score_and_rank`：词面、语义、实体是不同信号，先分路再融合，不用单阈值混在一起。
//!
//! # 边界（诚实标注）
//!
//! - **纯规则、零 LLM、零新依赖、不读时钟**：同一输入永远得到同一输出，便于回归与排障。
//! - **默认关闭**：`MARGUERITE_FEATURE_MEMORY_INTENT_POLICY=1`（或 `true`）才启用；
//!   关闭时 `memory::inject::recall` 的行为与引入本模块前逐字节一致。
//! - 本模块只产出**计划**，不执行检索；执行点在 `memory::inject::recall_with_plan`。
//! - 识别的「意图」是检索策略维度，不是用户心理动机；不做任何情绪/人格推断。

use serde::{Deserialize, Serialize};

/// 功能开关环境变量。默认关闭。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_MEMORY_INTENT_POLICY";

/// 单次注入最多取几条（上限，防止某个意图把上下文吃满）。
pub const MAX_TOP_K: usize = 6;
/// 单次注入的字符预算上限。
pub const MAX_CHAR_BUDGET: usize = 2_000;
/// 开关关闭时沿用的 top-k（与引入意图路由前的 `memory::inject` 常量同值）。
pub const LEGACY_TOP_K: usize = 3;
/// 开关关闭时沿用的字符预算（与引入意图路由前同值）。
pub const LEGACY_CHAR_BUDGET: usize = 1_200;

/// 检索意图。**枚举顺序就是消歧优先级**（越靠前越优先）：
/// 纠正 > 偏好 > 决策 > 回忆 > 调试 > 研究 > 任务动作 > 闲聊。
///
/// 把优先级编码进 `Ord` 是刻意的：多意图同分时用 `a.cmp(b)` 就能得到稳定次序，
/// 不需要另一张优先级表（两张表迟早会不同步）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryIntent {
    /// 用户在纠正旧记忆（「不是 A，而是 B」）。最高优先：错误记忆必须先被覆盖。
    Correction,
    /// 偏好的陈述或显式要求记住（「以后都用中文」「记住我不吃辣」）。
    Preference,
    /// 方案/选型/约定已经定下来（「就采用 SQLite」「最终选 A」）。
    Decision,
    /// 回忆过去发生的事（「上次」「之前」「我们说过」）。
    Recall,
    /// 排障（「报错」「修复」「不工作」）。
    Debug,
    /// 调研/对比/论文（需要证据型记忆，而不是画像）。
    Research,
    /// 要做事（生成/实现/部署/重构）。
    TaskAction,
    /// 寒暄、纯闲聊、无需记忆的通用问答。
    Chat,
}

impl MemoryIntent {
    /// 稳定字符串口径（进日志 / 观测面 / 测试断言）。
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryIntent::Correction => "correction",
            MemoryIntent::Preference => "preference",
            MemoryIntent::Decision => "decision",
            MemoryIntent::Recall => "recall",
            MemoryIntent::Debug => "debug",
            MemoryIntent::Research => "research",
            MemoryIntent::TaskAction => "task_action",
            MemoryIntent::Chat => "chat",
        }
    }
}

/// 一条意图命中。`score` 是命中线索数（整数，避免浮点比较带来的不确定性）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IntentHit {
    /// 命中的意图（顺序即优先级）。
    pub intent: MemoryIntent,
    /// 命中线索数；0 表示未命中（不会出现在 classify 结果里）。
    pub score: u32,
}

/// 一次检索的计划（由多个意图合并而来）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalPlan {
    /// 参与合并的意图（按优先级降序）。
    pub intents: Vec<MemoryIntent>,
    /// 本次最多取几条记忆（0 = 完全不取）。
    pub top_k: usize,
    /// 本次注入的字符预算（0 = 不注入）。
    pub char_budget: usize,
    /// 是否取「稳定画像」层（偏好/身份/长期约定）。
    pub include_profile: bool,
    /// 是否取「事件/情节」层（上次发生了什么、时间线）。
    pub include_events: bool,
    /// 是否取「有源记录」层（决策、路径、数字、可核对事实）。
    pub include_records: bool,
    /// 是否取「行为」层（最近真实执行过的动作）。
    pub include_behavior: bool,
    /// 人话理由（进日志 / 观测面；不是给模型看的提示词）。
    pub reason: &'static str,
}

impl RetrievalPlan {
    /// 完全不取记忆的计划（闲聊/寒暄用）。
    pub fn none(reason: &'static str) -> Self {
        Self {
            intents: vec![MemoryIntent::Chat],
            top_k: 0,
            char_budget: 0,
            include_profile: false,
            include_events: false,
            include_records: false,
            include_behavior: false,
            reason,
        }
    }

    /// 与引入本模块前**完全等价**的计划（开关关闭时使用）。
    pub fn legacy() -> Self {
        Self {
            intents: Vec::new(),
            top_k: LEGACY_TOP_K,
            char_budget: LEGACY_CHAR_BUDGET,
            include_profile: true,
            include_events: true,
            include_records: true,
            include_behavior: false,
            reason: "legacy: 开关关闭，沿用既有 tiered 召回预算",
        }
    }
}

/// 开关是否启用。默认关闭；只有 `1` / `true`（忽略大小写与首尾空白）才启用。
pub fn feature_enabled() -> bool {
    std::env::var(FEATURE_ENV)
        .map(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true")
        })
        .unwrap_or(false)
}

/// 线索表：每个意图一组子串（中英混排，全部按小写匹配）。
///
/// 只放**足够具体**的线索：单字「做」「好」会把几乎所有请求都误判，
/// 宁可少命中（落到默认 Chat）也不要把记忆预算乱发。
fn cues(intent: MemoryIntent) -> &'static [&'static str] {
    match intent {
        MemoryIntent::Correction => &[
            "纠正",
            "更正",
            "说错了",
            "记错了",
            "搞错了",
            "不对，",
            "其实不是",
            "correct that",
            "that's wrong",
            "i was wrong",
        ],
        MemoryIntent::Preference => &[
            "记住",
            "记得",
            "以后都",
            "以后一律",
            "始终",
            "一律",
            "我喜欢",
            "我习惯",
            "我的偏好",
            "偏好",
            "不要再",
            "always",
            "never",
            "prefer",
            "remember",
        ],
        MemoryIntent::Decision => &[
            "决定",
            "采用",
            "就用",
            "选型",
            "方案定",
            "定下来",
            "最终选",
            "decision",
            "choose",
            "adopt",
            "settle on",
        ],
        MemoryIntent::Recall => &[
            "上次",
            "之前",
            "还记得",
            "回忆",
            "我们说过",
            "前面说",
            "以前",
            "last time",
            "previously",
            "recall",
            "remember when",
        ],
        MemoryIntent::Debug => &[
            "修复",
            "报错",
            "错误",
            "失败",
            "bug",
            "崩溃",
            "不工作",
            "异常",
            "error",
            "fix",
            "broken",
            "crash",
            "failed",
        ],
        MemoryIntent::Research => &[
            "调研",
            "研究",
            "论文",
            "对比",
            "评测",
            "资料",
            "扫描",
            "research",
            "paper",
            "benchmark",
            "compare",
            "survey",
        ],
        MemoryIntent::TaskAction => &[
            "帮我做",
            "生成",
            "实现",
            "创建",
            "改一下",
            "重构",
            "写一个",
            "开发",
            "部署",
            "build",
            "implement",
            "create",
            "generate",
            "refactor",
            "deploy",
        ],
        MemoryIntent::Chat => &[
            "你好",
            "在吗",
            "谢谢",
            "哈哈",
            "hello",
            "hi",
            "thanks",
            "good morning",
        ],
    }
}

/// 单条意图的命中分。
fn score_of(intent: MemoryIntent, lowered: &str) -> u32 {
    cues(intent)
        .iter()
        .filter(|cue| lowered.contains(**cue))
        .count() as u32
}

/// 「不是 A，而是 B」这类纠正句式：两个词必须同时出现，
/// 单独一个「不是」在中文里太常见（「是不是」「不是这个意思吗」），不能算纠正。
fn looks_like_zh_correction(lowered: &str) -> bool {
    lowered.contains("不是") && lowered.contains("而是")
}

/// 分类：返回**所有**命中的意图，按（score 降序，优先级升序）排列。
///
/// 空查询、纯寒暄、未命中任何线索 → 返回单条 `Chat(0)`。
/// 调用方不需要判断空数组：`vec` 永远非空且至少有一条 `Chat`。
pub fn classify(query: &str) -> Vec<IntentHit> {
    let lowered = query.trim().to_lowercase();
    let mut hits: Vec<IntentHit> = Vec::new();
    for intent in [
        MemoryIntent::Correction,
        MemoryIntent::Preference,
        MemoryIntent::Decision,
        MemoryIntent::Recall,
        MemoryIntent::Debug,
        MemoryIntent::Research,
        MemoryIntent::TaskAction,
    ] {
        let mut score = score_of(intent, &lowered);
        if intent == MemoryIntent::Correction && looks_like_zh_correction(&lowered) {
            score += 1;
        }
        if score > 0 {
            hits.push(IntentHit { intent, score });
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.intent.cmp(&b.intent)));
    if hits.is_empty() {
        vec![IntentHit {
            intent: MemoryIntent::Chat,
            score: 0,
        }]
    } else {
        hits
    }
}

/// 单意图 → 基础计划（未合并）。
fn plan_of(intent: MemoryIntent) -> RetrievalPlan {
    match intent {
        MemoryIntent::Correction => RetrievalPlan {
            intents: vec![intent],
            top_k: 4,
            char_budget: 1_000,
            include_profile: true,
            include_events: false,
            include_records: true,
            include_behavior: false,
            reason: "correction: 先取画像与记录，确保旧结论被新结论覆盖",
        },
        MemoryIntent::Preference => RetrievalPlan {
            intents: vec![intent],
            top_k: 4,
            char_budget: 1_200,
            include_profile: true,
            include_events: false,
            include_records: true,
            include_behavior: false,
            reason: "preference: 偏好类只要稳定画像与约定，不拉时间线",
        },
        MemoryIntent::Decision => RetrievalPlan {
            intents: vec![intent],
            top_k: 4,
            char_budget: 1_200,
            include_profile: false,
            include_events: false,
            include_records: true,
            include_behavior: true,
            reason: "decision: 决策要可核对的记录与执行痕迹",
        },
        MemoryIntent::Recall => RetrievalPlan {
            intents: vec![intent],
            top_k: 5,
            char_budget: 1_600,
            include_profile: true,
            include_events: true,
            include_records: true,
            include_behavior: false,
            reason: "recall: 回忆类需要事件线 + 记录 + 画像三路",
        },
        MemoryIntent::Debug => RetrievalPlan {
            intents: vec![intent],
            top_k: 4,
            char_budget: 1_200,
            include_profile: false,
            include_events: true,
            include_records: true,
            include_behavior: true,
            reason: "debug: 先看失败记录与最近动作，再看事件线",
        },
        MemoryIntent::Research => RetrievalPlan {
            intents: vec![intent],
            top_k: 5,
            char_budget: 1_600,
            include_profile: false,
            include_events: true,
            include_records: true,
            include_behavior: false,
            reason: "research: 证据型记录优先，允许更大预算",
        },
        MemoryIntent::TaskAction => RetrievalPlan {
            intents: vec![intent],
            top_k: 3,
            char_budget: 900,
            include_profile: false,
            include_events: false,
            include_records: true,
            include_behavior: true,
            reason: "task_action: 只要与执行相关的记录与行为，压住 token",
        },
        MemoryIntent::Chat => RetrievalPlan::none("chat: 寒暄/通用问答不取记忆"),
    }
}

/// 合并多个意图：预算取各意图的最大值，层级开关取并集，
/// 理由取**优先级最高**（排序后第一条）的那条，便于日志解释。
pub fn plan_from_hits(hits: &[IntentHit]) -> RetrievalPlan {
    if hits.is_empty() {
        return RetrievalPlan::none("empty: 无命中，按闲聊处理");
    }
    let mut merged = plan_of(hits[0].intent);
    merged.intents = hits.iter().map(|h| h.intent).collect();
    for hit in &hits[1..] {
        let p = plan_of(hit.intent);
        merged.top_k = merged.top_k.max(p.top_k);
        merged.char_budget = merged.char_budget.max(p.char_budget);
        merged.include_profile |= p.include_profile;
        merged.include_events |= p.include_events;
        merged.include_records |= p.include_records;
        merged.include_behavior |= p.include_behavior;
    }
    merged.top_k = merged.top_k.min(MAX_TOP_K);
    merged.char_budget = merged.char_budget.min(MAX_CHAR_BUDGET);
    merged
}

/// 入口：查询 → 检索计划。纯函数，无副作用。
pub fn plan(query: &str) -> RetrievalPlan {
    plan_from_hits(&classify(query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn intents_of(query: &str) -> Vec<MemoryIntent> {
        classify(query).iter().map(|h| h.intent).collect()
    }

    #[test]
    fn empty_query_is_chat_with_zero_budget() {
        assert_eq!(intents_of(""), vec![MemoryIntent::Chat]);
        let p = plan("");
        assert_eq!(p.top_k, 0, "闲聊不得取记忆");
        assert_eq!(p.char_budget, 0);
    }

    #[test]
    fn greeting_is_chat_and_does_not_inject_memory() {
        let p = plan("你好呀，今天怎么样");
        assert_eq!(p.intents, vec![MemoryIntent::Chat]);
        assert_eq!(p.top_k, 0);
    }

    #[test]
    fn chinese_recall_cue_routes_to_recall_budget() {
        let p = plan("上次那个部署方案我们是怎么定的");
        assert!(p.intents.contains(&MemoryIntent::Recall), "{:?}", p.intents);
        assert_eq!(p.top_k, 5);
        assert!(p.include_events && p.include_records);
    }

    #[test]
    fn english_recall_and_debug_hit_together() {
        let hits = classify("recall the previous fix that failed");
        let set: HashSet<_> = hits.iter().map(|h| h.intent).collect();
        assert!(set.contains(&MemoryIntent::Recall));
        assert!(set.contains(&MemoryIntent::Debug));
        // Debug 的 score 可能更高，但 Recall 在枚举顺序里更靠前；两者都必须保留
        assert_eq!(hits.len(), 2, "多意图不得被单标签吞掉: {hits:?}");
    }

    #[test]
    fn explicit_preference_outranks_task_action_when_both_match() {
        let hits = classify("记住以后生成文档都要用中文");
        assert_eq!(hits[0].intent, MemoryIntent::Preference, "{hits:?}");
        assert!(hits.iter().any(|h| h.intent == MemoryIntent::TaskAction));
    }

    #[test]
    fn correction_outranks_preference_on_equal_score() {
        let hits = classify("纠正一下，以后都用 SQLite");
        assert_eq!(hits[0].intent, MemoryIntent::Correction, "{hits:?}");
        assert!(hits.iter().any(|h| h.intent == MemoryIntent::Preference));
    }

    #[test]
    fn standalone_buzhi_bushi_is_not_a_correction() {
        let hits = classify("这个是不是不太对");
        assert!(
            !hits.iter().any(|h| h.intent == MemoryIntent::Correction),
            "单独的「不是」不得判成纠正: {hits:?}"
        );
    }

    #[test]
    fn multi_intent_plan_takes_union_of_layers_and_max_budget() {
        let hits = classify("上次那个修复为什么失败");
        let p = plan_from_hits(&hits);
        assert!(p.top_k >= 4, "{p:?}");
        assert!(p.include_behavior, "debug 应带行为层: {p:?}");
        assert!(p.include_events, "recall 应带事件层: {p:?}");
    }

    #[test]
    fn plan_is_deterministic_across_repeated_calls() {
        let first = plan("上次那个方案为什么失败，帮我修复并生成报告");
        for _ in 0..50 {
            assert_eq!(plan("上次那个方案为什么失败，帮我修复并生成报告"), first);
        }
    }

    #[test]
    fn budgets_are_capped() {
        let hits =
            classify("上次 之前 回忆 修复 报错 失败 调研 论文 对比 生成 实现 部署 记住 以后");
        let p = plan_from_hits(&hits);
        assert!(p.top_k <= MAX_TOP_K);
        assert!(p.char_budget <= MAX_CHAR_BUDGET);
    }

    #[test]
    fn legacy_plan_matches_pre_intent_budget() {
        let p = RetrievalPlan::legacy();
        assert_eq!(p.top_k, LEGACY_TOP_K);
        assert_eq!(p.char_budget, LEGACY_CHAR_BUDGET);
    }

    #[test]
    fn feature_flag_is_off_unless_explicitly_true() {
        // 不修改进程环境（测试并行会互相干扰）。只钉住解析规则本身。
        for raw in ["", "0", "false", "no", "yes"] {
            assert!(!flag_value_is_on(raw), "{raw:?} 不得启用");
        }
        for raw in ["1", "true", " TRUE ", "True"] {
            assert!(flag_value_is_on(raw), "{raw:?} 应启用");
        }
    }

    /// 与 [`feature_enabled`] 同一解析规则的可测内核（环境变量读取不可并行测）。
    fn flag_value_is_on(raw: &str) -> bool {
        let t = raw.trim();
        t == "1" || t.eq_ignore_ascii_case("true")
    }

    #[test]
    fn every_intent_has_a_stable_label() {
        for intent in [
            MemoryIntent::Correction,
            MemoryIntent::Preference,
            MemoryIntent::Decision,
            MemoryIntent::Recall,
            MemoryIntent::Debug,
            MemoryIntent::Research,
            MemoryIntent::TaskAction,
            MemoryIntent::Chat,
        ] {
            assert!(!intent.as_str().is_empty());
            assert!(!cues(intent).is_empty());
        }
    }
}
