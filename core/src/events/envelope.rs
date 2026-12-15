//! 事件信封（Envelope）
//!
//! 所有事件流经统一信封：版本化字段 `v` 保证前向兼容，
//! `to_sse` / `from_sse` 提供 SSE（`data: {json}\n\n`）编解码。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use serde_json::Value;
use uuid::Uuid;

/// 当前事件信封版本
pub const CURRENT_EVENT_VERSION: u8 = 1;

/// 事件信封解析/版本错误
#[derive(Debug, thiserror::Error)]
pub enum EventError {
    /// 收到超出当前支持版本的事件（消费方应忽略并告警）
    #[error("事件版本 {0} 超出当前支持版本 {1}，已忽略")]
    UnsupportedVersion(u8, u8),
    /// JSON 反序列化失败
    #[error("事件 JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),
}

impl PartialEq for EventError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (EventError::UnsupportedVersion(a, b), EventError::UnsupportedVersion(c, d)) => {
                a == c && b == d
            }
            // 仅比较变体种类，不比较内部错误内容（serde_json::Error 未实现 PartialEq）
            (EventError::Json(_), EventError::Json(_)) => true,
            _ => false,
        }
    }
}

/// 事件类型（全集以本枚举体为准 —— 写死数字必然过期，见 §10.2 的教训）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    /// 模型思考片段
    Thinking,
    /// 工具调用请求
    ToolCall,
    /// 工具返回结果
    ToolResult,
    /// 审批请求/结果
    Approval,
    /// 进度播报
    Progress,
    /// 错误
    Error,
    /// 完成
    Done,
    /// 状态变更（模式切换等）
    Status,
    /// AI 融合路由决策（Bloom：编排形态/路由理由；对齐 Web UI `session.event.router_decision`）
    RouterDecision,
    /// 上下文压缩生命周期（对齐 Web UI `session.event.compaction`：started/completed/skipped）
    Compaction,
    /// 计划修订快照（对齐 Web UI `session.event.plan_revision`：自动拆解产物）
    PlanRevision,
    /// 计划运行快照（对齐 Web UI `session.event.plan_run`：分步执行进度）
    PlanRun,
    /// 并行集成推理进度（Bloom Captain/Copilot 双模型并行；对齐 Web UI
    /// `session.event.ensemble_progress`：proposer/aggregator 的 start/finish，
    /// 使对话流在终态 `done` 之前就能增量呈现并行成员）
    EnsembleProgress,
    /// 正文增量（真流式：模型逐块输出文本）
    TextDelta,
    /// 工具回路步骤开始（第几轮工具调用）
    StepStart,
    /// 工具回路步骤结束
    StepFinish,
    /// 用量实时事件（对齐 Web UI `session.event.usage`：每次 LLM 调用后即时推送前端刷新）
    Usage,
    /// 会话运行态变更（对齐 Web UI `sessions.changed`：turn 开始/结束触发会话列表刷新）
    SessionsChanged,
    /// 产物登记/更新（Epic A R2：对齐 Web UI 顶层事件 `artifact.updated`）
    ArtifactUpdated,
    /// 桌面动作完成（Epic C：对齐 Web UI 顶层事件 `desktop.action_done`）
    DesktopActionDone,
    /// 编排成员启动（R1b：对齐 Web UI 顶层事件 `agent.started`）
    ///
    /// 为什么必须做成独立变体：`gateway/orchestrate.rs::publish_agent_event` 此前把
    /// `agent.started` 塞进 `EventType::Status`，经 `envelope_to_frame` 出来的线名是
    /// `session.event.status` —— `FleetView.vue` / `ExpertCenterView.vue` /
    /// `useOrchestrationActivity.ts` 的 `rpc.on('agent.started')` 因此是死订阅，
    /// 编排启动在界面上不可见。线键 `agent_started` 由 `events.rs` 映射为顶层名。
    AgentStarted,
    /// 编排成员停止（R1b：对齐 Web UI 顶层事件 `agent.stopped`）
    ///
    /// 同上，此前塞 `EventType::Done` 会让线名变成 `session.event.done`：既丢了
    /// 「这是哪个编排结束」的区分度，又和真正的回合终态 `done` 撞名。
    AgentStopped,
    /// 升级路径（M2-C4：护栏决定「停下问人」——高影响副作用/意图歧义/超时/成本超预算，
    /// 输出结构化 escalation；对齐 Web UI `session.event.escalation`）
    Escalation,
    /// 记忆召回（联想记忆网络：对齐 Web UI `session.event.memory_recall`；
    /// 仅在有命中时发布，前端据「有无事件」决定是否构建筑）
    MemoryRecall,
    /// 回合保活心跳（Rust 引擎侧；对齐 Web UI `session.event.run_heartbeat`）
    RunHeartbeat,
    /// 代码审查完成（`review.diff` 成功；线 A）
    ///
    /// 为什么必须做成变体而不是像初版那样只往 `Status` 载荷里塞 `event:"review.done"`：
    /// `SessionEvent` 序列化的是信封、`EventType` 只序列化自己的 `evt` 段，所以
    /// 「在 payload 里写个名字」对外**根本发不出去** —— 客户端等的是
    /// `session.event.review_done`，实际收到的永远是 `session.event.status`。
    ReviewDone,
    /// 鼠标集群轨迹帧（`mouse.cluster` RPC 产出；线名 `agent.cluster_frame`）
    ///
    /// 覆盖层（agent-layer）按帧回放多指针轨迹：帧数据由 core 的
    /// `desktop_automation::mouse_cluster` 真实生成，网关通道只读、不注入硬件指针。
    MouseCluster,
    /// 长任务实时看板（W4：对齐 Web UI `session.event.run_counters`：
    /// `usage::live_counters` 在每次台账写入后推送 run 级计数快照，
    /// 预算 80%/100% 阈值事件也随帧携带 `budgetEvents`）
    RunCounters,
    /// 任务简报状态跃迁（#19：`session.event.brief_updated`；payload =
    /// `{briefId, revision, state}`，前端据 revision 对账丢弃乱序帧。
    /// 事件面复用 `SUPPORTED_EVENTS` 的 `session.event.*` 通配，无需逐名登记）
    BriefUpdated,
    /// 运行活性状态跃迁（#33：`session.event.run_liveness`；设计册 §8.6 的冒泡通路）。
    ///
    /// 为什么必须是独立变体而不是复用 `RunHeartbeat` / `Status`：
    /// · `run_heartbeat` 的既有语义是「只证明进程活着，不代表有产出」
    ///   （`gateway/run_registry.rs` 明确不拿它刷新产出时钟），把「判红/恢复」塞进去
    ///   会让心跳变成进度，恰好复刻「说在跑但其实卡死」；
    /// · 塞进 `Status` 会让线名变成 `session.event.status`，前端按 `run_liveness`
    ///   的订阅就成了死订阅（`review.done` 的老坑，见 `ReviewDone` 注释）。
    ///
    /// payload = `{run_id, kind, state, badge, transition, code, reason, idle_ms,
    /// threshold_ms, factor, stale_pieces, silent_pieces[], unknown_pieces[],
    /// evidence{proc,log,files,tool,observed_at}, at_ms}`；
    /// `code` 是稳定枚举（`RUN_STALLED` / `RUN_STALL_SUSPECTED` / `RUN_RECOVERED` /
    /// `RUN_NO_EVIDENCE` / `RUN_ORPHANED` / `RUN_DETACHED` / `RUN_TERMINATED` /
    /// `RUN_REASSIGNED` / `RUN_RESUMED` / `RUN_REAPED`），文案由前端按码查 i18n，
    /// 后端不塞中文句子（`orchestration::task_state::BlockedCode` 同纪律）。
    RunLiveness,
}

