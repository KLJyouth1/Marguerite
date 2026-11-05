//! 角色与模型路由：主控只做规划/裁决/验收，子体按领地切分，蜂群只读。
//!
//! 这里的路由是**纯函数**：同样的角色、任务类型、难度必然得到同样的档位与
//! 同样的理由文本。档位只表达「该用多强的模型」，不查任何配置、不读环境变量，
//! 因而可以在离线、无密钥的测试里逐条断言。

use serde::{Deserialize, Serialize};

/// 角色种类（编队编译器与调度器共享的稳定枚举）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoleKind {
    /// 主控：只负责规划、裁决、验收，不直接写业务领地。
    Lead,
    /// 子体：在自己领地里执行。
    Worker,
    /// 审查者：只做审查与验收。
    Reviewer,
    /// 蜂群节点：只读枚举，不允许任何写操作。
    SwarmNode,
}

impl RoleKind {
    /// 稳定线格式（审计事件与断言都用它）。
    pub fn as_str(self) -> &'static str {
        match self {
            RoleKind::Lead => "lead",
            RoleKind::Worker => "worker",
            RoleKind::Reviewer => "reviewer",
            RoleKind::SwarmNode => "swarm_node",
        }
    }
}

/// 模型档位。
///
/// `Cheap` 不等价于「差模型」，而是「该类任务不需要强推理」：检索、整理、枚举
/// 这类工作用强模型只会更慢更贵，拿不到额外正确性。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelTier {
    /// 廉价档：检索、整理、枚举。
    Cheap,
    /// 标准档：常规编码、审查。
    Standard,
    /// 强推理档：规划、裁决、高难验收。
    Strong,
}

impl ModelTier {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            ModelTier::Cheap => "cheap",
            ModelTier::Standard => "standard",
            ModelTier::Strong => "strong",
        }
    }
}

/// 任务类型（决定档位的第一维）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskKind {
    /// 直接作答（无子体时由主控承担）。
    Answer,
    /// 检索。
    Retrieval,
    /// 摘要 / 整理。
    Summarize,
    /// 规划。
    Plan,
    /// 编码 / 单文件修复 / 跨模块改造。
    CodeEdit,
    /// 审查。
    Review,
    /// 只读枚举（蜂群专用）。
    Enumerate,
    /// 裁决。
    Arbitrate,
    /// 验收。
    Verify,
}

impl TaskKind {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            TaskKind::Answer => "answer",
            TaskKind::Retrieval => "retrieval",
            TaskKind::Summarize => "summarize",
            TaskKind::Plan => "plan",
            TaskKind::CodeEdit => "code_edit",
            TaskKind::Review => "review",
            TaskKind::Enumerate => "enumerate",
            TaskKind::Arbitrate => "arbitrate",
            TaskKind::Verify => "verify",
        }
    }
}

/// 任务难度（决定档位的第二维）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Difficulty {
    /// 低难度：单文件、小范围、信息齐全。
    Low,
    /// 中难度：默认档，拿不准时取它而不是最低档。
    #[default]
    Medium,
    /// 高难度：跨模块、长链路、必须推理。
    High,
}

impl Difficulty {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Low => "low",
            Difficulty::Medium => "medium",
            Difficulty::High => "high",
        }
    }
}

/// 一次路由决策：档位 + 可审计的理由。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteDecision {
    /// 选中的档位。
    pub tier: ModelTier,
    /// 稳定理由码（前端 / 审计按它做分支，不解析中文）。
    pub code: String,
    /// 人类可读理由。
    pub reason: String,
}

