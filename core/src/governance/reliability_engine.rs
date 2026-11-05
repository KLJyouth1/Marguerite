//! 主智能体可靠性引擎（ReliabilityEngine）：把任务契约、场景策略、降级阶梯与
//! 质量指标串成一个默认关闭的门面。
//!
//! 设计边界（诚实声明）：
//! - 它**不接管**现有编排回路；未显式开启（`MARGUERITE_RELIABILITY_ENGINE=1`）时
//!   [`ReliabilityEngine::from_env`] 返回 `None`，现有行为完全不变；
//! - 它只做「判定 + 策略 + 审计」，不替调用方收集证据。证据的真实性由调用方
//!   注入的完成门禁结论决定；引擎拒绝把「执行跑完」当成功；
//! - 它兜不住「证据本身造假」：若调用方把未核验材料标成 `VerificationStatus::Passed`，
//!   引擎无法识别。这是明确的信任边界，不是隐藏缺陷。

use std::path::Path;

use crate::governance::degradation_ladder::{
    AttemptGuidance, DegradationLadder, DowngradeRecord, FallbackPackage, LadderError,
};
use crate::governance::persona_charter::MasterCharter;
use crate::governance::quality_metrics::{CostMetrics, QualityMetrics};
use crate::governance::scenario_policy::{Condition, ScenarioDecision, ScenarioPolicy, TaskType};
use crate::governance::task_contract::{
    CompletionAssessment, CompletionInput, ContractError, EvidenceRecord, TaskContract,
};

/// 可靠性引擎开关（默认关闭；只有显式设为 `1` / `true` / `on` / `yes` 才开启）。
pub const RELIABILITY_ENGINE_ENV: &str = "MARGUERITE_RELIABILITY_ENGINE";

/// 判断开关值（纯函数，便于测试；不读进程环境）。
pub fn flag_enabled(value: Option<&str>) -> bool {
    let value = value.unwrap_or("").trim();
    value == "1"
        || value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("on")
        || value.eq_ignore_ascii_case("yes")
}

/// 从进程环境读取开关（唯一读取点，默认 false）。
pub fn enabled_from_env() -> bool {
    flag_enabled(std::env::var(RELIABILITY_ENGINE_ENV).ok().as_deref())
}

/// 可靠性引擎门面。
#[derive(Debug, Clone, Default)]
pub struct ReliabilityEngine {
    policy: ScenarioPolicy,
    charter: MasterCharter,
}

impl ReliabilityEngine {
    /// 显式构造（测试 / 宿主已确认开启时使用）。
    pub fn new(policy: ScenarioPolicy, charter: MasterCharter) -> Self {
        Self { policy, charter }
    }

    /// 生产入口：环境开关未开启时返回 `None`，不改变现有行为。
    pub fn from_env() -> Option<Self> {
        if enabled_from_env() {
            Some(Self::default())
        } else {
            None
        }
    }

    /// 生产入口（带工作区）：从 `<workspace>/docs/persona/master-charter.yaml`
    /// 加载章程；文件缺失时自动降级为默认章程。
    pub fn from_workspace_if_enabled(workspace: &Path) -> Option<Self> {
        if enabled_from_env() {
            Some(Self::new(
                ScenarioPolicy::default_policy(),
                MasterCharter::load(workspace),
            ))
        } else {
            None
        }
    }

    /// 查场景动作。
    pub fn decide(&self, task: TaskType, condition: Condition) -> ScenarioDecision {
        self.policy.resolve(task, condition)
    }

    /// 开始任务：契约必须先通过校验（未声明验收点直接拒绝）。
    pub fn begin(&self, contract: TaskContract) -> Result<TaskSession, ContractError> {
        contract.validate()?;
        Ok(TaskSession::new(contract))
    }

    /// 当前策略矩阵。
    pub fn policy(&self) -> &ScenarioPolicy {
        &self.policy
    }

    /// 当前章程。
    pub fn charter(&self) -> &MasterCharter {
        &self.charter
    }
}

/// 一次任务会话：证据、阻断、尝试与降级都记录在这里。
#[derive(Debug, Clone)]
pub struct TaskSession {
    contract: TaskContract,
    ladder: DegradationLadder,
    evidence: Vec<EvidenceRecord>,
    blockers: Vec<Condition>,
    attempts: u32,
    steps: u32,
    cost: CostMetrics,
    execution_completed: bool,
}

