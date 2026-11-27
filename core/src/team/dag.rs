//! DAG 调度器：依赖、策略化并行宽度、领地互斥、失败隔离、可取消。
//!
//! 这里的「并行」是**派发批次**的并行：`dispatch_batch` 一次允许最多 N 个节点
//! 同时进入 Running，真实执行器可以并发跑这批节点。内核只负责准入判断。
//!
//! 宽度不再是一个写死的常量：每一轮由 [`WidthPolicy`] 依据「就绪数、运行数、
//! 已完成数、失败数、预算压力、是否已有进展」决定，并把决策理由写进
//! [`DispatchDecision`]，供审计事件原样带走。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::routing::RoleKind;

/// 节点状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeState {
    /// 等待依赖。
    Pending,
    /// 已派发，等待结果。
    Running,
    /// 完成。
    Done,
    /// 失败。
    Failed,
    /// 依赖失败，被隔离。
    Blocked,
    /// 已取消。
    Cancelled,
}

impl NodeState {
    /// 是否终态。
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            NodeState::Done | NodeState::Failed | NodeState::Blocked | NodeState::Cancelled
        )
    }

    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            NodeState::Pending => "pending",
            NodeState::Running => "running",
            NodeState::Done => "done",
            NodeState::Failed => "failed",
            NodeState::Blocked => "blocked",
            NodeState::Cancelled => "cancelled",
        }
    }
}

/// 一个调度节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DagNode {
    /// 稳定 id。
    pub id: String,
    /// 所属角色 id（对应 `FormationPlan.roles[].id`）。
    pub role: String,
    /// 角色种类。
    pub role_kind: RoleKind,
    /// 依赖节点 id。
    pub deps: Vec<String>,
    /// 写领地；只读节点可为 `None`。
    pub territory: Option<String>,
    /// 是否写节点（写节点必须声明领地，且同领地互斥）。
    pub write: bool,
    /// 同批排序优先级（数值大者先）。
    pub priority: i32,
}

impl DagNode {
    /// 构造一个只读节点。
    pub fn new(id: impl Into<String>, role: impl Into<String>, role_kind: RoleKind) -> Self {
        Self {
            id: id.into(),
            role: role.into(),
            role_kind,
            deps: Vec::new(),
            territory: None,
            write: false,
            priority: 0,
        }
    }

    /// 设置依赖。
    pub fn with_deps(mut self, deps: Vec<String>) -> Self {
        self.deps = deps;
        self
    }

    /// 标记为写节点并声明领地。
    pub fn as_write(mut self, territory: impl Into<String>) -> Self {
        self.territory = Some(territory.into());
        self.write = true;
        self
    }

    /// 设置优先级。
    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }
}

/// 节点执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeOutcome {
    /// 成功。
    Done {
        /// 产出摘要。
        output: String,
        /// 本轮是否产生了状态变化（供止损检测）。
        state_changed: bool,
        /// 消耗的预算单位。
        cost_units: u64,
    },
    /// 失败。
    Failed {
        /// 错误摘要。
        error: String,
        /// 本轮是否产生了状态变化（供止损检测）。
        state_changed: bool,
        /// 消耗的预算单位。
        cost_units: u64,
    },
}

impl NodeOutcome {
    /// 成功结果（默认视为有状态变化）。
    pub fn done(output: impl Into<String>, cost_units: u64) -> Self {
        NodeOutcome::Done {
            output: output.into(),
            state_changed: true,
            cost_units,
        }
    }

    /// 失败结果（默认视为无状态变化）。
    pub fn failed(error: impl Into<String>, cost_units: u64) -> Self {
        NodeOutcome::Failed {
            error: error.into(),
            state_changed: false,
            cost_units,
        }
    }

    /// 标记为「没有产生状态变化」，供止损检测。
    pub fn unchanged(mut self) -> Self {
        match &mut self {
            NodeOutcome::Done { state_changed, .. } | NodeOutcome::Failed { state_changed, .. } => {
                *state_changed = false
            }
        }
        self
    }

    /// 是否成功。
    pub fn is_done(&self) -> bool {
        matches!(self, NodeOutcome::Done { .. })
    }

    /// 是否产生状态变化。
    pub fn state_changed(&self) -> bool {
        match self {
            NodeOutcome::Done { state_changed, .. } | NodeOutcome::Failed { state_changed, .. } => {
                *state_changed
            }
        }
    }

    /// 消耗预算。
    pub fn cost_units(&self) -> u64 {
        match self {
            NodeOutcome::Done { cost_units, .. } | NodeOutcome::Failed { cost_units, .. } => {
                *cost_units
            }
        }
    }

    /// 失败错误摘要。
    pub fn error(&self) -> Option<&str> {
        match self {
            NodeOutcome::Done { .. } => None,
            NodeOutcome::Failed { error, .. } => Some(error),
        }
    }
}

