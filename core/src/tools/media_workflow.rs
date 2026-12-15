//! 统一媒体工作流契约（media workflow）：节点契约 + DAG 校验 + 断点续跑 + 运行证据门禁 + 超分通道。
//!
//! PRD：`docs/prd/2026-11-17-media-workflow-pipeline.md`（F1/F5/F8）。三条硬约束在这里
//! 成为类型与函数，而不是交付话术：
//!
//! - **契约**（F1 规则 1）：输入 schema → 动作 → 输出 schema → 失败分支；连线时校验
//!   上一跳输出覆盖下一跳必需输入，不满足即拒（AC-02）；
//! - **DAG 禁环 + 拓扑执行序**（Kahn 算法，有环报出环内节点）；失败三级（F1 规则 4）：
//!   重试 N → 降级 → 人工接管，三级至少要有降级或人工接管一条出路；
//! - **幂等断点续跑**（F1 规则 5 / AC-04）：已成功节点恢复时跳过，重跑数 = 0；
//! - **运行报告证据门禁**（F8）：动作类节点（run/start/launch/exec/download/stop 语义）
//!   成功路径必须带外部副作用证据 token——回读不能证明进程真起来（对齐
//!   `scripts/check_action_evidence` 门禁）；
//! - **超分三档显式通道**（F5）：真超分 / AI 放大 / 插值放大，无 GPU 必须落插值档并
//!   100% 标注「插值放大，非超分」；验收不靠目测，靠 ffprobe + Laplacian 方差 + 音轨 +
//!   体积膨胀倍数（AC-08/AC-09）。
//!
//! 边界：画布是编排层不是第五个执行引擎（F1 规则 6）——节点动作调用既有工具面
//! （screenplay_tool / video_gen / ffmpeg / realesrgan / asset_index / psd_layerize），
//! 本模块只做契约、校验、**调度序与执行计划**、证据台账，不实现任何媒体处理本身。
//!
//! 工单 #38（T4 轨）补的是「图只是可视化，不是执行体」这一条：`next_plan` /
//! `take_failure_action` / `resume_actions` 把边变成真实的执行序、把
//! `FailurePolicy.maxRetries` 变成真消费的停止条件、把 `upstreamTaskId` 变成可续跑的
//! 恢复动作。Python 侧镜像在 `pyengine/src/opensquilla/gateway/studio_workflow.py`，
//! 两端对同一份九节点图必须给出同样的拓扑序（各自的单测钉住）。
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 动作语义 class_type 前缀（对齐 `scripts/check_action_evidence` 的动作类清单）。
pub const ACTION_EVIDENCE_CLASS_TYPES: [&str; 6] =
    ["run", "start", "launch", "exec", "download", "stop"];

/// 判断 class_type 是否动作语义（成功路径必须带外部副作用证据 token）。
///
/// 形如 `exec.render` 的点分入口按前缀归入动作语义；`screenplay.export` 这类纯产出
/// 动作不在此列（其成功证据是产物 sha256 本身）。
pub fn requires_action_evidence(class_type: &str) -> bool {
    ACTION_EVIDENCE_CLASS_TYPES.iter().any(|prefix| {
        class_type == *prefix
            || class_type
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// 节点契约（PRD F1 规则 1）：输入 schema → 动作 → 输出 schema → 失败分支。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeContract {
    pub id: String,
    /// 动作：既有工具面的一个入口（如 `screenplay.export`、`ffmpeg.render`、`exec.render`）。
    pub class_type: String,
    /// 必需输入：字段名 → 是否必需。
    #[serde(default)]
    pub inputs: BTreeMap<String, bool>,
    /// 产出字段声明（连线覆盖校验的来源）。
    #[serde(default)]
    pub outputs: BTreeSet<String>,
    /// 失败分支（一级重试 → 二级降级 → 三级人工接管）。
    pub failure: FailurePolicy,
}

impl NodeContract {
    /// 便捷构造：无输入产出、失败分支走人工接管的最小契约。
    pub fn leaf(id: impl Into<String>, class_type: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            class_type: class_type.into(),
            inputs: BTreeMap::new(),
            outputs: BTreeSet::new(),
            failure: FailurePolicy::manual_only(),
        }
    }
}

/// 失败分支（PRD F1 规则 4）：重试 N → 降级 → 人工接管。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailurePolicy {
    /// 一级：重试次数（0 表示不重试，直接进降级）。
    pub max_retries: u32,
    /// 二级：降级通道的 class_type（如额度耗尽走「最小可交付」出口）。
    pub fallback_class_type: Option<String>,
    /// 三级：人工接管队列。
    pub manual_takeover: bool,
}

impl FailurePolicy {
    /// 失败分支齐备：降级与人工接管至少要有一条出路。
    pub fn has_escape(&self) -> bool {
        self.fallback_class_type.is_some() || self.manual_takeover
    }

    /// 只保留人工接管的最小失败分支（其余出口待补）。
    pub fn manual_only() -> Self {
        Self {
            max_retries: 0,
            fallback_class_type: None,
            manual_takeover: true,
        }
    }
}

/// 有向边：from 的产出接 to 的输入。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

/// 图校验失败原因（AC-02：拒绝执行并精确定位到节点/连线/字段，0 静默失败）。
#[derive(Debug, Error, PartialEq)]
pub enum GraphError {
    #[error("边引用了不存在的节点：{0}")]
    UnknownNode(String),
    #[error("节点 id 重复：{0}")]
    DuplicateNodeId(String),
    #[error("class_type {0} 无执行器（缺依赖或未注册），节点应置不可用态")]
    UnregisteredExecutor(String),
    #[error("节点 {0} 缺失败分支：重试后既无降级也无人工接管")]
    MissingFailureBranch(String),
    #[error("节点 {from} 的输出缺节点 {to} 必需字段 {field}")]
    UncoveredInput {
        from: String,
        to: String,
        field: String,
    },
    #[error("工作流存在环，环内节点：{0}")]
    Cycle(String),
}

