//! 模型 × 智能体配对纯策略层。
//!
//! 候选能力只消费显式声明，不按模型名猜测。上下文窗口与输出上限来自
//! [`ModelCapabilityContract`]，任务类型只影响模型适配与思考档选择。
//!
//! 边界：本模块不执行网络调用，也不改写既有 [`crate::model::router::ModelRouter`]
//! 的运行行为。上层须显式消费分配；发生故障时调用 [`ResolvedAssignment::degrade`]
//! 才能得到下一候选，不存在静默换模型。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::harness::decision_guard::ModelIdentity;
use crate::model::capability_contract::{
    apply_declared_thinking, ModelCapabilityContract, ThinkingWireOutcome,
};
use crate::model::llm::TokenUsage;
use crate::model::thinking::{profile_for, TaskKind, ThinkingEffort};
use crate::model::wire::WireApi;

/// 相对成本档。排序只比较档位，不把未知单价伪造成精确金额。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CostTier {
    Low,
    Medium,
    High,
}

impl CostTier {
    fn label(self) -> &'static str {
        match self {
            Self::Low => "低",
            Self::Medium => "中",
            Self::High => "高",
        }
    }
}

/// 智能体可接受的思考档闭区间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThinkingRange {
    pub min: ThinkingEffort,
    pub max: ThinkingEffort,
}

impl ThinkingRange {
    fn contains(self, effort: ThinkingEffort) -> bool {
        (self.min..=self.max).contains(&effort)
    }
}

/// 智能体侧配对声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfile {
    /// 稳定的智能体标识，也是配对计量的 agent 维度。
    pub id: String,
    pub role: String,
    pub allowed_tools: BTreeSet<String>,
    /// 最小上下文需求；0 表示接受模型默认窗口。
    pub required_context_tokens: u32,
    pub thinking: ThinkingRange,
    /// 可接受的最大相对成本档。
    pub cost_budget: CostTier,
}

/// 一个模型候选。任务、工具与成本不是现有能力契约的字段，必须由适配层显式补充。
#[derive(Debug, Clone)]
pub struct ModelCandidate {
    pub identity: ModelIdentity,
    pub capability: ModelCapabilityContract,
    pub wire_api: WireApi,
    /// 空列表 = 通用候选；非空列表 = 只适配列出的任务。
    pub tasks: Vec<TaskKind>,
    /// 空集合 = 不声明任何工具能力，不解释为“全部支持”。
    pub tools: BTreeSet<String>,
    pub cost_tier: CostTier,
}

/// 可触发显式降级的故障类别；自由文本与上游响应正文不进入理由链。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DegradeCause {
    Failure,
    Timeout,
    QuotaExhausted,
}

impl DegradeCause {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Failure => "FAILURE",
            Self::Timeout => "TIMEOUT",
            Self::QuotaExhausted => "QUOTA_EXHAUSTED",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Failure => "调用失败",
            Self::Timeout => "请求超时",
            Self::QuotaExhausted => "配额耗尽",
        }
    }
}

impl fmt::Display for DegradeCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// 一次解析所需的全部外部事实。
#[derive(Debug, Clone, Default)]
pub struct PairingConstraints {
    pub candidates: Vec<ModelCandidate>,
    /// 已知不可用模型及其原因；解析时排除并写入用户可读理由链。
    pub unavailable: BTreeMap<String, DegradeCause>,
}

/// 理由种类是稳定机器键；`message` 才是给用户看的中文说明。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonCode {
    SelectionInput,
    CandidateExcluded,
    CandidateSelected,
    FallbackReady,
    ModelDegraded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonStep {
    pub code: ReasonCode,
    pub model: Option<String>,
    pub message: String,
}

/// 可直接交给 UI 的理由链，不是 tracing 内部日志。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReasonChain {
    pub steps: Vec<ReasonStep>,
}

impl ReasonChain {
    pub fn user_messages(&self) -> Vec<&str> {
        self.steps
            .iter()
            .map(|step| step.message.as_str())
            .collect()
    }

    fn push(&mut self, code: ReasonCode, model: Option<String>, message: String) {
        self.steps.push(ReasonStep {
            code,
            model,
            message,
        });
    }
}

/// 一个确定分配。`thinking_effort = None` 明确表示请求体不发送思考字段。
#[derive(Debug, Clone)]
pub struct Allocation {
    pub model: String,
    pub thinking_effort: Option<ThinkingEffort>,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub cache_identity: ModelIdentity,
    pub cost_tier: CostTier,
    capability: ModelCapabilityContract,
    task_specific: bool,
}

