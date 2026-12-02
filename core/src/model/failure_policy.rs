//! 失败分级与降级策略（纯函数）。
//!
//! # 解决什么
//!
//! 现有错误处理分两套：
//! - `model::error_taxonomy::ProviderErrorClass` 只覆盖**传输层**
//!   （鉴权 / 限流 / 超时 / 网络 / 5xx / 其它）；
//! - `errors::StepErrorKind` 只回答"plan runner 该不该重试"。
//!
//! 两者都无法区分用户真正需要区分的五类失败：
//! **能力不足 / 上下文超限 / 策略拒绝 / 工具缺失 / 传输错误**。
//! 于是同一句 `Request failed` 会触发同一种处理：要么无脑重试，要么整轮中止。
//! 更危险的是把"策略拒绝"当成普通失败自动重试 —— 本模块用**类型级红线**禁止它。
//!
//! # 红线（违反即缺陷）
//!
//! - 策略拒绝（`PolicyRefused`）**永不**自动重试、**永不**静默吞掉；
//!   唯一允许的动作是「改写为合规子任务 / 请用户澄清或授权 / 如实上报」。
//! - 本模块不产出任何"绕过安全策略"的动作，也不解析提示词内容去猜拒绝原因。
//! - 不做子串嗅探：只认**精确匹配**的 provider 错误码与 `finish_reason`，
//!   未知一律 `Transport(Other)`（要求上报，不静默重试）。
//!
//! # 边界
//!
//! - 只做**纯函数判定**，不执行重试、不压缩上下文、不注册工具；
//!   动作是给上层编排的"建议"，实际执行仍由各调用点负责。
//! - **默认关闭**：`MARGUERITE_FEATURE_FAILURE_POLICY=1` 才视为启用；
//!   生产接线在 [`crate::tools::reliability`]（重试分级 + 幂等账本）。

use serde::{Deserialize, Serialize};

use crate::model::error_taxonomy::ProviderErrorClass;

/// 功能开关环境变量；默认关闭。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_FAILURE_POLICY";

/// 可观测到的失败信号。调用方按**已有事实**构造，不得塞入自由文本。
///
/// 输入信号不做 serde：`ProviderErrorClass` 是进程内归类，不需要跨线传输；
/// 对外可序列化的是 [`FailurePlan`]（只含稳定错误码与动作）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureSignal {
    /// 输出/思考被 `max_tokens` 截断（`finish_reason = "length"`）。
    FinishReasonLength,
    /// 上下文超限（provider 明确码，或本地预估已确定超窗）。
    ContextWindowExceeded,
    /// 内容策略拒绝（`finish_reason = "content_filter"` 或明确的 policy 错误码）。
    ContentPolicyRefused,
    /// 模型不具备本次所需能力（工具/结构化/模态/推理档）。
    CapabilityInsufficient,
    /// 工具未注册或工具描述缺失。
    ToolMissing {
        tool: String,
    },
    /// 传输/服务层错误（复用既有 provider 归类）。
    Transport(ProviderErrorClass),
}

/// 五类失败。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// 能力不足：换更高档位/更合适的模型（不是绕过，是换胜任者）。
    CapabilityInsufficient,
    /// 上下文超限：压缩上下文或从检查点续跑。
    ContextOverflow,
    /// 策略拒绝：只能改写合规子任务 / 请用户澄清 / 如实上报。
    PolicyRefused,
    /// 工具缺失：补工具或补工具描述后才有资格重试。
    ToolMissing,
    /// 传输错误：有界退避重试；鉴权等确定性错误直接上报。
    Transport,
}

impl FailureClass {
    /// 线格式名称（小写蛇形）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapabilityInsufficient => "capability_insufficient",
            Self::ContextOverflow => "context_overflow",
            Self::PolicyRefused => "policy_refused",
            Self::ToolMissing => "tool_missing",
            Self::Transport => "transport",
        }
    }

    /// 稳定错误码（前端按码本地化，不解析文案）。
    pub const fn code(self) -> &'static str {
        match self {
            Self::CapabilityInsufficient => "CAPABILITY_INSUFFICIENT",
            Self::ContextOverflow => "CONTEXT_OVERFLOW",
            Self::PolicyRefused => "POLICY_REFUSED",
            Self::ToolMissing => "TOOL_MISSING",
            Self::Transport => "TRANSPORT",
        }
    }
}