/// 图校验（AC-02）：未知节点 / 重复 id / 执行器注册 / 失败分支 / schema 覆盖 / 禁环。
/// 全部通过时返回拓扑执行序（Kahn 稳定序，id 字典序入队）。
///
/// `known_class_types` 是执行器注册表（既有工具面的入口清单）；未注册的 class_type
/// 按契约置不可用态而非静默执行。
pub fn validate_graph(
    nodes: &[NodeContract],
    edges: &[Edge],
    known_class_types: &BTreeSet<String>,
) -> Result<Vec<String>, GraphError> {
    let mut seen_ids = BTreeSet::new();
    for node in nodes {
        if !seen_ids.insert(node.id.as_str()) {
            return Err(GraphError::DuplicateNodeId(node.id.clone()));
        }
    }
    let by_id: BTreeMap<&str, &NodeContract> =
        nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    for edge in edges {
        if !by_id.contains_key(edge.from.as_str()) {
            return Err(GraphError::UnknownNode(edge.from.clone()));
        }
        if !by_id.contains_key(edge.to.as_str()) {
            return Err(GraphError::UnknownNode(edge.to.clone()));
        }
    }
    for node in nodes {
        if !known_class_types.contains(&node.class_type) {
            return Err(GraphError::UnregisteredExecutor(node.class_type.clone()));
        }
        if !node.failure.has_escape() {
            return Err(GraphError::MissingFailureBranch(node.id.clone()));
        }
    }
    // schema 覆盖：to 的每个必需输入必须被 from 的产出声明覆盖（PRD F1 规则 1）。
    for edge in edges {
        let from = by_id[edge.from.as_str()];
        let to = by_id[edge.to.as_str()];
        for (field, required) in &to.inputs {
            if *required && !from.outputs.contains(field) {
                return Err(GraphError::UncoveredInput {
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                    field: field.clone(),
                });
            }
        }
    }
    execution_order(nodes, edges)
}

/// 拓扑执行序（Kahn）；有环时报出环内一个节点。
pub fn execution_order(nodes: &[NodeContract], edges: &[Edge]) -> Result<Vec<String>, GraphError> {
    let index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(idx, node)| (node.id.as_str(), idx))
        .collect();
    let mut indegree = vec![0usize; nodes.len()];
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for edge in edges {
        let from = index[edge.from.as_str()];
        let to = index[edge.to.as_str()];
        adjacency[from].push(to);
        indegree[to] += 1;
    }
    let mut ready: VecDeque<usize> = (0..nodes.len()).filter(|&idx| indegree[idx] == 0).collect();
    let mut order = Vec::with_capacity(nodes.len());
    while let Some(idx) = ready.pop_front() {
        order.push(idx);
        for &next in &adjacency[idx] {
            indegree[next] -= 1;
            if indegree[next] == 0 {
                ready.push_back(next);
            }
        }
    }
    if order.len() != nodes.len() {
        let placed: BTreeSet<usize> = order.iter().copied().collect();
        let stuck = nodes
            .iter()
            .enumerate()
            .find(|(idx, _)| !placed.contains(idx))
            .map(|(_, node)| node.id.clone())
            .unwrap_or_default();
        return Err(GraphError::Cycle(stuck));
    }
    Ok(order.into_iter().map(|idx| nodes[idx].id.clone()).collect())
}

/// 节点运行态（AC-03 失败分支迁移 / AC-04 断点落盘的载体）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeStatus {
    Pending,
    /// 成功必须落外部证据：动作类节点证据 token 缺失会在运行报告门禁判红。
    Succeeded {
        evidence_token: Option<String>,
        artifact_sha256: Option<String>,
    },
    /// 失败于第 N 次尝试（含重试计数）。
    Failed {
        attempt: u32,
    },
    /// 降级完成：记录实际走的降级通道。
    Degraded {
        via_class_type: String,
    },
    /// 人工接管队列。
    ManualTakeover,
}

/// 一次运行：契约 + 各节点状态（断点落盘的最小载体，同输入重跑不产生新副作用）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowRun {
    pub run_id: String,
    pub nodes: Vec<NodeContract>,
    pub states: BTreeMap<String, NodeStatus>,
    /// 节点 → 上游任务 id（studio 的 `job.upstreamTaskId`）。断点续跑靠它做
    /// 「先复查再重提」，而不是把已在上游跑完的任务再抽一次卡（AC-04 幂等）。
    #[serde(default)]
    pub external_tasks: BTreeMap<String, String>,
    /// 节点 → 已发生的重排队次数（运行级预算，区别于节点内 `max_retries`）。
    #[serde(default)]
    pub requeues: BTreeMap<String, u32>,
}

impl WorkflowRun {
    pub fn new(run_id: impl Into<String>, nodes: Vec<NodeContract>) -> Self {
        let states = nodes
            .iter()
            .map(|node| (node.id.clone(), NodeStatus::Pending))
            .collect();
        Self {
            run_id: run_id.into(),
            nodes,
            states,
            external_tasks: BTreeMap::new(),
            requeues: BTreeMap::new(),
        }
    }

    /// 记录上游任务 id（提交成功后立刻落盘：进程重启才还有得续跑）。
    pub fn record_external_task(&mut self, node_id: &str, task_id: impl Into<String>) {
        self.external_tasks
            .insert(node_id.to_owned(), task_id.into());
    }

    /// 节点对应的契约（找不到返回 None，调用方据此拒绝调度而不是瞎猜）。
    pub fn contract(&self, node_id: &str) -> Option<&NodeContract> {
        self.nodes.iter().find(|node| node.id == node_id)
    }

    /// 断点续跑（AC-04）：按拓扑序返回仍需执行的节点；已成功节点不重跑（重跑数 = 0）。
    pub fn resume_plan(&self, order: &[String]) -> Vec<String> {
        order
            .iter()
            .filter(|id| !matches!(self.states.get(*id), Some(NodeStatus::Succeeded { .. })))
            .cloned()
            .collect()
    }

