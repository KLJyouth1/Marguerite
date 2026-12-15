//! 意图选举（Intent Election）：把一句用户请求变成
//! 「能力需求画像 + 有排序的候选技能/工具 + 是否真的需要澄清」。
//!
//! 设计约束（实现即契约）：
//! - **纯规则、零 LLM、零时钟**：同一输入永远同一输出，便于回归与排障；
//! - 打分 = 触发词重叠 × 0.4 + 历史成功率 × 0.4 + 成本/延迟 × 0.2；
//! - 历史成功率与成本/延迟**必须由调用方注入**（[`ElectionMetrics`]），本模块不读全局台账；
//! - `needs_clarification` 只在三种情况下非空：不可逆动作 / 多个歧义目标 / 所需能力当前不可用；
//! - 默认关闭：`MARGUERITE_FEATURE_INTENT_ELECTION=1`（或 `true`）才启用；
//!   关闭时调用方**不构造事件、不改变任何行为**。
//!
//! 本模块只产出**建议**，不执行任何技能/工具，也不改写提示词。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::intent::need::{ambiguous_targets, derive_capability_need, CapabilityNeed};

/// 功能开关环境变量。默认关闭。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_INTENT_ELECTION";

/// 触发词重叠在总分中的权重。
const WEIGHT_TRIGGER: f64 = 0.4;
/// 历史成功率在总分中的权重。
const WEIGHT_HISTORY: f64 = 0.4;
/// 成本/延迟在总分中的权重。
const WEIGHT_COST: f64 = 0.2;
/// 中性历史成功率（未注入历史时的确定性默认值，不读任何全局）。
const NEUTRAL_SUCCESS_RATE: f64 = 0.5;
/// 中性相对成本（未注入成本时的确定性默认值，不读任何全局）。
const NEUTRAL_RELATIVE_COST: f64 = 0.5;

/// 开关是否启用。默认关闭；只有 `1` / `true`（忽略大小写与首尾空白）才启用。
pub fn feature_enabled() -> bool {
    enabled_from(std::env::var(FEATURE_ENV).ok().as_deref())
}

/// 开关解析的纯函数版本（供测试与调用方复用，不读环境）。
pub fn enabled_from(raw: Option<&str>) -> bool {
    raw.map(|v| {
        let trimmed = v.trim();
        trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
    })
    .unwrap_or(false)
}

/// 候选类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    /// 技能（skill）
    Skill,
    /// 工具（tool）
    Tool,
}

impl CandidateKind {
    /// 稳定字符串口径（进日志 / 观测面 / 测试断言）。
    pub fn as_str(self) -> &'static str {
        match self {
            CandidateKind::Skill => "skill",
            CandidateKind::Tool => "tool",
        }
    }
}

/// 技能描述符：选举只看名字、触发词与所需工具，不加载正文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillDescriptor {
    /// 技能名
    pub name: String,
    /// 触发词（来自技能元数据）
    pub triggers: Vec<String>,
    /// 技能声明的工具
    pub tools: Vec<String>,
}

/// 工具描述符。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolDescriptor {
    /// 工具名
    pub name: String,
    /// 触发词（由工具名与别名派生）
    pub triggers: Vec<String>,
}

/// 单个候选的历史/成本读数。**必须由调用方注入**。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidateMetrics {
    /// 历史成功率（0..=1）
    pub historical_success_rate: f64,
    /// 相对成本/延迟（0..=1，1 表示最贵最慢）
    pub relative_cost: f64,
}

impl CandidateMetrics {
    /// 中性读数：不含任何全局信息，仅让触发词重叠加权生效。
    pub const NEUTRAL: Self = Self {
        historical_success_rate: NEUTRAL_SUCCESS_RATE,
        relative_cost: NEUTRAL_RELATIVE_COST,
    };
}

/// 历史成功率与成本/延迟的注入接口。
///
/// 实现方可以是执行台账、缓存或测试夹具；本模块只按候选读取，
/// 绝不自行从磁盘/全局单例推断。
pub trait ElectionMetrics {
    /// 读取某个候选的读数。
    fn metrics_for(&self, kind: CandidateKind, name: &str) -> CandidateMetrics;
}

/// 中性实现：两项都返回常数，不读全局。
#[derive(Debug, Default, Clone, Copy)]
pub struct NeutralMetrics;

impl ElectionMetrics for NeutralMetrics {
    fn metrics_for(&self, _kind: CandidateKind, _name: &str) -> CandidateMetrics {
        CandidateMetrics::NEUTRAL
    }
}

/// 一个排序后的候选。
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// 候选名（技能名或工具名）
    pub name: String,
    /// 候选类型
    pub kind: CandidateKind,
    /// 总分（0..=1）
    pub score: f64,
    /// 人话理由（稳定顺序，进日志 / 观测面）
    pub reasons: Vec<String>,
}

