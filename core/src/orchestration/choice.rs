//! Bloom 入口的编排形态选择（纯规则，零 LLM，单一事实源）。
//!
//! 历史缺陷：判定顺序曾经写在 `dispatch_bloom` 的注释里、分派写成两个独立的 `if`，
//! 一处漏改就会出现「蜂群永远不可达」的死分支（`analysis.strategy` 先被改写成
//! `DualLeader`，`match Cluster | ExpertTeam` 永不命中）。本模块把**顺序**本身
//! 变成可执行、可断言的代码，调用点只负责按结果分派。
//!
//! 判定顺序是承重的，不是笔误：
//!
//! 1. **目标型实现任务**（`goal_task`，关键词见 `Orchestrator::is_bloom_goal_task`）
//!    → [`BloomForm::AutoLoop`]：执行 → QA → 自动修复。
//! 2. **分析形态为 [`AgentMode::Cluster`] / [`AgentMode::ExpertTeam`]，且成本闸放行**
//!    → [`BloomForm::Swarm`]：FlashSwarm 扇出分片 + ProExpert 专家团队，双领队并行。
//! 3. **其余** → [`BloomForm::Deep`]：Captain + Copilot 双模型并行，再按 complexity 路由。
//!
//! 为什么 auto 在 swarm 之前：「实现登录并写测试」这类聚焦实现任务同时命中目标动词
//! 与 ExpertTeam（代码 + 测试两角色），两者本就冲突。若让扇出先命中，聚焦实现会被
//! 改道去多成员扇出——更贵、更难收敛；而扇出信号（批量 / 枚举）恰恰不是目标型任务的
//! 形态。故取「强目标信号优先」，扇出只在非目标型任务上生效。
//!
//! 蜂群在 Bloom 下的可达性 = **形态 + 成本闸**：`DeepParallel` 的形态偏置是下界
//! （`DualLeader` 地板，不压 `Cluster`/`ExpertTeam`），所以扇出形态能原样到达这里；
//! 但到了这里还要过 [`swarm_gate_blocker`]——角色数不足或会话预算吃紧就退双领队，
//! 避免一句普通任务就开出四个成员。`OmniSpectrum`（OmniTranscend）把形态抬到顶，
//! 蜂群在其中始终可达。

use crate::domain::AgentMode;
use crate::gateway::mode_route::ModeRoute;
use crate::model::tier::BudgetState;

/// 蜂群要求的最小专精角色数。
///
/// 与 `plan()` 里「角色数 ≥ 2 才判 `ExpertTeam`」用的是**同一个**阈值（那里引用本常量），
/// 否则会出现「决策层刚判成专家团队、成本闸却说角色不够」的自相矛盾。
pub const MIN_SWARM_ROLES: usize = 2;

/// 蜂群成本闸的输入。全部由调用方从**既有**设施求得，本模块不新造阈值/预算体系。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwarmGate {
    /// `detect_roles` 命中的专精角色数。
    pub roles: usize,
    /// 估算成员数（分片 + 子专家，均按既有上限截断；与实派共用同一份计数）。
    pub estimated_members: usize,
    /// 既有会话预算的剩余比例（`usage::tightest_budget_snapshot().remaining_ratio`）；
    /// `None` = 未配预算 → 不熔断。
    pub budget_remaining: Option<f64>,
}

/// 成本闸判定：`None` = 放行；`Some(code)` = 拦截理由（同时用于播报，杜绝静默降级）。
///
/// 理由码：
/// - `"roles_below_threshold"`：角色数不足 [`MIN_SWARM_ROLES`]；
/// - `"cost_above_cap"`：既有会话预算已非 `Healthy`（复用 [`BudgetState`] 的 0.20/0.08 阈值）。
pub fn swarm_gate_blocker(gate: &SwarmGate) -> Option<&'static str> {
    if gate.roles < MIN_SWARM_ROLES {
        return Some("roles_below_threshold");
    }
    if let Some(remaining) = gate.budget_remaining {
        if !matches!(BudgetState::for_ratio(remaining), BudgetState::Healthy) {
            return Some("cost_above_cap");
        }
    }
    None
}

/// Bloom 入口可选的三种执行形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BloomForm {
    /// 自主闭环：执行 → QA 判定 → 自动修复。
    AutoLoop,
    /// 双领队蜂群：FlashSwarm 分片 + ProExpert 专家团队。
    Swarm,
    /// 双模型深度并行（Captain + Copilot），后续按复杂度路由。
    Deep,
}

