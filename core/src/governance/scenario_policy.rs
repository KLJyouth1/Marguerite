//! 场景策略矩阵（ScenarioPolicy）：任务类型 × 工况 → 动作。
//!
//! 矩阵不写死在代码里：默认表来自同目录的 `scenario_policy.default.yaml`
//! （`include_str!` 编进二进制，离线可用），运行时可从外部 YAML 覆盖或追加规则。
//! 解析失败时回退到「停止并报告」的最小策略，绝不 panic。

use serde::{Deserialize, Serialize};

/// 任务类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    /// 问答
    Qa,
    /// 单点修改
    SinglePointEdit,
    /// 跨模块重构
    CrossModuleRefactor,
    /// 长程多阶段
    LongHorizon,
    /// 调研
    Research,
}

impl TaskType {
    /// 全部任务类型（用于矩阵覆盖率检查）。
    pub const ALL: [TaskType; 5] = [
        Self::Qa,
        Self::SinglePointEdit,
        Self::CrossModuleRefactor,
        Self::LongHorizon,
        Self::Research,
    ];

    /// 线格式名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Qa => "qa",
            Self::SinglePointEdit => "single_point_edit",
            Self::CrossModuleRefactor => "cross_module_refactor",
            Self::LongHorizon => "long_horizon",
            Self::Research => "research",
        }
    }

    /// 面向人的中文名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Qa => "问答",
            Self::SinglePointEdit => "单点修改",
            Self::CrossModuleRefactor => "跨模块重构",
            Self::LongHorizon => "长程多阶段",
            Self::Research => "调研",
        }
    }
}

/// 工况。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// 信息缺失
    MissingInfo,
    /// 工具不可用
    ToolUnavailable,
    /// 模型报错
    ModelError,
    /// 预算将尽
    BudgetNearEnd,
    /// 连续失败
    ConsecutiveFailures,
    /// 审批被拒
    ApprovalDenied,
    /// 外部依赖超时
    ExternalTimeout,
}

impl Condition {
    /// 全部工况（用于矩阵覆盖率检查）。
    pub const ALL: [Condition; 7] = [
        Self::MissingInfo,
        Self::ToolUnavailable,
        Self::ModelError,
        Self::BudgetNearEnd,
        Self::ConsecutiveFailures,
        Self::ApprovalDenied,
        Self::ExternalTimeout,
    ];

    /// 线格式名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MissingInfo => "missing_info",
            Self::ToolUnavailable => "tool_unavailable",
            Self::ModelError => "model_error",
            Self::BudgetNearEnd => "budget_near_end",
            Self::ConsecutiveFailures => "consecutive_failures",
            Self::ApprovalDenied => "approval_denied",
            Self::ExternalTimeout => "external_timeout",
        }
    }

    /// 面向人的中文名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::MissingInfo => "信息缺失",
            Self::ToolUnavailable => "工具不可用",
            Self::ModelError => "模型报错",
            Self::BudgetNearEnd => "预算将尽",
            Self::ConsecutiveFailures => "连续失败",
            Self::ApprovalDenied => "审批被拒",
            Self::ExternalTimeout => "外部依赖超时",
        }
    }
}

/// 工况动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioAction {
    /// 先问最关键的一个问题
    AskOneCriticalQuestion,
    /// 自决并记录依据
    DecideAndRecord,
    /// 换工具
    SwitchTool,
    /// 换模型
    SwitchModel,
    /// 拆子任务
    SplitSubtasks,
    /// 交付部分成果并明确缺口
    DeliverPartialWithGaps,
    /// 停止并报告
    StopAndReport,
}

impl ScenarioAction {
    /// 线格式名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AskOneCriticalQuestion => "ask_one_critical_question",
            Self::DecideAndRecord => "decide_and_record",
            Self::SwitchTool => "switch_tool",
            Self::SwitchModel => "switch_model",
            Self::SplitSubtasks => "split_subtasks",
            Self::DeliverPartialWithGaps => "deliver_partial_with_gaps",
            Self::StopAndReport => "stop_and_report",
        }
    }

    /// 面向人的中文动作说明。
    pub fn label(&self) -> &'static str {
        match self {
            Self::AskOneCriticalQuestion => "先问最关键的一个问题",
            Self::DecideAndRecord => "自决并记录依据",
            Self::SwitchTool => "换工具",
            Self::SwitchModel => "换模型",
            Self::SplitSubtasks => "拆子任务",
            Self::DeliverPartialWithGaps => "交付部分成果并明确缺口",
            Self::StopAndReport => "停止并报告",
        }
    }
}

/// 一条策略规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioRule {
    pub task: TaskType,
    pub condition: Condition,
    pub action: ScenarioAction,
    /// 为什么采取这个动作（审计用）
    #[serde(default)]
    pub rationale: String,
    /// 给执行器的具体提示（如「只问一个问题，不要列清单」）
    #[serde(default)]
    pub hint: String,
    /// 数值越大优先级越高；同优先级时后追加的规则覆盖先追加的规则
    #[serde(default)]
    pub priority: u16,
}

impl ScenarioRule {
    /// 构造一条规则。
    pub fn new(
        task: TaskType,
        condition: Condition,
        action: ScenarioAction,
        rationale: impl Into<String>,
    ) -> Self {
        Self {
            task,
            condition,
            action,
            rationale: rationale.into(),
            hint: String::new(),
            priority: 100,
        }
    }

    /// 附加提示。
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// 覆盖优先级。
    pub fn with_priority(mut self, priority: u16) -> Self {
        self.priority = priority;
        self
    }
}