/// 需要澄清的原因。只有三种，绝不扩展成「模型不确定就问」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClarifyReason {
    /// 请求包含不可逆动作
    IrreversibleAction,
    /// 请求涉及多个目标且没有消歧标记
    AmbiguousTargets,
    /// 请求所需能力当前不可用
    CapabilityUnavailable,
}

impl ClarifyReason {
    /// 稳定字符串口径。
    pub fn as_str(self) -> &'static str {
        match self {
            ClarifyReason::IrreversibleAction => "irreversible_action",
            ClarifyReason::AmbiguousTargets => "ambiguous_targets",
            ClarifyReason::CapabilityUnavailable => "capability_unavailable",
        }
    }
}

/// 选举结果。
#[derive(Debug, Clone, PartialEq)]
pub struct ElectionResult {
    /// 能力需求画像
    pub need: CapabilityNeed,
    /// 排序后的候选（按分数降序、名字升序稳定排序）
    pub candidates: Vec<Candidate>,
    /// 需要澄清的原因；`None` 表示不需要打断用户
    pub needs_clarification: Option<ClarifyReason>,
}

/// 工具名 → 触发词别名（只补中文常见说法；英文由名字分词覆盖）。
fn tool_alias_triggers(name: &str) -> &'static [&'static str] {
    match name {
        "read_file" => &["读取文件", "读文件", "查看文件"],
        "write_file" | "append_file" => &["写入文件", "写文件", "保存文件"],
        "edit_file" | "str_replace_editor" => &["编辑文件", "修改文件", "改文件"],
        "apply_patch" => &["打补丁", "应用补丁"],
        "shell_exec" | "code_exec" => &["终端", "命令行", "执行命令"],
        "web_search" => &["搜索", "联网搜索", "查一下"],
        "web_fetch" | "http_request" => &["抓取网页", "下载网页", "请求接口"],
        "browser" => &["浏览器", "打开网页", "网页操作"],
        "computer_use" => &["桌面操作", "截图", "看屏幕"],
        "use_skill" => &["技能"],
        _ => &[],
    }
}

/// 由工具名派生描述符：名字本身 + 下划线/连字符分词 + 中文别名，去重后稳定排序。
pub fn tool_descriptor(name: &str) -> ToolDescriptor {
    let mut triggers: Vec<String> = Vec::new();
    let lowered_name = name.to_lowercase();
    triggers.push(lowered_name.clone());
    for token in name.split(['_', '-', '.']) {
        let token = token.to_lowercase();
        if !token.is_empty() && token != lowered_name {
            triggers.push(token);
        }
    }
    for alias in tool_alias_triggers(name) {
        triggers.push((*alias).to_string());
    }
    triggers.sort();
    triggers.dedup();
    ToolDescriptor {
        name: name.to_string(),
        triggers,
    }
}

/// 批量派生工具描述符（保持输入顺序）。
pub fn tool_descriptors(names: &[&str]) -> Vec<ToolDescriptor> {
    names.iter().map(|name| tool_descriptor(name)).collect()
}

fn trigger_overlap(lowered_request: &str, triggers: &[String]) -> (usize, usize) {
    let total = triggers.len();
    if total == 0 {
        return (0, 0);
    }
    let matched = triggers
        .iter()
        .filter(|trigger| {
            let trigger = trigger.trim().to_lowercase();
            !trigger.is_empty() && lowered_request.contains(&trigger)
        })
        .count();
    (matched, total)
}

fn score_candidate(
    lowered_request: &str,
    name: &str,
    kind: CandidateKind,
    triggers: &[String],
    metrics: &dyn ElectionMetrics,
) -> Option<Candidate> {
    let (matched, total) = trigger_overlap(lowered_request, triggers);
    if matched == 0 {
        return None;
    }
    let overlap = matched as f64 / total as f64;
    let reading = metrics.metrics_for(kind, name);
    let success = reading.historical_success_rate.clamp(0.0, 1.0);
    let cost_score = (1.0 - reading.relative_cost).clamp(0.0, 1.0);
    let score = overlap * WEIGHT_TRIGGER + success * WEIGHT_HISTORY + cost_score * WEIGHT_COST;
    let reasons = vec![
        format!("触发词 {matched}/{total}"),
        format!("历史成功率 {success:.2}"),
        format!("成本分 {cost_score:.2}"),
    ];
    Some(Candidate {
        name: name.to_string(),
        kind,
        score,
        reasons,
    })
}

