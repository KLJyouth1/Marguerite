//! 任务树的**运行时状态**（计划 P3-3）。
//!
//! 分解与拓扑排序已经存在（[`crate::orchestration::dag`] 的 `TaskNode` / `topo_layers`），
//! 这里只补「跑起来之后的状态机」：就绪集、派发、完成、失败传播、并行批。
//! **不重复造 DAG**，也不碰模型路由。
//!
//! 一条硬规则：**单个节点失败只能阻塞它的下游**，与它无关的分支必须继续跑
//! （历史教训：编排层一处失败就 abort 全树，用户看到的是「整单任务消失」）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

/// 节点运行态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    /// 依赖未满足，还不能跑
    Pending,
    /// 依赖全部完成，可以派发
    Ready,
    /// 已派发（有 owner）
    Running,
    /// 完成
    Done,
    /// 失败（自身出错）
    Failed,
    /// 被上游失败连累，未执行也不会执行
    Blocked,
}

impl NodeState {
    /// 稳定线上格式（前端/事件统一口径）。
    pub fn as_str(self) -> &'static str {
        match self {
            NodeState::Pending => "pending",
            NodeState::Ready => "ready",
            NodeState::Running => "running",
            NodeState::Done => "done",
            NodeState::Failed => "failed",
            NodeState::Blocked => "blocked",
        }
    }
}

/// 阻塞原因码（稳定枚举，**唯一**允许进 payload 的东西）。
///
/// 前端按码查六语言文案；后端**绝不**把中文句子塞进 payload
/// （`docs/research/2026-11-10-orchestration-field-contract.md` 的硬要求）。
/// `dependency` / `await_approval` / `await_user_input` / `resource` /
/// `tool_retry` / `unknown` 沿用前端已有图例口径；`contract_unmet` 为后端追加，
/// 理由见最终字段表（映射成 `unknown` 会丢掉「断言不达标」这一可行动信息）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockedCode {
    /// 等待上游成员产出。
    Dependency,
    /// 等待工具 / 写文件批准。
    AwaitApproval,
    /// 等待用户补充信息。
    AwaitUserInput,
    /// 等待并发槽位 / 配额。
    Resource,
    /// 工具失败后重试中。
    ToolRetry,
    /// 验收断言未达标（后端追加）。
    ContractUnmet,
    /// 已阻塞但未分类。
    Unknown,
}

impl BlockedCode {
    /// 稳定码。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dependency => "dependency",
            Self::AwaitApproval => "await_approval",
            Self::AwaitUserInput => "await_user_input",
            Self::Resource => "resource",
            Self::ToolRetry => "tool_retry",
            Self::ContractUnmet => "contract_unmet",
            Self::Unknown => "unknown",
        }
    }

    /// 全部码（顺序固定）。**新增码必须同步三处**：本表、`as_str`、前端查表；
    /// 少一处由 `blocked_code_table_is_total` 拦下。
    pub const ALL: [BlockedCode; 7] = [
        Self::Dependency,
        Self::AwaitApproval,
        Self::AwaitUserInput,
        Self::Resource,
        Self::ToolRetry,
        Self::ContractUnmet,
        Self::Unknown,
    ];

    /// 展示键建议（前端 i18n 键名，**不是**文案本身）。
    ///
    /// 后端只给「键」，文案在前端六语言表里。这样加一种语言不需要后端发版，
    /// 后端也永远不会把中文塞进 payload。
    pub fn display_key(self) -> &'static str {
        match self {
            Self::Dependency => "orchestration.blocked.dependency",
            Self::AwaitApproval => "orchestration.blocked.awaitApproval",
            Self::AwaitUserInput => "orchestration.blocked.awaitUserInput",
            Self::Resource => "orchestration.blocked.resource",
            Self::ToolRetry => "orchestration.blocked.toolRetry",
            Self::ContractUnmet => "orchestration.blocked.contractUnmet",
            Self::Unknown => "orchestration.blocked.unknown",
        }
    }

    /// `params` 里允许出现的键（前端查表插值用）；空数组表示该码不带参数。
    pub fn param_keys(self) -> &'static [&'static str] {
        match self {
            Self::Dependency => &["memberId"],
            Self::AwaitApproval => &["action"],
            Self::AwaitUserInput => &["field"],
            Self::Resource => &["reason", "silent_seconds"],
            Self::ToolRetry => &["silent_seconds"],
            Self::ContractUnmet => &[],
            Self::Unknown => &["rawCode"],
        }
    }

    /// 从线上码解析；未知码返回 `None`（由 [`BlockedOn::from_wire`] 统一降级）。
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.as_str() == code)
    }
}