impl EventType {
    /// 类型对应的主题段（snake_case）
    pub fn as_str(&self) -> &'static str {
        match self {
            EventType::Thinking => "thinking",
            EventType::ToolCall => "tool_call",
            EventType::ToolResult => "tool_result",
            EventType::Approval => "approval",
            EventType::Progress => "progress",
            EventType::Error => "error",
            EventType::Done => "done",
            EventType::Status => "status",
            EventType::RouterDecision => "router_decision",
            EventType::Compaction => "compaction",
            EventType::PlanRevision => "plan_revision",
            EventType::PlanRun => "plan_run",
            EventType::EnsembleProgress => "ensemble_progress",
            EventType::TextDelta => "text_delta",
            EventType::StepStart => "step_start",
            EventType::StepFinish => "step_finish",
            EventType::Usage => "usage",
            EventType::SessionsChanged => "sessions_changed",
            EventType::ArtifactUpdated => "artifact_updated",
            EventType::DesktopActionDone => "desktop_action_done",
            EventType::AgentStarted => "agent_started",
            EventType::AgentStopped => "agent_stopped",
            EventType::Escalation => "escalation",
            EventType::MemoryRecall => "memory_recall",
            EventType::RunHeartbeat => "run_heartbeat",
            EventType::ReviewDone => "review_done",
            EventType::MouseCluster => "mouse_cluster",
            EventType::RunCounters => "run_counters",
            EventType::BriefUpdated => "brief_updated",
            EventType::RunLiveness => "run_liveness",
        }
    }

    /// 由线格式（`as_str` 的输出）反查变体。
    ///
    /// 存在的唯一理由：让「变体 / 字符串」两侧的漂移有一个**会红的**回归点。
    /// 曾经的 bug 是 `SUPPORTED_EVENTS` 里声明了 `review.done`，而枚举里根本没有对应
    /// 变体 —— 声明与实现各写各的，谁都没报错。加了这个解析函数，配一条
    /// `as_str → from_wire` 的往返单测，同类漂移就再也过不了编译期之外的检查。
    pub fn from_wire(s: &str) -> Option<Self> {
        Some(match s {
            "thinking" => EventType::Thinking,
            "tool_call" => EventType::ToolCall,
            "tool_result" => EventType::ToolResult,
            "approval" => EventType::Approval,
            "progress" => EventType::Progress,
            "error" => EventType::Error,
            "done" => EventType::Done,
            "status" => EventType::Status,
            "router_decision" => EventType::RouterDecision,
            "compaction" => EventType::Compaction,
            "plan_revision" => EventType::PlanRevision,
            "plan_run" => EventType::PlanRun,
            "ensemble_progress" => EventType::EnsembleProgress,
            "text_delta" => EventType::TextDelta,
            "step_start" => EventType::StepStart,
            "step_finish" => EventType::StepFinish,
            "usage" => EventType::Usage,
            "sessions_changed" => EventType::SessionsChanged,
            "artifact_updated" => EventType::ArtifactUpdated,
            "desktop_action_done" => EventType::DesktopActionDone,
            "agent_started" => EventType::AgentStarted,
            "agent_stopped" => EventType::AgentStopped,
            "escalation" => EventType::Escalation,
            "memory_recall" => EventType::MemoryRecall,
            "run_heartbeat" => EventType::RunHeartbeat,
            "review_done" => EventType::ReviewDone,
            "mouse_cluster" => EventType::MouseCluster,
            "run_counters" => EventType::RunCounters,
            "brief_updated" => EventType::BriefUpdated,
            "run_liveness" => EventType::RunLiveness,
            _ => return None,
        })
    }
}