fn capability_haystack(skills: &[SkillDescriptor], tools: &[ToolDescriptor]) -> Vec<String> {
    let mut haystack: Vec<String> = Vec::new();
    for skill in skills {
        haystack.push(skill.name.to_lowercase());
        haystack.extend(skill.triggers.iter().map(|t| t.to_lowercase()));
        haystack.extend(skill.tools.iter().map(|t| t.to_lowercase()));
    }
    for tool in tools {
        haystack.push(tool.name.to_lowercase());
        haystack.extend(tool.triggers.iter().map(|t| t.to_lowercase()));
    }
    haystack
}

fn covers(haystack: &[String], tokens: &[&str]) -> bool {
    haystack
        .iter()
        .any(|entry| tokens.iter().any(|token| entry.contains(token)))
}

fn capability_covered(need: &CapabilityNeed, haystack: &[String]) -> bool {
    let image_ok = !need.needs_image_input
        || covers(
            haystack,
            &["ocr", "image", "screenshot", "vision", "computer_use"],
        );
    let file_ok = !need.needs_file_write
        || covers(
            haystack,
            &[
                "write_file",
                "append_file",
                "edit_file",
                "apply_patch",
                "str_replace_editor",
            ],
        );
    let shell_ok = !need.needs_shell
        || covers(
            haystack,
            &[
                "shell_exec",
                "code_exec",
                "terminal",
                "shell",
                "bash",
                "powershell",
            ],
        );
    let network_ok = !need.needs_network
        || covers(
            haystack,
            &[
                "web_search",
                "web_fetch",
                "http_request",
                "browser",
                "web_research",
                "http",
            ],
        );
    let three_d_ok =
        !need.needs_3d || covers(haystack, &["3d", "blender", "gltf", "glb", "mesh", "three"]);
    let audio_video_ok = !need.needs_audio_video
        || covers(
            haystack,
            &[
                "transcribe",
                "audio",
                "video",
                "speech",
                "tts",
                "asr",
                "字幕",
            ],
        );
    image_ok && file_ok && shell_ok && network_ok && three_d_ok && audio_video_ok
}

fn election_with(
    request: &str,
    available_skills: &[SkillDescriptor],
    available_tools: &[ToolDescriptor],
    metrics: &dyn ElectionMetrics,
) -> ElectionResult {
    let lowered_request = request.trim().to_lowercase();
    let need = derive_capability_need(request);
    let mut candidates: Vec<Candidate> = Vec::new();
    for skill in available_skills {
        if let Some(candidate) = score_candidate(
            &lowered_request,
            &skill.name,
            CandidateKind::Skill,
            &skill.triggers,
            metrics,
        ) {
            candidates.push(candidate);
        }
    }
    for tool in available_tools {
        if let Some(candidate) = score_candidate(
            &lowered_request,
            &tool.name,
            CandidateKind::Tool,
            &tool.triggers,
            metrics,
        ) {
            candidates.push(candidate);
        }
    }
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.kind.cmp(&b.kind))
    });

    let haystack = capability_haystack(available_skills, available_tools);
    let needs_clarification = if need.irreversible_action {
        Some(ClarifyReason::IrreversibleAction)
    } else if ambiguous_targets(request) {
        Some(ClarifyReason::AmbiguousTargets)
    } else if !capability_covered(&need, &haystack) {
        Some(ClarifyReason::CapabilityUnavailable)
    } else {
        None
    };

    ElectionResult {
        need,
        candidates,
        needs_clarification,
    }
}

/// 意图选举（入口）：使用**中性**历史/成本读数，不读任何全局。
///
/// 需要注入真实历史成功率与成本时调用 [`elect_with_metrics`]。
pub fn elect(
    request: &str,
    available_skills: &[SkillDescriptor],
    available_tools: &[ToolDescriptor],
) -> ElectionResult {
    elect_with_metrics(request, available_skills, available_tools, &NeutralMetrics)
}

/// 意图选举（可注入历史/成本读数）。
pub fn elect_with_metrics(
    request: &str,
    available_skills: &[SkillDescriptor],
    available_tools: &[ToolDescriptor],
    metrics: &dyn ElectionMetrics,
) -> ElectionResult {
    election_with(request, available_skills, available_tools, metrics)
}

/// 选举事件的稳定载荷（`kind = "election"`）。
pub fn election_event_payload(result: &ElectionResult) -> Value {
    let candidates: Vec<Value> = result
        .candidates
        .iter()
        .map(|candidate| {
            json!({
                "name": candidate.name,
                "kind": candidate.kind.as_str(),
                "score": candidate.score,
                "reasons": candidate.reasons,
            })
        })
        .collect();
    json!({
        "kind": "election",
        "need": result.need,
        "candidates": candidates,
        "needs_clarification": result.needs_clarification.map(ClarifyReason::as_str),
    })
}