/// 场景策略矩阵。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioPolicy {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_action")]
    pub default_action: ScenarioAction,
    pub rules: Vec<ScenarioRule>,
}

impl Default for ScenarioPolicy {
    fn default() -> Self {
        Self::default_policy()
    }
}

impl ScenarioPolicy {
    /// 内置默认矩阵（解析失败时回退为「停止并报告」最小策略）。
    pub fn default_policy() -> Self {
        match Self::from_yaml_str(DEFAULT_POLICY_YAML) {
            Ok(policy) => policy,
            Err(_) => Self {
                version: 1,
                default_action: ScenarioAction::StopAndReport,
                rules: Vec::new(),
            },
        }
    }

    /// 从 YAML 文本加载（可覆盖默认表）。
    pub fn from_yaml_str(yaml: &str) -> Result<Self, PolicyError> {
        serde_yaml::from_str(yaml).map_err(|e| PolicyError::Parse(e.to_string()))
    }

    /// 从文件加载外部策略。
    pub fn from_path(path: &std::path::Path) -> Result<Self, PolicyError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| PolicyError::Io(format!("{}: {e}", path.display())))?;
        Self::from_yaml_str(&text)
    }

    /// 序列化为 YAML（便于运维导出 / 巡检）。
    pub fn to_yaml_string(&self) -> Result<String, PolicyError> {
        serde_yaml::to_string(self).map_err(|e| PolicyError::Parse(e.to_string()))
    }

    /// 追加规则（扩展矩阵）。
    pub fn with_rule(mut self, rule: ScenarioRule) -> Self {
        self.rules.push(rule);
        self
    }

    /// 解析动作：优先级最高者生效；未命中时用默认动作。
    pub fn resolve(&self, task: TaskType, condition: Condition) -> ScenarioDecision {
        let mut best: Option<&ScenarioRule> = None;
        for rule in &self.rules {
            if rule.task != task || rule.condition != condition {
                continue;
            }
            match best {
                None => best = Some(rule),
                Some(previous) if rule.priority >= previous.priority => best = Some(rule),
                Some(_) => {}
            }
        }
        match best {
            Some(rule) => ScenarioDecision {
                action: rule.action,
                rationale: rule.rationale.clone(),
                hint: Some(rule.hint.clone()).filter(|h| !h.trim().is_empty()),
                matched_rule: true,
            },
            None => ScenarioDecision {
                action: self.default_action,
                rationale: "场景矩阵未命中，使用默认动作".to_string(),
                hint: None,
                matched_rule: false,
            },
        }
    }

    /// 矩阵覆盖率：默认表应覆盖全部 `任务类型 × 工况` 单元格。
    pub fn coverage(&self) -> PolicyCoverage {
        let mut missing = Vec::new();
        let mut covered = 0;
        for task in TaskType::ALL {
            for condition in Condition::ALL {
                if self
                    .rules
                    .iter()
                    .any(|r| r.task == task && r.condition == condition)
                {
                    covered += 1;
                } else {
                    missing.push((task, condition));
                }
            }
        }
        PolicyCoverage {
            total_cells: TaskType::ALL.len() * Condition::ALL.len(),
            covered_cells: covered,
            missing,
        }
    }
}

/// 矩阵解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioDecision {
    pub action: ScenarioAction,
    pub rationale: String,
    pub hint: Option<String>,
    /// 是否命中显式规则（false = 走默认动作）
    pub matched_rule: bool,
}

/// 矩阵覆盖率。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyCoverage {
    pub total_cells: usize,
    pub covered_cells: usize,
    pub missing: Vec<(TaskType, Condition)>,
}

impl PolicyCoverage {
    /// 全矩阵已覆盖。
    pub fn is_complete(&self) -> bool {
        self.total_cells > 0 && self.missing.is_empty()
    }
}

/// 策略错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("策略 YAML 解析失败: {0}")]
    Parse(String),
    #[error("读取策略文件失败: {0}")]
    Io(String),
}

/// 编进二进制的默认矩阵。
pub const DEFAULT_POLICY_YAML: &str = include_str!("scenario_policy.default.yaml");

fn default_version() -> u32 {
    1
}

fn default_action() -> ScenarioAction {
    ScenarioAction::StopAndReport
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matrix_covers_all_cells() {
        let policy = ScenarioPolicy::default_policy();
        let coverage = policy.coverage();
        assert_eq!(coverage.total_cells, 35);
        assert!(coverage.is_complete());
    }

    #[test]
    fn highest_priority_rule_wins() {
        let policy = ScenarioPolicy::from_yaml_str(
            r#"
version: 1
default_action: stop_and_report
rules:
  - task: qa
    condition: missing_info
    action: decide_and_record
    rationale: baseline
    priority: 10
  - task: qa
    condition: missing_info
    action: ask_one_critical_question
    rationale: override
    priority: 20
"#,
        )
        .expect("policy should parse");
        let decision = policy.resolve(TaskType::Qa, Condition::MissingInfo);
        assert_eq!(decision.action, ScenarioAction::AskOneCriticalQuestion);
        assert!(decision.rationale.contains("override"));
    }

    #[test]
    fn unknown_cell_falls_back_to_default_action() {
        let policy = ScenarioPolicy::from_yaml_str(
            r#"
version: 1
default_action: stop_and_report
rules: []
"#,
        )
        .expect("policy should parse");
        let decision = policy.resolve(TaskType::Qa, Condition::MissingInfo);
        assert!(!decision.matched_rule);
        assert_eq!(decision.action, ScenarioAction::StopAndReport);
    }
}
