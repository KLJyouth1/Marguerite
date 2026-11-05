//! 降级阶梯（DegradationLadder）：同一策略三次失败后必须换策略。
//!
//! 规则：
//! - 同一策略（`strategy` 字符串标识，如 `tool:shell_exec`）最多记录三次失败；
//! - 第三次失败时自动下降一级，并把「为什么降级」写入 [`DowngradeRecord`]；
//! - 第四次调用同一策略直接返回 [`LadderError::SameStrategyLimit`]，不会静默重试；
//! - 阶梯到底仍失败 → `Exhausted`，最终只能走 [`FallbackPackage`]
//!   （部分成果 + 缺口清单 + 用户可执行的下一步）。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::governance::task_contract::TaskStatus;

/// 同一策略允许的最大尝试次数。
pub const MAX_SAME_STRATEGY_ATTEMPTS: u32 = 3;

/// 降级阶梯的一级。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LadderLevel {
    pub level: u32,
    pub name: String,
    pub hint: String,
}

impl LadderLevel {
    /// 构造一级。
    pub fn new(level: u32, name: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            level,
            name: name.into(),
            hint: hint.into(),
        }
    }
}

/// 默认阶梯：直接执行 → 换工具 → 换模型 → 拆子任务 → 交付部分成果。
pub fn default_levels() -> Vec<LadderLevel> {
    vec![
        LadderLevel::new(0, "direct", "原策略直接执行"),
        LadderLevel::new(1, "switch_tool", "更换等价工具后再试"),
        LadderLevel::new(2, "switch_model", "更换模型后再试"),
        LadderLevel::new(3, "decompose", "拆分为更小的子任务"),
        LadderLevel::new(4, "partial_delivery", "交付部分成果并列出缺口"),
    ]
}

/// 一次降级记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DowngradeRecord {
    pub from_level: u32,
    pub to_level: u32,
    pub from_name: String,
    pub to_name: String,
    /// 触发降级的策略
    pub strategy: String,
    /// 该策略的连续失败次数
    pub failures: u32,
    /// 降级原因（不得为空）
    pub reason: String,
}

/// 单次尝试后的指示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptGuidance {
    /// 成功
    Succeeded { level: u32 },
    /// 可以重试同一策略（尚未达到三次）
    Retry { attempt: u32, remaining: u32 },
    /// 已连续失败三次，必须换策略
    MustSwitch {
        from_level: u32,
        to_level: u32,
        failed_attempts: u32,
    },
    /// 阶梯到底且仍失败，只能交付部分成果 / 报告
    Exhausted { level: u32, failed_attempts: u32 },
}

/// 降级阶梯。
#[derive(Debug, Clone)]
pub struct DegradationLadder {
    levels: Vec<LadderLevel>,
    current_level: usize,
    failures: HashMap<String, u32>,
    downgrades: Vec<DowngradeRecord>,
    attempts: u32,
    exhausted: bool,
}

impl Default for DegradationLadder {
    fn default() -> Self {
        Self {
            levels: default_levels(),
            current_level: 0,
            failures: HashMap::new(),
            downgrades: Vec::new(),
            attempts: 0,
            exhausted: false,
        }
    }
}

impl DegradationLadder {
    /// 用自定义层级构造（至少一级）。
    pub fn new(levels: Vec<LadderLevel>) -> Result<Self, LadderError> {
        if levels.is_empty() {
            return Err(LadderError::EmptyLevels);
        }
        Ok(Self {
            levels,
            current_level: 0,
            failures: HashMap::new(),
            downgrades: Vec::new(),
            attempts: 0,
            exhausted: false,
        })
    }

    /// 记录一次策略尝试。
    pub fn record_attempt(
        &mut self,
        strategy: &str,
        succeeded: bool,
    ) -> Result<AttemptGuidance, LadderError> {
        let strategy = strategy.trim();
        if strategy.is_empty() {
            return Err(LadderError::EmptyStrategy);
        }
        if self.exhausted {
            return Err(LadderError::LadderExhausted);
        }
        let failures = self.failures.get(strategy).copied().unwrap_or(0);
        if failures >= MAX_SAME_STRATEGY_ATTEMPTS {
            return Err(LadderError::SameStrategyLimit {
                strategy: strategy.to_string(),
                failures,
            });
        }

        self.attempts = self.attempts.saturating_add(1);
        if succeeded {
            self.failures.insert(strategy.to_string(), 0);
            return Ok(AttemptGuidance::Succeeded {
                level: self.current_level_info().level,
            });
        }

        let failures = failures + 1;
        self.failures.insert(strategy.to_string(), failures);
        if failures < MAX_SAME_STRATEGY_ATTEMPTS {
            return Ok(AttemptGuidance::Retry {
                attempt: failures,
                remaining: MAX_SAME_STRATEGY_ATTEMPTS - failures,
            });
        }

        let from = self.current_level_info().clone();
        let next_index = self.current_level + 1;
        if let Some(to) = self.levels.get(next_index).cloned() {
            self.current_level = next_index;
            let reason = format!("策略 `{strategy}` 连续 {failures} 次失败，必须更换策略");
            self.downgrades.push(DowngradeRecord {
                from_level: from.level,
                to_level: to.level,
                from_name: from.name.clone(),
                to_name: to.name.clone(),
                strategy: strategy.to_string(),
                failures,
                reason,
            });
            Ok(AttemptGuidance::MustSwitch {
                from_level: from.level,
                to_level: to.level,
                failed_attempts: failures,
            })
        } else {
            self.exhausted = true;
            Ok(AttemptGuidance::Exhausted {
                level: from.level,
                failed_attempts: failures,
            })
        }
    }