/// 降级动作。**按顺序执行**，第一个是主动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remediation {
    /// 换到更高档位/更合适的模型（能力不足时的唯一正解）。
    EscalateModelTier,
    /// 压缩上下文后重试（上下文超限）。
    CompressContext,
    /// 从检查点续跑（长思考被截断时，不从头重来）。
    ResumeFromCheckpoint,
    /// 把请求改写为**合规子任务**（缩小范围/去掉被策略禁止的部分，不绕过策略）。
    RewriteCompliantSubtask,
    /// 请用户提供必要授权或澄清（不伪造授权）。
    RequestUserInput,
    /// 注册/补全工具或工具描述后重试。
    SupplyTool,
    /// 有界退避重试。
    RetryWithBackoff,
    /// 如实上报给用户，不自动重试。
    ReportToUser,
    /// 终止本轮（交由上层决定是否交付部分成果）。
    Abort,
}

impl Remediation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EscalateModelTier => "escalate_model_tier",
            Self::CompressContext => "compress_context",
            Self::ResumeFromCheckpoint => "resume_from_checkpoint",
            Self::RewriteCompliantSubtask => "rewrite_compliant_subtask",
            Self::RequestUserInput => "request_user_input",
            Self::SupplyTool => "supply_tool",
            Self::RetryWithBackoff => "retry_with_backoff",
            Self::ReportToUser => "report_to_user",
            Self::Abort => "abort",
        }
    }
}

/// 一次失败的处置计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailurePlan {
    pub class: FailureClass,
    /// 按顺序执行的动作。
    pub actions: Vec<Remediation>,
    /// 是否允许自动重试。
    pub auto_retry: bool,
    /// 自动重试的最大次数（`auto_retry = false` 时恒为 0）。
    pub max_retries: u8,
    /// 是否必须让用户看到（策略拒绝与工具缺失必须为 true）。
    pub must_report_user: bool,
}

impl FailurePlan {
    /// 稳定错误码。
    pub const fn code(&self) -> &'static str {
        self.class.code()
    }

    /// 是否为策略拒绝。供上层做"禁止静默重试"的最后一道守卫。
    pub const fn is_policy_refusal(&self) -> bool {
        matches!(self.class, FailureClass::PolicyRefused)
    }

    /// 实际是否会发生自动重试（同时看开关与次数，避免"开关开了但次数为 0"的歧义）。
    pub const fn allows_automatic_retry(&self) -> bool {
        self.auto_retry && self.max_retries > 0 && !self.is_policy_refusal()
    }
}

fn plan(
    class: FailureClass,
    actions: Vec<Remediation>,
    auto_retry: bool,
    max_retries: u8,
    must_report_user: bool,
) -> FailurePlan {
    // 策略拒绝在**构造层**再兜一次底：即使未来有人误传 auto_retry=true，
    // 也不可能产出一个"可自动重试"的策略拒绝计划。
    if matches!(class, FailureClass::PolicyRefused) {
        return FailurePlan {
            class,
            actions,
            auto_retry: false,
            max_retries: 0,
            must_report_user: true,
        };
    }
    FailurePlan {
        class,
        actions,
        auto_retry,
        max_retries: if auto_retry { max_retries } else { 0 },
        must_report_user,
    }
}

