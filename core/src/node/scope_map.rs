//! 设备令牌的**方法级**授权表：手机拿到令牌之后，到底能调哪些 RPC。
//!
//! # 为什么需要这一层
//!
//! [`NodeScope`] 一直只被 [`NodeRegistry::authorize`] 消费，而 `authorize` 在整个
//! 生产代码里只有**一个**调用点（`gateway::phone::progress`，要求 `Observe`）。
//! `/ws` 握手（`gateway::server::await_connect`）只验**网关主令牌**，于是设备令牌
//! 无论带什么作用域都进不了 RPC 面 —— 手机端 `Rpc.kt` 的模块头如实写下了这个缺口：
//! 「以设备令牌发起连接时预期收到 UNAUTHORIZED —— 这不是 bug，是要如实展示的服务端缺口」。
//!
//! 本模块补上「缺口」里**缺的那一半**：设备令牌可以进 `/ws`，但每个方法都要先过这张表。
//!
//! # 三条不可让的纪律
//!
//! 1. **默认拒绝（fail-closed）**：不在白名单里的方法，设备令牌一律
//!    [`DeviceMethodPolicy::Denied`]，**不**回落到最低作用域。新增 RPC 时忘记登记的后果
//!    是「手机调不到」（可发现、可修），而不是「手机悄悄拿到了没登记的权限」（不可发现）。
//! 2. **治理面不开放**：`node.*` 整族对设备令牌 [`DeviceMethodPolicy::Denied`]。
//!    签发配对码、撤销设备、**升级作用域**都只能由桌面主令牌发起 —— 否则一台
//!    `Observe` 设备可以自己把自己升成 `Command`，作用域分档就形同虚设。
//!    这条与 [`NodeRegistry::upgrade`] 注释里「只能由已鉴权的本机操作发起」是同一条约束。
//! 3. **表是唯一真源**：判定只在 [`device_method_policy`] 一处做。调用方不得自己
//!    写 `if method.starts_with(...)` 之类的第二套规则 —— 两套规则必然漂移，
//!    而漂移方向通常是「某处忘了收紧」。
//!
//! # 与 §4.4 硬约束第 8 条的对应
//!
//! 作用域不足时网关必须回 **403 + `ScopeMissing` 事件**，**不是 401**：401 在手机端
//! `Net.kt` 的分支语义里意味着「令牌失效，请重新配对」（会清掉本地令牌），而作用域
//! 缺失时重新配对毫无用处 —— 该做的是回到桌面把设备升档。

use super::NodeScope;

/// 设备令牌对某个 RPC 方法的准入结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceMethodPolicy {
    /// 设备令牌一律不可调用。**这是默认值。**
    Denied,
    /// 设备必须具备该作用域（含更高档，见 [`NodeScope`] 的包含关系）。
    Need(NodeScope),
}

