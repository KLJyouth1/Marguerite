//! 升级确认注册表（M2-C4 跨端确认桥）
//!
//! escalation 事件发布后，前端渲染「需要确认」，用户选择「继续 / 中止」。
//! 与 [`super::approval_registry`] 的 `id → Arc<ApprovalGate>` 模式对齐，
//! 本注册表以 `id → EscalationEvent` 索引**挂起中**的升级事件，收口为进程级
//! 单例，使任一端（GUI / Web / TUI）拿到 escalation_id 都能完成决策，
//! 避免各宿主各自复制升级状态。决策（继续/中止）后即从挂起表移除，
//! 并记入历史，供 `escalation.pending` / 测试断言使用。

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

use super::escalation::EscalationEvent;

/// 挂起升级的紧急容量上限：正常人工确认远低于此值；超出时淘汰最旧未决事件。
const MAX_PENDING_ESCALATIONS: usize = 256;
/// 最近处置历史保留条数（FIFO，新记录保留、最旧记录淘汰）。
const MAX_HISTORY: usize = 256;

#[derive(Default)]
struct PendingEscalations {
    by_id: HashMap<String, EscalationEvent>,
    /// 登记顺序； resolve 时同步移除，避免队列本身随累计处置次数增长。
    order: VecDeque<String>,
}

/// 用户对升级事件的处置决策
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscalationResolution {
    /// 人工确认，继续执行
    Continue,
    /// 中止执行（fail-closed 下与超时同样收敛为不执行）
    Abort,
}

impl EscalationResolution {
    pub fn as_str(&self) -> &'static str {
        match self {
            EscalationResolution::Continue => "continue",
            EscalationResolution::Abort => "abort",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "continue" | "proceed" | "ok" | "confirm" => Some(Self::Continue),
            "abort" | "cancel" | "stop" => Some(Self::Abort),
            _ => None,
        }
    }
}

/// 解析结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscalationAck {
    /// 已按指定决策结束该升级（从挂起表移除）
    Resolved(Box<EscalationEvent>, EscalationResolution),
    /// 未找到挂起升级（可能已消费或 ID 不存在）
    NotFound,
}

impl PendingEscalations {
    fn register(&mut self, event: &EscalationEvent) {
        if self.by_id.contains_key(&event.id) {
            return;
        }
        self.by_id.insert(event.id.clone(), event.clone());
        self.order.push_back(event.id.clone());
        while self.by_id.len() > MAX_PENDING_ESCALATIONS {
            let Some(oldest) = self.pop_oldest_existing() else {
                break;
            };
            tracing::warn!(
                escalation_id = %oldest,
                capacity = MAX_PENDING_ESCALATIONS,
                "挂起升级超过容量，淘汰最旧未决事件；该 ID 后续确认将返回 not_found"
            );
        }
    }

    fn pop_oldest_existing(&mut self) -> Option<String> {
        while let Some(id) = self.order.pop_front() {
            if self.by_id.remove(&id).is_some() {
                return Some(id);
            }
        }
        self.by_id.keys().next().cloned().inspect(|id| {
            self.by_id.remove(id);
        })
    }

    fn remove(&mut self, id: &str) -> Option<EscalationEvent> {
        let event = self.by_id.remove(id)?;
        self.order.retain(|queued| queued != id);
        Some(event)
    }

    fn clear(&mut self) {
        self.by_id.clear();
        self.order.clear();
    }
}

/// 全局升级注册表
pub struct EscalationRegistry {
    pending: Mutex<PendingEscalations>,
    /// 最近处置历史（事件 + 决策），供跨进程断言与审计；FIFO 有界。
    history: Mutex<VecDeque<(EscalationEvent, EscalationResolution)>>,
}

