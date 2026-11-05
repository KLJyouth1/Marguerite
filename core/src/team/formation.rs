//! 编队编译器：把用户开关集合编译成一份**确定性、可序列化**的 FormationPlan。
//!
//! 设计约束（用户追加口径）：子体数量、并行宽度都不是写死的常量，而是
//! [`FormationPolicy`] 的依据「任务规模 × 难度 × 依赖形态 × 预算余量」算出来的；
//! 常量只保留一个**可配置的安全上限**（防止一次编出 200 个节点），且明确写在
//! 理由里，不伪装成产品规则。
//!
//! 同输入 ⇒ 同输出：开关先规范化（工具域排序去重），编队 id 用 FNV-1a 对规范化
//! JSON 取摘要，不依赖 `DefaultHasher`（后者每个进程种子不同，无法复现）。

use serde::{Deserialize, Serialize};

use super::routing::{route, Difficulty, ModelTier, RoleKind, TaskKind};

/// 记忆作用域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryScope {
    /// 不挂记忆。
    #[default]
    None,
    /// 只读本任务的短期记忆（子体默认）。
    Task,
    /// 可读写团队共享记忆（主控默认）。
    Shared,
}

impl MemoryScope {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryScope::None => "none",
            MemoryScope::Task => "task",
            MemoryScope::Shared => "shared",
        }
    }
}

/// 任务规模估计：编队策略的输入，不是硬编码的档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskScale {
    /// 涉及模块 / 文件数。
    pub modules: u32,
    /// 预估步骤数。
    pub steps: u32,
    /// 难度。
    pub difficulty: Difficulty,
}

/// 用户开关集合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSwitches {
    /// 多模型：是否允许不同角色用不同档位。
    pub multi_model: bool,
    /// 主智能体：本内核要求必须有主控（规划/裁决/验收的责任体）。
    pub primary_agent: bool,
    /// 子体数量；`None` = 交给策略按规模推导。
    pub sub_agents: Option<u32>,
    /// 专家团队：追加审查者。
    pub expert_team: bool,
    /// 蜂群：追加只读枚举节点。
    pub swarm: bool,
    /// 记忆。
    pub memory: bool,
    /// 知识库。
    pub knowledge_base: bool,
    /// 工具域。
    pub tool_domains: Vec<String>,
    /// 任务规模。
    pub task_scale: TaskScale,
}

impl Default for TeamSwitches {
    fn default() -> Self {
        Self {
            multi_model: false,
            primary_agent: true,
            sub_agents: None,
            expert_team: false,
            swarm: false,
            memory: false,
            knowledge_base: false,
            tool_domains: Vec::new(),
            task_scale: TaskScale::default(),
        }
    }
}

impl TeamSwitches {
    /// 规范化：工具域去空白、去空串、排序、去重。
    ///
    /// 排序保证「同一集合的不同输入顺序」得到逐字节相同的计划。
    pub fn normalized(&self) -> Self {
        let mut tool_domains: Vec<String> = self
            .tool_domains
            .iter()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .collect();
        tool_domains.sort();
        tool_domains.dedup();
        Self {
            tool_domains,
            ..self.clone()
        }
    }
}

/// 编队编译输入。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationInputs {
    /// 用户开关。
    pub switches: TeamSwitches,
    /// 可用预算（单位由调用方定义）；`None` 表示不做预算约束。
    pub budget_units: Option<u64>,
}

impl FormationInputs {
    /// 只用开关构造（不约束预算）。
    pub fn new(switches: TeamSwitches) -> Self {
        Self {
            switches,
            budget_units: None,
        }
    }

    /// 追加预算约束。
    pub fn with_budget(mut self, budget_units: u64) -> Self {
        self.budget_units = Some(budget_units);
        self
    }
}

/// 编队策略输出的宽度决策。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidthPlan {
    /// 并行宽度上限（不是固定产品常量，由本策略按规模/预算推导）。
    pub width: u32,
    /// 子体数量。
    pub workers: u32,
    /// 蜂群只读节点数量。
    pub swarm_nodes: u32,
    /// 稳定理由码。
    pub code: String,
    /// 可读理由（写进审计事件，供事后复盘）。
    pub reason: String,
}

/// 编队策略挂点。默认实现见 [`AdaptiveFormationPolicy`]。
pub trait FormationPolicy {
    /// 根据输入推导子体数量、蜂群节点数与并行宽度。
    fn decide_width(&self, inputs: &FormationInputs) -> WidthPlan;
}

