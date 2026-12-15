//! 审批门控（v2 工作台）
//!
//! 危险操作（写文件/执行/出网/桌面控制）的统一审批闸口：
//! - **多个挂起审批可同时存在**：每个 pending 有自己的 id / 超时 / 归属
//!   （会话 / 回合 / 任务），裁决一个不影响其它 pending；
//! - 超时未响应按 DENY（fail-closed）；
//! - 非交互路径（CLI 脚本 / 无确认通道）默认拒绝；
//! - 「要不要弹审批」由 [`crate::guard::approval_policy`] 的规则表判定，
//!   本模块只负责挂起轨道与裁决语义，不内嵌工具黑名单。

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::events::{Envelope, EventType};

/// 风险等级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    /// 低风险（只读/无害）
    #[default]
    Low,
    /// 中风险（写操作）
    Medium,
    /// 高风险（破坏性/出网）
    High,
}

/// 审批/权限预设的来源（对齐上游 PR #2608 `permission/preset` 的
/// `origin: default | selection | inferred` 溯源语义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalOrigin {
    /// 内置默认预设（未经用户选择）
    #[default]
    Default,
    /// 用户显式选择（模式切换 / 目录覆盖规格）
    Selection,
    /// 启发式推断
    Inferred,
}

impl ApprovalOrigin {
    /// 小写名（wire 值）。
    pub fn as_str(&self) -> &'static str {
        match self {
            ApprovalOrigin::Default => "default",
            ApprovalOrigin::Selection => "selection",
            ApprovalOrigin::Inferred => "inferred",
        }
    }
}

/// 挂起中的审批
#[derive(Debug, Clone)]
pub struct PendingApproval {
    /// 审批 ID
    pub id: String,
    /// 目标工具名
    pub tool: String,
    /// 参数（JSON 字符串，简化传递）
    pub args: String,
    /// 风险等级
    pub risk: RiskLevel,
    /// 权限预设来源（default / selection / inferred）
    pub origin: ApprovalOrigin,
    /// 挂起时间
    pub created_at: Instant,
    /// 本 pending 自己的超时（独立计时，不随其它 pending 变化）
    pub timeout: Duration,
    /// 本 pending 挂起时宿主是否可裁决。
    ///
    /// **必须逐条快照**：此前是 gate 级 `AtomicBool`，并发下调一次
    /// `set_interactive(false)` 会把同一门上其它会话的 pending 一起判死。
    pub interactive: bool,
    /// 归属会话
    pub session: Option<String>,
    /// 归属回合（一次用户回合/一次 chat.send）
    pub turn: Option<String>,
    /// 归属任务（长任务 / 编队 run / 计划 run）
    pub task: Option<String>,
    /// 是否无人值守上下文
    pub unattended: bool,
    /// 命中的策略规则 id（解释「为什么弹这张卡」）
    pub policy_rule: Option<String>,
    /// 策略解释
    pub policy_reason: Option<String>,
}

impl PendingApproval {
    /// 是否已超出本 pending 自己的超时。
    pub fn expired(&self) -> bool {
        self.created_at.elapsed() > self.timeout
    }
}

/// 一次审批请求的完整规格（策略判定完成后构造）。
#[derive(Debug, Clone, Default)]
pub struct ApprovalRequest {
    /// 工具名
    pub tool: String,
    /// 参数 JSON 字符串
    pub args: String,
    /// 风险等级
    pub risk: RiskLevel,
    /// 权限预设来源
    pub origin: ApprovalOrigin,
    /// 归属会话
    pub session: Option<String>,
    /// 归属回合
    pub turn: Option<String>,
    /// 归属任务
    pub task: Option<String>,
    /// 无人值守上下文
    pub unattended: bool,
    /// 本 pending 是否可裁决；`None` = 沿用门级默认
    pub interactive: Option<bool>,
    /// 本 pending 的超时；`None` = 沿用门级默认
    pub timeout: Option<Duration>,
    /// 命中的策略规则 id
    pub policy_rule: Option<String>,
    /// 策略解释
    pub policy_reason: Option<String>,
}

/// 审批结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalOutcome {
    /// 已批准
    Approved,
    /// 已拒绝
    Denied,
    /// 仍在等待
    Pending,
    /// 超时（按拒绝处理）
    Timeout,
}

/// 保留的最近裁决结果条数上限（防止长期运行进程无限增长）。
const MAX_RECORDED_RESULTS: usize = 64;