/// 并行集成推理进度负载（严格对齐 Web UI `EnsembleProgressPayload`）
///
/// 语义：每个并行「提议者」（proposer，如 Bloom 的 Captain / Copilot）在开始与
/// 结束时各发一帧；聚合阶段（aggregator）在合并前后各发一帧。前端
/// `useChatRouterDecisionRuntime` 按 `proposer_index` 增量合并成员条，
/// 因此 `proposer_start` 可只带 label，`proposer_finish` 再补齐 model / 用量。
///
/// 所有可选字段为 `None` 时不参与序列化，保证与前端 optional 字段契约一致。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EnsembleProgress {
    /// 阶段：`proposer_start` / `proposer_finish` / `aggregator_start` / `aggregator_finish`
    pub event_type: String,
    /// 提议者序号（Captain=0、Copilot=1）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposer_index: Option<u32>,
    /// 提议者展示名（Captain / Copilot）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposer_label: Option<String>,
    /// 实际模型名（结束帧回填）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposer_model: Option<String>,
    /// 供应商标识
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposer_provider: Option<String>,
    /// 采样序号（多采样时使用）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_index: Option<u32>,
    /// 该阶段耗时（毫秒）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    /// 输入 token
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u32>,
    /// 输出 token
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u32>,
    /// 估算成本（美元）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// 该提议者失败时的错误摘要
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl EnsembleProgress {
    /// 提议者开始（并行发起时立即发，前端据此点亮成员条）
    pub fn proposer_start(index: u32, label: &str) -> Self {
        Self {
            event_type: "proposer_start".to_string(),
            proposer_index: Some(index),
            proposer_label: Some(label.to_string()),
            ..Default::default()
        }
    }

    /// 提议者开始（带模型名，前端立即显示模型而非等 finish 帧）
    pub fn proposer_start_with_model(index: u32, label: &str, model: &str, provider: &str) -> Self {
        Self {
            event_type: "proposer_start".to_string(),
            proposer_index: Some(index),
            proposer_label: Some(label.to_string()),
            proposer_model: Some(model.to_string()),
            proposer_provider: Some(provider.to_string()),
            ..Default::default()
        }
    }

    /// 提议者结束（回填模型名 / 用量 / 耗时）
    pub fn proposer_finish(index: u32, label: &str, model: &str, elapsed_ms: u64) -> Self {
        Self {
            event_type: "proposer_finish".to_string(),
            proposer_index: Some(index),
            proposer_label: Some(label.to_string()),
            proposer_model: Some(model.to_string()),
            elapsed_ms: Some(elapsed_ms),
            ..Default::default()
        }
    }

    /// 提议者失败（错误摘要随帧下发，前端标红该成员而不中断整轮）
    pub fn proposer_error(index: u32, label: &str, error: &str, elapsed_ms: u64) -> Self {
        Self {
            event_type: "proposer_finish".to_string(),
            proposer_index: Some(index),
            proposer_label: Some(label.to_string()),
            elapsed_ms: Some(elapsed_ms),
            error: Some(error.to_string()),
            ..Default::default()
        }
    }

    /// 聚合阶段（`start` / `finish`）
    pub fn aggregator(stage: &str, elapsed_ms: Option<u64>) -> Self {
        Self {
            event_type: format!("aggregator_{stage}"),
            elapsed_ms,
            ..Default::default()
        }
    }

    /// 附加 token 用量（链式）
    pub fn with_usage(mut self, input_tokens: u32, output_tokens: u32) -> Self {
        self.input_tokens = Some(input_tokens);
        self.output_tokens = Some(output_tokens);
        self
    }

    /// 附加供应商标识（链式）
    pub fn with_provider(mut self, provider: &str) -> Self {
        self.proposer_provider = Some(provider.to_string());
        self
    }
}

fn default_version() -> u8 {
    CURRENT_EVENT_VERSION
}

/// 事件信封
///
/// `v` 缺失时反序列化默认视为 [`CURRENT_EVENT_VERSION`]；
/// `v` 大于当前版本时 [`Envelope::from_sse`] 返回 [`EventError::UnsupportedVersion`]，
/// 消费方据此忽略并告警（前向兼容）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Envelope {
    /// 事件信封版本（默认 1，缺失视为 1）
    #[serde(default = "default_version")]
    pub v: u8,
    /// 事件类型
    pub r#type: EventType,
    /// 事件负载（任意 JSON）
    pub payload: serde_json::Value,
    /// 时间戳（UTC）
    pub ts: DateTime<Utc>,
    /// 会话标识（路由键第一段）
    pub session: String,
    /// 链路追踪 ID
    pub trace_id: String,
}

impl Envelope {
    /// 构造信封（版本=当前、时间戳=now、trace_id=随机）
    pub fn new(r#type: EventType, payload: serde_json::Value, session: impl Into<String>) -> Self {
        Self {
            v: CURRENT_EVENT_VERSION,
            r#type,
            payload,
            ts: Utc::now(),
            session: session.into(),
            trace_id: Uuid::new_v4().to_string(),
        }
    }

    /// 路由键：`{session}.{type}`，用于总线主题匹配
    pub fn route_key(&self) -> String {
        format!("{}.{}", self.session, self.r#type.as_str())
    }

    /// 序列化为 SSE 帧：`data: {json}\n\n`
    pub fn to_sse(&self) -> String {
        match serde_json::to_string(self) {
            Ok(body) => format!("data: {body}\n\n"),
            Err(_) => String::new(),
        }
    }

    /// 从 SSE 帧（或裸 JSON）反序列化
    ///
    /// 自动剥离 `data:` 前缀；`v` 缺失视为 1；
    /// `v` 超出当前版本返回 [`EventError::UnsupportedVersion`]。
    pub fn from_sse(s: &str) -> Result<Envelope, EventError> {
        let trimmed = s.trim();
        let body = trimmed
            .strip_prefix("data:")
            .map(str::trim)
            .unwrap_or(trimmed);
        let env: Envelope = serde_json::from_str(body)?;
        if env.v > CURRENT_EVENT_VERSION {
            tracing::warn!(
                v = env.v,
                current = CURRENT_EVENT_VERSION,
                "收到未来版本事件，已忽略（前向兼容）"
            );
            return Err(EventError::UnsupportedVersion(env.v, CURRENT_EVENT_VERSION));
        }
        Ok(env)
    }
}

/// 埋点构建器：为 mode / chain / sandbox 提供统一的事件发布接口
impl Envelope {
    /// 模式切换事件
    pub fn mode_changed(session: &str, from: &str, to: &str) -> Self {
        Envelope::new(
            EventType::Status,
            json!({ "kind": "mode.changed", "from": from, "to": to }),
            session,
        )
    }