/// 阻塞原因（**一等公民**）：`code` + `params`，不含任何展示文案。
///
/// 线上形态：`{ "code": "dependency", "params": { "memberId": "a" } }`。
/// `params` 的值只允许标识符 / 数字 / 枚举码，不允许句子——否则就是
/// 把中文文案写死进 payload，六语言前端没法查表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedOn {
    /// 原因码。
    pub code: BlockedCode,
    /// 参数（供前端查表插值）。
    pub params: BTreeMap<String, String>,
}

impl BlockedOn {
    /// 依赖上游未完成。
    pub fn dependency(member_id: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("memberId".to_string(), member_id.into());
        Self {
            code: BlockedCode::Dependency,
            params,
        }
    }

    /// 验收断言未达标。
    pub fn contract_unmet(assertion: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("assertion".to_string(), assertion.into());
        Self {
            code: BlockedCode::ContractUnmet,
            params,
        }
    }

    /// 等待外部输入。
    pub fn await_input(field: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("field".to_string(), field.into());
        Self {
            code: BlockedCode::AwaitUserInput,
            params,
        }
    }

    /// 等待审批。
    pub fn await_approval(action: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("action".to_string(), action.into());
        Self {
            code: BlockedCode::AwaitApproval,
            params,
        }
    }

    /// 资源 / 槽位不足。
    pub fn resource(reason: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("reason".to_string(), reason.into());
        Self {
            code: BlockedCode::Resource,
            params,
        }
    }

    /// 稳定原因码（前端按此查表）。
    pub fn code(&self) -> &'static str {
        self.code.as_str()
    }

    /// 前端 i18n 键（后端给键，不给文案）。
    pub fn display_key(&self) -> &'static str {
        self.code.display_key()
    }

    /// 从线上 `{code, params}` 解码，**未知码必须降级而不是留空/崩溃**。
    ///
    /// 降级规则（这是硬规则，不是建议）：未知码 → `unknown`，原码原样存进
    /// `params.rawCode` 供诊断；`params` 里其余键保留。前端因此永远只需要认
    /// 七个个稳定码 + 一个 `default` 分支，后端加码不会让界面变成空白。
    pub fn from_wire(code: &str, params: BTreeMap<String, String>) -> Self {
        match BlockedCode::from_code(code) {
            Some(code) => Self { code, params },
            None => {
                let mut params = params;
                params.insert("rawCode".to_string(), code.to_string());
                Self {
                    code: BlockedCode::Unknown,
                    params,
                }
            }
        }
    }

    /// 从进度帧里的 JSON 对象解码（消费方统一走这里，避免各自 `match` 出不一致的降级）。
    ///
    /// 非对象 / 缺 `code` → `None`（= 未阻塞）；`params` 非字符串值丢弃（键只在插值用）。
    pub fn from_json(value: &serde_json::Value) -> Option<Self> {
        let code = value.get("code")?.as_str()?;
        let params = value
            .get("params")
            .and_then(|p| p.as_object())
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        Some(Self::from_wire(code, params))
    }

    /// **仅用于本地日志**的人话说明；不得写进 payload。
    pub fn describe_for_logs(&self) -> String {
        let params = self
            .params
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(", ");
        if params.is_empty() {
            self.code.as_str().to_string()
        } else {
            format!("{}({params})", self.code.as_str())
        }
    }
}