/// 审批门控
///
/// 管理**多条**并行挂起审批，提供批准/拒绝/取消/超时判定。
/// `interactive` 是新建请求的默认值：非交互时新请求直接按拒绝处理；
/// 已挂起的 pending 保留自己挂起时刻的快照值（见 [`PendingApproval::interactive`]）。
pub struct ApprovalGate {
    pending: Mutex<Vec<PendingApproval>>,
    /// 最近裁决结果（id → outcome），供等待方跨轮询复查
    result: Mutex<Vec<(String, ApprovalOutcome)>>,
    /// 已「到期暂停」的挂起项 id：交互会话里到期不等于拒绝，
    /// 这些项保留在 `pending` 中等待晚到裁决（见 [`ApprovalGate::wait`]）。
    paused: Mutex<HashSet<String>>,
    /// 裁决唤醒通道：版本号单调递增，等待方订阅后无需轮询。
    ///
    /// **唯一的自增点必须是 [`ApprovalGate::record`]**：它是全部终态的落库点
    /// （approve / deny / resolve / 超时 / 非交互 / 未知 id 都走这里）。把自增散到
    /// 三个裁决方法里会得到多份唤醒语义，后续审批 bug 无法定位。
    wake: tokio::sync::watch::Sender<u64>,
    timeout: Duration,
    interactive: AtomicBool,
    /// 交互会话到期时是否「暂停」而非 fail-closed。
    ///
    /// 生产默认开启；`cfg(test)` 默认关闭 —— 测试进程没有真人裁决，
    /// 开启会让「等晚到裁决」的用例永久挂起（与 `agent_gate()` 的 10ms
    /// 测试超时同因）。需要验证暂停路径的用例显式
    /// [`ApprovalGate::set_pause_on_expiry`]。
    pause_on_expiry: AtomicBool,
}

impl ApprovalGate {
    /// 创建审批门控
    pub fn new(timeout: Duration) -> Self {
        Self {
            pending: Mutex::new(Vec::new()),
            result: Mutex::new(Vec::new()),
            paused: Mutex::new(HashSet::new()),
            wake: tokio::sync::watch::channel(0).0,
            timeout,
            interactive: AtomicBool::new(true),
            pause_on_expiry: AtomicBool::new(!cfg!(test)),
        }
    }

    /// 设置交互会话到期是否改为「暂停等晚到裁决」（生产默认开启）。
    pub fn set_pause_on_expiry(&self, enabled: bool) {
        self.pause_on_expiry.store(enabled, Ordering::SeqCst);
    }

    /// 到期暂停是否开启。
    pub fn pause_on_expiry(&self) -> bool {
        self.pause_on_expiry.load(Ordering::SeqCst)
    }

    /// 记录消费结果（保留最近 [`MAX_RECORDED_RESULTS`] 条），并唤醒所有等待方。
    ///
    /// 唤醒只在这里发：`send_replace` 即使当前没有订阅者也不失败；等待方
    /// 「先订阅、再查结果」的顺序保证不会丢唤醒（见 [`ApprovalGate::wait`]）。
    fn record(&self, id: &str, o: ApprovalOutcome) {
        // 终态落库即解除「到期暂停」：暂停项之后只可能被裁决或作废，
        // 不清理会让 `paused` 集合长期增长（按 id 字符串泄漏）。
        self.paused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        {
            let mut results = self.result.lock().unwrap_or_else(|e| e.into_inner());
            results.push((id.to_string(), o));
            if results.len() > MAX_RECORDED_RESULTS {
                let drop_count = results.len() - MAX_RECORDED_RESULTS;
                results.drain(0..drop_count);
            }
        }
        // 先释放 borrow 的读锁再 send_replace：send_replace 要拿写锁，同一线程
        // 持有读锁会自锁。
        let next = {
            let current = *self.wake.borrow();
            current.wrapping_add(1)
        };
        self.wake.send_replace(next);
    }

    /// 该 pending 是否已被「到期暂停」。
    fn is_paused(&self, id: &str) -> bool {
        self.paused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(id)
    }

    /// 本条 pending 是否已到期且**未被暂停**（暂停 = 交互会话等晚到裁决）。
    fn dead(&self, pending: &PendingApproval) -> bool {
        !self.is_paused(&pending.id) && pending.expired()
    }