    /// 恢复动作（工单 #38）：断点节点若带着上游任务 id，先复查那个任务，
    /// 而不是重新提交一个同样的生成请求。没落上游 id 的才回退到「重跑」。
    pub fn resume_actions(&self, order: &[String]) -> Vec<(String, ResumeAction)> {
        self.resume_plan(order)
            .into_iter()
            .map(|id| {
                let action = match self.external_tasks.get(&id) {
                    Some(task) if !task.is_empty() => ResumeAction::PollExternal {
                        task_id: task.clone(),
                    },
                    _ => ResumeAction::Resubmit,
                };
                (id, action)
            })
            .collect()
    }

    pub fn record_success(
        &mut self,
        node_id: &str,
        evidence_token: Option<String>,
        artifact_sha256: Option<String>,
    ) {
        self.states.insert(
            node_id.to_owned(),
            NodeStatus::Succeeded {
                evidence_token,
                artifact_sha256,
            },
        );
    }

    pub fn record_failure(&mut self, node_id: &str, attempt: u32) {
        self.states
            .insert(node_id.to_owned(), NodeStatus::Failed { attempt });
    }

    pub fn record_degraded(&mut self, node_id: &str, via_class_type: String) {
        self.states
            .insert(node_id.to_owned(), NodeStatus::Degraded { via_class_type });
    }

    pub fn record_manual_takeover(&mut self, node_id: &str) {
        self.states
            .insert(node_id.to_owned(), NodeStatus::ManualTakeover);
    }
}

/// 运行报告单行（PRD F8）：编号|动作|状态|证据 token|产物 SHA|耗时。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportRow {
    pub node_id: String,
    pub class_type: String,
    pub status: NodeStatus,
    pub evidence_token: Option<String>,
    pub artifact_sha256: Option<String>,
    pub elapsed_ms: u64,
}

/// 运行报告（PRD F8：落盘可回看，运行历史进项目；动作节点证据门禁在此判定）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub rows: Vec<ReportRow>,
}

/// 运行报告门禁失败（对齐 `check_action_evidence`：成功路径必须带外部副作用证据）。
#[derive(Debug, Error, PartialEq)]
pub enum EvidenceGap {
    #[error("动作节点 {0} 成功路径缺外部副作用证据 token（回读不能证明进程真起来）")]
    MissingActionEvidence(String),
}

impl RunReport {
    /// 从运行态汇总报告行；耗时缺失按 0 记（不影响证据判定）。
    pub fn collect(run: &WorkflowRun, elapsed_ms: &BTreeMap<String, u64>) -> Self {
        let rows = run
            .nodes
            .iter()
            .map(|node| {
                let status = run
                    .states
                    .get(&node.id)
                    .cloned()
                    .unwrap_or(NodeStatus::Pending);
                let (evidence_token, artifact_sha256) = match &status {
                    NodeStatus::Succeeded {
                        evidence_token,
                        artifact_sha256,
                    } => (evidence_token.clone(), artifact_sha256.clone()),
                    _ => (None, None),
                };
                ReportRow {
                    node_id: node.id.clone(),
                    class_type: node.class_type.clone(),
                    status,
                    evidence_token,
                    artifact_sha256,
                    elapsed_ms: elapsed_ms.get(&node.id).copied().unwrap_or(0),
                }
            })
            .collect();
        Self {
            run_id: run.run_id.clone(),
            rows,
        }
    }

    /// 运行报告门禁：动作类节点成功路径必须带外部副作用证据 token。
    pub fn is_acceptable(&self) -> Result<(), EvidenceGap> {
        for row in &self.rows {
            if matches!(row.status, NodeStatus::Succeeded { .. })
                && requires_action_evidence(&row.class_type)
                && row.evidence_token.is_none()
            {
                return Err(EvidenceGap::MissingActionEvidence(row.node_id.clone()));
            }
        }
        Ok(())
    }
}

// --------------------------------------------------------------------------- //
// DAG 执行计划（工单 #38 · T4 轨）：把「边」变成调度，把 maxRetries 变成停止条件
// --------------------------------------------------------------------------- //

/// 一次调度的动作建议（纯决策，不触碰网络/进程——副作用由调用方执行后回报）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeAction {
    /// 可以提交执行（前驱已成功/已降级，自身待执行）。
    Submit,
    /// 失败后仍有一级重试预算：第 `attempt` 次（从 1 计）重提。
    Retry { attempt: u32 },
    /// 重试耗尽 → 二级降级通道。
    Degrade { via_class_type: String },
    /// 重试耗尽且无降级通道 → 三级人工接管。
    ManualTakeover,
    /// 运行级重排队预算耗尽：不再自动动上游，等人工。
    Blocked { reason: String },
}

/// 恢复动作（AC-04 幂等续跑的分支）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResumeAction {
    /// 有上游任务 id：先复查那个任务，别重新抽卡。
    PollExternal { task_id: String },
    /// 没留下上游 id：只能按原计划重跑。
    Resubmit,
}

/// 为什么停下（PRD F1 规则 4 的「停止条件」——没有这条就会无限重试）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopReason {
    /// 每个节点都到了终态（成功 / 降级 / 人工接管）。
    AllTerminal,
    /// 就绪集为空但仍有非终态节点：前驱全失败，图走不通了。
    NoProgress,
    /// 预算耗尽：`node_id` + 口径说明。
    BudgetExhausted { node_id: String, detail: String },
}

/// 调度器输出：要么给出下一步做什么，要么给出为什么停。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanDecision {
    Run { node_id: String, action: NodeAction },
    Stop { reason: StopReason },
}

/// 就绪节点（拓扑序 + 前驱满足）；不改动任何状态。
///
/// 「可跑」的判定：自身是 `Pending` 或 `Failed`，且每条入边的来源都处于成功或降级态
/// （降级视为通过，但下游要在报告里看到它是降级来的）。入度这里数的是**尚未满足的
/// 前驱数**，不是静态边数——断点续跑时已成功的前驱不能把节点永久挡在门外。
pub fn next_runnable(run: &WorkflowRun, edges: &[Edge], order: &[String]) -> Vec<String> {
    let satisfied = |status: Option<&NodeStatus>| {
        matches!(
            status,
            Some(NodeStatus::Succeeded { .. }) | Some(NodeStatus::Degraded { .. })
        )
    };
    order
        .iter()
        .filter(|id| {
            matches!(
                run.states.get(*id),
                Some(NodeStatus::Pending) | Some(NodeStatus::Failed { .. })
            )
        })
        .filter(|id| {
            edges
                .iter()
                .all(|edge| edge.to != **id || satisfied(run.states.get(&edge.from)))
        })
        .cloned()
        .collect()
}