/// DAG 定义。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DagSpec {
    nodes: Vec<DagNode>,
}

/// DAG 定义错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DagError {
    /// 空 DAG。
    #[error("任务 DAG 为空")]
    Empty,
    /// 节点 id 重复。
    #[error("节点 id 重复：{0}")]
    DuplicateNode(String),
    /// 依赖未知节点。
    #[error("节点 {node} 依赖未知节点 {dep}")]
    UnknownDependency {
        /// 节点 id。
        node: String,
        /// 依赖 id。
        dep: String,
    },
    /// 自依赖。
    #[error("节点 {0} 依赖自己")]
    SelfDependency(String),
    /// 写节点没有领地。
    #[error("写节点 {0} 必须声明领地（territory）")]
    WriteWithoutTerritory(String),
    /// 只读角色被声明为写节点。
    #[error("节点 {node} 的角色 {kind} 只读，不得声明写领地")]
    WriteForbiddenForRole {
        /// 节点 id。
        node: String,
        /// 角色种类。
        kind: String,
    },
    /// 有环。
    #[error("任务 DAG 存在环，剩余节点：{0:?}")]
    Cycle(Vec<String>),
    /// 未知节点。
    #[error("未知节点：{0}")]
    UnknownNode(String),
    /// 节点不在运行态。
    #[error("节点 {0} 当前不在运行态：{1:?}")]
    NotRunning(String, NodeState),
    /// 调度死锁。
    #[error("任务 DAG 调度死锁：仍有待执行节点，但没有可派发节点")]
    Deadlock,
}

impl DagSpec {
    /// 构造并校验 DAG。
    pub fn new(nodes: Vec<DagNode>) -> Result<Self, DagError> {
        if nodes.is_empty() {
            return Err(DagError::Empty);
        }
        let mut ids = BTreeSet::new();
        for node in &nodes {
            if !ids.insert(node.id.clone()) {
                return Err(DagError::DuplicateNode(node.id.clone()));
            }
        }
        for node in &nodes {
            if node.write && node.role_kind != RoleKind::Worker {
                return Err(DagError::WriteForbiddenForRole {
                    node: node.id.clone(),
                    kind: node.role_kind.as_str().to_string(),
                });
            }
            if node.write && node.territory.is_none() {
                return Err(DagError::WriteWithoutTerritory(node.id.clone()));
            }
            for dep in &node.deps {
                if dep == &node.id {
                    return Err(DagError::SelfDependency(node.id.clone()));
                }
                if !ids.contains(dep) {
                    return Err(DagError::UnknownDependency {
                        node: node.id.clone(),
                        dep: dep.clone(),
                    });
                }
            }
        }

        let mut indegree: BTreeMap<&str, usize> =
            nodes.iter().map(|node| (node.id.as_str(), 0)).collect();
        let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for node in &nodes {
            for dep in &node.deps {
                adjacency
                    .entry(dep.as_str())
                    .or_default()
                    .push(node.id.as_str());
                if let Some(value) = indegree.get_mut(node.id.as_str()) {
                    *value += 1;
                }
            }
        }
        let mut queue: BTreeSet<&str> = indegree
            .iter()
            .filter(|(_, degree)| **degree == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut processed = 0usize;
        while let Some(first) = queue.iter().next().copied() {
            queue.remove(first);
            processed += 1;
            if let Some(children) = adjacency.get(first) {
                for child in children {
                    let child = *child;
                    if let Some(value) = indegree.get_mut(child) {
                        *value -= 1;
                        if *value == 0 {
                            queue.insert(child);
                        }
                    }
                }
            }
        }
        if processed != nodes.len() {
            let remaining: Vec<String> = indegree
                .iter()
                .filter(|(_, degree)| **degree > 0)
                .map(|(id, _)| id.to_string())
                .collect();
            return Err(DagError::Cycle(remaining));
        }

        Ok(Self { nodes })
    }

    /// 节点视图。
    pub fn nodes(&self) -> &[DagNode] {
        &self.nodes
    }

    /// 辩论裁决落地：把一个节点的执行角色换成另一个已存在的角色。
    ///
    /// 只允许换角色、不换 `write/territory/deps` 等结构字段；新角色必须是
    /// `Worker`（写节点）或与节点写属性一致，否则保持 DAG 不变量并拒绝。
    pub fn set_node_role(
        &mut self,
        node_id: &str,
        role: impl Into<String>,
        role_kind: RoleKind,
    ) -> Result<(), DagError> {
        let role = role.into();
        let node = self
            .nodes
            .iter_mut()
            .find(|node| node.id == node_id)
            .ok_or_else(|| DagError::UnknownNode(node_id.to_string()))?;
        if node.write && role_kind != RoleKind::Worker {
            return Err(DagError::WriteForbiddenForRole {
                node: node_id.to_string(),
                kind: role_kind.as_str().to_string(),
            });
        }
        node.role = role;
        node.role_kind = role_kind;
        Ok(())
    }
}

/// 宽度策略输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidthInput {
    /// 就绪节点数。
    pub ready: usize,
    /// 正在运行节点数。
    pub running: usize,
    /// 已成功节点数。
    pub completed: usize,
    /// 已失败节点数。
    pub failed: usize,
    /// 已隔离节点数。
    pub blocked: usize,
    /// 是否已观察到实际进展（成功节点 / 依赖推进）。
    pub progress: bool,
    /// 预算压力（0 = 充裕，10000 = 接近耗尽）。
    pub budget_pressure_bp: u32,
}