impl TaskSession {
    fn new(contract: TaskContract) -> Self {
        Self {
            contract,
            ladder: DegradationLadder::default(),
            evidence: Vec::new(),
            blockers: Vec::new(),
            attempts: 0,
            steps: 0,
            cost: CostMetrics::default(),
            execution_completed: false,
        }
    }

    /// 任务 id。
    pub fn task_id(&self) -> &str {
        &self.contract.task_id
    }

    /// 任务契约。
    pub fn contract(&self) -> &TaskContract {
        &self.contract
    }

    /// 降级阶梯（只读）。
    pub fn ladder(&self) -> &DegradationLadder {
        &self.ladder
    }

    /// 已记录证据数。
    pub fn evidence_count(&self) -> usize {
        self.evidence.len()
    }

    /// 已记录尝试数。
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// 记录一条证据（调用方负责把门禁结论写进 `verification`）。
    pub fn record_evidence(&mut self, evidence: EvidenceRecord) {
        self.evidence.push(evidence);
    }

    /// 记录一个阻断原因（去重）。
    pub fn record_blocker(&mut self, blocker: Condition) {
        if !self.blockers.contains(&blocker) {
            self.blockers.push(blocker);
        }
    }

    /// 申报「执行已跑完」——仅用于审计，不参与成功判定。
    pub fn mark_execution_completed(&mut self) {
        self.execution_completed = true;
    }

    /// 推进一个执行步。
    pub fn advance_step(&mut self) {
        self.steps = self.steps.saturating_add(1);
    }

    /// 记录成本。
    pub fn set_cost(&mut self, cost: CostMetrics) {
        self.cost = cost;
    }

    /// 记录一次策略尝试；第三次失败会强制降级，第四次同策略被拒绝。
    pub fn record_attempt(
        &mut self,
        strategy: &str,
        succeeded: bool,
    ) -> Result<AttemptGuidance, LadderError> {
        let guidance = self.ladder.record_attempt(strategy, succeeded)?;
        self.attempts = self.attempts.saturating_add(1);
        Ok(guidance)
    }

    /// 手动降级（预算将尽 / 审批被拒等），原因必填。
    pub fn record_manual_downgrade(
        &mut self,
        reason: &str,
    ) -> Result<DowngradeRecord, LadderError> {
        self.ladder.record_downgrade("manual", reason)
    }

    /// 结束并判定（不生成最终交付包）。
    pub fn finish(self) -> TaskOutcome {
        let (outcome, _ladder) = self.finish_parts();
        outcome
    }

    /// 结束并判定；非成功时生成「部分成果 + 缺口清单 + 下一步」。
    pub fn finish_with_fallback(
        self,
        deliverables: Vec<String>,
        next_steps: Vec<String>,
    ) -> Result<TaskOutcome, LadderError> {
        let (mut outcome, ladder) = self.finish_parts();
        if !outcome.assessment.status.is_success() {
            let gaps: Vec<String> = outcome
                .assessment
                .gaps
                .iter()
                .map(|gap| format!("{}: {}", gap.description, gap.reason))
                .collect();
            let fallback = ladder.build_fallback(
                outcome.assessment.status,
                &outcome.assessment.explanation,
                deliverables,
                gaps,
                next_steps,
            )?;
            outcome.fallback = Some(fallback);
        }
        Ok(outcome)
    }

    fn finish_parts(self) -> (TaskOutcome, DegradationLadder) {
        let Self {
            contract,
            ladder,
            evidence,
            blockers,
            attempts,
            steps,
            cost,
            execution_completed,
        } = self;
        let assessment = contract.assess(CompletionInput {
            evidence: &evidence,
            blockers: &blockers,
            execution_completed,
        });
        let metrics = QualityMetrics::from_assessment(&assessment)
            .with_retry_count(attempts.saturating_sub(1))
            .with_steps(steps)
            .with_cost(cost)
            .with_downgrade_count(ladder.downgrade_count() as u32);
        (
            TaskOutcome {
                assessment,
                metrics,
                fallback: None,
            },
            ladder,
        )
    }
}

/// 一次任务的最终结果。
#[derive(Debug, Clone)]
pub struct TaskOutcome {
    pub assessment: CompletionAssessment,
    pub metrics: QualityMetrics,
    /// 非成功时的最终交付包
    pub fallback: Option<FallbackPackage>,
}