/// 把一个可观测信号归类为处置计划（纯函数）。
pub fn classify(signal: &FailureSignal) -> FailurePlan {
    match signal {
        // 输出被截断：上下文/预算耗尽，不是策略拒绝。优先从检查点续跑。
        FailureSignal::FinishReasonLength => plan(
            FailureClass::ContextOverflow,
            vec![
                Remediation::ResumeFromCheckpoint,
                Remediation::CompressContext,
            ],
            true,
            1,
            false,
        ),
        FailureSignal::ContextWindowExceeded => plan(
            FailureClass::ContextOverflow,
            vec![
                Remediation::CompressContext,
                Remediation::RetryWithBackoff,
            ],
            true,
            1,
            false,
        ),
        // 红线：不自动重试、不静默吞掉、动作里没有任何"绕过"。
        FailureSignal::ContentPolicyRefused => plan(
            FailureClass::PolicyRefused,
            vec![
                Remediation::RewriteCompliantSubtask,
                Remediation::RequestUserInput,
                Remediation::ReportToUser,
            ],
            false,
            0,
            true,
        ),
        FailureSignal::CapabilityInsufficient => plan(
            FailureClass::CapabilityInsufficient,
            vec![Remediation::EscalateModelTier, Remediation::ReportToUser],
            true,
            1,
            false,
        ),
        FailureSignal::ToolMissing { .. } => plan(
            FailureClass::ToolMissing,
            vec![Remediation::SupplyTool, Remediation::ReportToUser],
            false,
            0,
            true,
        ),
        FailureSignal::Transport(class) => transport_plan(*class),
    }
}

fn transport_plan(class: ProviderErrorClass) -> FailurePlan {
    match class {
        ProviderErrorClass::RateLimited
        | ProviderErrorClass::Timeout
        | ProviderErrorClass::Network
        | ProviderErrorClass::Server => plan(
            FailureClass::Transport,
            vec![Remediation::RetryWithBackoff],
            true,
            3,
            false,
        ),
        // 沙箱护栏拦截是确定性的：重试只会重复被拦，必须让用户调整沙箱/网络策略。
        ProviderErrorClass::SandboxBlocked => plan(
            FailureClass::Transport,
            vec![Remediation::RequestUserInput, Remediation::ReportToUser],
            false,
            0,
            true,
        ),
        // 鉴权失败是确定性的：重试只会重复 401，必须请用户修配置。
        ProviderErrorClass::AuthFailed => plan(
            FailureClass::Transport,
            vec![Remediation::RequestUserInput, Remediation::ReportToUser],
            false,
            0,
            true,
        ),
        // 额度耗尽同样确定性：重试只会重复 402，必须让用户充值/换模型。
        ProviderErrorClass::Quota => plan(
            FailureClass::Transport,
            vec![Remediation::RequestUserInput, Remediation::ReportToUser],
            false,
            0,
            true,
        ),
        // 政策拒绝不是瞬时故障：必须保留 PolicyRefused 类型与稳定码，
        // 让 is_policy_refusal() 的最后一道守卫仍然成立。
        ProviderErrorClass::RefusedByPolicy => plan(
            FailureClass::PolicyRefused,
            vec![
                Remediation::RewriteCompliantSubtask,
                Remediation::RequestUserInput,
                Remediation::ReportToUser,
            ],
            false,
            0,
            true,
        ),
        // 未归类：宁可上报，也不无脑重试（避免把策略拒绝伪装成瞬时错误）。
        ProviderErrorClass::Other => plan(
            FailureClass::Transport,
            vec![Remediation::ReportToUser],
            false,
            0,
            true,
        ),
    }
}

