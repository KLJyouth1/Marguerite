//! 任务完成契约（TaskContract）：任务开始前声明「什么算完成 + 需要什么证据」。
//!
//! 结束判定只允许落在四态：`done_verified` / `done_unverified` / `blocked` / `partial`。
//! 判定只看证据，不看「执行是否跑完」——后者只作为审计字段记录，绝不参与成功推断。
//!
//! 证据判据复用 [`crate::governance::completion_gate`] 的 [`VerificationStatus`]：
//! 只有经过完成门禁核验为 `Passed` 的纪录才算「已核验证据」；仅有形状合法的
//! 自述材料只能算「已提交证据」，对应 `done_unverified`。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::governance::completion_gate::{VerificationOutcome, VerificationStatus};
use crate::governance::scenario_policy::Condition;

/// 证据类型：命令输出 / 截图 / 哈希 / 测试。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// 命令输出（必须带退出码与输出摘要）
    CommandOutput,
    /// 截图（必须带路径与尺寸等可核对信息）
    Screenshot,
    /// 哈希（可带期望值做比对）
    Hash,
    /// 测试结果（必须带通过数 / 失败数）
    Test,
}

impl EvidenceKind {
    /// 线格式名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CommandOutput => "command_output",
            Self::Screenshot => "screenshot",
            Self::Hash => "hash",
            Self::Test => "test",
        }
    }

    /// 面向人的中文名称（用于缺口说明）。
    pub fn label(&self) -> &'static str {
        match self {
            Self::CommandOutput => "命令输出",
            Self::Screenshot => "截图",
            Self::Hash => "哈希",
            Self::Test => "测试结果",
        }
    }
}

/// 任务终态（只有四态，禁止新增「大致完成」之类的模糊态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// 全部必需验收点都有已核验证据
    DoneVerified,
    /// 任务已结束，但存在只有自述、未经核验的证据
    DoneUnverified,
    /// 被阻断，且没有任何已核验的验收点
    Blocked,
    /// 部分验收点已核验通过，仍有明确缺口
    Partial,
}

impl TaskStatus {
    /// 线格式名称（与需求中的四态字符串一致）。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DoneVerified => "done_verified",
            Self::DoneUnverified => "done_unverified",
            Self::Blocked => "blocked",
            Self::Partial => "partial",
        }
    }

    /// 只有 `done_verified` 才算成功；`done_unverified` 明确不算。
    pub fn is_success(&self) -> bool {
        matches!(self, Self::DoneVerified)
    }
}

/// 一个验收点：要做什么 + 需要哪几类证据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceCriterion {
    /// 验收点 id（证据按 id 归属）
    pub id: String,
    /// 「什么算完成」的可读描述
    pub description: String,
    /// 至少需要哪几类证据（全部种类都要有证据才算满足）
    pub required_evidence: Vec<EvidenceKind>,
    /// 是否必需（可选验收点影响覆盖率，但不阻断完成）
    pub required: bool,
}

impl AcceptanceCriterion {
    /// 必需验收点。
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        required_evidence: Vec<EvidenceKind>,
    ) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
            required_evidence,
            required: true,
        }
    }

    /// 标记为可选验收点。
    pub fn optional(mut self) -> Self {
        self.required = false;
        self
    }
}

/// 任务契约：开始前必须声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskContract {
    pub task_id: String,
    pub goal: String,
    pub criteria: Vec<AcceptanceCriterion>,
}

