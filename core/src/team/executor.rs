//! 可复用假执行器 + 编排内核驱动。
//!
//! `FakeExecutor` 按节点 id 预置脚本，同一份脚本可跨测试复用；它不是「假装成功」，
//! 而是把**执行结果**变成可断言的输入，让调度器、账本、审计的联动能被确定性地验证。
//!
//! `TeamRunner` 是内核的最小闭环：派发 → 执行 → 记账 → 回收 → 审计 → 裁决。
//! 它不调用任何真实模型、不写用户配置、默认不注册进网关，因而不会改变现有行为。

use std::collections::{BTreeMap, VecDeque};

use async_trait::async_trait;
use futures_util::future::join_all;
use serde::Serialize;
use serde_json::json;

use super::audit::{TeamAuditEvent, TeamEventKind};
use super::budget::{LedgerError, LedgerSnapshot, TeamLedger};
use super::dag::{
    DagError, DagNode, DagScheduler, DagSpec, NodeOutcome, NodeSnapshot, NodeState, WidthInput,
    WidthPolicy,
};
use super::formation::{FormationPlan, RolePlan};
use super::stop::{StopLossDetector, StopSignal};
use crate::governance::task_contract::EvidenceRecord;

/// 节点执行器挂点。真实实现可以并发跑一批节点；内核只做准入与记账。
pub trait NodeExecutor {
    /// 执行一个已派发节点。
    fn execute(&mut self, node: &DagNode) -> NodeOutcome;
}

/// 一次真实节点执行的完整产出：结果 + 证据 + 计数。
///
/// 异步执行器必须返回证据，否则编队回合无法落 `done_verified`（证据只能来自
/// **真实执行**，不能从 `NodeOutcome::Done` 反推）。
#[derive(Debug, Clone)]
pub struct NodeExecution {
    /// 节点结果（调度器/账本消费）。
    pub outcome: NodeOutcome,
    /// 真实证据（文件哈希 / 命令输出等）。
    pub evidence: Vec<EvidenceRecord>,
    /// 本节点工具调用次数。
    pub tool_calls: u32,
    /// 被硬隔离拒绝的工具调用次数。
    pub denials: u32,
    /// 已核验产物路径。
    pub verified_artifacts: Vec<String>,
    /// 本节点真实 token 用量（usage 台账口径）；没有台账时为 `None`。
    pub tokens_used: Option<u64>,
    /// 本节点命中缓存的输入 token。
    pub cache_read_tokens: Option<u64>,
    /// 节点级审批 id（开启写节点审批且真实挂起过才有值）。
    pub approval_id: Option<String>,
    /// 审批终态：`approved` / `denied` / `timeout` / `unavailable`。
    pub approval_status: Option<String>,
}

impl NodeExecution {
    /// 只带结果的执行产出（测试 / 干跑用；没有证据）。
    pub fn from_outcome(outcome: NodeOutcome) -> Self {
        Self {
            outcome,
            evidence: Vec::new(),
            tool_calls: 0,
            denials: 0,
            verified_artifacts: Vec::new(),
            tokens_used: None,
            cache_read_tokens: None,
            approval_id: None,
            approval_status: None,
        }
    }

    /// 失败产出。
    pub fn failed(error: impl Into<String>) -> Self {
        Self::from_outcome(NodeOutcome::failed(error, 0).unchanged())
    }

    /// 回填真实 token 用量。
    pub fn with_usage(mut self, tokens_used: Option<u64>, cache_read_tokens: Option<u64>) -> Self {
        self.tokens_used = tokens_used;
        self.cache_read_tokens = cache_read_tokens;
        self
    }

    /// 回填节点级审批结果。
    pub fn with_approval(
        mut self,
        approval_id: Option<String>,
        approval_status: Option<String>,
    ) -> Self {
        self.approval_id = approval_id;
        self.approval_status = approval_status;
        self
    }
}

/// 异步节点执行器挂点（真实 SubAgent 执行必须 await 模型与工具）。
#[async_trait]
pub trait AsyncNodeExecutor: Send + Sync {
    /// 执行一个已派发节点；`role` 是该节点的编队角色（工具域/只读/档位依据）。
    ///
    /// `relayed` 是**主控转述**的上游依赖产出：编队路径禁用成员信箱直连，
    /// 依赖数据只能由主控按 DAG 顺序转述给下游，绝不成员对成员直传。
    async fn execute(&self, node: &DagNode, role: &RolePlan, relayed: &[String]) -> NodeExecution;
}

/// 假执行器：按节点 id 预置结果，记录调用顺序。
#[derive(Debug, Clone, Default)]
pub struct FakeExecutor {
    script: BTreeMap<String, VecDeque<NodeOutcome>>,
    calls: Vec<String>,
}

impl FakeExecutor {
    /// 空执行器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 为某个节点追加一步脚本（同一节点可多次调用，按队列顺序消费）。
    pub fn script(mut self, node_id: impl Into<String>, outcome: NodeOutcome) -> Self {
        self.script
            .entry(node_id.into())
            .or_default()
            .push_back(outcome);
        self
    }

    /// 实际调用过的节点 id（按发生顺序）。
    pub fn calls(&self) -> &[String] {
        &self.calls
    }
}

impl NodeExecutor for FakeExecutor {
    fn execute(&mut self, node: &DagNode) -> NodeOutcome {
        self.calls.push(node.id.clone());
        match self
            .script
            .get_mut(&node.id)
            .and_then(|queue| queue.pop_front())
        {
            Some(outcome) => outcome,
            None => NodeOutcome::failed(format!("节点 {} 没有预置脚本", node.id), 0).unchanged(),
        }
    }
}

struct RefWidthPolicy<'a> {
    inner: &'a dyn WidthPolicy,
}

impl WidthPolicy for RefWidthPolicy<'_> {
    fn decide(&self, input: &WidthInput) -> super::dag::WidthDecision {
        self.inner.decide(input)
    }
}

/// 一轮派发记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchRecord {
    /// 本轮宽度。
    pub width: u32,
    /// 宽度理由码。
    pub width_code: String,
    /// 宽度理由。
    pub width_reason: String,
    /// 就绪顺序。
    pub ready_order: Vec<String>,
    /// 实际派发。
    pub dispatched: Vec<String>,
    /// 推迟节点。
    pub deferred: Vec<super::dag::DeferredNode>,
}