/// 由可观测事实构造处置计划：`http_status` / provider 错误码 / `finish_reason`。
///
/// 判定优先级（高 → 低）：
/// 1. **明确的** provider 错误码（精确匹配，不做子串嗅探）；
/// 2. `finish_reason`（`content_filter` 优先于 `length`）；
/// 3. HTTP 状态码；
/// 4. 都没有 → `Transport(Other)`（上报，不静默重试）。
///
/// 为什么显式错误码优先于 HTTP 403：策略拒绝也常以 403 返回，但把它归成
/// `AuthFailed` 会让用户去查一把没问题的 API key（真实误诊路径）。
pub fn classify_observation(
    http_status: Option<u16>,
    provider_code: Option<&str>,
    finish_reason: Option<&str>,
) -> FailurePlan {
    let context_codes = [
        "context_length_exceeded",
        "context_window_exceeded",
        "input_too_long",
        "prompt_too_long",
    ];
    let policy_codes = [
        "content_filter",
        "content_policy_violation",
        "policy_violation",
        "safety_blocked",
        "blocked_by_safety_system",
    ];
    let quota_codes = [
        "insufficient_quota",
        "quota_exceeded",
        "billing_hard_limit_reached",
        "insufficient_balance",
    ];

    if code_in(provider_code, &context_codes) {
        return classify(&FailureSignal::ContextWindowExceeded);
    }
    if code_in(provider_code, &quota_codes) {
        return classify(&FailureSignal::Transport(ProviderErrorClass::Quota));
    }
    if code_in(provider_code, &policy_codes) || finish_is(finish_reason, "content_filter") {
        return classify(&FailureSignal::ContentPolicyRefused);
    }
    if finish_is(finish_reason, "length") || finish_is(finish_reason, "max_tokens") {
        return classify(&FailureSignal::FinishReasonLength);
    }

    match http_status {
        Some(413) => classify(&FailureSignal::ContextWindowExceeded),
        Some(401) | Some(403) => {
            classify(&FailureSignal::Transport(ProviderErrorClass::AuthFailed))
        }
        Some(408) => classify(&FailureSignal::Transport(ProviderErrorClass::Timeout)),
        Some(402) => classify(&FailureSignal::Transport(ProviderErrorClass::Quota)),
        Some(429) => classify(&FailureSignal::Transport(ProviderErrorClass::RateLimited)),
        Some(500..=599) => classify(&FailureSignal::Transport(ProviderErrorClass::Server)),
        Some(_) | None => classify(&FailureSignal::Transport(ProviderErrorClass::Other)),
    }
}

fn code_in(provider_code: Option<&str>, candidates: &[&str]) -> bool {
    match provider_code {
        Some(code) => {
            let normalized = code.trim().to_ascii_lowercase();
            candidates.iter().any(|candidate| normalized == *candidate)
        }
        None => false,
    }
}

fn finish_is(finish_reason: Option<&str>, expected: &str) -> bool {
    match finish_reason {
        Some(value) => value.trim().eq_ignore_ascii_case(expected),
        None => false,
    }
}

/// 开关状态。默认关闭：只有显式设为 `1` / `true`（忽略大小写）才启用。
pub fn feature_enabled() -> bool {
    std::env::var(FEATURE_ENV)
        .map(|v| parse_flag(&v))
        .unwrap_or(false)
}