/// 失败后怎么办：**这里才是 `FailurePolicy.maxRetries` 被真消费的地方**。
///
/// 判定顺序（两层预算，缺一不可）：
/// 1. **运行级重排队预算**（`max_requeues`）是硬闸门，跑在整条阶梯前面：
///    耗尽即 `Blocked` 且**不改节点状态**。理由是「预算耗尽」的含义就是这条 run
///    不再有权对该节点做任何自动处置——自动降级会在预算外悄悄换掉交付通道、
///    人工接管会把节点写成终态，两者都算「动上游」，只能停下等人。
/// 2. 预算内才看节点级 `max_retries`：一级重试（每给一次重提消耗一格运行级预算）
///    → 二级降级 → 三级人工接管。
///
/// 返回 None 表示契约里找不到该节点（调用方应拒绝执行而不是默认重试）。
pub fn take_failure_action(
    run: &mut WorkflowRun,
    node_id: &str,
    max_requeues: u32,
) -> Option<NodeAction> {
    let contract = run.contract(node_id)?.clone();
    let attempts = match run.states.get(node_id) {
        Some(NodeStatus::Failed { attempt }) => *attempt,
        _ => 0,
    };
    let requeued = run.requeues.get(node_id).copied().unwrap_or(0);
    if requeued >= max_requeues {
        return Some(NodeAction::Blocked {
            reason: block_reason(node_id, requeued, max_requeues),
        });
    }
    if attempts < contract.failure.max_retries {
        run.requeues.insert(node_id.to_owned(), requeued + 1);
        return Some(NodeAction::Retry {
            attempt: attempts + 1,
        });
    }
    escape_action(run, node_id, &contract.failure)
}

/// `Blocked` 的判定依据（写进事件与台账，必须带真实计数）。
fn block_reason(node_id: &str, requeued: u32, max_requeues: u32) -> String {
    format!("节点 {node_id} 运行级重排队预算耗尽（{requeued}/{max_requeues}），转人工")
}

/// 重试耗尽后的出路（二级降级 → 三级人工接管）；会写回状态。
fn escape_action(
    run: &mut WorkflowRun,
    node_id: &str,
    failure: &FailurePolicy,
) -> Option<NodeAction> {
    if let Some(fallback) = &failure.fallback_class_type {
        // 降级不是「当没事发生」：下游照常跑，但运行报告里状态是 Degraded。
        run.record_degraded(node_id, fallback.clone());
        return Some(NodeAction::Degrade {
            via_class_type: fallback.clone(),
        });
    }
    run.record_manual_takeover(node_id);
    Some(NodeAction::ManualTakeover)
}

/// 只读地算出失败后的动作（与 [`take_failure_action`] **同一套判定**，不改状态、不扣预算）。
///
/// 两处判定必须同序：调度器用本函数挑下一步，执行体用 `take_failure_action` 落账，
/// 一旦顺序不同就会出现「计划说能跑、执行说预算耗尽」的自相矛盾。
fn failure_action_view(run: &WorkflowRun, node_id: &str, max_requeues: u32) -> NodeAction {
    let contract = run.contract(node_id);
    let attempts = match run.states.get(node_id) {
        Some(NodeStatus::Failed { attempt }) => *attempt,
        _ => 0,
    };
    let max_retries = contract.map(|node| node.failure.max_retries).unwrap_or(0);
    let requeued = run.requeues.get(node_id).copied().unwrap_or(0);
    if requeued >= max_requeues {
        return NodeAction::Blocked {
            reason: block_reason(node_id, requeued, max_requeues),
        };
    }
    if attempts < max_retries {
        return NodeAction::Retry {
            attempt: attempts + 1,
        };
    }
    match contract.and_then(|node| node.failure.fallback_class_type.clone()) {
        Some(fallback) => NodeAction::Degrade {
            via_class_type: fallback,
        },
        None => NodeAction::ManualTakeover,
    }
}

/// 取下一步（单步调度循环的入口）。预算耗尽直接判停——**不靠调用方自觉**。
///
/// 就绪集里逐节点算动作：`Blocked`（运行级预算耗尽）的节点**不会**被派下去，
/// 也不会把整张图钉死——同批里别的分支照常跑。只有「就绪集全被预算挡下」才判停，
/// 停因带真实计数回给调用方（这是 [`StopReason::BudgetExhausted`] 唯一的产生点，
/// 不是装饰性枚举：少了它，调度循环会对同一批 Blocked 节点无限重入）。
pub fn next_plan(
    run: &WorkflowRun,
    edges: &[Edge],
    order: &[String],
    max_requeues: u32,
) -> PlanDecision {
    let ready = next_runnable(run, edges, order);
    let mut first_block: Option<(String, String)> = None;
    for id in &ready {
        let action = match run.states.get(id.as_str()) {
            Some(NodeStatus::Failed { .. }) => failure_action_view(run, id, max_requeues),
            _ => NodeAction::Submit,
        };
        match action {
            NodeAction::Blocked { reason } => {
                if first_block.is_none() {
                    first_block = Some((id.clone(), reason));
                }
            }
            other => {
                return PlanDecision::Run {
                    node_id: id.clone(),
                    action: other,
                }
            }
        }
    }
    if let Some((node_id, detail)) = first_block {
        return PlanDecision::Stop {
            reason: StopReason::BudgetExhausted { node_id, detail },
        };
    }
    let terminal = |status: &NodeStatus| {
        matches!(
            status,
            NodeStatus::Succeeded { .. } | NodeStatus::Degraded { .. } | NodeStatus::ManualTakeover
        )
    };
    let pending: Vec<&String> = run
        .nodes
        .iter()
        .map(|node| &node.id)
        .filter(|id| !run.states.get(*id).map(terminal).unwrap_or(false))
        .collect();
    if pending.is_empty() {
        return PlanDecision::Stop {
            reason: StopReason::AllTerminal,
        };
    }
    PlanDecision::Stop {
        reason: StopReason::NoProgress,
    }
}