    /// 到期暂停：保留挂起项，等待晚到裁决。返回是否成功标记。
    fn pause(&self, id: &str) -> bool {
        let guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pending) = guard.iter().find(|p| p.id == id) else {
            return false;
        };
        if !pending.interactive {
            return false;
        }
        self.paused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_string());
        true
    }

    /// 解除暂停（宿主/会话不再交互时恢复 fail-closed 口径）。
    fn resume(&self, id: &str) {
        self.paused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
    }

    /// 到期暂停时发一条 `blocked` 状态帧（复用 [`EventType::Status`]，
    /// `blockedOn.code = "await_approval"`），让前端知道「在等你裁决」而不是失败。
    fn notify_paused(&self, pending: &PendingApproval) {
        let Some(bus) = crate::events::global_bus() else {
            return;
        };
        let session = pending.session.clone().unwrap_or_default();
        bus.publish(Envelope::new(
            EventType::Status,
            serde_json::json!({
                "kind": "blocked",
                "turn": pending.turn,
                "task": pending.task,
                "session_key": pending.session,
                "approval_id": pending.id,
                "tool": pending.tool,
                "timeout_secs": pending.timeout.as_secs(),
                "blockedOn": {
                    "code": "await_approval",
                    "params": { "approval_id": pending.id, "tool": pending.tool },
                },
                "message": "审批已到期，但当前是交互会话：回合已暂停（不算失败），等待你的裁决。",
                "source": "guard.approval",
            }),
            session.as_str(),
        ));
    }

    /// 查询已记录的结果。
    fn recorded(&self, id: &str) -> Option<ApprovalOutcome> {
        let results = self.result.lock().unwrap_or_else(|e| e.into_inner());
        results
            .iter()
            .rev()
            .find(|(rid, _)| rid == id)
            .map(|(_, outcome)| *outcome)
    }

    /// 设置是否处于交互模式（仅影响**之后**新建的 pending；非交互路径 fail-closed）
    pub fn set_interactive(&self, interactive: bool) {
        self.interactive.store(interactive, Ordering::SeqCst);
    }

    /// 是否处于交互模式
    pub fn is_interactive(&self) -> bool {
        self.interactive.load(Ordering::SeqCst)
    }

    /// 挂起一个审批请求（权限预设来源 = [`ApprovalOrigin::Default`]）。
    pub fn request(&self, tool: &str, args: String, risk: RiskLevel) -> PendingApproval {
        self.request_with_origin(tool, args, risk, ApprovalOrigin::default())
    }

    /// 挂起一个审批请求，显式标注权限预设来源（上游 PR #2608 溯源语义）。
    pub fn request_with_origin(
        &self,
        tool: &str,
        args: String,
        risk: RiskLevel,
        origin: ApprovalOrigin,
    ) -> PendingApproval {
        self.request_with(ApprovalRequest {
            tool: tool.to_string(),
            args,
            risk,
            origin,
            ..Default::default()
        })
    }

    /// 按完整规格挂起审批（多 pending 并存，不再有「已有挂起项」失败分支）。
    pub fn request_with(&self, req: ApprovalRequest) -> PendingApproval {
        let approval = PendingApproval {
            id: format!("ap_{}", uuid::Uuid::new_v4()),
            tool: req.tool,
            args: req.args,
            risk: req.risk,
            origin: req.origin,
            created_at: Instant::now(),
            timeout: req.timeout.unwrap_or(self.timeout),
            interactive: req.interactive.unwrap_or_else(|| self.is_interactive()),
            session: req.session,
            turn: req.turn,
            task: req.task,
            unattended: req.unattended,
            policy_rule: req.policy_rule,
            policy_reason: req.policy_reason,
        };
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(approval.clone());
        approval
    }

    /// 当前第一条**未超时**的挂起审批（兼容旧调用方的「拿一条来裁决」用法）。
    ///
    /// 已超时的项不再算「挂起」：按 fail-closed 它们已是终态，继续返回会让
    /// 自动裁决循环反复拿到一条批不掉的老记录。
    pub fn pending(&self) -> Option<PendingApproval> {
        self.live_pendings().into_iter().next()
    }

    /// 全部挂起项（含已超时但尚未被消费的；只读，不改状态）。
    pub fn pending_all(&self) -> Vec<PendingApproval> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 当前**未超时**（或到期但已暂停等晚到裁决）的挂起审批（只读，不改变门控状态）。
    ///
    /// 与 [`ApprovalGate::outcome`] 的分工：`outcome` 是**消费式**查询 —— 非交互模式直接
    /// 判 `Denied`、超时推进为 `Timeout`，都会改写状态；清单类只读接口（WebUI 快照）不能
    /// 走它，否则「看一眼列表」就把待裁决项判掉了。
    pub fn live_pendings(&self) -> Vec<PendingApproval> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|p| !self.dead(p))
            .cloned()
            .collect()
    }

    /// 当前挂起且**未超时**的第一条审批（兼容旧接口）。
    pub fn live_pending(&self) -> Option<PendingApproval> {
        self.live_pendings().into_iter().next()
    }

    /// 批准指定审批（仅当 ID 匹配且未超时；到期暂停的项仍可被晚到裁决批准）
    pub fn approve(&self, id: &str) -> bool {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = guard.iter().position(|p| p.id == id) else {
            return false;
        };
        if self.dead(&guard[index]) {
            return false;
        }
        guard.remove(index);
        drop(guard);
        self.record(id, ApprovalOutcome::Approved);
        true
    }

    /// 拒绝指定审批（仅当 ID 匹配）
    pub fn deny(&self, id: &str) -> bool {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = guard.iter().position(|p| p.id == id) else {
            return false;
        };
        guard.remove(index);
        drop(guard);
        self.record(id, ApprovalOutcome::Denied);
        true
    }

    /// 直接裁定指定审批（供 TUI 内联审批框等外部裁决通道使用）
    ///
    /// 与 [`ApprovalGate::approve`] / [`ApprovalGate::deny`] 不同，本方法允许显式传入
    /// 任意 [`ApprovalOutcome`]。当 ID 匹配且挂起审批未超时时生效；已超时（且未处于
    /// 到期暂停）的挂起审批一律按 [`ApprovalOutcome::Timeout`] 处理（忽略外部传入的
    /// 非超时结果），保持 fail-closed。到期暂停的项接受晚到裁决。
    /// 返回是否成功裁定（ID 不匹配或不存在挂起审批时为 `false`）。
    pub fn resolve(&self, id: &str, outcome: ApprovalOutcome) -> bool {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = guard.iter().position(|p| p.id == id) else {
            return false;
        };
        let effective = if self.dead(&guard[index]) {
            ApprovalOutcome::Timeout
        } else {
            outcome
        };
        guard.remove(index);
        drop(guard);
        self.record(id, effective);
        true
    }

    /// 当前审批门的**默认**超时时长（供事件载荷给出明确的截止时间，不另造第二份配置）。
    ///
    /// 单个 pending 的真实超时见 [`PendingApproval::timeout`]。
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// 作废当前全部挂起审批（模式切换时调用）。
    ///
    /// 逐条落 `Denied` 终态再清空：等待方在 [`ApprovalGate::wait`] 里只认
    /// [`ApprovalGate::record`] 的唤醒，若只 `clear()` 不落结果，等待方会白等到
    /// 超时；而 `outcome()` 对「不存在的 id」本来就判 `Denied`，逐条落库不改变语义。
    pub fn cancel_pending(&self) {
        let ids: Vec<String> = {
            let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            let ids = guard.iter().map(|p| p.id.clone()).collect();
            guard.clear();
            ids
        };
        for id in ids {
            self.record(&id, ApprovalOutcome::Denied);
        }
    }

    /// 查询审批结果（消费式：Approved/Denied/Timeout 后清除该 pending；结果可复查）
    ///
    /// 非交互模式：该 pending 若在挂起时不可裁决，直接按 `Denied` 处理（fail-closed）。
    pub fn outcome(&self, id: &str) -> ApprovalOutcome {
        // 已记录的结果优先（等待方可跨轮询复查）
        if let Some(outcome) = self.recorded(id) {
            return outcome;
        }
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = guard.iter().position(|p| p.id == id) else {
            drop(guard);
            self.record(id, ApprovalOutcome::Denied);
            return ApprovalOutcome::Denied;
        };
        if !guard[index].interactive {
            guard.remove(index);
            drop(guard);
            self.record(id, ApprovalOutcome::Denied);
            return ApprovalOutcome::Denied;
        }
        if self.dead(&guard[index]) {
            guard.remove(index);
            drop(guard);
            self.record(id, ApprovalOutcome::Timeout);
            return ApprovalOutcome::Timeout;
        }
        ApprovalOutcome::Pending
    }

    /// 等待挂起审批的终态，**不做轮询**。
    ///
    /// 结果语义与 [`ApprovalGate::outcome`] 一致（非交互 fail-closed、未知 id
    /// `Denied`），唯一区别是**交互会话中的到期**：人还没裁决时回合不能报失败，
    /// 因此到期改为「暂停」—— 挂起项保留、发一条 `blocked` 状态帧
    /// （`blockedOn.code = "await_approval"`），继续等晚到裁决；宿主/会话变成
    /// 非交互时才恢复 fail-closed（`Timeout`）。
    /// - 裁决一落库，[`ApprovalGate::record`] 递增 `wake` 版本，这里立刻返回；
    /// - 到期用 `tokio::time::sleep` 精确睡到 `created_at + timeout`，不空转。
    ///
    /// 三个审批入口（agent 工具回路 / 链式执行器 / 计划闸门）必须共用本函数，
    /// 不许各留一份自造轮询。
    pub async fn wait(&self, pending: &PendingApproval) -> ApprovalOutcome {
        loop {
            // 先订阅、再查结果：若 record 落在「查结果」之后、「await changed」之前，
            // watch 的版本已经变化，`changed()` 会立即返回，不会丢唤醒。
            let mut rx = self.wake.subscribe();
            match self.outcome(&pending.id) {
                ApprovalOutcome::Pending => {}
                settled => return settled,
            }
            if self.is_paused(&pending.id) {
                // 已暂停：只等裁决唤醒，不空转；周期性复核宿主是否还在，
                // 宿主消失就恢复 fail-closed，避免无人可裁决时永久挂起。
                tokio::select! {
                    _ = rx.changed() => {}
                    _ = tokio::time::sleep(Duration::from_secs(PAUSED_RECHECK_SECS)) => {
                        if !self.is_interactive() {
                            self.resume(&pending.id);
                            return self.outcome(&pending.id);
                        }
                    }
                }
                continue;
            }
            // +1ms 保证睡过截止点：`expired()` 是严格大于，正好等于 deadline 时
            // 仍会判 Pending。
            let remaining = pending.timeout.saturating_sub(pending.created_at.elapsed())
                + Duration::from_millis(BACKOFF_JITTER_MS);
            tokio::select! {
                _ = rx.changed() => {}
                _ = tokio::time::sleep(remaining) => {
                    // 到期：交互会话**暂停**而不是判死 —— 人还没裁决，回合不能
                    // 报失败；fail-closed 只适用于无人可裁决的上下文。
                    if self.pause_on_expiry()
                        && pending.interactive
                        && self.is_interactive()
                        && self.pause(&pending.id)
                    {
                        self.notify_paused(pending);
                        continue;
                    }
                    return self.outcome(&pending.id);
                }
            }
        }
    }
}