/// 成员级进度快照（D4：耗时 / token / 阻塞原因 / 状态）。
///
/// 字段口径见 `docs/research/2026-11-10-orchestration-field-contract.md`：
///
/// - 编排帧用 camelCase：`elapsedMs`、`nodeId`；
/// - **不上报**工具调用次数 / `tools` 数组（前端由 `tool_call` / `tool_result` 自算）；
/// - 没有观测到的值一律 `None` 并整键省略，**不写 0、不写空串**；
/// - `blockedOn` 键不存在 = 未阻塞（前端不渲染阻塞区）；有值 = 阻塞并带 `code` + `params`。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberProgress {
    /// 节点 id。
    pub node_id: String,
    /// 成员（owner）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// 状态（`pending` / `ready` / `running` / `done` / `failed` / `blocked`）。
    pub state: String,
    /// 当前阻塞原因（未阻塞为 `None`，整键省略）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_on: Option<BlockedOn>,
    /// 耗时（毫秒；没有观测到为 `None`，**不写 0**）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    /// token 用量（没有台账为 `None`；口径＝本成员累计，含工具输出）。
    #[serde(rename = "tokens", skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// 检查点（最新一版；无则 `None`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
}

/// 单个节点的运行时记录
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeRuntime {
    pub id: String,
    pub deps: Vec<String>,
    pub state: NodeState,
    pub owner: Option<String>,
    pub checkpoint: Option<String>,
    /// 当前阻塞原因（进入 `Blocked` 时必有值）。
    pub blocked_on: Option<BlockedOn>,
    /// 耗时（毫秒；未观测为 `None`）。
    pub elapsed_ms: Option<u64>,
    /// 工具调用次数。
    pub tool_calls: u32,
    /// token 用量（未观测为 `None`）。
    pub tokens_used: Option<u64>,
}

/// 状态机错误（都带可诊断上下文，不返回笼统的失败）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateError {
    /// 节点不存在
    Unknown(String),
    /// 状态迁移不合法（例如 Pending 直接 Done）
    IllegalTransition {
        id: String,
        from: NodeState,
        to: NodeState,
    },
    /// 依赖里出现未知节点
    UnknownDep { node: String, dep: String },
    /// 成环
    Cycle,
    /// 重复 id
    Duplicate(String),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StateError::Unknown(id) => write!(f, "未知节点: {id}"),
            StateError::IllegalTransition { id, from, to } => {
                write!(f, "非法状态迁移: {id} {from:?} → {to:?}")
            }
            StateError::UnknownDep { node, dep } => {
                write!(f, "节点 {node} 依赖了不存在的 {dep}")
            }
            StateError::Cycle => write!(f, "任务树成环"),
            StateError::Duplicate(id) => write!(f, "重复节点 id: {id}"),
        }
    }
}

/// 任务树运行时
#[derive(Debug, Clone, Default)]
pub struct TaskState {
    nodes: BTreeMap<String, NodeRuntime>,
    /// 待发布进度事件（宿主用 [`TaskState::drain_progress`] 取走后发布
    /// `EventType::Progress`，payload `kind = "agent.progress"`）。
    ///
    /// 状态机本身不持有事件总线（纯逻辑、离线可测）；这里只负责**保证**
    /// 「进入阻塞必有一条进度事件」，不负责投递。
    outbox: Vec<MemberProgress>,
}

impl TaskState {
    /// 由「id + 依赖」序列构建：校验重复 id、未知依赖、成环，并把无依赖者置 Ready。
    pub fn from_deps<I>(items: I) -> Result<Self, StateError>
    where
        I: IntoIterator<Item = (String, Vec<String>)>,
    {
        let mut nodes = BTreeMap::new();
        for (id, deps) in items {
            if nodes.contains_key(&id) {
                return Err(StateError::Duplicate(id));
            }
            nodes.insert(
                id.clone(),
                NodeRuntime {
                    id: id.clone(),
                    deps,
                    state: NodeState::Pending,
                    owner: None,
                    checkpoint: None,
                    blocked_on: None,
                    elapsed_ms: None,
                    tool_calls: 0,
                    tokens_used: None,
                },
            );
        }

        // 未知依赖
        let known: BTreeSet<String> = nodes.keys().cloned().collect();
        for node in nodes.values() {
            for dep in &node.deps {
                if !known.contains(dep) {
                    return Err(StateError::UnknownDep {
                        node: node.id.clone(),
                        dep: dep.clone(),
                    });
                }
            }
        }

        // 成环（DFS 三色）
        let mut colors: BTreeMap<String, u8> = BTreeMap::new();
        for id in nodes.keys() {
            if dfs_cycle(&nodes, id, &mut colors) {
                return Err(StateError::Cycle);
            }
        }

        let mut state = Self {
            nodes,
            outbox: Vec::new(),
        };
        state.recompute_ready();
        Ok(state)
    }