/// 查表：设备令牌调用 `method` 需要什么。
///
/// **未登记的方法一律 [`DeviceMethodPolicy::Denied`]**（纪律 1）。
pub fn device_method_policy(method: &str) -> DeviceMethodPolicy {
    use DeviceMethodPolicy::{Denied, Need};
    use NodeScope::{Command, Interact, Observe};

    // 纪律 2：治理面整族不开放给设备令牌。
    // `node.pairing.issue` / `node.device.revoke` / `node.device.upgrade` 都在这一族里。
    if method.starts_with("node.") {
        return Denied;
    }

    match method {
        // ── Observe：纯读，不改任何状态 ──────────────────────────────
        // 手机端 `GatewayRpc` 现在就在调 mcp.servers.* / skills.list / skills.get，
        // 这些必须在只读档里，否则刚配对的手机连列表都拉不到。
        "mcp.servers.list"
        | "mcp.servers.status"
        | "mcp.tools.list"
        | "skills.list"
        | "skills.get"
        | "skills.search"
        | "skills.coverage"
        | "chat.history"
        | "sessions.list"
        | "sessions.get"
        | "sessions.insights"
        | "sessions.timeline"
        | "sessions.messages.snapshot"
        | "team.members"
        | "task.receipt"
        | "usage.query"
        | "usage.status"
        | "system.status"
        | "doctor.status"
        | "workspace.status"
        | "sandbox.status"
        | "models.list"
        | "experts.list"
        | "agents.list"
        | "agents.get"
        | "agent.roles.get"
        | "agent.selfcheck"
        | "memory.list"
        | "memory.search"
        | "memory.stats"
        | "memory.entries"
        | "memory.layers.status"
        | "memory.validate"
        | "governance.events"
        | "review.list"
        | "review.get"
        | "review.diff"
        | "blueprint.list"
        | "blueprint.get"
        | "cron.list"
        | "mode.get"
        | "mode.capabilities"
        | "config.get"
        | "config.plan.get"
        | "tools.catalog"
        | "tools.ledger.list"
        | "tools.patch.get"
        | "brain.status"
        | "capability.router.report"
        | "capability.router.usage"
        | "host.metrics"
        | "registry.status"
        | "selfevolve.status"
        | "tactics.catalog"
        | "rules.list"
        | "rules.get"
        | "context.references"
        | "session_refs.list"
        | "session_refs.get"
        | "session_refs.formats"
        // 模型档案只读列举（models.rs:274 只 load，不写盘）。
        | "models.profiles.list"
        // 提醒运行历史（methods.rs:3554 只 filter 已触发项，不改 store）。
        | "cron.runs"
        // 运行台账只读（liveness_rpc.rs:43/86/219）。
        | "run.liveness.list"
        | "run.liveness.get"
        | "run.selfcheck"
        // 检查点只读列举（checkpoint_rpc.rs:40）。
        | "tasks.checkpoint.list" => Need(Observe),

        // ── Interact：与助理互动，不产生对外副作用、不改配置 ──────────
        // `chat.send` 落在这一档而不是 Observe：见 §4.2.2 —— 与助理对话是「互动」，
        // 不是「读一屏快照」；`NodeScope::Interact` 的原注释（「能投喂/回应搭话，
        // 不开起任务的口子」）就是为它写的。
        "chat.send"
        | "chat.abort"
        | "chat.retry"
        | "sessions.create"
        | "sessions.steer.v2"
        | "sessions.messages.subscribe"
        | "sessions.messages.hydrate"
        | "memory.save"
        | "brain.interact" => Need(Interact),

        // ── Command：对外副作用 / 配置变更 / 不可逆动作 ───────────────
        // 这一档是「手机真的能替你动手」的部分，默认配对拿不到，
        // 必须由桌面显式 [`NodeRegistry::upgrade`] 升上来。
        "mcp.servers.setEnabled"
        | "mcp.servers.add"
        | "mcp.servers.remove"
        | "mcp.servers.probe"
        | "skills.setEnabled"
        | "skills.install"
        | "skills.create"
        | "skills.update"
        | "skills.uninstall"
        | "skills.reload"
        | "sessions.delete"
        | "sessions.export"
        | "sessions.import"
        | "sessions.timeline.revert"
        | "memory.delete"
        | "memory.lifecycle.maintain"
        | "review.start"
        | "review.resolve"
        | "blueprint.draft"
        | "blueprint.approve"
        | "blueprint.reject"
        | "blueprint.revise"
        | "mode.switch"
        | "agents.create"
        | "agents.update"
        | "agents.delete"
        | "agent.roles.set"
        | "tools.patch.set"
        | "tools.ledger.resolve"
        | "rules.save"
        | "rules.delete"
        | "config.plan.set"
        | "tactics.replay"
        | "tactics.simulate"
        | "packs.execute"
        | "models.local.start"
        | "models.local.stop"
        | "ops.inspect_process"
        | "ops.list_files"
        | "ops.tail_logs"
        // 切换主模型：镜像 config.yaml 并发布生效快照（models.rs:446）——配置变更。
        | "models.profiles.set_active"
        // 提醒写操作：create/update/remove 写 schedule store；run 还会写会话历史
        // （methods.rs:3306-3552，含 cancel_failed / delivery_failed 回滚语义）。
        | "cron.create"
        | "cron.update"
        | "cron.remove"
        | "cron.run"
        // 改 run 状态（retry/reassign/terminate，liveness_rpc.rs:108）。
        | "run.control"
        // 改 checkpoint 状态且不可逆（checkpoint_rpc.rs:73）。
        | "tasks.checkpoint.abandon" => Need(Command),

        // 纪律 1：未登记一律拒绝。
        _ => Denied,
    }
}

/// 设备实际持有的作用域是否满足 `need`。
///
/// `NodeScope` 的包含关系是 `Observe ⊂ Interact ⊂ Command`：拿到 `Command` 的设备
/// 天然能做 `Interact` 与 `Observe` 的事，反之不成立。台账里存的是**显式列表**
/// （[`NodeRegistry::upgrade`] 只保证 `Observe` 一定在），所以判定要按「最高档」
/// 折算，不能要求列表里字面包含 `need`。
pub fn scope_satisfies(held: &[NodeScope], need: NodeScope) -> bool {
    let rank = |s: NodeScope| match s {
        NodeScope::Observe => 0,
        NodeScope::Interact => 1,
        NodeScope::Command => 2,
    };
    // 空列表 = 这台设备一个作用域都没拿到。旧实现用 `unwrap_or(0)` 把「什么都没有」
    // 折算成 Observe 档，于是一台零作用域的设备能读走所有只读方法 —— 授权面被凭空放大。
    let Some(top) = held.iter().map(|s| rank(*s)).max() else {
        return false;
    };
    top >= rank(need)
}

