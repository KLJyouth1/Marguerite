//! L1→L2 会话投影：把**会话事实**投影成长期记忆候选（P0·新增模块，默认关闭）。
//!
//! # 在记忆全景图里的位置
//!
//! L1 是「本会话逐字消息」（`context::session` / `sessions` 表），L2 是「跨会话可复用的
//! 稳定记忆」。两者之间原本没有显式规则：`memory::writeback` 只在**显式要求记住**或
//! 文本够长时写一条事实，`short_term` 只存会话摘要。于是「用户说过三次喜欢深色主题」
//! 仍然只能靠向量碰运气，而不是形成一条画像。
//!
//! 本模块补的就是这条**投影规则**：从 L1 用户消息里抽取候选，分成三类（LeanMem 的
//! `profile / event / record` 三分），给出重要度、置信度、来源消息下标与可审计理由；
//! 交给 `memory::promote::decide` / `memory::writeback` 决定是否落盘。
//!
//! # 外部依据（2026-11-02 扫描）
//!
//! - LeanMem（arXiv 2608.03463）：按「可压缩性 / 时间动态性 / 保真要求」把记忆拆成
//!   profile / event / record 三类，维护时只更新事件类，推理时按 query 选类型；
//! - Memobase：buffer 批量 flush → 整批摘要 → 抽主题 → 合并，控制写放大；
//! - supermemory：`static`（稳定画像）/ `dynamic`（近期上下文）/ `buckets`（主题轴）；
//! - MemOS：L1 traces → L2 policies 的技能结晶。
//!
//! # 边界（诚实标注）
//!
//! - **纯规则、零 LLM、零新依赖、不读时钟**：`at` 由调用方传入；
//! - **只投影 user 角色**：assistant 的自述与总结不得变成用户画像（那是记忆污染的高发区）；
//! - **不做事实抽取的语义理解**：只认显式线索与具体标记（数字/路径/URL/配置项），
//!   拿不准就**不投影**——宁缺毋滥；
//! - **尚未接线**：本模块只产出候选，运行时不参与任何决策，因此**不提供开关**
//!   （不存在「设了环境变量就会改变行为」的假承诺）。接入记忆写入链路时再补开关与门禁；
//! - 本模块只产出候选，不落盘；落盘仍走既有 `memory::writeback` 的闸门。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::memory::promote::Entry;
use crate::memory::tiered::MemoryTierVariant;

/// 单条候选正文的最大字符数（投影不是原文搬运）。
pub const MAX_TEXT_CHARS: usize = 400;
/// 候选 key 的最大字符数。
pub const MAX_KEY_CHARS: usize = 200;
/// 太短的消息没有投影价值（「好的」「继续」）。
const MIN_TEXT_CHARS: usize = 8;

/// 长期记忆的类型（LeanMem 三分）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    /// 稳定画像：偏好、身份、长期约定。可压缩性最高，时间动态性最低。
    Profile,
    /// 事件/情节：某天发生了什么。时间动态性最高，必须带时间。
    Event,
    /// 有源记录：决策、路径、数字、可核对事实。保真要求最高，不轻易压缩。
    Record,
}

impl MemoryKind {
    /// 稳定字符串口径（进日志 / 观测面 / 测试断言）。
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryKind::Profile => "profile",
            MemoryKind::Event => "event",
            MemoryKind::Record => "record",
        }
    }
}

/// 投影输入：一条会话消息（L1）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionInput {
    /// 角色（`user` / `assistant` / `tool` / `system`）。
    pub role: String,
    /// 正文。
    pub text: String,
    /// 消息时刻（unix 秒，由调用方传入）。
    pub at: i64,
}

impl ProjectionInput {
    /// 用户消息。
    pub fn user(text: impl Into<String>, at: i64) -> Self {
        Self {
            role: "user".to_string(),
            text: text.into(),
            at,
        }
    }

    /// 非用户消息（会被投影忽略，保留构造器便于测试与调用方统一建模）。
    pub fn other(role: impl Into<String>, text: impl Into<String>, at: i64) -> Self {
        Self {
            role: role.into(),
            text: text.into(),
            at,
        }
    }
}