/// 一次闲置返还可审计记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetRelease {
    /// 角色 id。
    pub role: String,
    /// 返还额度。
    pub returned: u64,
    /// 返还后的公共池。
    pub pool_after: u64,
}

/// 一次链级止损的完整记录（可查）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopLossRecord {
    /// 触发信号（原因码 + 可读说明）。
    pub signal: StopSignal,
    /// 触发止损的节点（链归属的锚点）。
    pub anchor: String,
    /// 连续失败（无状态变化）的节点，按发生顺序。
    pub consecutive_failed: Vec<String>,
    /// 与 anchor 同链的节点。
    pub chain: Vec<String>,
    /// 实际被取消的节点。
    pub cancelled: Vec<String>,
    /// 取消后仍在继续运行的节点（没有被连坐的那些）。
    pub kept: Vec<String>,
    /// anchor 是否有链归属；false 表示仅记录、未停机。
    pub owned: bool,
}

/// 最终裁决。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    /// `pass` / `failed` / `cancelled` / `stopped`。
    pub code: String,
    /// 可读理由。
    pub reason: String,
    /// 完成节点数。
    pub completed: usize,
    /// 失败节点数。
    pub failed: usize,
    /// 被隔离节点数。
    pub blocked: usize,
    /// 被取消节点数。
    pub cancelled: usize,
}

/// 一次编排运行报告。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    /// 编队 id。
    pub formation_id: String,
    /// 每轮派发记录。
    pub batches: Vec<BatchRecord>,
    /// 节点终态快照。
    pub nodes: Vec<NodeSnapshot>,
    /// 账本快照。
    pub ledger: LedgerSnapshot,
    /// 结构化审计事件。
    pub events: Vec<TeamAuditEvent>,
    /// 止损信号（链级；`None` 表示未触发）。不表示整单停机。
    pub stop: Option<StopSignal>,
    /// 链级止损记录（触发原因、连续失败、被取消与未取消的节点）。
    pub stop_losses: Vec<StopLossRecord>,
    /// 闲置返还记录。
    pub releases: Vec<BudgetRelease>,
    /// 是否全部到达终态。
    pub settled: bool,
    /// 裁决。
    pub verdict: Verdict,
    /// 真实执行证据（同步假执行器恒为空）。
    pub evidence: Vec<EvidenceRecord>,
    /// 工具调用总数（真实执行时有值）。
    pub tool_calls: u32,
    /// 被硬隔离拒绝的工具调用总数。
    pub denials: u32,
    /// 已核验产物路径。
    pub verified_artifacts: Vec<String>,
    /// 节点 id → 产出（按 id 稳定排序，供主控拼装答复与转述）。
    pub outputs: BTreeMap<String, String>,
}

/// 运行错误（只覆盖内核自身故障，不把节点失败当运行错误）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// DAG 调度错误。
    #[error("DAG 调度失败：{0}")]
    Dag(#[from] DagError),
    /// 预算账本错误。
    #[error("预算记账失败：{0}")]
    Ledger(#[from] LedgerError),
    /// DAG 节点引用了编队里不存在的角色（预算收缩/开关组合都可能造成）。
    #[error("节点 {node} 引用了编队中不存在的角色 {role}")]
    UnknownRole {
        /// 节点 id。
        node: String,
        /// 角色 id。
        role: String,
    },
}

/// 编排内核驱动。
pub struct TeamRunner<'a> {
    /// 会话路由键（审计事件用）。
    pub session: String,
    width_policy: &'a dyn WidthPolicy,
}

impl<'a> TeamRunner<'a> {
    /// 指定宽度策略。
    pub fn new(width_policy: &'a dyn WidthPolicy) -> Self {
        Self {
            session: "team".to_string(),
            width_policy,
        }
    }

    /// 指定审计事件使用的会话键。
    pub fn with_session(mut self, session: impl Into<String>) -> Self {
        self.session = session.into();
        self
    }