impl Allocation {
    /// 只应用契约已声明且本次选中的思考档；`None` 时请求体逐字节不变。
    pub fn apply_thinking(
        &self,
        body: &mut serde_json::Value,
        responses: bool,
        anthropic: bool,
    ) -> Option<ThinkingWireOutcome> {
        self.thinking_effort.map(|effort| {
            apply_declared_thinking(body, &self.capability, effort, responses, anthropic)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DegradationRecord {
    pub from_model: String,
    pub to_model: String,
    pub cause: DegradeCause,
    pub message: String,
}

/// 首选分配、有序后备与完整可观测历史。
#[derive(Debug, Clone)]
pub struct ResolvedAssignment {
    pub allocation: Allocation,
    pub fallbacks: Vec<Allocation>,
    pub rationale: ReasonChain,
    pub degradations: Vec<DegradationRecord>,
}

impl ResolvedAssignment {
    /// 显式退到下一候选；返回新值，不修改已有分配，也不偷偷改变模型。
    pub fn degrade(&self, cause: DegradeCause) -> Result<Self, PairingError> {
        if self.fallbacks.is_empty() {
            return Err(PairingError::FallbackExhausted {
                model: self.allocation.model.clone(),
                cause,
            });
        }
        let mut next = self.clone();
        let allocation = next.fallbacks.remove(0);
        let message = format!(
            "模型 {} 因{}不可用，显式降级为 {}（第 {} 次降级）",
            self.allocation.model,
            cause.label(),
            allocation.model,
            self.degradations.len() + 1
        );
        let record = DegradationRecord {
            from_model: self.allocation.model.clone(),
            to_model: allocation.model.clone(),
            cause,
            message: message.clone(),
        };
        next.rationale.push(
            ReasonCode::ModelDegraded,
            Some(allocation.model.clone()),
            message,
        );
        next.degradations.push(record);
        next.allocation = allocation;
        Ok(next)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PairingError {
    #[error("智能体档案无效：{0}")]
    InvalidAgent(String),
    #[error("没有满足智能体与任务约束的模型候选")]
    NoEligibleCandidate { rationale: ReasonChain },
    #[error("模型 {model} 因{cause}不可用，且降级阶梯已耗尽")]
    FallbackExhausted { model: String, cause: DegradeCause },
}

const EFFORTS: [ThinkingEffort; 5] = [
    ThinkingEffort::Off,
    ThinkingEffort::Normal,
    ThinkingEffort::Deep,
    ThinkingEffort::XHigh,
    ThinkingEffort::Max,
];

fn effort_rank(effort: ThinkingEffort) -> u8 {
    match effort {
        ThinkingEffort::Off => 0,
        ThinkingEffort::Normal => 1,
        ThinkingEffort::Deep => 2,
        ThinkingEffort::XHigh => 3,
        ThinkingEffort::Max => 4,
    }
}

fn select_thinking(
    agent: &AgentProfile,
    task: TaskKind,
    candidate: &ModelCandidate,
) -> Result<Option<ThinkingEffort>, String> {
    let desired = profile_for(task)
        .effort
        .clamp(agent.thinking.min, agent.thinking.max);
    let mut options: Vec<Option<ThinkingEffort>> = EFFORTS
        .into_iter()
        .filter(|effort| {
            agent.thinking.contains(*effort) && candidate.capability.thinking.supports(*effort)
        })
        .map(Some)
        .collect();
    // 未声明 Off 时，不发送字段仍是安全的 Off；但仅在智能体允许 Off 时可用。
    if agent.thinking.contains(ThinkingEffort::Off) && !options.contains(&Some(ThinkingEffort::Off))
    {
        options.push(None);
    }
    if options.is_empty() {
        return Err(format!(
            "契约没有智能体可接受范围 {}..={} 内的思考档",
            agent.thinking.min.as_key(),
            agent.thinking.max.as_key()
        ));
    }
    let desired_rank = effort_rank(desired);
    options.sort_by_key(|option| {
        let rank = effort_rank(option.unwrap_or(ThinkingEffort::Off));
        (
            rank.abs_diff(desired_rank),
            std::cmp::Reverse(rank),
            option.is_none(),
        )
    });
    Ok(options[0])
}

fn evaluate_candidate(
    agent: &AgentProfile,
    task: TaskKind,
    candidate: &ModelCandidate,
    unavailable: Option<DegradeCause>,
) -> Result<Allocation, String> {
    let model = candidate.identity.model.as_str();
    if let Some(cause) = unavailable {
        return Err(format!("模型当前因{}不可用", cause.label()));
    }
    let task_specific = !candidate.tasks.is_empty();
    if task_specific && !candidate.tasks.contains(&task) {
        return Err(format!("声明的任务适配不包含 {task:?}"));
    }
    let missing_tools: Vec<String> = agent
        .allowed_tools
        .difference(&candidate.tools)
        .cloned()
        .collect();
    if !missing_tools.is_empty() {
        return Err(format!(
            "缺少智能体允许的工具：{}",
            missing_tools.join("、")
        ));
    }
    if candidate.cost_tier > agent.cost_budget {
        return Err(format!(
            "成本档为{}，超过智能体预算{}",
            candidate.cost_tier.label(),
            agent.cost_budget.label()
        ));
    }
    let context = &candidate.capability.context;
    if context.default_tokens == 0
        || context.max_tokens < context.default_tokens
        || context.max_output_tokens == 0
    {
        return Err("上下文或输出窗口声明不完整/不一致".into());
    }
    if agent.required_context_tokens > context.max_tokens {
        return Err(format!(
            "智能体需要 {} tokens 上下文，超过模型上限 {}",
            agent.required_context_tokens, context.max_tokens
        ));
    }
    let thinking_effort = select_thinking(agent, task, candidate)?;
    let expanded = agent.required_context_tokens > context.default_tokens;
    let context_window = context.window(expanded);
    let mut capability = candidate.capability.clone();
    capability.context.expanded = expanded;

    let mut cache_identity = candidate.identity.clone();
    for (key, value) in [
        ("context_window", context_window.to_string()),
        ("max_tokens", context.max_output_tokens.to_string()),
        (
            "thinking",
            thinking_effort
                .map(|effort| effort.as_key().to_string())
                .unwrap_or_else(|| "off".into()),
        ),
        ("wire_api", candidate.wire_api.as_key().to_string()),
        ("agent_id", agent.id.clone()),
        ("agent_role", agent.role.clone()),
        (
            "allowed_tools",
            agent
                .allowed_tools
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(","),
        ),
        (
            "cache_semantics",
            format!("{:?}", candidate.capability.cache.semantics).to_ascii_lowercase(),
        ),
    ] {
        cache_identity.context.insert(key.into(), value);
    }
    if !cache_identity.is_complete() {
        return Err("模型版本、量化或缓存上下文身份不完整".into());
    }

    Ok(Allocation {
        model: model.into(),
        thinking_effort,
        context_window,
        max_output_tokens: context.max_output_tokens,
        cache_identity,
        cost_tier: candidate.cost_tier,
        capability,
        task_specific,
    })
}

/// 把 N 个模型与 M 个智能体的组合收敛为同一套确定性配对策略。
pub fn resolve(
    agent: &AgentProfile,
    task: TaskKind,
    constraints: &PairingConstraints,
) -> Result<ResolvedAssignment, PairingError> {
    let mut rationale = ReasonChain::default();
    rationale.push(
        ReasonCode::SelectionInput,
        None,
        format!(
            "智能体 {}（{}）执行 {task:?}：需要 {} tokens 上下文、{} 个允许工具、成本预算{}",
            agent.id,
            agent.role,
            agent.required_context_tokens,
            agent.allowed_tools.len(),
            agent.cost_budget.label()
        ),
    );
    if agent.id.trim().is_empty() || agent.role.trim().is_empty() {
        return Err(PairingError::InvalidAgent("id 与 role 不得为空".into()));
    }
    if agent.thinking.min > agent.thinking.max {
        return Err(PairingError::InvalidAgent(
            "思考档范围 min 不得大于 max".into(),
        ));
    }

    let mut eligible = Vec::new();
    for candidate in &constraints.candidates {
        let model = candidate.identity.model.clone();
        match evaluate_candidate(
            agent,
            task,
            candidate,
            constraints.unavailable.get(&model).copied(),
        ) {
            Ok(allocation) => eligible.push(allocation),
            Err(reason) => rationale.push(
                ReasonCode::CandidateExcluded,
                Some(model.clone()),
                format!("排除 {model}：{reason}"),
            ),
        }
    }
    eligible.sort_by(|left, right| {
        right
            .task_specific
            .cmp(&left.task_specific)
            .then_with(|| left.cost_tier.cmp(&right.cost_tier))
            .then_with(|| left.model.cmp(&right.model))
            .then_with(|| {
                left.cache_identity
                    .provider
                    .cmp(&right.cache_identity.provider)
            })
    });

    let mut ordered = eligible.into_iter();
    let Some(allocation) = ordered.next() else {
        return Err(PairingError::NoEligibleCandidate { rationale });
    };
    rationale.push(
        ReasonCode::CandidateSelected,
        Some(allocation.model.clone()),
        format!(
            "选择 {}：{}候选、成本档{}；上下文 {} 与输出上限 {} 均来自模型契约；思考档 {}",
            allocation.model,
            if allocation.task_specific {
                "任务专用"
            } else {
                "通用"
            },
            allocation.cost_tier.label(),
            allocation.context_window,
            allocation.max_output_tokens,
            allocation
                .thinking_effort
                .map(|effort| effort.as_key())
                .unwrap_or("off（不发送字段）")
        ),
    );
    let fallbacks: Vec<Allocation> = ordered.collect();
    for (index, fallback) in fallbacks.iter().enumerate() {
        rationale.push(
            ReasonCode::FallbackReady,
            Some(fallback.model.clone()),
            format!(
                "保留 {} 为第 {} 降级候选：满足相同约束，但未排在首选（专用候选优先，其后比较成本与稳定标识）",
                fallback.model,
                index + 1
            ),
        );
    }
    Ok(ResolvedAssignment {
        allocation,
        fallbacks,
        rationale,
        degradations: Vec::new(),
    })
}

/// 配对计量的复合键，不能退化成仅按模型名汇总。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PairKey {
    pub agent_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PairingStats {
    pub calls: u64,
    pub successes: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

impl PairingStats {
    pub fn failures(&self) -> u64 {
        self.calls.saturating_sub(self.successes)
    }

    pub fn total_tokens(&self) -> u64 {
        self.prompt_tokens.saturating_add(self.completion_tokens)
    }

    /// 无调用时返回 `None`，不把“没有数据”冒充成 0% 或 100%。
    pub fn success_rate(&self) -> Option<f64> {
        (self.calls > 0).then(|| self.successes as f64 / self.calls as f64)
    }
}

/// 进程内配对计量内核；持久化与 RPC 展示不在本次最小闭环内。
#[derive(Debug, Clone, Default)]
pub struct PairingMetrics {
    entries: BTreeMap<PairKey, PairingStats>,
}

impl PairingMetrics {
    pub fn record(&mut self, agent_id: &str, model: &str, success: bool, usage: &TokenUsage) {
        let key = PairKey {
            agent_id: agent_id.into(),
            model: model.into(),
        };
        let stats = self.entries.entry(key).or_default();
        stats.calls = stats.calls.saturating_add(1);
        if success {
            stats.successes = stats.successes.saturating_add(1);
        }
        stats.prompt_tokens = stats
            .prompt_tokens
            .saturating_add(u64::from(usage.prompt_tokens));
        stats.completion_tokens = stats
            .completion_tokens
            .saturating_add(u64::from(usage.completion_tokens));
    }

    pub fn stats(&self, agent_id: &str, model: &str) -> Option<&PairingStats> {
        self.entries.get(&PairKey {
            agent_id: agent_id.into(),
            model: model.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::capability_contract::{
        CacheSemantics, ContextCapability, ThinkingCapability, ThinkingEffortMapping,
        ThinkingProtocol,
    };
    use crate::model::thinking::{profile_for, CONTEXT_WINDOW_1M};
    use serde_json::json;
    use std::collections::{BTreeMap, BTreeSet};

    fn identity(model: &str) -> ModelIdentity {
        ModelIdentity {
            provider: "test-provider".into(),
            model: model.into(),
            revision: "provider:v1".into(),
            quantization: "fp16".into(),
            context: BTreeMap::new(),
        }
    }

    fn candidate(model: &str) -> ModelCandidate {
        let mut thinking = ThinkingCapability {
            protocol: ThinkingProtocol::ReasoningEffort,
            ..Default::default()
        };
        for (effort, wire) in [
            (ThinkingEffort::Normal, "low"),
            (ThinkingEffort::Deep, "medium"),
            (ThinkingEffort::XHigh, "high"),
            (ThinkingEffort::Max, "high"),
        ] {
            thinking.efforts.insert(
                effort.as_key().into(),
                ThinkingEffortMapping {
                    effort: Some(wire.into()),
                    budget_tokens: None,
                },
            );
        }
        ModelCandidate {
            identity: identity(model),
            capability: ModelCapabilityContract {
                thinking,
                context: ContextCapability {
                    default_tokens: 32 * 1024,
                    max_tokens: 128 * 1024,
                    max_output_tokens: 8 * 1024,
                    activation: Default::default(),
                    expanded: false,
                },
                cache: crate::model::capability_contract::CacheCapability {
                    semantics: CacheSemantics::Automatic,
                },
            },
            wire_api: WireApi::Chat,
            tasks: Vec::new(),
            tools: BTreeSet::from(["read_file".to_string(), "shell".to_string()]),
            cost_tier: CostTier::Low,
        }
    }

    fn agent() -> AgentProfile {
        AgentProfile {
            id: "agent-1".into(),
            role: "工程师".into(),
            allowed_tools: BTreeSet::from(["read_file".to_string()]),
            required_context_tokens: 16 * 1024,
            thinking: ThinkingRange {
                min: ThinkingEffort::Off,
                max: ThinkingEffort::Max,
            },
            cost_budget: CostTier::High,
        }
    }

    fn constraints(candidates: Vec<ModelCandidate>) -> PairingConstraints {
        PairingConstraints {
            candidates,
            unavailable: BTreeMap::new(),
        }
    }

    #[test]
    fn undeclared_thinking_never_emits_wire_fields_table() {
        for (protocol, responses, anthropic) in [
            (ThinkingProtocol::Disabled, false, false),
            (ThinkingProtocol::ResponsesReasoning, true, false),
            (ThinkingProtocol::AnthropicThinking, false, true),
        ] {
            let mut plain = candidate("plain");
            plain.capability.thinking.protocol = protocol;
            plain.capability.thinking.efforts.clear();
            let resolved = resolve(&agent(), TaskKind::Code, &constraints(vec![plain]))
                .expect("Off 在可接受范围内时应允许不声明思考档的模型");
            assert_eq!(resolved.allocation.thinking_effort, None, "{protocol:?}");
            let mut body = json!({"max_tokens": 4096});
            let before = body.clone();
            assert!(resolved
                .allocation
                .apply_thinking(&mut body, responses, anthropic)
                .is_none());
            assert_eq!(body, before, "未声明思考档时请求体不得增加字段");
        }
    }

    #[test]
    fn task_kind_never_overrides_declared_context_or_output_table() {
        for task in [
            TaskKind::Chat,
            TaskKind::Code,
            TaskKind::Reasoning,
            TaskKind::Tool,
            TaskKind::Long,
        ] {
            let resolved = resolve(&agent(), task, &constraints(vec![candidate("declared")]))
                .expect("通用候选应适配所有任务");
            assert_eq!(resolved.allocation.context_window, 32 * 1024, "{task:?}");
            assert_eq!(resolved.allocation.max_output_tokens, 8 * 1024, "{task:?}");
            let task_profile = profile_for(task);
            assert_ne!(
                resolved.allocation.context_window,
                task_profile.context_window
            );
            assert_ne!(
                resolved.allocation.max_output_tokens,
                task_profile.max_tokens
            );
        }

        let mut expanded_agent = agent();
        expanded_agent.required_context_tokens = 100_000;
        let expanded = resolve(
            &expanded_agent,
            TaskKind::Long,
            &constraints(vec![candidate("expanded")]),
        )
        .unwrap();
        // 现有契约只提供默认/最大两档；扩张后取契约最大值，仍不得被 Long 的 1M 覆写。
        assert_eq!(expanded.allocation.context_window, 128 * 1024);
        assert_ne!(expanded.allocation.context_window, CONTEXT_WINDOW_1M);
    }

    #[test]
    fn same_agent_selects_different_task_specialists_and_explains_exclusions() {
        let mut code = candidate("code-model");
        code.tasks = vec![TaskKind::Code];
        let mut reasoning = candidate("reason-model");
        reasoning.tasks = vec![TaskKind::Reasoning];
        let input = constraints(vec![reasoning, code]);

        let code_choice = resolve(&agent(), TaskKind::Code, &input).unwrap();
        assert_eq!(code_choice.allocation.model, "code-model");
        let code_reasons = code_choice.rationale.user_messages().join("\n");
        assert!(code_reasons.contains("reason-model"), "{code_reasons}");
        assert!(code_reasons.contains("任务"), "{code_reasons}");

        let reason_choice = resolve(&agent(), TaskKind::Reasoning, &input).unwrap();
        assert_eq!(reason_choice.allocation.model, "reason-model");
    }

    #[test]
    fn agent_constraints_filter_candidates_with_visible_reasons() {
        let mut missing_tool = candidate("a-missing-tool");
        missing_tool.tools.clear();
        let mut expensive = candidate("b-expensive");
        expensive.cost_tier = CostTier::High;
        let mut small = candidate("c-small-context");
        small.capability.context.default_tokens = 4096;
        small.capability.context.max_tokens = 8192;
        let valid = candidate("z-valid");
        let mut profile = agent();
        profile.cost_budget = CostTier::Medium;

        let resolved = resolve(
            &profile,
            TaskKind::Chat,
            &constraints(vec![missing_tool, expensive, small, valid]),
        )
        .unwrap();
        assert_eq!(resolved.allocation.model, "z-valid");
        let reasons = resolved.rationale.user_messages().join("\n");
        assert!(reasons.contains("工具"), "{reasons}");
        assert!(reasons.contains("成本"), "{reasons}");
        assert!(reasons.contains("上下文"), "{reasons}");
    }

    #[test]
    fn degradation_is_ordered_and_every_cause_is_user_visible_table() {
        let plan = resolve(
            &agent(),
            TaskKind::Code,
            &constraints(vec![
                candidate("c-last"),
                candidate("a-primary"),
                candidate("b-backup"),
            ]),
        )
        .unwrap();
        assert_eq!(plan.allocation.model, "a-primary");
        assert_eq!(
            plan.fallbacks
                .iter()
                .map(|a| a.model.as_str())
                .collect::<Vec<_>>(),
            vec!["b-backup", "c-last"]
        );

        for (cause, visible) in [
            (DegradeCause::Failure, "失败"),
            (DegradeCause::Timeout, "超时"),
            (DegradeCause::QuotaExhausted, "配额"),
        ] {
            let next = plan.degrade(cause).unwrap();
            assert_eq!(next.allocation.model, "b-backup");
            assert_eq!(next.degradations.len(), 1);
            assert_eq!(next.degradations[0].from_model, "a-primary");
            assert_eq!(next.degradations[0].to_model, "b-backup");
            let reasons = next.rationale.user_messages().join("\n");
            assert!(reasons.contains(visible), "{reasons}");
            assert!(reasons.contains("a-primary"), "{reasons}");
            assert!(reasons.contains("b-backup"), "{reasons}");
        }

        let second = plan
            .degrade(DegradeCause::Timeout)
            .unwrap()
            .degrade(DegradeCause::QuotaExhausted)
            .unwrap();
        assert_eq!(second.allocation.model, "c-last");
        assert_eq!(second.degradations.len(), 2);
        assert!(matches!(
            second.degrade(DegradeCause::Failure),
            Err(PairingError::FallbackExhausted { .. })
        ));
    }

    #[test]
    fn metrics_are_partitioned_by_agent_and_model_pair() {
        let usage = |prompt_tokens, completion_tokens| TokenUsage {
            prompt_tokens,
            completion_tokens,
            total_tokens: prompt_tokens + completion_tokens,
            ..Default::default()
        };
        let mut metrics = PairingMetrics::default();
        for (agent, model, success, usage) in [
            ("agent-a", "model-x", true, usage(100, 20)),
            ("agent-a", "model-x", false, usage(50, 10)),
            ("agent-b", "model-x", true, usage(30, 5)),
        ] {
            metrics.record(agent, model, success, &usage);
        }

        let a = metrics.stats("agent-a", "model-x").unwrap();
        assert_eq!(a.calls, 2);
        assert_eq!(a.successes, 1);
        assert_eq!(a.failures(), 1);
        assert_eq!(a.prompt_tokens, 150);
        assert_eq!(a.completion_tokens, 30);
        assert_eq!(a.total_tokens(), 180);
        assert_eq!(a.success_rate(), Some(0.5));

        let b = metrics.stats("agent-b", "model-x").unwrap();
        assert_eq!(b.calls, 1);
        assert_eq!(b.total_tokens(), 35);
        assert!(metrics.stats("agent-a", "model-y").is_none());
    }
}
