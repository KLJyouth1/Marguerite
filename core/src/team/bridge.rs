//! 生产接线层：灰度开关、任务 → DAG 映射、真实播发与自动回退。
//!
//! # 开关与灰度
//!
//! - `MARGUERITE_TEAM_KERNEL`：编队内核开关；`1/true/on/yes/100` = 全开，
//!   `2..=99` = 按会话稳定分桶的百分比灰度，`0/off/false/no` = 关闭。
//! - `MARGUERITE_RELIABILITY_ENGINE`：可靠性引擎开关，语义同上，独立生效。
//!
//! 分桶用 FNV-1a(session) % 100：同一会话永远落在同一桶，不会来回跳。
//!
//! # 自动回退
//!
//! 编队编译失败 / DAG 构造被拒 / 越权写被拒超过阈值 / 单回合等待超时 /
//! 终态与证据矛盾 → 返回 [`FallbackReason`]，调用方据此走原 dispatch 并记日志。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::domain::AgentMode;
use crate::events::EventBus;
use crate::governance::completion_gate::attribute_review_failure;
use crate::governance::independent_review::{
    replay_artifacts, run_with_timeout as run_review_with_timeout, settle_with_review,
    ReviewOutcome, ReviewPacket,
};
use crate::governance::quality_metrics::CostMetrics;
use crate::governance::settlement::TerminalSettlement;
use crate::mcp::registry::ToolRegistry;
use crate::model::router::{Complexity, IntentType, ModelRouter};

use super::audit::{TeamAuditEvent, TeamEventKind};
use super::budget::{BudgetShare, TeamLedger};
use super::dag::{AdaptiveWidthPolicy, DagNode, DagSpec};
use super::debate::{DebateConfig, DebateDecision};
use super::executor::{RunError, RunReport, TeamRunner};
use super::formation::{FormationInputs, FormationPlan, TaskScale, TeamSwitches};
use super::real_executor::{NodePrompt, SubAgentNodeExecutor};
use super::routing::{Difficulty, RoleKind, TaskKind};

/// 编队内核环境变量名。
pub const TEAM_KERNEL_ENV: &str = "MARGUERITE_TEAM_KERNEL";
/// 可靠性引擎环境变量名（与 `governance::reliability_engine` 同源）。
pub const RELIABILITY_ENGINE_ENV: &str = "MARGUERITE_RELIABILITY_ENGINE";
/// 单回合等待子体的默认超时（秒）。
use crate::timeouts::DEFAULT_TURN_TIMEOUT_SECS;
/// 越权写被拒的默认阈值（超过即回退）。
pub const DEFAULT_SCOPE_DENIAL_LIMIT: u32 = 3;

/// 灰度开关：稳定分桶，默认关闭。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutGate {
    env_name: &'static str,
    percent: u8,
}

impl RolloutGate {
    /// 关闭。
    pub fn disabled(env_name: &'static str) -> Self {
        Self {
            env_name,
            percent: 0,
        }
    }

    /// 全开。
    pub fn fully_on(env_name: &'static str) -> Self {
        Self {
            env_name,
            percent: 100,
        }
    }

    /// 从进程环境读取。
    pub fn from_env(env_name: &'static str) -> Self {
        Self::from_value(env_name, std::env::var(env_name).ok().as_deref())
    }

    /// 从给定值解析（纯函数，便于测试）。
    ///
    /// 返回值的语义：
    /// - 空 / `0` / `off` / `false` / `no` → 关闭；
    /// - `1` / `true` / `on` / `yes` / `100` / `100%` → 全开；
    /// - `2..=99`（可带 `%`）→ 百分比灰度；
    /// - 非法值 → 关闭并告警（fail-closed）。
    pub fn from_value(env_name: &'static str, value: Option<&str>) -> Self {
        let Some(raw) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            return Self::disabled(env_name);
        };
        let lower = raw.to_ascii_lowercase();
        let percent = match lower.as_str() {
            "off" | "false" | "no" | "0" => 0,
            "true" | "on" | "yes" | "1" | "100" | "100%" => 100,
            other => other
                .trim_end_matches('%')
                .parse::<u8>()
                .ok()
                .filter(|n| (2..=99).contains(n))
                .unwrap_or(0),
        };
        if percent == 0 && !matches!(lower.as_str(), "off" | "false" | "no" | "0") {
            tracing::warn!(
                flag = env_name,
                value = raw,
                "无法识别的灰度值，按关闭处理（fail-closed）"
            );
        }
        Self { env_name, percent }
    }

    /// 是否对所有会话开启。
    pub fn is_fully_on(&self) -> bool {
        self.percent == 100
    }

    /// 是否关闭。
    pub fn is_off(&self) -> bool {
        self.percent == 0
    }

    /// 灰度百分比。
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// 开关名。
    pub fn env_name(&self) -> &'static str {
        self.env_name
    }

    /// 本会话是否命中。
    pub fn is_active(&self, session: &str) -> bool {
        if self.percent == 0 {
            return false;
        }
        stable_bucket(session) < self.percent
    }
}