/// 一条投影候选。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectionCandidate {
    /// 记忆类型。
    pub kind: MemoryKind,
    /// 去重/落盘键：`kind::归一化正文`。
    pub key: String,
    /// 候选正文（已按 [`MAX_TEXT_CHARS`] 截断）。
    pub text: String,
    /// 建议重要度（交给 `promote::decide`）。
    pub importance: f64,
    /// 抽取置信度（规则命中强度，不是「事实为真」的概率）。
    pub confidence: f64,
    /// 来源消息在输入切片中的下标（可回溯到原话）。
    pub source_index: usize,
    /// 是否来自显式「记住/以后」线索（决定 `promote::EXPLICIT_BOOST`）。
    pub explicit: bool,
    /// 可审计理由（人话，进日志）。
    pub reason: String,
}

/// 单条消息的分类结论（内部用）。
struct Classification {
    kind: MemoryKind,
    importance: f64,
    confidence: f64,
    explicit: bool,
    reason: &'static str,
}

fn contains_any(lowered: &str, cues: &[&str]) -> bool {
    cues.iter().any(|cue| lowered.contains(cue))
}

/// 显式记忆线索（偏好/长期约定）。
fn profile_cues() -> &'static [&'static str] {
    &[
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
        "别再",
        "remember",
        "always",
        "never",
        "prefer",
        "from now on",
    ]
}

/// 纠正线索。
fn correction_cues() -> &'static [&'static str] {
    &[
        "纠正",
        "更正",
        "说错了",
        "记错了",
        "搞错了",
        "其实不是",
        "correct that",
        "that's wrong",
        "i was wrong",
    ]
}

/// 决策线索。
fn decision_cues() -> &'static [&'static str] {
    &[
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
    ]
}

/// 事件线索（时间或「已发生」动词）。
fn event_cues() -> &'static [&'static str] {
    &[
        "今天",
        "昨天",
        "前天",
        "上周",
        "本周",
        "上个月",
        "会议",
        "发布",
        "上线",
        "已部署",
        "已完成",
        "meeting",
        "released",
        "deployed",
        "shipped",
        "yesterday",
        "today",
    ]
}

/// 有源记录的线索（默认值/位置/版本/路径这类需要保真的内容）。
fn record_cues() -> &'static [&'static str] {
    &[
        "默认",
        "位于",
        "存放在",
        "端口",
        "版本",
        "路径",
        "地址",
        "配置项",
        "default",
        "located",
        "port",
        "version",
        "path",
    ]
}

/// 纯寒暄/确认，不投影。
fn is_smalltalk(lowered: &str) -> bool {
    matches!(
        lowered.trim(),
        "好" | "好的" | "可以" | "行" | "继续" | "谢谢" | "ok" | "okay" | "yes" | "no" | "thanks"
    )
}

/// 问句不投影（问句是「想要什么」，不是「已知什么」）。
fn looks_like_question(text: &str) -> bool {
    let t = text.trim();
    if t.ends_with('?') || t.ends_with('？') {
        return true;
    }
    const QUESTION_PREFIXES: &[&str] = &[
        "怎么",
        "如何",
        "为什么",
        "什么",
        "哪",
        "是否",
        "能不能",
        "可不可以",
        "how ",
        "what ",
        "why ",
        "which ",
        "can ",
        "could ",
    ];
    QUESTION_PREFIXES
        .iter()
        .any(|p| t.to_lowercase().starts_with(p))
}

/// 具体标记：数字、路径/URL、`key=value`、反引号、常见文件名。
fn has_concrete_marker(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        || text.contains('/')
        || text.contains('\\')
        || text.contains('=')
        || text.contains('`')
        || text.contains("http")
        || [".rs", ".md", ".sh", ".py", ".json", ".yaml", ".toml"]
            .iter()
            .any(|ext| text.contains(ext))
}

/// 分类单条用户消息；`None` 表示不值得投影。
fn classify(text: &str) -> Option<Classification> {
    let trimmed = text.trim();
    if trimmed.chars().count() < MIN_TEXT_CHARS
        || is_smalltalk(trimmed)
        || looks_like_question(trimmed)
    {
        return None;
    }
    let lowered = trimmed.to_lowercase();

    if contains_any(&lowered, correction_cues())
        || (lowered.contains("不是") && lowered.contains("而是"))
    {
        return Some(Classification {
            kind: MemoryKind::Record,
            importance: 0.90,
            confidence: 0.95,
            explicit: false,
            reason: "correction-cue: 用户明确纠正旧结论，必须覆盖",
        });
    }
    if contains_any(&lowered, profile_cues()) {
        return Some(Classification {
            kind: MemoryKind::Profile,
            importance: 0.82,
            confidence: 0.95,
            explicit: true,
            reason: "profile-cue: 显式偏好/长期约定",
        });
    }
    if contains_any(&lowered, decision_cues()) {
        return Some(Classification {
            kind: MemoryKind::Record,
            importance: 0.76,
            confidence: 0.85,
            explicit: false,
            reason: "decision-cue: 方案/选型已定，需要保真记录",
        });
    }
    if contains_any(&lowered, event_cues()) {
        return Some(Classification {
            kind: MemoryKind::Event,
            importance: 0.55,
            confidence: 0.70,
            explicit: false,
            reason: "event-cue: 带时间/已发生动词的情节",
        });
    }
    if contains_any(&lowered, record_cues()) || has_concrete_marker(trimmed) {
        return Some(Classification {
            kind: MemoryKind::Record,
            importance: 0.62,
            confidence: 0.65,
            explicit: false,
            reason: "record-cue: 含默认值/路径/数字等保真内容",
        });
    }
    None
}