/// 宽度决策。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidthDecision {
    /// 本轮允许的最大并发数。
    pub width: u32,
    /// 稳定理由码。
    pub code: String,
    /// 可读理由（写进审计事件）。
    pub reason: String,
}

/// 并行宽度策略挂点。
///
/// `Send + Sync` 是生产约束：编队派发在 `tokio::spawn` 的异步回合里执行，
/// 持有 `&dyn WidthPolicy` 的 runner 必须能跨线程（否则整个网关回合无法编译）。
pub trait WidthPolicy: Send + Sync {
    /// 决定本轮宽度。
    fn decide(&self, input: &WidthInput) -> WidthDecision;
}

/// 自适应宽度策略：有进展才扩宽，预算紧张就收缩，不设固定墙。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveWidthPolicy {
    /// 无进展时的保守基线宽度。
    pub base: u32,
    /// 可配置容量上限（真实执行器的物理并发上限，不是产品规则）。
    pub ceiling: u32,
}

impl Default for AdaptiveWidthPolicy {
    fn default() -> Self {
        Self {
            base: 2,
            ceiling: 64,
        }
    }
}

impl WidthPolicy for AdaptiveWidthPolicy {
    fn decide(&self, input: &WidthInput) -> WidthDecision {
        if input.ready == 0 {
            return WidthDecision {
                width: 0,
                code: "no_ready".to_string(),
                reason: "没有就绪节点".to_string(),
            };
        }
        let ceiling_left = self.ceiling.saturating_sub(input.running as u32);
        if ceiling_left == 0 {
            return WidthDecision {
                width: 0,
                code: "capacity_full".to_string(),
                reason: format!(
                    "运行中 {} 已达可配置容量上限 {}",
                    input.running, self.ceiling
                ),
            };
        }

        let mut width = if input.progress {
            self.base + (input.completed / 2) as u32
        } else {
            self.base
        };
        let mut code = if input.progress {
            "progress_expanded".to_string()
        } else {
            "conservative_start".to_string()
        };

        if input.budget_pressure_bp >= 8_000 {
            width = (width / 2).max(1);
            code = "budget_pressure".to_string();
        }
        width = width
            .min(self.ceiling)
            .min((input.running as u32).saturating_add(input.ready as u32));

        let reason = format!(
            "ready={} running={} completed={} failed={} blocked={} progress={} pressure={}bp → width={}（容量上限 {}，可配置）",
            input.ready,
            input.running,
            input.completed,
            input.failed,
            input.blocked,
            input.progress,
            input.budget_pressure_bp,
            width,
            self.ceiling
        );
        if width == 0 {
            WidthDecision {
                width: 0,
                code: "no_capacity".to_string(),
                reason,
            }
        } else {
            WidthDecision {
                width,
                code,
                reason,
            }
        }
    }
}

/// 被推迟的节点及理由。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeferredNode {
    /// 节点 id。
    pub id: String,
    /// 稳定理由码（`width` / `territory` / `cancelled`）。
    pub code: String,
    /// 可读理由。
    pub reason: String,
}

/// 一轮派发决策（含「为什么是现在这个宽度/顺序」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchDecision {
    /// 本轮宽度。
    pub width: u32,
    /// 宽度理由码。
    pub width_code: String,
    /// 宽度理由。
    pub width_reason: String,
    /// 本轮就绪节点排序（优先级降序、id 升序）。
    pub ready_order: Vec<String>,
    /// 实际派发节点。
    pub dispatched: Vec<String>,
    /// 被推迟节点。
    pub deferred: Vec<DeferredNode>,
}

#[derive(Debug, Clone)]
struct NodeRuntime {
    node: DagNode,
    state: NodeState,
    meta: NodeExecutionMeta,
}

/// DAG 调度器。
pub struct DagScheduler<'p> {
    nodes: BTreeMap<String, NodeRuntime>,
    width_policy: Box<dyn WidthPolicy + 'p>,
    running: BTreeSet<String>,
    locked_territories: BTreeMap<String, String>,
    cancelled: bool,
    completed: usize,
    failed: usize,
    blocked: usize,
    progress: bool,
    budget_pressure_bp: u32,
    last_decision: Option<DispatchDecision>,
}