impl Default for ApprovalGate {
    fn default() -> Self {
        // v3.3.1：`guard.approval_timeout_secs` 非 0 时覆盖默认 60s
        let secs = crate::mode::approval_timeout_secs();
        let timeout = if secs > 0 {
            Duration::from_secs(secs)
        } else {
            Duration::from_secs(DEFAULT_WINDOW_SECS)
        };
        Self::new(timeout)
    }
}

// ───────────────────────── agent 工具回路专用审批门 ─────────────────────────
//
// 缺陷形态（P0-4）：链式执行器（`chain::executor`）在步骤分发前走
// [`crate::mode::ModeManager::gate`] + `ApprovalGate`，但**智能体工具回路**
// （`agent::tool_cycle::dispatch_cached` → `execute_tool_internal`）此前只有
// 「Plan 模式硬拒」一道门，没有任何审批 —— 同一条聊天回合里，模型调 `shell_exec`
// 删目录、调 `delete_file_permanent` 永久删文件、调桌面控制驱动本机 UI，
// 都不会弹确认卡，直接执行。这不是「能力子集」，是同一产品内两条执行路径的安全
// 口径不一致。
//
// 为什么用进程级单门而不是把 gate 塞进 `ToolCycle`：`ToolCycle` 是通用基础设施，
// 有 6+ 处纯注册表构造点（runtime / stream_loop / subagent / multi_strategy），
// 全都要传 gate 会改动面过大；而审批门本身就是进程级轨道，多 pending 并存后
// 也不会互相阻塞。

