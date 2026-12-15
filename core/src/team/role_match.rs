//! 智能建群两级匹配：确定性打分 →（仅低置信度才）一次 LLM 验证 → 仍低则退化单 agent。
//!
//! # 两级
//!
//! 1. **确定性匹配**（默认走这条）：对角色目录的**名字 / 描述 / 关键词 / 工具域**做可复现
//!    打分。分词是确定性的（ASCII 词 + CJK 双字），打分是整数运算，排序按
//!    「分数降序、id 升序」，因此同输入必然同输出，可逐字节单测。
//! 2. **LLM 验证**：**只有**置信度低于阈值时才允许，且**至多一次调用**、**至多
//!    [`LLM_VERIFY_MAX_TOKENS`] token**。超预算的裁决一律不采用。
//!
//! # 退化
//!
//! 置信度仍然低于阈值（或 LLM 验证没通过 / 没给够角色）⇒ [`MatchOutcome::DegradedSolo`]，
//! **不返回可用于建群的角色集合**，由调用方退回单 agent，不许硬凑群。
//!
//! # 诚实边界
//!
//! - 打分口径是关键词命中覆盖率，不是语义向量：它可复现、可单测，但**不理解同义改写**。
//!   这正是「低置信度才允许一次 LLM 验证」存在的原因。
//! - 本模块不直接打模型：`RoleMatchVerifier` 是调用方注入的挂点。
//!   `gateway::group::create_with_llm` 已在低置信度且模型已配置时注入一次真实
//!   模型裁决；同步 `gateway::group::create` 与离线单测不注入，因此这些路径的
//!   响应仍如实写 `llmCalls: 0`。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::group::{GroupRole, GroupRoleKind};

/// 默认置信度阈值（万分比）。
pub const DEFAULT_CONFIDENCE_THRESHOLD_BP: u32 = 6_000;
/// 角色入选的最低分（万分比）。
pub const DEFAULT_MIN_SCORE_BP: u32 = 1_500;
/// 默认最多成员数。
pub const DEFAULT_MAX_MEMBERS: usize = 4;
/// LLM 验证最多调用次数。
pub const LLM_VERIFY_MAX_CALLS: u32 = 1;
/// LLM 验证单次 token 上限。
pub const LLM_VERIFY_MAX_TOKENS: u64 = 2_000;
/// 只选中一个角色时置信度被压到的天花板（单角色不构成群，必低于默认阈值）。
pub const SOLO_CONFIDENCE_CEILING_BP: u32 = 4_000;

/// 角色目录里的一条候选角色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleSpec {
    /// 稳定 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 描述（参与打分）。
    pub description: String,
    /// 角色种类。
    pub kind: GroupRoleKind,
    /// 声明的模型族。
    pub model_family: String,
    /// 冻结的 system prompt。
    pub system_prompt: String,
    /// 工具域。
    pub tool_domains: Vec<String>,
    /// 关键词（权重最高）。
    pub keywords: Vec<String>,
}

impl RoleSpec {
    /// 构造候选角色。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        kind: GroupRoleKind,
        model_family: impl Into<String>,
        system_prompt: impl Into<String>,
        tool_domains: Vec<String>,
        keywords: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            kind,
            model_family: model_family.into(),
            system_prompt: system_prompt.into(),
            tool_domains,
            keywords,
        }
    }

    /// 转成群内角色（提示词与工具域原样带过去）。
    pub fn to_role(&self) -> GroupRole {
        GroupRole::new(
            self.id.clone(),
            self.name.clone(),
            self.kind,
            self.model_family.clone(),
            self.system_prompt.clone(),
            self.tool_domains.clone(),
        )
    }

    fn name_tokens(&self) -> BTreeSet<String> {
        tokenize(&self.name)
    }

    fn description_tokens(&self) -> BTreeSet<String> {
        tokenize(&self.description)
    }

    fn keyword_tokens(&self) -> BTreeSet<String> {
        tokenize(&self.keywords.join(" "))
    }

    fn tool_tokens(&self) -> BTreeSet<String> {
        tokenize(&self.tool_domains.join(" "))
    }

    /// 该角色参与覆盖判定的全部 token。
    pub fn all_tokens(&self) -> BTreeSet<String> {
        let mut out = self.name_tokens();
        out.extend(self.description_tokens());
        out.extend(self.keyword_tokens());
        out.extend(self.tool_tokens());
        out
    }
}