impl TaskContract {
    /// 声明任务与目标；验收点通过 [`Self::with_criterion`] 追加。
    pub fn declare(task_id: impl Into<String>, goal: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            goal: goal.into(),
            criteria: Vec::new(),
        }
    }

    /// 追加一个验收点。
    pub fn with_acceptance(mut self, criterion: AcceptanceCriterion) -> Self {
        self.criteria.push(criterion);
        self
    }

    /// 追加一个必需验收点。
    pub fn with_criterion(
        mut self,
        id: impl Into<String>,
        description: impl Into<String>,
        required_evidence: Vec<EvidenceKind>,
    ) -> Self {
        self.criteria
            .push(AcceptanceCriterion::new(id, description, required_evidence));
        self
    }

    /// 校验契约是否可执行（任务开始前的强制声明）。
    pub fn validate(&self) -> Result<(), ContractError> {
        if self.task_id.trim().is_empty() {
            return Err(ContractError::EmptyTaskId);
        }
        if self.goal.trim().is_empty() {
            return Err(ContractError::EmptyGoal);
        }
        if self.criteria.is_empty() {
            return Err(ContractError::NoCriteria);
        }
        let mut seen = BTreeSet::new();
        let mut required = 0;
        for criterion in &self.criteria {
            if criterion.id.trim().is_empty() {
                return Err(ContractError::EmptyCriterionId);
            }
            if !seen.insert(criterion.id.as_str()) {
                return Err(ContractError::DuplicateCriterionId(criterion.id.clone()));
            }
            if criterion.description.trim().is_empty() {
                return Err(ContractError::EmptyCriterionDescription(
                    criterion.id.clone(),
                ));
            }
            if criterion.required_evidence.is_empty() {
                return Err(ContractError::MissingEvidenceKinds(criterion.id.clone()));
            }
            if criterion.required {
                required += 1;
            }
        }
        if required == 0 {
            return Err(ContractError::NoRequiredCriterion);
        }
        Ok(())
    }

    /// 结束判定：只根据证据与阻断原因落四态；`execution_completed` 不参与判定。
    pub fn assess(&self, input: CompletionInput<'_>) -> CompletionAssessment {
        let mut assessments = Vec::with_capacity(self.criteria.len());
        let mut gaps = Vec::new();

        for criterion in &self.criteria {
            let mut available_kinds = Vec::new();
            let mut verified_kinds = Vec::new();
            let mut evidence_count = 0usize;

            for record in input.evidence {
                if record.criterion_id.as_str() != criterion.id {
                    continue;
                }
                evidence_count += 1;
                if !criterion.required_evidence.contains(&record.kind) {
                    continue;
                }
                if record.is_admissible() && !available_kinds.contains(&record.kind) {
                    available_kinds.push(record.kind);
                }
                if record.is_verified() && !verified_kinds.contains(&record.kind) {
                    verified_kinds.push(record.kind);
                }
            }

            let missing_kinds: Vec<EvidenceKind> = criterion
                .required_evidence
                .iter()
                .copied()
                .filter(|kind| !available_kinds.contains(kind))
                .collect();
            let unverified_kinds: Vec<EvidenceKind> = criterion
                .required_evidence
                .iter()
                .copied()
                .filter(|kind| available_kinds.contains(kind) && !verified_kinds.contains(kind))
                .collect();

            let satisfied = !criterion.required_evidence.is_empty()
                && criterion
                    .required_evidence
                    .iter()
                    .all(|kind| verified_kinds.contains(kind));
            let claimed = !criterion.required_evidence.is_empty()
                && criterion
                    .required_evidence
                    .iter()
                    .all(|kind| available_kinds.contains(kind));

            if criterion.required && (!missing_kinds.is_empty() || !unverified_kinds.is_empty()) {
                let reason = if !missing_kinds.is_empty() {
                    format!("缺少声明证据: {}", join_kinds(&missing_kinds))
                } else {
                    format!("证据未通过核验: {}", join_kinds(&unverified_kinds))
                };
                gaps.push(Gap {
                    criterion_id: criterion.id.clone(),
                    description: criterion.description.clone(),
                    missing_evidence: missing_kinds.clone(),
                    reason,
                });
            }

            assessments.push(CriterionAssessment {
                id: criterion.id.clone(),
                description: criterion.description.clone(),
                required: criterion.required,
                satisfied,
                claimed,
                missing_kinds,
                unverified_kinds,
                evidence_count,
            });
        }

        let required_total = assessments.iter().filter(|a| a.required).count();
        let verified_required = assessments
            .iter()
            .filter(|a| a.required && a.satisfied)
            .count();
        let all_verified = required_total > 0 && verified_required == required_total;
        let all_claimed =
            required_total > 0 && assessments.iter().filter(|a| a.required).all(|a| a.claimed);

        let status = if all_verified {
            TaskStatus::DoneVerified
        } else if !input.blockers.is_empty() && verified_required == 0 {
            TaskStatus::Blocked
        } else if !input.blockers.is_empty() {
            TaskStatus::Partial
        } else if all_claimed {
            TaskStatus::DoneUnverified
        } else if verified_required > 0 {
            TaskStatus::Partial
        } else {
            TaskStatus::Blocked
        };

        let mut explanation = match status {
            TaskStatus::DoneVerified => {
                format!("{required_total} 个必需验收点全部有已核验证据")
            }
            TaskStatus::DoneUnverified => {
                "任务已结束，但必需验收点中仍有未核验证据；不能视为成功".to_string()
            }
            TaskStatus::Partial => {
                format!(
                    "{verified_required} / {required_total} 个必需验收点已核验通过，其余存在缺口"
                )
            }
            TaskStatus::Blocked => {
                if input.blockers.is_empty() {
                    "没有任何必需验收点取得可核验证据".to_string()
                } else {
                    format!(
                        "任务被阻断（{}），且没有可核验的验收点",
                        join_conditions(input.blockers)
                    )
                }
            }
        };
        if !input.blockers.is_empty() && status != TaskStatus::DoneVerified {
            explanation.push_str(&format!("；阻断原因: {}", join_conditions(input.blockers)));
        }
        if input.execution_completed && !status.is_success() {
            explanation.push_str("；执行已跑完，但完成判定只看证据，不把「跑完」当作成功");
        }

        let evidence_total = input.evidence.len();
        let verified_evidence_total = input.evidence.iter().filter(|e| e.is_verified()).count();
        let criteria_with_verified = self
            .criteria
            .iter()
            .filter(|c| {
                input
                    .evidence
                    .iter()
                    .any(|e| e.criterion_id.as_str() == c.id && e.is_verified())
            })
            .count();
        let criteria_with_any = self
            .criteria
            .iter()
            .filter(|c| {
                input
                    .evidence
                    .iter()
                    .any(|e| e.criterion_id.as_str() == c.id && e.is_admissible())
            })
            .count();

        CompletionAssessment {
            task_id: self.task_id.clone(),
            status,
            explanation,
            criteria: assessments,
            gaps,
            evidence_coverage: ratio(criteria_with_verified, self.criteria.len()),
            claimed_coverage: ratio(criteria_with_any, self.criteria.len()),
            blockers: input.blockers.to_vec(),
            execution_completed: input.execution_completed,
            evidence_total,
            verified_evidence_total,
        }
    }
}