    /// 跑完一个编队 DAG。
    pub fn run(
        &self,
        formation: &FormationPlan,
        spec: DagSpec,
        executor: &mut dyn NodeExecutor,
        ledger: &mut TeamLedger,
    ) -> Result<RunReport, RunError> {
        for node in spec.nodes() {
            if formation.role(&node.role).is_none() {
                return Err(RunError::UnknownRole {
                    node: node.id.clone(),
                    role: node.role.clone(),
                });
            }
        }
        let mut scheduler = DagScheduler::new(
            spec,
            RefWidthPolicy {
                inner: self.width_policy,
            },
        );
        let mut events = vec![formation_event(formation)];
        let mut batches: Vec<BatchRecord> = Vec::new();
        let mut releases: Vec<BudgetRelease> = Vec::new();
        let mut detector = StopLossDetector::new();
        let mut stop_losses: Vec<StopLossRecord> = Vec::new();
        // 连续「无状态变化」的节点 id：触发止损时必须能说清是哪几个。
        let mut consecutive_failed: Vec<String> = Vec::new();

        while !scheduler.is_settled() {
            scheduler.set_budget_pressure(budget_pressure_bp(ledger));
            let decision = scheduler.dispatch_batch();
            if decision.dispatched.is_empty() {
                if scheduler.running_count() == 0 {
                    return Err(RunError::Dag(DagError::Deadlock));
                }
                break;
            }

            batches.push(BatchRecord {
                width: decision.width,
                width_code: decision.width_code.clone(),
                width_reason: decision.width_reason.clone(),
                ready_order: decision.ready_order.clone(),
                dispatched: decision.dispatched.clone(),
                deferred: decision.deferred.clone(),
            });
            events.push(
                TeamAuditEvent::new(
                    TeamEventKind::DispatchDecided,
                    formation.formation_id.clone(),
                )
                .with_reason(decision.width_reason.clone())
                .with_data(json!({
                    "width": decision.width,
                    "widthCode": decision.width_code,
                    "widthReason": decision.width_reason,
                    "readyOrder": decision.ready_order,
                    "dispatched": decision.dispatched,
                    "deferred": decision.deferred,
                })),
            );

            for node_id in decision.dispatched.clone() {
                let node = scheduler
                    .node(&node_id)
                    .cloned()
                    .ok_or_else(|| RunError::Dag(DagError::UnknownNode(node_id.clone())))?;
                events.push(
                    TeamAuditEvent::new(
                        TeamEventKind::NodeDispatched,
                        formation.formation_id.clone(),
                    )
                    .with_node(node.id.clone())
                    .with_role(node.role.clone())
                    .with_data(json!({
                        "roleKind": node.role_kind.as_str(),
                        "write": node.write,
                        "territory": node.territory,
                        "priority": node.priority,
                    })),
                );

                let mut outcome = executor.execute(&node);
                if let Err(err) = charge_with_pool(ledger, &node.role, outcome.cost_units()) {
                    // 已知风险（本轮不修）：额度耗尽时这里会把已经执行成功的节点改判失败。
                    // 等真实出现频次足够高，再决定是否改为「保留产出 + 预算超限告警」。
                    outcome = NodeOutcome::failed(format!("预算记账失败：{err}"), 0).unchanged();
                }

                // 同步假执行器没有真实用量 / 审批；字段保持 null，不伪造 0。
                let tokens_used: Option<u64> = None;
                let cache_read_tokens: Option<u64> = None;
                let approval_id: Option<String> = None;
                let approval_status: Option<String> = None;
                scheduler.record_execution_meta(
                    &node_id,
                    super::dag::NodeExecutionMeta {
                        cost_units: Some(outcome.cost_units()),
                        ..Default::default()
                    },
                );

                scheduler.finish(&node_id, outcome.clone())?;
                match &outcome {
                    NodeOutcome::Done {
                        output,
                        state_changed,
                        cost_units,
                    } => {
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::NodeCompleted,
                                formation.formation_id.clone(),
                            )
                            .with_node(node.id.clone())
                            .with_role(node.role.clone())
                            .with_data(json!({
                                "output": output,
                                "costUnits": cost_units,
                                "stateChanged": state_changed,
                                "tokensUsed": tokens_used,
                                "cacheReadTokens": cache_read_tokens,
                                "approvalId": approval_id,
                                "approvalStatus": approval_status,
                            })),
                        );
                    }
                    NodeOutcome::Failed {
                        error,
                        state_changed,
                        cost_units,
                    } => {
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::NodeFailed,
                                formation.formation_id.clone(),
                            )
                            .with_node(node.id.clone())
                            .with_role(node.role.clone())
                            .with_reason(error.clone())
                            .with_data(json!({
                                "costUnits": cost_units,
                                "stateChanged": state_changed,
                                "tokensUsed": tokens_used,
                                "cacheReadTokens": cache_read_tokens,
                                "approvalId": approval_id,
                                "approvalStatus": approval_status,
                            })),
                        );
                    }
                }

                if outcome.state_changed() {
                    consecutive_failed.clear();
                } else {
                    consecutive_failed.push(node.id.clone());
                }
                if let Some(signal) = detector.observe_round(outcome.state_changed()) {
                    let anchor = node.id.clone();
                    // 只停触发链：不调用 scheduler.cancel()，也不 break。
                    // 拿不到链归属时 cancel_chain 会返回 owned=false 且不取消任何节点。
                    let chain_cancel = scheduler.cancel_chain(&anchor);
                    let failed_ids = consecutive_failed.clone();
                    events.push(
                        TeamAuditEvent::new(
                            TeamEventKind::StopLossTriggered,
                            formation.formation_id.clone(),
                        )
                        .with_node(anchor.clone())
                        .with_role(node.role.clone())
                        .with_reason(signal.detail.clone())
                        .with_data(json!({
                            "code": signal.code_str(),
                            "repeats": signal.repeats,
                            "owned": chain_cancel.owned,
                            "chain": &chain_cancel.chain,
                            "cancelled": &chain_cancel.cancelled,
                            "kept": &chain_cancel.kept,
                            "consecutiveFailed": &failed_ids,
                        })),
                    );
                    stop_losses.push(StopLossRecord {
                        signal,
                        anchor,
                        consecutive_failed: failed_ids,
                        chain: chain_cancel.chain,
                        cancelled: chain_cancel.cancelled,
                        kept: chain_cancel.kept,
                        owned: chain_cancel.owned,
                    });
                    // 复位：其他链后续的连续失败应形成独立记录，不与本链共用计数。
                    detector.reset();
                    consecutive_failed.clear();
                }

                if !scheduler.has_active_for_role(&node.role) {
                    let returned = ledger.release_idle(&node.role);
                    if returned > 0 {
                        releases.push(BudgetRelease {
                            role: node.role.clone(),
                            returned,
                            pool_after: ledger.pool(),
                        });
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::BudgetChanged,
                                formation.formation_id.clone(),
                            )
                            .with_role(node.role.clone())
                            .with_reason("角色无待执行节点，闲置额度已返还公共池")
                            .with_data(json!({
                                "action": "idle_return",
                                "returned": returned,
                                "poolAfter": ledger.pool(),
                            })),
                        );
                    }
                }
            }
        }

        let mut remaining_roles: Vec<String> = ledger
            .snapshot()
            .roles
            .iter()
            .map(|role| role.role.clone())
            .collect();
        remaining_roles.sort();
        for role in remaining_roles {
            let returned = ledger.release_idle(&role);
            if returned > 0 {
                releases.push(BudgetRelease {
                    role: role.clone(),
                    returned,
                    pool_after: ledger.pool(),
                });
                events.push(
                    TeamAuditEvent::new(
                        TeamEventKind::BudgetChanged,
                        formation.formation_id.clone(),
                    )
                    .with_role(role)
                    .with_reason("运行结束，剩余闲置额度返还公共池")
                    .with_data(json!({
                        "action": "final_idle_return",
                        "returned": returned,
                        "poolAfter": ledger.pool(),
                    })),
                );
            }
        }

        let nodes = scheduler.snapshots();
        let verdict = verdict_of(&nodes, None, scheduler.is_settled());
        events.push(
            TeamAuditEvent::new(TeamEventKind::VerdictIssued, formation.formation_id.clone())
                .with_reason(verdict.reason.clone())
                .with_data(json!({
                    "code": verdict.code,
                    "completed": verdict.completed,
                    "failed": verdict.failed,
                    "blocked": verdict.blocked,
                    "cancelled": verdict.cancelled,
                    "settled": scheduler.is_settled(),
                })),
        );

        Ok(RunReport {
            formation_id: formation.formation_id.clone(),
            batches,
            nodes,
            ledger: ledger.snapshot(),
            events,
            stop: stop_losses.first().map(|record| record.signal.clone()),
            stop_losses,
            releases,
            settled: scheduler.is_settled(),
            verdict,
            evidence: Vec::new(),
            tool_calls: 0,
            denials: 0,
            verified_artifacts: Vec::new(),
            outputs: BTreeMap::new(),
        })
    }

    /// 并发跑一个编队 DAG（真实执行路径）。
    ///
    /// 与 [`Self::run`] 的差别只有两点：节点执行是 `async`（模型/工具必须 await），
    /// 且**同一派发批次内的节点用 `join_all` 真并发**。调度准入、领地互斥、失败隔离、
    /// 记账、止损与审计事件全部复用同一套内核逻辑。
    pub async fn run_async(
        &self,
        formation: &FormationPlan,
        spec: DagSpec,
        executor: &dyn AsyncNodeExecutor,
        ledger: &mut TeamLedger,
    ) -> Result<RunReport, RunError> {
        for node in spec.nodes() {
            if formation.role(&node.role).is_none() {
                return Err(RunError::UnknownRole {
                    node: node.id.clone(),
                    role: node.role.clone(),
                });
            }
        }
        let mut scheduler = DagScheduler::new(
            spec,
            RefWidthPolicy {
                inner: self.width_policy,
            },
        );
        let mut events = vec![formation_event(formation)];
        let mut batches: Vec<BatchRecord> = Vec::new();
        let mut releases: Vec<BudgetRelease> = Vec::new();
        let mut detector = StopLossDetector::new();
        let mut stop_losses: Vec<StopLossRecord> = Vec::new();
        // 连续「无状态变化」的节点 id：触发止损时必须能说清是哪几个。
        let mut consecutive_failed: Vec<String> = Vec::new();
        let mut evidence: Vec<EvidenceRecord> = Vec::new();
        let mut verified_artifacts: Vec<String> = Vec::new();
        let mut tool_calls = 0u32;
        let mut denials = 0u32;
        // 主控转述：已完成节点的产出，按 DAG 依赖顺序注入下游（不做成员直连）。
        let mut outputs: BTreeMap<String, String> = BTreeMap::new();

        while !scheduler.is_settled() {
            scheduler.set_budget_pressure(budget_pressure_bp(ledger));
            let decision = scheduler.dispatch_batch();
            if decision.dispatched.is_empty() {
                if scheduler.running_count() == 0 {
                    return Err(RunError::Dag(DagError::Deadlock));
                }
                break;
            }

            batches.push(BatchRecord {
                width: decision.width,
                width_code: decision.width_code.clone(),
                width_reason: decision.width_reason.clone(),
                ready_order: decision.ready_order.clone(),
                dispatched: decision.dispatched.clone(),
                deferred: decision.deferred.clone(),
            });
            events.push(
                TeamAuditEvent::new(
                    TeamEventKind::DispatchDecided,
                    formation.formation_id.clone(),
                )
                .with_reason(decision.width_reason.clone())
                .with_data(json!({
                    "width": decision.width,
                    "widthCode": decision.width_code,
                    "widthReason": decision.width_reason,
                    "readyOrder": decision.ready_order,
                    "dispatched": decision.dispatched,
                    "deferred": decision.deferred,
                })),
            );

            // 同批节点真并发：先把节点与角色收集出来，再 join_all。
            let mut batch_nodes: Vec<(DagNode, RolePlan)> =
                Vec::with_capacity(decision.dispatched.len());
            for node_id in &decision.dispatched {
                let node = scheduler
                    .node(node_id)
                    .cloned()
                    .ok_or_else(|| RunError::Dag(DagError::UnknownNode(node_id.clone())))?;
                let role =
                    formation
                        .role(&node.role)
                        .cloned()
                        .ok_or_else(|| RunError::UnknownRole {
                            node: node.id.clone(),
                            role: node.role.clone(),
                        })?;
                events.push(
                    TeamAuditEvent::new(
                        TeamEventKind::NodeDispatched,
                        formation.formation_id.clone(),
                    )
                    .with_node(node.id.clone())
                    .with_role(node.role.clone())
                    .with_data(json!({
                        "roleKind": node.role_kind.as_str(),
                        "write": node.write,
                        "territory": node.territory,
                        "priority": node.priority,
                    })),
                );
                batch_nodes.push((node, role));
            }

            let relays: Vec<Vec<String>> = batch_nodes
                .iter()
                .map(|(node, _)| {
                    node.deps
                        .iter()
                        .filter_map(|dep| outputs.get(dep).cloned())
                        .collect()
                })
                .collect();
            let executions = join_all(
                batch_nodes
                    .iter()
                    .zip(relays.iter())
                    .map(|((node, role), relayed)| executor.execute(node, role, relayed)),
            )
            .await;

            for ((node, _role), execution) in batch_nodes.into_iter().zip(executions) {
                // 先留存计量 / 证据计数，随后 `evidence` 等字段会被聚合移走。
                let meta_tokens = execution.tokens_used;
                let meta_cache = execution.cache_read_tokens;
                let meta_approval_id = execution.approval_id.clone();
                let meta_approval_status = execution.approval_status.clone();
                let meta_tool_calls = execution.tool_calls;
                let meta_denials = execution.denials;
                let meta_evidence_count = execution.evidence.len() as u32;
                let meta_artifacts = execution.verified_artifacts.clone();
                if let NodeOutcome::Done { output, .. } = &execution.outcome {
                    outputs.insert(node.id.clone(), output.clone());
                }
                tool_calls = tool_calls.saturating_add(execution.tool_calls);
                denials = denials.saturating_add(execution.denials);
                evidence.extend(execution.evidence);
                verified_artifacts.extend(execution.verified_artifacts);
                if execution.denials > 0 {
                    events.push(
                        TeamAuditEvent::new(
                            TeamEventKind::ScopeDenied,
                            formation.formation_id.clone(),
                        )
                        .with_node(node.id.clone())
                        .with_role(node.role.clone())
                        .with_reason("子体工具调用被硬隔离拒绝（白名单/只读/领地）")
                        .with_data(json!({ "denials": execution.denials })),
                    );
                }

                let tokens_used = meta_tokens;
                let cache_read_tokens = meta_cache;
                let approval_id = meta_approval_id.clone();
                let approval_status = meta_approval_status.clone();
                let mut outcome = execution.outcome;
                if let Err(err) = charge_with_pool(ledger, &node.role, outcome.cost_units()) {
                    // 已知风险（本轮不修）：额度耗尽时这里会把已经执行成功的节点改判失败。
                    // 等真实出现频次足够高，再决定是否改为「保留产出 + 预算超限告警」。
                    outcome = NodeOutcome::failed(format!("预算记账失败：{err}"), 0).unchanged();
                }
                scheduler.record_execution_meta(
                    &node.id,
                    super::dag::NodeExecutionMeta {
                        tokens_used: meta_tokens,
                        cache_read_tokens: meta_cache,
                        cost_units: Some(outcome.cost_units()),
                        approval_id: meta_approval_id,
                        approval_status: meta_approval_status,
                        evidence_count: meta_evidence_count,
                        verified_artifacts: meta_artifacts,
                        tool_calls: meta_tool_calls,
                        denials: meta_denials,
                    },
                );
                scheduler.finish(&node.id, outcome.clone())?;
                match &outcome {
                    NodeOutcome::Done {
                        output,
                        state_changed,
                        cost_units,
                    } => {
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::NodeCompleted,
                                formation.formation_id.clone(),
                            )
                            .with_node(node.id.clone())
                            .with_role(node.role.clone())
                            .with_data(json!({
                                "output": output,
                                "costUnits": cost_units,
                                "stateChanged": state_changed,
                                "tokensUsed": tokens_used,
                                "cacheReadTokens": cache_read_tokens,
                                "approvalId": approval_id,
                                "approvalStatus": approval_status,
                            })),
                        );
                    }
                    NodeOutcome::Failed {
                        error,
                        state_changed,
                        cost_units,
                    } => {
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::NodeFailed,
                                formation.formation_id.clone(),
                            )
                            .with_node(node.id.clone())
                            .with_role(node.role.clone())
                            .with_reason(error.clone())
                            .with_data(json!({
                                "costUnits": cost_units,
                                "stateChanged": state_changed,
                                "tokensUsed": tokens_used,
                                "cacheReadTokens": cache_read_tokens,
                                "approvalId": approval_id,
                                "approvalStatus": approval_status,
                            })),
                        );
                    }
                }

                if outcome.state_changed() {
                    consecutive_failed.clear();
                } else {
                    consecutive_failed.push(node.id.clone());
                }
                if let Some(signal) = detector.observe_round(outcome.state_changed()) {
                    let anchor = node.id.clone();
                    // 只停触发链：不调用 scheduler.cancel()，也不 break。
                    // 拿不到链归属时 cancel_chain 会返回 owned=false 且不取消任何节点。
                    let chain_cancel = scheduler.cancel_chain(&anchor);
                    let failed_ids = consecutive_failed.clone();
                    events.push(
                        TeamAuditEvent::new(
                            TeamEventKind::StopLossTriggered,
                            formation.formation_id.clone(),
                        )
                        .with_node(anchor.clone())
                        .with_role(node.role.clone())
                        .with_reason(signal.detail.clone())
                        .with_data(json!({
                            "code": signal.code_str(),
                            "repeats": signal.repeats,
                            "owned": chain_cancel.owned,
                            "chain": &chain_cancel.chain,
                            "cancelled": &chain_cancel.cancelled,
                            "kept": &chain_cancel.kept,
                            "consecutiveFailed": &failed_ids,
                        })),
                    );
                    stop_losses.push(StopLossRecord {
                        signal,
                        anchor,
                        consecutive_failed: failed_ids,
                        chain: chain_cancel.chain,
                        cancelled: chain_cancel.cancelled,
                        kept: chain_cancel.kept,
                        owned: chain_cancel.owned,
                    });
                    // 复位：其他链后续的连续失败应形成独立记录，不与本链共用计数。
                    detector.reset();
                    consecutive_failed.clear();
                }

                if !scheduler.has_active_for_role(&node.role) {
                    let returned = ledger.release_idle(&node.role);
                    if returned > 0 {
                        releases.push(BudgetRelease {
                            role: node.role.clone(),
                            returned,
                            pool_after: ledger.pool(),
                        });
                        events.push(
                            TeamAuditEvent::new(
                                TeamEventKind::BudgetChanged,
                                formation.formation_id.clone(),
                            )
                            .with_role(node.role.clone())
                            .with_reason("角色无待执行节点，闲置额度已返还公共池")
                            .with_data(json!({
                                "action": "idle_return",
                                "returned": returned,
                                "poolAfter": ledger.pool(),
                            })),
                        );
                    }
                }
            }
        }

        let mut remaining_roles: Vec<String> = ledger
            .snapshot()
            .roles
            .iter()
            .map(|role| role.role.clone())
            .collect();
        remaining_roles.sort();
        for role in remaining_roles {
            let returned = ledger.release_idle(&role);
            if returned > 0 {
                releases.push(BudgetRelease {
                    role: role.clone(),
                    returned,
                    pool_after: ledger.pool(),
                });
                events.push(
                    TeamAuditEvent::new(
                        TeamEventKind::BudgetChanged,
                        formation.formation_id.clone(),
                    )
                    .with_role(role)
                    .with_reason("运行结束，剩余闲置额度返还公共池")
                    .with_data(json!({
                        "action": "final_idle_return",
                        "returned": returned,
                        "poolAfter": ledger.pool(),
                    })),
                );
            }
        }

        let nodes = scheduler.snapshots();
        let verdict = verdict_of(&nodes, None, scheduler.is_settled());
        events.push(
            TeamAuditEvent::new(TeamEventKind::VerdictIssued, formation.formation_id.clone())
                .with_reason(verdict.reason.clone())
                .with_data(json!({
                    "code": verdict.code,
                    "completed": verdict.completed,
                    "failed": verdict.failed,
                    "blocked": verdict.blocked,
                    "cancelled": verdict.cancelled,
                    "settled": scheduler.is_settled(),
                })),
        );

        Ok(RunReport {
            formation_id: formation.formation_id.clone(),
            batches,
            nodes,
            ledger: ledger.snapshot(),
            events,
            stop: stop_losses.first().map(|record| record.signal.clone()),
            stop_losses,
            releases,
            settled: scheduler.is_settled(),
            verdict,
            evidence,
            tool_calls,
            denials,
            verified_artifacts,
            outputs,
        })
    }
}