impl EscalationRegistry {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(PendingEscalations::default()),
            history: Mutex::new(VecDeque::new()),
        }
    }

    /// 登记一条挂起升级（发布后调用）；返回 escalation ID（幂等：同 id 直接忽略）。
    pub fn register(&self, event: &EscalationEvent) -> String {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .register(event);
        event.id.clone()
    }

    /// 待确认升级清单（按事件创建时间排序）。
    pub fn pending(&self) -> Vec<EscalationEvent> {
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut list: Vec<_> = pending.by_id.values().cloned().collect();
        list.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        list
    }

    /// 挂起数量（badge 计数）
    pub fn len(&self) -> usize {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .by_id
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 按 id 查加固有的 trigger / reason（供前端「需要确认」卡渲染）
    pub fn event_for(&self, id: &str) -> Option<EscalationEvent> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .by_id
            .get(id)
            .cloned()
    }

    /// 决策：继续或中止。命中则从挂起表移除并记入历史；未命中返回 `NotFound`。
    pub fn resolve(&self, id: &str, resolution: EscalationResolution) -> EscalationAck {
        let Some(event) = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(id)
        else {
            return EscalationAck::NotFound;
        };
        let mut history = self
            .history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        history.push_back((event.clone(), resolution));
        while history.len() > MAX_HISTORY {
            history.pop_front();
        }
        EscalationAck::Resolved(Box::new(event), resolution)
    }

    /// 最近 N 条处置历史（新→旧；最多返回容量内保留的事件）
    pub fn recent_history(&self, n: usize) -> Vec<(EscalationEvent, EscalationResolution)> {
        let h = self
            .history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        h.iter().rev().take(n).cloned().collect()
    }
}

impl Default for EscalationRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// 进程级单例（供网关 RPC / 测试共用同一挂起表）
static GLOBAL: OnceLock<EscalationRegistry> = OnceLock::new();

pub fn global_registry() -> &'static EscalationRegistry {
    GLOBAL.get_or_init(EscalationRegistry::new)
}