/// 形态选择：目标信号 > 扇出信号（过成本闸）> 深度并行。
///
/// `goal_task` 由调用方用 [`Orchestrator::is_bloom_goal_task`] 求得（本函数不重复实现
/// 关键词表，避免两处漂移）；`analyzed` 必须是**分析结果 + 模式下界偏置之后**的形态，
/// 不是被改写成叙述口径的 `DualLeader` —— 否则第 2 条永不命中。
///
/// 成本闸只作用于 [`ModeRoute::DeepParallel`]（Bloom）：Bloom 是默认档，形态下界抬升
/// 之后扇出任务会自动进入蜂群，必须有人替用户把住成本。`OmniSpectrum`（OmniTranscend）
/// 是用户显式选择的「全谱」档，蜂群是它自述的能力，成本由这次显式选择承担，故保持无条件可达。
///
/// [`Orchestrator::is_bloom_goal_task`]: super::Orchestrator::is_bloom_goal_task
pub fn bloom_form(
    goal_task: bool,
    analyzed: AgentMode,
    route: ModeRoute,
    gate: SwarmGate,
) -> BloomForm {
    if goal_task {
        return BloomForm::AutoLoop;
    }
    let swarm_open = match route {
        ModeRoute::OmniSpectrum => true,
        _ => swarm_gate_blocker(&gate).is_none(),
    };
    match analyzed {
        AgentMode::Cluster | AgentMode::ExpertTeam if swarm_open => BloomForm::Swarm,
        // Solo / DualLeader / Pipeline 不扇出：交付流水线（Pipeline）的契约 DAG 由
        // 共享执行体按 complexity 路由跑，不能被当成蜂群扇出。
        _ => BloomForm::Deep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 成本闸放行：角色够、预算充足。
    fn open_gate() -> SwarmGate {
        SwarmGate {
            roles: 3,
            estimated_members: 6,
            budget_remaining: Some(0.9),
        }
    }

    /// 反例样本钉死顺序：「实现登录并写测试」确实同时是目标型与 ExpertTeam。
    /// 任何把扇出调回优先的改动都会让这条变红。
    #[test]
    fn goal_task_beats_every_swarm_eligible_form() {
        for analyzed in [
            AgentMode::ExpertTeam,
            AgentMode::Cluster,
            AgentMode::DualLeader,
            AgentMode::Solo,
            AgentMode::Pipeline,
        ] {
            assert_eq!(
                bloom_form(true, analyzed, ModeRoute::DeepParallel, open_gate()),
                BloomForm::AutoLoop,
                "目标型任务不得被 {analyzed:?} 改道去扇出或深并行"
            );
        }
    }

    /// 复杂扇出任务在 Bloom 下**真的**能走到蜂群（用户要求的第一条用例）。
    #[test]
    fn complex_fanout_reaches_swarm_under_bloom() {
        for analyzed in [AgentMode::Cluster, AgentMode::ExpertTeam] {
            let gate = SwarmGate {
                roles: 2,
                estimated_members: 4,
                budget_remaining: Some(0.75),
            };
            assert_eq!(
                bloom_form(false, analyzed, ModeRoute::DeepParallel, gate),
                BloomForm::Swarm,
                "{analyzed:?} + 成本闸放行 必须走到蜂群"
            );
        }
    }

    /// 简单任务仍然走双领队（用户要求的第二条用例；只有第一条等于「一有任务就开蜂群」）。
    #[test]
    fn simple_task_stays_dual_leader() {
        for analyzed in [AgentMode::Solo, AgentMode::DualLeader, AgentMode::Pipeline] {
            assert_eq!(
                bloom_form(false, analyzed, ModeRoute::DeepParallel, open_gate()),
                BloomForm::Deep,
                "{analyzed:?} 不是扇出形态，应保持深并行（双领队）"
            );
        }
        assert_eq!(
            swarm_gate_blocker(&SwarmGate {
                roles: 1,
                estimated_members: 1,
                budget_remaining: None,
            }),
            Some("roles_below_threshold"),
            "单角色任务连闸都不该过"
        );
    }

    /// 角色够、预算吃紧 → 退双领队（成本上限复用既有 BudgetState 阈值）。
    #[test]
    fn role_breadth_alone_is_not_enough_with_tight_budget() {
        let gate = SwarmGate {
            roles: 3,
            estimated_members: 6,
            budget_remaining: Some(0.12),
        };
        assert_eq!(swarm_gate_blocker(&gate), Some("cost_above_cap"));
        assert_eq!(
            bloom_form(false, AgentMode::Cluster, ModeRoute::DeepParallel, gate),
            BloomForm::Deep
        );
    }

    /// 扇出但角色不够 → 退双领队，且理由码说清是角色而不是预算。
    #[test]
    fn fanout_without_role_breadth_stays_deep() {
        let gate = SwarmGate {
            roles: 1,
            estimated_members: 3,
            budget_remaining: Some(0.9),
        };
        assert_eq!(
            swarm_gate_blocker(&gate),
            Some("roles_below_threshold"),
            "预算充足时，拦截理由必须是角色数"
        );
        assert_eq!(
            bloom_form(false, AgentMode::Cluster, ModeRoute::DeepParallel, gate),
            BloomForm::Deep
        );
    }

    /// 成本闸只对 Bloom 生效：OmniTranscend 是显式选择的全谱档，蜂群保持无条件可达
    /// （这是它既有的对外契约，不能被本轮的成本闸顺手改掉）。
    #[test]
    fn omni_spectrum_keeps_swarm_without_gate() {
        let tight = SwarmGate {
            roles: 1,
            estimated_members: 3,
            budget_remaining: Some(0.05),
        };
        assert_eq!(
            bloom_form(false, AgentMode::Cluster, ModeRoute::OmniSpectrum, tight),
            BloomForm::Swarm
        );
    }

    /// 阈值边界（角色数）：**正好**等于阈值放行，少一个就拦。
    ///
    /// 阈值是复用的 [`MIN_SWARM_ROLES`]，不是新造的数字——那就更需要把两侧钉死，
    /// 否则「2 个也拦」或「1 个也放」这类 off-by-one 会静默改掉成本语义。
    #[test]
    fn role_threshold_boundary_is_inclusive() {
        let at = SwarmGate {
            roles: MIN_SWARM_ROLES,
            estimated_members: 4,
            budget_remaining: Some(0.9),
        };
        assert_eq!(
            swarm_gate_blocker(&at),
            None,
            "角色数正好等于阈值 {} 必须放行",
            MIN_SWARM_ROLES
        );
        assert_eq!(
            bloom_form(false, AgentMode::ExpertTeam, ModeRoute::DeepParallel, at),
            BloomForm::Swarm
        );

        let below = SwarmGate {
            roles: MIN_SWARM_ROLES - 1,
            estimated_members: 4,
            budget_remaining: Some(0.9),
        };
        assert_eq!(
            swarm_gate_blocker(&below),
            Some("roles_below_threshold"),
            "少于阈值一个就必须拦"
        );
    }

    /// 阈值边界（预算）：刚好 Healthy 放行；刚掉出 Healthy 就拦。
    ///
    /// 0.20 这个数字来自 [`BudgetState::for_ratio`]（复用既有预算语义，没有新造），
    /// 本用例先断言量具本身的分界，再断言闸确实按它判定——量具坏掉或闸另起一套都会红。
    #[test]
    fn budget_healthy_boundary_blocks_only_below_it() {
        assert_eq!(
            BudgetState::for_ratio(0.20),
            BudgetState::Healthy,
            "量具前提：0.20 是 Healthy 的闭区间下边界"
        );
        let at = SwarmGate {
            roles: MIN_SWARM_ROLES,
            estimated_members: 4,
            budget_remaining: Some(0.20),
        };
        assert_eq!(swarm_gate_blocker(&at), None, "预算刚好 Healthy 必须放行");

        assert_eq!(
            BudgetState::for_ratio(0.1999),
            BudgetState::Degraded,
            "量具前提：0.1999 已掉出 Healthy"
        );
        let below = SwarmGate {
            roles: MIN_SWARM_ROLES,
            estimated_members: 4,
            budget_remaining: Some(0.1999),
        };
        assert_eq!(
            swarm_gate_blocker(&below),
            Some("cost_above_cap"),
            "预算刚掉出 Healthy 必须拦"
        );
    }

    /// 遍历全部形态：`Pipeline` 必须落在 Deep（作为反向保护，防止有人顺手把它并入 Swarm）。
    #[test]
    fn every_agent_mode_is_classified() {
        for analyzed in AgentMode::all() {
            let form = bloom_form(false, *analyzed, ModeRoute::DeepParallel, open_gate());
            let expected = match analyzed {
                AgentMode::Cluster | AgentMode::ExpertTeam => BloomForm::Swarm,
                _ => BloomForm::Deep,
            };
            assert_eq!(form, expected, "{analyzed:?} 的形态选择漂移");
        }
    }
}
