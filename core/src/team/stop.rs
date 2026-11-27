//! 止损检测：只标记病态循环与失败重试，不做「额度用完即死」的硬终止。
//!
//! 三条判据：
//! 1. 同一工具 + 同一入参连续出现 3 次；
//! 2. 连续 3 轮没有任何状态变化（产出、命令成功、依赖推进都算变化）；
//! 3. 审批被拒 / 超时后，又重试同一命令。
//!
//! 语义与 `agent::turn_budget` 的病态循环一致，但这里**刻意不依赖**该模块：
//! 它是并发会话正在演进的文件，编排内核不应把自己的编译绑定在别人的私有
//! 助手签名上。

use std::collections::BTreeSet;

/// 默认重复上限（同一工具 + 同参）。
pub const DEFAULT_REPEAT_LIMIT: usize = 3;
/// 默认连续无状态变化轮数。
pub const DEFAULT_IDLE_LIMIT: usize = 3;

/// 终止原因码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopCode {
    /// 同一工具 + 同参重复到上限。
    RepeatedCall,
    /// 连续无状态变化。
    NoStateChange,
    /// 审批被拒后重试同一命令。
    ApprovalRetry,
}

impl StopCode {
    /// 稳定线格式（审计与前端按它分支）。
    pub fn as_str(self) -> &'static str {
        match self {
            StopCode::RepeatedCall => "repeated_call",
            StopCode::NoStateChange => "no_state_change",
            StopCode::ApprovalRetry => "approval_retry",
        }
    }

    /// 是否属于病态循环（不是正常预算耗尽）。
    pub fn is_pathological(self) -> bool {
        matches!(
            self,
            StopCode::RepeatedCall | StopCode::NoStateChange | StopCode::ApprovalRetry
        )
    }
}

/// 一次止损信号。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopSignal {
    /// 原因码。
    pub code: StopCode,
    /// 可读说明。
    pub detail: String,
    /// 命中次数（重复调用次数 / 连续空转轮数）。
    pub repeats: usize,
}

impl StopSignal {
    /// 稳定原因码字符串。
    pub fn code_str(&self) -> &'static str {
        self.code.as_str()
    }
}

impl serde::Serialize for StopCode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

/// 止损检测器。
#[derive(Debug, Clone)]
pub struct StopLossDetector {
    repeat_limit: usize,
    idle_limit: usize,
    calls: Vec<(String, String)>,
    blocked: BTreeSet<String>,
    idle_rounds: usize,
}