/// 测试专用：重置全局挂起表（与 approval_registry 的测试隔离策略一致）
pub fn reset_global() {
    if let Some(r) = GLOBAL.get() {
        r.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        r.history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::escalation::{EscalationEvent, EscalationTrigger};

    fn sample_event() -> EscalationEvent {
        EscalationEvent::new(
            "sess",
            EscalationTrigger::HighImpactSideEffect,
            5,
            "删除前需确认",
            serde_json::json!({ "operation": "rm -rf tmp" }),
            "confirm",
        )
    }

    fn event_with_id(id: &str) -> EscalationEvent {
        let mut event = sample_event();
        event.id = id.to_string();
        event
    }

    #[test]
    fn register_and_pending_listing() {
        let reg = EscalationRegistry::new();
        let ev = sample_event();
        let id = reg.register(&ev);
        assert_eq!(reg.len(), 1);
        let evs = reg.pending();
        assert_eq!(evs[0].id, id);
        assert_eq!(evs[0].trigger, EscalationTrigger::HighImpactSideEffect);
    }

    #[test]
    fn duplicate_registration_keeps_the_original_event() {
        let reg = EscalationRegistry::new();
        let original = sample_event();
        let mut replacement = original.clone();
        replacement.reason = "不应覆盖首次登记".to_string();
        reg.register(&original);
        reg.register(&replacement);
        assert_eq!(reg.len(), 1);
        assert_eq!(
            reg.event_for(&original.id).unwrap().reason,
            original.reason,
            "同 id 重发不得覆盖原升级事件"
        );
    }

    #[test]
    fn resolve_continue_consumes_and_records_history() {
        let reg = EscalationRegistry::new();
        let ev = sample_event();
        let id = reg.register(&ev);
        assert_eq!(
            reg.resolve(&id, EscalationResolution::Continue),
            EscalationAck::Resolved(Box::new(ev.clone()), EscalationResolution::Continue)
        );
        assert!(reg.is_empty(), "消费后应从挂起表移除");
        assert_eq!(
            reg.resolve(&id, EscalationResolution::Continue),
            EscalationAck::NotFound
        );
        let h = reg.recent_history(1);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].0.id, id);
        assert_eq!(h[0].1, EscalationResolution::Continue);
    }

    #[test]
    fn resolve_abort() {
        let reg = EscalationRegistry::new();
        let ev = sample_event();
        let id = reg.register(&ev);
        assert_eq!(
            reg.resolve(&id, EscalationResolution::Abort),
            EscalationAck::Resolved(Box::new(ev), EscalationResolution::Abort)
        );
        assert!(reg.is_empty());
    }

    #[test]
    fn parse_resolution_words() {
        assert_eq!(
            EscalationResolution::parse("continue"),
            Some(EscalationResolution::Continue)
        );
        assert_eq!(
            EscalationResolution::parse("abort"),
            Some(EscalationResolution::Abort)
        );
        assert_eq!(
            EscalationResolution::parse("cancel"),
            Some(EscalationResolution::Abort)
        );
        assert_eq!(EscalationResolution::parse("nonsense"), None);
    }

    #[test]
    fn unknown_id_not_found() {
        let reg = EscalationRegistry::new();
        assert!(reg.event_for("missing").is_none());
        assert_eq!(
            reg.resolve("missing", EscalationResolution::Continue),
            EscalationAck::NotFound
        );
    }

    #[test]
    fn resolved_history_is_bounded_fifo_and_keeps_newest_events() {
        let reg = EscalationRegistry::new();
        let total = MAX_HISTORY + 5;
        for i in 0..total {
            let id = format!("event-{i}");
            let event = event_with_id(&id);
            assert_eq!(reg.register(&event), id);
            assert!(matches!(
                reg.resolve(&id, EscalationResolution::Continue),
                EscalationAck::Resolved(_, EscalationResolution::Continue)
            ));
        }

        let history = reg.recent_history(usize::MAX);
        assert_eq!(history.len(), MAX_HISTORY);
        assert_eq!(
            history[0].0.id,
            format!("event-{}", total - 1),
            "新→旧的首条应是最新事件"
        );
        assert_eq!(history[MAX_HISTORY - 1].0.id, "event-5");
        assert!(history.iter().all(|(event, _)| event.id != "event-0"));
        assert!(reg.is_empty());
        assert_eq!(
            reg.pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .order
                .len(),
            0
        );
    }

    #[test]
    fn pending_registry_has_hard_capacity_and_evicts_oldest_unresolved() {
        let reg = EscalationRegistry::new();
        let total = MAX_PENDING_ESCALATIONS + 5;
        for i in 0..total {
            let id = format!("pending-{i}");
            reg.register(&event_with_id(&id));
        }

        assert_eq!(reg.len(), MAX_PENDING_ESCALATIONS);
        assert!(reg.event_for("pending-0").is_none());
        assert!(reg.event_for("pending-4").is_none());
        assert!(reg.event_for("pending-5").is_some());
        assert!(reg.event_for(&format!("pending-{}", total - 1)).is_some());
        let pending = reg.pending();
        assert_eq!(pending.len(), MAX_PENDING_ESCALATIONS);
        assert!(pending.iter().any(|event| event.id == "pending-5"));
        assert!(pending
            .iter()
            .any(|event| event.id == format!("pending-{}", total - 1)));
        assert_eq!(
            reg.resolve("pending-0", EscalationResolution::Abort),
            EscalationAck::NotFound,
            "被容量淘汰的旧 ID 不能伪造一次成功决策"
        );

        // 重复登记不增加容量；消费后队列项同步移除。
        let duplicate = event_with_id("pending-5");
        reg.register(&duplicate);
        assert_eq!(reg.len(), MAX_PENDING_ESCALATIONS);
        assert!(matches!(
            reg.resolve("pending-5", EscalationResolution::Continue),
            EscalationAck::Resolved(_, EscalationResolution::Continue)
        ));
        assert_eq!(reg.len(), MAX_PENDING_ESCALATIONS - 1);
        assert_eq!(
            reg.pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .order
                .len(),
            MAX_PENDING_ESCALATIONS - 1
        );
    }

    #[test]
    fn registry_is_process_singleton() {
        let _singleton_guard = crate::tests::test_serialization::lock_blocking();
        reset_global();
        let a = global_registry();
        let b = global_registry();
        assert!(std::ptr::eq(a, b));
    }
}