/// 自适应编队策略：规模 + 难度 + 预算，全部体现在理由里。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdaptiveFormationPolicy {
    /// 规模为 0 时的基线子体数（0 = 只有主控）。
    pub base_workers: u32,
    /// 可配置安全上限（防误配导致节点爆炸，不是产品规则）。
    pub ceiling: u32,
    /// 每个并行节点预估消耗的预算单位。
    pub units_per_node: u64,
    /// 蜂群节点可配置上限。
    pub swarm_ceiling: u32,
}

impl Default for AdaptiveFormationPolicy {
    fn default() -> Self {
        Self {
            base_workers: 1,
            ceiling: 32,
            units_per_node: 250,
            swarm_ceiling: 8,
        }
    }
}

impl FormationPolicy for AdaptiveFormationPolicy {
    fn decide_width(&self, inputs: &FormationInputs) -> WidthPlan {
        let scale = inputs.switches.task_scale;
        let mut notes: Vec<String> = Vec::new();
        let mut code = "scale_derived".to_string();

        let difficulty_extra = match scale.difficulty {
            Difficulty::Low => 0,
            Difficulty::Medium => 1,
            Difficulty::High => 2,
        };
        let derived = self
            .base_workers
            .saturating_add(scale.modules)
            .saturating_add(difficulty_extra)
            .saturating_add(scale.steps / 10);

        let mut workers = match inputs.switches.sub_agents {
            Some(n) => {
                code = "explicit_sub_agents".to_string();
                notes.push(format!("显式子体数量 {n}"));
                n
            }
            None => {
                notes.push(format!(
                    "按规模推导：base {} + modules {} + difficulty {} + steps/10 {} = {}",
                    self.base_workers,
                    scale.modules,
                    difficulty_extra,
                    scale.steps / 10,
                    derived
                ));
                derived
            }
        };

        let mut swarm_nodes = if inputs.switches.swarm {
            let n = workers.max(2).min(self.swarm_ceiling);
            notes.push(format!(
                "蜂群只读节点 {n}（上限 {} 可配置）",
                self.swarm_ceiling
            ));
            n
        } else {
            0
        };

        if let Some(budget) = inputs.budget_units {
            let affordable = (budget / self.units_per_node).max(1) as u32;
            let requested = workers.saturating_add(swarm_nodes);
            if requested > affordable {
                let mut excess = requested - affordable;
                let cut_workers = workers.min(excess);
                workers -= cut_workers;
                excess -= cut_workers;
                swarm_nodes -= swarm_nodes.min(excess);
                code = "budget_limited".to_string();
                notes.push(format!(
                    "预算 {budget} / 每节点 {} ⇒ 最多 {affordable} 个并行节点，已从 {requested} 收缩",
                    self.units_per_node
                ));
            }
        }

        let mut width = workers.saturating_add(swarm_nodes).max(1);
        if width > self.ceiling {
            let mut excess = width - self.ceiling;
            let cut_workers = workers.min(excess);
            workers -= cut_workers;
            excess -= cut_workers;
            swarm_nodes -= swarm_nodes.min(excess);
            width = self.ceiling;
            code = "ceiling_clamped".to_string();
            notes.push(format!("超过可配置安全上限 {}，已收缩", self.ceiling));
        }
        width = width.max(1).min(self.ceiling.max(1));

        let reason = notes.join("；");
        WidthPlan {
            width,
            workers,
            swarm_nodes,
            code,
            reason,
        }
    }
}

/// 编队中的一个角色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RolePlan {
    /// 稳定角色 id（`lead` / `reviewer` / `worker-1` / `swarm-1`）。
    pub id: String,
    /// 角色种类。
    pub kind: RoleKind,
    /// 该角色的主任务类型。
    pub task: TaskKind,
    /// 模型档位。
    pub tier: ModelTier,
    /// 工具域。
    pub tool_domains: Vec<String>,
    /// 写领地；`None` = 只读角色。
    pub territory: Option<String>,
    /// 是否只读。
    pub read_only: bool,
    /// 记忆作用域。
    pub memory_scope: MemoryScope,
    /// 知识域。
    pub knowledge_scopes: Vec<String>,
    /// 预算份额（万分比，所有角色合计 10000）。
    pub budget_bp: u32,
    /// 档位选择理由。
    pub rationale: String,
}