impl Default for StopLossDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl StopLossDetector {
    /// 使用默认阈值（3 / 3）。
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_REPEAT_LIMIT, DEFAULT_IDLE_LIMIT)
    }

    /// 自定义阈值；0 会被钳到 1，避免「立刻触发」的误配。
    pub fn with_limits(repeat_limit: usize, idle_limit: usize) -> Self {
        Self {
            repeat_limit: repeat_limit.max(1),
            idle_limit: idle_limit.max(1),
            calls: Vec::new(),
            blocked: BTreeSet::new(),
            idle_rounds: 0,
        }
    }

    /// 记录一次工具调用；命中重复或审批重试时返回信号。
    pub fn observe_tool_call(&mut self, tool: &str, args: &str) -> Option<StopSignal> {
        let signature = format!("{tool}\u{1f}{args}");
        if self.blocked.contains(&signature) {
            return Some(StopSignal {
                code: StopCode::ApprovalRetry,
                detail: format!("审批被拒/超时后重试同一命令：{tool}"),
                repeats: 1,
            });
        }
        self.calls.push((tool.to_string(), args.to_string()));
        let mut run = 0usize;
        for (seen_tool, seen_args) in self.calls.iter().rev() {
            if seen_tool == tool && seen_args == args {
                run += 1;
            } else {
                break;
            }
        }
        if run >= self.repeat_limit {
            return Some(StopSignal {
                code: StopCode::RepeatedCall,
                detail: format!("同一工具 + 同参连续 {run} 次：{tool}"),
                repeats: run,
            });
        }
        None
    }

    /// 记录审批结果；拒绝/超时/无通道的签名会在下一次同命令调用时触发止损。
    pub fn observe_approval(&mut self, code: &str, tool: &str, args: &str) {
        if matches!(
            code,
            "APPROVAL_DENIED" | "APPROVAL_TIMEOUT" | "APPROVAL_UNAVAILABLE"
        ) {
            self.blocked.insert(format!("{tool}\u{1f}{args}"));
        }
    }

    /// 记录一轮是否有状态变化；连续无变化到上限时返回信号。
    pub fn observe_round(&mut self, state_changed: bool) -> Option<StopSignal> {
        if state_changed {
            self.idle_rounds = 0;
            return None;
        }
        self.idle_rounds = self.idle_rounds.saturating_add(1);
        if self.idle_rounds >= self.idle_limit {
            return Some(StopSignal {
                code: StopCode::NoStateChange,
                detail: format!("连续 {} 轮没有任何状态变化", self.idle_rounds),
                repeats: self.idle_rounds,
            });
        }
        None
    }

    /// 清空状态（新回合 / 新节点开始时）。
    pub fn reset(&mut self) {
        self.calls.clear();
        self.blocked.clear();
        self.idle_rounds = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_tool_and_args_three_times_triggers() {
        let mut detector = StopLossDetector::new();
        assert!(detector.observe_tool_call("shell", "ls").is_none());
        assert!(detector.observe_tool_call("shell", "ls").is_none());
        let signal = detector
            .observe_tool_call("shell", "ls")
            .expect("第三次必须触发");
        assert_eq!(signal.code, StopCode::RepeatedCall);
        assert_eq!(signal.code_str(), "repeated_call");
        assert_eq!(signal.repeats, 3);
        assert!(signal.code.is_pathological());
    }

    #[test]
    fn different_tool_breaks_the_repeat_run() {
        let mut detector = StopLossDetector::new();
        detector.observe_tool_call("shell", "ls");
        detector.observe_tool_call("shell", "ls");
        assert!(detector.observe_tool_call("shell", "pwd").is_none());
        assert!(detector.observe_tool_call("shell", "ls").is_none());
    }

    #[test]
    fn same_args_on_different_tool_is_not_a_repeat() {
        let mut detector = StopLossDetector::new();
        detector.observe_tool_call("shell", "x");
        detector.observe_tool_call("read", "x");
        detector.observe_tool_call("shell", "x");
        assert!(detector.observe_tool_call("read", "x").is_none());
    }

    #[test]
    fn approval_denied_then_same_command_triggers_retry_stop() {
        let mut detector = StopLossDetector::new();
        detector.observe_approval("APPROVAL_DENIED", "shell", "rm -rf build");
        let signal = detector
            .observe_tool_call("shell", "rm -rf build")
            .expect("被拒后重试必须触发");
        assert_eq!(signal.code, StopCode::ApprovalRetry);
        assert_eq!(signal.code_str(), "approval_retry");
        assert!(signal.detail.contains("审批"));
    }

    #[test]
    fn approval_timeout_is_also_blocked() {
        let mut detector = StopLossDetector::new();
        detector.observe_approval("APPROVAL_TIMEOUT", "shell", "git push");
        assert!(detector.observe_tool_call("shell", "git push").is_some());
        assert!(detector.observe_tool_call("shell", "git status").is_none());
    }

    #[test]
    fn approval_unavailable_is_also_blocked() {
        let mut detector = StopLossDetector::new();
        detector.observe_approval("APPROVAL_UNAVAILABLE", "shell", "rm -rf build");
        let signal = detector
            .observe_tool_call("shell", "rm -rf build")
            .expect("无审批通道后重试同一命令必须触发止损");
        assert_eq!(signal.code, StopCode::ApprovalRetry);
    }

    #[test]
    fn three_idle_rounds_trigger_but_a_change_resets() {
        let mut detector = StopLossDetector::new();
        assert!(detector.observe_round(false).is_none());
        assert!(detector.observe_round(false).is_none());
        let signal = detector.observe_round(false).expect("第三轮必须触发");
        assert_eq!(signal.code, StopCode::NoStateChange);
        assert_eq!(signal.repeats, 3);

        detector.reset();
        assert!(detector.observe_round(false).is_none());
        assert!(detector.observe_round(true).is_none());
        assert!(detector.observe_round(false).is_none());
        assert!(detector.observe_round(false).is_none());
        assert!(detector.observe_round(false).is_some());
    }

    #[test]
    fn custom_limits_still_work() {
        let mut detector = StopLossDetector::with_limits(2, 2);
        detector.observe_tool_call("shell", "ls");
        assert!(detector.observe_tool_call("shell", "ls").is_some());
        assert!(detector.observe_round(false).is_none());
        assert!(detector.observe_round(false).is_some());
    }
}