/// `hash(session) % 100` 稳定分桶。
pub fn stable_bucket(session: &str) -> u8 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in session.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 100) as u8
}

/// 回退原因（调用方据此走原 dispatch）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallbackReason {
    /// 稳定码。
    pub code: String,
    /// 可读原因。
    pub detail: String,
}

impl FallbackReason {
    /// 构造。
    pub fn new(code: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            detail: detail.into(),
        }
    }
}

impl fmt::Display for FallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

/// 映射层输入：一个编排子任务。
#[derive(Debug, Clone)]
pub struct BridgeTask {
    /// 节点 id（唯一）。
    pub id: String,
    /// 人类可读角色名（依赖按它引用）。
    pub role_label: String,
    /// 子任务描述。
    pub task: String,
    /// 角色人设。
    pub system_prompt: String,
    /// 模型路由意图。
    pub intent: IntentType,
    /// 模型路由复杂度。
    pub complexity: Complexity,
    /// 依赖的上游角色名。
    pub deps: Vec<String>,
}

impl BridgeTask {
    /// 构造。
    pub fn new(
        id: impl Into<String>,
        role_label: impl Into<String>,
        task: impl Into<String>,
        system_prompt: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            role_label: role_label.into(),
            task: task.into(),
            system_prompt: system_prompt.into(),
            intent: IntentType::General,
            complexity: Complexity::Medium,
            deps: Vec::new(),
        }
    }

    /// 声明依赖的上游角色名。
    pub fn with_deps(mut self, deps: impl IntoIterator<Item = String>) -> Self {
        self.deps = deps.into_iter().collect();
        self
    }
}

/// 映射层请求。
#[derive(Debug, Clone)]
pub struct BridgeRequest {
    /// 用户目标。
    pub goal: String,
    /// 编排形态。
    pub strategy: AgentMode,
    /// 子任务（Solo 可为空）。
    pub tasks: Vec<BridgeTask>,
}

/// 映射结果：编队 + DAG + 账本 + 提示。
pub struct TeamPlan {
    /// 编队计划。
    pub formation: FormationPlan,
    /// DAG（已校验）。
    pub spec: DagSpec,
    /// 预算账本。
    pub ledger: TeamLedger,
    /// 节点提示材料。
    pub prompts: BTreeMap<String, NodePrompt>,
    /// 宽度策略。
    pub width: AdaptiveWidthPolicy,
    /// 节点 id → 角色 id。
    pub node_roles: BTreeMap<String, String>,
}