/// 一个角色的确定性打分。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleScore {
    /// 角色 id。
    pub id: String,
    /// 总分（万分比）。
    pub score_bp: u32,
    /// 名字命中数。
    pub name_hits: u32,
    /// 描述命中数。
    pub description_hits: u32,
    /// 关键词命中数。
    pub keyword_hits: u32,
    /// 工具域命中数。
    pub tool_hits: u32,
}

/// LLM 验证的裁决。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmVerdict {
    /// 是否认为该目标值得建群。
    pub accepted: bool,
    /// LLM 给出的置信度（万分比）。
    pub confidence_bp: u32,
    /// LLM 选中的角色 id。
    pub chosen_ids: Vec<String>,
    /// 本次调用消耗的 token（用于预算判定）。
    pub tokens_used: u64,
    /// 可读理由。
    pub reason: String,
}

/// LLM 验证挂点（本模块不实现真实调用）。
pub trait RoleMatchVerifier {
    /// 做一次验证调用。
    fn verify(&mut self, goal: &str, candidates: &[RoleScore]) -> Result<LlmVerdict, String>;
}

/// 匹配走到的层级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchLevel {
    /// 只走了确定性打分。
    Deterministic,
    /// 确定性置信度不足，由一次 LLM 验证补足。
    LlmVerified,
}

/// 一次匹配的可审计读数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchReport {
    /// 全部候选打分（分数降序、id 升序）。
    pub scores: Vec<RoleScore>,
    /// 入选角色的目标覆盖率（万分比）。
    pub coverage_bp: u32,
    /// 第一名对第二名的领先幅度（万分比）。
    pub margin_bp: u32,
    /// 最终置信度（万分比）。
    pub confidence_bp: u32,
    /// 生效阈值（万分比）。
    pub threshold_bp: u32,
    /// 匹配层级。
    pub level: MatchLevel,
    /// 已发生的 LLM 验证调用次数。
    pub llm_calls: u32,
    /// 已发生的 LLM 验证 token。
    pub llm_tokens: u64,
    /// 稳定理由码。
    pub reason_code: String,
    /// 可读理由。
    pub reason: String,
}

/// 匹配结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchOutcome {
    /// 置信度达标，可以建群。
    Matched {
        /// 入选角色（至少两个）。
        roles: Vec<RoleSpec>,
        /// 读数。
        report: MatchReport,
    },
    /// 置信度不足：退化为单 agent，**不得**用这里的读数硬凑群。
    DegradedSolo {
        /// 建议的单 agent 角色（目录为空时为 `None`）。
        role: Option<RoleSpec>,
        /// 读数。
        report: MatchReport,
    },
}

impl MatchOutcome {
    /// 是否建群成功。
    pub fn is_matched(&self) -> bool {
        matches!(self, MatchOutcome::Matched { .. })
    }

    /// 读数。
    pub fn report(&self) -> &MatchReport {
        match self {
            MatchOutcome::Matched { report, .. } | MatchOutcome::DegradedSolo { report, .. } => {
                report
            }
        }
    }
}

fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

fn flush_ascii(buf: &mut String, out: &mut BTreeSet<String>) {
    if buf.len() >= 2 {
        out.insert(std::mem::take(buf));
    } else {
        buf.clear();
    }
}

fn flush_cjk(run: &mut Vec<char>, out: &mut BTreeSet<String>) {
    if run.len() == 1 {
        out.insert(run[0].to_string());
    } else if run.len() >= 2 {
        for window in run.windows(2) {
            let mut token = String::new();
            token.push(window[0]);
            token.push(window[1]);
            out.insert(token);
        }
    }
    run.clear();
}

