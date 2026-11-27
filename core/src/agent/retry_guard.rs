//! 模型回合重试的**副作用边界**（纯函数）。
//!
//! # 要回答的问题
//!
//! 「网络抖一下就把整个模型回合重发一次」听起来无害，但重发的回合可能已经
//! 解析出工具调用；如果那些调用已经执行过，重发就会让它们**再执行一遍**。
//! 流式回路的旧判据只有 `tool_calls.is_empty()`（本轮解析到的调用数为 0），
//! 它没有覆盖「本回合已有执行结果」（断点续跑批次）这一情形，判据也散落在
//! 两个错误分支里，改一处漏一处不会有人发现。
//!
//! 本模块把判据收敛成一个可单测的函数：
//! - **只要本回合已经执行过任何工具调用 → 不允许重试模型回合**；
//! - **只要本回合已经解析出工具调用 → 不允许重试**（即使还没执行，重发会让
//!   模型重新决定调用什么，造成调用 id / 参数漂移，无法与既有结果对账）；
//! - 两者都为 0（纯文本阶段中断）→ 允许重试，此时没有任何外部副作用。
//!
//! 这不是「加一个开关」，而是把隐式保证变成**可回归的不变量**：删掉任一条件，
//! 本模块的单测会红。

/// 回合重试裁决。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundRetry {
    /// 纯文本阶段中断：没有解析出工具调用，也没有执行结果，可安全重试。
    Allowed,
    /// 已解析出工具调用：重发会让模型重新决定调用（id/参数漂移）。
    BlockedByParsedCalls,
    /// 已有工具执行结果：重发会让已完成的副作用再发生一次。
    BlockedByExecutedResults,
}

impl RoundRetry {
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }

    /// 稳定原因串（日志/事件用；不解析文案）。
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Allowed => "no_side_effects_yet",
            Self::BlockedByParsedCalls => "tool_calls_parsed",
            Self::BlockedByExecutedResults => "tool_results_executed",
        }
    }
}

/// 判定本回合能否重发模型请求。
///
/// `parsed_calls`：本回合从流里解析出的工具调用数；
/// `executed_results`：本回合已回填的工具结果数（含断点续跑恢复的已完成结果）。
pub const fn model_round_retry(parsed_calls: usize, executed_results: usize) -> RoundRetry {
    if executed_results > 0 {
        RoundRetry::BlockedByExecutedResults
    } else if parsed_calls > 0 {
        RoundRetry::BlockedByParsedCalls
    } else {
        RoundRetry::Allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_text_interruption_is_retryable() {
        assert_eq!(model_round_retry(0, 0), RoundRetry::Allowed);
        assert!(model_round_retry(0, 0).is_allowed());
    }

    #[test]
    fn parsed_tool_calls_block_retry_even_before_execution() {
        let gate = model_round_retry(2, 0);
        assert!(!gate.is_allowed());
        assert_eq!(gate.reason(), "tool_calls_parsed");
    }

    #[test]
    fn executed_results_block_retry_regardless_of_parsed_count() {
        let gate = model_round_retry(0, 1);
        assert!(!gate.is_allowed());
        assert_eq!(gate.reason(), "tool_results_executed");
        assert_eq!(model_round_retry(3, 2).reason(), "tool_results_executed");
    }
}