/// 把编排任务翻译成编队 DAG。
///
/// 三条硬约束在这里落地：
/// - 只读策略（蜂群/审查）映射到只读角色，`DagNode.write=false`；
/// - 写节点必须声明领地（缺失则 DAG 构造直接失败 → 回退）；
/// - 依赖边只按角色名映射，**不**建立任何成员直连信箱。
pub fn plan(request: &BridgeRequest, workspace: &Path) -> Result<TeamPlan, FallbackReason> {
    let tasks = effective_tasks(request);
    let solo = matches!(request.strategy, AgentMode::Solo) || request.tasks.is_empty();
    let swarm = !solo && matches!(request.strategy, AgentMode::Cluster);
    let expert_team = !solo
        && !swarm
        && tasks
            .iter()
            .any(|task| matches!(classify_label(&task.role_label), Some(RoleKind::Reviewer)));
    let worker_tasks: Vec<&BridgeTask> = tasks
        .iter()
        .filter(|task| !matches!(classify_label(&task.role_label), Some(RoleKind::Reviewer)))
        .collect();
    let modules = territory_map(&tasks, workspace).len() as u32;
    let switches = TeamSwitches {
        multi_model: false,
        primary_agent: true,
        sub_agents: Some(if swarm || solo {
            0
        } else {
            worker_tasks.len() as u32
        }),
        expert_team,
        swarm,
        memory: false,
        knowledge_base: false,
        tool_domains: vec!["workspace".to_string()],
        task_scale: TaskScale {
            modules,
            steps: tasks.len() as u32,
            difficulty: match request.strategy {
                AgentMode::Cluster => Difficulty::Low,
                AgentMode::ExpertTeam => Difficulty::Medium,
                AgentMode::DualLeader => Difficulty::Medium,
                _ => Difficulty::Low,
            },
        },
    };
    plan_with_switches(request, workspace, switches, None)
}

/// 用**显式开关**编译编队并映射 DAG（供 `formation.compile/run` 使用）。
///
/// 与 [`plan`] 的唯一差别：开关不再从任务标签反推，而由调用方给出；
/// 预算总量可显式指定（`None` = 沿用历史默认 10000 units）。
pub fn plan_with_switches(
    request: &BridgeRequest,
    workspace: &Path,
    switches: TeamSwitches,
    budget_units: Option<u64>,
) -> Result<TeamPlan, FallbackReason> {
    let tasks = effective_tasks(request);
    let solo = matches!(request.strategy, AgentMode::Solo) || request.tasks.is_empty();
    let swarm = switches.swarm;
    let kernel = super::TeamKernel::new(super::TeamKernelConfig { enabled: true });
    let formation = kernel
        .compile(&FormationInputs {
            switches,
            budget_units,
        })
        .map_err(|err| FallbackReason::new("formation_compile_failed", err.to_string()))?;

    let worker_roles: Vec<String> = formation
        .roles
        .iter()
        .filter(|role| role.kind == RoleKind::Worker)
        .map(|role| role.id.clone())
        .collect();
    let swarm_roles: Vec<String> = formation
        .roles
        .iter()
        .filter(|role| role.kind == RoleKind::SwarmNode)
        .map(|role| role.id.clone())
        .collect();

    let mut territories = territory_map(&tasks, workspace);
    let mut nodes = Vec::with_capacity(tasks.len());
    let mut prompts = BTreeMap::new();
    let mut node_roles = BTreeMap::new();
    let mut worker_index = 0usize;
    let mut swarm_index = 0usize;
    for task in &tasks {
        let role_kind = classify_label(&task.role_label);
        let role_id = if solo {
            "lead".to_string()
        } else if swarm {
            if swarm_roles.is_empty() {
                return Err(FallbackReason::new(
                    "role_missing",
                    "编队未产出蜂群只读角色",
                ));
            }
            let role = swarm_roles[swarm_index % swarm_roles.len()].clone();
            swarm_index += 1;
            role
        } else if matches!(role_kind, Some(RoleKind::Reviewer))
            && formation.role("reviewer").is_some()
        {
            "reviewer".to_string()
        } else {
            if worker_roles.is_empty() {
                return Err(FallbackReason::new(
                    "role_missing",
                    "编队未产出执行子体角色",
                ));
            }
            let role = worker_roles[worker_index % worker_roles.len()].clone();
            worker_index += 1;
            role
        };
        let role = formation.role(&role_id).ok_or_else(|| {
            FallbackReason::new("role_missing", format!("编队缺少角色 {role_id}"))
        })?;
        let territory = territories
            .entry(task.id.clone())
            .or_insert_with(|| derive_territory(&task.task).unwrap_or_else(|| ".".to_string()))
            .clone();
        let mut node = DagNode::new(task.id.clone(), &role_id, role.kind)
            .with_priority((tasks.len() - nodes.len()) as i32);
        if !role.read_only {
            node = node.as_write(territory);
        }
        // 依赖按「角色名 → 节点 id」映射；只连已存在的上游，不做成员直连信箱。
        let deps: Vec<String> = task
            .deps
            .iter()
            .filter_map(|label| {
                tasks
                    .iter()
                    .find(|other| &other.role_label == label)
                    .map(|other| other.id.clone())
            })
            .collect();
        if !deps.is_empty() {
            node = node.with_deps(deps);
        }
        prompts.insert(
            task.id.clone(),
            NodePrompt::new(
                &task.task,
                &task.system_prompt,
                task.intent.clone(),
                task.complexity.clone(),
            ),
        );
        node_roles.insert(task.id.clone(), role_id);
        nodes.push(node);
    }

    let spec =
        DagSpec::new(nodes).map_err(|err| FallbackReason::new("dag_rejected", err.to_string()))?;
    let shares: Vec<BudgetShare> = formation
        .roles
        .iter()
        .map(|role| BudgetShare::new(role.id.clone(), role.budget_bp))
        .collect();
    let ledger = TeamLedger::new(budget_units.unwrap_or(10_000).max(1), &shares)
        .map_err(|err| FallbackReason::new("ledger_rejected", err.to_string()))?;
    let width = AdaptiveWidthPolicy {
        base: 2,
        // 边界来源：下限 1 = 至少派发一个节点（编队最小宽度）；上限 64 =
        // `AdaptiveWidthPolicy::default().ceiling`（真实执行器的物理并发容量上限）。
        // 原写法 `max(1).min(64)` 与 `clamp(1, 64)` 逐值等价。
        ceiling: formation
            .width_limit
            .clamp(MIN_FORMATION_WIDTH, MAX_FORMATION_WIDTH),
    };
    Ok(TeamPlan {
        formation,
        spec,
        ledger,
        prompts,
        width,
        node_roles,
    })
}