/// 确定性分词：ASCII 连续字母数字成词（长度 ≥ 2），CJK 连续段取双字。
///
/// 单字 CJK 段退化为单字 token，保证「只有一个字」的边界也有可命中项。
pub fn tokenize(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut ascii = String::new();
    let mut run: Vec<char> = Vec::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_cjk(&mut run, &mut out);
            ascii.push(ch.to_ascii_lowercase());
        } else if is_cjk(ch) {
            flush_ascii(&mut ascii, &mut out);
            run.push(ch);
        } else {
            flush_ascii(&mut ascii, &mut out);
            flush_cjk(&mut run, &mut out);
        }
    }
    flush_ascii(&mut ascii, &mut out);
    flush_cjk(&mut run, &mut out);
    out
}

/// 关键词 > 名字 > 描述 > 工具域 的权重。
const WEIGHT_KEYWORD: u32 = 4;
const WEIGHT_NAME: u32 = 3;
const WEIGHT_DESCRIPTION: u32 = 2;
const WEIGHT_TOOL: u32 = 1;
/// 命中几个「关键词级」信号即视为强匹配（饱和点）。
///
/// 打分按**命中信号数**饱和，而不是按目标 token 数归一化：目标里常有
/// 「登录页的」这类与角色无关的噪声 token，按 token 数归一化会把明显匹配的长目标
/// 稀释到阈值以下（实测「修复登录页的编码 bug」被压到 5312bp < 6000bp）。
const SATURATION_HITS: u32 = 3;

/// 两级匹配器。
#[derive(Debug, Clone)]
pub struct RoleMatcher {
    threshold_bp: u32,
    min_score_bp: u32,
    max_members: usize,
    llm_calls_used: u32,
    llm_tokens_used: u64,
}

impl Default for RoleMatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl RoleMatcher {
    /// 默认阈值 / 成员上限。
    pub fn new() -> Self {
        Self {
            threshold_bp: DEFAULT_CONFIDENCE_THRESHOLD_BP,
            min_score_bp: DEFAULT_MIN_SCORE_BP,
            max_members: DEFAULT_MAX_MEMBERS,
            llm_calls_used: 0,
            llm_tokens_used: 0,
        }
    }

    /// 覆盖置信度阈值（万分比）。
    pub fn with_threshold_bp(mut self, threshold_bp: u32) -> Self {
        self.threshold_bp = threshold_bp.min(10_000);
        self
    }

    /// 覆盖最多成员数。
    pub fn with_max_members(mut self, max_members: usize) -> Self {
        self.max_members = max_members.max(2);
        self
    }

    /// 已发生的 LLM 验证调用次数。
    pub fn llm_calls_used(&self) -> u32 {
        self.llm_calls_used
    }

    /// 已发生的 LLM 验证 token。
    pub fn llm_tokens_used(&self) -> u64 {
        self.llm_tokens_used
    }

    fn score_role(goal_tokens: &BTreeSet<String>, spec: &RoleSpec) -> RoleScore {
        let hits = |set: BTreeSet<String>| -> u32 {
            set.iter()
                .filter(|token| goal_tokens.contains(*token))
                .count() as u32
        };
        let name_hits = hits(spec.name_tokens());
        let description_hits = hits(spec.description_tokens());
        let keyword_hits = hits(spec.keyword_tokens());
        let tool_hits = hits(spec.tool_tokens());
        let weighted = keyword_hits
            .saturating_mul(WEIGHT_KEYWORD)
            .saturating_add(name_hits.saturating_mul(WEIGHT_NAME))
            .saturating_add(description_hits.saturating_mul(WEIGHT_DESCRIPTION))
            .saturating_add(tool_hits.saturating_mul(WEIGHT_TOOL));
        let max_weight = WEIGHT_KEYWORD.saturating_mul(SATURATION_HITS).max(1);
        let score_bp = (u64::from(weighted) * 10_000 / u64::from(max_weight)).min(10_000) as u32;
        RoleScore {
            id: spec.id.clone(),
            score_bp,
            name_hits,
            description_hits,
            keyword_hits,
            tool_hits,
        }
    }