/// 可序列化编队计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationPlan {
    /// 计划结构版本。
    pub schema_version: u32,
    /// 由规范化输入派生的稳定 id。
    pub formation_id: String,
    /// 规范化后的输入（供复盘逐字比对）。
    pub switches: TeamSwitches,
    /// 并行宽度上限。
    pub width_limit: u32,
    /// 宽度理由码。
    pub width_code: String,
    /// 宽度理由。
    pub width_reason: String,
    /// 角色列表（顺序稳定）。
    pub roles: Vec<RolePlan>,
    /// 编译说明（不参与调度，只供审计与复盘）。
    pub notes: Vec<String>,
}

/// 编队编译错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormationError {
    /// 功能未启用。
    #[error("战术推演内核未启用（默认关闭，需显式打开）")]
    Disabled,
    /// 没有主控。
    #[error("编队必须有主控：规划/裁决/验收不能被下放")]
    LeadRequired,
    /// 没有可执行角色。
    #[error("编队为空：至少需要一个主控或子体")]
    EmptyFormation,
    /// 路由拒绝。
    #[error("角色 {role} 的路由被拒绝：{code}")]
    Routing {
        /// 角色 id。
        role: String,
        /// 拒绝理由码。
        code: String,
    },
    /// 规范化输入序列化失败（正常不可达）。
    #[error("编队输入序列化失败：{0}")]
    Serialize(String),
}

