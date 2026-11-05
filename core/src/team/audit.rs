//! 审计事件：编队建立、派发决策、节点完成/失败、预算变更、止损、裁决。
//!
//! 复用现有事件约定：`Envelope` + `EventType` + `{session}.{type}` 路由键。
//! 本内核没有对应的 `EventType` 变体，也不应该为了它去改共享的
//! `events/envelope.rs`（那会和并发会话冲突）；沿用仓库已有的
//! `mode.changed` 先例：**`EventType::Status` + payload.kind** 承载结构化审计，
//! 消费方按 `kind` 前缀 `team.` 过滤，而不是靠类型枚举。

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use serde_json::Value;

use crate::events::{Envelope, EventBus, EventType};

/// 审计事件种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TeamEventKind {
    /// 编队建立。
    #[serde(rename = "team.formation.created")]
    FormationCreated,
    /// 一轮派发决策（含宽度与顺序理由）。
    #[serde(rename = "team.dispatch.decided")]
    DispatchDecided,
    /// 节点派发。
    #[serde(rename = "team.node.dispatched")]
    NodeDispatched,
    /// 节点完成。
    #[serde(rename = "team.node.completed")]
    NodeCompleted,
    /// 节点失败。
    #[serde(rename = "team.node.failed")]
    NodeFailed,
    /// 子体工具调用被硬隔离拒绝（白名单 / 只读 / 领地）。
    #[serde(rename = "team.scope.denied")]
    ScopeDenied,
    /// 编队派发被自动回退到原 dispatch。
    #[serde(rename = "team.dispatch.fallback")]
    DispatchFallback,
    /// 编队辩论裁决（P1-02）。
    #[serde(rename = "team.debate.decided")]
    DebateDecided,
    /// 预算变更（闲置返还 / 扩容）。
    #[serde(rename = "team.budget.changed")]
    BudgetChanged,
    /// 止损触发。
    #[serde(rename = "team.stop.triggered")]
    StopLossTriggered,
    /// 最终裁决。
    #[serde(rename = "team.verdict.issued")]
    VerdictIssued,
}

impl TeamEventKind {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            TeamEventKind::FormationCreated => "team.formation.created",
            TeamEventKind::DispatchDecided => "team.dispatch.decided",
            TeamEventKind::NodeDispatched => "team.node.dispatched",
            TeamEventKind::NodeCompleted => "team.node.completed",
            TeamEventKind::NodeFailed => "team.node.failed",
            TeamEventKind::ScopeDenied => "team.scope.denied",
            TeamEventKind::DispatchFallback => "team.dispatch.fallback",
            TeamEventKind::DebateDecided => "team.debate.decided",
            TeamEventKind::BudgetChanged => "team.budget.changed",
            TeamEventKind::StopLossTriggered => "team.stop.triggered",
            TeamEventKind::VerdictIssued => "team.verdict.issued",
        }
    }
}

/// 一条结构化审计事件。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamAuditEvent {
    /// 事件种类。
    pub kind: TeamEventKind,
    /// 编队 id。
    pub formation_id: String,
    /// 节点 id（编队级事件为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// 角色 id。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// 理由 / 原因码说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// 结构化细节。
    pub data: Value,
}

impl TeamAuditEvent {
    /// 新建一条编队级事件。
    pub fn new(kind: TeamEventKind, formation_id: impl Into<String>) -> Self {
        Self {
            kind,
            formation_id: formation_id.into(),
            node_id: None,
            role: None,
            reason: None,
            data: Value::Null,
        }
    }

    /// 追加节点 id。
    pub fn with_node(mut self, node_id: impl Into<String>) -> Self {
        self.node_id = Some(node_id.into());
        self
    }

    /// 追加角色 id。
    pub fn with_role(mut self, role: impl Into<String>) -> Self {
        self.role = Some(role.into());
        self
    }

