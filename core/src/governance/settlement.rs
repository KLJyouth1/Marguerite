//! 回合终态收口：四态判定 + 不可绕过的「成功必须有证据」断言 + 按会话查询的事件台账。
//!
//! # 为什么单测绕不过
//!
//! `done_verified` 的判定**只有一个入口**（[`settle_turn`] → [`TaskContract::assess`] →
//! [`VerifiedTerminal::new`]）。`VerifiedTerminal::new` 是生产代码里的硬门：
//! 只要有人试图在不带任何已核验证据的情况下产出 `done_verified`，它返回
//! [`TerminalContradiction`]，调用方必须回退/阻断——单测无法「跳过它」，因为
//! 生产路径的唯一结算入口 [`settle_turn`] 必须经过这个门。
//!
//! # 证据来源
//!
//! 编队路径的证据来自 `team::real_executor`：真实写类工具执行成功后，执行器**自己**
//! 重新 stat + sha256 产物，生成 `Hash` 证据；命令输出同理。`NodeOutcome::Done`
//! 或 `Verdict.code == "pass"` 永不参与成功推断。

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::events::EventBus;
use crate::governance::quality_metrics::{CostMetrics, QualityMetrics};
use crate::governance::task_contract::{

    CompletionAssessment, CompletionInput, EvidenceKind, EvidenceRecord, TaskContract, TaskStatus,
};

/// 编队路径的产物验收点 id（证据按它归属）。
pub const TURN_ARTIFACT_CRITERION: &str = "turn.artifact";

/// 一次回合的终态结算。
#[derive(Debug, Clone)]
pub struct TerminalSettlement {
    /// 四态之一。
    pub status: TaskStatus,
    /// 完整判定（含缺口与解释）。
    pub assessment: CompletionAssessment,
    /// 质量指标（直接可发 `governance.quality_metrics`）。
    pub metrics: QualityMetrics,
}

impl TerminalSettlement {
    /// 是否成功（只有 `done_verified`）。
    pub fn is_success(&self) -> bool {
        self.status.is_success()
    }

    /// 事件信封（`Status` + `kind=governance.quality_metrics`）。
    pub fn envelope(&self, session: &str) -> crate::events::Envelope {
        self.metrics.to_envelope(session)
    }

    /// 记录进按会话可查的台账，并发布到事件总线。
    pub fn publish(&self, bus: Option<&EventBus>, session: &str) {
        record(session, self.metrics.to_payload());
        if let Some(bus) = bus {
            bus.publish(self.envelope(session));
        }
    }
}

/// 回合终态结算：只依据证据落四态。
///
/// `execution_completed` 恒为 `true`（调用点就是回合结束），但按契约它**不参与**
/// 成功判定——这正是「跑完 ≠ 成功」的断言在这条路径上的落地。
pub fn settle_turn(
    task_id: &str,
    evidence: &[EvidenceRecord],
    steps: u32,
    retries: u32,
    downgrades: u32,
    cost: CostMetrics,
) -> Result<TerminalSettlement, TerminalContradiction> {
    let contract = TaskContract::declare(task_id, "回合终态（四态收口）").with_criterion(
        TURN_ARTIFACT_CRITERION,
        "真实产物已落盘并通过哈希核验（或真实命令输出通过核验）",
        vec![EvidenceKind::Hash],
    );
    let assessment = contract.assess(CompletionInput {
        evidence,
        blockers: &[],
        execution_completed: true,
    });
    // 生产路径必经的硬门：没有已核验证据，就不允许出现 done_verified。
    // 并且「已核验」现在要求来源是异体复核者（执行器自证不算）。
    let guard = VerifiedTerminal::from_evidence(&assessment, evidence)?;
    let metrics = QualityMetrics::from_assessment(&assessment)
        .with_steps(steps)
        .with_retry_count(retries)
        .with_downgrade_count(downgrades)
        .with_cost(cost);
    Ok(TerminalSettlement {
        status: guard.status(),
        assessment,
        metrics,
    })
}

/// 终态与证据矛盾的具体原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalContradictionReason {
    /// `done_verified` 但没有任何已核验证据。
    NoVerifiedEvidence,
    /// `done_verified` 但有「已核验」计数，却没有一条来自异体复核者的证据
    /// （典型：执行器自己把哈希标成 `Passed`）。
    NoIndependentVerifier,
}

/// 终态与证据矛盾（`done_verified` 但没有任何已核验证据）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "终态矛盾：done_verified 没有任何已核验证据（task={task_id}，原因={reason:?}）。\
     成功只能由证据推出，不能由执行完成或 verdict=pass 推出。"
)]
pub struct TerminalContradiction {
    /// 任务 id。
    pub task_id: String,
    /// 具体原因。
    pub reason: TerminalContradictionReason,
}