/// 插值档诚实标注（PRD F5 规则 2）：无 GPU 落插值档时，产物与交付话术 100% 覆盖此标注。
pub const INTERPOLATION_LABEL: &str = "插值放大，非超分";

/// 丢帧/变时长判定容差（秒）：ffprobe 读数在容差内视为一致（AC-08：丢帧/变时长 = 0）。
pub const DURATION_DRIFT_TOLERANCE_SEC: f64 = 0.05;

/// 超分三档显式通道（PRD F5 规则 1）：选择必须显式，交付必须带通道自身的诚实标签。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum UpscaleChannel {
    /// 真超分：Real-ESRGAN ncnn-vulkan（本机 Vulkan GPU）。
    RealEsrganNcnnVulkan,
    /// AI 放大节点：ComfyUI Upscale（本机 GPU + ComfyUI）。
    ComfyUpscale,
    /// 插值放大：ffmpeg lanczos+unsharp，只能救压缩糊不能造细节。
    LanczosInterpolation,
}

impl UpscaleChannel {
    /// 通道路由：真超分与 ComfyUI 放大都要 Vulkan GPU；无 GPU **必须**落插值档（AC-09）。
    pub fn route(vulkan_gpu: bool, realesrgan_available: bool, comfy_available: bool) -> Self {
        if vulkan_gpu && realesrgan_available {
            Self::RealEsrganNcnnVulkan
        } else if vulkan_gpu && comfy_available {
            Self::ComfyUpscale
        } else {
            Self::LanczosInterpolation
        }
    }

    /// 通道自身的诚实标签（交付话术以此为准，不许把插值包装成超分）。
    pub fn honest_label(self) -> &'static str {
        match self {
            Self::RealEsrganNcnnVulkan => "真超分：Real-ESRGAN（本机 Vulkan GPU）",
            Self::ComfyUpscale => "AI 放大：ComfyUI Upscale（本机 GPU）",
            Self::LanczosInterpolation => INTERPOLATION_LABEL,
        }
    }

    pub fn is_interpolation(self) -> bool {
        matches!(self, Self::LanczosInterpolation)
    }
}

/// 超分验收失败原因（AC-08/AC-09 口径，逐项核对，任何一项不符即失败）。
#[derive(Debug, Error, PartialEq)]
pub enum UpscaleDefect {
    #[error(
        "分辨率不符：期望 {expected_width}x{expected_height}，实测 {actual_width}x{actual_height}"
    )]
    ResolutionMismatch {
        expected_width: u32,
        expected_height: u32,
        actual_width: u32,
        actual_height: u32,
    },
    #[error("丢帧或变时长：超分前后帧率/时长读数不一致（容差 {tolerance_sec} 秒）")]
    FrameLossOrDurationDrift { tolerance_sec: f64 },
    #[error("清晰度未上升：同帧 Laplacian 方差未升高（源 {src} → 产物 {dst}）")]
    SharpnessNotImproved { src: f64, dst: f64 },
    #[error("音轨丢失：源带音轨但产物未保留（帧序列路线需显式 map）")]
    AudioLost,
    #[error("插值档未标注「{0}」——标注覆盖率必须 100%")]
    InterpolationUnlabeled(&'static str),
}

/// 超分验收量具（PRD F5 规则 3）：ffprobe 三件套 + Laplacian 方差 + 音轨 + 体积 + 标注覆盖。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpscaleAcceptance {
    pub channel: UpscaleChannel,
    pub scale: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub actual_width: u32,
    pub actual_height: u32,
    pub src_fps: f64,
    pub actual_fps: f64,
    pub src_duration_sec: f64,
    pub actual_duration_sec: f64,
    /// 源同帧 Laplacian 方差。
    pub laplacian_src: f64,
    /// 产物同帧 Laplacian 方差（应上升，AC-08）。
    pub laplacian_dst: f64,
    /// 有参考帧时的 SSIM；无参考留 None，不编造。
    pub ssim: Option<f64>,
    pub src_has_audio: bool,
    pub audio_kept: bool,
    pub src_size_bytes: u64,
    pub actual_size_bytes: u64,
    /// 插值档产物与话术是否已标注（AC-09：100% 覆盖）。
    pub interpolation_labeled: bool,
}

impl UpscaleAcceptance {
    /// 体积膨胀倍数（如实报告，不评价好坏）。
    pub fn size_inflation(&self) -> f64 {
        if self.src_size_bytes == 0 {
            return 1.0;
        }
        self.actual_size_bytes as f64 / self.src_size_bytes as f64
    }

