//! 战术推演系统 · 编排内核骨架（独立模块，**默认关闭**）。
//!
//! # 边界
//!
//! 本模块不新增第三方依赖，也不改 `agent/*`。生产接线在
//! [`bridge`]：`Orchestrator::dispatch` 顶部按 `MARGUERITE_TEAM_KERNEL`
//! 的稳定分桶灰度决定是否把编排任务翻译成 [`DagSpec`] 并交给
//! [`SubAgentNodeExecutor`](real_executor::SubAgentNodeExecutor) 真实执行；
//! 关闭时**不进入任何编队代码**，原 dispatch 路径逐字节不变。
//!
//! # 六块能力
//!
//! | 能力 | 入口 | 要点 |
//! |---|---|---|
//! | 编队编译 | [`FormationPlan::compile`] | 同输入逐字节同输出；子体数/宽度由策略算，不写死 |
//! | 角色与模型路由 | [`route`] | 主控只规划/裁决/验收；子体按领地；蜂群只读 |
//! | DAG 调度 | [`DagScheduler`] | 依赖、策略宽度、领地互斥、失败隔离、可取消 |
//! | 预算账本 | [`TeamLedger`] | 份额分配、闲置返还、[`ExpansionPolicy`] 扩容挂点 |
//! | 止损检测 | [`StopLossDetector`] | 同调用重复 3 次、连续 3 轮无变化、审批被拒重试 |
//! | 审计事件 | [`TeamAuditEvent`] | 复用 `Envelope`+`EventType::Status`+`kind`，带宽度/顺序理由 |
//!
//! # 三条纪律
//!
//! 1. **没有硬墙**：并行宽度、子体数量、扩容额度都由策略根据规模、依赖形状、
//!    预算余量与「是否已有进展」推导；常量只保留可配置的安全上限，并写进理由。
//! 2. **终止只对病态循环**：止损只标记重复调用、连续无状态变化、审批被拒重试；
//!    正常的长任务由「有进展就扩容」托住，不因额度见底被误杀。
//! 3. **每个决策都有理由**：编队、派发、预算、裁决都产出结构化审计事件；
//!    宽度决策的理由原样写进 `team.dispatch.decided`，可事后复盘。
//!
//! # 接线边界（诚实声明）
//!
//! - 真实执行由 [`real_executor::SubAgentNodeExecutor`] 实现 [`AsyncNodeExecutor`]：
//!   同步 [`NodeExecutor`] 在 tokio 上下文里 `block_on` 会卡死 runtime，故真实路径
//!   用异步 trait；离线/干跑仍用 [`FakeExecutor`] 走同步 [`TeamRunner::run`]。
//! - 撤销/回退由 [`bridge`] 负责：编译失败、DAG 被拒、越权超阈值、回合超时、
//!   终态与证据矛盾都会返回 [`bridge::FallbackReason`]，调用方走原 dispatch。
//! - 扩容挂点已暴露，但 `TeamRunner` 不自动调用扩容策略；是否扩容由上层编排器
//!   决定（A1 的预算实现接入 [`ExpansionPolicy`] 即可）。

pub mod audit;
pub mod bridge;
pub mod budget;
pub mod dag;
pub mod debate;
pub mod executor;
pub mod formation;
pub mod group;
pub mod isolation;
pub mod real_executor;
pub mod role_match;
pub mod routing;
pub mod stop;