    /// 模式切换事件（带权限预设溯源）：`permission_origin` 标注新模式的
    /// 权限预设来源（default / selection / inferred，对齐上游 PR #2608）。
    pub fn mode_changed_with_origin(session: &str, from: &str, to: &str, origin: &str) -> Self {
        Envelope::new(
            EventType::Status,
            json!({
                "kind": "mode.changed",
                "from": from,
                "to": to,
                "permission_origin": origin
            }),
            session,
        )
    }

    /// 模式切换事件（带提示）：用户用已弃用别名（如 `swarm`）切换、实际落到
    /// 另一档时，把提示一并广播——前端已订阅 `mode.changed`，无需新造事件通道。
    ///
    /// 只服务**别名类**提示（用户确实切换了档位）。派发决策类提示（成本闸拦截 /
    /// 全谱档成本披露）**不得**伪装成 `mode.changed`，它们挂在 `run_started` 首帧的
    /// `notice` 字段上（见 `orchestration::Orchestrator::begin_orchestration`）——
    /// 否则前端会以为用户自己换了档。
    pub fn mode_changed_with_notice(
        session: &str,
        from: &str,
        to: &str,
        notice: &crate::mode::ModeNotice,
    ) -> Self {
        Envelope::new(
            EventType::Status,
            json!({
                "kind": "mode.changed",
                "from": from,
                "to": to,
                "notice": {
                    "code": notice.code,
                    "input": notice.input,
                    "kind": notice.kind,
                    "message": notice.message,
                    "params": notice.params,
                }
            }),
            session,
        )
    }

    /// 工具调用事件
    pub fn tool_call(session: &str, tool: &str, arg_keys: &[&str]) -> Self {
        Envelope::new(
            EventType::ToolCall,
            json!({ "tool": tool, "args": arg_keys }),
            session,
        )
    }

    /// 子代理启动事件（携带任务描述，供前端卡片渲染）
    ///
    /// 事件类型沿用 ToolCall、工具名为 `expert`，`session` 即子代理 ID，
    /// 额外携带 `task` 字段用于卡片标题与角色推断。
    pub fn subagent_start(session: &str, task: &str) -> Self {
        Envelope::new(
            EventType::ToolCall,
            json!({ "tool": "expert", "task": task }),
            session,
        )
    }

    /// 子代理结束事件
    ///
    /// `ok` 标记成败，`summary` 为结果摘要；`session` 即子代理 ID。
    pub fn subagent_end(session: &str, ok: bool, summary: &str) -> Self {
        Envelope::new(
            EventType::ToolResult,
            json!({ "tool": "expert", "ok": ok, "summary": summary }),
            session,
        )
    }

    /// 工具结果事件
    pub fn tool_result(session: &str, tool: &str, ok: bool, summary: &str) -> Self {
        Envelope::new(
            EventType::ToolResult,
            json!({ "tool": tool, "ok": ok, "summary": summary }),
            session,
        )
    }

    /// 调用链完成事件
    pub fn chain_done(session: &str, chain_id: &str, duration_ms: u64, repaired: bool) -> Self {
        Envelope::new(
            EventType::Done,
            json!({ "chain_id": chain_id, "duration_ms": duration_ms, "repaired": repaired }),
            session,
        )
    }

    /// 进度播报事件
    pub fn progress(session: &str, percent: u8, message: &str) -> Self {
        Envelope::new(
            EventType::Progress,
            json!({ "percent": percent, "message": message }),
            session,
        )
    }

    /// 错误事件
    pub fn error(session: &str, code: &str, message: &str) -> Self {
        Envelope::new(
            EventType::Error,
            json!({ "code": code, "message": message }),
            session,
        )
    }

    /// 「这次失败还能不能重试」的权威判定（`None` = 非 provider 码，未判定）。
    ///
    /// 只对 provider 归类码作答，避免把计划步骤等业务码误判成「不可重试」。
    /// 限流 / 超时 / 网络 / 上游 5xx 属瞬态 → 可重试；
    /// 鉴权失效（401）、额度耗尽（402）、被策略拒答、未知归类 → 重试无意义。
    fn provider_retryable(code: &str) -> Option<bool> {
        match code.trim().to_ascii_uppercase().as_str() {
            "RATE_LIMITED" | "TIMEOUT" | "NETWORK" | "SERVER" => Some(true),
            "AUTH_FAILED" | "API_KEY_MISSING" | "QUOTA_EXCEEDED" | "REFUSED_BY_POLICY"
            | "OTHER" => Some(false),
            _ => None,
        }
    }