    /// 两级匹配。`verifier` 为 `None` 时只有确定性一级。
    pub fn match_roles(
        &mut self,
        goal: &str,
        catalog: &[RoleSpec],
        verifier: Option<&mut dyn RoleMatchVerifier>,
    ) -> MatchOutcome {
        let goal_tokens = tokenize(goal);
        let mut scores: Vec<RoleScore> = catalog
            .iter()
            .map(|spec| Self::score_role(&goal_tokens, spec))
            .collect();
        scores.sort_by(|left, right| {
            right
                .score_bp
                .cmp(&left.score_bp)
                .then_with(|| left.id.cmp(&right.id))
        });

        // 星型拓扑要求中心 manager：它不靠关键词竞争，恒定入选（其打分仍如实上报，
        // 供 UI 与审计核对）。其余角色按分数竞争，且必须过 min_score_bp。
        let mut selected: Vec<RoleSpec> = Vec::new();
        if let Some(manager) = catalog
            .iter()
            .find(|spec| spec.kind == GroupRoleKind::Manager)
        {
            selected.push(manager.clone());
        }
        for score in scores
            .iter()
            .filter(|score| score.score_bp >= self.min_score_bp)
        {
            if selected.len() >= self.max_members {
                break;
            }
            let Some(spec) = catalog.iter().find(|spec| spec.id == score.id) else {
                continue;
            };
            if spec.kind == GroupRoleKind::Manager {
                continue;
            }
            selected.push(spec.clone());
        }

        let mut union: BTreeSet<String> = BTreeSet::new();
        for spec in &selected {
            union.extend(spec.all_tokens());
        }
        let covered = union
            .iter()
            .filter(|token| goal_tokens.contains(*token))
            .count();
        let coverage_bp = if goal_tokens.is_empty() {
            0
        } else {
            (covered as u64 * 10_000 / goal_tokens.len() as u64).min(10_000) as u32
        };
        let top1 = scores.first().map(|score| score.score_bp).unwrap_or(0);
        let top2 = scores.get(1).map(|score| score.score_bp).unwrap_or(0);
        let margin_bp = if top1 == 0 {
            0
        } else {
            (u64::from(top1.saturating_sub(top2.min(top1))) * 10_000 / u64::from(top1)) as u32
        };
        let mut confidence_bp =
            (u64::from(top1) * u64::from(5_000u32.saturating_add(margin_bp / 2)) / 10_000) as u32;
        if selected.len() < 2 {
            confidence_bp = confidence_bp.min(SOLO_CONFIDENCE_CEILING_BP);
        }

        let mut report = MatchReport {
            scores,
            coverage_bp,
            margin_bp,
            confidence_bp,
            threshold_bp: self.threshold_bp,
            level: MatchLevel::Deterministic,
            llm_calls: self.llm_calls_used,
            llm_tokens: self.llm_tokens_used,
            reason_code: "deterministic_confident".to_string(),
            reason: format!(
                "确定性打分置信度 {confidence_bp}bp ≥ 阈值 {}bp",
                self.threshold_bp
            ),
        };

        if confidence_bp >= self.threshold_bp && selected.len() >= 2 {
            return MatchOutcome::Matched {
                roles: selected,
                report,
            };
        }

        // 退化时的单 agent 取「最匹配的执行者」；只有目录里没有别的角色时才回落 manager。
        let solo = report
            .scores
            .iter()
            .filter(|score| score.score_bp >= self.min_score_bp)
            .filter_map(|score| catalog.iter().find(|spec| spec.id == score.id))
            .find(|spec| spec.kind != GroupRoleKind::Manager)
            .cloned()
            .or_else(|| catalog.first().cloned());

        // 低置信度：只有这时才允许一次 LLM 验证。
        let Some(verifier) = verifier else {
            report.reason_code = "low_confidence".to_string();
            report.reason = format!(
                "确定性置信度 {confidence_bp}bp < 阈值 {}bp，且没有可用的 LLM 验证：退化为单 agent",
                self.threshold_bp
            );
            return MatchOutcome::DegradedSolo { role: solo, report };
        };
        if self.llm_calls_used >= LLM_VERIFY_MAX_CALLS {
            report.reason_code = "llm_call_budget_exhausted".to_string();
            report.reason = format!(
                "LLM 验证已用满 {LLM_VERIFY_MAX_CALLS} 次：不允许第二次调用，退化为单 agent"
            );
            return MatchOutcome::DegradedSolo { role: solo, report };
        }

        self.llm_calls_used = self.llm_calls_used.saturating_add(1);
        let candidates = report.scores.clone();
        match verifier.verify(goal, &candidates) {
            Ok(verdict) => {
                self.llm_tokens_used = self.llm_tokens_used.saturating_add(verdict.tokens_used);
                report.llm_calls = self.llm_calls_used;
                report.llm_tokens = self.llm_tokens_used;
                if verdict.tokens_used > LLM_VERIFY_MAX_TOKENS {
                    report.reason_code = "llm_over_budget".to_string();
                    report.reason = format!(
                        "LLM 验证消耗 {} token 超过上限 {LLM_VERIFY_MAX_TOKENS}：裁决不采用，退化为单 agent",
                        verdict.tokens_used
                    );
                    return MatchOutcome::DegradedSolo { role: solo, report };
                }
                if !verdict.accepted || verdict.confidence_bp < self.threshold_bp {
                    report.reason_code = "llm_still_low_confidence".to_string();
                    report.reason = format!(
                        "LLM 验证后置信度 {}bp 仍低于阈值 {}bp：退化为单 agent，不许硬凑群",
                        verdict.confidence_bp, self.threshold_bp
                    );
                    return MatchOutcome::DegradedSolo { role: solo, report };
                }
                let chosen: Vec<RoleSpec> = verdict
                    .chosen_ids
                    .iter()
                    .filter_map(|id| catalog.iter().find(|spec| &spec.id == id))
                    .cloned()
                    .collect();
                if chosen.len() < 2 {
                    report.reason_code = "llm_too_few_roles".to_string();
                    report.reason =
                        "LLM 验证只给出不到两个角色：不构成群，退化为单 agent".to_string();
                    return MatchOutcome::DegradedSolo { role: solo, report };
                }
                report.level = MatchLevel::LlmVerified;
                report.confidence_bp = verdict.confidence_bp;
                report.reason_code = "llm_verified".to_string();
                report.reason = format!(
                    "确定性置信度不足，由一次 LLM 验证（{} token）补足到 {}bp",
                    verdict.tokens_used, verdict.confidence_bp
                );
                MatchOutcome::Matched {
                    roles: chosen,
                    report,
                }
            }
            Err(err) => {
                report.llm_calls = self.llm_calls_used;
                report.llm_tokens = self.llm_tokens_used;
                report.reason_code = "llm_verify_failed".to_string();
                report.reason = format!("LLM 验证失败（{err}）：退化为单 agent");
                MatchOutcome::DegradedSolo { role: solo, report }
            }
        }
    }
}