/// 一组已经收集到的证据 + 阻断原因 + 执行是否跑完。
///
/// `execution_completed` 故意作为输入的一部分保留：它让调用方可以明确申报
/// 「任务跑完了」，同时由引擎证明该字段不会把 `blocked` 抬成成功。
pub struct CompletionInput<'a> {
    pub evidence: &'a [EvidenceRecord],
    pub blockers: &'a [Condition],
    pub execution_completed: bool,
}

impl<'a> CompletionInput<'a> {
    /// 只有证据的输入（执行未申报跑完、无阻断）。
    pub fn evidence_only(evidence: &'a [EvidenceRecord]) -> Self {
        Self {
            evidence,
            blockers: &[],
            execution_completed: false,
        }
    }
}

/// 证据产出方式（决定它能不能算「异体验证」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceMethod {
    /// 执行者自检（stat / 重新哈希等）：只证明「产物存在且形状合法」，
    /// 不能证明「任务语义已完成」，因此不得标成 `Passed`。
    ExecutorSelfCheck,
    /// 独立复核者重放：只拿工件路径、可复现命令与期望断言，重新读取/重算。
    IndependentReplay,
    /// 独立模型评审：复核者只拿复核包（不含执行者自述）。
    ModelReview,
}

/// 证据来源：谁产的、用什么方法、是否与执行者是同一主体。
///
/// 「异体」判定（[`Self::is_independent_verifier`]）至少满足一条：
/// - 复核者与执行者不是同一主体，且未拿到执行者的自述结论；
/// - 复核者使用不同模型或不同 provider；
/// - 同一模型但复核者在独立上下文中（只看工件/命令/断言）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceOrigin {
    /// 产出者 id（执行器或复核者）。
    pub producer: String,
    /// 本回合执行者 id（真正写产物的主体）。
    pub executor: String,
    /// 产出方式。
    pub method: EvidenceMethod,
    /// 方法细节（如 `stat+sha256` / `rehash_and_replay` / `review_packet`）。
    pub method_detail: String,
    /// 复核者使用的模型 id（执行器自检为 `None`）。
    pub model_id: Option<String>,
    /// 复核者使用的 provider（执行器自检为 `None`）。
    pub provider: Option<String>,
    /// 执行者使用的模型 id（用于异体判定）。
    pub executor_model_id: Option<String>,
    /// 执行者使用的 provider（用于异体判定）。
    pub executor_provider: Option<String>,
    /// 复核者是否在独立上下文（只看工件路径/命令/断言）。
    pub independent_context: bool,
    /// 复核者是否看不到执行者的「我已完成」自述结论。
    pub blind_to_executor_claim: bool,
}