fn formation_event(formation: &FormationPlan) -> TeamAuditEvent {
    let roles: Vec<serde_json::Value> = formation
        .roles
        .iter()
        .map(|role| {
            json!({
                "id": role.id,
                "kind": role.kind.as_str(),
                "task": role.task.as_str(),
                "tier": role.tier.as_str(),
                "readOnly": role.read_only,
                "territory": role.territory,
                "budgetBp": role.budget_bp,
            })
        })
        .collect();
    TeamAuditEvent::new(
        TeamEventKind::FormationCreated,
        formation.formation_id.clone(),
    )
    .with_reason(formation.width_reason.clone())
    .with_data(json!({
        "widthLimit": formation.width_limit,
        "widthCode": formation.width_code,
        "widthReason": formation.width_reason,
        "roles": roles,
        "notes": formation.notes,
    }))
}

fn budget_pressure_bp(ledger: &TeamLedger) -> u32 {
    let snapshot = ledger.snapshot();
    if snapshot.total == 0 {
        return 10_000;
    }
    let ratio = u128::from(snapshot.used) * 10_000 / u128::from(snapshot.total);
    (ratio as u32).min(10_000)
}

fn charge_with_pool(ledger: &mut TeamLedger, role: &str, cost: u64) -> Result<(), LedgerError> {
    let need = cost.saturating_sub(ledger.remaining_for(role));
    if need > 0 && ledger.pool() > 0 {
        let borrow = need.min(ledger.pool());
        ledger.grant_from_pool(role, borrow)?;
    }
    ledger.charge(role, cost)
}