    /// 验收判定：逐项核对 ffprobe 三件套、Laplacian、音轨与插值标注。
    pub fn verdict(&self) -> Result<(), UpscaleDefect> {
        let (expected_w, expected_h) = (self.src_width * self.scale, self.src_height * self.scale);
        if self.actual_width != expected_w || self.actual_height != expected_h {
            return Err(UpscaleDefect::ResolutionMismatch {
                expected_width: expected_w,
                expected_height: expected_h,
                actual_width: self.actual_width,
                actual_height: self.actual_height,
            });
        }
        let fps_match = (self.src_fps - self.actual_fps).abs() <= f64::EPSILON;
        let duration_match = (self.src_duration_sec - self.actual_duration_sec).abs()
            <= DURATION_DRIFT_TOLERANCE_SEC;
        if !fps_match || !duration_match {
            return Err(UpscaleDefect::FrameLossOrDurationDrift {
                tolerance_sec: DURATION_DRIFT_TOLERANCE_SEC,
            });
        }
        if self.laplacian_dst <= self.laplacian_src {
            return Err(UpscaleDefect::SharpnessNotImproved {
                src: self.laplacian_src,
                dst: self.laplacian_dst,
            });
        }
        if self.src_has_audio && !self.audio_kept {
            return Err(UpscaleDefect::AudioLost);
        }
        if self.channel.is_interpolation() && !self.interpolation_labeled {
            return Err(UpscaleDefect::InterpolationUnlabeled(INTERPOLATION_LABEL));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract(
        id: &str,
        class_type: &str,
        inputs: &[(&str, bool)],
        outputs: &[&str],
    ) -> NodeContract {
        NodeContract {
            id: id.to_owned(),
            class_type: class_type.to_owned(),
            inputs: inputs
                .iter()
                .map(|(field, required)| ((*field).to_owned(), *required))
                .collect(),
            outputs: outputs.iter().map(|field| (*field).to_owned()).collect(),
            failure: FailurePolicy::manual_only(),
        }
    }

    fn known(class_types: &[&str]) -> BTreeSet<String> {
        class_types.iter().map(|ct| (*ct).to_owned()).collect()
    }

    #[test]
    fn action_evidence_semantics() {
        assert!(requires_action_evidence("run"));
        assert!(requires_action_evidence("exec.render"));
        assert!(requires_action_evidence("download.model"));
        assert!(!requires_action_evidence("screenplay.export"));
        assert!(!requires_action_evidence("executive"));
    }

    #[test]
    fn chain_validates_and_orders() {
        let nodes = vec![
            contract("b", "prompt.build", &[("script", true)], &["prompt"]),
            contract("a", "screenplay.export", &[], &["script"]),
            contract("c", "ffmpeg.render", &[("prompt", true)], &["clip"]),
        ];
        let edges = vec![
            Edge {
                from: "a".into(),
                to: "b".into(),
            },
            Edge {
                from: "b".into(),
                to: "c".into(),
            },
        ];
        let known_types = known(&["screenplay.export", "prompt.build", "ffmpeg.render"]);
        assert_eq!(
            validate_graph(&nodes, &edges, &known_types),
            Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
    }

    #[test]
    fn cycle_is_rejected_with_node_name() {
        let nodes = vec![
            contract("a", "exec.render", &[], &["x"]),
            contract("b", "run.model", &[("x", true)], &["y"]),
        ];
        let edges = vec![
            Edge {
                from: "a".into(),
                to: "b".into(),
            },
            Edge {
                from: "b".into(),
                to: "a".into(),
            },
        ];
        let known_types = known(&["exec.render", "run.model"]);
        assert!(matches!(
            validate_graph(&nodes, &edges, &known_types),
            Err(GraphError::Cycle(_))
        ));
    }

    #[test]
    fn uncovered_input_and_missing_branch_are_rejected() {
        // b 需要 `script`，a 不产出 → 标红具体连线/字段（AC-02）。
        let nodes = vec![
            contract("a", "screenplay.export", &[], &["beats"]),
            contract("b", "prompt.build", &[("script", true)], &[]),
        ];
        let edges = vec![Edge {
            from: "a".into(),
            to: "b".into(),
        }];
        let known_types = known(&["screenplay.export", "prompt.build"]);
        assert_eq!(
            validate_graph(&nodes, &edges, &known_types),
            Err(GraphError::UncoveredInput {
                from: "a".to_owned(),
                to: "b".to_owned(),
                field: "script".to_owned()
            })
        );

        // 无降级也无人工接管 = 缺失败分支。
        let mut bare = contract("solo", "ffmpeg.render", &[], &[]);
        bare.failure = FailurePolicy {
            max_retries: 2,
            fallback_class_type: None,
            manual_takeover: false,
        };
        assert_eq!(
            validate_graph(&[bare], &[], &known(&["ffmpeg.render"])),
            Err(GraphError::MissingFailureBranch("solo".to_owned()))
        );
    }

    #[test]
    fn unregistered_executor_is_rejected() {
        let nodes = vec![contract("x", "realesrgan.upscale", &[], &[])];
        assert!(matches!(
            validate_graph(&nodes, &[], &known(&["ffmpeg.render"])),
            Err(GraphError::UnregisteredExecutor(_))
        ));
    }

    #[test]
    fn resume_plan_skips_succeeded_nodes() {
        let nodes = vec![
            contract("a", "screenplay.export", &[], &["script"]),
            contract("b", "prompt.build", &[("script", true)], &["prompt"]),
        ];
        let mut run = WorkflowRun::new("run-1", nodes);
        run.record_success("a", None, Some("deadbeef".to_owned()));
        run.record_failure("b", 2);
        let plan = run.resume_plan(&["a".to_owned(), "b".to_owned()]);
        assert_eq!(plan, vec!["b".to_owned()]);
    }

    #[test]
    fn report_gate_requires_action_evidence() {
        let mut run = WorkflowRun::new(
            "run-2",
            vec![
                contract("gen", "run.model", &[], &["clip"]),
                contract("cut", "ffmpeg.render", &[("clip", true)], &[]),
            ],
        );
        run.record_success("gen", None, Some("aa".to_owned()));
        run.record_success("cut", Some("evidence-1".to_owned()), Some("bb".to_owned()));
        let report = RunReport::collect(&run, &BTreeMap::new());
        assert_eq!(
            report.is_acceptable(),
            Err(EvidenceGap::MissingActionEvidence("gen".to_owned()))
        );

        run.record_success("gen", Some("evidence-2".to_owned()), Some("aa".to_owned()));
        let report = RunReport::collect(&run, &BTreeMap::new());
        assert_eq!(report.is_acceptable(), Ok(()));
    }

    #[test]
    fn upscale_routes_interpolation_without_gpu() {
        assert_eq!(
            UpscaleChannel::route(false, true, true),
            UpscaleChannel::LanczosInterpolation
        );
        assert_eq!(
            UpscaleChannel::route(true, true, false),
            UpscaleChannel::RealEsrganNcnnVulkan
        );
        assert_eq!(
            UpscaleChannel::route(true, false, true),
            UpscaleChannel::ComfyUpscale
        );
    }

    #[test]
    fn upscale_verdict_checks_all_gates() {
        let base = UpscaleAcceptance {
            channel: UpscaleChannel::LanczosInterpolation,
            scale: 2,
            src_width: 1280,
            src_height: 720,
            actual_width: 2560,
            actual_height: 1440,
            src_fps: 30.0,
            actual_fps: 30.0,
            src_duration_sec: 10.0,
            actual_duration_sec: 10.0,
            laplacian_src: 100.0,
            laplacian_dst: 120.0,
            ssim: None,
            src_has_audio: true,
            audio_kept: true,
            src_size_bytes: 1_000,
            actual_size_bytes: 2_500,
            interpolation_labeled: true,
        };
        assert_eq!(base.verdict(), Ok(()));
        assert!((base.size_inflation() - 2.5).abs() < 1e-9);

        // 插值档未标注 → 判红（AC-09：100% 覆盖）。
        let mut unlabeled = base.clone();
        unlabeled.interpolation_labeled = false;
        assert_eq!(
            unlabeled.verdict(),
            Err(UpscaleDefect::InterpolationUnlabeled(INTERPOLATION_LABEL))
        );

        // 分辨率不符。
        let mut wrong_res = base.clone();
        wrong_res.actual_width = 1920;
        assert!(matches!(
            wrong_res.verdict(),
            Err(UpscaleDefect::ResolutionMismatch { .. })
        ));

        // 变时长。
        let mut drifted = base.clone();
        drifted.actual_duration_sec = 10.2;
        assert!(matches!(
            drifted.verdict(),
            Err(UpscaleDefect::FrameLossOrDurationDrift { .. })
        ));

        // Laplacian 未上升。
        let mut blurry = base.clone();
        blurry.laplacian_dst = 90.0;
        assert!(matches!(
            blurry.verdict(),
            Err(UpscaleDefect::SharpnessNotImproved { .. })
        ));

        // 音轨丢失。
        let mut silent = base;
        silent.audio_kept = false;
        assert_eq!(silent.verdict(), Err(UpscaleDefect::AudioLost));
    }

    #[test]
    fn interpolation_is_honestly_labeled() {
        assert_eq!(
            UpscaleChannel::LanczosInterpolation.honest_label(),
            "插值放大，非超分"
        );
        assert!(UpscaleChannel::LanczosInterpolation.is_interpolation());
        assert!(!UpscaleChannel::RealEsrganNcnnVulkan.is_interpolation());
    }

    // ------------------------------------------------------------------ #
    // DAG 执行计划（工单 #38 · T4 轨）
    // ------------------------------------------------------------------ #

    /// 九节点工作流图（与 `pyengine/src/opensquilla/gateway/studio_workflow.py` 的
    /// `STUDIO_WORKFLOW_NODES` 同一份契约：同节点、同 class_type、同序）。
    fn nine_stage_nodes() -> Vec<NodeContract> {
        let mut nodes = vec![
            contract("script", "screenplay.export", &[], &["script"]),
            contract(
                "shot",
                "storyboard.breakdown",
                &[("script", true)],
                &["shots"],
            ),
            contract("prompt", "prompt.build", &[("shots", true)], &["prompt"]),
            contract(
                "continuity",
                "continuity.check",
                &[("prompt", true)],
                &["continuity"],
            ),
            contract("sound", "audio.plan", &[("continuity", true)], &["audio"]),
            contract("generate", "run.video_gen", &[("audio", true)], &["clip"]),
            contract("asset", "asset.index", &[("clip", true)], &["asset"]),
            contract("review", "exec.review", &[("asset", true)], &["review"]),
            contract(
                "canvas",
                "ffmpeg.render",
                &[("review", true)],
                &["timeline"],
            ),
        ];
        // 生成节点：重试 2 次后转人工（无降级通道）；审片节点：重试 1 次后降到规则评分。
        nodes[5].failure = FailurePolicy {
            max_retries: 2,
            fallback_class_type: None,
            manual_takeover: true,
        };
        nodes[7].failure = FailurePolicy {
            max_retries: 1,
            fallback_class_type: Some("review.rules".to_owned()),
            manual_takeover: true,
        };
        nodes
    }

    fn nine_stage_edges() -> Vec<Edge> {
        [
            ("script", "shot"),
            ("shot", "prompt"),
            ("prompt", "continuity"),
            ("continuity", "sound"),
            ("sound", "generate"),
            ("generate", "asset"),
            ("asset", "review"),
            ("review", "canvas"),
        ]
        .into_iter()
        .map(|(from, to)| Edge {
            from: from.into(),
            to: to.into(),
        })
        .collect()
    }

    #[test]
    fn nine_stage_graph_yields_declaration_order() {
        let nodes = nine_stage_nodes();
        let edges = nine_stage_edges();
        let known_types = known(&[
            "screenplay.export",
            "storyboard.breakdown",
            "prompt.build",
            "continuity.check",
            "audio.plan",
            "run.video_gen",
            "asset.index",
            "exec.review",
            "review.rules",
            "ffmpeg.render",
        ]);
        assert_eq!(
            validate_graph(&nodes, &edges, &known_types),
            Ok([
                "script",
                "shot",
                "prompt",
                "continuity",
                "sound",
                "generate",
                "asset",
                "review",
                "canvas"
            ]
            .iter()
            .map(|id| (*id).to_owned())
            .collect::<Vec<String>>())
        );
    }

    #[test]
    fn plan_runs_one_node_at_a_time_and_stops_when_terminal() {
        let nodes = nine_stage_nodes();
        let edges = nine_stage_edges();
        let order: Vec<String> = nodes.iter().map(|node| node.id.clone()).collect();
        let mut run = WorkflowRun::new("run-dag", nodes);
        // 起步只有 script 就绪（其余节点前驱未成功）。
        assert_eq!(
            next_runnable(&run, &edges, &order),
            vec!["script".to_owned()]
        );
        let PlanDecision::Run { node_id, action } = next_plan(&run, &edges, &order, 4) else {
            panic!("空运行应给出可执行节点");
        };
        assert_eq!(node_id, "script");
        assert_eq!(action, NodeAction::Submit);
        // 按拓扑序逐个跑完后应判停为 AllTerminal，不再给出节点。
        for id in &order {
            run.record_success(id, Some(format!("evidence-{id}")), Some("sha".to_owned()));
        }
        assert_eq!(next_runnable(&run, &edges, &order), Vec::<String>::new());
        assert_eq!(
            next_plan(&run, &edges, &order, 4),
            PlanDecision::Stop {
                reason: StopReason::AllTerminal
            }
        );
    }

    #[test]
    fn failure_policy_max_retries_is_actually_consumed() {
        let nodes = nine_stage_nodes();
        let mut run = WorkflowRun::new("run-retry", nodes);
        // generate 的契约是 max_retries=2：第 1 次失败 → 重试 2；第 2 次失败 → 转人工。
        run.record_failure("generate", 1);
        assert_eq!(
            take_failure_action(&mut run, "generate", 8),
            Some(NodeAction::Retry { attempt: 2 })
        );
        run.record_failure("generate", 2);
        assert_eq!(
            take_failure_action(&mut run, "generate", 8),
            Some(NodeAction::ManualTakeover)
        );
        assert_eq!(
            run.states.get("generate"),
            Some(&NodeStatus::ManualTakeover)
        );
        // 降级通道存在时：重试耗尽落 Degraded，并被报告如实标出。
        run.record_failure("review", 1);
        assert_eq!(
            take_failure_action(&mut run, "review", 8),
            Some(NodeAction::Degrade {
                via_class_type: "review.rules".to_owned()
            })
        );
        assert_eq!(
            run.states.get("review"),
            Some(&NodeStatus::Degraded {
                via_class_type: "review.rules".to_owned()
            })
        );
    }

    #[test]
    fn run_level_requeue_budget_blocks_infinite_retry() {
        let nodes = nine_stage_nodes();
        let mut run = WorkflowRun::new("run-budget", nodes);
        run.record_failure("generate", 1);
        // max_requeues=1：第一次给重试，第二次预算耗尽判 Blocked（不再动上游）。
        assert_eq!(
            take_failure_action(&mut run, "generate", 1),
            Some(NodeAction::Retry { attempt: 2 })
        );
        run.record_failure("generate", 2);
        assert!(matches!(
            take_failure_action(&mut run, "generate", 1),
            Some(NodeAction::Blocked { .. })
        ));
        // 状态没被偷偷改成终态——Blocked 是「等人工」，不是「已成功/已降级」。
        assert_eq!(
            run.states.get("generate"),
            Some(&NodeStatus::Failed { attempt: 2 })
        );
    }

    #[test]
    fn degraded_upstream_unblocks_downstream() {
        let nodes = nine_stage_nodes();
        let edges = nine_stage_edges();
        let order: Vec<String> = nodes.iter().map(|node| node.id.clone()).collect();
        let mut run = WorkflowRun::new("run-degraded", nodes);
        for id in [
            "script",
            "shot",
            "prompt",
            "continuity",
            "sound",
            "generate",
            "asset",
        ] {
            run.record_success(id, Some("token".to_owned()), Some("sha".to_owned()));
        }
        // review 失败且重试耗尽 → 降级；此时 canvas 必须能接着跑（否则降级等于死锁）。
        run.record_failure("review", 1);
        take_failure_action(&mut run, "review", 4);
        assert_eq!(
            next_runnable(&run, &edges, &order),
            vec!["canvas".to_owned()]
        );
        let report = RunReport::collect(&run, &BTreeMap::new());
        assert_eq!(report.is_acceptable(), Ok(()));
    }

    #[test]
    fn resume_actions_poll_upstream_task_id() {
        let nodes = nine_stage_nodes();
        let order: Vec<String> = nodes.iter().map(|node| node.id.clone()).collect();
        let mut run = WorkflowRun::new("run-resume", nodes);
        run.record_success("script", Some("t0".to_owned()), Some("sha".to_owned()));
        run.record_external_task("generate", "task-42");
        run.record_failure("generate", 1);
        let actions = run.resume_actions(&order);
        // 已成功节点不在恢复计划里（重跑数 = 0）。
        assert!(!actions.iter().any(|(id, _)| id == "script"));
        let generate = actions
            .iter()
            .find(|(id, _)| id == "generate")
            .map(|(_, act)| act);
        assert_eq!(
            generate,
            Some(&ResumeAction::PollExternal {
                task_id: "task-42".to_owned()
            })
        );
        // 没留下游 id 的节点回退为 Resubmit。
        assert_eq!(
            actions
                .iter()
                .find(|(id, _)| id == "asset")
                .map(|(_, act)| act),
            Some(&ResumeAction::Resubmit)
        );
    }

    #[test]
    fn plan_stops_when_failed_upstream_has_no_ready_downstream() {
        let nodes = nine_stage_nodes();
        let edges = nine_stage_edges();
        let order: Vec<String> = nodes.iter().map(|node| node.id.clone()).collect();
        let mut run = WorkflowRun::new("run-stuck", nodes);
        // 全部节点标人工接管（终态）→ AllTerminal；只把 script 标 Failed 且下游不可跑 → NoProgress。
        assert_eq!(
            next_plan(&run, &edges, &order, 4),
            PlanDecision::Run {
                node_id: "script".to_owned(),
                action: NodeAction::Submit
            }
        );
        for id in &order {
            run.record_manual_takeover(id);
        }
        assert_eq!(
            next_plan(&run, &edges, &order, 4),
            PlanDecision::Stop {
                reason: StopReason::AllTerminal
            }
        );
        let mut run2 = WorkflowRun::new("run-stuck-2", nine_stage_nodes());
        run2.record_manual_takeover("script");
        assert_eq!(
            next_plan(&run2, &edges, &order, 4),
            PlanDecision::Stop {
                reason: StopReason::NoProgress
            }
        );
    }
}
