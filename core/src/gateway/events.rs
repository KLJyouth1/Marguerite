//! 事件推送：`events::Envelope` → WebSocket `event` 帧
//!
//! 网关为每个已认证连接订阅事件总线 `**`，把内核事件映射为
//! Marguerite 命名的事件帧（`session.event.<type>`），并按客户端协议
//! 要求携带从 1 递增的 `seq`（断档即触发客户端重连）。

use serde_json::{json, Value};

use crate::events::envelope::Envelope;

/// pyengine 侧车事件名透传
///
/// 侧车事件经 [`crate::pyengine::event_bridge`] 统一以 [`crate::events::envelope::EventType::Status`]
/// 进总线，原始事件名保存在 `payload.py_event`。若 `envelope_to_frame` 只看枚举
/// 类型，则**所有**侧车事件都会被拍平成 `session.event.status` —— 前端订阅的
/// `state_change` / `cron_result` / `task_group.*` 在双引擎模式下一条也收不到。
///
/// 只放行三类名字，防止侧车借此注入任意 WS 事件名：
/// - `session.event.<[a-z0-9_.]+>`
/// - 顶层白名单 [`PYENGINE_TOP_LEVEL_EVENTS`]（侧车真实发射、前端真实订阅）
///
/// ⚠️ 这个白名单**必须**覆盖侧车实际发射的每个顶层事件：先前只放行
/// `sessions.changed`，于是 `task.queued` / `task.running`（`task_runtime.py`）
/// 与 `session.epoch_changed`（`rpc_sessions.py`）全部被拍平成 `session.event.status`
/// —— 前端订阅着的泳道卡片、运行态与 epoch 边界一条也收不到。
///
/// payload 不是对象时桥接层不会注入 `py_event`，返回 `None` 并回退到原有映射。
fn pyengine_event_name(env: &Envelope) -> Option<String> {
    if !env.session.starts_with("pyengine.") {
        return None;
    }
    let raw = env.payload.get("py_event")?.as_str()?;
    let charset_ok = !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
    if !charset_ok {
        return None;
    }
    if let Some(name) = raw.strip_prefix("session.event.") {
        // 命名卫生：拒绝空尾、空段（`session.event..x`）与以点开头的段。
        // 这些名字前端不会订阅，放行只会扩大伪造事件面。
        let valid = !name.is_empty()
            && name.split('.').all(|segment| {
                !segment.is_empty()
                    && segment
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_alphanumeric() || c == '_')
                        .unwrap_or(false)
            });
        return valid.then(|| raw.to_string());
    }
    (PYENGINE_TOP_LEVEL_EVENTS.contains(&raw)).then(|| raw.to_string())
}

/// 侧车可以透传的**顶层**事件名（不使用 `session.event.*` 命名空间）。
///
/// 每一项都必须同时满足：pyengine 有真实发射点、webui 有真实订阅 ——
/// 由 `pyengine_event_subscriptions_match_across_languages` 守卫。
pub const PYENGINE_TOP_LEVEL_EVENTS: &[&str] = &[
    "sessions.changed",
    "task.queued",
    "task.running",
    // R1：终态任务事件。侧车 `task_runtime.py:4534` 以 `f"task.{status.value}"`
    // 发射 AgentTaskStatus 全部 8 个取值；只放行 queued/running 会让泳道永远
    // 停在 running，成功/失败/取消只能靠 30s 轮询兜底 —— 这是 11 类任务族
    // 「执行不可见」的系统性根因。每一项都必须在前端有真实订阅
    // （`useSessionListSubscription.ts`，由下方守卫逐条核）。
    "task.succeeded",
    "task.failed",
    "task.cancelled",
    "task.timeout",
    "task.abandoned",
    "task.budget_exhausted",
    "session.epoch_changed",
    // PY-03：审批事件由 `approval_events.py` 以 `<namespace>.approval.<event>`
    // 拼成顶层名发射；不在白名单时会被拍平成 `session.event.status`，前端
    // 一张审批卡都收不到（只能等轮询超时）。命名空间与生命周期与 Python 枚举一致。
    "exec.approval.requested",
    "exec.approval.updated",
    "exec.approval.resolved",
    "plugin.approval.requested",
    "plugin.approval.updated",
    "plugin.approval.resolved",
];