impl TaskOutcome {
    /// 只有 `done_verified` 才算成功。
    pub fn is_success(&self) -> bool {
        self.assessment.status.is_success()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::events::EventType;
    use crate::governance::completion_gate::{VerificationOutcome, VerificationStatus};
    use crate::governance::degradation_ladder::MAX_SAME_STRATEGY_ATTEMPTS;
    use crate::governance::quality_metrics::QUALITY_METRICS_KIND;
    use crate::governance::scenario_policy::{ScenarioAction, ScenarioRule};
    use crate::governance::task_contract::{EvidenceKind, TaskStatus};

    use super::*;

    fn gate_passed() -> VerificationOutcome {
        VerificationOutcome {
            status: VerificationStatus::Passed,
            checker: "completion_gate".to_string(),
            message: "objective check passed".to_string(),
            evidence: HashMap::new(),
        }
    }

    fn two_point_contract() -> TaskContract {
        TaskContract::declare("task-42", "交付一项可验证的改动")
            .with_criterion(
                "build",
                "构建与测试通过",
                vec![EvidenceKind::CommandOutput, EvidenceKind::Test],
            )
            .with_criterion(
                "artifact",
                "产物已落盘",
                vec![EvidenceKind::Hash, EvidenceKind::Screenshot],
            )
    }

    fn verified_command(id: &str) -> EvidenceRecord {
        EvidenceRecord::command(id, "cargo check", 0, "Finished dev profile")
            .apply_gate_outcome(&gate_passed())
            .with_origin(independent_origin())
    }

    fn verified_test(id: &str) -> EvidenceRecord {
        EvidenceRecord::test(id, "cargo test", 12, 0)
            .apply_gate_outcome(&gate_passed())
            .with_origin(independent_origin())
    }

    fn verified_hash(id: &str) -> EvidenceRecord {
        EvidenceRecord::hash(id, "sha256", "abcdef0123456789", Some("abcdef0123456789"))
            .apply_gate_outcome(&gate_passed())
            .with_origin(independent_origin())
    }

    fn verified_screenshot(id: &str) -> EvidenceRecord {
        EvidenceRecord::screenshot(id, "artifacts/ui.png", "1920x1080")
            .apply_gate_outcome(&gate_passed())
            .with_origin(independent_origin())
    }

    /// 测试里的「已核验」必须带异体来源：没有来源的 `Passed` 现在会被硬门拒绝。
    fn independent_origin() -> crate::governance::task_contract::EvidenceOrigin {
        crate::governance::task_contract::EvidenceOrigin::independent_replay(
            "verifier:test",
            "executor:test",
            "test_replay",
        )
    }

    fn claimed_command(id: &str) -> EvidenceRecord {
        EvidenceRecord::command(id, "cargo check", 0, "Finished dev profile")
    }

    fn claimed_test(id: &str) -> EvidenceRecord {
        EvidenceRecord::test(id, "cargo test", 12, 0)
    }

    fn claimed_hash(id: &str) -> EvidenceRecord {
        EvidenceRecord::hash(id, "sha256", "abcdef0123456789", None)
    }

    fn claimed_screenshot(id: &str) -> EvidenceRecord {
        EvidenceRecord::screenshot(id, "artifacts/ui.png", "1920x1080")
    }

    #[test]
    fn scenario_01_all_evidence_verified_is_done_verified() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.record_evidence(verified_command("build"));
        session.record_evidence(verified_test("build"));
        session.record_evidence(verified_hash("artifact"));
        session.record_evidence(verified_screenshot("artifact"));
        session.advance_step();
        let outcome = session.finish();
        assert_eq!(outcome.assessment.status, TaskStatus::DoneVerified);
        assert_eq!(outcome.assessment.status.as_str(), "done_verified");
        assert!(outcome.is_success());
        assert!(outcome.fallback.is_none());
        assert_eq!(outcome.assessment.verified_evidence_total, 4);
        assert_eq!(outcome.assessment.evidence_total, 4);
        assert!((outcome.metrics.evidence_coverage - 1.0).abs() < f64::EPSILON);
        assert_eq!(outcome.metrics.steps, 1);
    }

