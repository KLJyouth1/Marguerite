//! 质量指标（QualityMetrics）：每次任务产出的可观测结构化数据。
//!
//! 指标本身不落库：它被序列化为 **`EventType::Status` + `kind`** 信封
//! （与仓库既有的 `usage.accumulated` / `mode.changed` 约定一致），
//! 由调用方通过 [`QualityMetrics::emit`] 发到事件总线；测试与离线场景可只取
//! [`QualityMetrics::to_envelope`]。

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::events::{Envelope, EventBus, EventType};
use crate::governance::task_contract::{CompletionAssessment, TaskStatus};

/// 质量指标事件的 `kind`。
pub const QUALITY_METRICS_KIND: &str = "governance.quality_metrics";

/// 成本。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CostMetrics {
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// 估算美元成本（未知时为 0.0，不代表免费）
    pub estimated_usd: f64,
}

impl CostMetrics {
    /// 总 token 数。
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }
}

/// 一次任务的完整质量指标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub task_id: String,
    /// 声明的验收点中有多少真有已核验证据（0.0 ~ 1.0）
    pub evidence_coverage: f64,
    /// 重试次数（总尝试数 - 1）
    pub retry_count: u32,
    /// 执行步数
    pub steps: u32,
    pub cost: CostMetrics,
    /// 降级次数
    pub downgrade_count: u32,
    /// 四态终态
    pub final_status: TaskStatus,
    /// 缺口数量
    pub gap_count: u32,
    pub total_evidence: u32,
    pub verified_evidence: u32,
}

impl QualityMetrics {
    /// 从完成判定生成基础指标（重试 / 步数 / 成本 / 降级由调用方补齐）。
    pub fn from_assessment(assessment: &CompletionAssessment) -> Self {
        Self {
            task_id: assessment.task_id.clone(),
            evidence_coverage: assessment.evidence_coverage,
            retry_count: 0,
            steps: 0,
            cost: CostMetrics::default(),
            downgrade_count: 0,
            final_status: assessment.status,
            gap_count: assessment.gaps.len() as u32,
            total_evidence: assessment.evidence_total as u32,
            verified_evidence: assessment.verified_evidence_total as u32,
        }
    }

    /// 设置重试次数。
    pub fn with_retry_count(mut self, retry_count: u32) -> Self {
        self.retry_count = retry_count;
        self
    }

    /// 设置执行步数。
    pub fn with_steps(mut self, steps: u32) -> Self {
        self.steps = steps;
        self
    }

    /// 设置成本。
    pub fn with_cost(mut self, cost: CostMetrics) -> Self {
        self.cost = cost;
        self
    }

    /// 设置降级次数。
    pub fn with_downgrade_count(mut self, downgrade_count: u32) -> Self {
        self.downgrade_count = downgrade_count;
        self
    }

    /// 结构化事件负载。
    pub fn to_payload(&self) -> serde_json::Value {
        json!({
            "kind": QUALITY_METRICS_KIND,
            "task_id": self.task_id,
            "evidence_coverage": self.evidence_coverage,
            "retry_count": self.retry_count,
            "steps": self.steps,
            "cost": {
                "input_tokens": self.cost.input_tokens,
                "output_tokens": self.cost.output_tokens,
                "estimated_usd": self.cost.estimated_usd,
            },
            "downgrade_count": self.downgrade_count,
            "final_status": self.final_status.as_str(),
            "gap_count": self.gap_count,
            "total_evidence": self.total_evidence,
            "verified_evidence": self.verified_evidence,
        })
    }

    /// 包装为事件信封（复用现有 `Status` 事件约定）。
    pub fn to_envelope(&self, session: &str) -> Envelope {
        Envelope::new(
            EventType::Status,
            // status-kind: governance.quality_metrics
            self.to_payload(),
            session,
        )
    }

    /// 发布到事件总线。
    pub fn emit(&self, bus: &EventBus, session: &str) {
        bus.publish(self.to_envelope(session));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_totals_tokens() {
        let cost = CostMetrics {
            input_tokens: 120,
            output_tokens: 30,
            estimated_usd: 0.002,
        };
        assert_eq!(cost.total_tokens(), 150);
    }

    #[test]
    fn payload_uses_existing_status_event_contract() {
        let metrics = QualityMetrics {
            task_id: "t-1".into(),
            evidence_coverage: 0.5,
            retry_count: 1,
            steps: 4,
            cost: CostMetrics::default(),
            downgrade_count: 1,
            final_status: TaskStatus::Partial,
            gap_count: 1,
            total_evidence: 2,
            verified_evidence: 1,
        };
        let envelope = metrics.to_envelope("session-1");
        assert_eq!(envelope.r#type, EventType::Status);
        assert_eq!(envelope.payload["kind"], QUALITY_METRICS_KIND);
        assert_eq!(envelope.payload["final_status"], "partial");
    }
}