/// 按字符数截断（不切裂 UTF-8）。
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

/// 键用的归一化：去首尾、合并重复空白、转小写。
fn normalize_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// 投影一批会话消息。只处理 `role == "user"`，顺序稳定，重复消息按 key 合并。
pub fn project(inputs: &[ProjectionInput]) -> Vec<ProjectionCandidate> {
    let mut candidates = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        if !input.role.eq_ignore_ascii_case("user") {
            continue;
        }
        let Some(c) = classify(&input.text) else {
            continue;
        };
        let text = truncate_chars(input.text.trim(), MAX_TEXT_CHARS);
        let key = format!(
            "{}::{}",
            c.kind.as_str(),
            truncate_chars(&normalize_text(&text), MAX_KEY_CHARS)
        );
        candidates.push(ProjectionCandidate {
            kind: c.kind,
            key,
            text,
            importance: c.importance.clamp(0.0, 1.0),
            confidence: c.confidence.clamp(0.0, 1.0),
            source_index: index,
            explicit: c.explicit,
            reason: c.reason.to_string(),
        });
    }
    merge(candidates)
}

/// 按 key 去重：保留「更重要 → 更可信 → 更早来源」的那条。
pub fn merge(candidates: Vec<ProjectionCandidate>) -> Vec<ProjectionCandidate> {
    let mut map: BTreeMap<String, ProjectionCandidate> = BTreeMap::new();
    for candidate in candidates {
        match map.get(&candidate.key) {
            Some(existing) if !is_stronger(&candidate, existing) => {}
            _ => {
                map.insert(candidate.key.clone(), candidate);
            }
        }
    }
    map.into_values().collect()
}

/// `a` 是否强于 `b`：重要度 → 置信度 → 来源下标（更早者优先）。
fn is_stronger(a: &ProjectionCandidate, b: &ProjectionCandidate) -> bool {
    let ia = a.importance.clamp(0.0, 1.0);
    let ib = b.importance.clamp(0.0, 1.0);
    if (ia - ib).abs() > f64::EPSILON {
        return ia > ib;
    }
    let ca = a.confidence.clamp(0.0, 1.0);
    let cb = b.confidence.clamp(0.0, 1.0);
    if (ca - cb).abs() > f64::EPSILON {
        return ca > cb;
    }
    a.source_index < b.source_index
}

/// 转成写回闸门的输入（可直接交给 `memory::writeback` / `promote::decide`）。
pub fn to_entry(candidate: &ProjectionCandidate, at: i64) -> Entry {
    Entry {
        key: Some(candidate.key.clone()),
        text: candidate.text.clone(),
        importance: candidate.importance.clamp(0.0, 1.0),
        last_hit: at,
        explicit: candidate.explicit,
        at,
        tier: MemoryTierVariant::LongTerm,
    }
}