impl EvidenceOrigin {
    /// 执行器自检来源：与执行者同一主体，永不满足异体条件。
    pub fn executor_self_check(
        executor: impl Into<String>,
        method_detail: impl Into<String>,
    ) -> Self {
        let executor = executor.into();
        Self {
            producer: executor.clone(),
            executor,
            method: EvidenceMethod::ExecutorSelfCheck,
            method_detail: method_detail.into(),
            model_id: None,
            provider: None,
            executor_model_id: None,
            executor_provider: None,
            independent_context: false,
            blind_to_executor_claim: false,
        }
    }

    /// 独立重放来源（机械复核：只读工件/命令，不看执行者自述）。
    pub fn independent_replay(
        verifier: impl Into<String>,
        executor: impl Into<String>,
        method_detail: impl Into<String>,
    ) -> Self {
        Self {
            producer: verifier.into(),
            executor: executor.into(),
            method: EvidenceMethod::IndependentReplay,
            method_detail: method_detail.into(),
            model_id: None,
            provider: None,
            executor_model_id: None,
            executor_provider: None,
            independent_context: true,
            blind_to_executor_claim: true,
        }
    }

    /// 独立模型评审来源。
    pub fn model_review(
        verifier: impl Into<String>,
        executor: impl Into<String>,
        model_id: impl Into<String>,
        provider: impl Into<String>,
        executor_model_id: Option<String>,
        executor_provider: Option<String>,
        method_detail: impl Into<String>,
    ) -> Self {
        Self {
            producer: verifier.into(),
            executor: executor.into(),
            method: EvidenceMethod::ModelReview,
            method_detail: method_detail.into(),
            model_id: Some(model_id.into()),
            provider: Some(provider.into()),
            executor_model_id,
            executor_provider,
            independent_context: true,
            blind_to_executor_claim: true,
        }
    }

    /// 是否与执行者同一主体。
    pub fn same_as_executor(&self) -> bool {
        self.producer.trim().is_empty() || self.producer == self.executor
    }

    /// 是否满足「异体验证」硬条件。
    pub fn is_independent_verifier(&self) -> bool {
        if self.same_as_executor() {
            return false;
        }
        // 复核者必须看不到执行者的自述结论；否则「独立」只是名义上的。
        if !self.blind_to_executor_claim {
            return false;
        }
        let different_model = match (&self.model_id, &self.executor_model_id) {
            (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
            _ => false,
        };
        let different_provider = match (&self.provider, &self.executor_provider) {
            (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
            _ => false,
        };
        different_model || different_provider || self.independent_context
    }
}

/// 单条证据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub criterion_id: String,
    pub kind: EvidenceKind,
    /// 命令文本 / 截图路径 / 算法名 / 测试套件名
    pub reference: String,
    /// 输出摘要 / 尺寸 / 摘要值 / 通过数说明
    pub observed: String,
    /// 命令退出码（仅 CommandOutput）
    pub exit_code: Option<i32>,
    /// 测试通过数（仅 Test）
    pub passed: Option<u64>,
    /// 测试失败数（仅 Test）
    pub failed: Option<u64>,
    /// 哈希期望值（仅 Hash，可选）
    pub expected: Option<String>,
    /// 完成门禁的核验结论（None = 仅有自述、尚未核验）
    pub verification: Option<VerificationStatus>,
    /// 备注（通常来自门禁 message）
    pub note: Option<String>,
    /// 证据来源（谁产的、用什么方法、是否异体）；旧数据缺省为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<EvidenceOrigin>,
}

impl EvidenceRecord {
    /// 命令输出证据。
    pub fn command(
        criterion_id: impl Into<String>,
        command: impl Into<String>,
        exit_code: i32,
        output_excerpt: impl Into<String>,
    ) -> Self {
        Self {
            criterion_id: criterion_id.into(),
            kind: EvidenceKind::CommandOutput,
            reference: command.into(),
            observed: output_excerpt.into(),
            exit_code: Some(exit_code),
            passed: None,
            failed: None,
            expected: None,
            verification: None,
            note: None,
            origin: None,
        }
    }

