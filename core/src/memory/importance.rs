//! 写入侧的**重要度打分**与门控（工单 #27a · 设计册 ③.2 / ⑥.1）
//!
//! # 裁决：规则分为主，LLM 精化可选且必须可回退
//!
//! 设计册把这一条写成契约而不是偏好：
//! - **规则分为主**（零成本、零漂移、可单测）：命中「记住/以后/我讨厌」+0.20、
//!   含金额/日期/承诺/人名/项目名 +0.15、用户显式纠正 +0.25，封顶 1.0；
//!   闲聊（< 0.1）**直接不写**。
//! - **LLM 精化只走 sleep-time 批处理**，结果写 `meta.importance_refined` 并置
//!   `importance_src`；**打分失败静默回退规则分**并记 `score_source = rule`。
//!
//! 现状方向已经一致（`memory/writeback.rs:219` 注释：规则分、无写时 LLM 打分），
//! 本模块把它固化成可复用的函数，并复用 `promote` 的阈值常量
//! （[`crate::memory::promote::EXPLICIT_BOOST`] 等）——阈值只有一处定义，
//! 不然后果是「写入闸门说该记、召回排序说它不重要」这种各说各话。
//!
//! # 为什么这里不直接调模型
//!
//! 记忆层不该认识网关。[`Refiner`] 是一个**注入接缝**：调用方（sleep-time 批任务，
//! 属 #27b/#27c）把「一次模型路由」包成闭包传进来；接缝内部**不联网、不读密钥、
//! 不起 tokio 任务**。这样 #27a 的写入管线在零模型环境下依然完整可测（L0/L2 档），
//! 而有模型时精化是加法而不是重写。

use std::sync::OnceLock;

use regex::Regex;

use crate::memory::promote::EXPLICIT_BOOST;

/// 低于此分直接不写（设计册 ⑥.1「闲聊 0.1 以下直接不写」）。
pub const WRITE_FLOOR: f64 = 0.10;
/// 命中金额/日期/承诺/人名/项目名的加分。
pub const ENTITY_BOOST: f64 = 0.15;
/// 用户显式纠正的加分（「不对，应该是…」——这类话的信息量最高）。
pub const CORRECTION_BOOST: f64 = 0.25;
/// 无任何信号时的地板分（低于 [`WRITE_FLOOR`]，即闲聊默认不落库）。
pub const BASE_SCORE: f64 = 0.05;

/// 打分的来源，写进 `memory.importance_src`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportanceSrc {
    /// 纯规则分（默认，零模型成本）。
    #[default]
    Rule,
    /// 只有模型精化分（无规则信号可用时——实际不会发生，保留给导入路径）。
    Llm,
    /// 规则分 + 模型精化（精化只影响 `meta.importance_refined`，主分仍是规则分）。
    RuleLlm,
    /// 用户显式指定（工具 `memory_save` 带 importance 参数时）。
    User,
}

impl ImportanceSrc {
    pub fn as_str(&self) -> &'static str {
        match self {
            ImportanceSrc::Rule => "rule",
            ImportanceSrc::Llm => "llm",
            ImportanceSrc::RuleLlm => "rule+llm",
            ImportanceSrc::User => "user",
        }
    }
}

/// 一次打分的全部可观测产物（进 `meta`，让「为什么这条被记住」永远可回答）。
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    pub score: f64,
    pub src: ImportanceSrc,
    /// 命中的规则信号（人话标签，直接进 UI 与日志）。
    pub signals: Vec<&'static str>,
    /// LLM 精化分（若有）。
    pub refined: Option<f64>,
    /// 精化是否失败/缺席（失败原因进 meta）。
    pub refine_note: Option<&'static str>,
    /// 该不该写（`score >= WRITE_FLOOR`）。
    pub write: bool,
}

/// 模型精化接缝。返回 `None` = 本次不可用（无路由 / 超时 / 配额耗尽 / 输出不可解析）。
pub trait Refiner {
    fn refine(&self, text: &str) -> Option<f64>;
}