/// 「done_verified 必有异体验证证据」的硬门。
#[derive(Debug, Clone, Copy)]
pub struct VerifiedTerminal {
    status: TaskStatus,
}

impl VerifiedTerminal {
    /// 构造即校验：`done_verified` 必须至少有 1 条已核验证据。
    ///
    /// 返回 `Err` 时调用方必须回退或落 `blocked`；这是生产路径必经的门，
    /// 不是只在单测里成立的断言。
    pub fn new(
        assessment: &CompletionAssessment,
    ) -> Result<Self, TerminalContradiction> {
        if assessment.status == TaskStatus::DoneVerified && assessment.verified_evidence_total == 0
        {
            return Err(TerminalContradiction {
                task_id: assessment.task_id.clone(),
                reason: TerminalContradictionReason::NoVerifiedEvidence,
            });
        }
        Ok(Self {
            status: assessment.status,
        })
    }

    /// 更严格的硬门：除「有已核验证据」外，还要求至少一条证据的来源是
    /// **异体复核者**（与执行者不同主体，且看不到执行者自述）。
    ///
    /// 这直接拒绝「执行器自己标 Passed」的负样本：即使调用方伪造了
    /// `verified_evidence_total > 0`，只要证据记录本身没有异体来源，
    /// 门也不放行。
    pub fn from_evidence(
        assessment: &CompletionAssessment,
        evidence: &[EvidenceRecord],
    ) -> Result<Self, TerminalContradiction> {
        let guard = Self::new(assessment)?;
        if assessment.status == TaskStatus::DoneVerified {
            let independent = evidence.iter().any(EvidenceRecord::is_verified);
            if !independent {
                // 区分「自证」与「完全没证据」：前者给出可诊断的专门原因。
                let self_passed = evidence
                    .iter()
                    .any(EvidenceRecord::is_executor_self_passed);
                let reason = if self_passed {
                    TerminalContradictionReason::NoIndependentVerifier
                } else {
                    TerminalContradictionReason::NoVerifiedEvidence
                };
                return Err(TerminalContradiction {
                    task_id: assessment.task_id.clone(),
                    reason,
                });
            }
        }
        Ok(guard)
    }

    /// 校验通过的终态。
    pub fn status(self) -> TaskStatus {
        self.status
    }
}

/// 一条可查询的治理/编队事件。
#[derive(Debug, Clone)]
struct GovernanceEvent {
    session: String,
    kind: String,
    payload: Value,
    at_ms: i64,
}

fn log() -> &'static Mutex<VecDeque<GovernanceEvent>> {
    static LOG: OnceLock<Mutex<VecDeque<GovernanceEvent>>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(VecDeque::with_capacity(512)))
}

/// 记录一条事件（有界 512，超出丢最旧）。
pub fn record(session: &str, payload: Value) {
    let kind = payload
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let mut events = log().lock().unwrap_or_else(|e| e.into_inner());
    if events.len() >= 512 {
        events.pop_front();
    }
    events.push_back(GovernanceEvent {
        session: session.to_string(),
        kind,
        payload,
        at_ms: chrono::Utc::now().timestamp_millis(),
    });
}

/// 按会话（可选）与 kind 前缀查询（RPC `governance.events` 的唯一数据源）。
///
/// `kinds` 为空表示不过滤。返回 `{ session, count, events: [{session, kind, at, payload}] }`。
pub fn query(session: Option<&str>, kinds: &[String], limit: usize) -> Value {
    let limit = limit.clamp(MIN_SETTLEMENT_LIMIT, MAX_SETTLEMENT_LIMIT);
    let events = log().lock().unwrap_or_else(|e| e.into_inner());
    let mut matched: Vec<Value> = events
        .iter()
        .rev()
        .filter(|event| match session {
            Some(s) => event.session == s,
            None => true,
        })
        .filter(|event| {
            kinds.is_empty()
                || kinds
                    .iter()
                    .any(|prefix| event.kind == *prefix || event.kind.starts_with(prefix))
        })
        .take(limit)
        .map(|event| {
            json!({
                "session": event.session,
                "kind": event.kind,
                "at": event.at_ms,
                "payload": event.payload,
            })
        })
        .collect();
    matched.reverse();
    json!({
        "session": session,
        "count": matched.len(),
        "events": matched,
    })
}