    /// 截图证据。
    pub fn screenshot(
        criterion_id: impl Into<String>,
        path: impl Into<String>,
        dimensions: impl Into<String>,
    ) -> Self {
        Self {
            criterion_id: criterion_id.into(),
            kind: EvidenceKind::Screenshot,
            reference: path.into(),
            observed: dimensions.into(),
            exit_code: None,
            passed: None,
            failed: None,
            expected: None,
            verification: None,
            note: None,
            origin: None,
        }
    }

    /// 哈希证据；`expected` 提供时会做大小写不敏感的等值比对。
    pub fn hash(
        criterion_id: impl Into<String>,
        algorithm: impl Into<String>,
        digest: impl Into<String>,
        expected: Option<&str>,
    ) -> Self {
        Self {
            criterion_id: criterion_id.into(),
            kind: EvidenceKind::Hash,
            reference: algorithm.into(),
            observed: digest.into(),
            exit_code: None,
            passed: None,
            failed: None,
            expected: expected.map(str::to_string),
            verification: None,
            note: None,
            origin: None,
        }
    }

    /// 测试结果证据。
    pub fn test(
        criterion_id: impl Into<String>,
        suite: impl Into<String>,
        passed: u64,
        failed: u64,
    ) -> Self {
        Self {
            criterion_id: criterion_id.into(),
            kind: EvidenceKind::Test,
            reference: suite.into(),
            observed: format!("passed={passed} failed={failed}"),
            exit_code: None,
            passed: Some(passed),
            failed: Some(failed),
            expected: None,
            verification: None,
            note: None,
            origin: None,
        }
    }

    /// 附加完成门禁结论（直接复用 `VerificationStatus` 的判据）。
    pub fn apply_gate_outcome(mut self, outcome: &VerificationOutcome) -> Self {
        self.verification = Some(outcome.status);
        if self.note.is_none() {
            self.note = Some(outcome.message.clone());
        }
        self
    }

    /// 直接指定核验状态（供门禁外的独立核验器使用）。
    pub fn with_verification(mut self, status: VerificationStatus) -> Self {
        self.verification = Some(status);
        self
    }

    /// 附加证据来源（谁产的、什么方法、是否异体）。
    pub fn with_origin(mut self, origin: EvidenceOrigin) -> Self {
        self.origin = Some(origin);
        self
    }

    /// 执行者是否**自证通过**（有 `Passed` 结论但与执行者同一主体）。
    ///
    /// 硬门据此给出明确拒绝理由，而不是静默把它当成普通未核验证据。
    pub fn is_executor_self_passed(&self) -> bool {
        self.verification == Some(VerificationStatus::Passed)
            && self
                .origin
                .as_ref()
                .is_some_and(EvidenceOrigin::same_as_executor)
    }

    /// 证据形状是否合法（有实际内容、非空引用、命令成功、测试无失败）。
    pub fn is_admissible(&self) -> bool {
        match self.kind {
            EvidenceKind::CommandOutput => {
                !self.reference.trim().is_empty()
                    && self.exit_code == Some(0)
                    && !self.observed.trim().is_empty()
            }
            EvidenceKind::Screenshot => {
                !self.reference.trim().is_empty() && !self.observed.trim().is_empty()
            }
            EvidenceKind::Hash => {
                let digest = self.observed.trim();
                !self.reference.trim().is_empty()
                    && digest.chars().count() >= 8
                    && match self.expected.as_deref() {
                        Some(expected) => expected.trim().eq_ignore_ascii_case(digest),
                        None => true,
                    }
            }
            EvidenceKind::Test => self.passed.unwrap_or(0) > 0 && self.failed == Some(0),
        }
    }