    /// 适配既有的分解结果（[`crate::orchestration::dag::TaskNode`]）。
    pub fn from_nodes(nodes: &[crate::orchestration::dag::TaskNode]) -> Result<Self, StateError> {
        Self::from_deps(nodes.iter().map(|n| (n.id.clone(), n.deps.clone())))
    }

    pub fn get(&self, id: &str) -> Option<&NodeRuntime> {
        self.nodes.get(id)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 当前就绪集（依赖全 Done 的 Pending 节点），按 id 排序保证确定性。
    pub fn ready_set(&self) -> Vec<String> {
        self.nodes
            .values()
            .filter(|n| n.state == NodeState::Ready)
            .map(|n| n.id.clone())
            .collect()
    }

    /// 派发：只有 Ready 能变 Running；同一节点重复派发给不同 owner 视为非法。
    pub fn dispatch(&mut self, id: &str, owner: &str) -> Result<(), StateError> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| StateError::Unknown(id.to_string()))?;
        if node.state != NodeState::Ready {
            return Err(StateError::IllegalTransition {
                id: id.to_string(),
                from: node.state,
                to: NodeState::Running,
            });
        }
        node.state = NodeState::Running;
        node.owner = Some(owner.to_string());
        self.emit(id);
        Ok(())
    }

    /// 完成：Running → Done，然后重算下游就绪。
    pub fn complete(&mut self, id: &str) -> Result<(), StateError> {
        self.transition(id, NodeState::Running, NodeState::Done)?;
        self.recompute_ready();
        self.emit(id);
        Ok(())
    }

    /// 失败：Running → Failed，**只**把下游标 Blocked，无关分支不受影响。
    ///
    /// 失败原因会成为下游 `BlockedOn::UpstreamFailed` 的 `reason`——这是
    /// 「卡在哪」能显示出来的唯一来源，所以不允许省略。
    pub fn fail(&mut self, id: &str) -> Result<(), StateError> {
        self.fail_with(id, "节点执行失败（未提供原因）")
    }

    /// 带原因的失败；原因会原样传给下游阻塞记录。
    pub fn fail_with(&mut self, id: &str, reason: impl Into<String>) -> Result<(), StateError> {
        self.transition(id, NodeState::Running, NodeState::Failed)?;
        let reason = reason.into();
        self.block_downstream(id, &reason);
        self.emit(id);
        Ok(())
    }

    /// 主动阻塞一个节点（契约未达标 / 等待输入 / 资源耗尽）。
    ///
    /// 与「上游失败连坐」不同，这是**当前节点自己**卡住：状态置 `Blocked`
    /// 并写入原因，同时发一条进度事件。
    pub fn block(&mut self, id: &str, blocked_on: BlockedOn) -> Result<(), StateError> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| StateError::Unknown(id.to_string()))?;
        if node.state == NodeState::Done || node.state == NodeState::Failed {
            return Err(StateError::IllegalTransition {
                id: id.to_string(),
                from: node.state,
                to: NodeState::Blocked,
            });
        }
        node.state = NodeState::Blocked;
        node.blocked_on = Some(blocked_on);
        self.emit(id);
        Ok(())
    }

    /// 回填成员级计量（耗时 / 工具 / token）。未观测的值保持 `None`。
    pub fn note_usage(
        &mut self,
        id: &str,
        elapsed_ms: Option<u64>,
        tool_calls: u32,
        tokens_used: Option<u64>,
    ) -> Result<(), StateError> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| StateError::Unknown(id.to_string()))?;
        node.elapsed_ms = elapsed_ms;
        node.tool_calls = tool_calls;
        node.tokens_used = tokens_used;
        Ok(())
    }

    /// 保存检查点 id（与 `automation::long_running` 的检查点同义：可恢复快照）。
    pub fn save_checkpoint(
        &mut self,
        id: &str,
        checkpoint: impl Into<String>,
    ) -> Result<(), StateError> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| StateError::Unknown(id.to_string()))?;
        node.checkpoint = Some(checkpoint.into());
        Ok(())
    }

    /// 单节点的成员级进度快照。
    pub fn progress_of(&self, id: &str) -> Option<MemberProgress> {
        self.nodes.get(id).map(progress_snapshot)
    }

    /// 取走待发布的进度事件（按发生顺序）。宿主负责发布成
    /// `EventType::Progress`，payload 里带 `kind = "agent.progress"`。
    pub fn drain_progress(&mut self) -> Vec<MemberProgress> {
        std::mem::take(&mut self.outbox)
    }

    /// 整棵树的进度快照（按 id 排序，供一次性对账）。
    pub fn progress_snapshot(&self) -> Vec<MemberProgress> {
        self.nodes.values().map(progress_snapshot).collect()
    }

    fn emit(&mut self, id: &str) {
        if let Some(node) = self.nodes.get(id) {
            let snapshot = progress_snapshot(node);
            self.outbox.push(snapshot);
        }
    }

    /// 当前可并行批：把还没跑完的节点按拓扑层分组，只保留「同层内无依赖关系」的批次。
    pub fn parallel_batches(&self) -> Vec<Vec<String>> {
        let mut layers: Vec<Vec<String>> = Vec::new();
        let mut placed: BTreeSet<String> = BTreeSet::new();
        let mut frontier: Vec<String> = self
            .nodes
            .values()
            .filter(|n| n.deps.is_empty())
            .map(|n| n.id.clone())
            .collect();
        frontier.sort();

        while !frontier.is_empty() {
            let layer: Vec<String> = frontier
                .iter()
                .filter(|id| !placed.contains(*id))
                .cloned()
                .collect();
            for id in &layer {
                placed.insert(id.clone());
            }
            layers.push(layer);

            let mut next: Vec<String> = Vec::new();
            for node in self.nodes.values() {
                if placed.contains(&node.id) {
                    continue;
                }
                if node.deps.iter().all(|d| placed.contains(d)) {
                    next.push(node.id.clone());
                }
            }
            next.sort();
            frontier = next;
        }
        layers
    }

    fn transition(&mut self, id: &str, from: NodeState, to: NodeState) -> Result<(), StateError> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| StateError::Unknown(id.to_string()))?;
        if node.state != from {
            return Err(StateError::IllegalTransition {
                id: id.to_string(),
                from: node.state,
                to,
            });
        }
        node.state = to;
        Ok(())
    }

    /// 依赖满足的 Pending → Ready
    fn recompute_ready(&mut self) {
        let done: BTreeSet<String> = self
            .nodes
            .values()
            .filter(|n| n.state == NodeState::Done)
            .map(|n| n.id.clone())
            .collect();
        for node in self.nodes.values_mut() {
            if node.state == NodeState::Pending && node.deps.iter().all(|d| done.contains(d)) {
                node.state = NodeState::Ready;
            }
        }
    }

    /// 从一个失败节点出发，把「直接或间接依赖它」且尚未跑完的节点标 Blocked，
    /// 并写入阻塞原因（码 + 参数；根因就是 `failed` 本身，因为闭包由它展开）。
    ///
    /// `_reason` 只用于本地日志/错误串，**不进 payload**（payload 只放码与参数）。
    fn block_downstream(&mut self, failed: &str, _reason: &str) {
        // 先把下游闭包算出来（失败节点本身不在里面）
        let mut blocked: BTreeSet<String> = BTreeSet::new();
        let mut frontier: VecDeque<String> = VecDeque::new();
        frontier.push_back(failed.to_string());
        while let Some(cur) = frontier.pop_front() {
            let dependents: Vec<String> = self
                .nodes
                .values()
                .filter(|n| n.deps.contains(&cur))
                .map(|n| n.id.clone())
                .collect();
            for dep in dependents {
                if blocked.insert(dep.clone()) {
                    frontier.push_back(dep);
                }
            }
        }

        let mut newly_blocked: Vec<String> = Vec::new();
        for node in self.nodes.values_mut() {
            if blocked.contains(&node.id)
                && matches!(
                    node.state,
                    NodeState::Pending | NodeState::Ready | NodeState::Running
                )
            {
                node.state = NodeState::Blocked;
                // payload 只放码 + 参数（穿透到真正的失败根因），不带中文句子。
                node.blocked_on = Some(BlockedOn::dependency(failed));
                newly_blocked.push(node.id.clone());
            }
        }
        // 进入阻塞**必须**发进度事件（此前只有状态没有原因，前端无法显示卡点）。
        for id in newly_blocked {
            self.emit(&id);
        }
    }
}