/// 节点快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeSnapshot {
    /// 节点 id。
    pub id: String,
    /// 角色 id。
    pub role: String,
    /// 角色种类。
    pub role_kind: RoleKind,
    /// 状态。
    pub state: NodeState,
    /// 领地。
    pub territory: Option<String>,
    /// 是否写节点。
    pub write: bool,
    /// 优先级。
    pub priority: i32,
    /// 依赖的上游节点 id（真实 DAG 边，不是前端推断）。
    pub deps: Vec<String>,
    /// 真实 token 用量；未执行 / 无台账时为 `None`（绝不写 0 冒充）。
    pub tokens_used: Option<u64>,
    /// 命中缓存的输入 token；口径同 usage 台账。
    pub cache_read_tokens: Option<u64>,
    /// 本次执行计入预算账本的 cost units（工具调用 + 1）。
    pub cost_units: Option<u64>,
    /// 节点级审批 id（写节点审批开启且真实挂起过才有值）。
    pub approval_id: Option<String>,
    /// 审批终态：`approved` / `denied` / `timeout`；未审批为 `None`。
    pub approval_status: Option<String>,
    /// 本节点真实证据条数。
    pub evidence_count: u32,
    /// 本节点已核验产物路径。
    pub verified_artifacts: Vec<String>,
    /// 本节点工具调用次数。
    pub tool_calls: u32,
    /// 本节点被硬隔离拒绝的工具调用次数。
    pub denials: u32,
}

/// 执行阶段回填到节点的真实计量与审批信息。
#[derive(Debug, Clone, Default)]
pub struct NodeExecutionMeta {
    /// 真实 token 用量。
    pub tokens_used: Option<u64>,
    /// 命中缓存的输入 token。
    pub cache_read_tokens: Option<u64>,
    /// 计入预算账本的 cost units。
    pub cost_units: Option<u64>,
    /// 节点审批 id。
    pub approval_id: Option<String>,
    /// 审批终态。
    pub approval_status: Option<String>,
    /// 证据条数。
    pub evidence_count: u32,
    /// 已核验产物。
    pub verified_artifacts: Vec<String>,
    /// 工具调用次数。
    pub tool_calls: u32,
    /// 被拒绝次数。
    pub denials: u32,
}