impl<F: Fn(&str) -> Option<f64>> Refiner for F {
    fn refine(&self, text: &str) -> Option<f64> {
        self(text)
    }
}

/// 纯规则打分（L0 档，零模型成本，默认生效）。
pub fn rule_score(text: &str) -> Scored {
    let mut score = BASE_SCORE;
    let mut signals = Vec::new();
    if is_explicit_remember(text) {
        score += EXPLICIT_BOOST;
        signals.push("explicit-remember");
    }
    if has_commitment(text) {
        score += ENTITY_BOOST;
        signals.push("commitment");
    }
    // 金额与日期**各自计分**（设计册 ⑥.1 把「金额 / 日期 / 承诺 / 人名」列为四条
    // 并列的 +0.15 信号，此前金额与日期被合并成一条，五路全中最高只有 0.95，
    // 「封顶 1.0」那条 clamp 实际上从未被执行过）。
    // `amount-or-date` 保留为**聚合标签**（不参与加分）：写路径靠它推 `valid_at`、
    // UI 靠它显示，改名的代价比留着一个大。
    let amount = has_amount(text);
    let date = has_date(text);
    if amount || date {
        signals.push("amount-or-date");
        if amount {
            score += ENTITY_BOOST;
            signals.push("amount");
        }
        if date {
            score += ENTITY_BOOST;
            signals.push("date");
        }
    }
    if has_named_entity(text) {
        score += ENTITY_BOOST;
        signals.push("named-entity");
    }
    if is_user_correction(text) {
        score += CORRECTION_BOOST;
        signals.push("user-correction");
    }
    score = score.clamp(0.0, 1.0);
    Scored {
        score,
        src: ImportanceSrc::Rule,
        signals,
        refined: None,
        refine_note: None,
        write: score >= WRITE_FLOOR,
    }
}

/// 规则分 + 可选模型精化（⑥.1 的 L1 档）。
///
/// **回退纪律**：精化不可用（`None`）时主分保持规则分、`importance_src` 保持 `rule`、
/// `score_source=rule` 进 meta；绝不因为「模型给了个数」就把规则分丢掉——
/// 一个未标定的模型分进入排序，代价是整条曲线的可解释性。
pub fn score(text: &str, refiner: Option<&dyn Refiner>) -> Scored {
    let mut out = rule_score(text);
    let Some(refiner) = refiner else {
        return out;
    };
    match refiner.refine(text) {
        Some(v) if v.is_finite() => {
            let clamped = v.clamp(0.0, 1.0);
            out.refined = Some(clamped);
            out.src = ImportanceSrc::RuleLlm;
            out.signals.push("llm-refined");
        }
        Some(_) => out.refine_note = Some("llm-invalid-value"),
        None => out.refine_note = Some("llm-unavailable"),
    }
    out
}

/// 写进 `meta` 的一小段 JSON（口径可观测，不占独立列）。
pub fn meta_patch(s: &Scored) -> String {
    let signals = s
        .signals
        .iter()
        .map(|x| format!("\"{x}\""))
        .collect::<Vec<_>>()
        .join(",");
    match (s.refined, s.refine_note) {
        (Some(r), _) => format!(
            "\"score_source\":\"rule\",\"importance_refined\":{r:.4},\"rule_signals\":[{signals}]"
        ),
        (None, Some(note)) => format!(
            "\"score_source\":\"rule\",\"refine_note\":\"{note}\",\"rule_signals\":[{signals}]"
        ),
        (None, None) => format!("\"score_source\":\"rule\",\"rule_signals\":[{signals}]"),
    }
}

/// 按分数给寿命档（③.2 `tier` 轴）。
///
/// 复用 `promote` 的准入阈值：**Promote 线以上才谈得上 durable，Keep 线以上给 session，
/// 更低给 transient**；`permanent` 只由调用方显式指定（画像/教训不参与分数晋升）。
pub fn tier_for(score: f64, kind: &str) -> &'static str {
    use crate::memory::promote::{KEEP_THRESHOLD, PROMOTE_THRESHOLD};
    if matches!(kind, "profile" | "reflection" | "lesson") {
        return "permanent";
    }
    if score >= PROMOTE_THRESHOLD {
        "durable"
    } else if score >= KEEP_THRESHOLD {
        "session"
    } else {
        "transient"
    }
}