struct RoleInit {
    id: String,
    kind: RoleKind,
    task: TaskKind,
    tool_domains: Vec<String>,
    territory: Option<String>,
    read_only: bool,
    memory_scope: MemoryScope,
    knowledge_scopes: Vec<String>,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn distribute_bp(weights: &[(String, u32)]) -> Vec<(String, u32)> {
    let total: u64 = weights.iter().map(|(_, w)| u64::from(*w)).sum();
    if total == 0 {
        let even = 10_000u32 / weights.len().max(1) as u32;
        return weights.iter().map(|(id, _)| (id.clone(), even)).collect();
    }
    let mut out: Vec<(String, u32)> = weights
        .iter()
        .map(|(id, weight)| {
            let bp = (u64::from(*weight) * 10_000 / total) as u32;
            (id.clone(), bp)
        })
        .collect();
    let assigned: u32 = out.iter().map(|(_, bp)| *bp).sum();
    if let Some(first) = out.first_mut() {
        first.1 = first.1.saturating_add(10_000u32.saturating_sub(assigned));
    }
    out
}

fn build_role(
    init: RoleInit,
    difficulty: Difficulty,
    budget_bp: u32,
) -> Result<RolePlan, FormationError> {
    let routed =
        route(init.kind, init.task, difficulty).map_err(|err| FormationError::Routing {
            role: init.id.clone(),
            code: err.to_string(),
        })?;
    Ok(RolePlan {
        id: init.id,
        kind: init.kind,
        task: init.task,
        tier: routed.tier,
        tool_domains: init.tool_domains,
        territory: init.territory,
        read_only: init.read_only,
        memory_scope: init.memory_scope,
        knowledge_scopes: init.knowledge_scopes,
        budget_bp,
        rationale: routed.reason,
    })
}

impl FormationPlan {
    /// 编译编队。默认策略见 [`AdaptiveFormationPolicy::default`]。
    pub fn compile(
        inputs: &FormationInputs,
        policy: &dyn FormationPolicy,
    ) -> Result<Self, FormationError> {
        let switches = inputs.switches.normalized();
        if !switches.primary_agent {
            return Err(FormationError::LeadRequired);
        }
        let normalized_inputs = FormationInputs {
            switches: switches.clone(),
            budget_units: inputs.budget_units,
        };
        let width = policy.decide_width(&normalized_inputs);
        let difficulty = switches.task_scale.difficulty;

        let mut seeds: Vec<(RoleInit, u32)> = Vec::new();
        let memory_scope = if switches.memory {
            MemoryScope::Shared
        } else {
            MemoryScope::None
        };
        let knowledge_scopes: Vec<String> = if switches.knowledge_base {
            switches
                .tool_domains
                .iter()
                .map(|domain| format!("kb:{domain}"))
                .collect()
        } else {
            Vec::new()
        };

        seeds.push((
            RoleInit {
                id: "lead".to_string(),
                kind: RoleKind::Lead,
                task: TaskKind::Plan,
                tool_domains: vec![
                    "plan".to_string(),
                    "verdict".to_string(),
                    "accept".to_string(),
                ],
                territory: None,
                read_only: true,
                memory_scope,
                knowledge_scopes: knowledge_scopes.clone(),
            },
            30,
        ));

        if switches.expert_team {
            seeds.push((
                RoleInit {
                    id: "reviewer".to_string(),
                    kind: RoleKind::Reviewer,
                    task: TaskKind::Review,
                    tool_domains: vec!["read".to_string(), "review".to_string()],
                    territory: None,
                    read_only: true,
                    memory_scope: if switches.memory {
                        MemoryScope::Task
                    } else {
                        MemoryScope::None
                    },
                    knowledge_scopes: knowledge_scopes.clone(),
                },
                15,
            ));
        }

        let worker_weight = 40u32
            .checked_div(width.workers)
            .map(|quotient| quotient.max(2))
            .unwrap_or(0);
        for index in 0..width.workers {
            let domain = if switches.tool_domains.is_empty() {
                "workspace".to_string()
            } else {
                switches.tool_domains[index as usize % switches.tool_domains.len()].clone()
            };
            seeds.push((
                RoleInit {
                    id: format!("worker-{}", index + 1),
                    kind: RoleKind::Worker,
                    task: TaskKind::CodeEdit,
                    tool_domains: vec![domain],
                    territory: Some(format!("slice-{}", index + 1)),
                    read_only: false,
                    memory_scope: if switches.memory {
                        MemoryScope::Task
                    } else {
                        MemoryScope::None
                    },
                    knowledge_scopes: knowledge_scopes.clone(),
                },
                worker_weight,
            ));
        }

        let swarm_weight = 15u32
            .checked_div(width.swarm_nodes)
            .map(|quotient| quotient.max(1))
            .unwrap_or(0);
        for index in 0..width.swarm_nodes {
            seeds.push((
                RoleInit {
                    id: format!("swarm-{}", index + 1),
                    kind: RoleKind::SwarmNode,
                    task: TaskKind::Enumerate,
                    tool_domains: vec!["read".to_string()],
                    territory: None,
                    read_only: true,
                    memory_scope: if switches.memory {
                        MemoryScope::Task
                    } else {
                        MemoryScope::None
                    },
                    knowledge_scopes: knowledge_scopes.clone(),
                },
                swarm_weight,
            ));
        }

        if seeds.is_empty() {
            return Err(FormationError::EmptyFormation);
        }

        let weights: Vec<(String, u32)> = seeds
            .iter()
            .map(|(seed, weight)| (seed.id.clone(), *weight))
            .collect();
        let shares = distribute_bp(&weights);
        let mut roles = Vec::with_capacity(seeds.len());
        for ((seed, _), (role_id, bp)) in seeds.into_iter().zip(shares) {
            debug_assert_eq!(seed.id, role_id);
            roles.push(build_role(seed, difficulty, bp)?);
        }

        let canonical = serde_json::to_string(&normalized_inputs)
            .map_err(|err| FormationError::Serialize(err.to_string()))?;
        let formation_id = format!("form-{:016x}", fnv1a_64(canonical.as_bytes()));

        let mut notes = vec![
            format!("宽度 {}（{}）：{}", width.width, width.code, width.reason),
            format!(
                "角色 {} 个（主控 1，子体 {}，蜂群 {}，审查者 {}）",
                roles.len(),
                width.workers,
                width.swarm_nodes,
                u32::from(switches.expert_team)
            ),
        ];
        if switches.multi_model {
            notes.push("多模型：各角色按路由档位独立选型".to_string());
        } else {
            notes.push("单模型：档位仅作规划参考，实际可回落同一模型".to_string());
        }
        if switches.memory {
            notes.push("记忆：主控共享、其余角色任务级".to_string());
        }
        if switches.knowledge_base {
            notes.push(format!(
                "知识域 {} 个（按工具域映射）",
                knowledge_scopes.len()
            ));
        }

        Ok(Self {
            schema_version: 1,
            formation_id,
            switches,
            width_limit: width.width,
            width_code: width.code,
            width_reason: width.reason,
            roles,
            notes,
        })
    }

    /// 按角色 id 取角色。
    pub fn role(&self, id: &str) -> Option<&RolePlan> {
        self.roles.iter().find(|role| role.id == id)
    }

    /// 预算份额合计（正常恒为 10000）。
    pub fn total_budget_bp(&self) -> u32 {
        self.roles.iter().map(|role| role.budget_bp).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(switches: TeamSwitches) -> FormationPlan {
        FormationPlan::compile(
            &FormationInputs::new(switches),
            &AdaptiveFormationPolicy::default(),
        )
        .expect("默认编队应可编译")
    }

    #[test]
    fn same_input_same_output_byte_for_byte() {
        let mut switches = TeamSwitches {
            multi_model: true,
            sub_agents: Some(3),
            expert_team: true,
            swarm: true,
            memory: true,
            knowledge_base: true,
            tool_domains: vec!["repo".into(), "shell".into(), "web".into()],
            ..Default::default()
        };
        switches.task_scale = TaskScale {
            modules: 4,
            steps: 30,
            difficulty: Difficulty::High,
        };
        let a = compile(switches.clone());
        let b = compile(switches);
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap(),
            "同输入必须逐字节一致"
        );
    }