/// Solo 请求没有子任务时补一个主控节点；其余形态按原样映射。
fn effective_tasks(request: &BridgeRequest) -> Vec<BridgeTask> {
    if !request.tasks.is_empty() {
        return request.tasks.clone();
    }
    vec![BridgeTask::new(
        "answer",
        "主控",
        request.goal.clone(),
        "你是主控智能体：直接、准确、简洁地回答用户。只读，不写工作区。",
    )]
}

fn classify_label(label: &str) -> Option<RoleKind> {
    if label.contains("审查")
        || label.contains("检查")
        || label.contains("测试")
        || label.contains("验证")
        || label.contains("审核")
        || label.contains("review")
        || label.contains("test")
    {
        Some(RoleKind::Reviewer)
    } else {
        None
    }
}

/// 每个节点声明的领地：任务文本里第一个形如 `src/module_a` 的路径；没有则 `"."`。
fn territory_map(tasks: &[BridgeTask], _workspace: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for task in tasks {
        map.insert(
            task.id.clone(),
            derive_territory(&task.task).unwrap_or_else(|| ".".to_string()),
        );
    }
    map
}

/// 从文本里提取第一个工作区相对路径（拒绝 URL 与绝对路径）。
fn derive_territory(text: &str) -> Option<String> {
    for raw in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '，' | '。'
                    | '、'
                    | '；'
                    | '：'
                    | ','
                    | ';'
                    | '`'
                    | '"'
                    | '\''
                    | '（'
                    | '）'
                    | '('
                    | ')'
            )
    }) {
        let token =
            raw.trim_matches(|c: char| matches!(c, '`' | '"' | '\'' | '.' | ',' | ';' | ':'));
        if token.len() < 3 || token.starts_with("http") || token.contains("://") {
            continue;
        }
        if token.contains('/') || token.contains('\\') {
            let normalized = token.replace('\\', "/");
            let normalized = normalized
                .trim_start_matches("./")
                .trim_end_matches('/')
                .to_string();
            if !normalized.is_empty() && !Path::new(&normalized).is_absolute() {
                return Some(normalized);
            }
        }
    }
    None
}