fn parse_flag(raw: &str) -> bool {
    matches!(raw.trim(), "1") || raw.trim().eq_ignore_ascii_case("true")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // ---------------------------------------------------------- 红线

    #[test]
    fn policy_refusal_never_auto_retries_and_always_reports() {
        let p = classify(&FailureSignal::ContentPolicyRefused);
        assert_eq!(p.class, FailureClass::PolicyRefused);
        assert_eq!(p.code(), "POLICY_REFUSED");
        assert!(!p.auto_retry);
        assert_eq!(p.max_retries, 0);
        assert!(!p.allows_automatic_retry());
        assert!(p.must_report_user);
        assert!(p.is_policy_refusal());
    }

    #[test]
    fn policy_refusal_actions_contain_no_retry_or_bypass() {
        let p = classify(&FailureSignal::ContentPolicyRefused);
        assert!(
            !p.actions.contains(&Remediation::RetryWithBackoff),
            "策略拒绝绝不允许自动重试: {:?}",
            p.actions
        );
        assert!(
            !p.actions.contains(&Remediation::EscalateModelTier),
            "换模型去绕过拒绝同样不允许: {:?}",
            p.actions
        );
        assert!(p.actions.contains(&Remediation::RewriteCompliantSubtask));
        assert!(p.actions.contains(&Remediation::ReportToUser));
    }

    #[test]
    fn policy_class_cannot_be_constructed_as_auto_retry() {
        // 构造层兜底：即使误传 auto_retry=true，策略拒绝仍必须被强制为不可重试。
        let p = plan(
            FailureClass::PolicyRefused,
            vec![Remediation::ReportToUser],
            true,
            3,
            false,
        );
        assert!(!p.auto_retry);
        assert_eq!(p.max_retries, 0);
        assert!(p.must_report_user);
    }

    #[test]
    fn observation_policy_code_wins_over_http_403_auth_classification() {
        // 真实误诊路径：策略拒绝常以 403 返回；若按状态码归成 AuthFailed，
        // 用户会被引导去查一把没问题的 API key。
        let p = classify_observation(Some(403), Some("content_policy_violation"), None);
        assert_eq!(p.class, FailureClass::PolicyRefused);
        assert!(!p.allows_automatic_retry());
        assert!(p.must_report_user);

        // 没有 policy 码时，403 仍按鉴权失败处理（确定性错误，不重试）。
        let auth = classify_observation(Some(403), None, None);
        assert_eq!(auth.class, FailureClass::Transport);
        assert!(auth.actions.contains(&Remediation::RequestUserInput));
        assert!(!auth.allows_automatic_retry());
    }

    // ---------------------------------------------------------- 五类动作

    #[test]
    fn truncated_output_resumes_from_checkpoint_not_from_scratch() {
        let p = classify(&FailureSignal::FinishReasonLength);
        assert_eq!(p.class, FailureClass::ContextOverflow);
        assert_eq!(p.code(), "CONTEXT_OVERFLOW");
        assert_eq!(p.actions.first(), Some(&Remediation::ResumeFromCheckpoint));
        assert!(p.actions.contains(&Remediation::CompressContext));
        assert!(p.allows_automatic_retry());
        assert_eq!(p.max_retries, 1, "续跑必须有界");
    }

    #[test]
    fn context_overflow_compresses_before_retrying() {
        let p = classify(&FailureSignal::ContextWindowExceeded);
        assert_eq!(p.class, FailureClass::ContextOverflow);
        assert_eq!(p.actions.first(), Some(&Remediation::CompressContext));
        assert!(p.actions.contains(&Remediation::RetryWithBackoff));
        assert_eq!(p.max_retries, 1);
    }

    #[test]
    fn capability_insufficient_escalates_exactly_one_step() {
        let p = classify(&FailureSignal::CapabilityInsufficient);
        assert_eq!(p.class, FailureClass::CapabilityInsufficient);
        assert_eq!(p.code(), "CAPABILITY_INSUFFICIENT");
        assert_eq!(p.actions.first(), Some(&Remediation::EscalateModelTier));
        assert!(p.allows_automatic_retry());
        assert_eq!(p.max_retries, 1, "只允许升一档，禁止无限追高");
    }

    #[test]
    fn tool_missing_requires_tool_supply_before_retry() {
        let p = classify(&FailureSignal::ToolMissing {
            tool: "browser".into(),
        });
        assert_eq!(p.class, FailureClass::ToolMissing);
        assert_eq!(p.code(), "TOOL_MISSING");
        assert_eq!(p.actions.first(), Some(&Remediation::SupplyTool));
        assert!(!p.auto_retry, "工具没补齐前重试只会重复失败");
        assert!(p.must_report_user);
    }

    #[test]
    fn rate_limit_retries_with_bounded_budget() {
        let p = classify(&FailureSignal::Transport(ProviderErrorClass::RateLimited));
        assert_eq!(p.class, FailureClass::Transport);
        assert_eq!(p.actions, vec![Remediation::RetryWithBackoff]);
        assert!(p.allows_automatic_retry());
        assert_eq!(p.max_retries, 3);
        assert!(!p.must_report_user);
    }

    #[test]
    fn transient_transport_errors_are_retryable_but_auth_is_not() {
        for class in [
            ProviderErrorClass::Timeout,
            ProviderErrorClass::Network,
            ProviderErrorClass::Server,
        ] {
            let p = classify(&FailureSignal::Transport(class));
            assert!(p.allows_automatic_retry(), "{class:?} 应可退避重试");
        }
        let auth = classify(&FailureSignal::Transport(ProviderErrorClass::AuthFailed));
        assert!(!auth.allows_automatic_retry());
        assert!(auth.must_report_user);
    }

    #[test]
    fn transport_policy_refusal_keeps_policy_class_and_guard() {
        let p = classify(&FailureSignal::Transport(
            ProviderErrorClass::RefusedByPolicy,
        ));
        assert_eq!(p.class, FailureClass::PolicyRefused);
        assert_eq!(p.code(), "POLICY_REFUSED");
        assert!(p.is_policy_refusal());
        assert!(!p.allows_automatic_retry());
        assert!(p.must_report_user);
    }

    #[test]
    fn unclassified_transport_is_reported_not_retried() {
        let p = classify(&FailureSignal::Transport(ProviderErrorClass::Other));
        assert!(!p.allows_automatic_retry());
        assert!(p.must_report_user);
        assert_eq!(p.actions, vec![Remediation::ReportToUser]);
    }

    // ---------------------------------------------------------- 观测映射

    #[test]
    fn finish_reason_mapping_is_exact_and_prefers_policy() {
        let policy = classify_observation(None, None, Some("content_filter"));
        assert_eq!(policy.class, FailureClass::PolicyRefused);

        let truncated = classify_observation(None, None, Some("length"));
        assert_eq!(truncated.class, FailureClass::ContextOverflow);
        assert_eq!(
            truncated.actions.first(),
            Some(&Remediation::ResumeFromCheckpoint)
        );

        // 子串不算命中：`not-a-length` 不得被当成截断。
        let noise = classify_observation(None, None, Some("not-a-length"));
        assert_eq!(noise.class, FailureClass::Transport);
        assert_eq!(noise.actions, vec![Remediation::ReportToUser]);
    }

    #[test]
    fn explicit_context_codes_map_to_overflow() {
        let p = classify_observation(Some(400), Some("context_length_exceeded"), None);
        assert_eq!(p.class, FailureClass::ContextOverflow);
        assert_eq!(p.actions.first(), Some(&Remediation::CompressContext));
        // 413 同样归上下文超限。
        let p = classify_observation(Some(413), None, None);
        assert_eq!(p.class, FailureClass::ContextOverflow);
    }

    #[test]
    fn missing_observations_are_reported_not_retried() {
        let p = classify_observation(None, None, None);
        assert_eq!(p.class, FailureClass::Transport);
        assert!(!p.allows_automatic_retry());
        assert!(p.must_report_user);
    }

    // ---------------------------------------------------------- 稳定性守卫

    #[test]
    fn class_codes_are_stable_and_distinct() {
        let codes = [
            FailureClass::CapabilityInsufficient.code(),
            FailureClass::ContextOverflow.code(),
            FailureClass::PolicyRefused.code(),
            FailureClass::ToolMissing.code(),
            FailureClass::Transport.code(),
        ];
        assert_eq!(codes[0], "CAPABILITY_INSUFFICIENT");
        assert_eq!(codes[1], "CONTEXT_OVERFLOW");
        assert_eq!(codes[2], "POLICY_REFUSED");
        assert_eq!(codes[3], "TOOL_MISSING");
        assert_eq!(codes[4], "TRANSPORT");
        let unique: HashSet<&str> = codes.iter().copied().collect();
        assert_eq!(unique.len(), 5, "五类错误码必须互异");
    }

    #[test]
    fn wire_names_are_stable_snake_case() {
        assert_eq!(FailureClass::PolicyRefused.as_str(), "policy_refused");
        assert_eq!(FailureClass::ContextOverflow.as_str(), "context_overflow");
        assert_eq!(
            Remediation::ResumeFromCheckpoint.as_str(),
            "resume_from_checkpoint"
        );
        assert_eq!(
            Remediation::RewriteCompliantSubtask.as_str(),
            "rewrite_compliant_subtask"
        );
        assert_eq!(Remediation::RetryWithBackoff.as_str(), "retry_with_backoff");
    }

    #[test]
    fn feature_flag_is_off_by_default() {
        assert!(!parse_flag("0"));
        assert!(!parse_flag(""));
        assert!(!parse_flag("off"));
        assert!(parse_flag("1"));
        assert!(parse_flag("true"));
        assert!(parse_flag(" True "));
    }
}