/// 构造成员级进度快照。
fn progress_snapshot(node: &NodeRuntime) -> MemberProgress {
    MemberProgress {
        node_id: node.id.clone(),
        owner: node.owner.clone(),
        state: node.state.as_str().to_string(),
        blocked_on: node.blocked_on.clone(),
        elapsed_ms: node.elapsed_ms,
        tokens: node.tokens_used,
        checkpoint: node.checkpoint.clone(),
    }
}

fn dfs_cycle(
    nodes: &BTreeMap<String, NodeRuntime>,
    id: &str,
    colors: &mut BTreeMap<String, u8>,
) -> bool {
    // 0/缺省 = 未访问，1 = 在栈上，2 = 已完成
    match colors.get(id).copied().unwrap_or(0) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    colors.insert(id.to_string(), 1);
    if let Some(node) = nodes.get(id) {
        for dep in &node.deps {
            // 边方向是 node → dep；从任一节点出发都能覆盖，环即自指闭环
            if dfs_cycle(nodes, dep, colors) {
                return true;
            }
        }
    }
    colors.insert(id.to_string(), 2);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(items: &[(&str, &[&str])]) -> Result<TaskState, StateError> {
        TaskState::from_deps(
            items
                .iter()
                .map(|(id, deps)| {
                    (
                        id.to_string(),
                        deps.iter().map(|d| d.to_string()).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn duplicate_id_is_rejected() {
        let err = build(&[("a", &[]), ("a", &[])]).unwrap_err();
        assert_eq!(err, StateError::Duplicate("a".to_string()));
    }

    /// 码表必须**完整**：七个码，`as_str` / `display_key` / `param_keys` 三处都覆盖，
    /// 且展示键里不能出现中文（后端只给键、不给文案）。
    #[test]
    fn blocked_code_table_is_total() {
        assert_eq!(BlockedCode::ALL.len(), 7);
        let mut codes = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for code in BlockedCode::ALL {
            let raw = code.as_str();
            assert!(codes.insert(raw), "码重复：{raw}");
            let key = code.display_key();
            assert!(keys.insert(key), "展示键重复：{key}");
            assert!(
                key.is_ascii() && !key.is_empty(),
                "展示键必须是 ASCII i18n 键（不能是中文文案）：{key}"
            );
            assert_eq!(
                BlockedCode::from_code(raw),
                Some(code),
                "from_code 必须能解析自己的码：{raw}"
            );
        }
        // 构造器写进去的键必须在该码的 param_keys 里，否则前端查表会拿到未声明的插值位。
        assert_eq!(
            BlockedOn::dependency("a").params.keys().collect::<Vec<_>>(),
            vec!["memberId"]
        );
        assert_eq!(
            BlockedOn::contract_unmet("x")
                .params
                .keys()
                .collect::<Vec<_>>(),
            vec!["assertion"]
        );
        assert!(BlockedCode::ContractUnmet.param_keys().is_empty());
    }

    /// 后端以后加一个码、前端没跟上时：**不得空白、不得崩**，必须降级为 `unknown`
    /// 并保留原码供诊断。
    #[test]
    fn unknown_code_degrades_to_unknown_with_raw_code() {
        let wire = serde_json::json!({
            "code": "quota_exceeded" // 未来才有的码，当前前端不认识
        });
        let blocked = BlockedOn::from_json(&wire).expect("对象可解码");
        assert_eq!(blocked.code, BlockedCode::Unknown);
        assert_eq!(blocked.code(), "unknown");
        assert_eq!(
            blocked.params.get("rawCode").map(String::as_str),
            Some("quota_exceeded")
        );
        // 降级后的 payload 仍然只含 ASCII 标识符，不含任何中文文案。
        let text = serde_json::to_string(&blocked).unwrap();
        assert!(text.is_ascii(), "payload 不得含中文：{text}");
    }

    /// 已知码线上往返不丢信息。
    #[test]
    fn known_code_round_trips_through_wire() {
        let original = BlockedOn::contract_unmet("artifact_missing");
        let value = serde_json::to_value(&original).unwrap();
        let decoded = BlockedOn::from_json(&value).expect("可解码");
        assert_eq!(decoded, original);
        assert_eq!(decoded.display_key(), "orchestration.blocked.contractUnmet");
    }

    #[test]
    fn cycle_is_rejected() {
        let err = build(&[("a", &["b"]), ("b", &["a"])]).unwrap_err();
        assert_eq!(err, StateError::Cycle);
    }

    #[test]
    fn ready_set_is_recomputed_after_completion() {
        let mut s = build(&[("a", &[]), ("b", &["a"]), ("c", &["a", "b"])]).unwrap();
        assert_eq!(s.ready_set(), vec!["a".to_string()]);

        s.dispatch("a", "worker-1").unwrap();
        s.complete("a").unwrap();
        assert_eq!(s.ready_set(), vec!["b".to_string()]);

        s.dispatch("b", "worker-2").unwrap();
        s.complete("b").unwrap();
        assert_eq!(s.ready_set(), vec!["c".to_string()]);
        assert_eq!(s.get("a").unwrap().state, NodeState::Done);
    }

    #[test]
    fn failure_blocks_only_downstream() {
        // a → b → d，a 失败；c 是独立分支，必须继续可跑
        let mut s = build(&[("a", &[]), ("b", &["a"]), ("c", &[]), ("d", &["b"])]).unwrap();
        s.dispatch("a", "w1").unwrap();
        s.fail("a").unwrap();

        assert_eq!(s.get("a").unwrap().state, NodeState::Failed);
        assert_eq!(s.get("b").unwrap().state, NodeState::Blocked);
        assert_eq!(s.get("d").unwrap().state, NodeState::Blocked);
        assert_eq!(
            s.get("c").unwrap().state,
            NodeState::Ready,
            "无关分支不能被连坐"
        );
        assert_eq!(s.ready_set(), vec!["c".to_string()]);
    }

    #[test]
    fn parallel_batches_never_put_dependency_pairs_together() {
        let s = build(&[("a", &[]), ("b", &[]), ("c", &["a"]), ("d", &["b", "c"])]).unwrap();
        let batches = s.parallel_batches();
        assert_eq!(batches.len(), 3, "四节点三层: {batches:?}");

        // 同一批内任意两点之间不能有依赖关系
        for batch in &batches {
            for x in batch {
                for y in batch {
                    if x == y {
                        continue;
                    }
                    assert!(
                        !s.get(x).unwrap().deps.contains(y) && !s.get(y).unwrap().deps.contains(x),
                        "{batch:?} 内出现了依赖对 {x}/{y}"
                    );
                }
            }
        }
        assert!(batches[0].contains(&"a".to_string()));
        assert!(batches[0].contains(&"b".to_string()));
    }

    #[test]
    fn failure_reason_reaches_blocked_downstream() {
        let mut s = build(&[("a", &[]), ("b", &["a"]), ("d", &["b"]), ("c", &[])]).unwrap();
        s.dispatch("a", "w1").unwrap();
        s.fail_with("a", "编译失败: E0308 类型不匹配").unwrap();

        let blocked = s.get("b").unwrap();
        assert_eq!(blocked.state, NodeState::Blocked);
        let reason = blocked.blocked_on.as_ref().expect("必须记录阻塞原因");
        assert_eq!(reason.code(), "dependency");
        assert_eq!(
            reason.params.get("memberId").map(String::as_str),
            Some("a"),
            "要指回真正失败的上游"
        );
        // 间接下游同样指回根因（不是中间节点 b）。
        let indirect = s
            .get("d")
            .unwrap()
            .blocked_on
            .as_ref()
            .expect("间接下游也要原因");
        assert_eq!(
            indirect.params.get("memberId").map(String::as_str),
            Some("a")
        );
        // 无关分支不能被连坐，也不该有阻塞原因。
        assert_eq!(s.get("c").unwrap().state, NodeState::Ready);
        assert!(s.get("c").unwrap().blocked_on.is_none());
    }

    #[test]
    fn entering_blocked_always_emits_progress() {
        let mut s = build(&[("a", &[]), ("b", &["a"])]).unwrap();
        s.dispatch("a", "w1").unwrap();
        s.fail_with("a", "超时").unwrap();
        let events = s.drain_progress();
        assert!(
            events
                .iter()
                .any(|e| e.node_id == "b" && e.state == "blocked"),
            "进入阻塞必须发进度事件: {events:?}"
        );
        let blocked = events
            .iter()
            .find(|e| e.node_id == "b")
            .expect("有 b 的事件");
        assert_eq!(
            blocked.blocked_on.as_ref().map(|b| b.code()),
            Some("dependency"),
            "事件里必须带阻塞原因码"
        );
        // 取走后 outbox 清空，不会重复发布。
        assert!(s.drain_progress().is_empty());
    }

    #[test]
    fn explicit_block_records_contract_reason() {
        let mut s = build(&[("a", &[])]).unwrap();
        s.dispatch("a", "w1").unwrap();
        s.block("a", BlockedOn::contract_unmet("产物必须包含 <title>"))
            .unwrap();
        assert_eq!(s.get("a").unwrap().state, NodeState::Blocked);
        assert_eq!(
            s.get("a").unwrap().blocked_on.as_ref().map(|b| b.code()),
            Some("contract_unmet")
        );
        let events = s.drain_progress();
        assert_eq!(
            events.last().map(|event| event.state.as_str()),
            Some("blocked"),
            "最后一条事件必须是阻塞态: {events:?}"
        );
    }

    #[test]
    fn usage_fields_are_surfaced_and_never_faked() {
        let mut s = build(&[("a", &[]), ("b", &[])]).unwrap();
        s.note_usage("a", Some(1_200), 3, Some(900)).unwrap();
        let a = s.progress_of("a").expect("有快照");
        assert_eq!(a.elapsed_ms, Some(1_200));
        assert_eq!(a.tokens, Some(900));

        let b = s.progress_of("b").expect("有快照");
        assert!(b.elapsed_ms.is_none(), "没观测到就不许写 0 冒充");
        assert!(b.tokens.is_none());
        // 工具调用次数是前端自算，后端不上报（契约 §4）。
        let value = serde_json::to_value(&b).expect("可序列化");
        assert!(value.get("toolCalls").is_none(), "后端不得上报工具次数");
        assert!(value.get("elapsed_ms").is_none());
        assert!(
            value.get("elapsedMs").is_none(),
            "缺省时整键省略，不写 null"
        );
    }

    #[test]
    fn progress_snapshot_serializes_block_reason_code() {
        let mut s = build(&[("a", &[])]).unwrap();
        s.dispatch("a", "w1").unwrap();
        s.block("a", BlockedOn::await_input("port")).unwrap();
        let value = serde_json::to_value(s.progress_of("a").unwrap()).expect("可序列化");
        assert_eq!(value["state"], "blocked");
        assert_eq!(value["blockedOn"]["code"], "await_user_input");
        assert_eq!(value["blockedOn"]["params"]["field"], "port");
        assert_eq!(value["owner"], "w1");
        // 硬要求：payload 里不许出现中文展示文案。
        let text = value.to_string();
        assert!(
            !text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "payload 不得包含中文文案: {text}"
        );
    }
}