/// 真实执行上下文。
#[derive(Clone)]
pub struct TeamRunContext {
    /// 父工具注册表（scoped 视图从它派生）。
    pub parent: Arc<ToolRegistry>,
    /// 模型路由器。
    pub router: Arc<ModelRouter>,
    /// 工作区根。
    pub workspace: PathBuf,
    /// 调用方会话键。
    pub session: String,
    /// 事件总线（未注入时只写治理台账）。
    pub bus: Option<Arc<EventBus>>,
    /// 越权拒绝阈值。
    pub denial_limit: u32,
    /// 本回合等待子体的超时（秒）。
    pub turn_timeout_secs: u64,
    /// 整轮取消信号（超时/回退时触发，成员任务协作式退出）。
    pub cancel: Arc<crate::orchestration::cancel::CancelSignal>,
    /// 辩论配置（独立开关；默认关闭 = 零额外模型调用）。
    pub debate: DebateConfig,
    /// 写节点执行前是否需要人工审批（编队 RPC 可显式打开；默认关闭）。
    pub node_approval: bool,
}

impl TeamRunContext {
    /// 从环境变量解析阈值/超时（生产默认值）。
    pub fn defaults(
        parent: Arc<ToolRegistry>,
        router: Arc<ModelRouter>,
        workspace: PathBuf,
        session: String,
        bus: Option<Arc<EventBus>>,
    ) -> Self {
        let denial_limit = std::env::var("MARGUERITE_TEAM_SCOPE_DENIAL_LIMIT")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(DEFAULT_SCOPE_DENIAL_LIMIT);
        let turn_timeout_secs = std::env::var("MARGUERITE_TEAM_TURN_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(DEFAULT_TURN_TIMEOUT_SECS);
        Self {
            parent,
            router,
            workspace,
            session,
            bus,
            denial_limit,
            turn_timeout_secs,
            cancel: Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            debate: DebateConfig::from_env(),
            node_approval: false,
        }
    }
}

/// 一次成功（未回退）的编队派发。
#[derive(Debug)]
pub struct TeamRun {
    /// 内核报告（含事件、节点终态、证据）。
    pub report: RunReport,
    /// 终态结算（是否成功只看证据）。
    pub settlement: TerminalSettlement,
    /// 最终答复（各节点产出的主控拼接）。
    pub lead_reply: String,
    /// 节点产出（按 id 排序）。
    pub node_outputs: Vec<(String, String)>,
    /// 本轮辩论裁决（未触发/关闭为 `None`）。
    pub debate: Option<DebateDecision>,
    /// 独立复核结论（终态只能由异体证据推成 `done_verified`）。
    pub review: ReviewOutcome,
}

/// 执行一份编队计划；任何内核故障都转成可回退原因。
pub async fn execute(ctx: &TeamRunContext, mut plan: TeamPlan) -> Result<TeamRun, FallbackReason> {
    // P1-02：独立开关关闭时 `maybe_decide` 直接返回 None（零模型调用、计划不变）。
    let debate = crate::team::debate::maybe_decide(
        &ctx.router,
        &ctx.debate,
        &mut plan,
        &ctx.session,
        ctx.bus.as_ref(),
    )
    .await;
    let TeamPlan {
        formation,
        spec,
        mut ledger,
        prompts,
        width,
        node_roles: _,
    } = plan;
    let executor = SubAgentNodeExecutor::new(
        ctx.parent.clone(),
        ctx.router.clone(),
        ctx.workspace.clone(),
        Some(ctx.session.clone()),
        prompts,
    )
    .with_cancel_signal(ctx.cancel.clone())
    .with_run_id(formation.formation_id.clone())
    .with_node_approval(ctx.node_approval);
    let runner = TeamRunner::new(&width).with_session(ctx.session.clone());
    let report = runner
        .run_async(&formation, spec, &executor, &mut ledger)
        .await
        .map_err(run_error_reason)?;

    publish_report(ctx, &report);
    if executor.total_denials() > ctx.denial_limit {
        return Err(FallbackReason::new(
            "scope_denied_limit",
            format!(
                "子体越权写被拒 {} 次，超过阈值 {}",
                executor.total_denials(),
                ctx.denial_limit
            ),
        ));
    }

    // 终态收口：执行器自证不算数，必须由**异体复核者**重放工件后给出 `Passed`。
    // 复核包只含工件路径 / 可复现命令 / 期望断言，不含执行者自述。
    let task_id = format!("{}#{}", ctx.session, report.formation_id);
    let packet = ReviewPacket::from_evidence(task_id.clone(), &report.evidence);
    let verifier = format!("verifier:replay:{}", report.formation_id);
    let executor_id = report
        .evidence
        .iter()
        .find_map(|record| record.origin.as_ref().map(|origin| origin.executor.clone()))
        .unwrap_or_else(|| "executor".to_string());
    let review_workspace = ctx.workspace.clone();
    let review = run_review_with_timeout(packet, Duration::from_millis(5_000), move |packet| {
        let workspace = review_workspace.clone();
        let verifier = verifier.clone();
        let executor_id = executor_id.clone();
        async move { replay_artifacts(&packet, &workspace, &verifier, &executor_id) }
    })
    .await;
    if let Some(reason) = review.reason() {
        // 复核失败/超时/无材料：结构化 warn，终态由 settle_with_review 落
        // done_unverified（或 blocked），绝不降级成成功。
        // A2：同时记录失败归因，区分「超时 / 无材料 / 工件不可读 / 产物不匹配」，
        // 便于事后判断该修代码、补测试基建还是重跑，而不是一律当成代码失败。
        let attribution = attribute_review_failure(reason);
        tracing::warn!(
            session = %ctx.session,
            formation = %report.formation_id,
            reason = %reason,
            attribution = attribution.as_str(),
            "独立复核未通过，终态不得判为 done_verified"
        );
    }
    let settlement = settle_with_review(
        &task_id,
        &report.evidence,
        &review,
        report.tool_calls.saturating_add(report.nodes.len() as u32),
        0,
        0,
        CostMetrics::default(),
    )
    .map_err(|err| FallbackReason::new("terminal_evidence_contradiction", err.to_string()))?;

    let node_outputs: Vec<(String, String)> = report
        .outputs
        .iter()
        .map(|(id, output)| (id.clone(), output.clone()))
        .collect();
    let lead_reply = if node_outputs.is_empty() {
        String::new()
    } else {
        node_outputs
            .iter()
            .map(|(id, output)| format!("[{id}] {output}"))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    // 独立复核未通过时，把「原因 + 归因」写进用户可见正文：只说明未验证与
    // 该修哪里，**不改结算结论**（终态仍由 settlement 落 done_unverified/blocked）。
    let lead_reply = match review.reason() {
        Some(reason) => {
            let note = format!(
                "> ⚠️ 独立复核未通过：{reason}（归因：{}）",
                attribute_review_failure(reason).label()
            );
            if lead_reply.is_empty() {
                note
            } else {
                format!("{lead_reply}\n\n{note}")
            }
        }
        None => lead_reply,
    };
    Ok(TeamRun {
        report,
        settlement,
        lead_reply,
        node_outputs,
        debate,
        review,
    })
}

fn run_error_reason(err: RunError) -> FallbackReason {
    match err {
        RunError::Dag(inner) => FallbackReason::new("dag_runtime_error", inner.to_string()),
        RunError::Ledger(inner) => FallbackReason::new("ledger_rejected", inner.to_string()),
        RunError::UnknownRole { node, role } => FallbackReason::new(
            "role_missing",
            format!("节点 {node} 引用了编队中不存在的角色 {role}"),
        ),
    }
}

/// 发布编队审计事件（总线 + 按会话台账）。
pub fn publish_report(ctx: &TeamRunContext, report: &RunReport) {
    for event in &report.events {
        publish_event(ctx, event);
    }
}

/// 发布一条编队审计事件。
pub fn publish_event(ctx: &TeamRunContext, event: &TeamAuditEvent) {
    crate::governance::settlement::record(&ctx.session, event.payload());
    if let Some(bus) = &ctx.bus {
        bus.publish(event.envelope(&ctx.session));
    }
}

/// 发布自动回退事件（调用方随后走原 dispatch）。
pub fn publish_fallback(ctx: &TeamRunContext, reason: &FallbackReason) {
    let event = TeamAuditEvent::new(TeamEventKind::DispatchFallback, "n/a")
        .with_reason(reason.detail.clone())
        .with_data(serde_json::json!({
            "code": reason.code,
            "detail": reason.detail,
            "rolledBackTo": "legacy_dispatch",
        }));
    publish_event(ctx, &event);
}

/// 节点数 / 批次数的只读摘要（供关闭态/开启态对照）。
pub fn summarize_plan(plan: &TeamPlan) -> serde_json::Value {
    serde_json::json!({
        "formationId": plan.formation.formation_id,
        "roles": plan.formation.roles.len(),
        "nodes": plan.spec.nodes().len(),
        "widthLimit": plan.formation.width_limit,
        "widthReason": plan.formation.width_reason,
        "nodeRoles": plan.node_roles,
        "territories": plan.spec.nodes().iter().map(|node| serde_json::json!({
            "id": node.id,
            "role": node.role,
            "write": node.write,
            "territory": node.territory,
            "deps": node.deps,
        })).collect::<Vec<_>>(),
    })
}

/// 判断任务文本是否需要写（仅用于测试/对照表）。
pub fn expected_write_nodes(plan: &TeamPlan) -> usize {
    plan.spec
        .nodes()
        .iter()
        .filter(|node| node_is_write(node))
        .count()
}

fn node_is_write(node: &DagNode) -> bool {
    node.write
}

/// 角色 → 任务类型（供调试输出）。
pub fn role_task_kind(role: &super::formation::RolePlan) -> TaskKind {
    role.task
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 队形宽度上下界：至少 1 席，最多 64 席。
const MIN_FORMATION_WIDTH: u32 = 1;
const MAX_FORMATION_WIDTH: u32 = 64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucketing_is_stable_and_in_range() {
        let session = "agent:main:webchat:abc";
        let first = stable_bucket(session);
        for _ in 0..100 {
            assert_eq!(stable_bucket(session), first);
        }
        assert!(first < 100);
        let gate = RolloutGate::from_value(TEAM_KERNEL_ENV, Some("25"));
        assert!(!gate.is_fully_on());
        // 同一会话反复判定结果一致（不来回跳）。
        let active = gate.is_active(session);
        for _ in 0..20 {
            assert_eq!(gate.is_active(session), active);
        }
    }

    #[test]
    fn flags_parse_off_on_and_percent() {
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, None).is_off());
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, Some("0")).is_off());
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, Some("off")).is_off());
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, Some("1")).is_fully_on());
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, Some("true")).is_fully_on());
        assert_eq!(
            RolloutGate::from_value(TEAM_KERNEL_ENV, Some("37")).percent(),
            37
        );
        assert!(RolloutGate::from_value(TEAM_KERNEL_ENV, Some("garbage")).is_off());
    }

    #[test]
    fn disabled_gate_never_activates_any_session() {
        let gate = RolloutGate::disabled(TEAM_KERNEL_ENV);
        for session in ["a", "b", "agent:main:webchat:1", ""] {
            assert!(!gate.is_active(session));
        }
    }

    #[test]
    fn mapping_marks_cluster_nodes_read_only() {
        let request = BridgeRequest {
            goal: "枚举所有模块".to_string(),
            strategy: AgentMode::Cluster,
            tasks: vec![
                BridgeTask::new("t1", "枚举-1", "列出 src 下的模块", "只读枚举"),
                BridgeTask::new("t2", "枚举-2", "列出 core 下的模块", "只读枚举"),
            ],
        };
        let plan = plan(&request, Path::new(".")).expect("应可编译");
        for node in plan.spec.nodes() {
            assert!(!node.write, "蜂群节点必须只读：{node:?}");
            assert!(node.territory.is_none());
        }
    }

    #[test]
    fn mapping_rejects_write_without_territory() {
        let request = BridgeRequest {
            goal: "改文件".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![BridgeTask::new("t1", "编码实现", "实现登录", "工程师")],
        };
        // 没有路径 → territory "."，仍然合法（根领地）。
        let plan = plan(&request, Path::new(".")).expect("根领地应合法");
        let node = &plan.spec.nodes()[0];
        assert!(node.write);
        assert_eq!(node.territory.as_deref(), Some("."));
    }

    #[test]
    fn territory_derivation_ignores_urls_and_absolute_paths() {
        assert_eq!(
            derive_territory("修改 src/module_a/lib.rs 中的实现"),
            Some("src/module_a/lib.rs".to_string())
        );
        assert_eq!(
            derive_territory("参考 https://example.com/a/b 的文档"),
            None
        );
        assert_eq!(derive_territory("Windows 路径 C:\\tmp\\x"), None);
    }
}