// ── 规则判定（每条都单独可测）───────────────────────────────────────────

/// 显式记忆指令。
pub fn is_explicit_remember(text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "记住",
        "记一下",
        "别忘了",
        "以后",
        "下次",
        "我讨厌",
        "我喜欢",
        "我不喜欢",
        "请务必",
        "remember",
        "don't forget",
    ];
    let lower = text.to_lowercase();
    MARKERS.iter().any(|m| lower.contains(m))
}

/// 承诺 / 截止 / 约定。
pub fn has_commitment(text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "承诺",
        "保证",
        "说好",
        "约定",
        "必须",
        "一定",
        "截止",
        "deadline",
        "由我负责",
    ];
    let lower = text.to_lowercase();
    MARKERS.iter().any(|m| lower.contains(m))
}

/// 金额（数字+单位共现，避免把「3 个」算成金额）。
pub fn has_amount(text: &str) -> bool {
    static AMOUNT: OnceLock<Regex> = OnceLock::new();
    let amount = AMOUNT.get_or_init(|| {
        Regex::new(r"(?i)([¥$€]|人民币|美元|元|块钱?|万元|预算|报价|费用)\s*\d|\d+\s*(元|块钱?|万元|美元|dollars)")
            .expect("金额表达式必须可编译")
    });
    amount.is_match(text)
}

/// 日历日期 / 相对截止。
///
/// 「X 月 Y 日」这一支**容忍数字两侧的空格**（中文手写日期普遍留空，不容空格会让
/// 「明年 3 月 15 日」这种最典型的截止日期漏检）；`YYYY-MM-DD` 那一支仍要求分隔符，
/// 否则「2026 12000 元」这类纯数字串会被当成日期，白白给闲聊加分。
pub fn has_date(text: &str) -> bool {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let date = DATE.get_or_init(|| {
        Regex::new(r"\d{4}[-/年]\s*\d{1,2}[-/月]\s*\d{1,2}|\d{1,2}\s*月\s*\d{1,2}\s*日|下周[一二三四五六日天]|明天|后天|本周|上个月")
            .expect("日期表达式必须可编译")
    });
    date.is_match(text)
}

/// 金额或日期（聚合判据：写路径用它推 `valid_at`，打分侧已拆成两条独立信号）。
pub fn has_amount_or_date(text: &str) -> bool {
    has_amount(text) || has_date(text)
}

/// 用户纠正句式（信息量最高的一类，给 [`CORRECTION_BOOST`]）。
pub fn is_user_correction(text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "不对",
        "错了",
        "应该是",
        "我说的是",
        "纠正",
        "搞错",
        "不是这个意思",
        "改成",
        "其实是",
    ];
    MARKERS.iter().any(|m| text.contains(m))
}

/// 人名 / 项目名 / 机构名。
///
/// 用 jieba 的词性标注（`nr` 人名 / `ns` 地名 / `nt` 机构 / `nz` 其他专名），
/// 而不是自己写「两字就是人名」的猜测——后者会把「我们」「现在」也算成专名，
/// 让每条闲聊都拿到 [`ENTITY_BOOST`]，重要性分布整体抬平，门控就形同虚设。
pub fn has_named_entity(text: &str) -> bool {
    crate::memory::segment::tagged_entity_present(text)
}

// ── 抽取候选（⑥.1 的 extract 一步，零模型成本的保守版）─────────────────

/// 一条候选事实。
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub text: String,
    pub kind: &'static str,
    /// 空间/归属类的显式主题键（`key=value` 形态），供 `dedup_key` 使用。
    pub dedup_key: Option<String>,
    pub scored: Scored,
}