    /// 结构化错误事件（R65/B1）
    ///
    /// 在 [`Envelope::error`] 之上附加**可本地化插值**的结构化上下文字段
    /// （如计划步骤的 `step_id` / `step_title`）。前端按稳定 `code` 选文案模板、
    /// 用上下文插值，从而既人话化又不把内部术语拼进后端文案。
    ///
    /// `context` 必须是 JSON 对象；其中的键会并入 payload 顶层（不覆盖 `code` /
    /// `message`）。非对象 context 被忽略（保持载荷仍是合法错误帧）。
    pub fn error_structured(
        session: &str,
        code: &str,
        message: &str,
        context: serde_json::Value,
    ) -> Self {
        let mut payload = json!({ "code": code, "message": message });
        // 「失败必须被看见」：错误帧自带权威的「还能不能重试」判定，前端无需猜。
        // 单点收敛在这里，所有发布方（回合 / 计划 / 子代理 / 恢复）口径一致。
        if let Some(retryable) = Self::provider_retryable(code) {
            payload["retryable"] = json!(retryable);
        }
        if let (Some(target), Some(extra)) = (payload.as_object_mut(), context.as_object()) {
            for (key, value) in extra {
                // 保护权威字段：code / message 由签名决定，上下文不得覆写。
                if key == "code" || key == "message" {
                    continue;
                }
                target.insert(key.clone(), value.clone());
            }
        }
        Envelope::new(EventType::Error, payload, session)
    }

    /// 并行集成推理进度事件（Bloom 双模型并行 → Web UI `session.event.ensemble_progress`）
    ///
    /// 负载序列化失败时降级为空对象，保证事件仍然抵达前端（不静默丢帧）。
    pub fn ensemble_progress(session: &str, progress: &EnsembleProgress) -> Self {
        let payload = serde_json::to_value(progress).unwrap_or_else(|_| json!({}));
        Envelope::new(EventType::EnsembleProgress, payload, session)
    }

    /// 用量实时事件（对齐 Web UI `session.event.usage`：每次 LLM 调用后即时推送，
    /// 替代前端 15s 轮询）。负载携带 model 与 token 用量。
    ///
    /// `cache_read_tokens` / `cache_creation_tokens` 只在服务商真的返回缓存字段时
    /// 非零；前端 `useChatRpcEventHandlers` 按这两个字段累加命中率，缺了就是
    /// 「有真实缓存却永远显示 0」的假仪表。
    pub fn usage(
        session: &str,
        model: &str,
        prompt_tokens: u32,
        completion_tokens: u32,
        total_tokens: u32,
        cache_read_tokens: u32,
        cache_creation_tokens: u32,
    ) -> Self {
        Envelope::new(
            EventType::Usage,
            json!({
                "model": model,
                "prompt_tokens": prompt_tokens,
                "completion_tokens": completion_tokens,
                "total_tokens": total_tokens,
                "cache_read_tokens": cache_read_tokens,
                "cache_creation_tokens": cache_creation_tokens,
            }),
            session,
        )
    }

    /// 带无正文归因的用量事件。新增的七个字段全是标识、轮次或字节数；
    /// 不携带 messages、工具参数或工具结果正文。
    ///
    /// `root_session`：子执行会话（编队节点 / 子代理）的用量帧额外携带父会话键，
    /// 供前端父轮台账聚合（计量仍归子键 `session`，根归属只作旁路标识）。仅在
    /// trace 置位时写入，主会话直接调用不带该字段，保持 P1-1 跨标签隔离。
    #[allow(clippy::too_many_arguments)]
    pub fn usage_with_trace(
        session: &str,
        model: &str,
        prompt_tokens: u32,
        completion_tokens: u32,
        total_tokens: u32,
        cache_read_tokens: u32,
        cache_creation_tokens: u32,
        trace: &crate::usage::TraceAttribution,
    ) -> Self {
        let mut payload = json!({
            "model": model,
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": total_tokens,
            "cache_read_tokens": cache_read_tokens,
            "cache_creation_tokens": cache_creation_tokens,
            "run_id": trace.run_id,
            "member_id": trace.member_id,
            "call_id": trace.call_id,
            "messages_bytes": trace.messages_bytes,
            "tool_result_bytes": trace.tool_result_bytes,
            "tool_name": trace.tool_name,
            "step_index": trace.step_index,
        });
        if let Some(root) = trace.root_session.as_deref() {
            payload["root_session"] = json!(root);
        }
        Envelope::new(EventType::Usage, payload, session)
    }

    /// 会话运行态变更事件（对齐 Web UI `sessions.changed`：turn 开始/结束触发列表刷新）。
    ///
    /// 负载携带 `run_status`（`running`/`idle`/`error`）与 `occasion`（`turn_start`/`turn_end`），
    /// 前端据此重算 `runStatus`/`lastActivityAt`/idle 并重排会话列表。
    pub fn sessions_changed(session: &str, run_status: &str, occasion: &str) -> Self {
        Envelope::new(
            EventType::SessionsChanged,
            json!({
                "session_key": session,
                "key": session,
                "run_status": run_status,
                "occasion": occasion,
            }),
            session,
        )
    }

    /// 回合保活心跳：长回合期间周期性发布，证明「这一轮还活着」。
    ///
    /// 为什么必须在 Rust 侧发：前端的 `session.event.run_heartbeat` 消费与
    /// `DEFAULT_STREAM_IDLE_TIMEOUT_MS`（630s 收不到任何帧即判死并掐断本轮）是配套设计，
    /// 而此事件此前**只有 Python 侧车发**。侧车离线/未安装时由 Rust 跑回合，长工具执行或
    /// 长思考期间一个帧都不发 → 健康的回合在 10.5 分钟后被前端误杀。
    ///
    /// `phase` 取 `"turn"`：相位无关的保活（不是阶段跃迁），前端只据此刷新存活时间，
    /// **不覆盖**当前活动文案。
    pub fn run_heartbeat(session: &str, task_id: &str, phase: &str) -> Self {
        Envelope::new(
            EventType::RunHeartbeat,
            json!({
                "session_key": session,
                "task_id": task_id,
                "phase": phase,
            }),
            session,
        )
    }