pub use audit::{BusSink, TeamAuditEvent, TeamEventKind, TeamEventSink};
pub use bridge::{
    execute as execute_team, plan as plan_team, publish_fallback, BridgeRequest, BridgeTask,
    FallbackReason, RolloutGate, TeamPlan, TeamRun, TeamRunContext, RELIABILITY_ENGINE_ENV,
    TEAM_KERNEL_ENV,
};
pub use budget::{
    AdaptiveExpansionPolicy, BudgetShare, ExpansionGrant, ExpansionPolicy, ExpansionRequest,
    LedgerError, LedgerSnapshot, RoleBalance, TeamLedger,
};
pub use dag::{
    AdaptiveWidthPolicy, DagError, DagNode, DagScheduler, DagSpec, DeferredNode, DispatchDecision,
    NodeOutcome, NodeSnapshot, NodeState, WidthDecision, WidthInput, WidthPolicy,
};
pub use debate::{
    maybe_decide, DebateCandidate, DebateConfig, DebateDecision, DebateParticipant, DebateSetup,
    DebateTokens, DebateTrigger, TEAM_DEBATE_ENV,
};
pub use executor::{
    AsyncNodeExecutor, BatchRecord, BudgetRelease, FakeExecutor, NodeExecution, NodeExecutor,
    RunError, RunReport, TeamRunner, Verdict,
};
pub use formation::{
    AdaptiveFormationPolicy, FormationError, FormationInputs, FormationPlan, FormationPolicy,
    MemoryScope, RolePlan, TaskScale, TeamSwitches, WidthPlan,
};
pub use group::{
    estimate_tokens, validate_heterogeneity, DeterministicChecks, GroupError, GroupExit,
    GroupLimits, GroupRole, GroupRoleKind, GroupSession, GroupSnapshot, Handoff, TurnGrant,
    TurnOutcome, TurnRecord, TurnReport, VerifierAdmission, DEFAULT_MAX_TASK_TOKENS,
    HARD_MAX_AGENT_TURNS, HARD_MAX_CONSECUTIVE_SPEAKS, HARD_MAX_GROUP_TURNS,
    HARD_MAX_HANDOFF_TOKENS, HARD_MAX_MEMBERS, HARD_MAX_NO_NEW_EVIDENCE,
    HARD_MAX_VERIFIER_RATIO_BP,
};
pub use isolation::{policy_for, territory_root, tools_for_domains};
pub use real_executor::{NodePrompt, SubAgentNodeExecutor};
pub use role_match::{
    default_catalog, tokenize, LlmVerdict, MatchLevel, MatchOutcome, MatchReport,
    RoleMatchVerifier, RoleMatcher, RoleScore, RoleSpec, DEFAULT_CONFIDENCE_THRESHOLD_BP,
    LLM_VERIFY_MAX_CALLS, LLM_VERIFY_MAX_TOKENS,
};
pub use routing::{route, Difficulty, ModelTier, RoleKind, RouteDecision, RouteError, TaskKind};
pub use stop::{StopCode, StopLossDetector, StopSignal, DEFAULT_IDLE_LIMIT, DEFAULT_REPEAT_LIMIT};

use serde::{Deserialize, Serialize};

/// 战术推演内核开关。默认关闭。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TeamKernelConfig {
    /// 是否启用本内核。默认 `false`；只有显式打开才会编译编队。
    pub enabled: bool,
}

impl TeamKernelConfig {
    /// 从环境变量读取（`MARGUERITE_TEAM_KERNEL=1/true/on/yes` 视为开启）。
    pub fn from_env() -> Self {
        let enabled = std::env::var("MARGUERITE_TEAM_KERNEL")
            .ok()
            .map(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "on" | "yes"
                )
            })
            .unwrap_or(false);
        Self { enabled }
    }
}

/// 内核门面：把「默认关闭」和「编队编译」收在一个入口。
#[derive(Debug, Clone, Default)]
pub struct TeamKernel {
    config: TeamKernelConfig,
}

impl TeamKernel {
    /// 用给定开关构造。
    pub fn new(config: TeamKernelConfig) -> Self {
        Self { config }
    }

    /// 当前开关。
    pub fn config(&self) -> &TeamKernelConfig {
        &self.config
    }

    /// 编译编队；未启用时返回 [`FormationError::Disabled`]，不做任何副作用。
    pub fn compile(&self, inputs: &FormationInputs) -> Result<FormationPlan, FormationError> {
        if !self.config.enabled {
            return Err(FormationError::Disabled);
        }
        FormationPlan::compile(inputs, &AdaptiveFormationPolicy::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_and_inert() {
        let kernel = TeamKernel::default();
        assert!(!kernel.config().enabled);
        let inputs = FormationInputs::new(TeamSwitches::default());
        assert_eq!(kernel.compile(&inputs), Err(FormationError::Disabled));
    }

    #[test]
    fn enabled_kernel_compiles_the_default_solo_formation() {
        let kernel = TeamKernel::new(TeamKernelConfig { enabled: true });
        let plan = kernel
            .compile(&FormationInputs::new(TeamSwitches {
                sub_agents: Some(0),
                ..Default::default()
            }))
            .expect("启用后可编译");
        assert_eq!(plan.roles.len(), 1);
        assert_eq!(
            plan.role("lead").map(|role| role.kind),
            Some(RoleKind::Lead)
        );
    }
}