    /// 是否「已核验证据」：形状合法 + 完成门禁结论为 `Passed` + **来源必须是异体复核者**。
    ///
    /// 执行器自己的 `Passed`（或没有来源的 `Passed`）一律不算——这是「不许自证」的硬门。
    pub fn is_verified(&self) -> bool {
        self.is_admissible()
            && self.verification == Some(VerificationStatus::Passed)
            && self
                .origin
                .as_ref()
                .is_some_and(EvidenceOrigin::is_independent_verifier)
    }
}

/// 单个验收点的判定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionAssessment {
    pub id: String,
    pub description: String,
    pub required: bool,
    /// 全部声明证据种类都已核验
    pub satisfied: bool,
    /// 全部声明证据种类都至少有一份形状合法的证据
    pub claimed: bool,
    pub missing_kinds: Vec<EvidenceKind>,
    pub unverified_kinds: Vec<EvidenceKind>,
    pub evidence_count: usize,
}

/// 缺口：哪个验收点、缺什么证据、为什么算缺口。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub criterion_id: String,
    pub description: String,
    pub missing_evidence: Vec<EvidenceKind>,
    pub reason: String,
}

/// 任务完成判定结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompletionAssessment {
    pub task_id: String,
    pub status: TaskStatus,
    /// 面向人的判定说明（含阻断原因）
    pub explanation: String,
    pub criteria: Vec<CriterionAssessment>,
    pub gaps: Vec<Gap>,
    /// 有已核验证据的验收点 / 全部声明验收点
    pub evidence_coverage: f64,
    /// 有形状合法证据的验收点 / 全部声明验收点
    pub claimed_coverage: f64,
    pub blockers: Vec<Condition>,
    /// 仅审计：执行是否跑完，不参与状态判定
    pub execution_completed: bool,
    pub evidence_total: usize,
    pub verified_evidence_total: usize,
}

/// 契约声明错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContractError {
    #[error("任务 id 不能为空")]
    EmptyTaskId,
    #[error("任务目标不能为空")]
    EmptyGoal,
    #[error("任务契约必须至少声明一个验收点")]
    NoCriteria,
    #[error("任务契约必须至少声明一个必需验收点")]
    NoRequiredCriterion,
    #[error("验收点 id 不能为空")]
    EmptyCriterionId,
    #[error("验收点 `{0}` 缺少完成描述")]
    EmptyCriterionDescription(String),
    #[error("验收点 id 重复: {0}")]
    DuplicateCriterionId(String),
    #[error("验收点 `{0}` 未声明任何证据类型")]
    MissingEvidenceKinds(String),
}

fn join_kinds(kinds: &[EvidenceKind]) -> String {
    kinds
        .iter()
        .map(EvidenceKind::label)
        .collect::<Vec<_>>()
        .join("、")
}

fn join_conditions(conditions: &[Condition]) -> String {
    conditions
        .iter()
        .map(Condition::label)
        .collect::<Vec<_>>()
        .join("、")
}

fn ratio(part: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let value = part as f64 / total as f64;
    (value * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass() -> VerificationStatus {
        VerificationStatus::Passed
    }

    #[test]
    fn empty_contract_is_rejected() {
        let contract = TaskContract::declare("t", "g");
        assert!(matches!(
            contract.validate(),
            Err(ContractError::NoCriteria)
        ));
    }

    #[test]
    fn command_with_nonzero_exit_is_not_admissible() {
        let record =
            EvidenceRecord::command("c1", "cargo check", 1, "error").with_verification(pass());
        assert!(!record.is_admissible());
        assert!(!record.is_verified());
    }

    #[test]
    fn test_with_failure_is_not_admissible() {
        let record = EvidenceRecord::test("c1", "suite", 9, 1).with_verification(pass());
        assert!(!record.is_admissible());
    }

    #[test]
    fn hash_mismatch_is_not_admissible() {
        let record =
            EvidenceRecord::hash("c1", "sha256", "aaaaaaaaaaaaaaaa", Some("bbbbbbbbbbbbbbbb"));
        assert!(!record.is_admissible());
    }

    #[test]
    fn execution_completed_does_not_upgrade_status() {
        let contract = TaskContract::declare("t", "g").with_criterion(
            "c1",
            "构建通过",
            vec![EvidenceKind::CommandOutput],
        );
        let assessment = contract.assess(CompletionInput {
            evidence: &[],
            blockers: &[],
            execution_completed: true,
        });
        assert_eq!(assessment.status, TaskStatus::Blocked);
        assert!(assessment.execution_completed);
        assert!(assessment.explanation.contains("不把「跑完」当作成功"));
    }
}