/// L0 门控下的抽取：整句原样留档 + 拆出「可被更新的事实」。
///
/// **不做激进的语义提炼**（调研A R3「宁存原文不乱提炼」）：
/// 只认两种确定能判对的形态——`key=value` 显式键（沿用 `governance.rs:11-16` 的口径，
/// 自由文本一律不猜主题）与「我在/我用/我们」式的第一人称事实句。
/// 其余句子原样进 `kind='session'`，交给 sleep-time 批处理再谈归纳（属 #27d）。
pub fn extract(text: &str, refiner: Option<&dyn Refiner>) -> Vec<Candidate> {
    let mut out = Vec::new();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return out;
    }
    let scored = score(trimmed, refiner);
    // 本模块头部写死的口径：**`key=value` 显式键就是一类可更新事实**，
    // 漏判它会退化成「同一条事实每次换值都新开一行」，双时态取代链根本建立不起来。
    let kind = if is_explicit_remember(trimmed)
        || is_user_correction(trimmed)
        || explicit_key(trimmed).is_some()
        || has_amount_or_date(trimmed)
        || has_commitment(trimmed)
    {
        "fact"
    } else {
        "session"
    };
    out.push(Candidate {
        text: trimmed.to_string(),
        kind,
        dedup_key: explicit_key(trimmed),
        scored,
    });
    out
}

