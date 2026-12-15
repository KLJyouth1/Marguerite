//! bot 作为一等实体：会话 / 记忆 / 定时任务的归属与隔离。
//!
//! 参考 Rakazo `Bot → Thread(@unique) → MemoryDocument(botId) → Routine(botId)`
//! 与 OpenMausBot `BotRecord + workspaces/<bot>` 的最小数据层落地：
//! - 归属：`sessions.agent_id`、`long_term_memory.agent_id`、
//!   `short_term_sessions.agent_id`、`experience_ledger.agent_id`、
//!   `reminders.agent_id`（全部可空，NULL = 无 bot 的旧数据/共享数据）。
//! - 隔离：检索按 [`RecallScope`] 过滤；bot 只看到「自己的 + NULL 旧数据」，
//!   无 bot 上下文只看到 NULL 旧数据（与迁移前结果逐条一致）。
//! - 工作区：`data_dir/workspaces/<bot>`，路径经 `tools::fs_path::safe_resolve`
//!   组件级校验，`../` 与绝对路径逃逸一律拒绝。
//! - 迁移：见 [`migration`]；所有迁移只增列，重复执行为 `Skipped`。

pub mod migration;
pub mod workspace;

use serde_json::Value;

/// 记忆检索的作用域。
///
/// 语义刻意的不对称（这是隔离与兼容同时成立的关键）：
/// - [`RecallScope::Legacy`]（没有 bot 概念的旧会话）只召回 `agent_id IS NULL`
///   的行 —— 迁移前所有行都是 NULL，所以检索结果与迁移前逐条一致；
/// - [`RecallScope::Bot`] 召回 `agent_id IS NULL OR = 本 bot` —— 旧共享数据继续
///   可用，但**永远看不到别的 bot**。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecallScope<'a> {
    Legacy,
    Bot(&'a str),
}

impl<'a> RecallScope<'a> {
    /// 由「会话归属」构造：`None` → Legacy；`Some(id)` → Bot(id)。
    pub fn from_owner(owner: Option<&'a str>) -> Self {
        match owner.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => RecallScope::Bot(id),
            None => RecallScope::Legacy,
        }
    }

    /// 当前作用域的 bot id（Legacy 为 None）。
    pub fn owner(&self) -> Option<&'a str> {
        match self {
            RecallScope::Legacy => None,
            RecallScope::Bot(id) => Some(*id),
        }
    }

    /// 某行（`Option<agent_id>`）是否属于本作用域。
    pub fn includes(&self, row_agent: Option<&str>) -> bool {
        let row_agent = row_agent.map(str::trim).filter(|s| !s.is_empty());
        match (self, row_agent) {
            (_, None) => true, // NULL = 旧共享数据，两种作用域都可见
            (RecallScope::Legacy, Some(_)) => false,
            (RecallScope::Bot(me), Some(id)) => id == *me,
        }
    }
}

/// 从会话 key 解析 bot id（`agent:<id>:...`）；不是 bot 会话返回 `None`。
///
/// 与 `agent::store::agent_id_from_session` 同一口径；本模块独立实现是为了让
/// 数据层（`memory` / `schedule`）不反向依赖 agent 台账。
pub fn agent_id_from_session_key(session: &str) -> Option<&str> {
    session
        .strip_prefix("agent:")?
        .split(':')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// 解析会话的 bot 归属：显式登记的归属优先，其次按 `agent:<id>:` 键推导。
///
/// 只解析、不写库 —— 旧会话不会被「顺手塞给某个默认 bot」。
pub fn session_agent_id(session: &str, stored_owner: Option<&str>) -> Option<String> {
    stored_owner
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| agent_id_from_session_key(session).map(str::to_string))
}

/// 从 RPC 参数解析记忆归属：显式 `agentId`/`agent_id` 优先，其次按 `sessionKey`
/// 的 `agent:<id>:` 键推导；都没有 = 无 bot 上下文（Legacy）。
pub fn owner_from_params(params: &Value) -> Option<String> {
    params
        .get("agentId")
        .or_else(|| params.get("agent_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            params
                .get("sessionKey")
                .or_else(|| params.get("session_key"))
                .and_then(Value::as_str)
                .and_then(agent_id_from_session_key)
                .map(str::to_string)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_scope_only_sees_null_owner() {
        let scope = RecallScope::Legacy;
        assert!(scope.includes(None));
        assert!(!scope.includes(Some("bot-a")));
        assert!(
            scope.includes(Some("")),
            "空串按「无归属」处理（否则这类脏数据会两边都不可见）"
        );
    }

    #[test]
    fn bot_scope_sees_own_and_shared_but_never_another_bot() {
        let scope = RecallScope::Bot("bot-a");
        assert!(scope.includes(None), "旧共享数据必须继续可见");
        assert!(scope.includes(Some("bot-a")));
        assert!(!scope.includes(Some("bot-b")));
        assert!(scope.includes(Some("")), "空串按「无归属」处理");
    }

    #[test]
    fn session_key_parsing_is_strict() {
        assert_eq!(
            agent_id_from_session_key("agent:main:webchat:x"),
            Some("main")
        );
        assert_eq!(agent_id_from_session_key("agent::webchat:x"), None);
        assert_eq!(agent_id_from_session_key("ws.plain"), None);
        assert_eq!(
            session_agent_id("agent:code-engineer:webchat:1", None).as_deref(),
            Some("code-engineer")
        );
        assert_eq!(
            session_agent_id("plain-session", Some("bot-a")).as_deref(),
            Some("bot-a"),
            "显式登记优先于键推导"
        );
        assert_eq!(session_agent_id("plain-session", None), None);
    }
}