static AGENT_GATE: OnceLock<Arc<ApprovalGate>> = OnceLock::new();
/// 宿主是否已领养 agent 回路审批门（见 [`install_agent_gate`]）。
static AGENT_GATE_ADOPTED: AtomicBool = AtomicBool::new(false);

/// agent 工具回路的进程级审批门（懒构造；宿主可用 [`install_agent_gate`] 替换）。
pub fn agent_gate() -> Arc<ApprovalGate> {
    AGENT_GATE
        .get_or_init(|| {
            // 测试进程内若真等到 60s 审批超时，会让同进程的其它用例被拖慢；
            // 生产路径仍走配置的审批超时（`guard.approval_timeout_secs`，默认 60s）。
            // 1s 而非 10ms：审批型用例的裁决任务按 10ms 轮询注册表，10ms 窗口
            // 会让「挂起 → 轮询 → 裁决」稳定地输给超时（实测 3/5 假红）。
            #[cfg(test)]
            let gate = Arc::new(ApprovalGate::new(Duration::from_secs(1)));
            #[cfg(not(test))]
            let gate = Arc::new(ApprovalGate::default());
            gate
        })
        .clone()
}

/// 宿主领养：把自己的 gate 交给 agent 回路使用，使挂起的审批与宿主的裁决通道
/// 是**同一个门**（否则宿主拿到 approval_id 也裁不掉，只能等到超时）。
///
/// 首次调用生效（幂等）；后到者被忽略（返回 `false`），避免多宿主互相覆盖。
/// TUI 的 `UiEffect::ResolveApproval` 走 `state.gate.resolve(id, …)`，故 TUI 必须在
/// 启动时领养，否则智能体主链抬起的审批在 TUI 里无法裁决。
pub fn install_agent_gate(gate: Arc<ApprovalGate>) -> bool {
    let installed = AGENT_GATE.set(gate.clone()).is_ok();
    // 重复领养**同一扇门**（`Arc` 同址）也算领养成功：CLI 的审批宿主先拿到
    // `agent_gate()` 再交回来，此时 OnceLock 已是同一 Arc，`set` 必然返回 Err；
    // 若这里不认这种情况，宿主位永远点不亮 → 刚装好的终端审批形同虚设。
    let adopted = adoption_succeeded(installed, AGENT_GATE.get(), &gate);
    // 测试进程里没有真实宿主终端（不会有人按「允许」），若跟着点亮「宿主在场」，
    // 同进程内后续用例的高危工具调用就会白等一个审批超时（默认 60s）。
    if adopted && !cfg!(test) {
        AGENT_GATE_ADOPTED.store(true, Ordering::SeqCst);
    }
    installed
}

/// 判定一次安装是否构成「宿主领养」：首次安装，或重复安装同一扇门（`Arc` 同址）。
///
/// 抽成纯函数是为了能在进程级 OnceLock 之外验证分支（测试进程刻意不点亮宿主位）。
fn adoption_succeeded(
    installed: bool,
    existing: Option<&Arc<ApprovalGate>>,
    incoming: &Arc<ApprovalGate>,
) -> bool {
    installed || existing.is_some_and(|e| Arc::ptr_eq(e, incoming))
}