    #[test]
    fn scenario_02_run_completed_without_evidence_is_blocked_not_success() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.mark_execution_completed();
        let outcome = session.finish();
        assert_eq!(outcome.assessment.status, TaskStatus::Blocked);
        assert!(!outcome.is_success());
        assert!(outcome.assessment.execution_completed);
        assert!(outcome.metrics.evidence_coverage.abs() < f64::EPSILON);
        assert!(outcome
            .assessment
            .explanation
            .contains("不把「跑完」当作成功"));
    }

    #[test]
    fn scenario_03_claimed_but_unverified_is_done_unverified() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.record_evidence(claimed_command("build"));
        session.record_evidence(claimed_test("build"));
        session.record_evidence(claimed_hash("artifact"));
        session.record_evidence(claimed_screenshot("artifact"));
        session.mark_execution_completed();
        let outcome = session.finish();
        assert_eq!(outcome.assessment.status, TaskStatus::DoneUnverified);
        assert!(!outcome.is_success());
        assert!(outcome.metrics.evidence_coverage.abs() < f64::EPSILON);
        assert!((outcome.assessment.claimed_coverage - 1.0).abs() < f64::EPSILON);
        assert!(outcome.assessment.explanation.contains("不能视为成功"));
    }

    #[test]
    fn scenario_04_some_verified_some_gap_is_partial() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.record_evidence(verified_command("build"));
        session.record_evidence(verified_test("build"));
        let outcome = session.finish();
        assert_eq!(outcome.assessment.status, TaskStatus::Partial);
        assert!(!outcome.is_success());
        assert!(outcome
            .assessment
            .gaps
            .iter()
            .any(|gap| gap.criterion_id == "artifact"));
        assert!((outcome.metrics.evidence_coverage - 0.5).abs() < f64::EPSILON);
        assert_eq!(outcome.metrics.gap_count, 1);
    }

    #[test]
    fn scenario_05_approval_denied_without_deliverable_is_blocked_with_fallback() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.record_blocker(Condition::ApprovalDenied);
        let outcome = session
            .finish_with_fallback(Vec::new(), vec!["向用户申请写权限后重新运行".to_string()])
            .expect("fallback should build");
        assert_eq!(outcome.assessment.status, TaskStatus::Blocked);
        let fallback = outcome.fallback.expect("non-success must have fallback");
        assert_eq!(fallback.status, TaskStatus::Blocked);
        assert!(!fallback.gaps.is_empty());
        assert!(!fallback.next_steps.is_empty());
        assert!(fallback.to_markdown().contains("下一步（用户可执行）"));
    }

    #[test]
    fn scenario_06_qa_missing_info_asks_one_critical_question() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::Qa, Condition::MissingInfo);
        assert_eq!(decision.action, ScenarioAction::AskOneCriticalQuestion);
        assert!(decision.matched_rule);
        assert!(decision
            .hint
            .as_deref()
            .is_some_and(|hint| hint.contains("只问一个")));
    }

    #[test]
    fn scenario_07_single_edit_tool_unavailable_switches_tool() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::SinglePointEdit, Condition::ToolUnavailable);
        assert_eq!(decision.action, ScenarioAction::SwitchTool);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_08_model_error_switches_model() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::Research, Condition::ModelError);
        assert_eq!(decision.action, ScenarioAction::SwitchModel);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_09_budget_near_end_delivers_partial_with_gaps() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::LongHorizon, Condition::BudgetNearEnd);
        assert_eq!(decision.action, ScenarioAction::DeliverPartialWithGaps);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_10_consecutive_failures_split_subtasks() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(
            TaskType::CrossModuleRefactor,
            Condition::ConsecutiveFailures,
        );
        assert_eq!(decision.action, ScenarioAction::SplitSubtasks);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_11_approval_denied_stops_and_reports() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::SinglePointEdit, Condition::ApprovalDenied);
        assert_eq!(decision.action, ScenarioAction::StopAndReport);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_12_external_timeout_switches_tool() {
        let engine = ReliabilityEngine::default();
        let decision = engine.decide(TaskType::Research, Condition::ExternalTimeout);
        assert_eq!(decision.action, ScenarioAction::SwitchTool);
        assert!(decision.matched_rule);
    }

    #[test]
    fn scenario_13_three_failures_force_switch_and_fourth_attempt_is_rejected() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        for attempt in 1..=3 {
            let guidance = session
                .record_attempt("tool:shell_exec", false)
                .expect("first three attempts are allowed");
            if attempt == 3 {
                assert!(matches!(
                    guidance,
                    AttemptGuidance::MustSwitch {
                        failed_attempts: 3,
                        ..
                    }
                ));
            }
        }
        assert!(matches!(
            session.record_attempt("tool:shell_exec", false),
            Err(LadderError::SameStrategyLimit { failures: 3, .. })
        ));
        assert_eq!(session.attempts(), 3);
        assert_eq!(session.ladder().downgrade_count(), 1);
        assert_eq!(session.ladder().current_level().name, "switch_tool");
        assert!(!session.ladder().downgrades()[0].reason.trim().is_empty());
    }

    #[test]
    fn scenario_14_ladder_exhaustion_yields_partial_deliverable_and_next_steps() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        let level_count = session.ladder().levels().len();
        for index in 0..level_count {
            let strategy = format!("tool:{index}");
            for _ in 0..MAX_SAME_STRATEGY_ATTEMPTS {
                let _ = session.record_attempt(&strategy, false);
            }
        }
        assert!(session.ladder().is_exhausted());
        let outcome = session
            .finish_with_fallback(
                vec!["已生成实现草稿".to_string()],
                vec!["先审阅草稿，再执行构建与测试".to_string()],
            )
            .expect("fallback should build");
        assert_eq!(outcome.assessment.status, TaskStatus::Blocked);
        let fallback = outcome.fallback.expect("fallback must be present");
        assert_eq!(fallback.status, TaskStatus::Blocked);
        assert_eq!(fallback.downgrade_count, level_count - 1);
        assert!(!fallback.gaps.is_empty());
        assert!(!fallback.next_steps.is_empty());
    }

    #[test]
    fn scenario_15_quality_metrics_are_structured_status_events() {
        let engine = ReliabilityEngine::default();
        let mut session = engine.begin(two_point_contract()).expect("contract valid");
        session.record_evidence(verified_command("build"));
        session.record_evidence(verified_test("build"));
        session.set_cost(CostMetrics {
            input_tokens: 900,
            output_tokens: 120,
            estimated_usd: 0.01,
        });
        let outcome = session.finish();
        let envelope = outcome.metrics.to_envelope("session-7");
        assert_eq!(envelope.r#type, EventType::Status);
        assert_eq!(envelope.payload["kind"], QUALITY_METRICS_KIND);
        assert_eq!(envelope.payload["task_id"], "task-42");
        assert_eq!(envelope.payload["final_status"], "partial");
        assert_eq!(envelope.payload["retry_count"], 0);
        assert_eq!(envelope.payload["downgrade_count"], 0);
        assert_eq!(envelope.payload["cost"]["input_tokens"], 900);
        assert!(envelope.payload["evidence_coverage"]
            .as_f64()
            .is_some_and(|coverage| (coverage - 0.5).abs() < f64::EPSILON));
    }

    #[test]
    fn scenario_16_custom_policy_override_is_honored_by_engine() {
        let policy = ScenarioPolicy::default_policy().with_rule(
            ScenarioRule::new(
                TaskType::Qa,
                Condition::MissingInfo,
                ScenarioAction::DecideAndRecord,
                "custom override",
            )
            .with_priority(999),
        );
        let engine = ReliabilityEngine::new(policy, MasterCharter::default_charter());
        let decision = engine.decide(TaskType::Qa, Condition::MissingInfo);
        assert_eq!(decision.action, ScenarioAction::DecideAndRecord);
        assert!(decision.rationale.contains("custom override"));
    }

    #[test]
    fn scenario_17_missing_charter_file_degrades_to_default_rules() {
        let engine = ReliabilityEngine::new(
            ScenarioPolicy::default_policy(),
            MasterCharter::load(Path::new("no-such-workspace-for-charter")),
        );
        assert!(engine.charter().is_default_fallback());
        assert!(!engine.charter().principles.is_empty());
        assert!(!engine.charter().prohibitions.is_empty());
        assert!(engine.charter().load_note.is_some());
    }

    #[test]
    fn scenario_18_task_without_declared_contract_is_rejected() {
        let engine = ReliabilityEngine::default();
        let no_criteria = TaskContract::declare("task-1", "没有验收点");
        assert!(matches!(
            engine.begin(no_criteria),
            Err(ContractError::NoCriteria)
        ));
        let duplicate = TaskContract::declare("task-2", "重复验收点")
            .with_criterion("c", "第一条", vec![EvidenceKind::Test])
            .with_criterion("c", "第二条", vec![EvidenceKind::Hash]);
        assert!(matches!(
            engine.begin(duplicate),
            Err(ContractError::DuplicateCriterionId(id)) if id == "c"
        ));
    }
}