/// 清空台账（仅测试用；生产没有清空入口）。
#[cfg(test)]
pub fn clear_log() {
    log().lock().unwrap_or_else(|e| e.into_inner()).clear();
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 结算列表条数上下界。
const MIN_SETTLEMENT_LIMIT: usize = 1;
const MAX_SETTLEMENT_LIMIT: usize = 200;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governance::completion_gate::VerificationStatus;

    fn verified_hash() -> EvidenceRecord {
        let mut record = EvidenceRecord::hash(
            TURN_ARTIFACT_CRITERION,
            "sha256",
            "abcdef0123456789",
            Some("abcdef0123456789"),
        );
        record.reference = "artifacts/out.txt:sha256".to_string();
        record
            .with_origin(
                crate::governance::task_contract::EvidenceOrigin::independent_replay(
                    "verifier:test",
                    "executor:test",
                    "test_replay",
                ),
            )
            .with_verification(VerificationStatus::Passed)
    }

    #[test]
    fn no_evidence_is_blocked_even_when_execution_completed() {
        let settlement =
            settle_turn("turn-1", &[], 3, 0, 0, CostMetrics::default()).expect("无证据不会矛盾");
        assert_eq!(settlement.status, TaskStatus::Blocked);
        assert!(settlement.assessment.execution_completed);
        assert!(settlement
            .assessment
            .explanation
            .contains("不把「跑完」当作成功"));
        assert!(settlement.metrics.evidence_coverage.abs() < f64::EPSILON);
    }

    #[test]
    fn verified_hash_is_done_verified() {
        let settlement = settle_turn(
            "turn-2",
            &[verified_hash()],
            2,
            1,
            0,
            CostMetrics {
                input_tokens: 10,
                output_tokens: 5,
                estimated_usd: 0.001,
            },
        )
        .expect("有已核验证据应放行");
        assert_eq!(settlement.status, TaskStatus::DoneVerified);
        assert_eq!(settlement.metrics.verified_evidence, 1);
        assert_eq!(settlement.metrics.steps, 2);
        assert_eq!(settlement.metrics.retry_count, 1);
    }

    #[test]
    fn claimed_but_unverified_hash_is_not_success() {
        let record = EvidenceRecord::hash(
            TURN_ARTIFACT_CRITERION,
            "sha256",
            "abcdef0123456789",
            Some("abcdef0123456789"),
        );
        let settlement =
            settle_turn("turn-3", &[record], 1, 0, 0, CostMetrics::default()).expect("应可结算");
        assert_eq!(settlement.status, TaskStatus::DoneUnverified);
        assert!(!settlement.is_success());
    }

    #[test]
    fn guard_rejects_forged_done_verified_without_evidence() {
        use crate::governance::task_contract::{CriterionAssessment, Gap};
        let forged = CompletionAssessment {
            task_id: "forged".to_string(),
            status: TaskStatus::DoneVerified,
            explanation: "伪造的成功".to_string(),
            criteria: vec![CriterionAssessment {
                id: TURN_ARTIFACT_CRITERION.to_string(),
                description: "x".to_string(),
                required: true,
                satisfied: true,
                claimed: true,
                missing_kinds: Vec::new(),
                unverified_kinds: Vec::new(),
                evidence_count: 0,
            }],
            gaps: Vec::<Gap>::new(),
            evidence_coverage: 1.0,
            claimed_coverage: 1.0,
            blockers: Vec::new(),
            execution_completed: true,
            evidence_total: 0,
            verified_evidence_total: 0,
        };
        let bad = forged.clone();
        let rejected = VerifiedTerminal::new(&bad);
        assert!(rejected.is_err(), "无证据的 done_verified 必须被生产硬门拒绝");
        assert_eq!(
            rejected.unwrap_err().task_id,
            "forged",
            "拒绝理由必须能定位任务"
        );
        assert_eq!(
            VerifiedTerminal::new(&CompletionAssessment {
                status: TaskStatus::Blocked,
                ..forged
            })
            .expect("blocked 不是矛盾")
            .status(),
            TaskStatus::Blocked
        );
    }

    #[test]
    fn event_log_queries_by_session_and_kind() {
        // 用唯一会话名隔离并行测试：不做全局清空（清空会与其它测试并发打架）。
        let session = format!("settle-log-{}", uuid::Uuid::new_v4());
        record(
            &session,
            json!({"kind": "team.dispatch.decided", "data": {"width": 2}}),
        );
        record(
            &session,
            json!({"kind": "governance.quality_metrics", "final_status": "blocked"}),
        );
        let a = query(Some(&session), &["team.".to_string()], 50);
        assert_eq!(a["count"], 1);
        assert_eq!(a["events"][0]["kind"], "team.dispatch.decided");
        let all_a = query(Some(&session), &[], 50);
        assert_eq!(all_a["count"], 2);
        let gov = query(Some(&session), &["governance.".to_string()], 50);
        assert_eq!(gov["count"], 1);
    }
}