fn verdict_of(nodes: &[NodeSnapshot], stop: Option<&StopSignal>, settled: bool) -> Verdict {
    let mut completed = 0usize;
    let mut failed = 0usize;
    let mut blocked = 0usize;
    let mut cancelled = 0usize;
    for node in nodes {
        match node.state {
            NodeState::Done => completed += 1,
            NodeState::Failed => failed += 1,
            NodeState::Blocked => blocked += 1,
            NodeState::Cancelled => cancelled += 1,
            NodeState::Pending | NodeState::Running => {}
        }
    }
    let (code, reason) = if stop.is_some() {
        (
            "stopped".to_string(),
            "止损触发，运行已中止（只针对病态循环/失败重试）".to_string(),
        )
    } else if !settled {
        ("partial".to_string(), "仍有节点未到达终态".to_string())
    } else if failed > 0 || blocked > 0 {
        (
            "failed".to_string(),
            format!("有 {failed} 个节点失败、{blocked} 个下游被隔离；无关分支已跑完"),
        )
    } else if cancelled > 0 {
        (
            "cancelled".to_string(),
            format!("有 {cancelled} 个节点被取消"),
        )
    } else {
        ("pass".to_string(), "全部节点完成".to_string())
    };
    Verdict {
        code,
        reason,
        completed,
        failed,
        blocked,
        cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::budget::BudgetShare;
    use crate::team::dag::{AdaptiveWidthPolicy, DagNode};
    use crate::team::formation::{
        AdaptiveFormationPolicy, FormationInputs, TaskScale, TeamSwitches,
    };
    use crate::team::routing::{route, Difficulty, RoleKind, TaskKind};

    fn compile(switches: TeamSwitches, budget: u64) -> (FormationPlan, TeamLedger) {
        let plan = FormationPlan::compile(
            &FormationInputs::new(switches).with_budget(budget),
            &AdaptiveFormationPolicy::default(),
        )
        .expect("编队应可编译");
        let shares: Vec<BudgetShare> = plan
            .roles
            .iter()
            .map(|role| BudgetShare::new(role.id.clone(), role.budget_bp))
            .collect();
        let ledger = TeamLedger::new(budget, &shares).expect("份额合计 10000");
        (plan, ledger)
    }

    fn spec(nodes: Vec<DagNode>) -> DagSpec {
        DagSpec::new(nodes).expect("DAG 应合法")
    }

    fn policy() -> AdaptiveWidthPolicy {
        AdaptiveWidthPolicy {
            base: 2,
            ceiling: 8,
        }
    }

    fn state_of(report: &RunReport, id: &str) -> NodeState {
        report
            .nodes
            .iter()
            .find(|node| node.id == id)
            .map(|node| node.state)
            .expect("报告里必须有该节点")
    }

    fn event_kinds(report: &RunReport) -> Vec<&'static str> {
        report
            .events
            .iter()
            .map(|event| event.kind.as_str())
            .collect()
    }

    #[test]
    fn dag_role_must_exist_in_formation() {
        let (plan, mut ledger) = compile(
            TeamSwitches {
                sub_agents: Some(0),
                ..Default::default()
            },
            100,
        );
        let mut executor = FakeExecutor::new().script("orphan", NodeOutcome::done("x", 10));
        let err = TeamRunner::new(&policy())
            .run(
                &plan,
                spec(vec![DagNode::new("orphan", "worker-1", RoleKind::Worker)]),
                &mut executor,
                &mut ledger,
            )
            .expect_err("编队里没有 worker-1，必须在派发前拒绝");
        assert!(matches!(
            err,
            RunError::UnknownRole { ref node, ref role }
                if node == "orphan" && role == "worker-1"
        ));
    }

    #[test]
    fn scenario_simple_qa_runs_solo_and_returns_idle_budget() {
        let switches = TeamSwitches {
            sub_agents: Some(0),
            task_scale: TaskScale {
                modules: 0,
                steps: 2,
                difficulty: Difficulty::Low,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 100);
        assert_eq!(plan.roles.len(), 1, "简单问答只有主控");
        assert_eq!(plan.width_limit, 1, "单节点宽度为 1");

        let mut executor = FakeExecutor::new().script("answer", NodeOutcome::done("42", 20));
        let policy_snapshot = policy();
        let runner = TeamRunner::new(&policy_snapshot).with_session("scenario-1");
        let report = runner
            .run(
                &plan,
                spec(vec![DagNode::new("answer", "lead", RoleKind::Lead)]),
                &mut executor,
                &mut ledger,
            )
            .expect("简单问答应跑通");

        assert_eq!(report.batches.len(), 1);
        assert_eq!(report.batches[0].dispatched, vec!["answer"]);
        assert_eq!(state_of(&report, "answer"), NodeState::Done);
        assert_eq!(report.verdict.code, "pass");
        assert_eq!(executor.calls(), ["answer"]);
        assert!(
            report
                .releases
                .iter()
                .any(|release| release.role == "lead" && release.returned == 80),
            "主控用 20 后应返还 80：{:?}",
            report.releases
        );
        assert_eq!(report.ledger.used, 20);
        assert!(event_kinds(&report).contains(&"team.verdict.issued"));
        println!(
            "[scenario-1 简单问答] width={} batches={} state=Done used={} released={} verdict={}",
            report.batches[0].width,
            report.batches.len(),
            report.ledger.used,
            report.releases.iter().map(|r| r.returned).sum::<u64>(),
            report.verdict.code
        );
    }

    #[test]
    fn scenario_single_file_fix_is_sequential_and_releases_idle_budget() {
        let switches = TeamSwitches {
            sub_agents: Some(1),
            expert_team: true,
            task_scale: TaskScale {
                modules: 1,
                steps: 3,
                difficulty: Difficulty::Low,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 1000);
        assert!(plan.role("reviewer").is_some(), "专家团队带审查者");
        assert!(plan.role("worker-1").is_some());

        let mut executor = FakeExecutor::new()
            .script("inspect", NodeOutcome::done("read file", 10))
            .script("patch", NodeOutcome::done("patched", 30))
            .script("verify", NodeOutcome::done("verified", 10));
        let report = TeamRunner::new(&policy())
            .with_session("scenario-2")
            .run(
                &plan,
                spec(vec![
                    DagNode::new("inspect", "worker-1", RoleKind::Worker),
                    DagNode::new("patch", "worker-1", RoleKind::Worker)
                        .as_write("file:src/lib.rs")
                        .with_deps(vec!["inspect".to_string()])
                        .with_priority(5),
                    DagNode::new("verify", "reviewer", RoleKind::Reviewer)
                        .with_deps(vec!["patch".to_string()]),
                ]),
                &mut executor,
                &mut ledger,
            )
            .expect("单文件修复应跑通");

        assert_eq!(report.batches.len(), 3, "有依赖时逐段执行");
        assert_eq!(report.batches[0].dispatched, vec!["inspect"]);
        assert_eq!(report.batches[1].dispatched, vec!["patch"]);
        assert_eq!(report.batches[2].dispatched, vec!["verify"]);
        assert_eq!(report.verdict.code, "pass");
        let worker_release = report
            .releases
            .iter()
            .find(|release| release.role == "worker-1")
            .expect("子体预算应被回收");
        assert_eq!(worker_release.returned, 430, "授权 470、用 40 ⇒ 返还 430");
        assert_eq!(report.ledger.used, 50);
        println!(
            "[scenario-2 单文件修复] batches={} order={:?} workerReturned={} used={} verdict={}",
            report.batches.len(),
            report
                .batches
                .iter()
                .flat_map(|batch| batch.dispatched.clone())
                .collect::<Vec<_>>(),
            worker_release.returned,
            report.ledger.used,
            report.verdict.code
        );
    }

    #[test]
    fn scenario_cross_module_parallel_uses_full_policy_width() {
        let switches = TeamSwitches {
            sub_agents: Some(2),
            task_scale: TaskScale {
                modules: 2,
                steps: 6,
                difficulty: Difficulty::Medium,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 1500);
        let mut executor = FakeExecutor::new()
            .script("mod-a", NodeOutcome::done("a done", 10))
            .script("mod-b", NodeOutcome::done("b done", 10))
            .script("integrate", NodeOutcome::done("integrated", 10));
        let report = TeamRunner::new(&policy())
            .with_session("scenario-3")
            .run(
                &plan,
                spec(vec![
                    DagNode::new("mod-a", "worker-1", RoleKind::Worker).as_write("module:a"),
                    DagNode::new("mod-b", "worker-2", RoleKind::Worker).as_write("module:b"),
                    DagNode::new("integrate", "lead", RoleKind::Lead)
                        .with_deps(vec!["mod-a".to_string(), "mod-b".to_string()]),
                ]),
                &mut executor,
                &mut ledger,
            )
            .expect("跨模块并行应跑通");

        assert_eq!(report.batches.len(), 2);
        assert_eq!(
            report.batches[0].dispatched,
            vec!["mod-a", "mod-b"],
            "不同领地的写节点必须在同一批并行"
        );
        assert_eq!(report.batches[0].width, 2);
        assert!(
            report.batches[0].width_reason.contains("ready=2"),
            "宽度理由必须可复盘：{}",
            report.batches[0].width_reason
        );
        assert!(report.batches[0].deferred.is_empty());
        assert_eq!(report.batches[1].dispatched, vec!["integrate"]);
        assert_eq!(report.verdict.code, "pass");
        println!(
            "[scenario-3 跨模块并行] batch0={:?} width={} reason={} batch1={:?} verdict={}",
            report.batches[0].dispatched,
            report.batches[0].width,
            report.batches[0].width_code,
            report.batches[1].dispatched,
            report.verdict.code
        );
    }

    #[test]
    fn scenario_swarm_enumeration_is_parallel_and_read_only() {
        let switches = TeamSwitches {
            sub_agents: Some(0),
            swarm: true,
            task_scale: TaskScale {
                modules: 2,
                steps: 2,
                difficulty: Difficulty::Low,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 1000);
        assert_eq!(plan.width_limit, 2, "预算充足时蜂群保留两个并行节点");
        for role in plan.roles.iter().filter(|r| r.kind == RoleKind::SwarmNode) {
            assert!(role.read_only, "蜂群角色 {} 必须只读", role.id);
        }
        assert!(matches!(
            route(RoleKind::SwarmNode, TaskKind::CodeEdit, Difficulty::Low),
            Err(super::super::routing::RouteError::SwarmWriteForbidden { .. })
        ));

        let mut executor = FakeExecutor::new()
            .script("enum-1", NodeOutcome::done("found 3", 10))
            .script("enum-2", NodeOutcome::done("found 5", 10));
        let report = TeamRunner::new(&policy())
            .with_session("scenario-4")
            .run(
                &plan,
                spec(vec![
                    DagNode::new("enum-1", "swarm-1", RoleKind::SwarmNode),
                    DagNode::new("enum-2", "swarm-2", RoleKind::SwarmNode),
                ]),
                &mut executor,
                &mut ledger,
            )
            .expect("蜂群枚举应跑通");

        assert_eq!(report.batches.len(), 1);
        assert_eq!(report.batches[0].dispatched, vec!["enum-1", "enum-2"]);
        assert_eq!(report.batches[0].width, 2);
        assert_eq!(report.verdict.code, "pass");
        assert!(report
            .nodes
            .iter()
            .all(|node| !node.write && node.territory.is_none()));
        println!(
            "[scenario-4 蜂群只读枚举] dispatched={:?} width={} writeNodes={} verdict={}",
            report.batches[0].dispatched,
            report.batches[0].width,
            report.nodes.iter().filter(|node| node.write).count(),
            report.verdict.code
        );
    }

    #[test]
    fn scenario_failure_isolation_keeps_unrelated_branch_running() {
        let switches = TeamSwitches {
            sub_agents: Some(2),
            task_scale: TaskScale {
                modules: 2,
                steps: 4,
                difficulty: Difficulty::Medium,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 1000);
        let mut executor = FakeExecutor::new()
            .script("a", NodeOutcome::failed("编译失败", 5))
            .script("b", NodeOutcome::done("b ok", 10))
            .script("b-follow", NodeOutcome::done("b follow ok", 10));
        let report = TeamRunner::new(&policy())
            .with_session("scenario-5")
            .run(
                &plan,
                spec(vec![
                    DagNode::new("a", "worker-1", RoleKind::Worker).as_write("module:a"),
                    DagNode::new("a-follow", "worker-1", RoleKind::Worker)
                        .as_write("module:a")
                        .with_deps(vec!["a".to_string()]),
                    DagNode::new("b", "worker-2", RoleKind::Worker).as_write("module:b"),
                    DagNode::new("b-follow", "worker-2", RoleKind::Worker)
                        .as_write("module:b")
                        .with_deps(vec!["b".to_string()]),
                ]),
                &mut executor,
                &mut ledger,
            )
            .expect("失败隔离应跑通");

        assert_eq!(state_of(&report, "a"), NodeState::Failed);
        assert_eq!(state_of(&report, "a-follow"), NodeState::Blocked);
        assert_eq!(state_of(&report, "b"), NodeState::Done);
        assert_eq!(state_of(&report, "b-follow"), NodeState::Done);
        assert_eq!(report.verdict.code, "failed");
        assert!(report.verdict.blocked >= 1);
        assert!(
            report
                .releases
                .iter()
                .any(|release| release.role == "worker-1" && release.returned > 0),
            "失败分支的闲置预算必须能回收：{:?}",
            report.releases
        );
        assert!(event_kinds(&report).contains(&"team.node.failed"));
        println!(
            "[scenario-5 中途失败隔离] states={{a:Failed, a-follow:Blocked, b:Done, b-follow:Done}} releasedWorker1={} used={} verdict={}",
            report
                .releases
                .iter()
                .find(|r| r.role == "worker-1")
                .map(|r| r.returned)
                .unwrap_or(0),
            report.ledger.used,
            report.verdict.code
        );
    }

    #[test]
    fn stop_loss_cancels_only_the_triggering_chain() {
        let switches = TeamSwitches {
            sub_agents: Some(3),
            task_scale: TaskScale {
                modules: 3,
                steps: 4,
                difficulty: Difficulty::Medium,
            },
            ..Default::default()
        };
        let (plan, mut ledger) = compile(switches, 1000);
        let mut executor = FakeExecutor::new()
            .script("a1", NodeOutcome::failed("崩了", 5))
            .script("a2", NodeOutcome::failed("崩了", 5))
            .script("a3", NodeOutcome::failed("崩了", 5))
            .script("b1", NodeOutcome::done("b1 ok", 10))
            .script("b2", NodeOutcome::done("b2 ok", 10))
            .script("c1", NodeOutcome::done("c1 ok", 10));

        let report = TeamRunner::new(&policy())
            .with_session("scenario-stop-loss-chain")
            .run(
                &plan,
                spec(vec![
                    DagNode::new("a1", "worker-1", RoleKind::Worker),
                    DagNode::new("a2", "worker-1", RoleKind::Worker),
                    DagNode::new("a3", "worker-1", RoleKind::Worker),
                    DagNode::new("b1", "worker-2", RoleKind::Worker),
                    DagNode::new("b2", "worker-2", RoleKind::Worker),
                    DagNode::new("c1", "worker-3", RoleKind::Worker),
                ]),
                &mut executor,
                &mut ledger,
            )
            .expect("链级止损不应让整单报错");

        // 触发链 3 连败 → 该链停；另两条链必须全部跑完。
        assert_eq!(state_of(&report, "a1"), NodeState::Failed);
        assert_eq!(state_of(&report, "a2"), NodeState::Failed);
        assert_eq!(state_of(&report, "a3"), NodeState::Failed);
        assert_eq!(state_of(&report, "b1"), NodeState::Done);
        assert_eq!(state_of(&report, "b2"), NodeState::Done);
        assert_eq!(state_of(&report, "c1"), NodeState::Done);

        assert_eq!(report.stop_losses.len(), 1, "止损必须留下可查记录");
        let record = &report.stop_losses[0];
        assert_eq!(
            record.consecutive_failed,
            vec!["a1".to_string(), "a2".to_string(), "a3".to_string()],
            "记录必须说清连续失败的是哪几个"
        );
        assert!(
            record.cancelled.is_empty(),
            "同链节点已失败/已隔离，没有额外的跨链连坐"
        );
        assert!(
            record.kept.contains(&"b1".to_string()) && record.kept.contains(&"c1".to_string()),
            "未取消的节点必须留在记录里：{:?}",
            record.kept
        );
        assert_eq!(report.verdict.code, "failed");
    }
}