    /// 追加理由。
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// 追加结构化 details。
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = data;
        self
    }

    /// 构造纯 payload（不含时间戳 / trace_id，便于逐字断言）。
    pub fn payload(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("kind".to_string(), json!(self.kind.as_str()));
        map.insert("formationId".to_string(), json!(self.formation_id));
        if let Some(node_id) = &self.node_id {
            map.insert("nodeId".to_string(), json!(node_id));
        }
        if let Some(role) = &self.role {
            map.insert("role".to_string(), json!(role));
        }
        if let Some(reason) = &self.reason {
            map.insert("reason".to_string(), json!(reason));
        }
        map.insert("data".to_string(), self.data.clone());
        Value::Object(map)
    }

    /// 转成现有事件信封（`Status` + kind，沿用 `mode.changed` 先例）。
    pub fn envelope(&self, session: &str) -> Envelope {
        Envelope::new(
            EventType::Status,
            // status-kind: team.formation.created,team.dispatch.decided,team.node.dispatched,team.node.completed,team.node.failed,team.scope.denied,team.dispatch.fallback,team.debate.decided,team.budget.changed,team.stop.triggered,team.verdict.issued
            self.payload(),
            session,
        )
    }
}

/// 审计事件出口。
pub trait TeamEventSink: Send + Sync {
    /// 发布一条审计事件。
    fn emit(&self, event: &TeamAuditEvent);
}

/// 把审计事件发到共享事件总线。
#[derive(Debug, Clone)]
pub struct BusSink {
    bus: Arc<EventBus>,
    session: String,
}

impl BusSink {
    /// 指定总线与会话路由键。
    pub fn new(bus: Arc<EventBus>, session: impl Into<String>) -> Self {
        Self {
            bus,
            session: session.into(),
        }
    }
}

impl TeamEventSink for BusSink {
    fn emit(&self, event: &TeamAuditEvent) {
        self.bus.publish(event.envelope(&self.session));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_kinds_are_namespaced_and_unique() {
        let kinds = [
            TeamEventKind::FormationCreated,
            TeamEventKind::DispatchDecided,
            TeamEventKind::NodeDispatched,
            TeamEventKind::NodeCompleted,
            TeamEventKind::NodeFailed,
            TeamEventKind::ScopeDenied,
            TeamEventKind::DispatchFallback,
            TeamEventKind::DebateDecided,
            TeamEventKind::BudgetChanged,
            TeamEventKind::StopLossTriggered,
            TeamEventKind::VerdictIssued,
        ];
        let mut seen = std::collections::BTreeSet::new();
        for kind in kinds {
            assert!(kind.as_str().starts_with("team."), "{}", kind.as_str());
            assert!(seen.insert(kind.as_str()), "{}", kind.as_str());
        }
        assert_eq!(
            serde_json::to_string(&TeamEventKind::BudgetChanged).unwrap(),
            "\"team.budget.changed\""
        );
    }

    #[test]
    fn payload_carries_reason_and_details() {
        let event = TeamAuditEvent::new(TeamEventKind::DispatchDecided, "form-1")
            .with_node("node-a")
            .with_role("worker-1")
            .with_reason("ready=2 → width=2")
            .with_data(json!({"width": 2, "order": ["node-a"]}));
        let payload = event.payload();
        assert_eq!(payload["kind"], json!("team.dispatch.decided"));
        assert_eq!(payload["formationId"], json!("form-1"));
        assert_eq!(payload["nodeId"], json!("node-a"));
        assert_eq!(payload["reason"], json!("ready=2 → width=2"));
        assert_eq!(payload["data"]["width"], json!(2));
    }

    #[test]
    fn envelope_reuses_existing_status_route() {
        let event =
            TeamAuditEvent::new(TeamEventKind::VerdictIssued, "form-1").with_reason("全部节点完成");
        let envelope = event.envelope("sess-9");
        assert_eq!(envelope.r#type, EventType::Status);
        assert_eq!(envelope.route_key(), "sess-9.status");
        assert_eq!(envelope.payload["kind"], json!("team.verdict.issued"));
    }

    #[test]
    fn bus_sink_publishes_to_subscribers() {
        let bus = Arc::new(EventBus::new(16));
        let mut receiver = bus.subscribe("sess-1.status");
        let sink = BusSink::new(bus, "sess-1");
        sink.emit(
            &TeamAuditEvent::new(TeamEventKind::FormationCreated, "form-1").with_reason("roles=3"),
        );
        let envelope = receiver.try_recv().expect("订阅方应收到审计事件");
        assert_eq!(envelope.payload["kind"], json!("team.formation.created"));
    }
}