/// 便捷入口：只要用户消息文本（`at` 统一给同一个时刻）。
pub fn project_texts(texts: &[&str], at: i64) -> Vec<ProjectionCandidate> {
    let inputs: Vec<ProjectionInput> = texts
        .iter()
        .map(|t| ProjectionInput::user(*t, at))
        .collect();
    project(&inputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::promote;

    fn user(text: &str, index_at: i64) -> ProjectionInput {
        ProjectionInput::user(text, index_at)
    }

    #[test]
    fn explicit_preference_becomes_profile() {
        let out = project(&[user("以后都用中文回复我，别再用英文了", 100)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, MemoryKind::Profile);
        assert!(out[0].explicit);
        assert!(out[0].importance >= 0.80, "{:?}", out[0]);
        assert!(out[0].reason.contains("profile-cue"));
    }

    #[test]
    fn explicit_remember_with_path_becomes_profile_and_carries_evidence_text() {
        let out = project(&[user("记住：发布前必须跑 scripts/verify.sh 全量门禁", 100)]);
        let c = &out[0];
        assert_eq!(c.kind, MemoryKind::Profile);
        assert!(c.text.contains("verify.sh"));
        assert_eq!(c.source_index, 0);
    }

    #[test]
    fn correction_becomes_record_with_highest_priority() {
        let out = project(&[user("纠正一下，不是 SQLite，而是 Postgres", 100)]);
        assert_eq!(out[0].kind, MemoryKind::Record);
        assert!(out[0].confidence >= 0.9);
    }

    #[test]
    fn decision_becomes_record() {
        let out = project(&[user("就采用 SQLite 作为默认存储，方案定下来了", 100)]);
        assert_eq!(out[0].kind, MemoryKind::Record);
        assert!(out[0].reason.contains("decision-cue"));
    }

    #[test]
    fn event_with_time_becomes_event() {
        let out = project(&[user("今天把 0.2.20 版本发布上线了", 100)]);
        assert_eq!(out[0].kind, MemoryKind::Event);
        assert!(out[0].importance < 0.7, "事件类不应压过画像/决策");
    }

    #[test]
    fn question_is_not_projected() {
        let out = project(&[user("上次那个部署方案为什么失败？", 100)]);
        assert!(out.is_empty(), "问句是需求不是已知事实: {out:?}");
    }

    #[test]
    fn short_and_smalltalk_are_not_projected() {
        for text in ["好的", "继续", "ok", "谢谢"] {
            assert!(project(&[user(text, 100)]).is_empty(), "{text}");
        }
    }

    #[test]
    fn assistant_messages_are_ignored() {
        let out = project(&[
            ProjectionInput::other("assistant", "记住：以后都用英文回复", 100),
            user("以后都用中文回复", 101),
        ]);
        assert_eq!(out.len(), 1, "assistant 自述不得变成用户画像: {out:?}");
        assert_eq!(out[0].source_index, 1);
    }

    #[test]
    fn duplicate_messages_merge_to_one_candidate() {
        let out = project(&[
            user("以后都用中文回复我", 100),
            user("以后都用中文回复我", 200),
        ]);
        assert_eq!(out.len(), 1, "同 key 只能留一条: {out:?}");
        assert_eq!(out[0].source_index, 0, "同分时保留更早来源");
    }

    #[test]
    fn stronger_candidate_replaces_weaker_on_same_key() {
        let weaker = ProjectionCandidate {
            kind: MemoryKind::Record,
            key: "record::x".to_string(),
            text: "x".to_string(),
            importance: 0.4,
            confidence: 0.5,
            source_index: 0,
            explicit: false,
            reason: "weak".to_string(),
        };
        let stronger = ProjectionCandidate {
            importance: 0.9,
            confidence: 0.9,
            source_index: 1,
            reason: "strong".to_string(),
            ..weaker.clone()
        };
        let merged = merge(vec![weaker, stronger]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].importance, 0.9);
    }

    #[test]
    fn to_entry_passes_keep_gate_and_uses_long_term_tier() {
        let c = project(&[user("记住：以后都用中文回复我", 100)])
            .into_iter()
            .next()
            .expect("应有候选");
        let entry = to_entry(&c, 100);
        assert_eq!(entry.tier, MemoryTierVariant::LongTerm);
        assert!(entry.explicit);
        assert!(promote::gate_score(&entry) >= promote::KEEP_THRESHOLD);
    }

    #[test]
    fn projection_is_deterministic() {
        let inputs = vec![
            user("以后都用中文回复", 100),
            user("就采用 SQLite 作为默认存储", 101),
            ProjectionInput::other("assistant", "好的，我记住了", 102),
        ];
        let first = project(&inputs);
        for _ in 0..30 {
            assert_eq!(project(&inputs), first);
        }
    }

    #[test]
    fn long_text_is_truncated_without_splitting_utf8() {
        let text = format!("记住：{}", "中".repeat(500));
        let out = project(&[user(&text, 100)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text.chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn generic_sentence_without_cues_is_not_projected() {
        let out = project(&[user("这个模块看起来还行，我们再看看别的", 100)]);
        assert!(out.is_empty(), "无线索不得硬造记忆: {out:?}");
    }
}