/// 角色预设：把「这台设备是观察者还是操作员」翻译成作用域列表。
///
/// 依据 `h4dex/opc-nexus`（244★ / MIT）的 viewer / operator 两档 + 一次性配对码。
/// 预设只是**签发时的便利**，台账里存的仍是显式作用域列表 —— 升级/降级走
/// [`NodeRegistry::upgrade`]，与预设无关。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRole {
    /// 只读：看得到工牌 / 最近任务 / 产物，不能对话也不能派工。
    Viewer,
    /// 可对话：能投喂与回应，但起不了任务。
    Collaborator,
    /// 操作员：三档全开，能替你动手。
    Operator,
}

impl DeviceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceRole::Viewer => "viewer",
            DeviceRole::Collaborator => "collaborator",
            DeviceRole::Operator => "operator",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "viewer" | "observe" | "readonly" => Some(DeviceRole::Viewer),
            "collaborator" | "interact" => Some(DeviceRole::Collaborator),
            "operator" | "command" => Some(DeviceRole::Operator),
            _ => None,
        }
    }

    pub fn scopes(self) -> Vec<NodeScope> {
        match self {
            DeviceRole::Viewer => vec![NodeScope::Observe],
            DeviceRole::Collaborator => vec![NodeScope::Observe, NodeScope::Interact],
            DeviceRole::Operator => {
                vec![NodeScope::Observe, NodeScope::Interact, NodeScope::Command]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unregistered_method_is_denied_not_lowest_scope() {
        // 纪律 1：未登记不能回落到 Observe，否则新增 RPC 会静默对手机开放。
        assert_eq!(
            device_method_policy("some.brand.new.method"),
            DeviceMethodPolicy::Denied
        );
        assert_eq!(device_method_policy(""), DeviceMethodPolicy::Denied);
    }

    #[test]
    fn governance_family_is_closed_to_devices() {
        // 纪律 2：一台 Observe 设备绝不能自己升成 Command。
        for m in [
            "node.pairing.issue",
            "node.devices.list",
            "node.device.revoke",
            "node.device.upgrade",
            "node.anything.future",
        ] {
            assert_eq!(
                device_method_policy(m),
                DeviceMethodPolicy::Denied,
                "{m} 必须对设备关闭"
            );
        }
    }

    #[test]
    fn chat_send_needs_interact_not_observe() {
        assert_eq!(
            device_method_policy("chat.send"),
            DeviceMethodPolicy::Need(NodeScope::Interact)
        );
    }

    #[test]
    fn side_effecting_methods_need_command() {
        for m in [
            "skills.install",
            "mcp.servers.add",
            "sessions.delete",
            "packs.execute",
        ] {
            assert_eq!(
                device_method_policy(m),
                DeviceMethodPolicy::Need(NodeScope::Command),
                "{m} 有对外副作用，必须 Command"
            );
        }
    }

    #[test]
    fn mobile_current_calls_are_reachable_at_observe() {
        // 手机端 GatewayRpc 现在就在调这三条；它们若不在 Observe 档，
        // 刚配对的手机连列表都拉不到。
        for m in [
            "mcp.servers.list",
            "mcp.servers.status",
            "mcp.tools.list",
            "skills.list",
            "skills.get",
        ] {
            assert_eq!(
                device_method_policy(m),
                DeviceMethodPolicy::Need(NodeScope::Observe),
                "{m} 是只读拉取，必须 Observe 可达"
            );
        }
    }

    #[test]
    fn scope_satisfies_uses_highest_held_rank() {
        assert!(scope_satisfies(&[NodeScope::Command], NodeScope::Observe));
        assert!(scope_satisfies(&[NodeScope::Command], NodeScope::Interact));
        assert!(scope_satisfies(&[NodeScope::Command], NodeScope::Command));
        assert!(scope_satisfies(
            &[NodeScope::Observe, NodeScope::Interact],
            NodeScope::Observe
        ));
        assert!(!scope_satisfies(
            &[NodeScope::Observe, NodeScope::Interact],
            NodeScope::Command
        ));
        assert!(!scope_satisfies(&[NodeScope::Observe], NodeScope::Interact));
        assert!(!scope_satisfies(&[], NodeScope::Observe));
    }

    #[test]
    fn role_presets_are_ordered_and_always_include_observe() {
        for role in [
            DeviceRole::Viewer,
            DeviceRole::Collaborator,
            DeviceRole::Operator,
        ] {
            assert!(
                role.scopes().contains(&NodeScope::Observe),
                "{role:?} 必须含 Observe 底座"
            );
        }
        assert_eq!(DeviceRole::Viewer.scopes().len(), 1);
        assert_eq!(DeviceRole::Operator.scopes().len(), 3);
        // 角色名可往返。
        for role in [
            DeviceRole::Viewer,
            DeviceRole::Collaborator,
            DeviceRole::Operator,
        ] {
            assert_eq!(DeviceRole::parse(role.as_str()), Some(role));
        }
        assert_eq!(DeviceRole::parse("nonsense"), None);
    }
}