    #[test]
    fn tool_domain_order_does_not_change_plan() {
        let base = TeamSwitches {
            sub_agents: Some(3),
            tool_domains: vec!["web".into(), "shell".into(), "repo".into()],
            ..Default::default()
        };
        let shuffled = TeamSwitches {
            tool_domains: vec!["repo".into(), "web".into(), "shell".into()],
            ..base.clone()
        };
        assert_eq!(compile(base), compile(shuffled));
    }

    #[test]
    fn width_grows_with_task_scale_not_with_a_fixed_constant() {
        let small = compile(TeamSwitches {
            sub_agents: None,
            task_scale: TaskScale {
                modules: 0,
                steps: 0,
                difficulty: Difficulty::Low,
            },
            ..Default::default()
        });
        let large = compile(TeamSwitches {
            sub_agents: None,
            task_scale: TaskScale {
                modules: 7,
                steps: 40,
                difficulty: Difficulty::High,
            },
            ..Default::default()
        });
        assert!(
            large.width_limit > small.width_limit,
            "规模更大的任务必须得到更宽的策略宽度：{} vs {}",
            large.width_limit,
            small.width_limit
        );
        assert!(large.width_reason.contains("modules 7"));
    }

    #[test]
    fn budget_pressure_shrinks_width_and_says_why() {
        let inputs = FormationInputs {
            switches: TeamSwitches {
                sub_agents: Some(6),
                ..Default::default()
            },
            budget_units: Some(250),
        };
        let plan =
            FormationPlan::compile(&inputs, &AdaptiveFormationPolicy::default()).expect("可编译");
        assert_eq!(plan.width_limit, 1, "一个节点预算只能开一条并行");
        assert_eq!(plan.width_code, "budget_limited");
        assert!(plan.width_reason.contains("预算 250"));
    }

    #[test]
    fn expert_team_adds_a_read_only_reviewer() {
        let plan = compile(TeamSwitches {
            expert_team: true,
            ..Default::default()
        });
        let reviewer = plan.role("reviewer").expect("专家团队必须有审查者");
        assert_eq!(reviewer.kind, RoleKind::Reviewer);
        assert!(reviewer.read_only);
        assert_eq!(reviewer.task, TaskKind::Review);
    }

    #[test]
    fn swarm_roles_are_read_only_and_cheap() {
        let plan = compile(TeamSwitches {
            swarm: true,
            sub_agents: Some(0),
            ..Default::default()
        });
        let swarm: Vec<&RolePlan> = plan
            .roles
            .iter()
            .filter(|role| role.kind == RoleKind::SwarmNode)
            .collect();
        assert!(!swarm.is_empty());
        for role in swarm {
            assert!(role.read_only);
            assert_eq!(role.tier, ModelTier::Cheap);
            assert!(role.territory.is_none(), "只读角色不占写领地");
        }
    }

    #[test]
    fn budget_shares_sum_to_full_pie() {
        let plan = compile(TeamSwitches {
            sub_agents: Some(5),
            expert_team: true,
            swarm: true,
            ..Default::default()
        });
        assert_eq!(plan.total_budget_bp(), 10_000);
        assert!(plan.roles.iter().all(|role| role.budget_bp > 0));
    }

    #[test]
    fn memory_and_knowledge_scopes_are_wired() {
        let plan = compile(TeamSwitches {
            memory: true,
            knowledge_base: true,
            tool_domains: vec!["repo".into(), "web".into()],
            sub_agents: Some(2),
            ..Default::default()
        });
        let lead = plan.role("lead").expect("有主控");
        assert_eq!(lead.memory_scope, MemoryScope::Shared);
        assert_eq!(lead.knowledge_scopes.len(), 2);
        let worker = plan.role("worker-1").expect("有子体");
        assert_eq!(worker.memory_scope, MemoryScope::Task);
    }

    #[test]
    fn missing_lead_is_an_error_not_a_silent_formation() {
        let switches = TeamSwitches {
            primary_agent: false,
            ..Default::default()
        };
        let err = FormationPlan::compile(
            &FormationInputs::new(switches),
            &AdaptiveFormationPolicy::default(),
        );
        assert_eq!(err, Err(FormationError::LeadRequired));
    }
}