/// 把内核事件信封映射为 WS 事件帧
///
/// 事件名采用 `session.event.<type>` 命名空间（UI 的
/// `useChatRpcSubscriptions` 订阅同前缀）；payload 沿用信封负载，
/// meta 携带 session / ts / trace_id 便于前端归因。
pub fn envelope_to_frame(env: &Envelope, seq: u64) -> Value {
    let event = pyengine_event_name(env).unwrap_or_else(|| match env.r#type.as_str() {
        // 兼容前端事件命名：tool_call → tool_use_start（前端 Marguerite 契约）
        "tool_call" => "session.event.tool_use_start".to_string(),
        // 会话运行态变更：顶层事件名（前端 `useSessionListSubscription` 直接订阅
        // `sessions.changed`），不套 `session.event.*` 命名空间。
        "sessions_changed" => "sessions.changed".to_string(),
        // 产物登记/更新（Epic A R2）：顶层事件名 `artifact.updated`，不套 namespace。
        "artifact_updated" => "artifact.updated".to_string(),
        // 桌面动作完成（Epic C）：顶层事件名 `desktop.action_done`，不套 namespace。
        "desktop_action_done" => "desktop.action_done".to_string(),
        // 编排生命周期（R1b）：顶层名，前端 FleetView 直接订阅。
        "agent_started" => "agent.started".to_string(),
        "agent_stopped" => "agent.stopped".to_string(),
        // 鼠标集群轨迹帧：顶层名，agent-layer 覆盖层回放（不套 session.event.*）。
        "mouse_cluster" => "agent.cluster_frame".to_string(),
        other => format!("session.event.{other}"),
    });
    json!({
        "type": "event",
        "event": event,
        "payload": env.payload,
        "meta": {
            "session": env.session,
            "ts": env.ts.to_rfc3339(),
            "trace_id": env.trace_id,
            "v": env.v,
        },
        "seq": seq,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::envelope::{Envelope, EventType};
    use serde_json::json;

    #[test]
    fn test_envelope_to_frame_mapping() {
        let env = Envelope::new(EventType::ToolCall, json!({ "tool": "read_file" }), "ws.s1");
        let frame = envelope_to_frame(&env, 3);
        assert_eq!(frame["type"], "event");
        // WebUI 实际订阅 `session.event.tool_use_start`
        // （webui/src/composables/chat/useChatRpcSubscriptions.ts:60、
        //  useChatRpcEventHandlers.ts:452、types/rpc.ts:791），
        // 故信封 `tool_call` 经 envelope_to_frame 映射为该前端契约名。
        assert_eq!(frame["event"], "session.event.tool_use_start");
        assert_eq!(frame["seq"], 3);
        assert_eq!(frame["payload"]["tool"], "read_file");
        assert_eq!(frame["meta"]["session"], "ws.s1");
        assert!(frame["meta"]["ts"].is_string());
    }

    #[test]
    fn test_status_and_done_mapping() {
        let env = Envelope::mode_changed("core", "agent", "bloom");
        let frame = envelope_to_frame(&env, 1);
        assert_eq!(frame["event"], "session.event.status");
        assert_eq!(frame["payload"]["kind"], "mode.changed");
    }

    fn pyengine_envelope(py_event: Value, session: &str) -> Envelope {
        Envelope::new(
            EventType::Status,
            json!({ "py_event": py_event, "py_seq": 7, "py_meta": { "session": "s1" } }),
            session,
        )
    }

    /// W1：侧车的细分事件名必须原样到达前端，而不是被拍平成 status。
    #[test]
    fn pyengine_state_change_is_forwarded_verbatim() {
        let frame = envelope_to_frame(
            &pyengine_envelope(json!("session.event.state_change"), "pyengine.s1"),
            9,
        );
        assert_eq!(frame["event"], "session.event.state_change");
        assert_eq!(frame["payload"]["py_event"], "session.event.state_change");
        assert_eq!(frame["seq"], 9);
    }

    #[test]
    fn pyengine_cron_result_and_task_group_are_forwarded() {
        for name in [
            "session.event.cron_result",
            "session.event.task_group.waiting",
            "session.event.task_group.synthesizing",
            "session.event.task_group.done",
            "session.event.task_group.failed",
        ] {
            let frame = envelope_to_frame(&pyengine_envelope(json!(name), "pyengine.s1"), 1);
            assert_eq!(frame["event"], name, "{name} 必须原样透传");
        }
    }

    #[test]
    fn pyengine_sessions_changed_keeps_top_level_name() {
        let frame = envelope_to_frame(
            &pyengine_envelope(json!("sessions.changed"), "pyengine.global"),
            1,
        );
        assert_eq!(frame["event"], "sessions.changed");
    }

    /// 侧车真实发射的顶层事件必须原样到达前端（此前被拍平成 status）。
    #[test]
    fn pyengine_top_level_task_and_epoch_events_are_forwarded() {
        for name in ["task.queued", "task.running", "session.epoch_changed"] {
            let frame = envelope_to_frame(&pyengine_envelope(json!(name), "pyengine.s1"), 1);
            assert_eq!(frame["event"], name, "{name} 必须原样透传");
        }
    }

    /// 非法事件名绝不进入 WS 帧：回退到既有 status 映射（不 panic、不静默丢帧）。
    #[test]
    fn pyengine_illegal_event_name_falls_back_to_status() {
        for bad in [
            "session.event.x;drop",
            "session.event.UPPER",
            "session.event.",
            "session.event..dropped",
            "session.event.x..y",
            "session.event.\u{4e2d}\u{6587}",
            "artifact.updated",
            "",
        ] {
            let frame = envelope_to_frame(&pyengine_envelope(json!(bad), "pyengine.s1"), 1);
            assert_eq!(frame["event"], "session.event.status", "{bad:?} 必须被拒绝");
        }
    }

    /// 非 pyengine 会话即使带了 py_event 也不得改写事件名（Rust 引擎自身事件）。
    #[test]
    fn pyengine_non_pyengine_session_is_not_rewritten() {
        let env = pyengine_envelope(json!("session.event.state_change"), "ws.s1");
        assert_eq!(envelope_to_frame(&env, 1)["event"], "session.event.status");
    }

    /// 非对象 payload 不会被桥接层注入 py_event → 保持原有回退语义。
    #[test]
    fn pyengine_non_object_payload_falls_back() {
        let env = Envelope::new(EventType::Status, json!("raw-string"), "pyengine.s1");
        assert_eq!(envelope_to_frame(&env, 1)["event"], "session.event.status");
    }

    /// R1：侧车终态任务事件必须原样透传。此前白名单只有 queued/running，
    /// 其余被 `other => session.event.{other}` 拍平成 status —— 前端泳道
    /// 永远停在 running，成功/失败/取消只能靠轮询兜底。
    #[test]
    fn pyengine_terminal_task_events_are_forwarded() {
        for name in [
            "task.succeeded",
            "task.failed",
            "task.cancelled",
            "task.timeout",
            "task.abandoned",
            "task.budget_exhausted",
        ] {
            let frame = envelope_to_frame(&pyengine_envelope(json!(name), "pyengine.s1"), 1);
            assert_eq!(
                frame["event"], name,
                "{name} 被拍平，前端收不到终态，任务泳道永远停在 running"
            );
        }
    }

    /// R1b：编排事件是 Rust 自己发的顶层名，不能被 Status/Done 信封吞掉。
    #[test]
    fn agent_lifecycle_events_keep_top_level_names() {
        for (ty, expected) in [
            (EventType::AgentStarted, "agent.started"),
            (EventType::AgentStopped, "agent.stopped"),
        ] {
            let env = Envelope::new(ty, json!({ "agent": "a1" }), "ws.s1");
            assert_eq!(envelope_to_frame(&env, 1)["event"], expected);
        }
    }

    // ── W1.2 跨语言契约守卫 ──────────────────────────────────────────────
    // 前端订阅的事件名必须在 pyengine 有真实发射点，pyengine 的发射点也必须在
    // 前端有订阅。任一侧改名，这里立刻变红（include_str! 在编译期读取源码，
    // 不需要网络，也不会因 CWD 不同而漂移）。
    const PY_BOOT: &str = include_str!("../../../pyengine/src/opensquilla/gateway/boot.py");
    const PY_RPC_SESSIONS: &str =
        include_str!("../../../pyengine/src/opensquilla/gateway/rpc_sessions.py");
    const PY_BACKGROUND: &str =
        include_str!("../../../pyengine/src/opensquilla/gateway/background_completion.py");
    const PY_CHANNEL_DISPATCH: &str =
        include_str!("../../../pyengine/src/opensquilla/gateway/channel_dispatch.py");
    const PY_TYPES: &str = include_str!("../../../pyengine/src/opensquilla/engine/types.py");
    const PY_TASK_RUNTIME: &str =
        include_str!("../../../pyengine/src/opensquilla/gateway/task_runtime.py");
    // 侧车任务状态枚举的单一真源：`task.*` 事件名由 `f"task.{status.value}"` 拼出，
    // 所以这个枚举的取值集合就是终态事件名的集合。守卫必须逐值核，不能手抄名单。
    const PY_SESSION_MODELS: &str =
        include_str!("../../../pyengine/src/opensquilla/session/models.py");
    const WEBUI_SUBSCRIPTIONS: &str = concat!(
        include_str!("../../../webui/src/composables/chat/useChatRpcSubscriptions.ts"),
        // 审批事件（`exec/plugin.approval.*`）的真实订阅点在 `useChatApprovals.ts`，
        // 不在上表；守卫集合必须覆盖所有真实订阅文件，否则合法事件会被误判成
        // 「前端没有订阅」而被迫留在缺口清单里。
        include_str!("../../../webui/src/composables/chat/useChatApprovals.ts"),
        // R1：任务终态的真实订阅点在这里。此前守卫只嵌了上面两个文件，
        // 结构上不可能报出「侧车发 8 个、前端只收 2 个」这个缺口。
        include_str!("../../../webui/src/composables/useSessionListSubscription.ts"),
    );

    /// B2：审批事件是顶层名，必须原样透传，不能被拍平成 `session.event.status`。
    #[test]
    fn approval_top_level_events_are_not_flattened() {
        for name in [
            "exec.approval.requested",
            "exec.approval.updated",
            "exec.approval.resolved",
            "plugin.approval.requested",
            "plugin.approval.updated",
            "plugin.approval.resolved",
        ] {
            let env = pyengine_envelope(json!(name), "pyengine.s1");
            assert_eq!(
                envelope_to_frame(&env, 1)["event"],
                name,
                "{name} 被拍平成 session.event.status，前端将收不到审批卡"
            );
        }
    }

    #[test]
    fn pyengine_event_subscriptions_match_across_languages() {
        let cross_engine = [
            "session.event.state_change",
            "session.event.cron_result",
            "session.event.task_group.waiting",
            "session.event.task_group.synthesizing",
            "session.event.task_group.done",
            "session.event.task_group.failed",
            "session.event.run_heartbeat",
            "sessions.changed",
            "task.queued",
            "task.running",
            "session.epoch_changed",
        ];
        for name in cross_engine {
            let subscription = format!("'{name}'");
            assert!(
                WEBUI_SUBSCRIPTIONS.contains(subscription.as_str()),
                "前端 useChatRpcSubscriptions 必须订阅 {name}"
            );
        }

        // pyengine 发射点：字面量或 f-string（state_change 由事件 kind 派生）
        assert!(PY_BOOT.contains("\"session.event.cron_result\""));
        assert!(PY_BOOT.contains("\"sessions.changed\""));
        assert!(PY_CHANNEL_DISPATCH.contains("\"session.event.run_heartbeat\""));
        assert!(PY_BACKGROUND.contains("f\"session.event.task_group.{phase}\""));
        for phase in ["waiting", "synthesizing", "done", "failed"] {
            let call = format!("_emit(parent_session_key, \"{phase}\"");
            assert!(
                PY_BACKGROUND.contains(call.as_str()),
                "task_group.{phase} 缺少真实发射点"
            );
        }
        assert!(PY_RPC_SESSIONS.contains("f\"session.event.{event_kind}\""));
        assert!(PY_TYPES.contains("Literal[\"state_change\"]"));

        // 顶层白名单里的每一项都必须有真实发射点，否则就是「为不存在的事件
        // 扩大可伪造面」；反过来，侧车新增顶层事件而白名单漏了，也会在这里红。
        assert!(
            PY_TASK_RUNTIME.contains("\"task.queued\""),
            "task.queued 缺少真实发射点"
        );
        assert!(
            PY_TASK_RUNTIME.contains("\"task.running\""),
            "task.running 缺少真实发射点"
        );
        assert!(
            PY_RPC_SESSIONS.contains("\"session.epoch_changed\""),
            "session.epoch_changed 缺少真实发射点"
        );

        // R1 枚举驱动（不是手抄名单）：侧车 `AgentTaskStatus` 的发射口径是
        // `task_runtime.py` 的 `f"task.{status.value}"`，所以这个枚举每多一个取值，
        // 就多一个必须穿透白名单并在前端有订阅的顶层事件名。侧车将来加第 9 个
        // 状态而任一侧漏做，这里立刻红 —— 这正是此前「发 8 个、放行 2 个、订阅 2 个」
        // 能长期存活的缺口。
        assert!(
            PY_TASK_RUNTIME.contains("f\"task.{status.value}\""),
            "task.* 的 f-string 发射点消失了，守卫失去锚点"
        );
        for status in [
            "queued",
            "running",
            "succeeded",
            "failed",
            "cancelled",
            "timeout",
            "abandoned",
            "budget_exhausted",
        ] {
            assert!(
                PY_SESSION_MODELS.contains(&format!("= \"{status}\"")),
                "AgentTaskStatus.{status} 在侧车枚举里不存在，守卫名单已漂移"
            );
            let name = format!("task.{status}");
            assert!(
                PYENGINE_TOP_LEVEL_EVENTS.contains(&name.as_str()),
                "{name} 不在白名单，会被拍平成 session.event.status"
            );
            assert!(
                WEBUI_SUBSCRIPTIONS.contains(&format!("'{name}'")),
                "{name} 在前端没有订阅，放行它只会扩大伪造面"
            );
        }

        for name in PYENGINE_TOP_LEVEL_EVENTS {
            assert!(
                WEBUI_SUBSCRIPTIONS.contains(&format!("'{name}'")),
                "顶层白名单 {name} 在前端没有订阅，放行它只会扩大伪造面"
            );
        }
    }
}