    /// 手动降级（如预算将尽、审批被拒），必须给出原因。
    pub fn record_downgrade(
        &mut self,
        strategy: &str,
        reason: &str,
    ) -> Result<DowngradeRecord, LadderError> {
        let strategy = strategy.trim();
        if strategy.is_empty() {
            return Err(LadderError::EmptyStrategy);
        }
        if reason.trim().is_empty() {
            return Err(LadderError::EmptyReason);
        }
        let from = self.current_level_info().clone();
        let next_index = self.current_level + 1;
        let to = self
            .levels
            .get(next_index)
            .cloned()
            .ok_or(LadderError::NoFurtherLevel)?;
        self.current_level = next_index;
        let failures = self.failures.get(strategy).copied().unwrap_or(0);
        let record = DowngradeRecord {
            from_level: from.level,
            to_level: to.level,
            from_name: from.name,
            to_name: to.name,
            strategy: strategy.to_string(),
            failures,
            reason: reason.trim().to_string(),
        };
        self.downgrades.push(record.clone());
        Ok(record)
    }

    /// 同一策略是否还允许尝试（三次失败后为 false）。
    pub fn can_attempt(&self, strategy: &str) -> bool {
        !self.exhausted
            && self.failures.get(strategy.trim()).copied().unwrap_or(0) < MAX_SAME_STRATEGY_ATTEMPTS
    }

    /// 某策略已记录的连续失败次数。
    pub fn attempt_failures(&self, strategy: &str) -> u32 {
        self.failures.get(strategy.trim()).copied().unwrap_or(0)
    }

    /// 已记录的尝试总数。
    pub fn total_attempts(&self) -> u32 {
        self.attempts
    }

    /// 当前层级。
    pub fn current_level(&self) -> &LadderLevel {
        self.current_level_info()
    }

    /// 全部层级。
    pub fn levels(&self) -> &[LadderLevel] {
        &self.levels
    }

    /// 降级记录（每一级都有原因）。
    pub fn downgrades(&self) -> &[DowngradeRecord] {
        &self.downgrades
    }

    /// 降级次数。
    pub fn downgrade_count(&self) -> usize {
        self.downgrades.len()
    }

    /// 阶梯是否已耗尽。
    pub fn is_exhausted(&self) -> bool {
        self.exhausted
    }

    /// 构造最终交付包：部分成果 + 缺口清单 + 用户可执行的下一步。
    ///
    /// `status` 由完成契约判定（`blocked` / `partial` / `done_unverified`），
    /// 不由「是否有草稿文件」推断——否则会把未经核验的草稿包装成部分成功。
    pub fn build_fallback(
        &self,
        status: TaskStatus,
        reason: &str,
        deliverables: Vec<String>,
        gaps: Vec<String>,
        next_steps: Vec<String>,
    ) -> Result<FallbackPackage, LadderError> {
        if reason.trim().is_empty() {
            return Err(LadderError::EmptyReason);
        }
        if gaps.is_empty() {
            return Err(LadderError::EmptyGaps);
        }
        if next_steps.is_empty() {
            return Err(LadderError::EmptyNextSteps);
        }
        Ok(FallbackPackage {
            status,
            reason: reason.trim().to_string(),
            deliverables,
            gaps,
            next_steps,
            downgrade_count: self.downgrades.len(),
        })
    }

    fn current_level_info(&self) -> &LadderLevel {
        let index = self.current_level.min(self.levels.len().saturating_sub(1));
        &self.levels[index]
    }
}

/// 最终交付包。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackPackage {
    pub status: TaskStatus,
    pub reason: String,
    pub deliverables: Vec<String>,
    pub gaps: Vec<String>,
    pub next_steps: Vec<String>,
    pub downgrade_count: usize,
}