/// 内置角色目录（确定性、可单测；模型族为声明值，见 `group` 模块的诚实边界）。
pub fn default_catalog() -> Vec<RoleSpec> {
    vec![
        RoleSpec::new(
            "manager",
            "调度",
            "拆解目标、派活、收敛裁决的中心枢纽",
            GroupRoleKind::Manager,
            "anthropic",
            "你是群聊中心 manager：只做拆解、派活与收敛裁决，不直接产出业务结论。",
            vec![
                "plan".to_string(),
                "verdict".to_string(),
                "accept".to_string(),
            ],
            vec![
                "规划".to_string(),
                "拆解".to_string(),
                "计划".to_string(),
                "方案".to_string(),
                "plan".to_string(),
            ],
        ),
        RoleSpec::new(
            "coder",
            "编码",
            "在限定领地里实现与修复代码",
            GroupRoleKind::Actor,
            "anthropic",
            "你是编码执行者：只在交接声明的工具边界内实现，给出可核验证据。",
            vec!["workspace".to_string()],
            vec![
                "实现".to_string(),
                "编码".to_string(),
                "修复".to_string(),
                "重构".to_string(),
                "代码".to_string(),
                "bug".to_string(),
                "fix".to_string(),
                "implement".to_string(),
            ],
        ),
        RoleSpec::new(
            "researcher",
            "检索",
            "只读检索资料并核对事实",
            GroupRoleKind::Actor,
            "openai",
            "你是检索执行者：只做只读检索与事实核对，逐条给出证据 id。",
            vec!["read".to_string(), "web".to_string()],
            vec![
                "调研".to_string(),
                "检索".to_string(),
                "搜索".to_string(),
                "资料".to_string(),
                "文档".to_string(),
                "research".to_string(),
                "search".to_string(),
            ],
        ),
        RoleSpec::new(
            "analyst",
            "分析",
            "对已有材料做结构化分析",
            GroupRoleKind::Actor,
            "openai",
            "你是分析执行者：只做结构化分析与口径说明，不改工作区。",
            vec!["read".to_string()],
            vec![
                "分析".to_string(),
                "统计".to_string(),
                "指标".to_string(),
                "数据".to_string(),
                "analyze".to_string(),
            ],
        ),
        RoleSpec::new(
            "verifier",
            "验收",
            "异质复核：只输出通过或驳回",
            GroupRoleKind::Verifier,
            "google",
            "你是异质 verifier：只输出通过 / 驳回与理由，不得复述 actor 结论。",
            vec!["read".to_string(), "review".to_string()],
            vec![
                "审查".to_string(),
                "验收".to_string(),
                "复核".to_string(),
                "验证".to_string(),
                "review".to_string(),
                "verify".to_string(),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str, kind: GroupRoleKind, keywords: &[&str]) -> RoleSpec {
        RoleSpec::new(
            id,
            id,
            format!("{id} 的描述"),
            kind,
            format!("family-{id}"),
            format!("{id} 的 system prompt"),
            vec!["read".to_string()],
            keywords.iter().map(|k| k.to_string()).collect(),
        )
    }

    struct CountingVerifier {
        calls: u32,
        verdict: LlmVerdict,
    }

    impl RoleMatchVerifier for CountingVerifier {
        fn verify(&mut self, _goal: &str, _candidates: &[RoleScore]) -> Result<LlmVerdict, String> {
            self.calls = self.calls.saturating_add(1);
            Ok(self.verdict.clone())
        }
    }

    #[test]
    fn tokenizer_is_deterministic_and_handles_cjk_and_ascii() {
        let a = tokenize("修复 login bug");
        let b = tokenize("修复 login bug");
        assert_eq!(a, b);
        assert!(a.contains("login"));
        assert!(a.contains("bug"));
        assert!(a.contains("修复"));
        assert_eq!(tokenize(""), BTreeSet::new());
    }

    #[test]
    fn same_input_gives_byte_identical_report() {
        let catalog = default_catalog();
        let mut first = RoleMatcher::new();
        let mut second = RoleMatcher::new();
        let a = first.match_roles("修复登录页的 bug", &catalog, None);
        let b = second.match_roles("修复登录页的 bug", &catalog, None);
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap(),
            "同输入必须逐字节一致"
        );
    }

    #[test]
    fn high_confidence_match_never_calls_the_verifier() {
        let catalog = default_catalog();
        let mut matcher = RoleMatcher::new();
        let mut verifier = CountingVerifier {
            calls: 0,
            verdict: LlmVerdict {
                accepted: true,
                confidence_bp: 9_000,
                chosen_ids: vec!["manager".to_string(), "coder".to_string()],
                tokens_used: 100,
                reason: "ok".to_string(),
            },
        };
        let outcome = matcher.match_roles("修复登录页的编码 bug", &catalog, Some(&mut verifier));
        assert!(outcome.is_matched(), "高置信度应直接建群: {outcome:?}");
        assert_eq!(verifier.calls, 0, "置信度达标不得调用 LLM");
        assert_eq!(matcher.llm_calls_used(), 0);
        assert_eq!(outcome.report().level, MatchLevel::Deterministic);
    }

    #[test]
    fn low_confidence_allows_exactly_one_llm_verification() {
        let catalog = default_catalog();
        let mut matcher = RoleMatcher::new();
        let mut verifier = CountingVerifier {
            calls: 0,
            verdict: LlmVerdict {
                accepted: true,
                confidence_bp: 9_000,
                chosen_ids: vec!["manager".to_string(), "coder".to_string()],
                tokens_used: 500,
                reason: "ok".to_string(),
            },
        };
        let outcome = matcher.match_roles("zzz", &catalog, Some(&mut verifier));
        assert!(outcome.is_matched());
        assert_eq!(verifier.calls, 1, "只允许一次验证调用");
        assert_eq!(matcher.llm_calls_used(), LLM_VERIFY_MAX_CALLS);
        assert_eq!(outcome.report().level, MatchLevel::LlmVerified);

        // 第二次匹配不得再调用。
        let outcome = matcher.match_roles("zzz", &catalog, Some(&mut verifier));
        assert!(!outcome.is_matched());
        assert_eq!(verifier.calls, 1, "调用预算只有一次");
        assert_eq!(outcome.report().reason_code, "llm_call_budget_exhausted");
    }

    #[test]
    fn low_confidence_without_verifier_degrades_to_solo() {
        let catalog = default_catalog();
        let mut matcher = RoleMatcher::new();
        let outcome = matcher.match_roles("zzz", &catalog, None);
        assert!(!outcome.is_matched(), "低置信度必须退化，不许硬凑群");
        assert_eq!(outcome.report().reason_code, "low_confidence");
        assert!(outcome.report().confidence_bp < DEFAULT_CONFIDENCE_THRESHOLD_BP);
    }

    #[test]
    fn llm_verdict_over_token_budget_is_not_adopted() {
        let catalog = default_catalog();
        let mut matcher = RoleMatcher::new();
        let mut verifier = CountingVerifier {
            calls: 0,
            verdict: LlmVerdict {
                accepted: true,
                confidence_bp: 10_000,
                chosen_ids: vec!["manager".to_string(), "coder".to_string()],
                tokens_used: LLM_VERIFY_MAX_TOKENS + 1,
                reason: "ok".to_string(),
            },
        };
        let outcome = matcher.match_roles("zzz", &catalog, Some(&mut verifier));
        assert!(!outcome.is_matched(), "超 2k token 的裁决一律不采用");
        assert_eq!(outcome.report().reason_code, "llm_over_budget");
    }

    #[test]
    fn llm_still_low_confidence_degrades_to_solo() {
        let catalog = default_catalog();
        let mut matcher = RoleMatcher::new();
        let mut verifier = CountingVerifier {
            calls: 0,
            verdict: LlmVerdict {
                accepted: true,
                confidence_bp: DEFAULT_CONFIDENCE_THRESHOLD_BP - 1,
                chosen_ids: vec!["manager".to_string(), "coder".to_string()],
                tokens_used: 100,
                reason: "ok".to_string(),
            },
        };
        let outcome = matcher.match_roles("zzz", &catalog, Some(&mut verifier));
        assert!(!outcome.is_matched());
        assert_eq!(outcome.report().reason_code, "llm_still_low_confidence");
    }

    #[test]
    fn single_role_selection_cannot_form_a_group() {
        let catalog = vec![spec("only", GroupRoleKind::Actor, &["修复"])];
        let mut matcher = RoleMatcher::new();
        let outcome = matcher.match_roles("修复", &catalog, None);
        assert!(!outcome.is_matched(), "单角色不构成群");
        assert!(outcome.report().confidence_bp <= SOLO_CONFIDENCE_CEILING_BP);
    }

    #[test]
    fn empty_catalog_degrades_without_panicking() {
        let mut matcher = RoleMatcher::new();
        let outcome = matcher.match_roles("任意目标", &[], None);
        assert!(!outcome.is_matched());
        match outcome {
            MatchOutcome::DegradedSolo { role, .. } => assert!(role.is_none()),
            MatchOutcome::Matched { .. } => panic!("空目录不可能建群"),
        }
    }

    #[test]
    fn scoring_prefers_keyword_hits_and_orders_by_id_on_ties() {
        let goal = "修复";
        let mut matcher = RoleMatcher::new();
        let catalog = vec![
            spec("b", GroupRoleKind::Actor, &["修复"]),
            spec("a", GroupRoleKind::Actor, &["修复"]),
            spec("c", GroupRoleKind::Actor, &["无关"]),
        ];
        let outcome = matcher.match_roles(goal, &catalog, None);
        let ids: Vec<&str> = outcome
            .report()
            .scores
            .iter()
            .map(|score| score.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b", "c"], "同分按 id 升序");
        assert!(outcome.report().scores[0].score_bp > outcome.report().scores[2].score_bp);
    }
}