    /// 运行活性帧（#33：`session.event.run_liveness`）。
    ///
    /// 与 [`Self::run_heartbeat`] 的分工：心跳只回答「进程还活着」，本帧回答
    /// 「它现在到底是在跑、疑似卡住、还是已经卡死/已恢复」，并带证据四件套。
    /// payload 由 `harness::liveness::tick` 构造（判定依据 + 阈值读数 + 证据），
    /// 这里只做信封封装，不在事件层重新解释状态。
    pub fn run_liveness(session: &str, payload: Value) -> Self {
        let mut body = match payload {
            Value::Object(map) => map,
            other => {
                let mut map = serde_json::Map::new();
                map.insert("detail".into(), other);
                map
            }
        };
        body.insert("session_key".into(), json!(session));
        Envelope::new(EventType::RunLiveness, Value::Object(body), session)
    }

    /// 产物登记/更新事件（Epic A R2：Web UI 顶层事件 `artifact.updated`）。
    ///
    /// 负载 `{id, session_key, kind, path, ts}` 与 `file_change::record_artifact_with_session`
    /// 的登记回执对齐，前端据此刷新「文件更改卡片 / 产物面板」。
    pub fn artifact_updated(
        session: &str,
        id: &str,
        session_key: &str,
        kind: &str,
        path: &str,
        ts: i64,
    ) -> Self {
        Envelope::new(
            EventType::ArtifactUpdated,
            json!({
                "id": id,
                "session_key": session_key,
                "kind": kind,
                "path": path,
                "ts": ts,
            }),
            session,
        )
    }