impl FallbackPackage {
    /// 面向用户的 Markdown 交付说明。
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("## 未能完整完成：{}\n\n", self.reason));
        out.push_str(&format!("**最终状态**：`{}`\n\n", self.status.as_str()));
        out.push_str("### 部分成果\n\n");
        if self.deliverables.is_empty() {
            out.push_str("- 无可交付成果\n");
        } else {
            for item in &self.deliverables {
                out.push_str(&format!("- {item}\n"));
            }
        }
        out.push_str("\n### 缺口清单\n\n");
        for item in &self.gaps {
            out.push_str(&format!("- {item}\n"));
        }
        out.push_str("\n### 下一步（用户可执行）\n\n");
        for (index, item) in self.next_steps.iter().enumerate() {
            out.push_str(&format!("{}. {item}\n", index + 1));
        }
        out
    }
}

/// 降级阶梯错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LadderError {
    #[error("策略标识不能为空")]
    EmptyStrategy,
    #[error("降级原因不能为空")]
    EmptyReason,
    #[error("同一策略 `{strategy}` 已连续失败 {failures} 次，禁止第四次重试")]
    SameStrategyLimit { strategy: String, failures: u32 },
    #[error("降级阶梯已到底，没有更下一级")]
    NoFurtherLevel,
    #[error("降级阶梯至少需要一个层级")]
    EmptyLevels,
    #[error("阶梯已耗尽，不能再尝试新策略")]
    LadderExhausted,
    #[error("缺口清单不能为空")]
    EmptyGaps,
    #[error("下一步清单不能为空：不能只报告失败而不给用户可执行动作")]
    EmptyNextSteps,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_failure_forces_switch_and_fourth_is_rejected() {
        let mut ladder = DegradationLadder::default();
        let first = ladder.record_attempt("tool:shell", false).expect("first");
        assert_eq!(
            first,
            AttemptGuidance::Retry {
                attempt: 1,
                remaining: 2
            }
        );
        let second = ladder.record_attempt("tool:shell", false).expect("second");
        assert_eq!(
            second,
            AttemptGuidance::Retry {
                attempt: 2,
                remaining: 1
            }
        );
        let third = ladder.record_attempt("tool:shell", false).expect("third");
        assert_eq!(
            third,
            AttemptGuidance::MustSwitch {
                from_level: 0,
                to_level: 1,
                failed_attempts: 3
            }
        );
        assert_eq!(ladder.downgrade_count(), 1);
        assert!(!ladder.can_attempt("tool:shell"));
        assert!(matches!(
            ladder.record_attempt("tool:shell", false),
            Err(LadderError::SameStrategyLimit { failures: 3, .. })
        ));
        assert_eq!(ladder.total_attempts(), 3);
    }

    #[test]
    fn every_downgrade_records_a_non_empty_reason() {
        let mut ladder = DegradationLadder::default();
        let levels = ladder.levels().len();
        for index in 0..levels {
            let strategy = format!("strategy-{index}");
            for _ in 0..MAX_SAME_STRATEGY_ATTEMPTS {
                let _ = ladder.record_attempt(&strategy, false);
            }
        }
        assert!(ladder.is_exhausted());
        assert_eq!(ladder.downgrade_count(), levels - 1);
        for record in ladder.downgrades() {
            assert!(!record.reason.trim().is_empty());
        }
    }

    #[test]
    fn fallback_requires_gaps_and_next_steps() {
        let ladder = DegradationLadder::default();
        assert!(matches!(
            ladder.build_fallback(
                TaskStatus::Blocked,
                "预算耗尽",
                vec![],
                vec![],
                vec!["继续".into()]
            ),
            Err(LadderError::EmptyGaps)
        ));
        assert!(matches!(
            ladder.build_fallback(
                TaskStatus::Blocked,
                "预算耗尽",
                vec![],
                vec!["未验证".into()],
                vec![]
            ),
            Err(LadderError::EmptyNextSteps)
        ));
    }

    #[test]
    fn fallback_markdown_contains_all_three_sections() {
        let ladder = DegradationLadder::default();
        let package = ladder
            .build_fallback(
                TaskStatus::Partial,
                "三次尝试后仍无法完成",
                vec!["已生成报告草稿".to_string()],
                vec!["最终验证未执行".to_string()],
                vec!["先审阅草稿，再执行验证".to_string()],
            )
            .expect("fallback should build");
        assert_eq!(package.status, TaskStatus::Partial);
        let markdown = package.to_markdown();
        assert!(markdown.contains("部分成果"));
        assert!(markdown.contains("缺口清单"));
        assert!(markdown.contains("下一步（用户可执行）"));
    }
}