impl<'p> DagScheduler<'p> {
    /// 构造调度器；`spec` 必须已通过 [`DagSpec::new`] 校验。
    pub fn new<P: WidthPolicy + 'p>(spec: DagSpec, width_policy: P) -> Self {
        let nodes = spec
            .nodes
            .into_iter()
            .map(|node| {
                let runtime = NodeRuntime {
                    node,
                    state: NodeState::Pending,
                    meta: NodeExecutionMeta::default(),
                };
                (runtime.node.id.clone(), runtime)
            })
            .collect();
        Self {
            nodes,
            width_policy: Box::new(width_policy),
            running: BTreeSet::new(),
            locked_territories: BTreeMap::new(),
            cancelled: false,
            completed: 0,
            failed: 0,
            blocked: 0,
            progress: false,
            budget_pressure_bp: 0,
            last_decision: None,
        }
    }

    /// 更新预算压力（0–10000），供下一轮宽度决策。
    pub fn set_budget_pressure(&mut self, pressure_bp: u32) {
        self.budget_pressure_bp = pressure_bp.min(10_000);
    }

    /// 取节点定义。
    pub fn node(&self, id: &str) -> Option<&DagNode> {
        self.nodes.get(id).map(|runtime| &runtime.node)
    }

    /// 取节点状态。
    pub fn status(&self, id: &str) -> Option<NodeState> {
        self.nodes.get(id).map(|runtime| runtime.state)
    }

    /// 最近一次派发决策。
    pub fn last_decision(&self) -> Option<&DispatchDecision> {
        self.last_decision.as_ref()
    }

    /// 运行中节点数。
    pub fn running_count(&self) -> usize {
        self.running.len()
    }

    /// 是否全部到达终态。
    pub fn is_settled(&self) -> bool {
        self.nodes
            .values()
            .all(|runtime| runtime.state.is_terminal())
    }

    /// 某角色是否还有未终结节点（用于判断能否回收闲置预算）。
    pub fn has_active_for_role(&self, role: &str) -> bool {
        self.nodes.values().any(|runtime| {
            runtime.node.role == role
                && matches!(runtime.state, NodeState::Pending | NodeState::Running)
        })
    }

    /// 节点快照（按 id 升序，确定性）。
    pub fn snapshots(&self) -> Vec<NodeSnapshot> {
        self.nodes
            .values()
            .map(|runtime| NodeSnapshot {
                id: runtime.node.id.clone(),
                role: runtime.node.role.clone(),
                role_kind: runtime.node.role_kind,
                state: runtime.state,
                territory: runtime.node.territory.clone(),
                write: runtime.node.write,
                priority: runtime.node.priority,
                deps: runtime.node.deps.clone(),
                tokens_used: runtime.meta.tokens_used,
                cache_read_tokens: runtime.meta.cache_read_tokens,
                cost_units: runtime.meta.cost_units,
                approval_id: runtime.meta.approval_id.clone(),
                approval_status: runtime.meta.approval_status.clone(),
                evidence_count: runtime.meta.evidence_count,
                verified_artifacts: runtime.meta.verified_artifacts.clone(),
                tool_calls: runtime.meta.tool_calls,
                denials: runtime.meta.denials,
            })
            .collect()
    }

    /// 回填一次真实执行产生的计量 / 审批 / 证据信息（只由执行器返回后调用）。
    pub fn record_execution_meta(&mut self, id: &str, meta: NodeExecutionMeta) {
        if let Some(runtime) = self.nodes.get_mut(id) {
            runtime.meta = meta;
        }
    }

    fn refresh_blocked(&mut self) {
        loop {
            let mut newly: Vec<String> = Vec::new();
            for (id, runtime) in &self.nodes {
                if runtime.state != NodeState::Pending {
                    continue;
                }
                let dependency_failed = runtime.node.deps.iter().any(|dep| {
                    matches!(
                        self.nodes.get(dep).map(|node| node.state),
                        Some(NodeState::Failed | NodeState::Blocked | NodeState::Cancelled)
                    )
                });
                if dependency_failed {
                    newly.push(id.clone());
                }
            }
            if newly.is_empty() {
                return;
            }
            for id in newly {
                if let Some(runtime) = self.nodes.get_mut(&id) {
                    runtime.state = NodeState::Blocked;
                    self.blocked += 1;
                }
            }
        }
    }

    fn ready_ids(&mut self) -> Vec<String> {
        self.refresh_blocked();
        let mut ready: Vec<&DagNode> = self
            .nodes
            .values()
            .filter(|runtime| runtime.state == NodeState::Pending)
            .filter(|runtime| {
                runtime
                    .node
                    .deps
                    .iter()
                    .all(|dep| self.nodes.get(dep).map(|n| n.state) == Some(NodeState::Done))
            })
            .map(|runtime| &runtime.node)
            .collect();
        ready.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.id.cmp(&right.id))
        });
        ready.into_iter().map(|node| node.id.clone()).collect()
    }

    /// 派发一轮。返回的决策包含宽度、顺序与推迟理由。
    pub fn dispatch_batch(&mut self) -> DispatchDecision {
        if self.cancelled {
            let decision = DispatchDecision {
                width: 0,
                width_code: "cancelled".to_string(),
                width_reason: "调度已取消，不再派发".to_string(),
                ready_order: Vec::new(),
                dispatched: Vec::new(),
                deferred: Vec::new(),
            };
            self.last_decision = Some(decision.clone());
            return decision;
        }

        let ready_order = self.ready_ids();
        let running = self.running.len();
        let input = WidthInput {
            ready: ready_order.len(),
            running,
            completed: self.completed,
            failed: self.failed,
            blocked: self.blocked,
            progress: self.progress,
            budget_pressure_bp: self.budget_pressure_bp,
        };
        let width_decision = self.width_policy.decide(&input);
        let mut dispatched = Vec::new();
        let mut deferred = Vec::new();
        let mut selected_territories: BTreeSet<String> = BTreeSet::new();

        if width_decision.width == 0 {
            for id in &ready_order {
                deferred.push(DeferredNode {
                    id: id.clone(),
                    code: width_decision.code.clone(),
                    reason: width_decision.reason.clone(),
                });
            }
        } else {
            for id in &ready_order {
                let slots = dispatched.len() + running;
                if slots >= width_decision.width as usize {
                    deferred.push(DeferredNode {
                        id: id.clone(),
                        code: "width".to_string(),
                        reason: format!(
                            "本轮宽度 {} 已占满（运行 {} + 已派发 {}）",
                            width_decision.width,
                            running,
                            dispatched.len()
                        ),
                    });
                    continue;
                }
                let (write, territory) = match self.nodes.get(id) {
                    Some(runtime) => (runtime.node.write, runtime.node.territory.clone()),
                    None => (false, None),
                };
                if write {
                    if let Some(territory) = territory {
                        if self.locked_territories.contains_key(&territory)
                            || selected_territories.contains(&territory)
                        {
                            deferred.push(DeferredNode {
                                id: id.clone(),
                                code: "territory".to_string(),
                                reason: format!("领地 {territory} 同时只允许一个写节点"),
                            });
                            continue;
                        }
                        selected_territories.insert(territory.clone());
                        self.locked_territories.insert(territory, id.clone());
                    }
                }
                if let Some(runtime) = self.nodes.get_mut(id) {
                    runtime.state = NodeState::Running;
                }
                self.running.insert(id.clone());
                dispatched.push(id.clone());
            }
        }

        let decision = DispatchDecision {
            width: width_decision.width,
            width_code: width_decision.code,
            width_reason: width_decision.reason,
            ready_order,
            dispatched,
            deferred,
        };
        self.last_decision = Some(decision.clone());
        decision
    }

    /// 汇报节点结果。失败节点只隔离它的下游，不阻塞无关分支。
    pub fn finish(&mut self, id: &str, outcome: NodeOutcome) -> Result<(), DagError> {
        let state = match self.status(id) {
            Some(state) => state,
            None => return Err(DagError::UnknownNode(id.to_string())),
        };
        if state != NodeState::Running {
            return Err(DagError::NotRunning(id.to_string(), state));
        }
        if let Some(runtime) = self.nodes.get_mut(id) {
            if runtime.node.write {
                if let Some(territory) = runtime.node.territory.clone() {
                    self.locked_territories.remove(&territory);
                }
            }
            match outcome {
                NodeOutcome::Done { .. } => {
                    runtime.state = NodeState::Done;
                    self.completed += 1;
                    self.progress = true;
                }
                NodeOutcome::Failed { .. } => {
                    runtime.state = NodeState::Failed;
                    self.failed += 1;
                }
            }
        }
        self.running.remove(id);
        self.refresh_blocked();
        Ok(())
    }

    /// 取消所有未终结节点。返回被取消的节点 id。
    ///
    /// 这是**整组**语义，只保留给用户显式中止；止损必须走 [`Self::cancel_chain`]，
    /// 否则一条链的连续失败会把其他毫不相关的链一起取消。
    pub fn cancel(&mut self) -> Vec<String> {
        self.cancelled = true;
        self.running.clear();
        self.locked_territories.clear();
        let mut cancelled = Vec::new();
        for (id, runtime) in &mut self.nodes {
            if matches!(runtime.state, NodeState::Pending | NodeState::Running) {
                runtime.state = NodeState::Cancelled;
                cancelled.push(id.clone());
            }
        }
        cancelled
    }

    /// 止损取消范围：只取消 `anchor` 所在依赖链（无向连通分量）上的未终结节点。
    ///
    /// 取舍：按依赖连通分量划「链」，而不是按角色/领地——角色可能跨链复用，
    /// 领地只约束写冲突，两者都会误伤；依赖边才是真实的因果链。拿不到 anchor
    /// 归属时返回 `owned=false` 且**不取消任何节点**，由调用方降级为只记录。
    pub fn cancel_chain(&mut self, anchor: &str) -> ChainCancel {
        let Some(chain) = self.chain_of(anchor) else {
            return ChainCancel {
                owned: false,
                cancelled: Vec::new(),
                kept: self.unsettled_ids(),
                chain: Vec::new(),
            };
        };
        let mut cancelled = Vec::new();
        for id in &chain {
            let Some(runtime) = self.nodes.get_mut(id) else {
                continue;
            };
            // 语义边界（此前这里对整条连通分量一律标 Cancelled，与本函数自己的注释
            // 「被取消节点的下游必须转 Blocked」相矛盾）：
            // - 锚点：Pending/Running 都停（用户点的就是它）；
            // - 同链其它节点：只有**正在运行**的必须停，Pending 的交给
            //   `refresh_blocked()` 标 Blocked —— 它们从没开始过，报「已取消」会把
            //   「被取消」和「因上游停下而未运行」混成一个状态，事后无法复盘。
            let anchor_node = id == anchor;
            let stop = if anchor_node {
                matches!(runtime.state, NodeState::Pending | NodeState::Running)
            } else {
                matches!(runtime.state, NodeState::Running)
            };
            if !stop {
                continue;
            }
            if runtime.node.write {
                if let Some(territory) = runtime.node.territory.clone() {
                    self.locked_territories.remove(&territory);
                }
            }
            runtime.state = NodeState::Cancelled;
            cancelled.push(id.clone());
        }
        for id in &cancelled {
            self.running.remove(id);
        }
        // 无条件执行：锚点已终结（Failed/已完成）时也要把下游 Pending 标 Blocked，
        // 否则它们会被继续派发。该函数幂等，重复调用无副作用。
        self.refresh_blocked();
        ChainCancel {
            owned: true,
            cancelled,
            kept: self.unsettled_ids(),
            chain: chain.into_iter().collect(),
        }
    }

    /// 与 `anchor` 同处一个依赖连通分量的全部节点（含已终结）；anchor 不存在 → None。
    fn chain_of(&self, anchor: &str) -> Option<BTreeSet<String>> {
        if !self.nodes.contains_key(anchor) {
            return None;
        }
        let mut chain: BTreeSet<String> = [anchor.to_string()].into_iter().collect();
        loop {
            let mut grew = false;
            let mut additions = Vec::new();
            for (id, runtime) in &self.nodes {
                if chain.contains(id) {
                    continue;
                }
                let depends_on_chain = runtime.node.deps.iter().any(|dep| chain.contains(dep));
                let upstream_of_chain = chain.iter().any(|member| {
                    self.nodes
                        .get(member)
                        .is_some_and(|r| r.node.deps.iter().any(|dep| dep == id))
                });
                if depends_on_chain || upstream_of_chain {
                    additions.push(id.clone());
                }
            }
            for id in additions {
                chain.insert(id);
                grew = true;
            }
            if !grew {
                return Some(chain);
            }
        }
    }

    fn unsettled_ids(&self) -> Vec<String> {
        self.nodes
            .iter()
            .filter(|(_, runtime)| {
                matches!(runtime.state, NodeState::Pending | NodeState::Running)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// 一次链级止损取消的结果（可审计）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainCancel {
    /// anchor 是否在 DAG 中有归属；false 表示「拿不到链归属」，未取消任何节点。
    pub owned: bool,
    /// 本次被取消的节点。
    pub cancelled: Vec<String>,
    /// 取消后仍未终结（继续运行）的节点。
    pub kept: Vec<String>,
    /// 与 anchor 同链的全部节点（含已终结）。
    pub chain: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(nodes: Vec<DagNode>) -> DagSpec {
        DagSpec::new(nodes).expect("测试 DAG 应合法")
    }

    fn scheduler(nodes: Vec<DagNode>, width: u32) -> DagScheduler<'static> {
        DagScheduler::new(
            spec(nodes),
            AdaptiveWidthPolicy {
                base: width,
                ceiling: 16,
            },
        )
    }

    fn done(cost: u64) -> NodeOutcome {
        NodeOutcome::Done {
            output: "ok".to_string(),
            state_changed: true,
            cost_units: cost,
        }
    }

    fn failed() -> NodeOutcome {
        NodeOutcome::Failed {
            error: "boom".to_string(),
            state_changed: false,
            cost_units: 0,
        }
    }

    #[test]
    fn cancel_chain_stops_only_its_own_chain() {
        let mut s = scheduler(
            vec![
                DagNode::new("a1", "worker-1", RoleKind::Worker),
                DagNode::new("a2", "worker-1", RoleKind::Worker)
                    .with_deps(vec!["a1".to_string()]),
                DagNode::new("a3", "worker-1", RoleKind::Worker)
                    .with_deps(vec!["a1".to_string()]),
                DagNode::new("b1", "worker-2", RoleKind::Worker),
            ],
            4,
        );
        s.dispatch_batch();

        let cancel = s.cancel_chain("a1");
        assert!(cancel.owned);
        assert_eq!(cancel.cancelled, vec!["a1".to_string()]);
        assert_eq!(
            cancel.chain,
            vec!["a1".to_string(), "a2".to_string(), "a3".to_string()]
        );
        assert_eq!(cancel.kept, vec!["b1".to_string()], "另一条链必须继续运行");
        assert_eq!(s.status("a1"), Some(NodeState::Cancelled));
        assert_eq!(s.status("a2"), Some(NodeState::Blocked));
        assert_eq!(s.status("b1"), Some(NodeState::Running));
    }

    #[test]
    fn cancel_chain_without_ownership_cancels_nothing() {
        let mut s = scheduler(
            vec![
                DagNode::new("n1", "worker-1", RoleKind::Worker),
                DagNode::new("n2", "worker-2", RoleKind::Worker),
            ],
            4,
        );
        s.dispatch_batch();

        let cancel = s.cancel_chain("ghost");
        assert!(!cancel.owned, "拿不到链归属必须降级为只记录");
        assert!(cancel.cancelled.is_empty());
        assert_eq!(cancel.kept, vec!["n1".to_string(), "n2".to_string()]);
        assert_eq!(
            s.status("n1"),
            Some(NodeState::Running),
            "无归属时不许整组停机"
        );
        assert_eq!(s.status("n2"), Some(NodeState::Running));
    }

    #[test]
    fn parallel_width_comes_from_policy_and_is_explained() {
        let nodes = (1..=6)
            .map(|index| DagNode::new(format!("n{index}"), "worker-1", RoleKind::Worker))
            .collect();
        let mut s = scheduler(nodes, 2);
        let first = s.dispatch_batch();
        assert_eq!(first.dispatched.len(), 2, "无进展时按保守基线 2 派发");
        assert_eq!(first.width, 2);
        assert!(first.width_reason.contains("ready=6"));
        for id in &first.dispatched {
            s.finish(id, done(1)).expect("运行中节点可完成");
        }
        let second = s.dispatch_batch();
        assert_eq!(
            second.width, 3,
            "已有 2 个完成节点，宽度应从 2 扩到 3（有进展才扩）"
        );
        assert_eq!(second.dispatched.len(), 3);
        assert_eq!(second.width_code, "progress_expanded");
        assert!(!second.width_reason.is_empty(), "宽度决策必须带理由");
        for id in &second.dispatched {
            s.finish(id, done(1)).expect("运行中节点可完成");
        }
        let third = s.dispatch_batch();
        assert_eq!(third.dispatched.len(), 1);
        s.finish(&third.dispatched[0], done(1)).unwrap();
        assert!(s.is_settled());
    }

    #[test]
    fn same_territory_write_is_mutually_exclusive() {
        let mut s = scheduler(
            vec![
                DagNode::new("read", "worker-1", RoleKind::Worker).with_priority(20),
                DagNode::new("w1", "worker-1", RoleKind::Worker)
                    .as_write("src")
                    .with_priority(10),
                DagNode::new("w2", "worker-2", RoleKind::Worker)
                    .as_write("src")
                    .with_priority(10),
            ],
            3,
        );
        let first = s.dispatch_batch();
        assert!(first.dispatched.contains(&"read".to_string()));
        assert!(first.dispatched.contains(&"w1".to_string()));
        assert!(!first.dispatched.contains(&"w2".to_string()));
        let deferred = first
            .deferred
            .iter()
            .find(|node| node.id == "w2")
            .expect("同领地写节点必须被推迟");
        assert_eq!(deferred.code, "territory");
        s.finish("w1", done(1)).unwrap();
        let second = s.dispatch_batch();
        assert!(second.dispatched.contains(&"w2".to_string()));
    }

    #[test]
    fn failure_isolates_only_its_downstream() {
        let mut s = scheduler(
            vec![
                DagNode::new("a", "worker-1", RoleKind::Worker),
                DagNode::new("b", "worker-1", RoleKind::Worker).with_deps(vec!["a".to_string()]),
                DagNode::new("c", "worker-2", RoleKind::Worker),
                DagNode::new("d", "worker-2", RoleKind::Worker).with_deps(vec!["c".to_string()]),
            ],
            4,
        );
        let first = s.dispatch_batch();
        assert_eq!(first.dispatched.len(), 2, "a/c 无依赖，应同批派发");
        s.finish("a", failed()).unwrap();
        s.finish("c", done(1)).unwrap();
        assert_eq!(s.status("b"), Some(NodeState::Blocked));
        let second = s.dispatch_batch();
        assert!(second.dispatched.contains(&"d".to_string()));
        assert!(!second.dispatched.contains(&"b".to_string()));
        s.finish("d", done(1)).unwrap();
        assert!(s.is_settled());
        assert_eq!(s.status("b"), Some(NodeState::Blocked));
    }

    #[test]
    fn cancel_stops_all_future_dispatch() {
        let mut s = scheduler(
            vec![
                DagNode::new("a", "worker-1", RoleKind::Worker),
                DagNode::new("b", "worker-1", RoleKind::Worker),
            ],
            2,
        );
        let first = s.dispatch_batch();
        assert_eq!(first.dispatched.len(), 2);
        let cancelled = s.cancel();
        assert_eq!(cancelled.len(), 2);
        assert!(s.is_settled());
        let after = s.dispatch_batch();
        assert!(after.dispatched.is_empty());
        assert_eq!(after.width_code, "cancelled");
    }

    #[test]
    fn ordering_is_priority_then_id() {
        let mut s = scheduler(
            vec![
                DagNode::new("b", "worker-1", RoleKind::Worker).with_priority(1),
                DagNode::new("a", "worker-1", RoleKind::Worker).with_priority(2),
                DagNode::new("c", "worker-1", RoleKind::Worker).with_priority(1),
            ],
            3,
        );
        let decision = s.dispatch_batch();
        assert_eq!(decision.ready_order, vec!["a", "b", "c"]);
    }

    #[test]
    fn invalid_dags_are_rejected() {
        assert!(matches!(
            DagSpec::new(vec![
                DagNode::new("x", "w", RoleKind::Worker).with_deps(vec!["x".to_string()])
            ]),
            Err(DagError::SelfDependency(_))
        ));
        assert!(matches!(
            DagSpec::new(vec![
                DagNode::new("a", "w", RoleKind::Worker).with_deps(vec!["b".to_string()]),
                DagNode::new("b", "w", RoleKind::Worker).with_deps(vec!["a".to_string()]),
            ]),
            Err(DagError::Cycle(_))
        ));
        assert!(matches!(
            DagSpec::new(vec![
                DagNode::new("a", "w", RoleKind::Worker).with_deps(vec!["ghost".to_string()])
            ]),
            Err(DagError::UnknownDependency { .. })
        ));
        assert!(matches!(
            DagSpec::new(vec![DagNode {
                id: "w".to_string(),
                role: "worker".to_string(),
                role_kind: RoleKind::Worker,
                deps: Vec::new(),
                territory: None,
                write: true,
                priority: 0,
            }]),
            Err(DagError::WriteWithoutTerritory(_))
        ));
        assert!(matches!(
            DagSpec::new(vec![
                DagNode::new("lead", "lead", RoleKind::Lead).as_write("src")
            ]),
            Err(DagError::WriteForbiddenForRole { .. })
        ));
    }
}