/// agent 回路此刻是否存在**可裁决**该挂起项的宿主。
///
/// - 网关（WebUI / GUI 控制台）启动时经 `events::set_global_bus` 注册全局事件总线，
///   控制台每 2s 轮询 `/api/approvals`（同一 `approval_registry`）→ 有；
/// - TUI 经 [`install_agent_gate`] 领养同一门，内联审批框可裁决 → 有；
/// - CLI 脚本 / 未启动宿主的库调用 / 单元测试：**没有人能裁决** → 没有。
///
/// 没有宿主时必须立即按拒绝处理（[`ApprovalGate::outcome`] 的非交互语义），
/// 而不是让工具循环白等一个 60s 超时 —— 那对命令行用户就是「卡住一分钟」。
/// 与 CLI 既有的「非交互 → 写命令 fail-closed」约定同口径。
pub fn agent_approval_host_present() -> bool {
    AGENT_GATE_ADOPTED.load(Ordering::SeqCst) || crate::events::global_bus().is_some()
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 失败退避的抖动（毫秒）与默认窗口（秒）。
const BACKOFF_JITTER_MS: u64 = 1;
const DEFAULT_WINDOW_SECS: u64 = 60;
/// 到期暂停后复核宿主是否仍在的周期（秒）；宿主消失即恢复 fail-closed。
const PAUSED_RECHECK_SECS: u64 = 30;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_and_approve() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Pending);
        assert!(gate.approve(&p.id));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Approved); // 结果可复查
        assert!(gate.pending().is_none());
    }

    #[test]
    fn test_request_and_deny() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request("exec", "[]".into(), RiskLevel::High);
        assert!(gate.deny(&p.id));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Denied);
    }

    #[test]
    fn test_wrong_id_denied() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let _p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert_eq!(gate.outcome("ap_wrong"), ApprovalOutcome::Denied);
        assert!(!gate.approve("ap_wrong"));
        assert!(gate.pending().is_some()); // 原审批未受影响
    }

    /// 并行审批：3 个写类操作同时挂起，各有独立 id，互不吞并。
    ///
    /// 此前 `request` 在已有挂起项时返回 `None`，第二个操作直接 `APPROVAL_BUSY`
    /// 失败——用户点完第一个才能看到第二个，批量写操作必然串行失败。
    #[test]
    fn parallel_pendings_coexist_with_distinct_ids() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let a = gate.request("write_file", "{}".into(), RiskLevel::Medium);
        let b = gate.request("edit_file", "[]".into(), RiskLevel::Medium);
        let c = gate.request("delete_file", "{}".into(), RiskLevel::High);
        let ids = [&a.id, &b.id, &c.id];
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
        assert_eq!(gate.pending_all().len(), 3);
        assert_eq!(gate.live_pendings().len(), 3);
        for p in [&a, &b, &c] {
            assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Pending);
        }
        // 裁掉中间一个，其余两个仍然挂起
        assert!(gate.approve(&b.id));
        assert_eq!(gate.outcome(&b.id), ApprovalOutcome::Approved);
        assert_eq!(gate.outcome(&a.id), ApprovalOutcome::Pending);
        assert_eq!(gate.outcome(&c.id), ApprovalOutcome::Pending);
        assert_eq!(gate.live_pendings().len(), 2);
    }

    /// 归属信息（会话 / 回合 / 任务）逐条独立。
    #[test]
    fn parallel_pendings_carry_their_own_ownership() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let a = gate.request_with(ApprovalRequest {
            tool: "write_file".into(),
            args: "{}".into(),
            risk: RiskLevel::Medium,
            session: Some("sess-a".into()),
            turn: Some("turn-1".into()),
            task: Some("task-x".into()),
            ..Default::default()
        });
        let b = gate.request_with(ApprovalRequest {
            tool: "edit_file".into(),
            args: "{}".into(),
            risk: RiskLevel::Medium,
            session: Some("sess-b".into()),
            turn: Some("turn-2".into()),
            task: None,
            ..Default::default()
        });
        assert_eq!(a.session.as_deref(), Some("sess-a"));
        assert_eq!(a.turn.as_deref(), Some("turn-1"));
        assert_eq!(a.task.as_deref(), Some("task-x"));
        assert_eq!(b.session.as_deref(), Some("sess-b"));
        assert_eq!(b.turn.as_deref(), Some("turn-2"));
        assert!(b.task.is_none());
    }

    /// 独立超时：三条 pending 依次创建，先创建的先超时，后创建的不受影响。
    #[test]
    fn parallel_pendings_time_out_independently() {
        let gate = ApprovalGate::new(Duration::from_millis(120));
        let first = gate.request("write_file", "{}".into(), RiskLevel::Medium);
        std::thread::sleep(Duration::from_millis(80));
        let second = gate.request("edit_file", "[]".into(), RiskLevel::Medium);
        std::thread::sleep(Duration::from_millis(80));
        let third = gate.request("delete_file", "{}".into(), RiskLevel::High);

        // t≈160ms：first（160ms）已超时；second（80ms）/ third（0ms）仍挂起
        assert_eq!(gate.outcome(&first.id), ApprovalOutcome::Timeout);
        assert_eq!(gate.outcome(&second.id), ApprovalOutcome::Pending);
        assert_eq!(gate.outcome(&third.id), ApprovalOutcome::Pending);
        assert_eq!(gate.live_pendings().len(), 2);

        // 再等 70ms：second（150ms）也超时，third（70ms）仍不受影响
        std::thread::sleep(Duration::from_millis(70));
        assert_eq!(gate.outcome(&second.id), ApprovalOutcome::Timeout);
        assert_eq!(gate.outcome(&third.id), ApprovalOutcome::Pending);
        assert_eq!(gate.live_pendings().len(), 1);
        assert_eq!(gate.live_pendings()[0].id, third.id);
    }

    /// 每一条 pending 可以带自己的超时（不强制全门统一）。
    #[test]
    fn each_pending_can_carry_its_own_timeout() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let short = gate.request_with(ApprovalRequest {
            tool: "write_file".into(),
            args: "{}".into(),
            risk: RiskLevel::Medium,
            timeout: Some(Duration::from_millis(30)),
            ..Default::default()
        });
        let long = gate.request_with(ApprovalRequest {
            tool: "edit_file".into(),
            args: "{}".into(),
            risk: RiskLevel::Medium,
            timeout: Some(Duration::from_secs(DEFAULT_WINDOW_SECS)),
            ..Default::default()
        });
        assert_eq!(short.timeout, Duration::from_millis(30));
        assert_eq!(long.timeout, Duration::from_secs(DEFAULT_WINDOW_SECS));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(gate.outcome(&short.id), ApprovalOutcome::Timeout);
        assert_eq!(gate.outcome(&long.id), ApprovalOutcome::Pending);
    }

    #[test]
    fn test_cancel_pending() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        gate.request("write_file", "{}".into(), RiskLevel::Medium);
        gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        gate.cancel_pending();
        assert!(gate.pending().is_none());
        assert!(gate.pending_all().is_empty());
        let p = gate.request("write_file", "{}".into(), RiskLevel::Medium);
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Pending);
    }

    #[test]
    fn test_timeout_denied() {
        let gate = ApprovalGate::new(Duration::from_millis(10));
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Timeout);
        assert!(gate.pending().is_none());
    }

    #[test]
    fn test_non_interactive_fail_closed() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        gate.set_interactive(false);
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Denied);
        assert!(gate.pending().is_none());
    }

    /// 非交互是**逐条快照**：并发场景下为 A 关掉交互，不得把 B 的 pending 一起判死。
    #[test]
    fn non_interactive_snapshot_does_not_poison_other_pendings() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let ok = gate.request_with(ApprovalRequest {
            tool: "write_file".into(),
            args: "{}".into(),
            risk: RiskLevel::Medium,
            interactive: Some(true),
            ..Default::default()
        });
        gate.set_interactive(false);
        let blocked = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert!(!blocked.interactive, "后创建的请求继承门级默认 false");
        assert_eq!(gate.outcome(&blocked.id), ApprovalOutcome::Denied);
        assert_eq!(gate.outcome(&ok.id), ApprovalOutcome::Pending);
        assert!(gate.approve(&ok.id));
        assert_eq!(gate.outcome(&ok.id), ApprovalOutcome::Approved);
    }

    #[test]
    fn test_request_defaults_to_default_origin() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert_eq!(p.origin, ApprovalOrigin::Default);
    }

    #[test]
    fn test_request_with_origin_carries_selection() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request_with_origin(
            "exec",
            "[]".into(),
            RiskLevel::High,
            ApprovalOrigin::Selection,
        );
        assert_eq!(p.origin, ApprovalOrigin::Selection);
        assert!(gate.approve(&p.id));
    }

    #[test]
    fn test_origin_serializes_lowercase() {
        assert_eq!(
            serde_json::to_value(ApprovalOrigin::Selection).unwrap(),
            serde_json::json!("selection")
        );
        assert_eq!(
            serde_json::to_value(ApprovalOrigin::Inferred).unwrap(),
            serde_json::json!("inferred")
        );
    }

    #[test]
    fn test_resolve_explicit_denied() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert!(gate.resolve(&p.id, ApprovalOutcome::Denied));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Denied);
        assert!(gate.pending().is_none());
    }

    #[test]
    fn test_resolve_explicit_approved() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let p = gate.request("exec", "[]".into(), RiskLevel::High);
        assert!(gate.resolve(&p.id, ApprovalOutcome::Approved));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Approved);
    }

    #[test]
    fn test_resolve_unknown_id_returns_false() {
        let gate = ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS));
        let _p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        // 未知 ID 不应裁定，且不破坏原挂起审批
        assert!(!gate.resolve("ap_unknown", ApprovalOutcome::Approved));
        assert!(gate.pending().is_some());
    }

    #[test]
    fn test_resolve_timeout_overrides_outcome() {
        let gate = ApprovalGate::new(Duration::from_millis(10));
        let p = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        std::thread::sleep(Duration::from_millis(30));
        // 已超时：即使显式传入 Approved，也按 Timeout 处理
        assert!(gate.resolve(&p.id, ApprovalOutcome::Approved));
        assert_eq!(gate.outcome(&p.id), ApprovalOutcome::Timeout);
    }

    #[test]
    fn test_adoption_succeeded_first_install() {
        // 首次安装：OnceLock 空，set 成功 → 领养成立
        let gate = Arc::new(ApprovalGate::default());
        assert!(adoption_succeeded(true, None, &gate));
    }

    #[test]
    fn test_adoption_succeeded_same_arc_is_adoption() {
        // 复发自证：CLI 审批宿主先 `agent_gate()` 再交回同一 Arc，`set` 返回 Err，
        // 但宿主位必须点亮（修复前这里返回 false，导致终端审批永不生效）。
        let gate = Arc::new(ApprovalGate::default());
        assert!(adoption_succeeded(false, Some(&gate), &gate));
    }

    #[test]
    fn test_adoption_succeeded_different_arc_is_ignored() {
        // 后到者拿的是另一扇门：不认，避免覆盖先到宿主的裁决通道
        let existing = Arc::new(ApprovalGate::default());
        let incoming = Arc::new(ApprovalGate::default());
        assert!(!adoption_succeeded(false, Some(&existing), &incoming));
    }

    /// 裁决唤醒必须在同一次调度内完成：`time::pause()` 下虚拟时钟不得前进。
    /// 若实现退回 `sleep(50ms)` 轮询，这里会推进至少 50ms 而失败。
    #[tokio::test(start_paused = true)]
    async fn wait_wakes_on_decision_without_virtual_time() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS)));
        let pending = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        let id = pending.id.clone();
        let approver = {
            let gate = Arc::clone(&gate);
            async move {
                tokio::task::yield_now().await;
                assert!(gate.approve(&id));
            }
        };
        let t0 = tokio::time::Instant::now();
        let (_, outcome) = tokio::join!(approver, gate.wait(&pending));
        assert_eq!(outcome, ApprovalOutcome::Approved);
        assert_eq!(
            tokio::time::Instant::now(),
            t0,
            "裁决唤醒推进了虚拟时间，说明仍在 sleep 轮询"
        );
    }

    /// 到期返回 Timeout，且等待时长贴近 timeout，不空转。
    ///
    /// 这条用真实时钟而非 `start_paused`：`PendingApproval::expired()` 基于
    /// `std::time::Instant`，`tokio::time::pause()` 只推进 tokio 时钟，无法让
    /// 一个 pending 真正到期。
    #[tokio::test]
    async fn wait_returns_timeout_at_deadline() {
        let gate = ApprovalGate::new(Duration::from_millis(20));
        let pending = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        let started = std::time::Instant::now();
        let outcome = gate.wait(&pending).await;
        assert_eq!(outcome, ApprovalOutcome::Timeout);
        assert!(started.elapsed() >= Duration::from_millis(15));
    }

    /// 模式切换取消挂起：等待方必须立刻拿到 Denied，而不是等到超时。
    #[tokio::test(start_paused = true)]
    async fn wait_wakes_on_cancel() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(DEFAULT_WINDOW_SECS)));
        let pending = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        let canceller = {
            let gate = Arc::clone(&gate);
            async move {
                tokio::task::yield_now().await;
                gate.cancel_pending();
            }
        };
        let t0 = tokio::time::Instant::now();
        let (_, outcome) = tokio::join!(canceller, gate.wait(&pending));
        assert_eq!(outcome, ApprovalOutcome::Denied);
        assert_eq!(tokio::time::Instant::now(), t0);
    }

    /// TASK B 回归：到期但仍是交互会话 → **暂停**，不判失败；晚到裁决照常生效。
    ///
    /// 修复前到期直接推进 `Timeout`，工具调用失败、回合被报成失败 ——
    /// 用户看到的是「我正准备点允许，会话自己挂了」。
    #[tokio::test]
    async fn expired_interactive_pauses_and_accepts_late_decision() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_millis(20)));
        // `cfg(test)` 下暂停默认关闭（测试进程没有真人裁决），本用例显式打开。
        gate.set_pause_on_expiry(true);
        let pending = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert!(pending.interactive, "默认交互门创建的 pending 必须可裁决");
        let id = pending.id.clone();
        let approver = {
            let gate = Arc::clone(&gate);
            let id = id.clone();
            async move {
                // 明确越过原超时点：若到期仍 fail-closed，wait 早已返回 Timeout。
                tokio::time::sleep(Duration::from_millis(120)).await;
                assert!(gate.approve(&id), "暂停中的挂起项必须接受晚到裁决");
            }
        };
        let (_, outcome) = tokio::join!(approver, gate.wait(&pending));
        assert_eq!(outcome, ApprovalOutcome::Approved, "交互会话不得判失败");
        assert!(!gate.is_paused(&id), "终态落库后必须解除暂停");
    }

    /// 非交互上下文 → 到期仍 fail-closed（与修复前行为一致）。
    #[tokio::test]
    async fn expired_non_interactive_still_fails_closed() {
        let gate = ApprovalGate::new(Duration::from_millis(20));
        // 即使暂停开关打开，非交互也不得暂停：无人可裁决必须立即拒绝。
        gate.set_pause_on_expiry(true);
        gate.set_interactive(false);
        let pending = gate.request("edit_file", "{}".into(), RiskLevel::Medium);
        assert!(!pending.interactive);
        let started = std::time::Instant::now();
        let outcome = gate.wait(&pending).await;
        assert_eq!(
            outcome,
            ApprovalOutcome::Denied,
            "无人可裁决必须 fail-closed"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "非交互必须立即拒绝，不得白等审批超时（实测 {:?}）",
            started.elapsed()
        );
    }
}
