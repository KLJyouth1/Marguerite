//! 工具回合锚点：`session + 持久化回合序号`。
//!
//! # 为什么需要
//!
//! 工具失败防线的幂等键要求 `(session, turn, tool, args)` 四元组。聊天路径
//! 原先只有 `usage::SESSION` 这个 session 级 task-local，没有 turn 锚点，于是
//! 非幂等写只能按「新回合」保守重跑（安全，但同一回合内无法复用已完成结果）。
//!
//! 本模块提供**稳定、可复现、重启后仍能对上**的回合锚点：
//! - 序号来自 `sessions.db` 的 `session_messages` 里已落盘的 `role='user'` 条数；
//! - 每条用户消息一旦落盘，序号就固定；进程重启后同一会话重放仍得到同一个数；
//! - 只在网关 `chat.send` 的 user 消息**确认落盘后**才注入；拿不到时保持
//!   `usage::SESSION` 的旧降级行为（绝不伪造序号）。
//!
//! 任务作用域用 `tokio::task_local!`：跨 `await` 安全，并行会话互不串扰。
//! 注意 `tokio::spawn` **不继承** task-local，`ToolCycle::execute_parallel` 已在
//! spawn 前取出锚点并在子任务内重新 scope。

use std::future::Future;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnAnchor {
    /// 会话键（与 `sessions.db.session_id` 同源）。
    pub session: String,
    /// 稳定回合标记，形如 `turn-<user_message_count>`。
    pub turn: String,
}

tokio::task_local! {
    static TURN_ANCHOR: TurnAnchor;
}

impl TurnAnchor {
    /// 由已落盘的用户消息数构造；`0` 表示无法证明（返回 `None`，调用方应降级）。
    pub fn from_persisted_count(session: &str, user_turns: usize) -> Option<Self> {
        if user_turns == 0 || session.trim().is_empty() {
            return None;
        }
        Some(Self {
            session: session.to_string(),
            turn: format!("turn-{user_turns}"),
        })
    }
}

/// 在当前任务作用域内取锚点；未注入时返回 `None`（不伪造）。
pub fn current() -> Option<TurnAnchor> {
    TURN_ANCHOR.try_with(|anchor| anchor.clone()).ok()
}

/// 在指定作用域内运行 `fut`（供网关回合与并行工具任务使用）。
pub async fn scope<F: Future>(anchor: TurnAnchor, fut: F) -> F::Output {
    TURN_ANCHOR.scope(anchor, fut).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn anchor_is_visible_inside_scope_only() {
        let anchor = TurnAnchor::from_persisted_count("s1", 3).unwrap();
        assert_eq!(anchor.turn, "turn-3");
        assert_eq!(current(), None);
        scope(anchor.clone(), async {
            assert_eq!(current().as_ref(), Some(&anchor));
        })
        .await;
        assert_eq!(current(), None, "作用域结束后不得残留");
    }

    #[tokio::test]
    async fn zero_or_empty_is_no_anchor() {
        assert_eq!(TurnAnchor::from_persisted_count("s1", 0), None);
        assert_eq!(TurnAnchor::from_persisted_count("", 3), None);
        assert_eq!(
            TurnAnchor::from_persisted_count("s1", 2).unwrap().turn,
            "turn-2"
        );
    }
}