/// 从 `key=value` / `key: value` 形态里取显式主题键（不猜自由文本）。
///
/// **只认第一个分隔符**：其后的 `:` / `：` 属于取值本身，不得改写。旧写法先把
/// 全部冒号换成 `=` 再切分，于是 `db_url=sqlite:/data/app.db` 被改成
/// `db_url=sqlite=/data/app.db`——抽取层的纪律是「逐字保留原文」（⑥.1 调研A R3），
/// 需要改写的只有显式密钥模式（那是脱敏，且发生在写入侧），而 `sqlite:` 是协议前缀、
/// 不是密钥。把冒号换掉等于让 dedup_key 与原文不一致，回读时对不上。
pub fn explicit_key(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let (idx, sep) = lower
        .char_indices()
        .find(|(_, c)| matches!(c, '=' | ':' | '：'))?;
    let (head, rest) = lower.split_at(idx);
    let tail = &rest[sep.len_utf8()..];
    let key = head.split_whitespace().next_back()?.trim();
    let value = tail.trim();
    // 键必须是短 ASCII/中文标识，且值非空；否则这更可能是一句带等号的话而不是主题键。
    if key.is_empty() || value.is_empty() || key.chars().count() > 24 {
        return None;
    }
    let acceptable = key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
        || key.chars().all(|c| !c.is_ascii_punctuation());
    if acceptable {
        Some(format!(
            "{key}={}",
            crate::memory::temporal::normalize_part(value)
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::promote::{KEEP_THRESHOLD, PROMOTE_THRESHOLD};

    struct Fixed(Option<f64>);
    impl Refiner for Fixed {
        fn refine(&self, _t: &str) -> Option<f64> {
            self.0
        }
    }

    #[test]
    fn rule_scores_follow_the_contracted_deltas() {
        let chitchat = rule_score("今天天气不错啊");
        assert!(
            !chitchat.write,
            "闲聊（{} 分）必须被 L0 门挡掉：{chitchat:?}",
            chitchat.score
        );
        let explicit = rule_score("记住：网关只监听回环地址");
        assert!(explicit.write);
        assert!(
            (explicit.score - (BASE_SCORE + EXPLICIT_BOOST)).abs() < 1e-9,
            "显式指令加分 = {EXPLICIT_BOOST}，实际 {}",
            explicit.score
        );
        let correction = rule_score("不对，应该是 8011 端口");
        assert!(correction.signals.contains(&"user-correction"));
        assert!(correction.score >= explicit.score);
        let money = rule_score("预算 12000 元，下周五截止");
        assert!(money.signals.contains(&"amount-or-date"));
        assert!(money.signals.contains(&"commitment"));
        assert!(money.score <= 1.0 + f64::EPSILON, "封顶 1.0");
    }

    #[test]
    fn score_never_exceeds_one_and_keeps_signals_auditable() {
        let everything = rule_score(
            "记住：明年 3 月 15 日截止，预算 5 万元，必须交付。不对，应该是张三负责，以后都找他",
        );
        assert!((everything.score - 1.0).abs() < 1e-9, "必须钳到 1.0");
        assert!(everything.signals.len() >= 4, "{everything:?}");
    }

    #[test]
    fn llm_refinement_is_recorded_but_never_replaces_the_rule_score() {
        let text = "记住：项目数据库用 SQLite";
        let with = score(text, Some(&Fixed(Some(0.95))));
        assert_eq!(with.src, ImportanceSrc::RuleLlm);
        assert_eq!(with.refined, Some(0.95));
        let rule = rule_score(text);
        assert!(
            (with.score - rule.score).abs() < 1e-9,
            "主分必须是规则分（未标定的模型分不得进主分）"
        );
        assert!(meta_patch(&with).contains("\"score_source\":\"rule\""));
    }

    #[test]
    fn refinement_failure_falls_back_to_rule_silently_but_visibly() {
        let text = "记住：项目数据库用 SQLite";
        let unavailable = score(text, Some(&Fixed(None)));
        assert_eq!(unavailable.src, ImportanceSrc::Rule);
        assert_eq!(unavailable.refine_note, Some("llm-unavailable"));
        assert_eq!(
            unavailable.score,
            rule_score(text).score,
            "回退必须逐位相等"
        );
        let nan = score(text, Some(&Fixed(Some(f64::NAN))));
        assert_eq!(nan.refine_note, Some("llm-invalid-value"));
        assert!(nan.refined.is_none(), "NaN 不得被当成一次成功精化");
        assert!(meta_patch(&unavailable).contains("llm-unavailable"));
    }

    #[test]
    fn tiers_map_onto_the_promote_thresholds_instead_of_new_magic() {
        assert_eq!(tier_for(PROMOTE_THRESHOLD, "fact"), "durable");
        assert_eq!(tier_for(KEEP_THRESHOLD, "fact"), "session");
        assert_eq!(tier_for(0.01, "fact"), "transient");
        // 画像/反思/教训是「高持久度记忆」，不由分数决定（调研A 机制 8）
        assert_eq!(tier_for(0.0, "profile"), "permanent");
        assert_eq!(tier_for(0.0, "lesson"), "permanent");
        assert_eq!(tier_for(0.0, "reflection"), "permanent");
    }

    #[test]
    fn entity_detection_uses_pos_tags_not_length_guesses() {
        assert!(!has_named_entity("我们现在就开始做这件事"));
        assert!(has_named_entity("张三下周负责上线网关"));
        assert!(has_named_entity("我们在用 Marguerite 这个项目"));
    }

    #[test]
    fn extract_keeps_verbatim_text_and_only_trusts_explicit_keys() {
        let c = extract("db_url=sqlite:/data/app.db 这是长期记忆测试", None);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].kind, "fact");
        assert_eq!(
            c[0].dedup_key.as_deref(),
            Some("db_url=sqlite:/data/app.db 这是长期记忆测试")
        );

        let free = extract("今天下午和产品同事聊了很久", None);
        assert_eq!(free[0].dedup_key, None, "自由文本不猜主题（防静默丢数据）");

        assert!(extract("   ", None).is_empty());
    }

    #[test]
    fn explicit_markers_and_corrections_are_recognized() {
        assert!(is_explicit_remember("以后都请用 pnpm"));
        assert!(is_explicit_remember("我讨厌自动打开浏览器"));
        assert!(!is_explicit_remember("今天吃了点东西"));
        assert!(is_user_correction("不对，应该是 SQLite 而不是 PG"));
        assert!(has_amount_or_date("2026-12-03 交付"));
        assert!(!has_amount_or_date("第三十个版本"));
        assert!(!has_commitment("随便聊聊"));
    }
}