    /// 桌面动作完成事件（Epic C：Web UI 顶层事件 `desktop.action_done`）。
    ///
    /// 负载 `{handle, action, receipt, ts}`，`receipt` 为动作回执（每步经 Recorder 落盘）。
    pub fn desktop_action_done(
        session: &str,
        handle: &str,
        action: &str,
        receipt: &Value,
        ts: i64,
    ) -> Self {
        Envelope::new(
            EventType::DesktopActionDone,
            json!({
                "handle": handle,
                "action": action,
                "receipt": receipt,
                "ts": ts,
            }),
            session,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn sample() -> Envelope {
        Envelope::new(
            EventType::ToolResult,
            json!({ "tool": "edit_file", "ok": true, "nested": { "a": [1, 2, 3] } }),
            "ws.s1",
        )
    }

    #[test]
    fn test_e1_envelope_roundtrip_sse() {
        let env = sample();
        let sse = env.to_sse();
        let back = Envelope::from_sse(&sse).expect("roundtrip");
        assert_eq!(env, back);
    }

    #[test]
    fn test_e1b_roundtrip_json() {
        let env = sample();
        let s = serde_json::to_string(&env).unwrap();
        let back: Envelope = serde_json::from_str(&s).unwrap();
        assert_eq!(env, back);
    }

    /// R65/B1：结构化错误帧把上下文并入 payload 顶层，且不改写 code / message。
    #[test]
    fn test_error_structured_merges_context_without_clobbering() {
        let env = Envelope::error_structured(
            "ws.s1",
            "PLAN_STEP_FAILED",
            "Plan step step-2 failed.",
            json!({ "step_id": "step-2", "step_title": "生成 HTML", "code": "IGNORED" }),
        );
        assert_eq!(env.r#type, EventType::Error);
        let p = &env.payload;
        assert_eq!(p["code"], "PLAN_STEP_FAILED");
        assert_eq!(p["message"], "Plan step step-2 failed.");
        assert_eq!(p["step_id"], "step-2");
        assert_eq!(p["step_title"], "生成 HTML");
    }

    /// 非对象 context 被安全忽略（载荷仍为合法错误帧，不 panic）。
    #[test]
    fn test_error_structured_ignores_non_object_context() {
        let env = Envelope::error_structured("s", "OTHER", "msg", json!("not-an-object"));
        assert_eq!(env.payload["code"], "OTHER");
        assert_eq!(env.payload["message"], "msg");
    }

    /// 错误帧必须自带「还能不能重试」：瞬态可重试，额度/鉴权不可重试。
    #[test]
    fn test_error_structured_carries_retry_verdict() {
        for (code, expected) in [
            ("RATE_LIMITED", true),
            ("TIMEOUT", true),
            ("NETWORK", true),
            ("SERVER", true),
            ("QUOTA_EXCEEDED", false),
            ("AUTH_FAILED", false),
            ("API_KEY_MISSING", false),
            ("REFUSED_BY_POLICY", false),
            ("OTHER", false),
        ] {
            let env = Envelope::error_structured("s", code, "msg", json!({}));
            assert_eq!(
                env.payload["retryable"], expected,
                "code={code} 的重试判定不符"
            );
        }
        // 非 provider 业务码不臆断：宁可不给，也不误导。
        let plan = Envelope::error_structured("s", "PLAN_STEP_FAILED", "msg", json!({}));
        assert!(plan.payload.get("retryable").is_none());
    }

    #[test]
    fn test_e2_v_missing_defaults_to_current() {
        let json = r#"{"type":"status","payload":{},"ts":"2026-08-04T00:00:00Z","session":"core","trace_id":"t1"}"#;
        let env = Envelope::from_sse(json).expect("v 缺失应默认 1");
        assert_eq!(env.v, CURRENT_EVENT_VERSION);
    }

    #[test]
    fn test_e2b_v_future_returns_error() {
        let json = r#"{"v":99,"type":"status","payload":{},"ts":"2026-08-04T00:00:00Z","session":"core","trace_id":"t1"}"#;
        let err = Envelope::from_sse(json).expect_err("未来版本应报错");
        assert_eq!(
            err,
            EventError::UnsupportedVersion(99, CURRENT_EVENT_VERSION)
        );
    }

    #[test]
    fn test_e2c_v_current_ok() {
        let json = r#"{"v":1,"type":"status","payload":{},"ts":"2026-08-04T00:00:00Z","session":"core","trace_id":"t1"}"#;
        let env = Envelope::from_sse(json).expect("当前版本应成功");
        assert_eq!(env.v, 1);
    }

    #[test]
    fn test_to_sse_format() {
        let sse = sample().to_sse();
        assert!(sse.starts_with("data: "));
        assert!(sse.ends_with("\n\n"));
        // 帧体可被独立解析
        let body = sse.trim_start_matches("data:").trim();
        let _: Value = serde_json::from_str(body).unwrap();
    }

    #[test]
    fn test_from_sse_strips_prefix_and_raw() {
        let env = sample();
        let framed = env.to_sse();
        let back = Envelope::from_sse(&framed).unwrap();
        assert_eq!(env, back);

        // 裸 JSON（无 data: 前缀）也能解析
        let raw = serde_json::to_string(&env).unwrap();
        let back2 = Envelope::from_sse(&raw).unwrap();
        assert_eq!(env, back2);
    }

    #[test]
    fn test_event_type_serde_snake_case() {
        let s = serde_json::to_string(&EventType::ToolResult).unwrap();
        assert_eq!(s, "\"tool_result\"");
        let back: EventType = serde_json::from_str("\"tool_result\"").unwrap();
        assert_eq!(back, EventType::ToolResult);
        let all = [
            (EventType::Thinking, "thinking"),
            (EventType::ToolCall, "tool_call"),
            (EventType::ToolResult, "tool_result"),
            (EventType::Approval, "approval"),
            (EventType::Progress, "progress"),
            (EventType::Error, "error"),
            (EventType::Done, "done"),
            (EventType::Status, "status"),
            (EventType::RouterDecision, "router_decision"),
            (EventType::Compaction, "compaction"),
            (EventType::PlanRevision, "plan_revision"),
            (EventType::PlanRun, "plan_run"),
            (EventType::EnsembleProgress, "ensemble_progress"),
            (EventType::TextDelta, "text_delta"),
            (EventType::StepStart, "step_start"),
            (EventType::StepFinish, "step_finish"),
            (EventType::Usage, "usage"),
            (EventType::SessionsChanged, "sessions_changed"),
            (EventType::ArtifactUpdated, "artifact_updated"),
            (EventType::DesktopActionDone, "desktop_action_done"),
            // R1b：编排生命周期 —— 新增变体必须进这张表，否则 as_str 与 from_wire
            // 任一侧漏写都会在这里红（而不是像 `review.done` 那样两侧各写各的）。
            (EventType::AgentStarted, "agent_started"),
            (EventType::AgentStopped, "agent_stopped"),
            (EventType::MemoryRecall, "memory_recall"),
            (EventType::RunHeartbeat, "run_heartbeat"),
            (EventType::ReviewDone, "review_done"),
            (EventType::RunCounters, "run_counters"),
            (EventType::BriefUpdated, "brief_updated"),
            // #33：运行活性跃迁 —— 新增变体必须进这张表（漏一侧即红）
            (EventType::RunLiveness, "run_liveness"),
        ];
        for (ty, name) in all {
            assert_eq!(ty.as_str(), name);
            assert_eq!(serde_json::to_string(&ty).unwrap(), format!("\"{name}\""));
            // 往返：字符串 → 变体必须回来同一个。这条是「声明与实现漂移」的红线 ——
            // 初版 `SUPPORTED_EVENTS` 里写了 `review.done`，而枚举里没有对应变体，
            // 两侧各写各的谁都没报错；有了 from_wire，同类漏写会在这里红。
            assert_eq!(
                EventType::from_wire(name),
                Some(ty),
                "{name} 无法反查回变体"
            );
        }
        // 反向：不在表里的名字必须解析失败（否则 from_wire 变成万能匹配，测试就失去意义）
        for ghost in [
            "review.done",
            "taskBall.notify",
            "session.event.review_done",
            "",
        ] {
            assert_eq!(EventType::from_wire(ghost), None, "{ghost} 不该被接受");
        }
    }

    #[test]
    fn test_new_sets_defaults() {
        let env = Envelope::new(EventType::Thinking, json!({}), "ws.s1");
        assert_eq!(env.v, CURRENT_EVENT_VERSION);
        assert!(!env.trace_id.is_empty());
        let ago = Utc::now() - chrono::Duration::seconds(5);
        assert!(env.ts >= ago, "ts 应接近当前时间");
    }

    #[test]
    fn test_roundtrip_with_nested_payload() {
        let env = Envelope::new(
            EventType::PlanRevision,
            json!({
                "steps": [
                    { "id": "s1", "tool": "read_file" },
                    { "id": "s2", "tool": "edit_file", "deps": ["s1"] }
                ],
                "meta": { "n": 42, "flag": true }
            }),
            "ws.s2",
        );
        let back = Envelope::from_sse(&env.to_sse()).unwrap();
        assert_eq!(env, back);
    }

    #[test]
    fn test_usage_event_carries_cache_tokens() {
        // 前端按这两个字段累加缓存命中率；缺字段时命中率永远是 0（假仪表）。
        let env = Envelope::usage("ws.s1", "deepseek-chat", 1000, 200, 1200, 640, 128);
        assert_eq!(env.r#type, EventType::Usage);
        assert_eq!(env.route_key(), "ws.s1.usage");
        assert_eq!(env.payload["model"], "deepseek-chat");
        assert_eq!(env.payload["prompt_tokens"], 1000);
        assert_eq!(env.payload["completion_tokens"], 200);
        assert_eq!(env.payload["total_tokens"], 1200);
        assert_eq!(env.payload["cache_read_tokens"], 640);
        assert_eq!(env.payload["cache_creation_tokens"], 128);
    }

    #[test]
    fn usage_trace_fields_are_structured_without_message_body() {
        let trace = crate::usage::TraceAttribution {
            run_id: Some("run-7".into()),
            member_id: Some("member-2".into()),
            call_id: Some("request-9".into()),
            messages_bytes: Some(4_096),
            step_index: Some(3),
            ..Default::default()
        };
        let env = Envelope::usage_with_trace(
            "ws.s1",
            "deepseek-chat",
            1_000,
            200,
            1_200,
            640,
            128,
            &trace,
        );
        assert_eq!(env.payload["run_id"], "run-7");
        assert_eq!(env.payload["member_id"], "member-2");
        assert_eq!(env.payload["call_id"], "request-9");
        assert_eq!(env.payload["messages_bytes"], 4_096);
        assert_eq!(env.payload["step_index"], 3);
        assert!(env.payload.get("messages").is_none());
        assert!(env.payload.get("input").is_none());
        assert!(env.payload.get("output").is_none());
        assert!(env.payload.get("argsPreview").is_none());
        assert!(env.payload.get("outputPreview").is_none());
    }

    #[test]
    fn usage_child_frame_carries_root_session_for_parent_ledger() {
        // 子执行会话（编队节点）的用量帧：计量归子键 session，旁路 root_session 带父键，
        // 让前端父轮台账能聚合子用量（修复「父会话台账空」）。
        let trace = crate::usage::TraceAttribution {
            root_session: Some("work-parent".into()),
            ..Default::default()
        };
        let env = Envelope::usage_with_trace(
            "work-parent#node-1",
            "deepseek-chat",
            1_000,
            200,
            1_200,
            0,
            0,
            &trace,
        );
        // 计量会话仍是子键（不改归因），根归属作为旁路标识。
        assert_eq!(env.session, "work-parent#node-1");
        assert_eq!(env.payload["root_session"], "work-parent");
        // 无正文不变量仍然成立。
        assert!(env.payload.get("messages").is_none());
        assert!(env.payload.get("input").is_none());
        assert!(env.payload.get("output").is_none());
    }

    #[test]
    fn usage_main_turn_omits_root_session_to_preserve_cross_tab_isolation() {
        // 主会话直接调用（根==计量）不带 root_session —— P1-1 跨标签隔离不受影响，
        // 无关标签的用量帧不会被误聚合。
        let trace = crate::usage::TraceAttribution::default();
        let env = Envelope::usage_with_trace(
            "agent:main:webchat:tab-a",
            "deepseek-chat",
            10,
            5,
            15,
            0,
            0,
            &trace,
        );
        assert!(env.payload.get("root_session").is_none());
    }

    #[test]
    fn test_route_key_format() {
        let env = Envelope::new(EventType::ToolCall, json!({}), "ws.s1");
        assert_eq!(env.route_key(), "ws.s1.tool_call");
    }

    #[test]
    fn test_ensemble_progress_builder_matches_webui_contract() {
        // 事件名必须精确等于 ensemble_progress —— 网关按 `session.event.{type}`
        // 组帧，前端 useChatRouterDecisionRuntime 只认这一个事件名。
        let p = EnsembleProgress::proposer_start(0, "Captain");
        let env = Envelope::ensemble_progress("ws.s1", &p);
        assert_eq!(env.r#type, EventType::EnsembleProgress);
        assert_eq!(env.route_key(), "ws.s1.ensemble_progress");
        assert_eq!(env.payload["event_type"], "proposer_start");
        assert_eq!(env.payload["proposer_index"], 0);
        assert_eq!(env.payload["proposer_label"], "Captain");
        // 未设置的可选字段不得出现（对齐前端 optional 契约）
        assert!(env.payload.get("elapsed_ms").is_none());
        assert!(env.payload.get("error").is_none());
    }

    #[test]
    fn test_ensemble_progress_finish_carries_model_and_usage() {
        let p = EnsembleProgress::proposer_finish(1, "Copilot", "deepseek-chat", 42)
            .with_usage(11, 22)
            .with_provider("deepseek");
        let env = Envelope::ensemble_progress("ws.s1", &p);
        assert_eq!(env.payload["event_type"], "proposer_finish");
        assert_eq!(env.payload["proposer_index"], 1);
        assert_eq!(env.payload["proposer_model"], "deepseek-chat");
        assert_eq!(env.payload["proposer_provider"], "deepseek");
        assert_eq!(env.payload["elapsed_ms"], 42);
        assert_eq!(env.payload["input_tokens"], 11);
        assert_eq!(env.payload["output_tokens"], 22);
    }

    #[test]
    fn test_ensemble_progress_error_and_aggregator_stages() {
        let e = EnsembleProgress::proposer_error(1, "Copilot", "connection refused", 7);
        assert_eq!(
            e.event_type, "proposer_finish",
            "失败也算结束帧，前端才会收敛该成员"
        );
        assert_eq!(e.error.as_deref(), Some("connection refused"));

        let start = EnsembleProgress::aggregator("start", None);
        let finish = EnsembleProgress::aggregator("finish", Some(9));
        assert_eq!(start.event_type, "aggregator_start");
        assert_eq!(finish.event_type, "aggregator_finish");
        assert_eq!(finish.elapsed_ms, Some(9));
    }

    #[test]
    fn test_ensemble_progress_envelope_roundtrip() {
        let p = EnsembleProgress::proposer_finish(0, "Captain", "m", 5).with_usage(1, 2);
        let env = Envelope::ensemble_progress("ws.s9", &p);
        let back = Envelope::from_sse(&env.to_sse()).expect("roundtrip");
        assert_eq!(env, back);
        let decoded: EnsembleProgress = serde_json::from_value(back.payload).unwrap();
        assert_eq!(decoded, p);
    }

    #[test]
    fn test_mode_changed_builder() {
        let env = Envelope::mode_changed("core", "agent", "bloom");
        assert_eq!(env.r#type, EventType::Status);
        assert_eq!(env.session, "core");
        assert_eq!(env.payload["kind"], "mode.changed");
        assert_eq!(env.payload["from"], "agent");
        assert_eq!(env.payload["to"], "bloom");
    }
}