/// 仅在开关启用时返回事件载荷；关闭时返回 `None`（不产生任何事件）。
pub fn event_if_enabled(enabled: bool, result: &ElectionResult) -> Option<Value> {
    enabled.then(|| election_event_payload(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str, triggers: &[&str]) -> SkillDescriptor {
        SkillDescriptor {
            name: name.to_string(),
            triggers: triggers.iter().map(|t| t.to_string()).collect(),
            tools: Vec::new(),
        }
    }

    fn tools(names: &[&str]) -> Vec<ToolDescriptor> {
        tool_descriptors(names)
    }

    #[test]
    fn test_deterministic_same_input_same_output() {
        let skills = vec![
            skill("weekly_report", &["周报", "报告"]),
            skill("web_research", &["调研", "搜索"]),
        ];
        let available_tools = tools(&["read_file", "web_search", "shell_exec"]);
        let first = elect("帮我写一份周报", &skills, &available_tools);
        let second = elect("帮我写一份周报", &skills, &available_tools);
        assert_eq!(first, second, "同一输入必须得到逐字段相同的选举结果");
    }

    #[test]
    fn test_elects_skill_by_trigger_words() {
        let skills = vec![
            skill("weekly_report", &["周报", "周报生成", "报告"]),
            skill("web_research", &["调研", "搜索"]),
        ];
        let result = elect("帮我写一份周报", &skills, &tools(&["read_file"]));
        assert_eq!(result.candidates.len(), 1, "只有命中触发词的技能进入候选");
        assert_eq!(result.candidates[0].name, "weekly_report");
        assert_eq!(result.candidates[0].kind, CandidateKind::Skill);
        assert!(result.candidates[0].score > 0.0);
        assert!(!result.candidates[0].reasons.is_empty());
        assert_eq!(result.needs_clarification, None);
    }

    #[test]
    fn test_irreversible_request_needs_clarification() {
        let result = elect(
            "永久删除 data 目录",
            &[skill("cleanup", &["删除", "清理"])],
            &tools(&["shell_exec"]),
        );
        assert!(result.need.irreversible_action);
        assert_eq!(
            result.needs_clarification,
            Some(ClarifyReason::IrreversibleAction)
        );
    }

    #[test]
    fn test_ambiguous_three_file_request_needs_clarification() {
        let result = elect(
            "update a.rs or b.py or c.rs",
            &[skill("editor", &["update", "修改"])],
            &tools(&["write_file"]),
        );
        assert_eq!(
            result.needs_clarification,
            Some(ClarifyReason::AmbiguousTargets)
        );
    }

    #[test]
    fn test_capability_unavailable_needs_clarification() {
        let result = elect(
            "帮我做三维建模并渲染",
            &[skill("writer", &["周报"])],
            &tools(&["read_file", "write_file"]),
        );
        assert!(result.need.needs_3d);
        assert_eq!(
            result.needs_clarification,
            Some(ClarifyReason::CapabilityUnavailable)
        );
    }

    #[test]
    fn test_no_clarification_when_capability_available() {
        let result = elect(
            "把结果写入 report.md",
            &[skill("file_writer", &["写入", "报告"])],
            &tools(&["write_file"]),
        );
        assert_eq!(result.needs_clarification, None);
    }

    #[test]
    fn test_switch_off_emits_no_event() {
        assert!(!enabled_from(None));
        assert!(!enabled_from(Some("")));
        assert!(!enabled_from(Some("0")));
        assert!(!enabled_from(Some("false")));
        assert!(enabled_from(Some("1")));
        assert!(enabled_from(Some(" TRUE ")));

        let result = elect("帮我写一份周报", &[skill("weekly_report", &["周报"])], &[]);
        assert_eq!(
            event_if_enabled(false, &result),
            None,
            "开关关闭时不得产生任何选举事件"
        );
        let payload = event_if_enabled(true, &result).expect("开关启用时必须给出载荷");
        assert_eq!(payload["kind"], json!("election"));
        assert_eq!(payload["candidates"][0]["name"], json!("weekly_report"));
    }

    #[test]
    fn test_injected_metrics_change_ranking() {
        struct FixedSuccess;
        impl ElectionMetrics for FixedSuccess {
            fn metrics_for(&self, _kind: CandidateKind, name: &str) -> CandidateMetrics {
                CandidateMetrics {
                    historical_success_rate: if name == "proven" { 1.0 } else { 0.0 },
                    relative_cost: 0.5,
                }
            }
        }
        let skills = vec![skill("proven", &["周报"]), skill("unproven", &["周报"])];
        let neutral = elect("写周报", &skills, &[]);
        assert_eq!(
            neutral.candidates[0].name, "proven",
            "同分时按名字升序稳定排序"
        );
        let injected = elect_with_metrics("写周报", &skills, &[], &FixedSuccess);
        assert_eq!(injected.candidates[0].name, "proven");
        assert!(
            injected.candidates[0].score > injected.candidates[1].score,
            "注入的历史成功率必须改变排序"
        );
    }
}