/// 路由拒绝原因：角色越权不是「降档」，而是明确错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RouteError {
    /// 主控被要求直接执行业务任务。
    #[error("主控不得直接执行 {task:?}：它只负责规划/裁决/验收")]
    LeadMayNotExecute {
        /// 被拒绝的任务类型。
        task: TaskKind,
    },
    /// 蜂群节点被要求写。
    #[error("蜂群节点只读，不得执行 {task:?}")]
    SwarmWriteForbidden {
        /// 被拒绝的任务类型。
        task: TaskKind,
    },
    /// 子体被要求承担规划 / 裁决 / 审查。
    #[error("执行子体不得承担 {task:?}：规划与裁决归主控")]
    WorkerMayNotJudge {
        /// 被拒绝的任务类型。
        task: TaskKind,
    },
    /// 审查者被要求执行写任务。
    #[error("审查者只能审查/验收，不得执行 {task:?}")]
    ReviewerMayNotExecute {
        /// 被拒绝的任务类型。
        task: TaskKind,
    },
}

fn decision(tier: ModelTier, code: &str, reason: &str) -> RouteDecision {
    RouteDecision {
        tier,
        code: code.to_string(),
        reason: reason.to_string(),
    }
}

/// 按「任务类型 × 难度 × 角色」给出模型档位与理由。
///
/// 三条硬语义（其余都是档位选择）：
/// 1. 主控只允许规划、裁决、验收、以及无子体时的直接作答；
/// 2. 蜂群节点只允许检索、整理、枚举；
/// 3. 子体与审查者不得承担规划/裁决。
pub fn route(
    role: RoleKind,
    task: TaskKind,
    difficulty: Difficulty,
) -> Result<RouteDecision, RouteError> {
    match role {
        RoleKind::Lead => match task {
            TaskKind::Plan => Ok(decision(
                ModelTier::Strong,
                "lead_plan_strong",
                "规划需要跨步骤权衡与全局约束，固定用强推理档",
            )),
            TaskKind::Arbitrate => Ok(decision(
                ModelTier::Strong,
                "lead_arbitrate_strong",
                "裁决要能推翻子体结论，固定用强推理档",
            )),
            TaskKind::Verify => match difficulty {
                Difficulty::High => Ok(decision(
                    ModelTier::Strong,
                    "lead_verify_high_strong",
                    "高难验收需要判断跨模块影响，强推理档",
                )),
                _ => Ok(decision(
                    ModelTier::Standard,
                    "lead_verify_standard",
                    "常规验收只需核对断言链，标准档即可",
                )),
            },
            TaskKind::Answer => match difficulty {
                Difficulty::High => Ok(decision(
                    ModelTier::Strong,
                    "lead_answer_high_strong",
                    "无子体直答且问题复杂时，主控自己就是最强执行者",
                )),
                _ => Ok(decision(
                    ModelTier::Standard,
                    "lead_answer_standard",
                    "无子体的简单直答，标准档足够",
                )),
            },
            _ => Err(RouteError::LeadMayNotExecute { task }),
        },
        RoleKind::Worker => match task {
            TaskKind::Retrieval => Ok(decision(
                ModelTier::Cheap,
                "worker_retrieval_cheap",
                "检索不需要强推理，廉价档更快更省",
            )),
            TaskKind::Summarize => Ok(decision(
                ModelTier::Cheap,
                "worker_summarize_cheap",
                "整理是压缩信息，廉价档足够",
            )),
            TaskKind::Enumerate => Ok(decision(
                ModelTier::Cheap,
                "worker_enumerate_cheap",
                "只读枚举是机械遍历，廉价档足够",
            )),
            TaskKind::CodeEdit => match difficulty {
                Difficulty::High => Ok(decision(
                    ModelTier::Strong,
                    "worker_code_high_strong",
                    "跨模块编码需要强推理，避免改一处崩三处",
                )),
                _ => Ok(decision(
                    ModelTier::Standard,
                    "worker_code_standard",
                    "单领地编码用标准档，强档留给规划与裁决",
                )),
            },
            TaskKind::Answer => Ok(decision(
                ModelTier::Standard,
                "worker_answer_standard",
                "子体在自己的领地里作答，不越界做全局综合",
            )),
            TaskKind::Plan | TaskKind::Arbitrate | TaskKind::Review | TaskKind::Verify => {
                Err(RouteError::WorkerMayNotJudge { task })
            }
        },
        RoleKind::Reviewer => match task {
            TaskKind::Review => match difficulty {
                Difficulty::High => Ok(decision(
                    ModelTier::Strong,
                    "reviewer_review_high_strong",
                    "高难审查要能发现设计级缺陷，强推理档",
                )),
                _ => Ok(decision(
                    ModelTier::Standard,
                    "reviewer_review_standard",
                    "常规审查用标准档，避免审查本身成为瓶颈",
                )),
            },
            TaskKind::Verify => match difficulty {
                Difficulty::High => Ok(decision(
                    ModelTier::Strong,
                    "reviewer_verify_high_strong",
                    "高难验收需要跨模块核验，强推理档",
                )),
                _ => Ok(decision(
                    ModelTier::Standard,
                    "reviewer_verify_standard",
                    "常规验收用标准档",
                )),
            },
            _ => Err(RouteError::ReviewerMayNotExecute { task }),
        },
        RoleKind::SwarmNode => match task {
            TaskKind::Retrieval | TaskKind::Summarize | TaskKind::Enumerate => Ok(decision(
                ModelTier::Cheap,
                "swarm_read_cheap",
                "蜂群只做只读枚举，廉价档即可，宽度换吞吐",
            )),
            _ => Err(RouteError::SwarmWriteForbidden { task }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrieval_stays_cheap_even_when_hard() {
        let d = route(RoleKind::Worker, TaskKind::Retrieval, Difficulty::High)
            .expect("检索是合法子体任务");
        assert_eq!(d.tier, ModelTier::Cheap);
        assert_eq!(d.code, "worker_retrieval_cheap");
        assert!(!d.reason.is_empty(), "路由必须给出理由");
    }

    #[test]
    fn planning_and_arbitration_are_always_strong() {
        for task in [TaskKind::Plan, TaskKind::Arbitrate] {
            for difficulty in [Difficulty::Low, Difficulty::Medium, Difficulty::High] {
                let d = route(RoleKind::Lead, task, difficulty).expect("主控可规划/裁决");
                assert_eq!(d.tier, ModelTier::Strong, "{task:?} 必须强推理档");
            }
        }
    }

    #[test]
    fn worker_cannot_plan_or_judge() {
        for task in [
            TaskKind::Plan,
            TaskKind::Arbitrate,
            TaskKind::Review,
            TaskKind::Verify,
        ] {
            assert!(
                matches!(
                    route(RoleKind::Worker, task, Difficulty::High),
                    Err(RouteError::WorkerMayNotJudge { .. })
                ),
                "{task:?} 必须被拒绝，而不是降档"
            );
        }
    }

    #[test]
    fn swarm_is_read_only() {
        for task in [
            TaskKind::Answer,
            TaskKind::Plan,
            TaskKind::CodeEdit,
            TaskKind::Review,
            TaskKind::Arbitrate,
            TaskKind::Verify,
        ] {
            assert!(
                matches!(
                    route(RoleKind::SwarmNode, task, Difficulty::Low),
                    Err(RouteError::SwarmWriteForbidden { .. })
                ),
                "蜂群不得执行 {task:?}"
            );
        }
        let ok = route(RoleKind::SwarmNode, TaskKind::Enumerate, Difficulty::Medium)
            .expect("只读枚举是蜂群唯一合法职责");
        assert_eq!(ok.tier, ModelTier::Cheap);
        assert_eq!(ok.code, "swarm_read_cheap");
    }

    #[test]
    fn lead_cannot_edit_code_directly() {
        assert!(matches!(
            route(RoleKind::Lead, TaskKind::CodeEdit, Difficulty::Low),
            Err(RouteError::LeadMayNotExecute { .. })
        ));
    }
}
