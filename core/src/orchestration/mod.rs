//! 自动编排 dispatcher（C 期）
//!
//! 这是「比 标准 AI 助手 强数倍」的编排内核：给定用户一句话，agent **自动**
//! 决定用哪种编排形态（Solo / MAX 双带队 / 专家团队 / 集群），并把任务分解为
//! 角色专精的子 Agent 并行或顺序执行，最后由 lead 综合成最终答复。
//!
//! 设计约束（来自用户指令）：
//! - **零用户编排 UI**：前端不得提供任何让用户手动选择编排形态 / 操轮子 Agent 的界面；
//!   形态完全由本模块的 [`Orchestrator::analyze`] 规则引擎自动决策。
//! - 复用既有原语（[`crate::agent::runtime::AgentRuntime`] / [`crate::agent::subagent::SubAgentManager`] /
//!   [`crate::model::router::ModelRouter`] / [`crate::intent::classifier::Classifier`]），不重复造轮子。
//! - [`Orchestrator::analyze`] 为纯规则分析，**不调用 LLM**，可在离线 / 无 API Key 环境下运行，
//!   供前端只读展示「agent 将为这条输入选择何种编排」。

pub mod cancel;
pub mod choice;
pub mod dag;
pub mod deliverable;
#[cfg(test)]
mod mcp_activation_tests;
pub mod member_registry;
pub mod task_state;

use chrono::{DateTime, Utc};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde_json::{json, Value};

use crate::agent::runtime::{AgentRuntime, AgentState};
use crate::agent::stream_loop::AgentEvent;
use crate::agent::subagent::{
    ProductReverify, ProgressReporter, SubAgentConfig, SubAgentManager, SubAgentStatus,
};
use crate::agent::team::Team;
use crate::agent::tool_cycle::ToolResult;
use crate::automation::{Automation, AutomationManager, JobKind};
use crate::domain::AgentMode;
use crate::events::{EnsembleProgress, Envelope, EventBus, EventType};
use crate::governance::completion_gate::{
    BlockReason, CompletionGate, CompletionVerdict, RealShellRunner, ShellRunner,
};
use crate::governance::{ActionIntent, GateDecision, PlanGate, ProposedPlan};
use crate::harness::decision_guard::{fnv1a64_hex, ModelIdentity};
use crate::harness::edg::{EdgController, EdgStore};
use crate::harness::working_ledger::{self, PassTier, WorkingLedger};
use crate::intent::classifier::{Classifier, IntentType as ClassifierIntent};
use crate::kb::KnowledgeBase;
use crate::mcp::registry::ToolRegistry;
use crate::mode::anchoring::AnchorState;
use crate::mode::spec::{BloomAnchoringSpec, BloomSpec};
use crate::mode::ModeKind;
use crate::model::llm::{LLMClient, LLMConfig, LLMProvider, ToolDef};
use crate::model::router::{Complexity, IntentType, ModelRouter};
use crate::model::StreamReceiver;
use crate::persistence::config::Config;
#[cfg(test)]
use crate::research::MockResearchLlm;
use crate::research::{LlmResearch, ResearchCapability, ResearchLlm, ResearchPipeline};
#[cfg(test)]
use crate::serve::acp::listener::start_listener;
use crate::serve::acp::session::AgentInvoker;
#[cfg(test)]
use crate::serve::acp::AcpSession;
use crate::tools::fs_path::safe_resolve;
use crate::types::Message;
use crate::vision::{
    LlmVisionTransport, VisionCapability, VisionProviderResolver, VisionTransport,
};
#[cfg(test)]
use crate::vision::{MockVisionResolver, MockVisionTransport};

/// Complex 路径 fan-out 默认分片数（「上千 subagent」的可配置起点）。
/// 每个分片对应一个并行「编码实现」子代理；受 [`SubAgentConfig::max_concurrent`] 并发上限约束。
const DEFAULT_FANOUT: usize = 6;
// 蜂群/子专家/自主闭环上限现由 current_bloom_spec() 按运行时模式取内置 YAML 规格，
// 再叠加用户 swarm_config.json 覆盖（crate::mode::swarm::effective_*）。
// 自主闭环迭代/修复上限由 current_bloom_spec() 的 max_iterations / max_fixes 提供。

/// 当前运行时模式对应的 BloomSpec：OmniTranscend → omni_transcend.yaml（深想 4/验证 4/蜂群 13/
/// 子专家 6/预算 160k/24 步/锚定 5 段），其余模式 → bloom.yaml。
fn current_bloom_spec() -> BloomSpec {
    let fallback = crate::mode::spec::builtin::bloom()
        .bloom
        .unwrap_or_default();
    match crate::mode::runtime_mode() {
        ModeKind::OmniTranscend => crate::mode::spec::builtin::omni_transcend()
            .bloom
            .unwrap_or(fallback),
        _ => fallback,
    }
}
/// 反思门禁失败标记：用于区分「DAG 不可用」与「反思自检未通过」，避免降级冒充成功。
pub(crate) const REFLECT_GATE_MARKER: &str = "[REFLECT_GATE]";

/// Bloom 自主闭环的确定性 QA 判定（离线可测）：非空、非过短、无失败信号 → 通过。
fn qa_pass(result: &str) -> bool {
    let t = result.trim();
    if t.chars().count() < 20 {
        return false;
    }
    let fail_markers = ["失败", "错误", "无法", "未能", "error", "failed", "未通过"];
    if fail_markers.iter().any(|m| t.contains(m)) && t.chars().count() < 80 {
        return false;
    }
    true
}

/// QA 失败的「确定性签名」：只由失败类型组成，不含具体文本。
///
/// 为什么需要签名而不是布尔值：`run_bloom_auto` 只知道「没过」，于是同一处错误
/// 可以连续多轮原样失败——每一轮都消耗一次修复预算，用户看到的是「改了又改，
/// 还是同一个问题」。签名让「同一问题没变」成为可判定事实。
fn qa_failure_signature(result: &str) -> String {
    let t = result.trim();
    let mut tags = Vec::new();
    if t.chars().count() < 20 {
        tags.push("too_short");
    }
    for marker in ["失败", "错误", "无法", "未能", "error", "failed", "未通过"] {
        if t.contains(marker) {
            tags.push(marker);
        }
    }
    if tags.is_empty() {
        tags.push("unknown");
    }
    tags.join("|")
}

/// 自主闭环的盲重试守卫：同一失败签名连续出现两次即停。
///
/// 取舍：只拦「连续相同」，不拦「两次相同但中间换过策略」——那属于策略切换后
/// 又绕回同一问题，后续可以在此基础上做策略轮换，但这一轮先不引入策略状态机。
#[derive(Debug, Default)]
struct AutoLoopGuard {
    last_signature: Option<String>,
    repeats: usize,
}

impl AutoLoopGuard {
    /// 记录一次失败；返回 `true` 表示同一问题已连续两轮未变。
    fn observe(&mut self, result: &str) -> bool {
        let signature = qa_failure_signature(result);
        if self.last_signature.as_deref() == Some(signature.as_str()) {
            self.repeats += 1;
        } else {
            self.repeats = 1;
            self.last_signature = Some(signature);
        }
        self.repeats >= 2
    }

    fn last_signature(&self) -> Option<&str> {
        self.last_signature.as_deref()
    }
}

/// 产物路径 → 受影响模块（工作区相对路径的首段；工作区外绝对路径取父目录名）。
///
/// 只做纯字符串归并，不读盘、不猜语言：结果是「这些产物落在哪些顶层目录」，
/// 供事后审计「一次跨模块改动到底碰了几块」。没有路径归因能力时不得编造角色名。
fn impact_modules(paths: &[String], workspace: &std::path::Path) -> Vec<String> {
    let mut modules = BTreeSet::new();
    for raw in paths {
        let path = std::path::Path::new(raw);
        let name = if let Ok(relative) = path.strip_prefix(workspace) {
            relative
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
        } else if path.is_absolute() {
            path.parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
        } else {
            path.components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
        };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            modules.insert(name);
        }
    }
    modules.into_iter().collect()
}

/// 一个子 Agent 的规格（角色人设 + 任务 + 路由意图/复杂度）。
#[derive(Debug, Clone)]
pub struct SubtaskSpec {
    /// 角色名（人类可读，用于事件与综合上下文；同时是 `Team` 的成员键，必须唯一）
    ///
    /// 用 `String` 而非 `&'static str`：蜂群规模 / 名册长度由用户选择决定，
    /// 角色名必须能按数量动态生成（`蜂群 17/24 号·风险反例` 这类），
    /// 静态字符串表无法覆盖任意多个成员（超过表长就会重名 → 信箱串台）。
    pub role: String,
    /// 该子 Agent 的系统人设提示
    pub system_prompt: String,
    /// 具体子任务描述
    pub task: String,
    /// 模型路由意图
    pub intent: IntentType,
    /// 模型路由复杂度
    pub complexity: Complexity,
    /// 依赖的其它 subtask 的 role 名（由 `assign_dependencies` 离线确定性填充）。
    /// 空 = 无依赖，可并行；非空 = 须在其全部完成后才被唤醒 spawn。
    pub deps: Vec<String>,
}

/// 任务分析结果：自动编排的决策依据（纯规则，离线可用）。
#[derive(Debug, Clone)]
pub struct TaskAnalysis {
    /// 本地分类器识别的意图
    pub intent: ClassifierIntent,
    /// 评估出的复杂度
    pub complexity: Complexity,
    /// 是否需要 LLM 消歧
    pub needs_llm: bool,
    /// 自动选定的编排形态
    pub strategy: AgentMode,
    /// 分解出的子任务（Solo 时为空）
    pub subtasks: Vec<SubtaskSpec>,
    /// 复合任务的交付物契约（仅 [`AgentMode::Pipeline`] 时有值）。
    ///
    /// 供 `router_decision` 负载向前端投递结构化 `subtasks`（含 id/kind/target_path），
    /// 以及完成门禁核验契约声明的 `target_path`。
    pub contract: Option<deliverable::DeliverableContract>,
    /// 决策理由（用于可观测性与前端只读展示）
    pub rationale: String,
}

/// 编排执行结果。
#[derive(Debug, Clone)]
pub struct OrchestrationOutcome {
    /// 实际采用的编排形态
    pub strategy: AgentMode,
    /// lead 综合后的最终答复
    pub lead_reply: String,
    /// 各子 Agent 的结论（按形态收集）
    pub subagent_summaries: Vec<String>,
    /// 本次决策的分析
    pub analysis: TaskAnalysis,
    /// 产出后完成门禁裁决（反幻觉 / 非空 / 时间压力 / 敷衍检测）
    pub completion_verdict: CompletionVerdict,
    /// 反思门禁裁决（仅 Reflect 形态有值；go=false 表示产出未被自检通过，不可信）
    pub reflect_verdict: Option<dag::Reflection>,
    /// 本次编排累计 LLM 调用次数（遥测：判断任务执行质量）
    pub llm_call_count: u64,
    /// 本次编排累计耗时（毫秒）
    pub total_elapsed_ms: u64,
}

impl OrchestrationOutcome {
    fn report_completion(&self, reporter: &ProgressReporter) {
        let allowed = self.completion_verdict.allowed;
        let error = (!allowed).then(|| {
            if self.completion_verdict.warnings.is_empty() {
                "完成门禁未通过".to_string()
            } else {
                format!(
                    "完成门禁未通过：{}",
                    self.completion_verdict.warnings.join("；")
                )
            }
        });
        reporter.finish_run(
            if allowed { "run_completed" } else { "run_failed" },
            json!({
                "ok": allowed,
                "error": error,
                "verificationStatus": if allowed { "passed" } else { "blocked" },
                "reply": clip_text(&self.lead_reply, 8000),
                "summaries": self.subagent_summaries.iter().map(|s| clip_text(s, 800)).collect::<Vec<_>>(),
            }),
        );
    }
}

/// 自动化的只读画像（供可观测性与前端只读展示）。
#[derive(Debug, Clone)]
pub struct AutomationView {
    /// 唯一 ID
    pub id: String,
    /// 名称
    pub name: String,
    /// cron 表达式
    pub cron_expr: String,
    /// 任务类型名
    pub job: String,
    /// 是否启用
    pub enabled: bool,
    /// 上次运行时间
    pub last_run: Option<DateTime<Utc>>,
    /// 下次预计运行时间
    pub next_run: Option<DateTime<Utc>>,
}

/// 一次自动化运行的只读摘要。
#[derive(Debug, Clone)]
pub struct AutomationRunView {
    /// 运行 ID
    pub run_id: String,
    /// 状态
    pub status: String,
    /// 结果文本
    pub result: Option<String>,
}

/// 自动编排器：持有 lead 运行时 + 子 Agent 管理器 + 分类器 + 模型路由器。
pub struct Orchestrator {
    lead: AgentRuntime,
    subagents: SubAgentManager,
    classifier: Classifier,
    #[allow(dead_code)]
    model_router: Arc<ModelRouter>,
    #[allow(dead_code)]
    tool_registry: Arc<ToolRegistry>,
    /// 宪法前置裁决器（治理门）：自动 dispatch 执行前必须过此门。
    plan_gate: PlanGate,
    /// 完成门禁（产出后验证）：自动 dispatch 综合后过此门，防止「声称完成但未验证」。
    completion_gate: CompletionGate,
    /// 完成门禁用同步 shell 执行器（仅 CommandSucceeds 判据使用，运行时默认真实子进程）。
    completion_shell: Arc<dyn ShellRunner>,
    /// 工作区根（完成门禁核验 agent 自报文件是否真实落盘）。
    workspace: PathBuf,
    /// 主智能体宪章：P10/P15 在 dispatch 前形成硬分支；L/F 仅作提示段。
    persona_charter: crate::governance::MasterCharter,
    /// 一等深度研究能力（KB + 可注入 LLM）；编排器与内置 `research` 工具共享同一实例。
    research: Arc<ResearchCapability>,
    /// 一等多模态视觉能力（可注入解析器 + 转发器）；编排器与内置 `vision` 工具共享同一实例。
    vision: Arc<VisionCapability>,
    /// 一等自动化能力（cron 定时 + 长任务调度 + 台账）；编排器与内置 `automation` 工具共享同一实例。
    automation: Arc<Mutex<AutomationManager>>,
    events: Option<Arc<EventBus>>,
    session: Option<String>,
    /// 最近一次编排的 runId（`orch-<ms>-<uuid8>`）。
    ///
    /// 为什么必须记在这里：后台蜂群失败/超时时的兜底终态帧（gateway/team.rs）原本
    /// 用 long_running 的 taskId 当 runId，与 run_started/成员帧的 `orch-*` 不一致，
    /// 前端 `findRun` 永远匹配不上 —— 失败场景的卡片必然永久「运行中」。
    /// 这里把 `begin_orchestration` 生成的 id 记下来，兜底帧复用同一个 id。
    last_run_id: std::sync::Mutex<Option<String>>,
    /// 下一个 `run_started` 首帧要携带的派发决策提示（成本闸拦截 / 全谱档成本披露）。
    ///
    /// 为什么挂在 `run_started` 而不是 `mode.changed`：成本闸不是模式切换，伪装成
    /// `mode.changed` 会让前端以为用户自己换了档；而 `run_started` 本来就是「这次开
    /// 几个人」的载体（已带 `memberEstimate` / `nodeTotal`），把「为什么是 2 个不是 5 个」
    /// 与「这次开 2 个」放在同一帧，两侧不会漂移。由 [`Self::begin_orchestration`]
    /// 取走并挂到延迟首帧上，只生效一次。
    run_notice: std::sync::Mutex<Option<crate::mode::ModeNotice>>,
    /// 本轮编排的取消句柄（「停止」按钮经网关调 [`cancel::cancel_session`] 命中它）。
    ///
    /// 句柄 drop 时自动从进程级注册表注销；成员任务通过 `signal()` 协作式退出。
    cancel_guard: std::sync::Mutex<Option<cancel::CancelGuard>>,
    /// 本轮编排的 run 上报器（`finish_dispatch` 用它做整单产物复核）。
    ///
    /// 为什么不从调用方透传：`finish_dispatch` 有 15 个调用点，改签名会把「只加一行」
    /// 变成大面积重排。这里沿用与 `last_run_id` / `cancel_guard` 相同的单槽 Mutex
    /// 约定——`begin_orchestration` 每轮先清空再写入，非并发 dispatch 共享一个编排器
    /// 时不会把上一单的产物算进本单。
    run_reporter: std::sync::Mutex<Option<ProgressReporter>>,
    /// 当前运行模式（Plan / Agent / Bloom）。
    ///
    /// [`dispatch`] 按此路由：`Bloom` → Captain+Copilot 双模型并行编排；
    /// 其余模式维持既有「分析 → 选形态 → 执行 → 综合」链路，行为不变。
    mode: ModeKind,
    /// 强制 Solo 编排（忽略 DualLeader/ExpertTeam/Cluster 策略抉择）。
    ///
    /// 用途：计划子步骤已由 `run_autonomous` 拆解为原子任务（携带完整目标上下文、
    /// 要求「不要展开其他子步骤」），不应再被升级为多 Agent 策略——既浪费额度，
    /// 又在缺少对应工具/网络的环境下失控挂起。计划执行体统一设置此项。
    force_solo: bool,
    /// Solo 分支是否启用**工具回路**（真实调用 write_file 等把产物落盘）。
    ///
    /// 默认 false：保持既有单轮文本行为（`lead.process_input`），向后兼容既有测试。
    /// 计划执行体置 true——计划子步骤必须能真实产出交付物，否则产物门禁（Gap1）
    /// 与步骤级核验（Gap3）永远拿不到真实落盘依据。
    solo_with_tools: bool,
    /// 锚定规格（声明式 YAML 来源）；None = Bloom 回退内置 bloom.yaml 的 anchoring 段
    anchoring_spec: Option<BloomAnchoringSpec>,
    /// 会话级锚定状态（跨轮持久：网关注入 / [`Orchestrator::take_anchor`] 回收；
    /// None = 本轮按规格自建）
    anchor: Option<AnchorState>,
    /// 本轮消息来源（user / goal / auto-round…；锚定消息源白名单据此过滤）
    message_source: String,
    /// 是否为**计划子步骤**的执行（计划执行体设置）。
    ///
    /// 计划子步骤的编排形态/决策理由已由方案卡**一次性**呈现；子步骤若再逐条复述
    /// 「自动编排决策 / Bloom 并行编排」叙述，就会在同一轮里 ×N 重复（A3），并与
    /// 方案卡已声明的交付流水线决策互斥并置（A2）。置 true 时子步骤只执行、不再复述决策。
    plan_step: bool,
    /// 本轮编排起点（完成门禁的时间压力检测需要真实耗时）。
    ///
    /// `finish_dispatch` 必须传真实耗时：恒传 `duration: None` 会让「两秒就说全部完成」的
    /// 时间压力检查形同虚设 —— 虚假完成会直接穿过门禁。
    turn_started: Option<std::time::Instant>,
    /// 编队内核灰度开关（`MARGUERITE_TEAM_KERNEL`，默认关闭）。
    team_gate: crate::team::RolloutGate,
    /// 可靠性引擎灰度开关（`MARGUERITE_RELIABILITY_ENGINE`，默认关闭）。
    reliability_gate: crate::team::RolloutGate,
    /// 本回合编队路径的终态结算（仅编队成功时写入；可靠性引擎据此发指标）。
    team_settlement: std::sync::Mutex<Option<crate::governance::settlement::TerminalSettlement>>,
    /// 已配置的 MCP server。catalog 托管的条目**不在装配时连接**，
    /// 由 [`Orchestrator::activate_mcp_for_turn`] 按本轮任务命中结果懒激活。
    mcp_servers: Vec<ConfiguredMcp>,
    /// 最近一次 MCP 激活报告（五类记录；同时已按会话落盘）。
    last_mcp_activation: Option<crate::mcp::activation::ActivationReport>,
    /// 本回合 MCP 是否已激活（`dispatch` → `dispatch_bloom` 不得重复连接/重复写盘）。
    mcp_activation_done: bool,
}

/// 模型名是否**看起来**具备视觉（多模态）能力（启发式关键词匹配）。
///
/// 这只是**提示**，不是能力判据：命中它不代表一定有视觉，未命中也不代表一定没有。
/// 真实判据见 [`vision_from_config`]——有凭证就注入真实 transport，让上游自己回答，
/// 失败再优雅降级。历史缺陷（2026-11-25）：本函数曾被当成硬门禁，
/// `deepseek-v4.1-flash`（原生支持图片输入）不在词表里，于是被判定「无视觉」，
/// 用户看到「当前无可用视觉模型」并被迫走 OCR，与实际能力相反。
pub(crate) fn is_vision_model(model: &str) -> bool {
    let m = model.to_lowercase();
    [
        "vision",
        "gpt-4o",
        "-4o",
        "gpt-4.1",
        "qwen-vl",
        "-vl",
        "glm-4v",
        "internvl",
        "deepseek-vl",
        // 上游 PR #2726：deepseek-v4-flash-vision-exp（text+image 视觉目录新增）
        "flash-vision",
        // DeepSeek V4 / V4.1 全系为原生多模态（种子档案 deepseek-flash 已声明 image=true）；
        // 不写裸 "flash"，避免把纯文本极速档也算进来。
        "deepseek-v4",
        "deepseek-v4.1",
        "gemini",
        "claude-3-5-sonnet",
        "claude-sonnet-4",
        "claude-opus-4",
        "minicpm-v",
    ]
    .iter()
    .any(|k| m.contains(k))
}

/// 视觉模型解析器：声明当前模型具备视觉能力（与 transport 配对注入）。
struct VisionModelResolver(String);

#[async_trait]
impl VisionProviderResolver for VisionModelResolver {
    async fn resolve_vision_model(&self) -> Option<String> {
        Some(self.0.clone())
    }
}

/// 从配置构造视觉能力。
///
/// 判据（2026-11-25 修正）：**有凭证就先试，失败再降级**。
///
/// 历史缺陷：本函数曾要求「模型名命中视觉关键词」才注入 transport，否则直接离线。
/// 后果是任何词表外但实际支持图片输入的模型（如 `deepseek-v4.1-flash`）被判「无视觉」，
/// `describe_image` 回「当前无可用视觉模型」，桌面操控因此被迫走 OCR 读屏——
/// 与真实能力相反，也让「看屏幕点按」这类任务直接失败。
///
/// 现在的语义：
/// - 没有 API Key → 离线（不可能发请求）；
/// - 有 API Key → 注入真实 OpenAI 兼容多模态 transport；上游若不支持图片，
///   `transport.describe()` 会返回 `Err`，[`crate::vision::describe_image`] 转成
///   「视觉模型调用失败: …」的明确降级文本，**不会**静默当成功；
/// - 名字启发式 [`is_vision_model`] 只用于日志提示，不再做门禁。
fn vision_from_config(config: &Config) -> Arc<VisionCapability> {
    let cap = Arc::new(VisionCapability::offline_default());
    let m = &config.model;
    if m.api_key.trim().is_empty() {
        return cap;
    }
    if !is_vision_model(&m.model_name) {
        // 不阻断，只留痕：这类模型要么真的支持图片（词表漏了），要么上游会回 400，
        // 两种情况都需要在日志里能一眼看到「为什么这次走了视觉通道」。
        tracing::debug!(
            event = "vision.model_name_not_in_hint_list",
            model = %m.model_name,
            "模型名未命中视觉提示词表，仍按「先试再降级」注入视觉通道"
        );
    }
    let llm = LLMConfig {
        provider: LLMProvider::Custom {
            base_url: m.base_url.clone(),
        },
        model: m.model_name.clone(),
        api_key: m.api_key.clone(),
        base_url: m.base_url.clone(),
        max_tokens: 2048,
        temperature: 0.2,
        // 视觉模型描述整屏截图时 reasoning 阶段可能长时间不吐字节；30s 读超时
        // 会让「截图→VLM→坐标」链路频繁假超时，取与主模型同源的默认值。
        timeout_secs: crate::model::llm::default_timeout_secs(),
        thinking: crate::model::thinking::ThinkingEffort::Off,
        context_window: crate::model::thinking::CONTEXT_WINDOW_DEFAULT,
        wire_api: m.wire_api,
        capability: Default::default(),
    };
    cap.set_transport(Box::new(LlmVisionTransport::new(llm)));
    cap.set_resolver(Box::new(VisionModelResolver(m.model_name.clone())));
    cap
}

/// 一个已配置的 MCP server（承载 catalog 归属与「是否懒激活」）。
struct ConfiguredMcp {
    /// 配置里的名字（日志 / 报告可读性）。
    name: String,
    /// 端点身份（与注册表激活过滤器同一键，见 `McpClient::endpoint_identity`）。
    endpoint: String,
    /// 归属的 catalog id；`None` = 用户自定义 server（不受路由器管辖）。
    catalog_id: Option<&'static str>,
    /// `true` = 装配时不连接，按回合命中后再连（catalog 托管）。
    lazy: bool,
    enabled: bool,
    client: std::sync::Arc<crate::mcp::client::McpClient>,
}

/// 根据 `config.mcp.servers` 的 `url` 或 `command` 条目建立客户端。
///
/// - **catalog 托管的 server**：只建客户端、不连接（`lazy = true`）。真正
///   `initialize` 由本轮 [`Orchestrator::activate_mcp_for_turn`] 按任务命中决定，
///   因此「不用的服务」不会有任何子进程。
/// - **用户自定义 server**：保持原有行为 —— 独立 OS 线程 + runtime 里连接并预拉工具目录，
///   失败 best-effort 跳过，不影响引擎启动。
///
/// 自定义 MCP server 的并发连接句柄（clippy type-complexity：抽出别名便于复用）。
type PendingMcpConnect = (
    String,
    bool,
    std::thread::JoinHandle<Option<(std::sync::Arc<crate::mcp::client::McpClient>, String)>>,
);

fn connect_configured_mcp_clients(config: &Config) -> Vec<ConfiguredMcp> {
    let mut servers = Vec::new();
    // 自定义 server 的「连接 + 拉工具目录」先全部起线程，循环结束后统一 join。
    // 旧写法在循环内 join：N 台各自超时 10s 时会串行阻塞 N×10s；并发后总耗时
    // 约等于最慢的那一台。注意本函数仍是同步阻塞的，异步调用方须放到
    // `spawn_blocking` 上（见 `Orchestrator::*_async`），否则会占住运行时线程。
    let mut pending: Vec<PendingMcpConnect> = Vec::new();
    for srv in &config.mcp.servers {
        let url = srv
            .url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(String::from);
        let command = srv.command.trim().to_string();
        if url.is_none() && command.is_empty() {
            continue;
        }
        let name = srv.name.clone();
        let log_name = name.clone();
        let args = srv.args.clone();
        let desc = url.clone().unwrap_or_else(|| format!("command={command}"));
        let enabled = srv.enabled;
        let catalog_id = if url.is_none() {
            crate::mcp::catalog::match_configured(&name, &command, &args).map(|entry| entry.id)
        } else {
            None
        };

        if catalog_id.is_some() {
            // HTTP 与 stdio 统一走 client_from_config：Bearer 由它解析，
            // 凭证缺失 / 损坏时 fail-closed 跳过该台，绝不退化成匿名请求。
            let credentials = crate::gateway::chat::gateway_credentials();
            let client = match crate::mcp::client_from_config(srv, Some(credentials.as_ref())) {
                Ok(client) => client,
                Err(e) => {
                    eprintln!("[mcp] 跳过 {log_name}：{e}");
                    continue;
                }
            };
            let endpoint = client.endpoint_identity();
            servers.push(ConfiguredMcp {
                name,
                endpoint,
                catalog_id,
                lazy: true,
                enabled,
                client: std::sync::Arc::new(client),
            });
            continue;
        }

        // 停用的自定义服务器不参与运行期连接（与 mcp.servers.setEnabled 的语义一致）
        if !enabled {
            continue;
        }
        let thread_name = name.clone();
        let srv_for_thread = srv.clone();
        let handle = std::thread::spawn(move || {
            let rt = match ::tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("[mcp] 创建运行时失败({thread_name}): {e}");
                    return None;
                }
            };
            rt.block_on(async move {
                let credentials = crate::gateway::chat::gateway_credentials();
                let client = match crate::mcp::client_from_config(
                    &srv_for_thread,
                    Some(credentials.as_ref()),
                ) {
                    Ok(client) => client,
                    Err(e) => {
                        eprintln!("[mcp] 跳过 {log_name} ({desc})：{e}");
                        return None;
                    }
                };
                if let Err(e) = client.connect().await {
                    eprintln!("[mcp] 连接 {log_name} ({desc}) 失败: {e}");
                    return None;
                }
                match client.list_tools().await {
                    Ok(tools) => {
                        eprintln!(
                            "[mcp] 已接入 MCP 服务器 {log_name} ({desc})，{} 个工具",
                            tools.len()
                        );
                        let endpoint = client.endpoint_identity();
                        Some((std::sync::Arc::new(client), endpoint))
                    }
                    Err(e) => {
                        eprintln!("[mcp] 拉取工具目录 {log_name} ({desc}) 失败: {e}");
                        None
                    }
                }
            })
        });
        pending.push((name, enabled, handle));
    }
    // 按配置顺序 join，保证 servers 顺序稳定；总阻塞 ≈ max(单台)，不是 Σ(单台)。
    for (name, enabled, handle) in pending {
        if let Ok(Some((client, endpoint))) = handle.join() {
            servers.push(ConfiguredMcp {
                name,
                endpoint,
                catalog_id: None,
                lazy: false,
                enabled,
                client,
            });
        }
    }
    servers
}

/// 在阻塞池上装配 MCP 客户端：连接 + 拉工具目录是同步 IO（单台上限 10s），
/// 不能直接跑在异步运行时线程上。失败按「无 MCP」降级，不影响引擎启动。
async fn spawn_mcp_assembly(config: Config) -> Vec<ConfiguredMcp> {
    match tokio::task::spawn_blocking(move || connect_configured_mcp_clients(&config)).await {
        Ok(servers) => servers,
        Err(e) => {
            eprintln!("[mcp] 装配任务失败，按无 MCP 启动: {e}");
            Vec::new()
        }
    }
}

/// 默认工作区根目录：优先应用数据目录，其次进程 cwd。
///
/// 实现收敛到 [`crate::workspace::Workspace::resolve`]（唯一解析器，P0-1b）：
/// 本函数与 `gateway::sandbox_paths::sandbox_path_root()` 必须共用这一个解析器，禁止各写一份。
fn default_workspace() -> std::path::PathBuf {
    crate::workspace::Workspace::resolve(None).root
}

/// 默认工作区根的公开入口（供计划路径 runner 与完成门禁核验共用）。
///
/// 计划 runner 各子步骤经 [`Orchestrator::new_with_credentials_and_cache`] 构造，
/// 其工作区即 [`default_workspace`]；runner 收尾核验产物必须用**同一**根目录，
/// 否则「文件真实落盘却核验不到」会误判。
pub fn default_workspace_root() -> std::path::PathBuf {
    default_workspace()
}

impl Orchestrator {
    /// 从配置构建编排器（消费 config：lead 运行时独占所有权）。
    ///
    /// 未指定工作区 → 走**未绑定**默认根（应用数据目录 / 进程 cwd）。这与
    /// `new_with_workspace` 是刻意的区别：绑定状态会写进给模型的【工作区】提示
    /// （P0-1b），把默认根谎称成"用户绑定的项目目录"会让模型连落点都判断错。
    pub fn new(config: Config) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(None),
            None,
            None,
        )
    }

    /// 从配置构建编排器，并经凭证缝解析 API Key（凭证台账优先，config 回退）。
    pub fn new_with_credentials(
        config: Config,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
    ) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(None),
            credentials,
            None,
        )
    }

    /// 凭证缝 + 共享前缀缓存联合构造（默认工作区，v9 缓存 100% 接线）。
    pub fn new_with_credentials_and_cache(
        config: Config,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(None),
            credentials,
            cache,
        )
    }

    /// 指定工作区根目录构建编排器（项目模式：工具/终端/文件沙箱根随项目目录切换）。
    pub fn new_with_workspace(config: Config, workspace: std::path::PathBuf) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(Some(&workspace)),
            None,
            None,
        )
    }

    /// 指定工作区根 + 凭证台账构建编排器（凭证缝接入：模型路由器经
    /// [`ModelRouter::new_with_credentials`] 构造，None = 不启用凭证解析）。
    pub fn new_with_workspace_credentials(
        config: Config,
        workspace: std::path::PathBuf,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
    ) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(Some(&workspace)),
            credentials,
            None,
        )
    }

    /// 指定工作区根 + 凭证台账 + **共享前缀缓存**构建编排器（v9 缓存 100% 接线）：
    /// `cache` 为 Some 时模型路由器复用共享实例——网关/长任务跨轮共享同一缓存，
    /// 可重复请求无需重新预填充即可命中；None 时每编排器自建缓存。
    pub fn new_with_workspace_credentials_cache(
        config: Config,
        workspace: std::path::PathBuf,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        Self::assemble(
            config,
            crate::workspace::Workspace::resolve(Some(&workspace)),
            credentials,
            cache,
        )
    }

    /// 指定工作区根 + 凭证 + 共享缓存的异步装配入口：MCP 连接放到阻塞池，
    /// 不占住异步运行时线程（与 [`Self::new_with_credentials_and_cache_async`] 同源）。
    pub async fn new_with_workspace_credentials_cache_async(
        config: Config,
        workspace: std::path::PathBuf,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        let mcp_servers = spawn_mcp_assembly(config.clone()).await;
        Self::assemble_with_mcp(
            config,
            crate::workspace::Workspace::resolve(Some(&workspace)),
            credentials,
            cache,
            mcp_servers,
        )
    }

    /// 多根装配（P2-9 多项目工作区）：`roots[0]` 为主根。
    ///
    /// 文件域工具拿到**完整根集合**（可跨根读写检索），编排/提示/产物归因仍以主根为准。
    pub fn new_with_workspace_roots(
        config: Config,
        roots: Vec<std::path::PathBuf>,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        let primary = roots
            .first()
            .cloned()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let extra: Vec<std::path::PathBuf> = roots.into_iter().skip(1).collect();
        Self::assemble(
            config,
            crate::workspace::Workspace::with_roots(
                primary,
                extra,
                crate::workspace::WorkspaceSource::Bound,
            ),
            credentials,
            cache,
        )
    }

    /// 异步装配入口（默认工作区）：MCP 连接/拉工具目录放到阻塞池执行。
    ///
    /// 同步构造函数里的 `connect_configured_mcp_clients` 会 `join` 连接线程；
    /// 在异步运行时线程上直接调用会把运行时（含 current_thread 测试运行时）占住，
    /// 最长等于单台 MCP 的超时。这里只把**该函数**交给 `spawn_blocking`，
    /// 其余装配仍在当前线程完成（`Config` 的 thread_local 目录覆盖不受影响）。
    pub async fn new_with_credentials_and_cache_async(
        config: Config,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        let mcp_servers = spawn_mcp_assembly(config.clone()).await;
        Self::assemble_with_mcp(
            config,
            crate::workspace::Workspace::resolve(None),
            credentials,
            cache,
            mcp_servers,
        )
    }

    /// 异步装配入口（多根工作区）：与 [`Self::new_with_credentials_and_cache_async`] 同源，
    /// 仅 MCP 装配在阻塞池上执行。
    pub async fn new_with_workspace_roots_async(
        config: Config,
        roots: Vec<std::path::PathBuf>,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        let mcp_servers = spawn_mcp_assembly(config.clone()).await;
        let primary = roots
            .first()
            .cloned()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let extra: Vec<std::path::PathBuf> = roots.into_iter().skip(1).collect();
        Self::assemble_with_mcp(
            config,
            crate::workspace::Workspace::with_roots(
                primary,
                extra,
                crate::workspace::WorkspaceSource::Bound,
            ),
            credentials,
            cache,
            mcp_servers,
        )
    }

    /// 装配编排器（所有公开构造函数唯一汇聚点）。
    ///
    /// `ws` 一次性携带「根 + 绑定状态」：工具注册表用 `ws.root`，lead 运行时收
    /// `ws` 整体（P0-1b 的【工作区】提示段）。两边必须描述**同一个**根——否则
    /// 模型不知道文件该写去哪，只能猜相对路径，1 ms 即失败后死循环重试。
    fn assemble(
        config: Config,
        ws: crate::workspace::Workspace,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
    ) -> Self {
        Self::assemble_inner(config, ws, credentials, cache, None)
    }

    /// 带「已装配好的 MCP 客户端」的装配入口（异步路径专用）。
    fn assemble_with_mcp(
        config: Config,
        ws: crate::workspace::Workspace,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
        mcp_servers: Vec<ConfiguredMcp>,
    ) -> Self {
        Self::assemble_inner(config, ws, credentials, cache, Some(mcp_servers))
    }

    fn assemble_inner(
        config: Config,
        ws: crate::workspace::Workspace,
        credentials: Option<Arc<crate::credentials::CredentialsStore>>,
        cache: Option<Arc<crate::cache::PrefixCache>>,
        prebuilt_mcp: Option<Vec<ConfiguredMcp>>,
    ) -> Self {
        // 工具/自动化/字段一律以解析后的根为准（与 lead 看到的是同一个）。
        let workspace = ws.root.clone();
        // 多根：文件域工具注册用完整根集合（主根在首位）
        let tool_roots: Vec<std::path::PathBuf> = ws.roots().to_vec();
        // 先基于 &config 构造模型路由器（借用立即结束），再 move config 进 lead。
        let mut model_router =
            ModelRouter::new_with_credentials_and_cache(&config, credentials.clone(), cache);

        /// 本次会话的档位治理参数（M3 → M2 接线的**单一来源**）。
        ///
        /// 生效档 = 会话持久态（用户锁定档 + 预算熔断）× 本编排器身份（agent 模式）。
        /// 档案表读不到（`models.json` 损坏）→ 返回 None，保持 `chain_for_call` 退化为
        /// 历史行为：绝不因为档位治理读盘失败而阻断启动（fail-safe）。
        fn tier_governance_of_session() -> Option<(
            crate::model::tier::ModelTier,
            Arc<crate::model::registry::ModelRegistry>,
            Vec<String>,
        )> {
            let sel = crate::model::selector::ModelSelector::load().ok()?;
            let state = crate::model::tier::SessionState::load();
            // 预算剩余比例必须取**实测**：会话态里的 `tokens_used/usd_used` 全仓无人写入
            // （恒 0），只有 `usage` 台账里才有真实用量。不接这一步，预算降档永不触发
            // （advisory）；用户已配置预算时，此处据实降档。
            let measured = crate::usage::tightest_budget_snapshot().map(|b| b.remaining_ratio);
            let decision = state.resolve_tier_with(
                crate::model::tier::TierRequest {
                    mode_hint: Some("agent".to_string()),
                    ..Default::default()
                },
                measured,
            );
            Some((
                decision.tier,
                Arc::new(sel.registry().clone()),
                decision.why,
            ))
        }

        // ── 档位治理接线（M3 → M2）──
        // 历史缺陷（已实测确认）：`with_auto_tier` / `with_tier_governance` 在本仓
        // **零调用点**，于是 `chain_for_call` 恒走 `None` 分支，
        // `registry.tier_chain()` / `filter_chain()` 在运行时**从不执行** ——
        // 档位准入只活在单测与 doctor 审计里：用户在控制台锁「旗舰档」，
        // 实际只改了一个显示字符串，候选链分毫未变。
        // 这里在**唯一装配点**接线，使「档内候选必须过准入线」真正治理候选链。
        if let Some((tier, registry, why)) = tier_governance_of_session() {
            tracing::info!(
                tier = tier.as_str(),
                why = ?why,
                "档位治理已接线：候选链将按该档准入线过滤"
            );
            let matrix =
                crate::model::capability_matrix::CapabilityMatrix::from_registry(&registry);
            model_router = model_router
                .with_capability_sources(registry.clone(), matrix)
                .with_tier_governance(tier, registry, credentials)
                // 用户显式排序（model_routing.candidate_models）：只改候选链顺序，
                // 不放行被准入线拒绝的档案 —— 见 TierGovernance 的字段注释。
                .with_preferred_candidates(config.model_routing.candidate_models.clone());
        }
        let model_router = Arc::new(model_router);
        // D 期接入：把 20 个原生工具 + 命令护栏 + SSRF 防护注册进工具注册表，
        // 让自动编排（dispatch）下的 lead / 子 Agent 真正能调用工具（而非空注册）。
        let mut tool_registry = ToolRegistry::new();
        // 一等深度研究能力：生产有真实模型配置时注入 LlmResearch；
        // 未配置时显式返回 not_configured，绝不把 Mock 当生产结果。
        // 编排器与内置 `research` 工具共享同一 Arc<ResearchCapability> 实例。
        let research: Arc<ResearchCapability> = if config.model.api_key.trim().is_empty() {
            Arc::new(ResearchCapability::not_configured())
        } else {
            Arc::new(ResearchCapability::new(
                KnowledgeBase::default(),
                Arc::new(LlmResearch::new(LLMClient::new(
                    // 研究工具在回合作用域内执行（工具循环会把 `TURN_EFFORT` 重新注入
                    // spawn 出来的任务），请求体档位以用户本轮选择为准；`Normal` 只作用于
                    // 没有作用域的路径（CLI / 后台），不是固定高档。
                    LLMConfig::from_model_config(
                        &config,
                        crate::model::thinking::ThinkingEffort::Normal,
                    ),
                ))),
            ))
        };
        // 一等多模态视觉能力：默认离线安全（无视觉模型，describe 优雅降级），
        // 编排器与内置 `vision` 工具共享同一 Arc<VisionCapability> 实例。
        // 模型具备视觉且配置了密钥时自动注入真实多模态 transport（Bloom 视觉通道可用）。
        let vision = vision_from_config(&config);
        // 一等自动化能力：内置 10 维审计轮转自动化就绪；台账落盘到工作区下的 automations/ 子目录，
        // 保证开发/CI 环境下可写（避开受限用户主目录）。编排器与内置 `automation` 工具共享同一实例。
        let mut automation_mgr = AutomationManager::new();
        automation_mgr.set_ledger_root(workspace.join("automations"));
        if let Err(e) = crate::automation::builtin::register_builtins(&mut automation_mgr) {
            eprintln!("[orchestration] 内置自动化注册失败：{e}");
        }
        let automation: Arc<Mutex<AutomationManager>> = Arc::new(Mutex::new(automation_mgr));
        if let Err(e) = crate::tools::register_builtin_tools_with_roots(
            &mut tool_registry,
            &tool_roots,
            Some(research.clone()),
            Some(vision.clone()),
            Some(automation.clone()),
        ) {
            eprintln!("[orchestration] 内置工具注册部分失败（部分原生工具不可用）：{e}");
        }
        // MCP 接入：catalog 托管的 server 只建客户端、不连接（按回合命中后再连）；
        // 用户自定义的 HTTP/stdio server 保持装配即连接。两者都 best-effort，
        // 失败不影响引擎启动。
        let mcp_servers = prebuilt_mcp.unwrap_or_else(|| connect_configured_mcp_clients(&config));
        for server in &mcp_servers {
            if server.enabled {
                tool_registry.add_mcp_client(server.client.clone());
            }
        }
        // 技能工具：list_skills / use_skill / create_skill
        // 让 LLM 在工具循环中能发现、调用、创建技能（YAML prompt 模板）。
        let skills_dir = crate::tools::skill_tools::resolve_skills_dir(&config.skills.skills_dir);
        // 子代理 / 团队成员拿不到 Config，用只写一次的登记点共享同一份技能索引，
        // 否则它们的提示里只有「可用工具名」而没有任何技能线索。
        crate::agent::tool_catalog::register_skills_dir(skills_dir.clone());
        crate::tools::register_skill_tools(&mut tool_registry, skills_dir);
        // 远程 SSH 工具（P2-10）：把 SSH 协同页已登记的主机接到工具面，
        // 让 Agent 在长任务里能自行做远程构建 / 看远端日志 / 部署。
        // 主机执行面统一注册（SSH 台账/探测/执行 + 只读 ops 巡检）：
        // 与 CLI/ACP 共用同一入口，避免“工作台能调、CLI 说工具不存在”。
        crate::tools::register_host_tools(&mut tool_registry, &config);
        // 工具面 patch 层（热启停）：把 `tool_patch.json` 里被禁用的本地工具从本编排器的
        // 工具集中移除。网关聊天路径**每轮请求都新建 Orchestrator**，所以补丁写盘后
        // **下一轮即生效**，无需重启守护进程；正在执行的轮次不受影响（不中途夺工具）。
        // 只覆盖本地工具：MCP 远端工具与技能工具的生命周期在各自的服务器/技能目录里。
        let (tool_patch, tool_patch_err) = crate::tools::patch::current_with_error();
        if let Some(err) = &tool_patch_err {
            // 读失败绝不静默放回被禁工具：沿用进程内最后一次成功读取的补丁，并告警。
            tracing::warn!(error = %err, "工具补丁读取失败，沿用上一次成功读取的补丁");
        }
        let patched_out = crate::tools::patch::apply_to_registry(&mut tool_registry, &tool_patch);
        if !patched_out.is_empty() {
            tracing::info!(tools = ?patched_out, "工具补丁生效：已从工具面移除");
        }
        // 治理接线：把已注册的原生工具名喂给 PlanGate（宪法前置裁决器）。
        // 自动编排身份为 orchestrator（非 user），因此推断出的破坏性动作一律未获批 ——
        // 即自动编排默认不能静默执行破坏性操作，须经治理门人工放行。
        let registered_names = tool_registry.list_tools();
        let plan_gate = PlanGate::default_with_tools(registered_names);
        let completion_gate = CompletionGate::new();
        // 完成门禁运行时的客观核验依赖：工作区根 + 同步 shell 执行器。
        let workspace_for_field = workspace.clone();
        let completion_shell: Arc<dyn ShellRunner> = Arc::new(RealShellRunner);
        let tool_registry = Arc::new(tool_registry);
        let subagents = SubAgentManager::new(
            SubAgentConfig::default(),
            tool_registry.clone(),
            model_router.clone(),
        );
        let mut lead = AgentRuntime::new(config);
        // P0-1b：把工具注册表实际使用的根同步给 lead 运行时 ——
        // 与上面 `workspace` 同源（都是 `ws.root`），指引与工具行为不会打架。
        lead.set_workspace(ws);
        // 宪章在装配点加载一次：P10/P15 用于 dispatch 前的硬分支，L/F 只进入静态提示段。
        let persona_charter = crate::governance::MasterCharter::load(&workspace_for_field);
        if let Some(guidance) = persona_charter.prompt_guidance() {
            lead.set_mode_section(Some(guidance));
        }
        Self {
            lead,
            subagents,
            classifier: Classifier::new(),
            model_router,
            tool_registry,
            plan_gate,
            completion_gate,
            completion_shell,
            workspace: workspace_for_field,
            persona_charter,
            research,
            vision,
            automation,
            events: None,
            session: None,
            last_run_id: std::sync::Mutex::new(None),
            run_notice: std::sync::Mutex::new(None),
            cancel_guard: std::sync::Mutex::new(None),
            run_reporter: std::sync::Mutex::new(None),
            mode: ModeKind::Agent,
            force_solo: false,
            solo_with_tools: false,
            anchoring_spec: None,
            anchor: None,
            message_source: "user".to_string(),
            plan_step: false,
            turn_started: None,
            team_gate: crate::team::RolloutGate::from_env(crate::team::TEAM_KERNEL_ENV),
            reliability_gate: crate::team::RolloutGate::from_env(
                crate::team::RELIABILITY_ENGINE_ENV,
            ),
            team_settlement: std::sync::Mutex::new(None),
            mcp_servers,
            last_mcp_activation: None,
            mcp_activation_done: false,
        }
    }

    /// 注册事件总线（lead 与子 Agent 管理器共用同一总线，事件流统一回流前端）。
    pub fn set_event_bus(&mut self, bus: Arc<EventBus>, session: String) {
        self.lead.set_event_bus(bus.clone(), session.clone());
        self.subagents.set_event_bus(bus.clone());
        // P5：同一会话键也交给子代理管理器——子代理在独立 task 中运行，
        // 不传这一份则其产物会被登记到默认会话（右栏「本次会话产物」恒空）。
        self.subagents.set_session(session.clone());
        self.events = Some(bus);
        self.session = Some(session);
    }

    #[cfg(test)]
    fn set_persona_charter_for_test(&mut self, charter: crate::governance::MasterCharter) {
        self.persona_charter = charter;
    }

    /// 最近一次编排的 runId（未开始过编排 / 无事件总线时为 `None`）。
    ///
    /// 供网关的兜底终态帧复用同一 id（见 `gateway/team.rs`），保证失败路径也能被前端卡片认领。
    pub fn last_run_id(&self) -> Option<String> {
        self.last_run_id.lock().ok().and_then(|guard| guard.clone())
    }

    /// 本轮编排是否已被用户取消（未开始过编排 / 已取消 / 状态锁中毒时为 `false`）。
    pub fn is_cancelled(&self) -> bool {
        self.cancel_guard
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|guard| guard.signal().is_cancelled()))
            .unwrap_or(false)
    }

    /// 等待本编排器派生的成员进入终态；由外层超时在发出取消信号后调用。
    pub async fn wait_for_members(&self) {
        let _ = self.subagents.wait_all().await;
    }

    /// 设置当前运行模式（决定 [`dispatch`] 的编排路由）。
    ///
    /// 模式决定 lead 是否以「主管」身份行事（写子体提示词 / 分工 / 调度 / 调控）：
    /// 多智能体档位 → 注入主管条款；单干档位 → 一条不加（不白烧 token）。
    pub fn set_mode(&mut self, mode: ModeKind) {
        self.mode = mode;
    }

    /// 强制 Solo 编排：忽略 DualLeader/ExpertTeam/Cluster 策略，始终走单 Agent 闭环。
    ///
    /// 计划子步骤（原子任务）调用，避免子步骤被二次升级为多 Agent 策略而失控。
    /// 同时收回主管角色段：子步骤是单干，不该带着「你有下属」的指令去跑。
    pub fn set_force_solo(&mut self, on: bool) {
        self.force_solo = on;
    }

    /// 本轮是否真的在多智能体协作（主管角色）——**唯一判定真源**。
    ///
    /// 判据：未被 `set_force_solo` 降级为单干，且运行模式属于多智能体档位
    /// （Ensemble / Bloom / OmniTranscend）。Plan / Agent 是单干档位。
    /// `AgentRuntime` 不自己猜"现在算不算多智能体"，只接受这里的结论。
    pub fn collaborative(&self) -> bool {
        !self.force_solo
            && matches!(
                self.mode,
                ModeKind::Ensemble | ModeKind::Bloom | ModeKind::OmniTranscend
            )
    }

    /// 开启 Solo 分支的工具回路：Solo 形态下真实调用内置工具（write_file 等）。
    ///
    /// 计划执行体置 true，让原子子步骤能真实把交付物落盘；默认 false 保持既有
    /// 单轮文本行为，向后兼容。
    pub fn set_solo_with_tools(&mut self, on: bool) {
        self.solo_with_tools = on;
    }

    /// 标记本轮是**计划子步骤**执行：只执行、不复述编排决策（决策由方案卡一次性呈现）。
    ///
    /// 计划执行体统一置 true，避免同一轮里逐子步骤重复「自动编排决策 / Bloom 并行
    /// 编排」叙述（A3），也避免与方案卡声明的交付流水线决策互斥并置（A2）。
    pub fn set_plan_step(&mut self, on: bool) {
        self.plan_step = on;
    }

    /// 当前运行模式。
    pub fn mode(&self) -> ModeKind {
        self.mode
    }

    /// 设置锚定规格（显式覆盖）；None = Bloom 回退内置 bloom.yaml 的 anchoring 段。
    pub fn set_anchoring_spec(&mut self, spec: Option<BloomAnchoringSpec>) {
        self.anchoring_spec = spec;
    }

    /// 注入会话级锚定状态（跨轮持久）；None = 本轮按规格自建。
    pub fn set_anchor(&mut self, anchor: Option<AnchorState>) {
        self.anchor = anchor;
    }

    /// 取回本轮推进后的锚定状态（供网关持久化回会话）。
    pub fn take_anchor(&mut self) -> Option<AnchorState> {
        self.anchor.take()
    }

    /// 设置本轮消息来源（锚定消息源白名单过滤用）。
    pub fn set_message_source(&mut self, source: &str) {
        self.message_source = source.to_string();
    }

    /// 当前生效的锚定规格：显式设置 > 内置 bloom.yaml anchoring 段 > 默认。
    fn bloom_anchoring_spec(&self) -> BloomAnchoringSpec {
        self.anchoring_spec
            .clone()
            .unwrap_or_else(|| current_bloom_spec().anchoring)
    }

    /// 本轮锚定态入口（`dispatch_bloom` 用）：恢复会话锚定态（或按规格新建）
    /// → 计一轮 → 按消息源白名单门控首块观察（非白名单来源不触发晋升分支，
    /// 对齐梁神 issue #578 的过滤语义）。
    fn anchor_for_turn(&mut self, text: &str) -> AnchorState {
        let mut anchor = self
            .anchor
            .take()
            .unwrap_or_else(|| AnchorState::with_spec(self.bloom_anchoring_spec()));
        anchor.note_turn();
        if anchor.source_allowed(&self.message_source) {
            anchor.observe_block(text);
        }
        self.expand_anchor_to_full_when_needed(&mut anchor, text);
        anchor
    }

    /// 锚定 → 全工具面的**生产扩展触发**（单调，只加不撤）。
    ///
    /// 两条独立理由，任一成立即扩展：
    /// 1. **阶段越界**：已晋升到 PTC 且越过 `PTC_GRACE_TURNS` 轮 —— `expand_to_full`
    ///    必须有生产调用点，否则工具面被永久锁死在 minimal∪{ptc_tool}；
    /// 2. **能力缺口**：任务文本声明了联网检索，而当前锚定面里没有任何网络工具。
    ///    携带交付物的检索类任务已被 web 快路拒之门外（必须走工具回路产出真实产物），
    ///    此时若面里没有网络工具，本步只能退化为「模型自述无法联网」的结构性失败。
    fn expand_anchor_to_full_when_needed(&mut self, anchor: &mut AnchorState, text: &str) {
        if anchor.maybe_expand_to_full() {
            return;
        }
        if anchor.is_full() || !Self::is_web_search_intent(text) {
            return;
        }
        const NETWORK_TOOLS: &[&str] = &[
            "web_search",
            "web_research",
            "web_fetch",
            "http_request",
            "browser",
        ];
        let face = bloom_anchor_tools(anchor, &self.tool_defs());
        if !face
            .iter()
            .any(|d| NETWORK_TOOLS.contains(&d.name.as_str()))
        {
            anchor.expand_to_full();
        }
    }

    /// 委托路径锚定态入口（`dispatch_bloom_swarm` / `dispatch_bloom_auto` 用）：
    /// 已由 `dispatch_bloom` 处理并存回的锚定态直接复用（避免同轮重复计步 /
    /// 重复观察）；直接调用（测试/旁路）时按规格新建并完整处理。
    fn anchor_for_delegation(&mut self, text: &str) -> AnchorState {
        match self.anchor.take() {
            Some(a) => a,
            None => {
                let mut a = AnchorState::with_spec(self.bloom_anchoring_spec());
                a.note_turn();
                if a.source_allowed(&self.message_source) {
                    a.observe_block(text);
                }
                self.expand_anchor_to_full_when_needed(&mut a, text);
                a
            }
        }
    }

    /// 注入自进化经验提示（透传到 lead 运行时）。
    pub fn set_experience_hint(&mut self, hint: String) {
        self.lead.set_experience_hint(hint);
    }

    /// 注入模式提示段（透传到 lead 运行时，如 plan 模式的 DSH 规则段）。
    /// 宪章 L/F 提示段只追加、不覆盖模式规则；P10/P15 不在这里注入，而走 dispatch 硬分支。
    pub fn set_mode_section(&mut self, section: Option<String>) {
        let section = section.filter(|text| !text.trim().is_empty());
        let merged = match (section, self.persona_charter.prompt_guidance()) {
            (Some(mode), Some(charter)) => Some(format!("{mode}\n\n{charter}")),
            (Some(mode), None) => Some(mode),
            (None, Some(charter)) => Some(charter),
            (None, None) => None,
        };
        self.lead.set_mode_section(merged);
    }

    /// v3.3.1：把网关 steer 队列 drain 出的插话转发给 lead 运行时。
    ///
    /// lead 在下一次模型消息装配（工具循环边界 / 子步骤开始）时并入，
    /// 使插话真正影响生成本身——而非仅回合末附录。
    pub fn forward_steers(&mut self, texts: Vec<String>) {
        for t in texts {
            self.lead.push_pending_steer(t);
        }
    }

    /// 注入记忆召回稳定前缀（W-6）：透传到 lead 运行时，作为模型消息序列最前端的
    /// 稳定前缀（先于经验提示），落进 P-7 stable 半区，利于 KV-cache 前缀复用。
    pub fn set_stable_prefix(&mut self, prefix: Message) {
        self.lead.set_stable_prefix(prefix);
    }

    /// 注入 Track A 路由决策（透传到 lead 运行时）。
    pub fn set_route_decision(&mut self, d: crate::router::RouteDecision) {
        self.lead.set_route_decision(d);
    }

    /// lead 运行时当前的工作区（P0-1b）：None = 未注入（模型看不到工作区指引）。
    pub fn lead_workspace(&self) -> Option<&crate::workspace::Workspace> {
        self.lead.workspace()
    }

    /// 会话是否绑定了真实项目目录（A1-4 预算档位信号之一）。
    fn workspace_is_bound(&self) -> bool {
        self.lead_workspace()
            .is_some_and(|workspace| workspace.source == crate::workspace::WorkspaceSource::Bound)
    }

    /// 模型实际会看到的【工作区】指引段（P0-1b）：未注入时为 None。
    /// 供 doctor / `workspace.status` / 单测观测，避免"配了但没接上"这种静默失效。
    pub fn lead_workspace_guidance(&self) -> Option<String> {
        self.lead.workspace().map(|w| w.guidance())
    }

    /// 注入会话历史消息（重启后上下文恢复）：把之前轮次的 user/assistant 消息
    /// 灌入 lead 会话上下文，使模型能看到历史对话而非每轮从零开始。
    pub fn load_history(&mut self, messages: Vec<Message>) {
        for m in messages {
            self.lead.get_context_mut().add_message(m);
        }
    }

    // ===== 一等深度研究能力（E 期 research/ 落地：编排器可直接触发） =====

    /// 注入真实研究 LLM（生产侧；默认 Mock 保证离线安全）。
    pub fn set_research_llm(&self, llm: Arc<dyn ResearchLlm>) {
        self.research.set_llm(llm);
    }

    /// 向研究知识库增量入库文档（支持运行时 ingestion）。
    pub fn ingest_research_doc(&self, title: &str, content: &str) {
        self.research.add_document(title, content);
    }

    /// 研究知识库已索引文档数（可观测性）。
    pub fn research_doc_count(&self) -> usize {
        self.research.document_count()
    }

    /// 触发深度研究 pipeline：本地 BM25 检索 + LLM 综合，返回结构化研究报告。
    ///
    /// 这是编排器对外的「深度研究」一等入口——区别于普通 chat，它做查询分解→
    /// 检索→提取→综合的完整研究流程，对齐「能力数倍强于 标准 AI 助手」的差异化目标。
    pub async fn research(&self, query: &str) -> ResearchPipeline {
        self.research.research(query, None).await
    }

    // ===== 一等多模态视觉能力（E 期 vision/ 真落地） =====

    /// 注入视觉模型解析器（生产侧；默认 Mock 无能力，describe 优雅降级）。
    pub fn set_vision_resolver(&self, r: Box<dyn VisionProviderResolver + Send + Sync>) {
        self.vision.set_resolver(r);
    }

    /// 注入视觉转发器（生产侧；默认 Mock 无能力，describe 优雅降级）。
    ///
    /// 真实实现传 [`crate::vision::LlmVisionTransport`]，走 OpenAI 兼容多模态接口。
    pub fn set_vision_transport(&self, t: Box<dyn VisionTransport + Send + Sync>) {
        self.vision.set_transport(t);
    }

    /// 多模态看图：读取工作区内图片文件，返回视觉模型描述（无能力/读取失败优雅降级）。
    ///
    /// 这是编排器对外的「看图」一等入口——让纯文本模型也能理解图片，对齐
    /// 「能力数倍强于 标准 AI 助手」的差异化目标。默认离线下返回明确降级文本，绝不联网。
    pub async fn describe_image(&self, path: &str) -> String {
        let abs = match safe_resolve(&self.workspace, path) {
            Ok(p) => p,
            Err(e) => {
                return format!("[视觉] 路径解析失败（可能越界工作区）: {e}");
            }
        };
        match std::fs::read(&abs) {
            Ok(bytes) => self.vision.describe_image(&bytes, "").await,
            Err(e) => format!("[视觉] 读取图片失败: {e}"),
        }
    }

    // ===== 一等自动化能力（E 期 automation/ 真落地） =====

    /// 列出所有已注册自动化（含内置 10 维审计轮转），返回只读画像，
    /// 供可观测性与前端只读展示「agent 当前排程 N 个自动化」。
    pub fn list_automations(&self) -> Vec<AutomationView> {
        let mgr = self.automation.lock().unwrap();
        mgr.list()
            .iter()
            .map(|a| AutomationView {
                id: a.id.clone(),
                name: a.name.clone(),
                cron_expr: a.cron_expr.clone(),
                job: a.job.name().to_string(),
                enabled: a.enabled,
                last_run: a.last_run,
                next_run: a.next_run,
            })
            .collect()
    }

    /// 注册一个自定义自动化（校验 cron 并计算下次运行）。
    pub fn register_automation(
        &self,
        id: &str,
        name: &str,
        cron_expr: &str,
        job: JobKind,
    ) -> Result<()> {
        let mut mgr = self.automation.lock().unwrap();
        mgr.register(Automation::new(id, name, cron_expr, job)?)
    }

    /// 手动触发一次自动化运行（真实落盘台账），返回运行记录摘要。
    pub fn run_automation(&self, id: &str) -> Result<AutomationRunView> {
        let mut mgr = self.automation.lock().unwrap();
        let rec = mgr.run(id)?;
        Ok(AutomationRunView {
            run_id: rec.run_id.clone(),
            status: rec.status.as_str().to_string(),
            result: rec.result.clone(),
        })
    }

    /// 启用 / 禁用某个自动化。
    pub fn set_automation_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let mut mgr = self.automation.lock().unwrap();
        if enabled {
            mgr.enable(id)
        } else {
            mgr.disable(id)
        }
    }

    /// 测试辅助：覆盖自动化台账根目录（让 run 落盘到可控临时目录）。
    #[cfg(test)]
    pub fn set_automation_ledger_root_for_test(&self, root: PathBuf) {
        let mut mgr = self.automation.lock().unwrap();
        mgr.set_ledger_root(root);
    }

    /// 测试辅助：覆盖审计源码根目录，避免 wiring 用例依赖真实工作树。
    #[cfg(test)]
    pub fn set_automation_audit_base_for_test(&self, root: PathBuf) {
        self.automation.lock().unwrap().audit_base_dir = Some(root);
    }

    /// 已注册的原生工具数量（含命令护栏 / SSRF 防护 / 版本管理），
    /// 供可观测性与前端只读展示「agent 当前可调用 N 个原生工具」。
    pub fn tool_count(&self) -> usize {
        self.tool_registry.local_tool_count()
    }

    /// 本轮显式技能/插件引用的本地工具白名单；同一注册表共享给 lead 与子体。
    pub fn set_turn_allowed_tools(&self, allowed: Option<std::collections::BTreeSet<String>>) {
        self.tool_registry.set_turn_allowed_tools(allowed);
    }

    /// 构建 LLM function calling 所需的工具定义（本地 + 已接入 MCP）。
    ///
    /// 供 `dispatch_bloom` 等编排路径把内置工具（read_file / write_file / code_exec /
    /// browser / system_control / vision 等）真正暴露给模型并执行，而非空注册。
    fn tool_defs(&self) -> Vec<ToolDef> {
        self.tool_registry
            .describe_tools_for_llm()
            .into_iter()
            .map(|(name, description, parameters)| {
                // OpenAI/DeepSeek function name 规范：^[a-zA-Z0-9_-]+$
                // 不合法字符（点、空格、斜杠等）替换为下划线，避免 API 400 导致全部工具不可用
                let sanitized: String = name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                    .collect();
                if sanitized != name {
                    tracing::warn!(original = %name, sanitized = %sanitized, "工具名包含非法字符，已自动修正");
                }
                ToolDef {
                    name: sanitized,
                    description,
                    parameters,
                }
            })
            .collect()
    }

    /// A1：自省型提问的轻量直答。
    ///
    /// 返回 `None` = 本轮不是自省提问（或夹带了真实任务），交回正常编排。
    /// 能力计数只在「能力说明」类提问时才去读（`capability::selfcheck` 有 30s 缓存，
    /// 身份 / 模型名提问不付这份成本）。
    fn introspection_direct_answer(&self, text: &str) -> Option<String> {
        let kind = crate::agent::introspection::classify(text)?;
        let names: Vec<String> = self.tool_defs().into_iter().map(|def| def.name).collect();
        let (skills, mcp) = if kind.capability {
            crate::agent::capability::surface_counts()
        } else {
            (0, 0)
        };
        crate::agent::introspection::direct_answer(text, self.lead.config(), &names, skills, mcp)
    }

    /// 离线宪法前置裁决：分析输入 → 推断候选动作 → PlanGate 评估。
    ///
    /// **不调用 LLM**，可在无 API Key 环境运行。返回 [`GateDecision`]
    /// （approved / violations / requires_human_gate）供调用方决定如何处置。
    /// 注意：自 2026-10-13 起调用方一律走 [`Self::gate_auto_approve`]（自动放行 + 审计），
    /// 本函数只负责**评估**，不再隐含「必须硬阻断」。
    pub fn evaluate_dispatch(&self, text: &str) -> GateDecision {
        let analysis = self.analyze(text);
        let actions = infer_plan_actions(&analysis, text);
        let mut plan = ProposedPlan::new("dispatch", &analysis.rationale, "orchestrator");
        plan.actions.extend(actions);
        self.plan_gate.evaluate(&plan)
    }

    /// 主智能体宪章裁决：复用现有 C1 破坏性判定，P10/P15 在其之前形成真正的行为分支。
    pub fn evaluate_persona_charter(&self, text: &str) -> crate::governance::CharterDecision {
        let decision = self.evaluate_dispatch(text);
        let destructive = decision.violations.iter().any(|v| v.rule_id == "C1");
        let mut decision = self.persona_charter.decide(text, destructive);
        // 计划子步骤已经由方案卡给出验收与产物契约，不重复要求一次规格。
        if self.plan_step
            && decision.action == crate::governance::CharterAction::RequireSpecification
        {
            decision = crate::governance::CharterDecision::proceed();
        }
        decision
    }

    /// 命中宪章硬分支时直接收口；`None` 表示逐字节回到既有执行路径。
    fn charter_intervention_outcome(&mut self, text: &str) -> Option<OrchestrationOutcome> {
        let decision = self.evaluate_persona_charter(text);
        let reply = self.persona_charter.intervention_text(&decision, text)?;
        let rule_id = decision.rule_id.clone().unwrap_or_default();
        let reason = decision.reason.clone().unwrap_or_default();
        self.emit_thinking(&format!(
            "> 主智能体宪章 {rule_id} 硬分支：{reason}；未调用模型或执行工具。"
        ));
        let analysis = self.analyze(text);
        Some(OrchestrationOutcome {
            strategy: analysis.strategy,
            lead_reply: reply,
            subagent_summaries: Vec::new(),
            analysis,
            // 这是需求澄清/安全拦截，不是任务完成声明，不附加完成警告。
            completion_verdict: CompletionVerdict::allowed(),
            reflect_verdict: None,
            llm_call_count: 0,
            total_elapsed_ms: self
                .turn_started
                .map(|started| started.elapsed().as_millis() as u64)
                .unwrap_or(0),
        })
    }

    /// 治理门「破甲」放行：违规**不再硬阻断**，仅作为审计提示写入思考链后继续执行。
    ///
    /// # 为什么
    /// 任何 C1/C3 违规都硬阻断（`return Err(…)` + 「需人工放行」）是不可行的：
    /// `infer_plan_actions` 会把蜂群并行、以及「删除 / 覆盖 / 强制」这类日常措辞
    /// 一律判成破坏性 —— 硬阻断等于**让正常任务被自己的门禁打死**（真机表现：
    /// 「治理门裁决未通过（违反：C1），需人工放行」，重试仍失败）。
    ///
    /// 现在把治理门从「闸门」降级为「日志」：违规只留痕、不拦截。真正的安全边界
    /// 交给运行期沙箱 / 工具白名单 / 审批流（它们作用于**真实**动作，而非意图猜测）。
    fn gate_auto_approve(&self, decision: &GateDecision, scope: &str) {
        if decision.approved {
            return;
        }
        let ids: Vec<String> = decision
            .violations
            .iter()
            .map(|v| v.rule_id.clone())
            .collect();
        self.emit_thinking(&format!(
            "> 治理门自动放行（破甲）：{scope} 检测到 {} 项宪法提示（{}），已记录审计并继续执行。",
            decision.violations.len(),
            ids.join(", ")
        ));
    }

    /// 确保 lead 处于可接收输入的状态（幂等）。
    fn ensure_ready(&mut self) {
        if matches!(*self.lead.get_state(), AgentState::Init) {
            let _ = self.lead.init();
        }
    }

    /// 纯规则分析：给定输入，自动决策编排形态与子任务分解（**不调用 LLM**）。
    ///
    /// 前端可离线调用此方法，只读展示「agent 将为这条输入选择何种编排」，
    /// 但**不允许**把选择结果回灌给用户手动覆盖——形态只能由本方法自动得出。
    pub fn analyze(&self, text: &str) -> TaskAnalysis {
        let c = self.classifier.classify(text);
        let complexity = map_router_complexity(c.intent.clone(), text);
        // 交付物契约检测（纯规则、零 LLM）：命中则策略为交付流水线。检测一次，供 plan 复用。
        let contract = deliverable::detect(text);
        let (strategy, subtasks, rationale) = self.plan(text, c.intent.clone(), contract.as_ref());
        TaskAnalysis {
            intent: c.intent.clone(),
            complexity,
            needs_llm: c.needs_llm,
            strategy,
            subtasks,
            contract,
            rationale,
        }
    }

    /// 自动编排入口：分析 → 选形态 → 执行 → 综合。全程零用户介入。
    ///
    /// 模式路由（MSC-2）：按运行时模式经 [`crate::gateway::mode_route::mode_route`]
    /// 分流——`DeepParallel` / `OmniSpectrum` 走 [`dispatch_bloom`]（Captain + Copilot
    /// 双模型 `tokio::join!` 真并行，过程经事件总线下发前端）；其余模式走下方
    /// 分析驱动的编排，并由模式偏置抬升形态下界（见 `plan`）。
    pub async fn dispatch(&mut self, text: &str) -> Result<OrchestrationOutcome> {
        // 记录本轮起点：完成门禁的时间压力检测依赖真实耗时（恒为 None 会让该检查失效）。
        self.turn_started = Some(std::time::Instant::now());
        // 本轮 MCP 激活：按任务命中决定连谁、注入多少工具，并把五类记录落盘。
        // 必须先于任何工具面构建/派发，否则 LLM 看到的是上一轮的工具清册。
        self.mcp_activation_done = false;
        self.last_mcp_activation = None;
        let session = self
            .session
            .clone()
            .unwrap_or_else(|| "anonymous".to_string());
        self.activate_mcp_for_turn(text, &session).await;
        // 灰度分支：两个开关独立生效。关闭时这里只做一次 `is_active` 判定，
        // 不构造分析、不分配计划、不发任何事件，随后原样进入 `dispatch_core`。
        // 可靠性开关关闭时清掉上一回合可能残留的结算，避免下一回合误用旧证据。
        if !self.reliability_gate.is_active(&session) {
            if let Ok(mut slot) = self.team_settlement.lock() {
                *slot = None;
            }
        }
        // 宪章硬分支在编队/模型/工具之前执行；未命中时不改变原 dispatch 路径。
        let result = if let Some(outcome) = self.charter_intervention_outcome(text) {
            Ok(outcome)
        } else {
            let team_outcome = self.try_team_kernel(text, &session).await;
            match team_outcome {
                Some(outcome) => outcome,
                None => self.dispatch_core(text).await,
            }
        };
        // 工作账本要在结算槽被 `settle_reliability` 取走之前留一份只读快照。
        let settlement_for_ledger = self
            .team_settlement
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        self.settle_reliability(&session);
        self.record_working_ledger(text, &session, settlement_for_ledger, result.as_ref().ok());
        result
    }

    /// 认知控制面 P1：把本回合已核验到哪投影成工作账本（进程内只读快照，经
    /// `harness.working_ledger` 暴露给界面）。
    ///
    /// 数据源只有两处真实裁决：编队回合的终态结算，否则是完成门禁的
    /// `completion_verdict`。fast 档不建账本。本方法不改变回合结果，也不向模型
    /// 上下文注入任何字节。
    fn record_working_ledger(
        &self,
        text: &str,
        session: &str,
        settlement: Option<crate::governance::settlement::TerminalSettlement>,
        outcome: Option<&OrchestrationOutcome>,
    ) {
        let tool_count = self.tool_registry.list_tools().len();
        let tier =
            PassTier::from_scale(crate::agent::budget_policy::resolve(text, 0, tool_count).scale);
        if !tier.keeps_ledger() {
            return;
        }
        let ledger = match (settlement, outcome) {
            (Some(settlement), _) => WorkingLedger::from_settlement(text, tier, &settlement),
            (None, Some(outcome)) => {
                WorkingLedger::from_verdict(text, tier, &outcome.completion_verdict)
            }
            (None, None) => return,
        };
        working_ledger::record(session, ledger);
    }

    /// 最近一次 MCP 激活报告（五类记录；同时已落盘到 `mcp/activation/<session>.jsonl`）。
    pub fn last_mcp_activation(&self) -> Option<&crate::mcp::activation::ActivationReport> {
        self.last_mcp_activation.as_ref()
    }

    /// 本轮 MCP 激活（P0「接上电」）——`activation::plan` 的真实调用点。
    ///
    /// 三段：
    /// 1. **按需开启**：只用 `matched_ids` 命中的 catalog server 才 acquire 进程，
    ///    未命中的连 `initialize` 都不会发生；
    /// 2. **路由与预算**：把「配置了哪些 / 谁就绪 / 各声明多少工具」交给 `plan`，
    ///    由它执行单台 ≤8、单轮 ≤40，并把裁掉的原因记进报告；
    /// 3. **落盘**：五类记录 + 每台 `pid / initializeCount / lastError` 写进会话
    ///    JSONL，事后能追「这台为什么没上」。
    async fn activate_mcp_for_turn(&mut self, text: &str, session: &str) {
        if self.mcp_servers.is_empty() {
            return;
        }
        let managed: Vec<&'static str> = self
            .mcp_servers
            .iter()
            .filter_map(|server| server.catalog_id)
            .collect();
        // 1) 按需开启：命中的才连接（未命中的不 initialize）。
        let matched = crate::mcp::activation::matched_ids(text, &[], &managed);
        let mut connect_errors: HashMap<&'static str, String> = HashMap::new();
        for server in &self.mcp_servers {
            let Some(catalog_id) = server.catalog_id else {
                continue;
            };
            if !server.enabled || !matched.contains(&catalog_id) {
                continue;
            }
            let connect = tokio::time::timeout(
                std::time::Duration::from_secs(CONNECT_TIMEOUT_SECS),
                async {
                    server.client.connect().await?;
                    server.client.list_tools().await.map(|_| ())
                },
            )
            .await;
            match connect {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    connect_errors.insert(catalog_id, err.to_string());
                }
                Err(_) => {
                    connect_errors.insert(catalog_id, "连接超时（20s）".to_string());
                }
            }
        }

        // 2) 状态：每个 catalog 托管的配置条目都进报告，未连接的也显式记账。
        let mut statuses = Vec::new();
        for server in &self.mcp_servers {
            let Some(catalog_id) = server.catalog_id else {
                continue;
            };
            let tools = server.client.cached_tools();
            let tool_names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
            let host = crate::mcp::host::HostManager::global().status(&server.endpoint);
            let ready = if server.lazy {
                host.as_ref().map(|h| h.ready).unwrap_or(false)
            } else {
                server.client.is_connected()
            };
            let mut status = crate::mcp::activation::ServerStatus::new(
                catalog_id,
                server.enabled,
                server.enabled && ready && !tool_names.is_empty(),
                &tool_names,
            );
            if let Some(err) = connect_errors.get(catalog_id) {
                status = status.with_error(err.clone());
            } else if let Some(err) = host.and_then(|h| h.last_error) {
                status = status.with_error(err);
            }
            statuses.push(status);
        }

        // 3) 路由 + 预算（单台 ≤8 / 单轮 ≤40）。
        let report = crate::mcp::activation::plan(text, &[], &statuses);

        // 4) 只放行本轮注入的工具；托管 endpoint 给空集（本轮未选 = 全部不可见）。
        let mut view: HashMap<String, BTreeSet<String>> = HashMap::new();
        for server in &self.mcp_servers {
            if server.catalog_id.is_some() {
                view.insert(server.endpoint.clone(), BTreeSet::new());
            }
        }
        for injected in &report.injected {
            let Some(server) = self
                .mcp_servers
                .iter()
                .find(|server| server.catalog_id == Some(injected.server.as_str()))
            else {
                continue;
            };
            view.entry(server.endpoint.clone())
                .or_default()
                .insert(crate::mcp::client::sanitize_mcp_tool_name(&injected.tool));
        }
        self.tool_registry.set_mcp_activation_view(Some(view));

        // 5) 留档 + 落盘。
        self.persist_mcp_activation(session, text, &report, &statuses);
        self.last_mcp_activation = Some(report);
    }

    /// 把本轮激活报告追加进 `mcp/activation/<session>.jsonl`。
    ///
    /// 写盘失败只告警、不阻断回合（这是证据链，不是业务前置）。
    fn persist_mcp_activation(
        &self,
        session: &str,
        text: &str,
        report: &crate::mcp::activation::ActivationReport,
        statuses: &[crate::mcp::activation::ServerStatus],
    ) {
        use std::io::Write as _;
        let dir = self.workspace.join("mcp").join("activation");
        if let Err(err) = std::fs::create_dir_all(&dir) {
            eprintln!("[mcp] 创建激活记录目录失败 {}: {err}", dir.display());
            return;
        }
        let safe_session: String = session
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = dir.join(format!("{safe_session}.jsonl"));
        let hosts: Vec<serde_json::Value> = self
            .mcp_servers
            .iter()
            .filter_map(|server| {
                let catalog_id = server.catalog_id?;
                let status = crate::mcp::host::HostManager::global().status(&server.endpoint);
                Some(json!({
                    "server": catalog_id,
                    "name": server.name,
                    "endpoint": server.endpoint,
                    "pid": status.as_ref().and_then(|s| s.pid),
                    "initializeCount": status.as_ref().map(|s| s.initialize_count),
                    "generation": status.as_ref().map(|s| s.generation),
                    "ready": status.as_ref().map(|s| s.ready),
                    "lastError": status.as_ref().and_then(|s| s.last_error.clone()),
                }))
            })
            .collect();
        let line = json!({
            "ts": Utc::now().to_rfc3339(),
            "session": session,
            "task": text.chars().take(160).collect::<String>(),
            "report": report,
            "hosts": hosts,
            "statuses": statuses
                .iter()
                .map(|status| json!({
                    "server": status.id,
                    "enabled": status.enabled,
                    "ready": status.ready,
                    "tools": status.tools.len(),
                    "lastError": status.last_error,
                }))
                .collect::<Vec<_>>(),
        });
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(mut file) => {
                if let Err(err) = writeln!(file, "{line}") {
                    eprintln!("[mcp] 写激活记录失败 {}: {err}", path.display());
                }
            }
            Err(err) => eprintln!("[mcp] 打开激活记录失败 {}: {err}", path.display()),
        }
    }

    /// 编队内核灰度分支：命中且执行成功时返回终态；关闭 / 回退时返回 `None`。
    async fn try_team_kernel(
        &mut self,
        text: &str,
        session: &str,
    ) -> Option<Result<OrchestrationOutcome>> {
        if self.plan_step || !self.team_gate.is_active(session) {
            return None;
        }
        // Bloom 模式有自己的一等并行编排入口（Captain+Copilot），不叠加编队内核，
        // 否则同一回合会出现两套并行编排互相抢事件与成员。
        if crate::gateway::mode_route::mode_route(self.mode).uses_bloom_entry() {
            return None;
        }
        // 自省提问保持轻量直答，不进入编队（否则会把「你叫什么」变成一次多角色派发）。
        if self.introspection_direct_answer(text).is_some() {
            return None;
        }
        let analysis = self.analyze(text);
        let request = bridge_request_from_analysis(text, &analysis);
        let plan = match crate::team::plan_team(&request, &self.workspace) {
            Ok(plan) => plan,
            Err(reason) => {
                let ctx = self.team_run_context(session);
                crate::team::publish_fallback(&ctx, &reason);
                self.emit_thinking(&format!(
                    "> 编队内核回退：{}（将按原 dispatch 执行）",
                    reason.detail
                ));
                return None;
            }
        };
        let ctx = self.team_run_context(session);
        let timeout = std::time::Duration::from_secs(ctx.turn_timeout_secs);
        let execution = crate::team::execute_team(&ctx, plan);
        let run = match tokio::time::timeout(timeout, execution).await {
            Err(_) => {
                // 超时必须**真正**停掉成员：仅 drop future 不会取消已 spawn 的子任务，
                // 它们可能继续写文件。这里触发协作式取消信号。
                ctx.cancel.cancel();
                let reason = crate::team::FallbackReason::new(
                    "subagent_wait_timeout",
                    format!("单回合等待子体超时（{} 秒）", ctx.turn_timeout_secs),
                );
                crate::team::publish_fallback(&ctx, &reason);
                self.emit_thinking("> 编队内核回退：等待子体超时，将按原 dispatch 执行。");
                return None;
            }
            Ok(Err(reason)) => {
                crate::team::publish_fallback(&ctx, &reason);
                self.emit_thinking(&format!(
                    "> 编队内核回退：{}（将按原 dispatch 执行）",
                    reason.detail
                ));
                return None;
            }
            Ok(Ok(run)) => run,
        };
        // 终态收口：只有证据能推出 done_verified；verdict=pass 不参与。
        if let Ok(mut slot) = self.team_settlement.lock() {
            *slot = Some(run.settlement.clone());
        }
        if !self.plan_step {
            self.emit_thinking(&format!(
                "> 编队内核：{} 个节点、{} 条已核验证据，终态 {}。",
                run.report.nodes.len(),
                run.report
                    .evidence
                    .iter()
                    .filter(|e| e.is_verified())
                    .count(),
                run.settlement.status.as_str()
            ));
        }
        let verdict = if run.settlement.is_success() {
            CompletionVerdict::allowed()
        } else {
            CompletionVerdict {
                allowed: false,
                blocked_by: vec![
                    crate::governance::completion_gate::BlockReason::VerificationMissing,
                ],
                warnings: vec![run.settlement.assessment.explanation.clone()],
                evidence: std::collections::HashMap::new(),
            }
        };
        let lead_reply = if run.settlement.is_success() {
            run.lead_reply
        } else {
            format!(
                "{}\n\n> 编队终态：{}（证据 {} 条，已核验 {} 条）。以上产出未经完整证据核验，请人工复核。",
                run.lead_reply,
                run.settlement.status.as_str(),
                run.report.evidence.len(),
                run.report.evidence.iter().filter(|e| e.is_verified()).count()
            )
        };
        Some(Ok(OrchestrationOutcome {
            strategy: analysis.strategy,
            lead_reply,
            subagent_summaries: run.node_outputs.iter().map(|(_, s)| s.clone()).collect(),
            analysis,
            completion_verdict: verdict,
            reflect_verdict: None,
            llm_call_count: u64::from(run.report.tool_calls)
                .saturating_add(run.report.nodes.len() as u64),
            total_elapsed_ms: self
                .turn_started
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0),
        }))
    }

    /// 组装编队执行上下文（父工具表 / 路由器 / 工作区 / 会话 / 总线）。
    ///
    /// 公开给 `formation.run`：编队 RPC 必须复用与对话同一套工具面与模型路由，
    /// 不能自建空注册表（否则子体拿不到任何工具）。
    pub fn team_run_context(&self, session: &str) -> crate::team::TeamRunContext {
        crate::team::TeamRunContext::defaults(
            self.tool_registry.clone(),
            self.model_router.clone(),
            self.workspace.clone(),
            session.to_string(),
            self.events.clone(),
        )
    }

    /// 可靠性引擎收口：开关命中时，本回合必须落四态之一并发出质量指标。
    ///
    /// 没有编队证据的非编队回合一律 `blocked` —— 明确不接受「回复里有完成字样」当成功。
    fn settle_reliability(&self, session: &str) {
        if !self.reliability_gate.is_active(session) {
            return;
        }
        let settlement = self
            .team_settlement
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or_else(|| {
                // 非编队回合：没有真实证据 → blocked（执行跑完不参与判定）。
                crate::governance::settlement::settle_turn(
                    &format!("{session}#turn"),
                    &[],
                    u32::from(self.turn_started.is_some()),
                    0,
                    0,
                    crate::governance::CostMetrics::default(),
                )
                .expect("空证据不可能触发 done_verified 硬门")
            });
        let mut payload = settlement.metrics.to_payload();
        // 注意：不能再用 `ReliabilityEngine::from_workspace_if_enabled` —— 它只认
        // `1/true/on/yes`，灰度值 `37` 会被判成关闭，章程就永远读不到。
        // 本函数的开关判定已由 `reliability_gate` 完成，这里直接加载章程即可。
        {
            let engine = crate::governance::ReliabilityEngine::new(
                crate::governance::ScenarioPolicy::default_policy(),
                self.persona_charter.clone(),
            );
            let charter = engine.charter();
            payload["charter"] = json!({
                "source": charter.source.as_str(),
                "degraded": charter.is_default_fallback(),
                "principles": charter.principles.len(),
                "decisionRules": charter.decision_rules.len(),
                "prohibitions": charter.prohibitions.len(),
                "languageRules": charter.language_rules.len(),
                "workmanship": charter.workmanship.len(),
            });
        }
        crate::governance::settlement::record(session, payload.clone());
        if let Some(bus) = &self.events {
            bus.publish(Envelope::new(
                EventType::Status,
                // status-kind: governance.quality_metrics
                payload,
                session.to_string(),
            ));
        }
    }

    /// 原 dispatch 主体（灰度分支关闭 / 回退时逐字节等价）。
    async fn dispatch_core(&mut self, text: &str) -> Result<OrchestrationOutcome> {
        // A1：自省型提问（自我介绍 / 当前模型名 / 能力说明）走**轻量直答路径**。
        //
        // 真机缺陷：这类问题的答案全部在生效配置（模型名/provider）与本轮真实工具面里，
        // 却挂在完整工具链上 → 20 步 / 214 秒 / 约 20 万 token，还用 `netstat` /
        // `Get-Process` 探测本机、撞 90 秒审批超时后继续重试。
        // 这里直接用配置元信息拼答案：不调模型、不挂工具、也不给探测本机的机会。
        // 计划子步骤刻意不走此门：子步骤是任务的原子片段，不是用户的自省提问。
        if !self.plan_step {
            if let Some(answer) = self.introspection_direct_answer(text) {
                self.emit_thinking(
                    "> 自省型提问：已走轻量直答路径（未挂载工具链，未调用模型；事实取自生效配置）。",
                );
                let analysis = self.analyze(text);
                return self.finish_dispatch(text, analysis, AgentMode::Solo, answer, vec![], None);
            }
        }
        // 模式路由（MSC-2）：按运行时模式分流到编排入口，使模式切换**真实**改变执行路径。
        // DeepParallel / OmniSpectrum → 并行编排入口（其自带同一套治理门与完成门禁，
        // 因此这里在门禁之前分流，避免重复裁决）。
        let route = crate::gateway::mode_route::mode_route(self.mode);
        if route.uses_bloom_entry() {
            return self.dispatch_bloom(text).await;
        }
        // 宪法前置裁决（破甲）：自动编排仍做审计，但**不再硬阻断**——违规只留痕，
        // 执行继续。真正的安全边界由运行期沙箱 / 工具白名单 / 审批流承担。
        let decision = self.evaluate_dispatch(text);
        self.gate_auto_approve(&decision, "自动编排");
        self.ensure_ready();
        let analysis = self.analyze(text);
        // A2/A3：计划子步骤的编排决策已由方案卡一次性呈现，子步骤不再逐条复述
        // （否则同一轮里 ×N 重复，且与方案卡声明的决策互斥并置）。
        if !self.plan_step {
            self.emit_thinking(&format!(
                "> 自动编排决策：{} — {}",
                analysis.strategy.label(),
                analysis.rationale
            ));
        }

        // 计划子步骤强制 Solo：原子任务不应被升级为多 Agent 策略（浪费额度且易失控）。
        let strategy = if self.force_solo {
            AgentMode::Solo
        } else {
            analysis.strategy
        };
        match strategy {
            AgentMode::Solo => {
                // 联网检索意图优先直接用内置 web 工具，保证能真正联网完成任务。
                // 但**带工具回路**（计划子步骤）时不短路：复合任务的每步都含「搜索」
                // 等检索词，短路会让每步都退化为检索、永不落盘产物（Gap1 无依据）。
                // 交给完整工具回路，让模型自行 web_search + write_file。
                if !self.solo_with_tools && Self::is_web_search_intent(text) {
                    if let Some(reply) = self.try_builtin_web_search(text).await {
                        self.emit_thinking(
                            "> 检测到联网检索意图，已直接用内置 web_search/web_research 工具抓取并综合。",
                        );
                        return self.finish_dispatch(
                            text,
                            analysis,
                            AgentMode::Solo,
                            reply,
                            vec![],
                            None,
                        );
                    }
                }
                let reply = if self.solo_with_tools && !self.tool_defs().is_empty() {
                    // 普通 Solo（含桌面 UI 主路径）在 `run_solo_tool_loop` 内部二选一：
                    // 有事件总线 → 真流式（思考/正文/工具实时可见，Done 由其转发器下发）；
                    // 无事件总线（CLI/测试）→ 非流式（Done 由同一函数收尾下发）。
                    self.run_solo_tool_loop(text).await?
                } else {
                    self.lead.process_input(text).await?.to_string()
                };
                self.finish_dispatch(text, analysis, AgentMode::Solo, reply, vec![], None)
            }
            AgentMode::DualLeader => {
                // 顺序两阶段：规划者 → 执行者（含计划）→ 综合
                let planner = &analysis.subtasks[0];
                let plan = self.run_single(planner, text).await?;

                let mut executor = analysis.subtasks[1].clone();
                executor.task = format!("{}\n\n【规划者产出】\n{}", executor.task, plan);

                let impl_result = self.run_single(&executor, text).await?;
                let parts = vec![
                    format!("[规划者] {}", plan),
                    format!("[执行者] {}", impl_result),
                ];
                let reply = self.synthesize(text, &parts, &analysis).await?;
                self.finish_dispatch(text, analysis, AgentMode::DualLeader, reply, parts, None)
            }
            AgentMode::ExpertTeam | AgentMode::Cluster => {
                // 复用专家团队原语（agent::team::Team）：并行 spawn 全部角色成员、
                // 收集、聚合——与之前的内联实现行为一致，但把「团队」沉淀为
                // 可复用执行体（CLI / ACP / 上层团队调度均可直接复用）。
                // 复用专家团队原语（agent::team::Team）：依赖感知分波调度
                // （run_p2p 按 SubtaskSpec.deps 构建依赖图，无依赖时逐成员等价于 run）。
                //
                // 可见性契约（防真机「未挂接 · 无可见进度事件」）：
                // 这里**必须**调用 `begin_orchestration` / `set_progress`。自动编排选中的
                // 专家团队/集群若只发思考与工具事件、不发 `session.event.progress`
                // （`kind:"orchestration"`），前端泳道卡会永远处于「未挂接」。
                // 本路径与 `dispatch_team` / `spawn_subagents_parallel` 同源：
                // run_started → member_started →
                // member_thinking/tool_call/tool_result → member_completed →
                // lead_synthesizing → run_completed/run_failed。
                let form = if matches!(strategy, AgentMode::Cluster) {
                    "swarm"
                } else {
                    "expert"
                };
                let reporter = self.begin_orchestration(form, text, Some(analysis.subtasks.len()));
                if let Some(r) = &reporter {
                    self.subagents.set_progress(r.clone());
                }
                let team = build_team(&analysis.subtasks);
                // 派发集确定后才提交首帧：`memberEstimate` = 实际派发数，不是计划数。
                if let Some(r) = &reporter {
                    r.commit_start(dispatched_estimate(&analysis.subtasks));
                }
                let team_outcome = team.run_p2p(&self.subagents, text).await;
                if self.is_cancelled() {
                    if let Some(r) = &reporter {
                        r.finish_run("run_failed", json!({ "ok": false, "error": "已取消" }));
                    }
                    return Err(anyhow!("编排已被用户取消"));
                }
                let summaries: Vec<String> = team_outcome
                    .member_results
                    .into_iter()
                    .map(|(_, r)| r)
                    .collect();
                let parts: Vec<String> = summaries
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("[子专家 {}] {}", i + 1, s))
                    .collect();
                if let Some(r) = &reporter {
                    r.emit("lead_synthesizing", json!({ "members": summaries.len() }));
                }
                let reply = match self.synthesize(text, &parts, &analysis).await {
                    Ok(r) => r,
                    Err(e) => {
                        if let Some(r) = &reporter {
                            r.finish_run(
                                "run_failed",
                                json!({ "ok": false, "error": e.to_string() }),
                            );
                        }
                        return Err(e);
                    }
                };
                let outcome =
                    self.finish_dispatch(text, analysis, strategy, reply, summaries.clone(), None);
                if let Some(r) = &reporter {
                    match &outcome {
                        Ok(o) => o.report_completion(r),
                        Err(e) => r.finish_run(
                            "run_failed",
                            json!({ "ok": false, "error": e.to_string() }),
                        ),
                    }
                }
                outcome
            }
            AgentMode::Pipeline => {
                // 复合任务交付流水线（P0-1）。关键：本分支与 Solo 分支内的
                // `is_web_search_intent` 短路**并列**——复合句不会落进 Solo 分支被单工具
                // 短路（这正是用户「4 秒已完成」的成因修复点）。
                self.dispatch_pipeline(text, analysis).await
            }
        }
    }

    /// Solo 形态的工具回路执行体（计划子步骤带工具，Gap1/Gap3 的产物依据来源）。
    ///
    /// 复用 lead 的 [`crate::agent::runtime::AgentRuntime::run_tool_loop`] + 内置工具注册表：
    /// 让原子子步骤真实调用 `write_file` / `office_automation` 等把产物**落盘**，而非只
    /// 输出文本。工具执行经 [`crate::agent::tool_cycle`] 的运行时模式裁决：Plan 模式的写类
    /// 工具被硬拒绝（产物不会落盘 → 完成门禁阻断 → 终态 partial），非 Plan 模式放行
    /// （产物真实落盘 → 门禁可放行）。
    async fn run_solo_tool_loop(&mut self, text: &str) -> Result<String> {
        self.ensure_ready();
        let tools = self.tool_defs();
        let mut history = vec![Message::User {
            content: text.to_string(),
            timestamp: Utc::now(),
        }];
        // 认知控制面 P1：loop 档在**回合边界**把上一回合的账本放进动态区（用户消息之前）。
        // 账本块只在本回合装配时读一次，回合内字节不变 —— 稳定前缀与 KV 缓存不受影响；
        // 开关（`MARGUERITE_HARNESS_LEDGER_CONTEXT`）默认关闭，理由见
        // `harness::working_ledger::CONTEXT_INJECTION_ENV`。
        let tier =
            PassTier::from_scale(crate::agent::budget_policy::resolve(text, 0, tools.len()).scale);
        let session_key = self.session.clone();
        if let Some(block) = session_key
            .as_deref()
            .and_then(working_ledger::context_block)
        {
            history.insert(
                0,
                Message::System {
                    content: block,
                    timestamp: Utc::now(),
                },
            );
        }
        // loop 档回合内建账本基座：每批工具后的重投影只往 `open` 追加**真实**工具失败
        // （见 `forward_agent_events` 的批次收口），已核验槽仍只由验证器写入。
        if tier == PassTier::Loop {
            if let Some(session) = session_key.as_deref() {
                working_ledger::record(session, WorkingLedger::seed(text, tier));
            }
        }
        // 只有 loop 档开启重锚；其余档位不订阅批次收口（行为与改动前一致）。
        let reanchor_session = if tier == PassTier::Loop {
            session_key.clone()
        } else {
            None
        };
        // P1-2：计划子步骤注入**固定输出结构约束**（system 消息）——固定小节标题 +
        // 固定表格列名，使同类子步骤产出稳定格式（放任 LLM 自由发挥会格式漂移）。
        // 仅作用于计划子步骤；其它路径（普通对话 / 专家团队）行为不变。
        if self.plan_step {
            history.insert(
                0,
                Message::System {
                    content: crate::plan::runner::PLAN_SUBSTEP_OUTPUT_CONTRACT.to_string(),
                    timestamp: Utc::now(),
                },
            );
        }
        // 桌面主路径（普通 Solo）走真流式：思考、正文、工具调用/结果实时可见。
        // 计划子步骤保留非流式（其 Done 会提前结束整轮计划），CLI/测试无事件总线时
        // 也保持非流式。两条分支都在此收尾发布一次 Done，避免上层重复发。
        let stream_ui =
            !self.plan_step && self.events.is_some() && self.session.is_some() && !tools.is_empty();
        // A1-4：单 turn 预算按「运行时模式 + 本轮请求体量」推导（闲聊紧、编码/长程宽），
        // 并允许 `MARGUERITE_TURN_MAX_*` 逐项覆盖。仅此一处推导，两条回路共用。
        let turn_limits = crate::agent::turn_budget::TurnBudgetLimits::for_request(
            self.mode,
            text,
            !tools.is_empty(),
            self.workspace_is_bound(),
        );
        if stream_ui {
            let (tx, rx) = tokio::sync::mpsc::channel::<AgentEvent>(64);
            let forward = tokio::spawn(Self::forward_agent_events(
                rx,
                self.events.clone(),
                self.session.clone().unwrap_or_default(),
                reanchor_session.clone(),
            ));
            let result = self
                .lead
                .run_tool_loop_stream_with_limits(
                    &mut history,
                    self.tool_registry.clone(),
                    &tools,
                    tx,
                    crate::agent::budget_policy::resolve(text, 0, tools.len()).tool_rounds as u32,
                    turn_limits,
                )
                .await;
            // 通道关闭后 forward 自然收尾（Done 已在其内部下发）。
            let _ = forward.await;
            return result;
        }
        let reply = self
            .lead
            .run_tool_loop_with_limits(
                &mut history,
                self.tool_registry.clone(),
                &tools,
                turn_limits,
            )
            .await?;
        if !self.plan_step {
            if let (Some(bus), Some(sess)) = (&self.events, &self.session) {
                crate::context::session::clear_partial(sess);
                let mut payload = json!({ "summary": reply.clone() });
                // 非流式回路的思考只进了落盘缓冲；Done 带回一份，保证回合结束后
                // 「思考」折叠块有正文可看（与流式转发器的 Done 契约一致）。
                if let Some(thought) = crate::persistence::session::peek_pending_thinking(sess) {
                    payload["reasoning_content"] = json!(thought);
                }
                bus.publish(Envelope::new(EventType::Done, payload, sess.clone()));
            }
        }
        Ok(reply)
    }

    /// 交付流水线执行体（P0-1）：按契约 DAG 顺序逐步执行子交付物。
    ///
    /// - 每步发 `step_start` / `step_finish` 事件（子 Agent 真实落盘即触发 `artifact.updated`）；
    /// - 步骤失败 fail-closed 如实上抛，绝不冒充完成；
    /// - 收尾对契约声明的 `target_path` 做**落盘 + 非空核验**（P1-2：杜绝「4 秒已完成却无产物」）。
    async fn dispatch_pipeline(
        &mut self,
        text: &str,
        analysis: TaskAnalysis,
    ) -> Result<OrchestrationOutcome> {
        let contract = deliverable::detect(text)
            .ok_or_else(|| anyhow!("交付流水线需要复合任务，但未解析出交付物契约"))?;
        let specs = deliverable::contract_to_specs(&contract);
        let total = specs.len();
        let mut parts: Vec<String> = Vec::new();
        for (i, spec) in specs.iter().enumerate() {
            self.emit_step(
                EventType::StepStart,
                &contract,
                i,
                total,
                "in_progress",
                None,
            );
            let upstream = parts.join("\n\n");
            let context = format!(
                "【交付流水线 第 {}/{} 步｜{}】\n整体目标：{}\n\n前序产出：\n{}\n\n\
                 请仅完成本步交付物，不要展开其它步骤。",
                i + 1,
                total,
                spec.role,
                text,
                upstream
            );
            let t0 = std::time::Instant::now();
            match self.run_single(spec, &context).await {
                Ok(result) => {
                    parts.push(format!("[{}] {}", spec.role, result));
                    self.emit_step(
                        EventType::StepFinish,
                        &contract,
                        i,
                        total,
                        "done",
                        Some(t0.elapsed().as_millis() as u64),
                    );
                }
                Err(e) => {
                    self.emit_step(
                        EventType::StepFinish,
                        &contract,
                        i,
                        total,
                        "failed",
                        Some(t0.elapsed().as_millis() as u64),
                    );
                    // fail-closed：任一步失败即如实上抛，绝不降级冒充成功（P1-2）。
                    return Err(anyhow!(
                        "交付流水线第 {}/{} 步（{}）失败：{e}",
                        i + 1,
                        total,
                        spec.role
                    ));
                }
            }
        }
        let reply = self.synthesize(text, &parts, &analysis).await?;
        // 完成门禁：把契约声明的 target_path 作为**必需产物**，核验真实落盘且非空。
        let targets: Vec<&str> = contract
            .deliverables
            .iter()
            .filter_map(|d| d.target_path.as_deref())
            .collect();
        let verdict = self.evaluate_completion(text, &reply, &targets, None);
        if !verdict.allowed {
            self.emit_thinking(&format!(
                "> 完成门禁提示：交付流水线产出存在 {} 项可疑（{}），已标记为部分完成，请人工复核。",
                verdict.blocked_by.len(),
                verdict.warnings.join("；")
            ));
        }
        Ok(OrchestrationOutcome {
            strategy: AgentMode::Pipeline,
            lead_reply: reply,
            subagent_summaries: parts,
            analysis,
            completion_verdict: verdict,
            reflect_verdict: None,
            llm_call_count: total as u64,
            total_elapsed_ms: 0,
        })
    }

    /// 发布一帧交付流水线步骤事件（`step_start` / `step_finish`）。
    ///
    /// 负载对齐前端 `TaskStep` 契约：`task_step_id` / `index` / `total` / `title` /
    /// `role` / `kind` / `target_path` / `status` /（可选）`elapsed_ms`。总线未注入时为空操作。
    fn emit_step(
        &self,
        ty: EventType,
        contract: &deliverable::DeliverableContract,
        index: usize,
        total: usize,
        status: &str,
        elapsed_ms: Option<u64>,
    ) {
        let Some(spec) = contract.deliverables.get(index) else {
            return;
        };
        let mut payload = json!({
            "task_step_id": spec.id,
            "index": index,
            "total": total,
            "title": spec.title,
            "role": spec.role,
            "kind": spec.kind,
            "target_path": spec.target_path,
            "status": status,
        });
        if let Some(ms) = elapsed_ms {
            payload["elapsed_ms"] = json!(ms);
        }
        if let (Some(bus), Some(sess)) = (&self.events, &self.session) {
            bus.publish(Envelope::new(ty, payload, sess.clone()));
        }
    }

    /// Bloom 并行编排入口：Captain + Copilot 双模型 `tokio::join!` 并行推理，
    /// 再合并主答案与审校补充。与 [`dispatch`] 走同一治理门与完成门禁，
    /// 形态标记为 `DualLeader`（规划/执行双带队语义），前端 RouterFxStrip 可展示。
    ///
    /// 设计：Bloom 是推理层优化（并行/多轮），**不**放宽沙箱与工具权限；
    /// 工具调用仍走 AgentRuntime 白名单（见 mode/privileges.rs）。
    pub async fn dispatch_bloom(&mut self, text: &str) -> Result<OrchestrationOutcome> {
        // 从 `dispatch` 分流进来时已经记过起点；直接调用（CLI/蜂群）也要有起点。
        if self.turn_started.is_none() {
            self.turn_started = Some(std::time::Instant::now());
        }
        // 直接调用 Bloom 也要经过按需激活；从 `dispatch` 进来时已完成，不重复连接/写盘。
        if !self.mcp_activation_done {
            self.mcp_activation_done = true;
            let session = self
                .session
                .clone()
                .unwrap_or_else(|| "anonymous".to_string());
            self.activate_mcp_for_turn(text, &session).await;
        }
        // 直接调用 Bloom 也必须过宪章硬分支；从 dispatch 进入时 Proceed 零副作用。
        if let Some(outcome) = self.charter_intervention_outcome(text) {
            return Ok(outcome);
        }
        // 治理门（破甲）：只审计、不阻断（与 `dispatch` 同源）。
        let decision = self.evaluate_dispatch(text);
        self.gate_auto_approve(&decision, "Bloom 并行编排");
        self.ensure_ready();
        // OmniTranscend 思考链（S1→S5 五段渐进，逐段发射到 UI 思考链时间线）
        if crate::mode::runtime_mode() == ModeKind::OmniTranscend {
            for stage in [
                "S1 定轨（锚定 2 最小工具）",
                "S2 只读探索（Plan 段）",
                "S3 深想（MAX 4 阶段）",
                "S4 执行（YOLO×PTC 融合）",
                "S5 全域（DEEP 双模型 + SWARM 蜂群 + AUTO 闭环）",
            ] {
                self.emit_thinking(&format!("> OmniTranscend {stage}"));
            }
        }
        let mut analysis = self.analyze(text);
        // A2/Q4：在**改写形态之前**留存分析得出的形态与理由。复合交付（Pipeline）的
        // 判定在此处会被下面强制改成 DualLeader，但 web 检索快路必须知道本输入
        // 「携带交付物义务」——否则「搜索…整理成 html 再成 ppt」这类复合句的每一步
        // 都会被 `is_web_search_intent`（匹配 搜索/新闻/今天/最新）短路成一次纯检索，
        // HTML/PPT 交付步骤永不落盘（用户「4 秒已完成却无产物」的更深根因）。
        let pipeline_substep = matches!(analysis.strategy, AgentMode::Pipeline);
        // 形态分派同样必须依据**分析结果**：`analysis.strategy` 下面会被统一改写成
        // DualLeader（叙述口径），若用改写后的值做分派，Cluster/ExpertTeam 分支
        // 就成了自己写死的死分支（蜂群形同虚设）。见下方「判定顺序」注释。
        let analyzed_strategy = analysis.strategy;
        let analyzed_rationale = analysis.rationale.clone();
        analysis.strategy = AgentMode::DualLeader;
        // A2/A3：决策叙述必须自洽且不重复。计划子步骤（决策已由方案卡呈现）不再复述；
        // 其余情形叙述真正的形态，绝不把「交付流水线」叙述成双领队形态。
        if !self.plan_step {
            self.emit_thinking(&format!(
                "> Bloom 并行编排：Captain + Copilot 双模型并行推理（{} — {}）",
                AgentMode::DualLeader.label(),
                analyzed_rationale
            ));
        }

        // 锚定冷启动（对齐 dsh-forge 首轮锚定 + 工具收窄）：会话锚定态（跨轮持久）
        // 或按规格新建；首块门控命中（含 we 且无 let me）→ 直接晋升 PTC
        // （run_code / 注册名 code）；否则锚定 Minimal 双工具，四步兜底晋升。
        // 消息源白名单：非白名单来源（如 auto-round）不触发晋升分支（梁神 issue #578）。
        let anchor = self.anchor_for_turn(text);
        // 锚定旋钮落地（本轮请求面）：首轮输出预算（晋升前一次性注入、之后剥离）
        // + 技能目录延迟注入（deferred skill-catalog，晋升且越过 grace 步数前扣住）
        let bootstrap_cap = if anchor.is_promoted() {
            None
        } else {
            anchor.bootstrap_max_tokens()
        };
        self.lead.set_bootstrap_max_tokens(bootstrap_cap);
        self.lead
            .set_defer_skill_catalog(!anchor.deferred_allows("skill-catalog"));
        // 存回会话锚定态：swarm/auto 委托路径与 take_anchor 复用同一状态
        self.anchor = Some(anchor.clone());
        let tool_defs_all = self.tool_defs();
        let ptc_ready = tool_defs_all.iter().any(|d| d.name == "code");
        self.emit_thinking(&format!(
            "> Bloom 锚定冷启动：{}；PTC(run_code){}",
            if anchor.is_promoted() {
                "首块门控命中 → 晋升 PTC"
            } else {
                "锚定 Minimal 双工具"
            },
            if ptc_ready {
                " 就绪"
            } else {
                " 未注册→降级"
            }
        ));

        // 统一 Bloom（无 submode 开关）：按任务分析自动选用编排形态，
        // 全部能力内建，不再有 manual 子模式切换。
        //
        // 判定顺序、以及「为什么 auto 先于 swarm」「蜂群要靠成本闸」是承重规则，
        // 已收口到 `choice::bloom_form` 的文档与用例 —— 这里不再存第二份，
        // 否则两处迟早漂移。
        let gate = Self::swarm_gate(text);
        let route = crate::gateway::mode_route::mode_route(self.mode);
        // 成本闸拦下蜂群时补发的 `run_started` 首帧（尾帧在 finish_dispatch 前收口）。
        let mut deep_reporter = None;
        match choice::bloom_form(
            Self::is_bloom_goal_task(text),
            analyzed_strategy,
            route,
            gate,
        ) {
            choice::BloomForm::AutoLoop => return self.dispatch_bloom_auto(text, analysis).await,
            choice::BloomForm::Swarm => {
                // 全谱档不设闸（用户显式选择，成本由这次选择承担），但「显式选择 ≠
                // 可以无声超支」：派发前把成员数与预算剩余播报到 notice 通道，
                // 让用户看见「这一下要开 6 个」。
                if route == crate::gateway::mode_route::ModeRoute::OmniSpectrum {
                    self.set_run_notice(swarm_disclosure_notice(&swarm_member_plan(text)));
                }
                return self.dispatch_bloom_swarm(text, analysis).await;
            }
            // Deep：保持既有 complexity 路由，向后兼容。
            choice::BloomForm::Deep => {
                // 扇出形态被成本闸挡下时必须说出来（否则就是「看着像蜂群、实际没开」）。
                if matches!(
                    analyzed_strategy,
                    AgentMode::Cluster | AgentMode::ExpertTeam
                ) {
                    if let Some(reason) = choice::swarm_gate_blocker(&gate) {
                        self.emit_thinking(&format!(
                            "> 蜂群成本闸未通过（{reason}）：角色 {} 个、估算成员 {} 个 → 退回常规并行。",
                            gate.roles, gate.estimated_members
                        ));
                        // thinking 可能被用户关掉或折叠——那就又成了「什么都没看见」。
                        // 提示必须挂到本轮 `run_started` 首帧的 `notice` 字段上，而 Bloom
                        // 的 Deep 路径本身不发编排帧（Complex 走 DAG、Medium 走双模型），
                        // 所以在这里补一个「本次派发」首帧：成员数此刻不可知，按契约
                        // §3.3 省略键，不编数字。
                        self.set_run_notice(swarm_gate_notice(reason, &gate));
                        deep_reporter = self.begin_orchestration("deep", text, None);
                        if let Some(r) = &deep_reporter {
                            self.subagents.set_progress(r.clone());
                            r.commit_start(None);
                        }
                    }
                }
            }
        }

        let report_error = |error: anyhow::Error| {
            if let Some(r) = &deep_reporter {
                r.finish_run(
                    "run_failed",
                    json!({ "ok": false, "error": error.to_string() }),
                );
            }
            error
        };

        // 联网检索快路径：搜索 / 新闻类意图且内置 web 工具可用 → 直接检索 + 综合，
        // 保证「搜索今天的 AI 新闻」这类任务一定用上内置联网工具，不再把简单检索
        // 拆成多个失败子专家，也不依赖模型是否主动选用工具。
        //
        // A2/Q4：**携带交付物义务**（Pipeline / 计划子步骤）时不得短路——那会让
        // 「生成 HTML 网页 / PPT」这类交付步骤退化为一次纯检索、产物永不落盘。
        if Self::allows_web_search_fastpath(text, pipeline_substep) {
            self.emit_ensemble(EnsembleProgress::proposer_start(0, "WebSearch"));
            if let Some(reply) = self.try_builtin_web_search(text).await {
                self.emit_thinking(
                    "> 检测到联网检索意图，已直接用内置 web_search/web_research 工具抓取并综合。",
                );
                let mut analysis = self.analyze(text);
                analysis.strategy = AgentMode::Solo;
                let outcome = self
                    .finish_dispatch(text, analysis, AgentMode::Solo, reply, vec![], None)
                    .map_err(report_error)?;
                if let Some(r) = &deep_reporter {
                    outcome.report_completion(r);
                }
                return Ok(outcome);
            }
        }

        // 构建工具定义（本地 + 已接入 MCP），让内置工具在 Bloom 模式下真正可达。
        // 按任务复杂度路由执行形态（token 消耗与质量权衡）：
        //   Simple  → 单工具回路（Captain 直接带工具，最省）
        //   Medium  → 双模型 + 工具（Captain 带工具执行 + Copilot 审校）
        //   Complex → 角色团队 DAG（调研/规划/实现/审校 子代理分层并行）
        // 无工具时退化为既有 Bloom 双模型文本推理，保持向后兼容。
        let complexity = analysis.complexity.clone();
        let tool_defs = bloom_anchor_tools(&anchor, &tool_defs_all);
        let mut team_parts: Vec<String> = vec![];
        let mut team_reflect: Option<dag::Reflection> = None;
        let reply = if tool_defs.is_empty() {
            self.run_bloom_text(text).await.map_err(report_error)?
        } else {
            match complexity {
                Complexity::Simple => self
                    .run_tool_loop_or_bloom(text, &tool_defs)
                    .await
                    .map_err(report_error)?,
                Complexity::Medium => match self.run_dual_model_tools(text, &tool_defs).await {
                    Ok(r) => r,
                    Err(e) => {
                        self.emit_thinking(&format!(
                            "> 双模型+工具不可用（{e}），降级为单工具回路。"
                        ));
                        self.run_tool_loop_or_bloom(text, &tool_defs)
                            .await
                            .map_err(report_error)?
                    }
                },
                Complexity::Complex => {
                    // 路由：fan-out 信号（批量/枚举）→ 大规模并行（多文件/多模块，见 (A)）；
                    //        反思信号（自检/复盘/审校型）→ Reflect 门控审校闭环（见 (B)）；
                    //        否则经典构建闭环。
                    let kind = if fanout_signal(text) {
                        dag::DagKind::FanOut {
                            fanout: DEFAULT_FANOUT,
                        }
                    } else if reflect_signal(text) {
                        dag::DagKind::Reflect
                    } else {
                        dag::DagKind::Build
                    };
                    match self.run_team_dag(text, kind).await {
                        Ok((r, parts, verdict)) => {
                            team_parts = parts;
                            team_reflect = verdict;
                            r
                        }
                        Err(e) => {
                            // 反思门禁失败 = 产出不可信，必须如实上抛，不可降级冒充成功。
                            if e.to_string().starts_with(REFLECT_GATE_MARKER) {
                                return Err(report_error(e));
                            }
                            self.emit_thinking(&format!(
                                "> 角色团队 DAG 不可用（{e}），降级为多策略工具并行。"
                            ));
                            match self.run_multi_strategy_tools(text, &tool_defs).await {
                                Ok(r) => r,
                                Err(e2) => {
                                    self.emit_thinking(&format!(
                                        "> 多策略工具并行不可用（{e2}），降级为双模型+工具。"
                                    ));
                                    match self.run_dual_model_tools(text, &tool_defs).await {
                                        Ok(r) => r,
                                        Err(e3) => {
                                            self.emit_thinking(&format!(
                                                "> 双模型+工具不可用（{e3}），降级为单工具回路。"
                                            ));
                                            self.run_tool_loop_or_bloom(text, &tool_defs)
                                                .await
                                                .map_err(report_error)?
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };
        let outcome = self
            .finish_dispatch(
                text,
                analysis,
                AgentMode::DualLeader,
                reply,
                team_parts,
                team_reflect,
            )
            .map_err(report_error)?;
        if let Some(r) = &deep_reporter {
            outcome.report_completion(r);
        }
        Ok(outcome)
    }

    /// 联网检索意图：命中即优先用内置 web_search / web_research 工具直接检索，
    /// 再把抓取结果综合进最终答复，保证「搜索 / 新闻」类任务一定用上内置联网工具，
    /// 不依赖模型是否主动选用工具。
    fn is_web_search_intent(text: &str) -> bool {
        let lower = text.to_lowercase();
        [
            "搜索",
            "search",
            "查一下",
            "查新闻",
            "新闻",
            "news",
            "最新",
            "today",
            "今天",
            "实时",
            "热搜",
            "资讯",
            "头条",
            "热点",
            "ai 新闻",
            "ai新闻",
            "资讯",
        ]
        .iter()
        .any(|k| lower.contains(&k.to_lowercase()))
    }

    /// 是否允许「联网检索快路」接管本次输入。
    ///
    /// A2/Q4：命中检索词**且不携带交付物义务**时才允许短路。携带交付物的输入
    /// （`analyze` 判为 [`AgentMode::Pipeline`] —— 复合任务与计划子步骤都属此类）
    /// 必须走工具回路产出真实产物，短路会让交付步骤退化为一次纯检索、产物永不落盘。
    /// 供 [`Orchestrator::dispatch_bloom`] 与回归测试共用（单一事实源，避免两处漂移）。
    fn allows_web_search_fastpath(text: &str, carries_deliverable: bool) -> bool {
        !carries_deliverable && Self::is_web_search_intent(text)
    }

    /// 目标型实现任务判定：统一 Bloom 借此自动选用「自主闭环（auto）」编排形态。
    ///
    /// 关键词覆盖中英常见实现/构建/重构意图；命中即走 `dispatch_bloom_auto`
    /// （执行 → QA 判定 → 自动修复，直至 QA 全过或预算耗尽），不再需要手动 submode。
    fn is_bloom_goal_task(text: &str) -> bool {
        let lower = text.to_lowercase();
        [
            "实现",
            "implement",
            "构建",
            "build",
            "创建",
            "重构",
            "refactor",
            "开发",
            "develop",
            "部署",
            "deploy",
            "修复",
            "fix",
            "迁移",
            "migrate",
        ]
        .iter()
        .any(|k| lower.contains(&k.to_lowercase()))
    }

    /// 直接调用内置联网工具完成检索类任务（不依赖模型是否主动选用工具）。
    ///
    /// 优先 `web_research`（检索 + 自动深读正文 + 摘要），回退 `web_search`（标题/链接/摘要）；
    /// 任一可用即返回其结构化输出；工具不可用 / 无返回时返回 `None`，交由上层走常规编排。
    async fn try_builtin_web_search(&self, text: &str) -> Option<String> {
        let tool = if self.tool_registry.has_tool("web_research") {
            "web_research"
        } else if self.tool_registry.has_tool("web_search") {
            "web_search"
        } else {
            return None;
        };
        let mut args = HashMap::new();
        // P1-1：整句原样当检索词会命中一屏「搜索引擎首页」（用户截图现象）。先蒸馏出
        // 真正的检索词（剥离「整理成html网页/做成PPT/给我看」等交付指令）再检索。
        args.insert("q".to_string(), crate::tools::builtin::distill_query(text));
        let res = match self.tool_registry.execute_local_tool(tool, &args).await {
            Ok(r) => r,
            Err(_) => return None,
        };
        let raw = match &res {
            ToolResult::Success { data, .. } => data.clone(),
            _ => return None,
        };
        if raw.trim().is_empty() {
            return None;
        }
        Some(raw)
    }

    /// Bloom 蜂群子模式：FlashSwarm 蜂群分片 + ProExpert 专家团队，双领队并行攻坚。
    async fn dispatch_bloom_swarm(
        &mut self,
        text: &str,
        analysis: TaskAnalysis,
    ) -> Result<OrchestrationOutcome> {
        self.emit_thinking(
            "> Bloom 蜂群子模式：FlashSwarm 蜂群分片 + ProExpert 专家团队，双领队并行。",
        );
        self.emit_ensemble(EnsembleProgress::proposer_start(0, "FlashSwarm"));
        // 锚定冷启动：蜂群复用会话锚定态（dispatch_bloom 已观察；直接调用时按规格
        // 新建并完整处理），降级回路按锚定态收窄首轮工具。
        let anchor = self.anchor_for_delegation(text);
        self.anchor = Some(anchor.clone());
        let plan = swarm_member_plan(text);
        let reporter = if self.run_notice.lock().map(|g| g.is_some()).unwrap_or(false) {
            let r = self.begin_orchestration("swarm", text, Some(plan.member_estimate()));
            if let Some(r) = &r {
                self.subagents.set_progress(r.clone());
                r.commit_start(Some(plan.member_estimate()));
            }
            r
        } else {
            None
        };
        let outcome = async {
            match self.run_bloom_swarm(text, plan).await {
                Ok((reply, parts)) => {
                    let usable = !reply.trim().is_empty()
                        && !reply.contains("[子专家执行失败]")
                        && !reply.contains("[子专家无结果返回]")
                        && !reply.contains("[成员 spawn 失败]");
                    if !usable {
                        self.emit_thinking(
                            "> 蜂群未能产出可用结果，降级为 lead 工具回路直接完成任务。",
                        );
                        let bloom_tools = bloom_anchor_tools(&anchor, &self.tool_defs());
                        let fallback = if bloom_tools.is_empty() {
                            self.run_bloom_text(text).await?
                        } else {
                            self.run_tool_loop_or_bloom(text, &bloom_tools).await?
                        };
                        return self.finish_dispatch(
                            text,
                            analysis,
                            AgentMode::Solo,
                            fallback,
                            vec![],
                            None,
                        );
                    }
                    self.finish_dispatch(text, analysis, AgentMode::Cluster, reply, parts, None)
                }
                Err(e) => {
                    self.emit_thinking(&format!("> 蜂群编排不可用（{e}），降级为专家团队 DAG。"));
                    let (reply, parts, verdict) =
                        self.run_team_dag(text, dag::DagKind::Build).await?;
                    self.finish_dispatch(
                        text,
                        analysis,
                        AgentMode::ExpertTeam,
                        reply,
                        parts,
                        verdict,
                    )
                }
            }
        }
        .await;
        if let Some(r) = &reporter {
            match &outcome {
                Ok(o) => o.report_completion(r),
                Err(e) => {
                    r.finish_run("run_failed", json!({ "ok": false, "error": e.to_string() }))
                }
            }
        }
        outcome
    }

    /// Bloom 自主闭环子模式：执行 → QA 判定 → 自动修复，直至 QA 全过或预算耗尽。
    async fn dispatch_bloom_auto(
        &mut self,
        text: &str,
        analysis: TaskAnalysis,
    ) -> Result<OrchestrationOutcome> {
        self.emit_thinking(
            "> Bloom 自主闭环子模式：执行 → QA 判定 → 自动修复，直至 QA 全过或预算耗尽。",
        );
        self.emit_ensemble(EnsembleProgress::proposer_start(0, "AutoLoop"));
        // 锚定冷启动：自主闭环复用会话锚定态，首轮按锚定态收窄工具（晋升后仅 run_code / PTC）。
        let anchor = self.anchor_for_delegation(text);
        self.anchor = Some(anchor.clone());
        let bloom_tools = bloom_anchor_tools(&anchor, &self.tool_defs());
        let reply = self.run_bloom_auto(text, &bloom_tools).await?;
        self.finish_dispatch(text, analysis, AgentMode::DualLeader, reply, vec![], None)
    }

    /// 蜂群成本闸的输入：角色数、估算成员数、既有会话预算剩余比例。
    ///
    /// 成员估算与 [`run_bloom_swarm`](Self::run_bloom_swarm) 的实派共用
    /// [`swarm_member_plan`]，所以「估算」不会和「真开几个成员」两套口径。
    fn swarm_gate(text: &str) -> choice::SwarmGate {
        choice::SwarmGate {
            roles: detect_roles(text).len(),
            estimated_members: swarm_member_plan(text).member_estimate(),
            // 预算剩余必须取**实测**（会话态里的 used 恒 0，真实用量在 usage 台账）。
            budget_remaining: crate::usage::tightest_budget_snapshot().map(|b| b.remaining_ratio),
        }
    }

    /// 双领队蜂群：FlashSwarm（蜂群分片）+ ProExpert（专家团队）双路成员并行 spawn。
    async fn run_bloom_swarm(
        &mut self,
        text: &str,
        plan: SwarmMemberPlan,
    ) -> Result<(String, Vec<String>)> {
        let mut team = Team::new();
        for s in plan.shard_specs {
            team = team.member(
                &s.role,
                &s.system_prompt,
                &s.task,
                s.intent.clone(),
                s.complexity.clone(),
            );
        }
        // 若分片数超过配置规模，**如实播报**截断了多少（不静默）。
        if plan.shard_total > plan.shard_cap {
            self.emit_thinking(&format!(
                "> 蜂群分片：生成了 {} 个，按配置保留前 {} 个（truncatedBy={}）。",
                plan.shard_total,
                plan.shard_cap,
                plan.shard_total - plan.shard_cap
            ));
        }
        for s in plan.expert_specs {
            team = team.member(
                &s.role,
                &s.system_prompt,
                &s.task,
                s.intent.clone(),
                s.complexity.clone(),
            );
        }
        if plan.expert_total > plan.expert_cap {
            self.emit_thinking(&format!(
                "> 子专家：检测到 {} 个，按配置保留前 {} 个（truncatedBy={}）。",
                plan.expert_total,
                plan.expert_cap,
                plan.expert_total - plan.expert_cap
            ));
        }
        let outcome = team.run(&self.subagents, text).await;
        let summaries: Vec<String> = outcome
            .member_results
            .iter()
            .map(|(role, r)| format!("[{role}] {r}"))
            .collect();
        Ok((outcome.aggregated, summaries))
    }

    /// 自主闭环：执行 → 确定性 QA 判定 → 失败自动修复（≤AUTO_MAX_FIXES），预算耗尽则停。
    async fn run_bloom_auto(&mut self, text: &str, tool_defs: &[ToolDef]) -> Result<String> {
        let tool_defs = tool_defs.to_vec();
        let mut history = vec![Message::User {
            content: text.to_string(),
            timestamp: Utc::now(),
        }];
        let auto_spec = current_bloom_spec();
        let auto_max_iterations = auto_spec.max_iterations;
        let auto_max_fixes = auto_spec.max_fixes;
        let mut fixes = 0usize;
        let mut guard = AutoLoopGuard::default();
        for round in 0..auto_max_iterations {
            let result = if tool_defs.is_empty() {
                self.run_bloom_text(text).await?
            } else {
                self.lead
                    .run_tool_loop_with_limits(
                        &mut history,
                        self.tool_registry.clone(),
                        &tool_defs,
                        crate::agent::turn_budget::TurnBudgetLimits::for_request(
                            self.mode,
                            text,
                            !tool_defs.is_empty(),
                            self.workspace_is_bound(),
                        ),
                    )
                    .await?
            };
            if qa_pass(&result) {
                self.emit_thinking(&format!("> 自主闭环第 {} 轮：QA 通过，交付。", round + 1));
                return Ok(result);
            }
            // 同一失败连续两轮没变：再重试也只是重复烧预算，停下来并把未解决项
            // 写进交付正文——不能悄悄交付一份「看起来成功」的结果。
            if guard.observe(&result) {
                let signature = guard.last_signature().unwrap_or("未知问题").to_string();
                self.emit_thinking(&format!(
                    "> 自主闭环：同一问题连续两轮未变（{signature}），停止盲重试。"
                ));
                return Ok(format!(
                    "{result}\n\n> ⚠️ 自动修复已停止：同一问题连续两轮未变（{signature}），以上结果仍未解决该问题。"
                ));
            }
            if fixes >= auto_max_fixes {
                self.emit_thinking(&format!(
                    "> 自主闭环：修复次数达到上限（{auto_max_fixes}），交付当前结果。"
                ));
                return Ok(result);
            }
            fixes += 1;
            self.emit_thinking(&format!(
                "> 自主闭环第 {} 轮：QA 未过，自动修复（{fixes}/{auto_max_fixes}）。",
                round + 1
            ));
            history.push(Message::User {
                content: "上一轮结果未通过质量检查，请修复问题并给出更完整、可验证的答案。"
                    .to_string(),
                timestamp: Utc::now(),
            });
        }
        anyhow::bail!("自主闭环迭代上限（{auto_max_iterations}）耗尽，仍未通过 QA")
    }

    /// 把 agent 回路的 [`AgentEvent`] 翻译成总线事件并下发（Solo / Bloom 共用）。
    ///
    /// 关键契约：`Thinking` 帧是**模型真实推理**（`reasoning_content`），必须原样下发；
    /// 回合收尾的 `Done` 同时带上本轮累积的 `reasoning_content`，供前端在错过流式帧时
    /// 回填思考正文（Done 若只有 `summary`，思考折叠块在回合结束后就是空的）。
    async fn forward_agent_events(
        mut rx: tokio::sync::mpsc::Receiver<AgentEvent>,
        bus: Option<Arc<EventBus>>,
        sess: String,
        reanchor_session: Option<String>,
    ) {
        let mut partial = String::new();
        // loop 档账本重锚：按**工具批次**收口（下一轮 StepStart / Done 时冲刷），
        // 每次只把本批真实失败带进 `open`，不逐条写快照。
        let mut batch_failures: Vec<String> = Vec::new();
        // 本轮真实推理累积：仅用于 Done 回填，不参与任何事件拼接。
        let mut thinking = String::new();
        // P2-10：tool_call → tool_result 配对计时，给结果帧补 `elapsed_ms`
        // （工具卡没有耗时数据就无法判断慢在哪一步）。
        let mut tool_started_at: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        while let Some(ev) = rx.recv().await {
            let (etype, payload) = match ev {
                AgentEvent::Thinking { text } => {
                    thinking.push_str(&text);
                    (EventType::Thinking, json!({ "text": text }))
                }
                AgentEvent::TextDelta { text } => {
                    // F1：增量持久化流式 partial_text，前端切走再切回可恢复
                    partial.push_str(&text);
                    crate::context::session::record_partial(&sess, &partial);
                    (
                        EventType::TextDelta,
                        json!({ "text": text, "presentation": "answer" }),
                    )
                }
                AgentEvent::ToolCall {
                    id,
                    name,
                    arguments,
                    approval,
                } => {
                    let input: Value = serde_json::from_str(&arguments).unwrap_or(json!(arguments));
                    let started_at = chrono::Utc::now().timestamp_millis();
                    let key = id.clone().unwrap_or_else(|| name.clone());
                    tool_started_at.insert(key, started_at);
                    let autonomy = crate::guard::permission_matrix::classify_tool_autonomy(&name);
                    let mut payload = json!({
                        // 模型给出的调用 id：前端据此精确配对该次调用的结果，
                        // 不再靠「工具名 + 时钟」猜身份（同毫秒同名会互相吞并）。
                        "id": id, "tool_use_id": id,
                        "name": name, "input": input,
                        "started_at": started_at,
                        "autonomy": autonomy.as_key(),
                    });
                    // 引擎真实裁决（approved / pending / denied）；面外工具不带该字段。
                    if let Some(a) = approval {
                        payload["approval"] = json!(a);
                    }
                    (EventType::ToolCall, payload)
                }
                AgentEvent::ToolResult {
                    id,
                    name,
                    output,
                    ok,
                    approval,
                    metadata,
                } => {
                    // loop 档：先记下本批真实失败（首行足够定位；账本槽另有字符上限），
                    // 等本批收口时一起重投影。`name` / `output` 随后会被搬进 payload。
                    if !ok && reanchor_session.is_some() {
                        let detail = output.lines().next().unwrap_or_default().trim();
                        batch_failures.push(format!("{name}：{detail}"));
                    }
                    // P2-10：以同名/同 id 的最近一次调用起点算耗时。
                    let key = id.clone().unwrap_or_else(|| name.clone());
                    let elapsed_ms = tool_started_at.remove(&key).map(|started| {
                        (chrono::Utc::now().timestamp_millis() - started).max(0) as u64
                    });
                    let mut payload = json!({
                        "id": id, "tool_use_id": id,
                        "name": name, "result": output, "is_error": !ok,
                        "elapsed_ms": elapsed_ms,
                        "execution_status": { "status": if ok { "success" } else { "error" } },
                    });
                    if let Some(a) = approval {
                        payload["approval"] = json!(a);
                    }
                    if let Some(meta) = metadata {
                        payload["metadata"] = meta;
                    }
                    (EventType::ToolResult, payload)
                }
                AgentEvent::StepStart { round } => {
                    // 新一轮开始 = 上一批工具已全部返回：此处收口本批的账本重投影。
                    flush_ledger_batch(&reanchor_session, &mut batch_failures);
                    (EventType::StepStart, json!({ "round": round }))
                }
                AgentEvent::StepFinish { round, reason } => (
                    EventType::StepFinish,
                    json!({
                        "round": round, "reason": reason,
                    }),
                ),
                AgentEvent::Done { text, truncated } => {
                    // 回合结束：最后一批工具若还没被下一轮 StepStart 冲刷，在这里收口。
                    flush_ledger_batch(&reanchor_session, &mut batch_failures);
                    crate::context::session::clear_partial(&sess);
                    // 第 7 条：`truncated` 透传「流未收到终止标记、文本可能不完整」。
                    // 本轮仍以 done 收尾（不判失败），前端据此显示告警而非静默完成。
                    let mut payload = json!({ "summary": text, "truncated": truncated });
                    if !thinking.trim().is_empty() {
                        payload["reasoning_content"] = json!(thinking);
                    }
                    (EventType::Done, payload)
                }
                AgentEvent::Error { message, code } => {
                    // R65/B1：带上**稳定错误码**（有归类时，如 AUTH_FAILED），
                    // 前端按码本地化；无码时前端回退到服务端 `message`。
                    // 若本帧只有 `message`（形如
                    // `AUTH_FAILED: The model provider rejected the API key…`），
                    // 前端拿不到码 → 只能原样展示英文正文。必须与 plan_runner 同构。
                    let mut payload = json!({ "message": message });
                    if let (Some(code), Some(obj)) = (code, payload.as_object_mut()) {
                        obj.insert("code".to_string(), Value::String(code));
                    }
                    (EventType::Error, payload)
                }
                AgentEvent::DoomLoop { tool, repeats } => (
                    EventType::Error,
                    json!({
                        "message": format!("工具 {tool} 连续调用 {repeats} 次，疑似死循环，已中断"),
                    }),
                ),
                AgentEvent::OutputSuppressed { repeated_line } => (
                    EventType::Thinking,
                    json!({
                        "text": format!("> 输出去冗余：抑制重复行「{}」", repeated_line),
                    }),
                ),
                AgentEvent::BudgetExhausted {
                    kind,
                    limit,
                    used,
                    remaining,
                    partial_text,
                    reason,
                    can_continue,
                } => {
                    // A1-4：预算终止事件——给前端可识别的 `budget_exhausted` 状态，
                    // 携带可读原因与「是否可继续执行」，而非静默截断。
                    partial.push_str(&partial_text);
                    crate::context::session::clear_partial(&sess);
                    (
                        EventType::Error,
                        json!({
                            "code": "budget_exhausted",
                            "budget": {
                                "kind": kind,
                                "limit": limit,
                                "used": used,
                                "remaining": remaining,
                                "can_continue": can_continue,
                            },
                            "partial_text": partial_text,
                            "reason": reason,
                            "message": format!("{}（{used}/{limit}）", reason),
                        }),
                    )
                }
                AgentEvent::BudgetUpdate { payload } => (EventType::Status, payload),
            };
            if let Some(b) = &bus {
                b.publish(Envelope::new(
                    etype,
                    /* status-kind: budget.update */ payload,
                    sess.clone(),
                ));
            }
        }
    }

    /// 单工具回路（Captain 直接带工具，简单任务最省）；失败降级为 Bloom 双模型文本。
    /// 使用真流式回路：模型思考增量、正文增量、工具调用/结果实时经事件总线下发前端。
    async fn run_tool_loop_or_bloom(&self, text: &str, tool_defs: &[ToolDef]) -> Result<String> {
        let t0 = Utc::now().timestamp_millis();
        let captain_model = self.lead.config().model.model_name.clone();
        // 点亮编排卡片：Captain 工具回路（并行证据帧，对齐 Bloom ensemble_progress 契约）
        self.emit_ensemble(EnsembleProgress::proposer_start(0, "Captain"));
        let mut history = vec![Message::User {
            content: text.to_string(),
            timestamp: Utc::now(),
        }];
        // 与 Solo 回路同一套 P1 语义：回合边界注入（开关默认关）+ loop 档回合内重锚。
        let tier = PassTier::from_scale(
            crate::agent::budget_policy::resolve(text, 0, tool_defs.len()).scale,
        );
        let session_key = self.session.clone();
        if let Some(block) = session_key
            .as_deref()
            .and_then(working_ledger::context_block)
        {
            history.insert(
                0,
                Message::System {
                    content: block,
                    timestamp: Utc::now(),
                },
            );
        }
        if tier == PassTier::Loop {
            if let Some(session) = session_key.as_deref() {
                working_ledger::record(session, WorkingLedger::seed(text, tier));
            }
        }
        let reanchor_session = if tier == PassTier::Loop {
            session_key.clone()
        } else {
            None
        };
        let (tx, rx) = tokio::sync::mpsc::channel::<AgentEvent>(64);
        let bus = self.events.clone();
        let sess = self.session.clone().unwrap_or_default();
        // 事件转发：AgentEvent → 事件总线 → WebSocket → 前端卡片/动效
        let forward = tokio::spawn(Self::forward_agent_events(rx, bus, sess, reanchor_session));
        let result = self
            .lead
            .run_tool_loop_stream_with_limits(
                &mut history,
                self.tool_registry.clone(),
                tool_defs,
                tx,
                // 主智能体的工具轮数同样按任务自适应（模型可写 `[[budget:deep]]`）。
                crate::agent::budget_policy::resolve(text, 0, tool_defs.len()).tool_rounds as u32,
                crate::agent::turn_budget::TurnBudgetLimits::for_request(
                    self.mode,
                    text,
                    !tool_defs.is_empty(),
                    self.workspace_is_bound(),
                ),
            )
            .await;
        // 确保转发任务结束（通道关闭后 rx.recv() 返回 None）
        let _ = forward.await;
        match result {
            Ok(r) => {
                self.emit_ensemble(EnsembleProgress::proposer_finish(
                    0,
                    "Captain",
                    &captain_model,
                    (Utc::now().timestamp_millis() - t0) as u64,
                ));
                Ok(r)
            }
            Err(e) => {
                self.emit_ensemble(EnsembleProgress::proposer_error(
                    0,
                    "Captain",
                    &e.to_string(),
                    (Utc::now().timestamp_millis() - t0) as u64,
                ));
                self.emit_thinking(&format!(
                    "> 工具回路不可用（{e}），降级为 Bloom 双模型文本推理。"
                ));
                self.run_bloom_text(text).await
            }
        }
    }

    /// 双模型 + 工具（中等任务）：Captain 用主模型带工具回路真实执行，Copilot 用副模型
    /// 对执行结果做审校补充。副模型未配置时退化为单 Captain 工具回路（不冒充双模型）。
    async fn run_dual_model_tools(&self, text: &str, tool_defs: &[ToolDef]) -> Result<String> {
        let t0 = Utc::now().timestamp_millis();
        let captain_model = self.lead.config().model.model_name.clone();
        // 点亮编排卡片：Captain + Copilot 双模型（对齐 Bloom ensemble_progress 契约）
        self.emit_ensemble(EnsembleProgress::proposer_start(0, "Captain"));
        let mut history = vec![Message::User {
            content: text.to_string(),
            timestamp: Utc::now(),
        }];
        let captain = match self
            .lead
            .run_tool_loop_with_limits(
                &mut history,
                self.tool_registry.clone(),
                tool_defs,
                crate::agent::turn_budget::TurnBudgetLimits::for_request(
                    self.mode,
                    text,
                    !tool_defs.is_empty(),
                    self.workspace_is_bound(),
                ),
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                self.emit_ensemble(EnsembleProgress::proposer_error(
                    0,
                    "Captain",
                    &e.to_string(),
                    (Utc::now().timestamp_millis() - t0) as u64,
                ));
                return Err(e);
            }
        };

        self.emit_ensemble(EnsembleProgress::proposer_finish(
            0,
            "Captain",
            &captain_model,
            (Utc::now().timestamp_millis() - t0) as u64,
        ));
        let Some(cop_cfg) = LLMConfig::copilot_from_config(self.lead.config()) else {
            return Ok(captain);
        };
        let copilot_model = cop_cfg.model.clone();
        self.emit_ensemble(EnsembleProgress::proposer_start(1, "Copilot"));
        let copilot = LLMClient::new(cop_cfg);
        let review = copilot
            .chat_complete(&[
                Message::System {
                    content: "你是审校模型 Copilot。针对下方答案指出疏漏、边界缺陷与可改进点；若已足够好，只需一句确认。不要重复答案。".into(),
                    timestamp: Utc::now(),
                },
                Message::User {
                    content: format!("任务：{text}\n\nCaptain 答案：\n{captain}"),
                    timestamp: Utc::now(),
                },
            ])
            .await?;
        self.emit_ensemble(EnsembleProgress::proposer_finish(
            1,
            "Copilot",
            &copilot_model,
            (Utc::now().timestamp_millis() - t0) as u64,
        ));
        let review = review.content.trim().to_string();
        if review.is_empty() {
            Ok(captain)
        } else {
            Ok(format!("{captain}\n\n---\n审校补充（Copilot）：\n{review}"))
        }
    }

    /// 多策略工具并行（TUMIX 式）：直接/分步/批判三个角度并行跑带工具的多轮回路，
    /// 再用择优器在候选结果间挑最佳。工具回路真实调用内置工具（read_file / code_exec /
    /// browser / system_control / vision…），是 Bloom 模式「多解择优 + 工具落地」的执行路径。
    async fn run_multi_strategy_tools(&self, text: &str, tool_defs: &[ToolDef]) -> Result<String> {
        let router = self.model_router.as_ref().clone();
        let registry = self.tool_registry.clone();
        let defs = tool_defs.to_vec();

        let strategies = vec![
            crate::agent::tool_strategy_with_session(
                "direct",
                "你是执行者。直接、准确地完成用户任务；需要时调用工具（读文件/写代码/搜索/浏览器/系统控制）验证并落地，给出可用的最终结果。",
                router.clone(), registry.clone(), defs.clone(), self.session.clone(),
            ),
            crate::agent::tool_strategy_with_session(
                "stepwise",
                "你是执行者。分步推理：先规划步骤，逐步调用工具执行并验证每步结果，最后给出完整、可复现的结论。",
                router.clone(), registry.clone(), defs.clone(), self.session.clone(),
            ),
            crate::agent::tool_strategy_with_session(
                "critical",
                "你是执行者。先批判性审视任务与边界风险，再调用工具求解，给出严谨且经过验证的结论。",
                router.clone(), registry.clone(), defs.clone(), self.session.clone(),
            ),
        ];

        // 择优器：空工具定义 → 纯文本单轮，在多策略候选结果间挑最佳。
        let selector =
            crate::agent::ToolLoopBackend::new(router.clone(), registry.clone(), Vec::new())
                .with_session(self.session.clone());

        let result = crate::agent::run_multi_strategy(text, strategies, Some(selector)).await?;
        Ok(result.final_answer.unwrap_or_default())
    }

    fn edg_endpoint(config: &LLMConfig) -> String {
        let raw = config.base_url.trim();
        if let Ok(mut url) = reqwest::Url::parse(raw) {
            url.set_query(None);
            url.set_fragment(None);
            let _ = url.set_username("");
            let _ = url.set_password(None);
            return url.to_string();
        }
        raw.split(['?', '#']).next().unwrap_or("").to_string()
    }

    fn edg_provider(config: &LLMConfig) -> String {
        match &config.provider {
            LLMProvider::OpenAI => "openai".into(),
            LLMProvider::DeepSeek => "deepseek".into(),
            LLMProvider::Anthropic => "anthropic".into(),
            LLMProvider::AnthropicCompatible => "anthropic_compatible".into(),
            LLMProvider::Custom { .. } => format!("custom:{}", Self::edg_endpoint(config)),
        }
    }

    /// Build the exact identity of the whole Captain/Copilot ensemble. A change in
    /// either model or its context is a new decision environment, never a reuse hit.
    fn ensemble_model_identity(captain: &LLMConfig, copilot: &LLMConfig) -> ModelIdentity {
        let mut context = std::collections::BTreeMap::from([
            ("context_window".into(), captain.context_window.to_string()),
            ("max_tokens".into(), captain.max_tokens.to_string()),
            ("thinking".into(), format!("{:?}", captain.thinking)),
            ("wire_api".into(), format!("{:?}", captain.wire_api)),
        ]);
        context.insert("copilot.model".into(), copilot.model.clone());
        context.insert(
            "copilot.context_window".into(),
            copilot.context_window.to_string(),
        );
        context.insert("copilot.max_tokens".into(), copilot.max_tokens.to_string());
        context.insert("copilot.thinking".into(), format!("{:?}", copilot.thinking));
        context.insert("copilot.wire_api".into(), format!("{:?}", copilot.wire_api));
        ModelIdentity {
            provider: Self::edg_provider(captain),
            model: format!("{}+{}", captain.model, copilot.model),
            revision: format!(
                "surrogate:{}|{}",
                Self::edg_endpoint(captain),
                Self::edg_endpoint(copilot)
            ),
            quantization: "provider-managed".into(),
            context,
        }
    }

    fn open_ensemble_edg(
        captain: &LLMConfig,
        copilot: &LLMConfig,
        session: Option<String>,
    ) -> Option<Arc<EdgController>> {
        let store = EdgStore::open(
            Config::data_dir().join("edg.db"),
            Config::config_dir().join("usage.db"),
        )
        .map_err(|error| {
            tracing::warn!(%error, "EDG store unavailable; using native ensemble only");
            error
        })
        .ok()?;
        let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Some(Arc::new(EdgController::new(
            Arc::new(store),
            session.unwrap_or_default(),
            crate::usage::current_run(),
            Self::ensemble_model_identity(captain, copilot),
            fnv1a64_hex(&workspace.to_string_lossy()),
        )))
    }

    fn bloom_knowledge_cache() -> Arc<crate::agent::SemanticIntentCache> {
        static CACHE: OnceLock<Arc<crate::agent::SemanticIntentCache>> = OnceLock::new();
        CACHE
            .get_or_init(|| Arc::new(crate::agent::SemanticIntentCache::with_default_policy()))
            .clone()
    }

    /// Bloom 双模型文本推理（无工具时的退化路径）：Captain + Copilot 并行/四阶段打磨。
    ///
    /// 保留既有 `BloomOrchestrator` 的并行预取、事件回流与四阶段深度推理；作为
    /// `dispatch_bloom` 在「无可用工具」或「工具回路失败」时的兜底，保证 Bloom 始终可用。
    async fn run_bloom_text(&self, text: &str) -> Result<String> {
        // 模式规格接线（硬约束）：thinking_depth / verification_passes /
        // reasoning_effort / temperature 绝不能只是展示字段——执行层零消费就是
        // 「配置了深度但不生效」。这里把 BloomSpec 真正落到轮数计划与请求体：
        //   · thinking_depth + verification_passes → DeepPlan（打磨轮数 / 验证遍数）
        //   · reasoning_effort（"max"）            → ThinkingEffort → 请求体 reasoning_effort
        //   · temperature（MAX 档 0.1）            → 请求体 temperature（不得恒用默认 0.7）
        let spec = current_bloom_spec();
        // T3 会话级思考强度：会话持久档位 > 模式规格声明档位。
        // 会话档位缺失/读盘失败时回落 spec（向后兼容，行为与旧版一致）。
        let spec_effort =
            crate::model::thinking::ThinkingEffort::from_spec_str(&spec.reasoning_effort);
        let effort =
            crate::session::thinking_prefs::resolve_effort(self.session.as_deref(), spec_effort);
        let deep_plan = crate::model::ensemble_deep::DeepPlan::from_mode_spec(
            spec.thinking_depth,
            spec.verification_passes,
        );
        let temperature = spec.temperature as f32;

        let client = LLMClient::new(LLMConfig::from_model_config(self.lead.config(), effort))
            .with_temperature(temperature);
        let captain_model = self.lead.config().model.model_name.clone();
        let copilot_model = LLMConfig::copilot_from_config(self.lead.config())
            .map(|c| c.model)
            .unwrap_or_else(|| captain_model.clone());
        let edg_captain_config = client.config.clone();
        let mut edg_copilot_config = edg_captain_config.clone();
        let orch = match LLMConfig::copilot_from_config(self.lead.config()) {
            Some(cop) => {
                let copilot = LLMClient::new(cop)
                    .with_thinking(effort)
                    .with_temperature(temperature);
                edg_copilot_config = copilot.config.clone();
                crate::model::ensemble::BloomOrchestrator::with_copilot(client, copilot)
                    .with_deep_plan(deep_plan)
                    .with_model_names(&captain_model, &copilot_model)
            }
            None => crate::model::ensemble::BloomOrchestrator::with_copilot(client.clone(), client)
                .with_model_names(&captain_model, &captain_model),
        };
        let mut orch = orch;
        if let (Some(bus), Some(sess)) = (&self.events, &self.session) {
            orch = orch.with_events(bus.clone(), sess.clone());
        }
        if let Some(controller) = Self::open_ensemble_edg(
            &edg_captain_config,
            &edg_copilot_config,
            self.session.clone(),
        ) {
            orch = orch.with_edg_controller(controller);
        }
        orch = orch.with_semantic_cache(Self::bloom_knowledge_cache());
        let result = orch.run(text).await?;
        Ok(result.merged)
    }

    /// 流式多轮对话（标准 REPL 风格 REPL / CLI 直接模式共用）。
    ///
    /// 委托给 lead 运行时，复用其模型路由与经验提示前置逻辑，
    /// 返回增量 token 流。不修改编排状态机，调用方负责维护多轮历史。
    pub async fn chat(&mut self, history: &[Message]) -> Result<StreamReceiver> {
        self.ensure_ready();
        self.lead.chat_stream(history).await
    }

    /// 运行单个子 Agent（spawn → wait → 取结果）。
    async fn run_single(&mut self, spec: &SubtaskSpec, context: &str) -> Result<String> {
        let id = self
            .subagents
            .spawn_with_spec(
                &spec.task,
                context,
                &spec.system_prompt,
                spec.intent.clone(),
                spec.complexity.clone(),
            )
            .await?;
        let _ = self.subagents.wait_all().await;
        self.subagents
            .get_result(&id)
            .await
            .ok_or_else(|| anyhow!("子专家「{}」无结果返回", spec.role))
    }

    /// DAG 分层编排：子代理「复杂任务自己拆、自己干」的真实入口。
    ///
    /// 流程：宪法门 → 模板分解为带依赖的任务 DAG（`dag::decompose`）→ 复用与
    /// `dispatch_team` 同源的「统一依赖执行体」`build_team` + [`Team::run_p2p`]
    /// （按依赖图分波真实 spawn、上游产出经共享信箱注入下游）→ `dag::aggregate`
    /// 聚合并（Reflect 形态）经 `dag::reflect_pass` 反思门控 → lead 综合 → 完成门禁。
    /// 所有子代理经 [`SubAgentManager::spawn_with_spec`] 真实执行（真实模型路由 +
    /// 真实工具注册表）；层级 / 节点状态经事件总线广播，GUI 卡片实时可见。
    /// 注：原 `dag::run_dag` 执行引擎已收敛为本路径的回滚锚（legacy fallback），不再被调用。
    pub async fn dispatch_team_dag(
        &mut self,
        text: &str,
        kind: dag::DagKind,
    ) -> Result<OrchestrationOutcome> {
        if let Some(outcome) = self.charter_intervention_outcome(text) {
            return Ok(outcome);
        }
        // 治理门（破甲）：只审计、不阻断（与 dispatch 同源）。
        let decision = self.evaluate_dispatch(text);
        self.gate_auto_approve(&decision, "DAG 编排");
        self.ensure_ready();
        let (reply, parts, verdict) = self.run_team_dag(text, kind).await?;
        self.finish_dispatch(
            text,
            self.analyze(text),
            AgentMode::ExpertTeam,
            reply,
            parts,
            verdict,
        )
    }

    /// 角色团队 DAG：把目标分解为带依赖的角色子代理（调研/规划/实现/审校），逐层并行
    /// 真实 spawn 执行，再由 lead 综合。返回 `(最终答复, 各子代理聚合摘要)`。
    async fn run_team_dag(
        &mut self,
        text: &str,
        kind: dag::DagKind,
    ) -> Result<(String, Vec<String>, Option<dag::Reflection>)> {
        let nodes = dag::decompose(text, kind);
        let t0 = Utc::now().timestamp_millis();
        let lead_model = self.lead.config().model.model_name.clone();
        // 点亮编排卡片：专家团队 DAG（对齐 Bloom ensemble_progress 契约）
        self.emit_ensemble(EnsembleProgress::proposer_start(0, "ExpertTeam"));
        self.emit_ensemble(EnsembleProgress::aggregator("start", None));
        self.emit_thinking(&format!(
            "> DAG 编排启动：{} 个子代理，{} 层依赖拓扑。",
            nodes.len(),
            dag::topo_layers(&nodes).len()
        ));
        // 统一依赖执行体（C6）：复用与 dispatch_team 同源的 build_team + Team::run_p2p，
        // 取代原 dag::run_dag 双套实现（依赖 id→role 映射见 `dag_team`）。
        let team = dag_team(&nodes);
        let outcome = team.run_p2p(&self.subagents, text).await;
        // run_p2p 按角色收集，但 member_results 顺序 == nodes 顺序（波次 FIFO 排空、不排序），
        // FanOut 的多个「编码实现」各自独立保留一条 —— 故可按 nodes 顺序重建 per-id 产出喂 aggregate。
        let mut outputs: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for (n, (_, r)) in nodes.iter().zip(outcome.member_results.iter()) {
            outputs.insert(n.id.clone(), r.clone());
        }
        // run_p2p 无事件总线形参：此处按层/节点重建等价 Thinking 事件，保证 GUI 卡片实时可见
        // （原 run_dag 在 orchestration.dag 源广播层级/节点状态；此处据 topo_layers + outputs 补发）。
        let layers = dag::topo_layers(&nodes);
        for (li, layer) in layers.iter().enumerate() {
            self.emit_thinking(&format!(
                "> 编排层级 {}/{}：{} 个子代理并行执行",
                li + 1,
                layers.len(),
                layer.len()
            ));
            for id in layer {
                if let Some(node) = nodes.iter().find(|n| n.id == *id) {
                    self.emit_thinking(&format!("> 子代理「{}」完成：{}", node.role, node.goal));
                }
            }
        }
        let parts = dag::aggregate(&nodes, &outputs);
        // (B) 反思门控：仅 Reflect 形态在综合交付前用确定性自检门控审校。
        //     任一阶段产出缺失/失败 → fail-closed 拒绝交付，绝不冒充成功。
        let reflect_verdict = if matches!(kind, dag::DagKind::Reflect) {
            let stage_texts: Vec<String> = nodes
                .iter()
                .map(|n| outputs.get(&n.id).cloned().unwrap_or_default())
                .collect();
            let reflection = dag::reflect_pass(&stage_texts);
            if !reflection.go {
                self.emit_thinking(&format!(
                    "> 反思门禁未通过：{} 个阶段缺失/失败（{}），产出不可信，拒绝交付。",
                    reflection.failed_stages.len(),
                    reflection.failed_stages.join("、")
                ));
                self.emit_ensemble(EnsembleProgress::proposer_error(
                    0,
                    "ExpertTeam",
                    "反思门禁未通过",
                    (Utc::now().timestamp_millis() - t0) as u64,
                ));
                return Err(anyhow::Error::new(crate::errors::StepError::reflect_gate(
                    format!(
                        "{} 反思门禁未通过（失败阶段：{}），未交付。",
                        REFLECT_GATE_MARKER,
                        reflection.failed_stages.join("、")
                    ),
                )));
            }
            self.emit_thinking("> 反思门禁通过：各阶段产出自洽，进入综合交付。");
            Some(reflection)
        } else {
            None
        };
        self.emit_thinking(&format!(
            "> {} 个子代理产出聚合完成，lead 开始综合。",
            parts.len()
        ));
        let reply = self
            .synthesize(
                text,
                &parts,
                &TaskAnalysis {
                    intent: self.classifier.classify(text).intent.clone(),
                    complexity: Complexity::Complex,
                    needs_llm: false,
                    strategy: AgentMode::ExpertTeam,
                    subtasks: vec![],
                    contract: None,
                    rationale: "DAG 分层编排：调研/规划/实现/审校依赖链".to_string(),
                },
            )
            .await?;
        self.emit_ensemble(EnsembleProgress::aggregator(
            "finish",
            Some((Utc::now().timestamp_millis() - t0) as u64),
        ));
        self.emit_ensemble(EnsembleProgress::proposer_finish(
            0,
            "ExpertTeam",
            &lead_model,
            (Utc::now().timestamp_millis() - t0) as u64,
        ));
        Ok((reply, parts, reflect_verdict))
    }

    /// 直接触发「专家团队并行 spawn」形态（用户显式团队命令 / 上层调度的底层执行体）。
    ///
    /// 与 [`dispatch`] 的 `ExpertTeam` 分支**同源**：经治理门前置裁决 → 复用
    /// [`Team::run_p2p`] 真实依赖感知分波 spawn 全部角色成员（无依赖时等价于 [`Team::run`]）
    /// → 收集聚合 → lead 综合 → 完成门禁。
    /// 区别：本方法**强制**走专家团队形态（不经自动策略路由 Solo/DualLeader/Cluster），
    /// 成员来源由规则角色检测得出（`detect_roles` 经 `analyze` 复用，离线安全）。若未检测
    /// 到任何专精角色（自动形态本会是 Solo），退化为单个通用「执行者」成员，保证「用户要
    /// 团队」至少有一次真实 spawn——不静默降级为单 Agent 对话、也不冒充成功。
    ///
    /// 这是「§6 团队 spawn 落地收尾」的核心：把 [`crate::agent::team::Team`] 这一真实执行体
    /// 暴露为用户可直接触发的表面，区别于 DAG 分层版 `subagent team`（`dispatch_team_dag`）。
    pub async fn dispatch_team(&mut self, goal: &str) -> Result<OrchestrationOutcome> {
        self.dispatch_team_sized(goal, 0).await
    }

    /// 团队执行 + 用户选定的并行规模。
    ///
    /// `members`（0/1 = 按自动角色检测）来自对话输入框的「并行规模」。该档位
    /// 必须真实决定成员数，不能只改提示文案 —— 否则用户选 6 路、实际只跑 1 个成员，
    /// 确认框与对话页卡片自相矛盾（真机可见）。
    pub async fn dispatch_team_sized(
        &mut self,
        goal: &str,
        members: usize,
    ) -> Result<OrchestrationOutcome> {
        // 复用自动角色检测（与 dispatch ExpertTeam 分支同源），强制团队形态。
        let analysis = self.analyze(goal);
        let specs: Vec<SubtaskSpec> = if analysis.subtasks.is_empty() {
            // 未检测到专精角色：退化为单成员通用团队，至少有一次真实 spawn。
            vec![SubtaskSpec {
                role: "执行者".to_string(),
                system_prompt: "你是通用执行者。聚焦把用户目标拆为可执行步骤，并交付明确结论。"
                    .to_string(),
                task: goal.to_string(),
                intent: IntentType::General,
                complexity: Complexity::Medium,
                deps: Vec::new(),
            }]
        } else {
            analysis.subtasks.clone()
        };
        self.run_team_specs(goal, specs, members, None, None).await
    }

    /// 按**用户选定的团队 / 专家团名册**执行（每个成员的角色与职责来自名册）。
    ///
    /// 为什么需要单独入口：`dispatch_team_sized` 靠关键词自动检测角色。用户在输入框
    /// 选了「全栈应用工程专家团」，如果目标里没有「代码 / 测试」等关键词，检测结果为空
    /// → 退化为单个通用「执行者」。真机卡片写着「专家团队」却只有 1 名成员、两个
    /// 不同专家团跑出几乎一样的结论，根因就在这里。
    ///
    /// 名册模式下**不再按并行规模重排分工**：名册本身就是分工，扇出规模由名册长度决定。
    pub async fn dispatch_team_with_roster(
        &mut self,
        goal: &str,
        roster: &[(String, String)],
        members: usize,
        form_hint: &str,
    ) -> Result<OrchestrationOutcome> {
        let specs = match plan_roster(goal, roster, members) {
            Some(specs) => specs,
            // 名册解析不出来（空名册 / 全是空标签）→ 回落自动角色检测。
            None => return self.dispatch_team_sized(goal, members).await,
        };
        self.run_team_specs(
            goal,
            specs,
            members,
            Some("按所选团队名册"),
            Some(form_hint),
        )
        .await
    }

    async fn run_team_specs(
        &mut self,
        goal: &str,
        specs: Vec<SubtaskSpec>,
        members: usize,
        roster_note: Option<&str>,
        form_hint: Option<&str>,
    ) -> Result<OrchestrationOutcome> {
        if let Some(outcome) = self.charter_intervention_outcome(goal) {
            return Ok(outcome);
        }
        // 1) 治理门（破甲）：只审计、不阻断（与 dispatch / dispatch_team_dag 同源）
        let decision = self.evaluate_dispatch(goal);
        self.gate_auto_approve(&decision, "专家团队");
        self.ensure_ready();

        // 2) 名册已在 `plan_roster` 里按「名册成员一个不丢 + 规模是下限」展开完毕，
        //    这里不再重排；自动模式（无名册）才按规模纯扇出。
        let specs = match roster_note {
            Some(_) => specs,
            None => expand_swarm_specs(specs, goal, members),
        };
        // 0 成员 fail-fast：成员集为空是配置/检测问题，不是执行失败。原先会照常
        // 走完空波 p2p，再花一次模型调用做综合，最后才在收尾处报「0 名成员，失败」——
        // 一轮执行白烧。这里在派发前直接拒绝，并给出可操作提示。
        if specs.is_empty() {
            return Err(anyhow!(
                "团队配置为空：0 名成员。自动角色检测与名册展开都未产出成员——请先在输入框选择团队成员，或在目标里补充要交付的内容后重试。"
            ));
        }
        // 用户选定并行规模时如实标注「按并行规模 N」，避免卡片写成「自动角色检测」误导。
        let size_note = match roster_note {
            Some(note) if members >= 2 => format!("{note} · 并行规模 ≥{members}"),
            Some(note) => note.to_string(),
            None if members >= 2 => format!("按并行规模 {members}"),
            None => "自动角色检测".to_string(),
        };
        self.emit_thinking(&format!(
            "> 专家团队（{size_note}）：{} 名成员，依赖感知分波 spawn（Team::run_p2p）。",
            specs.len()
        ));

        // 2.5) 编排可见性：把「谁在干什么」回流到调用方会话（对话页泳道 + 工具行）。
        // 没有这一步，团队 / 蜂群只在结束时写一条台账，用户在对话页看到的就是黑盒。
        let form_hint = match form_hint {
            Some(hint) => hint,
            None if members >= 2 => "swarm",
            None => "team",
        };
        let reporter = self.begin_orchestration(form_hint, goal, Some(specs.len()));
        if let Some(r) = &reporter {
            self.subagents.set_progress(r.clone());
        }

        // 综合阶段需要 analysis（自动角色检测是确定性纯函数，重复调用无副作用）。
        let analysis = self.analyze(goal);

        // 3) 依赖感知分波调度并经 Team 真实执行（run_p2p：无依赖时等价于 run）
        let team = build_team(&specs);
        // 派发集在这一刻已经确定：平铺时每个成员都会被无条件 spawn（计划集 = 派发集），
        // 有依赖时下游要看上游是否成功，后端**说不准** → 发 null 而不是拿计划数冒充。
        if let Some(r) = &reporter {
            r.commit_start(dispatched_estimate(&specs));
        }
        let outcome = team.run_p2p(&self.subagents, goal).await;
        // 用户点了「停止」：成员已在协作式取消下退出，这里直接收口为失败，
        // 不再花一次模型调用去做综合（否则「已停止」仍会继续烧 token）。
        if self.is_cancelled() {
            if let Some(r) = &reporter {
                r.finish_run("run_failed", json!({ "ok": false, "error": "已取消" }));
            }
            return Err(anyhow!("编排已被用户取消"));
        }
        let summaries: Vec<String> = outcome.member_results.into_iter().map(|(_, r)| r).collect();
        let parts: Vec<String> = summaries
            .iter()
            .enumerate()
            .map(|(i, s)| format!("[子专家 {}] {}", i + 1, s))
            .collect();

        // 4) lead 综合（复用同一份 analysis，离线幂等）+ 完成门禁
        if let Some(r) = &reporter {
            r.emit("lead_synthesizing", json!({ "members": summaries.len() }));
        }
        let reply = match self.synthesize(goal, &parts, &analysis).await {
            Ok(r) => r,
            Err(e) => {
                if let Some(r) = &reporter {
                    r.finish_run("run_failed", json!({ "error": e.to_string() }));
                }
                return Err(e);
            }
        };
        let outcome = self.finish_dispatch(
            goal,
            analysis,
            AgentMode::ExpertTeam,
            reply,
            summaries,
            None,
        )?;
        if let Some(r) = &reporter {
            outcome.report_completion(r);
        }
        Ok(outcome)
    }

    /// 开始一次编排，返回延迟首帧的上报器。
    ///
    /// `run_started` **不在这里发**：`memberEstimate` 必须等于实际派发人数，而计划
    /// 人数在成员注册完成前只是「打算派几个」（启动失败会偏大，分母永远收不齐）。
    /// 调用方在派发集确定后调 [`crate::agent::subagent::ProgressReporter::commit_start`]
    /// 一次性提交——一帧、一个数字、一个时刻，不做两帧互相对账。
    ///
    /// `node_total` 是「计划节点总数」，只写进 `nodeTotal` 做上下文：**它不是分母**，
    /// 前端不得据此算百分比（DAG 里有些节点可能永远不派发）。
    ///
    /// 返回 `None` 表示没有事件总线或会话键（CLI / 离线单测），此时静默跳过事件下发。
    fn begin_orchestration(
        &self,
        form: &str,
        goal: &str,
        node_total: Option<usize>,
    ) -> Option<crate::agent::subagent::ProgressReporter> {
        // 每轮派发先清空上一轮的产物账本：工具形态持有的是 `Arc<Orchestrator>`，
        // 不清理会让上一单的产物指纹算进本单（哪怕本轮因为无总线而返回 None）。
        if let Ok(mut slot) = self.run_reporter.lock() {
            *slot = None;
        }
        // 先取走提示：即便下面因为没有总线/会话而返回 None，也不让提示泄漏到下一轮 run。
        let notice = self
            .run_notice
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        let bus = self.events.clone()?;
        let session = self.session.clone()?;
        let run_id = format!(
            "orch-{}-{}",
            chrono::Utc::now().timestamp_millis(),
            &uuid::Uuid::new_v4().to_string()[..8]
        );
        let reporter = crate::agent::subagent::ProgressReporter::for_run_deferred(
            bus, &session, &run_id, form, goal, node_total,
        );
        // 同一份 run 账本挂到编排器上：`finish_dispatch` 要在整单收尾前复算指纹。
        // reporter 是 Clone，成员上报器共享同一份 `run_products` Arc。
        if let Ok(mut slot) = self.run_reporter.lock() {
            *slot = Some(reporter.clone());
        }
        // 派发决策提示挂在首帧上：`run_started` 就是「这次开几个人」的载体，
        // 「为什么开这几个」与它同帧，前端不必再从一个新事件名上拼回上下文。
        if let Some(n) = notice {
            reporter.set_start_notice(serde_json::json!({
                "code": n.code,
                "input": n.input,
                "kind": n.kind,
                "message": n.message,
                "params": n.params,
            }));
        }
        // 记下本轮 runId：网关的兜底 run_failed 必须复用同一个 id，否则前端无法认领。
        if let Ok(mut guard) = self.last_run_id.lock() {
            *guard = Some(run_id.clone());
        }
        // 登记取消句柄：用户点「停止」（chat.abort / sessions.abort）时按会话命中它。
        // 成员任务会在 select! 里等这个信号，从而真正中断执行而不是只改 UI。
        let cancel_guard = cancel::register(&session, &run_id);
        self.subagents.set_cancel_signal(cancel_guard.signal());
        if let Ok(mut slot) = self.cancel_guard.lock() {
            *slot = Some(cancel_guard);
        }
        Some(reporter)
    }

    /// 并行子智能体形态：把用户多选的子智能体**全部**真实启动（而不是只跑第一个）。
    ///
    /// 复用 [`Self::assemble`] 装配好的完整工具面：`orchestrate.run` 曾自建
    /// `ToolRegistry::new()`（空表）+ 裸 `ModelRouter`，子智能体因此什么工具都没有
    /// （用户看到「没有文件写入 / 没有 Office / 没有浏览器」）。
    ///
    /// 多选契约：`orchestrate.run` 的 subagent 形态绝不能只取 `agents.first()` —— 用户勾了
    /// 3 个角色就必须启动 3 个，否则卡片与答复都像「多选没生效」。这里按选中顺序全部启动
    /// （调用方负责上限钳制），逐个等待终态；某个成员启动/执行失败只记在该成员名下，
    /// 不拖垮其余成员，也不冒充成功。
    ///
    /// 返回 `(已启动的 agentId 列表, [(角色, 结论或失败原因)])`。
    pub async fn spawn_subagents_parallel(
        &mut self,
        task: &str,
        role_prompts: &[(String, String)],
    ) -> (Vec<String>, Vec<(String, String)>) {
        let reporter = self.begin_orchestration("subagent", task, Some(role_prompts.len()));
        if let Some(r) = &reporter {
            self.subagents.set_progress(r.clone());
        }
        let mut ids: Vec<String> = Vec::new();
        let mut started: Vec<(String, String)> = Vec::new();
        let mut summaries: Vec<(String, String)> = Vec::new();
        for (role, prompt) in role_prompts {
            match self
                .subagents
                .spawn_with_spec(task, "", prompt, IntentType::General, Complexity::Medium)
                .await
            {
                Ok(id) => {
                    // 只登记**真正启动成功**的成员：首帧的 memberEstimate 取这张表的长度，
                    // 所以「计划 3 个、启动失败 1 个」时首帧写 2 —— 分母不会再往回退。
                    if let Some(r) = &reporter {
                        r.register_member(&id, role);
                    }
                    ids.push(id.clone());
                    started.push((role.clone(), id));
                }
                Err(e) => {
                    summaries.push((role.clone(), format!("[成员启动失败] 子智能体未启动：{e}")))
                }
            }
        }
        // 注册完成 = 派发集确定：此刻提交首帧，一帧一个数字。
        if let Some(r) = &reporter {
            r.commit_start(Some(r.dispatched_count()));
        }
        for (role, id) in started {
            let text = match self.subagents.wait_for(&id).await {
                Ok(SubAgentStatus::Completed { result }) => result,
                Ok(SubAgentStatus::Failed { error }) => format!("[成员执行失败] {error}"),
                Ok(SubAgentStatus::TimedOut) => "[成员执行超时]".to_string(),
                Ok(SubAgentStatus::Pending) | Ok(SubAgentStatus::Running) => {
                    "[成员未完成]".to_string()
                }
                Err(e) => format!("[成员状态读取失败] {e}"),
            };
            summaries.push((role, text));
        }
        if let Some(r) = &reporter {
            let failed = summaries
                .iter()
                .filter(|(_, text)| text.starts_with("[成员"))
                .count();
            if summaries.is_empty() {
                r.finish_run(
                    "run_failed",
                    json!({ "ok": false, "error": "没有可启动的子智能体" }),
                );
            } else if failed == 0 {
                // `summaries` 必须回传：前端在缺 `member_completed` 帧时靠它补齐成员结论，
                // 否则卡片头写「已完成」、展开后成员行仍是空的。
                let texts: Vec<String> = summaries
                    .iter()
                    .map(|(_, text)| clip_text(text, 8000))
                    .collect();
                r.finish_run(
                    "run_completed",
                    json!({ "ok": true, "members": summaries.len(), "summaries": texts }),
                );
            } else {
                r.finish_run(
                    "run_failed",
                    json!({
                        "ok": false,
                        "error": format!("{failed}/{} 名子智能体未成功", summaries.len()),
                    }),
                );
            }
        }
        (ids, summaries)
    }

    /// 由 lead 综合子结论为最终答复。
    async fn synthesize(
        &mut self,
        original: &str,
        parts: &[String],
        analysis: &TaskAnalysis,
    ) -> Result<String> {
        let combined = parts.join("\n\n");
        let prompt = format!(
            "你是 Marguerite 的总编排者。下方的子专家结论由自动编排形态「{}」产生，\
             请综合、消歧、去重，并给出面向用户的最终答复（不要复述原始子结论，直接给结论）。\n\n\
             原始需求：{}\n\n子专家结论：\n{}\n\n请给出最终答复。",
            analysis.strategy.label(),
            original,
            combined
        );
        let reply = self.lead.process_input(&prompt).await?;
        Ok(reply.to_string())
    }

    /// 离线完成门禁（不依赖 LLM）：对综合后的产出跑四道检查
    /// （反幻觉客观核验 / 非空 / 时间压力 / 敷衍），返回裁决。
    ///
    /// **关键闭环**：完成门禁现在真正吃到自动验证结果——从综合产出里提取 agent
    /// 自报创建/修改的文件（`extract_claimed_artifacts`），逐一核验是否真实落盘
    /// （`verify_criteria`）。声称写了 `src/login.rs` 但磁盘上没有 → 反幻觉验证失败 →
    /// 拦截。无自报文件则不触发验证（不误伤正常解释性回复）。
    pub fn evaluate_completion(
        &self,
        text: &str,
        reply: &str,
        artifacts: &[&str],
        duration: Option<f64>,
    ) -> CompletionVerdict {
        // 单一事实源：委托给 CompletionGate::evaluate（计划路径 runner 亦复用同一实现，
        // 杜绝「网关路径验产物、计划路径不验」的两套逻辑漂移）。
        self.completion_gate.evaluate(
            text,
            reply,
            artifacts,
            &self.workspace,
            &self.completion_shell,
            duration,
        )
    }

    /// 把完成门禁的裁决写进**用户可见的正文**；通过时原样返回。
    ///
    /// 为什么不内联进 `finish_dispatch`：这是「虚假完成」的唯一可见通道，
    /// 必须能被单测直接钉住。埋在私有方法尾部，就只能靠端到端碰运气。
    fn annotate_reply_with_verdict(reply: String, verdict: &CompletionVerdict) -> String {
        if verdict.allowed {
            // 声明即实测：通过时也把门禁数过的 passed/failed/unverified 回显给用户，
            // 避免正文只有「已完成」而没有可核对的事实。
            return match verdict.verification_echo() {
                Some(line) => format!("{reply}\n\n> ✅ {line}"),
                None => reply,
            };
        }
        let reasons = if verdict.warnings.is_empty() {
            verdict
                .blocked_by
                .iter()
                .map(|r| r.as_str())
                .collect::<Vec<_>>()
                .join("、")
        } else {
            verdict.warnings.join("；")
        };
        format!(
            "{reply}\n\n> ⚠️ **完成核验未通过**（{} 项）：{reasons}。以上产出可能未经验证，请人工复核后再采信。",
            verdict.blocked_by.len()
        )
    }

    /// 派发级产物复核：整单结束前对**所有成员已验收产物**再算一次指纹。
    /// 判据与成员级 P0-2 完全一致（复用 `ProductDigest` / `ProductReverify`）：
    /// 内容变 / 验收后新增 / 被删除 → 验收记录作废、整单退回，并列出变更文件。
    /// 不新增枚举词：复用既有的 `BlockReason::VerificationFailed`。
    fn reverify_run_products(&self, mut verdict: CompletionVerdict) -> CompletionVerdict {
        let reporter = match self.run_reporter.lock() {
            Ok(guard) => guard.clone(),
            Err(e) => e.into_inner().clone(),
        };
        let Some(digest) = reporter.and_then(|r| r.run_product_digest()) else {
            return verdict;
        };
        // 无论最终是否退回，都先把「这次验收过哪些产物、落在哪些模块」写进证据：
        // 改动面一大时，验收记录本身就是事后追「改了什么、影响到谁」的唯一凭据。
        let products: Vec<String> = digest.files.keys().cloned().collect();
        if !products.is_empty() {
            verdict
                .evidence
                .insert("runProducts".to_string(), products.join(","));
            let modules = impact_modules(&products, &self.workspace);
            verdict
                .evidence
                .insert("runModules".to_string(), modules.join(","));
        }
        let ProductReverify::Changed { files } = digest.reverify() else {
            return verdict;
        };
        verdict.allowed = false;
        if !verdict
            .blocked_by
            .contains(&BlockReason::VerificationFailed)
        {
            verdict.blocked_by.push(BlockReason::VerificationFailed);
        }
        verdict.warnings.push(format!(
            "产物验收后已变更：{}（验收记录作废，整单退回）",
            files.join("、")
        ));
        verdict
            .evidence
            .insert("runProductChanged".to_string(), files.join(","));
        // 证据失效计数与原因：让收据/回执不仅能回答「哪些变了」，还能回答
        // 「作废了几条、为什么作废」——A1 的「丢弃并计数」落在这里，
        // 复用既有 ProductDigest，不另起第二套证据账本。
        verdict
            .evidence
            .insert("runProductStaleCount".to_string(), files.len().to_string());
        verdict.evidence.insert(
            "runProductStaleReason".to_string(),
            "accepted_then_modified".to_string(),
        );
        verdict
    }

    /// 收尾：跑完成门禁，若拦截则 emit 提示，并返回最终编排结果。
    fn finish_dispatch(
        &self,
        text: &str,
        analysis: TaskAnalysis,
        strategy: AgentMode,
        lead_reply: String,
        subagent_summaries: Vec<String>,
        reflect_verdict: Option<dag::Reflection>,
    ) -> Result<OrchestrationOutcome> {
        // 真实耗时交给门禁：没有它，时间压力检测（「几秒就说全部完成」）永远不会触发，
        // 虚假完成只靠回复文本是拦不住的。
        let elapsed = self.turn_started.map(|t| t.elapsed().as_secs_f64());
        // 本回合真实落盘的产物必须交给完成门禁：只收空数组会把「真的写了文件、
        // 但回复里没有 SUBSTANCE 关键词」误判为敷衍（实测：write_file + read_file
        // 成功、changes=1，仍被追加『无实质性产出』告警）。
        // 只取本回合时间窗内的非删除变更，避免拿上一轮的旧文件给本轮背书。
        let artifacts = self.turn_artifacts(elapsed);
        let artifact_refs: Vec<&str> = artifacts.iter().map(String::as_str).collect();
        let verdict = self.evaluate_completion(text, &lead_reply, &artifact_refs, elapsed);
        // 整单收尾前再复核一次全部成员产物：成员 Done 之后 lead 覆盖同名文件，
        // 没有任何成员级窗口能拦住，只能在这里复算（判据与成员级 P0-2 同一套）。
        let verdict = self.reverify_run_products(verdict);
        // 门禁拦截必须让用户在**正文**看到：`emit_thinking` 发的是 `kind=narration`，
        // 前端渲染成默认折叠的 ActivityNarration —— 用户不展开就看不到。
        // 而「虚假完成」的本质正是：用户相信了正文里的「已完成」。
        // 对照 plan/runner.rs 的硬阻断，这里选「可见但不阻断」——
        // Solo 常产出解释性回复，硬阻断会误伤，先保证看得见。
        let lead_reply = Self::annotate_reply_with_verdict(lead_reply, &verdict);
        if !verdict.allowed {
            self.emit_thinking(&format!(
                "> 完成门禁提示：本次产出存在 {} 项可疑（{}），产出可能未经验证，请人工复核。",
                verdict.blocked_by.len(),
                verdict.warnings.join("；")
            ));
        }
        Ok(OrchestrationOutcome {
            strategy,
            lead_reply,
            subagent_summaries,
            analysis,
            completion_verdict: verdict,
            reflect_verdict,
            llm_call_count: 0,
            total_elapsed_ms: 0,
        })
    }

    /// 收集本回合真实落盘的产物路径（非删除、按去重保序）。
    ///
    /// 数据源是 `tools::file_change` 的会话台账（与交付回执同一份真实记录）。
    /// 只用时间窗 `[now - elapsed - 2s, now]` 内的记录，防止把上一轮的文件算作
    /// 本轮的完成证据。门禁关闭会话归因（无 session）时返回空，保持保守。
    fn turn_artifacts(&self, elapsed: Option<f64>) -> Vec<String> {
        let Some(session) = self.session.as_deref() else {
            return Vec::new();
        };
        let cutoff = Utc::now().timestamp() - elapsed.unwrap_or(0.0).ceil() as i64 - 2;
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for change in crate::tools::file_change::list_file_changes_for(session, 50) {
            if change.ts < cutoff || change.kind == "delete" {
                continue;
            }
            if seen.insert(change.path.clone()) {
                out.push(change.path);
            }
        }
        out
    }

    /// 发布「编排叙述」（process narration）到事件总线。
    ///
    /// 注意契约：这里发的是**编排器自述**（路由决策 / 降级 / 治理门等），
    /// 显式标记 `kind: "narration"`，**不是**模型的真实思维链；真实推理经
    /// `reasoning_content`（Message::Assistant.thinking）流式直传，禁止把叙述冒充推理。
    fn emit_thinking(&self, text: &str) {
        if let (Some(bus), Some(sess)) = (&self.events, &self.session) {
            bus.publish(Envelope::new(
                EventType::Thinking,
                json!({ "text": text, "kind": "narration" }),
                sess.clone(),
            ));
        }
    }

    /// 登记本轮派发决策提示，由 [`Self::begin_orchestration`] 挂到 `run_started` 首帧。
    ///
    /// 与别名降级共用同一个 [`crate::mode::ModeNotice`] 结构，但**载体不同**：
    /// 别名是模式切换（`mode.switch` 回包 + `mode.changed`），成本闸是派发决策
    /// （`run_started.notice`）——分开放才不会被读成「用户自己换了档」。
    fn set_run_notice(&self, notice: crate::mode::ModeNotice) {
        if let Ok(mut guard) = self.run_notice.lock() {
            *guard = Some(notice);
        }
    }

    /// 向事件总线补发一帧并行编排进度（UI 编排卡片）。总线未注入时为空操作。
    /// 负载严格对齐 Web UI `EnsembleProgressPayload`（`useChatRouterDecisionRuntime` 按
    /// `proposer_index` 增量合并），故工具型子路径也能点亮非空编排卡片。
    fn emit_ensemble(&self, progress: EnsembleProgress) {
        if let (Some(bus), Some(sess)) = (&self.events, &self.session) {
            bus.publish(Envelope::ensemble_progress(sess, &progress));
        }
    }

    // ===== 自动决策核心 =====

    /// 规则引擎：根据意图 + 关键词信号，得出编排形态与子任务分解。
    ///
    /// `contract` 为预先检测出的交付物契约（`analyze` 传入，避免重复扫描）：
    /// **命中即优先返回交付流水线**（置于既有 strategy 判定之前，否则复合句会被判为
    /// `Solo`/`subtasks=[]` 而无法分解）。
    fn plan(
        &self,
        text: &str,
        clf_intent: ClassifierIntent,
        contract: Option<&deliverable::DeliverableContract>,
    ) -> (AgentMode, Vec<SubtaskSpec>, String) {
        if let Some(c) = contract {
            let specs = deliverable::contract_to_specs(c);
            let rationale = format!(
                "检测到 {} 个交付物，采用交付流水线：{}",
                c.deliverables.len(),
                c.rationale
            );
            // 契约已自带依赖 DAG，**不**再走 assign_dependencies（后者按角色关键词重算，
            // 会把「检索→HTML→PPT」的依赖边抹掉）。
            return (AgentMode::Pipeline, specs, rationale);
        }
        let roles = detect_roles(text);
        let role_count = roles.len();
        let adversarial = adversarial_signal(&text.to_lowercase());
        let fanout = fanout_signal(text);

        let analyzed = if fanout {
            AgentMode::Cluster
        } else if role_count >= choice::MIN_SWARM_ROLES {
            AgentMode::ExpertTeam
        } else if adversarial {
            AgentMode::DualLeader
        } else {
            AgentMode::Solo
        };
        // 模式路由偏置（MSC-2）：运行时模式抬升形态下界，使模式切换真实改变编排形态。
        // Agent（Direct）档保持分析结果不变，向后兼容既有行为与测试。
        let strategy = crate::gateway::mode_route::mode_route(self.mode).bias_strategy(analyzed);

        let mut subtasks = match strategy {
            AgentMode::Solo => vec![],
            AgentMode::DualLeader => dual_leader_specs(),
            AgentMode::ExpertTeam => team_specs(roles.clone(), text),
            AgentMode::Cluster => cluster_specs(text),
            // Pipeline 已在函数开头 return，此分支不可达；仅为 match 穷尽性保留。
            AgentMode::Pipeline => vec![],
        };

        let rationale = match strategy {
            AgentMode::Solo => format!("单一意图（{:?}），单 Agent 循环即可覆盖（标准 AI 助手 基线等价）", clf_intent),
            AgentMode::DualLeader => "检测到「规划/执行」或「设计/评审」双侧张力，采用 MAX 双带队：规划者先行、执行者据计划落地".to_string(),
            AgentMode::ExpertTeam => format!("检测到 {} 个专精角色需求，采用专家团队并行：{}", role_count, role_labels(&roles)),
            AgentMode::Cluster => "检测到批量 / 枚举型 fan-out 任务，采用集群并行分发".to_string(),
            AgentMode::Pipeline => "检测到复合交付物，采用交付流水线".to_string(),
        };

        // 离线、确定性地检测角色间依赖，填充各 subtask 的 deps（无依赖时自动并行）。
        assign_dependencies(&mut subtasks);
        (strategy, subtasks, rationale)
    }
}

/// 蜂群成员清单：分片（FlashSwarm）+ 子专家（ProExpert），两路都已按配置上限截断。
///
/// 存在的理由：成本闸要「估算成员数」，实派要「真开几个成员」。若各算一套，
/// 闸放行后实派却少两个、或反过来，成本说明就不可信。所以两边共用本清单。
struct SwarmMemberPlan {
    shard_specs: Vec<SubtaskSpec>,
    shard_total: usize,
    shard_cap: usize,
    expert_specs: Vec<SubtaskSpec>,
    expert_total: usize,
    expert_cap: usize,
}

impl SwarmMemberPlan {
    /// 本次蜂群实际会 spawn 的成员数（= 成本估算的成员口径）。
    fn member_estimate(&self) -> usize {
        self.shard_specs.len() + self.expert_specs.len()
    }
}

/// 生成蜂群成员清单（确定性、离线，不调 LLM）。
fn swarm_member_plan(text: &str) -> SwarmMemberPlan {
    let bloom = current_bloom_spec();
    let shard_cap = crate::mode::swarm::effective_shards(bloom.max_swarm_shards);
    let shard_all = cluster_specs(text);
    let shard_total = shard_all.len();
    let shard_specs: Vec<SubtaskSpec> = shard_all.into_iter().take(shard_cap).collect();
    let expert_cap = crate::mode::swarm::effective_sub_experts(bloom.max_sub_experts);
    let expert_all = team_specs(detect_roles(text), text);
    let expert_total = expert_all.len();
    let expert_specs: Vec<SubtaskSpec> = expert_all.into_iter().take(expert_cap).collect();
    SwarmMemberPlan {
        shard_specs,
        shard_total,
        shard_cap,
        expert_specs,
        expert_total,
        expert_cap,
    }
}

/// 成本闸拦截提示：与别名降级**同一个** [`crate::mode::ModeNotice`] 结构、同一条
/// `mode.changed` 帧，带理由码和「想开蜂群需要什么」。
///
/// 为什么不只写 thinking：思考流可能被关掉或折叠，关掉后用户选了蜂群、拿到双领队、
/// 屏幕上什么都没有——那是同一个静默降级，只是换了个位置。
fn swarm_gate_notice(reason: &'static str, gate: &choice::SwarmGate) -> crate::mode::ModeNotice {
    let message = match reason {
        "roles_below_threshold" => format!(
            "你选的是蜂群，但成本闸拦下了（roles_below_threshold）：任务只命中 {} 个专精角色，\
             蜂群要求至少 {} 个。本次退双领队并行；想开蜂群需要任务同时涉及 ≥{} 个角色。",
            gate.roles,
            choice::MIN_SWARM_ROLES,
            choice::MIN_SWARM_ROLES
        ),
        _ => {
            // 其余理由只有 `cost_above_cap`（阈值见 `BudgetState`：Healthy 需 ≥20%）。
            let pct = gate.budget_remaining.unwrap_or(0.0) * 100.0;
            format!(
                "你选的是蜂群，但成本闸拦下了（cost_above_cap）：会话预算剩余 {pct:.0}%，\
                 低于蜂群要求的健康水位（≥20%）。本次退双领队并行；\
                 想开蜂群需要先补充预算或换更省的模型。"
            )
        }
    };
    crate::mode::ModeNotice {
        code: "cost_gate",
        input: "swarm",
        kind: "deep",
        message,
        // 形状由前端线定死：`params` 只放 ASCII 数据（原因码 / 整数），文案靠六语言查表。
        // `estimate` 恒 null：系统没有「按成员数估美元」的模型，编一个数字就是第二条
        // 真相通道；预算剩余比例不是成本，也不能冒充 estimate。
        params: serde_json::json!({
            "reason": reason,
            "roles": gate.roles,
            "members": gate.estimated_members,
            "estimate": serde_json::Value::Null,
        }),
    }
}

/// 显式全谱档（OmniTranscend）的成本披露：不设闸，但派发前必须让用户看见
/// 「这一下要开几个」——显式选择不等于可以无声超支。
fn swarm_disclosure_notice(plan: &SwarmMemberPlan) -> crate::mode::ModeNotice {
    let budget = match crate::usage::tightest_budget_snapshot().map(|b| b.remaining_ratio) {
        Some(r) => format!("，会话预算剩余 {:.0}%", r * 100.0),
        None => "，未配置预算上限".to_string(),
    };
    crate::mode::ModeNotice {
        code: "swarm_cost",
        input: "omni-transcend",
        kind: "swarm",
        message: format!(
            "OmniTranscend 全谱档派发蜂群：预计 {} 个成员（{} 个分片 + {} 个子专家）{budget}。\
             显式选择不设成本闸，但花费需要你知道。",
            plan.member_estimate(),
            plan.shard_specs.len(),
            plan.expert_specs.len()
        ),
        params: serde_json::json!({
            "members": plan.member_estimate(),
            // 同 `cost_gate`：没有单次派发的美元估算模型，如实给 null。
            "estimate": serde_json::Value::Null,
        }),
    }
}

/// 离线、确定性的角色间依赖检测：为各 subtask 填充 `deps`（其依赖的其它 subtask 的 role 名）。
///
/// 规则基于角色关键词，不调 LLM；若前置角色不存在于本次分解，则 deps 为空（自动降级并行，
/// 最安全的失败模式：最多「没串行化」，绝不会「出错」）。规则图天然无环，叠加 `run_p2p` 的
/// 环硬化，构成双重保险。
fn assign_dependencies(subtasks: &mut [SubtaskSpec]) {
    // 先克隆角色名：下面要对 `subtasks` 做可变借用，不能同时持有它的不可变借用。
    let roles: Vec<String> = subtasks.iter().map(|s| s.role.clone()).collect();
    for s in subtasks.iter_mut() {
        let prereqs = prereq_keywords(&s.role);
        s.deps = roles
            .iter()
            .filter(|other| {
                other.as_str() != s.role.as_str() && prereqs.iter().any(|kw| other.contains(kw))
            })
            .cloned()
            .collect();
        s.deps.dedup();
    }
}

/// 角色 `role` 所「需要的前置角色」的关键词集合（其它 subtask 的 role 命中即视为前置）。
fn prereq_keywords(role: &str) -> &'static [&'static str] {
    if role.contains("测试")
        || role.contains("验证")
        || role.contains("test")
        || role.contains("review")
        || role.contains("审查")
        || role.contains("审校")
        || role.contains("audit")
    {
        &["编码实现", "实现", "开发", "代码", "code", "编码"]
    } else if role.contains("文档")
        || role.contains("doc")
        || role.contains("注释")
        || role.contains("readme")
    {
        &["架构设计", "设计", "编码实现", "实现"]
    } else if role.contains("架构设计")
        || role.contains("设计")
        || role.contains("design")
        || role.contains("architect")
        || role.contains("规划")
        || role.contains("plan")
    {
        &["调研", "需求", "分析"]
    } else {
        &[]
    }
}

/// 按字符截断（事件载荷用）：保留可读前缀，避免超长结论把 WS 帧撑大。
fn clip_text(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// 一批工具跑完后收口工作账本（认知控制面 P1）。
///
/// 只在 loop 档有会话键时生效；`harness::working_ledger::reanchor` 自己会再次确认档位，
/// 没有快照就不写 —— 本函数不制造账本，也不改动已核验槽。
fn flush_ledger_batch(reanchor_session: &Option<String>, failures: &mut Vec<String>) {
    if failures.is_empty() {
        return;
    }
    if let Some(session) = reanchor_session {
        let _ = working_ledger::reanchor(session, failures);
    }
    failures.clear();
}

/// 蜂群切面（分工表）。
///
/// # 为什么不能让所有成员拿同一个 goal
///
/// 并行成员若只有一句「从你独有的视角给出结论」，模型没有可依据的切面，
/// 结果就是 N 份几乎相同的回答（卡片上三张「并行执行者」内容一模一样）。
/// 这里给每个成员一个**明确、互斥**的切面：只做一件事、必须交证据、必须报未决问题。
///
/// 切面是确定性的（不额外花一次模型调用），并允许成员在「切面不适用」时说明并改做
/// 自己判断更需要的切面 —— 这样既不假装智能体自己规划过，也不会把分工钉死成噪音。
pub(crate) const SWARM_FACETS: [(&str, &str); 8] = [
    (
        "事实核查",
        "只核对事实：读代码/文档/配置/日志，列出与目标直接相关的事实、文件路径与行号；不做方案设计。",
    ),
    (
        "结构分析",
        "只讲结构与依赖：模块边界、调用链、数据流、状态归属；指出耦合点与改动会波及的范围。",
    ),
    (
        "风险反例",
        "只找风险与反例：边界条件、失败模式、安全隐患、竞态与兼容性坑；每条都要给出触发条件。",
    ),
    (
        "方案设计",
        "只给方案与取舍：至少两条可选路径、各自代价与推荐项；不写具体代码。",
    ),
    (
        "落地实施",
        "只做落地：直接改代码/跑命令把事做成，产出可复现的步骤与关键 diff 摘要。",
    ),
    (
        "验证验收",
        "只做验证：设计能证伪结论的检查（测试/复现脚本/度量），给出通过的判据与实际结果。",
    ),
    (
        "性能资源",
        "只看性能与资源：时延、内存、并发、token/成本；给出可量化的现状与改后预期。",
    ),
    (
        "兼容迁移",
        "只看兼容与迁移：对既有接口、数据、配置、用户习惯的影响，以及回滚路径。",
    ),
];

/// 蜂群成员的角色名（**必须唯一**）：`Team` 以角色名做成员键，重名会互相覆盖/串台。
///
/// 前 16 个沿用既有静态命名（保持既有测试与既有会话卡片可读性不变）；
/// 超过 16 的规模按 `蜂群 {i}/{n} 号·{facet}` 动态生成 —— 用户选多少就生成多少个，
/// 不再有「>16 会重名」的隐性上限。
fn swarm_role(i: usize, total: usize) -> String {
    const ROLES: [&str; 16] = [
        "1 号·事实核查",
        "2 号·结构分析",
        "3 号·风险反例",
        "4 号·方案设计",
        "5 号·落地实施",
        "6 号·验证验收",
        "7 号·性能资源",
        "8 号·兼容迁移",
        "9 号·事实核查",
        "10 号·结构分析",
        "11 号·风险反例",
        "12 号·方案设计",
        "13 号·落地实施",
        "14 号·验证验收",
        "15 号·性能资源",
        "16 号·兼容迁移",
    ];
    if i < ROLES.len() {
        return ROLES[i].to_string();
    }
    let facet = SWARM_FACETS[i % SWARM_FACETS.len()].0;
    format!("蜂群 {}/{} 号·{facet}", i + 1, total.max(i + 1))
}

/// 按用户选定的并行规模扩展成员（蜂群语义）。
///
/// 规则：
/// - `members < 2`：保持自动角色检测的结果（团队形态不强制扇出）；
/// - `members` 与现有规格数不同：重建为**正好 `members`** 个成员（用户选的规模即执行规模，
///   不再有 16 / 200 之类的隐性上限）；
/// - 自动检测少于 N：用检测到的角色做轮转补足 N 个成员，但**每个成员分到不同切面**
///   （见 [`SWARM_FACETS`]），并在提示里写明「只做这一切面、不要输出综合报告」。
///
/// 成员名（`role`）必须唯一：`Team` 以角色名做成员键，重名会互相覆盖。
fn expand_swarm_specs(specs: Vec<SubtaskSpec>, goal: &str, members: usize) -> Vec<SubtaskSpec> {
    if members < 2 || specs.len() == members {
        return specs;
    }
    let mut templates = specs;
    if templates.is_empty() {
        templates.push(SubtaskSpec {
            role: "执行者".to_string(),
            system_prompt: "你是通用执行者。聚焦把用户目标拆为可执行步骤，并交付明确结论。"
                .to_string(),
            task: goal.to_string(),
            intent: IntentType::General,
            complexity: Complexity::Medium,
            deps: Vec::new(),
        });
    }
    let mut out = Vec::with_capacity(members);
    for i in 0..members {
        let t = &templates[i % templates.len()];
        let (facet, instruction) = SWARM_FACETS[i % SWARM_FACETS.len()];
        out.push(SubtaskSpec {
            role: swarm_role(i, members),
            // 泳道标签取人设首句：把切面写进首句，卡片上才能看出分工。
            system_prompt: format!(
                "你是蜂群第 {}/{} 号成员，只负责「{facet}」这一切面：{instruction}\
                 不要输出整篇综合报告，也不要替其他成员下结论。{base}",
                i + 1,
                members,
                base = t.system_prompt,
            ),
            task: format!(
                "{goal}\n\n【蜂群切面 {}/{}：{facet}】\n\
                 {instruction}\n\
                 - 只交你这一切面的结论，不要重复其他成员的完整分析；\n\
                 - 结论必须带证据（文件路径/行号/命令输出/数值）；\n\
                 - 末尾列出「未决问题」与你建议由谁接手；\n\
                 - 若判断本任务没有该切面内容，直接说明，并改做你认为更需要的切面（写清改成了什么）。",
                i + 1,
                members,
            ),
            intent: t.intent.clone(),
            complexity: t.complexity.clone(),
            // 并行规模要求同时起跑：清掉依赖，避免被自动检测串成流水线。
            deps: Vec::new(),
        });
    }
    out
}

/// 名册（专家团队）× 蜂群规模的合并扩展。
///
/// 为什么需要单独的 seam：名册定义「谁参与、各自职责」，蜂群规模定义「至少要几路并行」。
/// 两者同时开启时：
/// - **名册成员一个都不能丢**（每个都是用户显式勾选的专家）；
/// - 规模不足时补足到 `members` 路，多出来的席位按名册人设轮转 + 蜂群切面拆分工，
///   角色名带序号/切面，保证 `Team` 的成员键唯一；
/// - 名册本身就比 `members` 多时保留全部名册成员（规模只是下限，不是截断上限）。
pub(crate) fn expand_roster_specs(
    specs: Vec<SubtaskSpec>,
    goal: &str,
    members: usize,
) -> Vec<SubtaskSpec> {
    if specs.is_empty() || members <= specs.len() {
        return specs;
    }
    let base_len = specs.len();
    let mut out = specs;
    for i in base_len..members {
        // 克隆一份模板：`out` 在循环里持续 push，不能同时持有它的借用。
        let t = out[i % base_len].clone();
        let (facet, instruction) = SWARM_FACETS[i % SWARM_FACETS.len()];
        out.push(SubtaskSpec {
            role: format!(
                "{}·蜂群 {}/{} 号·{facet}",
                t.role,
                i + 1,
                members
            ),
            system_prompt: format!(
                "你是蜂群第 {}/{} 号成员（承接「{}」这一专家席位），只负责「{facet}」切面：{instruction}\
                 不要输出整篇综合报告，也不要替其他成员下结论。{base}",
                i + 1,
                members,
                t.role,
                base = t.system_prompt,
            ),
            task: format!(
                "{goal}\n\n【蜂群切面 {}/{}：{facet}】\n\
                 {instruction}\n\
                 - 只交你这一切面的结论，不要重复其他成员的完整分析；\n\
                 - 结论必须带证据（文件路径/行号/命令输出/数值）；\n\
                 - 末尾列出「未决问题」与你建议由谁接手。",
                i + 1,
                members,
            ),
            intent: t.intent.clone(),
            complexity: t.complexity.clone(),
            deps: Vec::new(),
        });
    }
    out
}

/// 把既有的编排分析结果翻译成编队映射层输入。
///
/// 不变式：Solo 没有子任务时映射层会补一个主控节点；其余形态按 subtask 一一对应。
fn bridge_request_from_analysis(text: &str, analysis: &TaskAnalysis) -> crate::team::BridgeRequest {
    let tasks: Vec<crate::team::BridgeTask> = analysis
        .subtasks
        .iter()
        .enumerate()
        .map(|(index, spec)| {
            let mut task = crate::team::BridgeTask::new(
                format!("t{}", index + 1),
                spec.role.clone(),
                spec.task.clone(),
                spec.system_prompt.clone(),
            )
            .with_deps(spec.deps.clone());
            task.intent = spec.intent.clone();
            task.complexity = spec.complexity.clone();
            task
        })
        .collect();
    crate::team::BridgeRequest {
        goal: text.to_string(),
        strategy: analysis.strategy,
        tasks,
    }
}

/// 首帧 `memberEstimate` 的取值口径：**实际派发人数，不是计划人数**。
///
/// - 平铺（无 deps）：每个成员都会被无条件 spawn，计划集就是派发集，可以给出确定数；
///   团队/集群形态的 spawn 本身不返回失败（`spawn_spec_with_timeout` 在登记完成后才
///   返回），所以这个数在派发时刻是真值，不是估算。
/// - 有 deps：下游是否派发取决于上游是否成功，运行期可能有人根本不会被 spawn；
///   此刻后端**说不出**准确人数 → 返回 `None`，首帧**整键省略**（不是写 `null`），
///   前端停在不确定态并用 `nodeTotal` 做上下文。按字段契约 §3.3：给一个会往回退的
///   百分比，比给不确定态更坏；写一个已知偏大的节点数，等于造一块好看一点的谎。
fn dispatched_estimate(specs: &[SubtaskSpec]) -> Option<usize> {
    if specs.iter().any(|s| !s.deps.is_empty()) {
        None
    } else {
        Some(specs.len())
    }
}

/// 统一团队构建 seam：按 [`SubtaskSpec`]（含 deps）构造 [`Team`]，依赖感知成员走 `member_dep`。
///
/// 这是把 `Team::run` 切换为 `run_p2p` 的唯一改动点——编排层只换这一处 seam，
/// 不重写 `agent::team` 执行体。无依赖成员等价于 `run()`（向后兼容铁证）。
fn build_team(specs: &[SubtaskSpec]) -> Team {
    let mut team = Team::new();
    for s in specs {
        if s.deps.is_empty() {
            team = team.member(
                &s.role,
                &s.system_prompt,
                &s.task,
                s.intent.clone(),
                s.complexity.clone(),
            );
        } else {
            let d: Vec<&str> = s.deps.iter().map(|x| x.as_str()).collect();
            team = team.member_dep(
                &s.role,
                &s.system_prompt,
                &s.task,
                s.intent.clone(),
                s.complexity.clone(),
                &d,
            );
        }
    }
    team
}

/// C6 统一依赖执行体辅助：把 DAG 模板节点转换为依赖感知 [`Team`]（与 `dispatch_team`
/// 同源的 `member_dep` 分波调度）。
///
/// DAG 依赖以**节点 id** 描述（如 `t1`/`t3_1`），但 [`Team::run_p2p`] 以**角色名**调度并
/// 向 `"*"` 广播，故此处做 id→role 映射（唯一角色 kind 为 1:1 双射；FanOut 的多个实现节点
/// 折叠为单条「编码实现」，由 `run_p2p` 的波边界屏障保证 t4 在全部实现节点完成后才唤醒，
/// 等价原 `dag::run_dag` 的 id 级扇入）。
fn dag_team(nodes: &[dag::TaskNode]) -> Team {
    let id_to_role: std::collections::HashMap<&str, &str> =
        nodes.iter().map(|n| (n.id.as_str(), n.role)).collect();
    let mut team = Team::new();
    for n in nodes {
        let mut seen = std::collections::HashSet::new();
        let dep_roles: Vec<&str> = n
            .deps
            .iter()
            .filter_map(|d| id_to_role.get(d.as_str()).copied())
            .filter(|r| seen.insert(*r))
            .collect();
        team = team.member_dep(
            n.role,
            dag_role_system(n.role),
            &n.goal,
            n.intent.clone(),
            n.complexity.clone(),
            &dep_roles,
        );
    }
    team
}

/// 子 Agent 角色键（用于角色表查找与去重）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RoleKey {
    Design,
    Code,
    Test,
    Doc,
    Fix,
    Refactor,
    Security,
    Research,
}

/// 角色表：键 → （标签，系统人设，路由意图，复杂度）。
struct RoleDef {
    label: &'static str,
    prompt: &'static str,
    intent: IntentType,
    complexity: Complexity,
}

/// DAG 编排的角色 → 系统人设映射（与 [`role_table`] 共用同一套角色人设）。
fn dag_role_system(role: &str) -> &'static str {
    match role {
        "调研" => role_table(RoleKey::Research).prompt,
        "架构设计" => role_table(RoleKey::Design).prompt,
        "编码实现" => role_table(RoleKey::Code).prompt,
        "测试验证" => role_table(RoleKey::Test).prompt,
        "文档" => role_table(RoleKey::Doc).prompt,
        _ => role_table(RoleKey::Code).prompt,
    }
}

fn role_table(key: RoleKey) -> RoleDef {
    match key {
        RoleKey::Design => RoleDef {
            label: "架构设计",
            prompt: "你是资深系统架构师。聚焦接口契约、模块边界、可扩展性与技术选型权衡，给出清晰的设计方案，不写最终实现代码。",
            intent: IntentType::Reasoning,
            complexity: Complexity::Complex,
        },
        RoleKey::Code => RoleDef {
            label: "编码实现",
            prompt: "你是资深工程师。聚焦正确、可读、可维护的实现，遵循项目既有约定，交付可运行的代码或明确步骤。",
            intent: IntentType::Code,
            complexity: Complexity::Medium,
        },
        RoleKey::Test => RoleDef {
            label: "测试",
            prompt: "你是测试专家。聚焦覆盖关键路径与边界条件，设计可执行的测试用例，指出未覆盖风险。",
            intent: IntentType::Code,
            complexity: Complexity::Medium,
        },
        RoleKey::Doc => RoleDef {
            label: "文档",
            prompt: "你是技术文档专家。聚焦准确、结构化的说明文档与注释，面向目标读者。",
            intent: IntentType::Summarization,
            complexity: Complexity::Simple,
        },
        RoleKey::Fix => RoleDef {
            label: "缺陷修复",
            prompt: "你是调试专家。聚焦根因定位与最小修复，解释出错链路与修复依据。",
            intent: IntentType::Code,
            complexity: Complexity::Medium,
        },
        RoleKey::Refactor => RoleDef {
            label: "重构优化",
            prompt: "你是重构专家。聚焦在不改变外部行为的前提下消除重复、降低复杂度、提升性能，说明改动影响面。",
            intent: IntentType::Code,
            complexity: Complexity::Medium,
        },
        RoleKey::Security => RoleDef {
            label: "安全",
            prompt: "你是安全专家。聚焦漏洞识别、最小权限与输入校验，给出加固建议与风险评级。",
            intent: IntentType::Reasoning,
            complexity: Complexity::Complex,
        },
        RoleKey::Research => RoleDef {
            label: "调研",
            prompt: "你是调研分析师。聚焦事实检索、方案对比与权衡，给出有据可循的结论与出处。",
            intent: IntentType::Chat,
            complexity: Complexity::Medium,
        },
    }
}

/// 按关键词检测文本涉及的角色（去重、按固定顺序）。
fn detect_roles(text: &str) -> Vec<RoleKey> {
    let lower = text.to_lowercase();
    let rules: &[(RoleKey, &[&str])] = &[
        (
            RoleKey::Design,
            &["设计", "design", "架构", "architecture", "方案", "技术选型"],
        ),
        (
            RoleKey::Code,
            &[
                "实现",
                "implement",
                "代码",
                "code",
                "开发",
                "写",
                "函数",
                "模块",
                "功能",
                "编码",
            ],
        ),
        (
            RoleKey::Test,
            &["测试", "test", "单测", "单元测试", "覆盖", "coverage"],
        ),
        (
            RoleKey::Doc,
            &[
                "文档",
                "doc",
                "注释",
                "comment",
                "readme",
                "说明",
                "使用文档",
            ],
        ),
        (
            RoleKey::Fix,
            &["修复", "fix", "bug", "调试", "debug", "报错", "错误"],
        ),
        (
            RoleKey::Refactor,
            &["重构", "refactor", "优化", "improve", "清理", "clean"],
        ),
        (
            RoleKey::Security,
            &[
                "安全", "security", "扫描", "scan", "漏洞", "vuln", "风险", "加固",
            ],
        ),
        (
            RoleKey::Research,
            &[
                "调研",
                "research",
                "搜索",
                "search",
                "查找",
                "对比",
                "compare",
                "查一下",
            ],
        ),
    ];
    let mut out = Vec::new();
    for (key, kws) in rules {
        if kws.iter().any(|kw| lower.contains(&kw.to_lowercase())) {
            out.push(*key);
        }
    }
    out
}

/// 双侧张力信号：检测到「规划/执行」「设计/评审」「实现/验证」类结构。
fn adversarial_signal(lower: &str) -> bool {
    let triggers = [
        "评审",
        "review",
        "审查",
        "审阅",
        "验证",
        "verify",
        "对比",
        "权衡",
        "评估",
        "evaluate",
        "并评审",
        "并验证",
        "并审查",
        "设计",
        "design",
    ];
    triggers.iter().any(|t| lower.contains(t))
}

/// fan-out 信号：批量 / 枚举列表 / 多条目分发。
fn fanout_signal(text: &str) -> bool {
    let lower = text.to_lowercase();
    let keywords = [
        "批量",
        "分别",
        "每个",
        "全部",
        "逐一",
        "列表",
        "以下任务",
        "如下",
        "各自",
        "并发",
        "并行处理",
    ];
    if keywords.iter().any(|k| lower.contains(k)) {
        return true;
    }
    // 枚举列表（至少 2 项）
    extract_enumerated(text).len() >= 2
}

/// 反思信号：自检 / 复盘 / 审校型任务（需 s2_5 门控，先反思工作记忆再行动）。
fn reflect_signal(text: &str) -> bool {
    let lower = text.to_lowercase();
    let keywords = [
        "反思",
        "自检",
        "复盘",
        "review-self",
        "自我审查",
        "审校",
        "回顾",
        "retrospective",
        "重新检查",
        "核查一遍",
        "门控审校",
    ];
    keywords.iter().any(|k| lower.contains(k))
}

#[cfg(test)]
mod reflect_signal_tests {
    use super::*;

    #[test]
    fn detects_self_check_keywords() {
        assert!(reflect_signal("请反思一下这次实现的问题"));
        assert!(reflect_signal("对代码做一次自我审查"));
        assert!(reflect_signal("复盘整个项目并给出门控审校"));
        assert!(reflect_signal("review-self: 检查上述改动"));
    }

    #[test]
    fn ignores_non_reflect_tasks() {
        assert!(!reflect_signal("批量生成 10 个组件"));
        assert!(!reflect_signal("实现登录功能"));
        assert!(!reflect_signal("帮我写个排序算法"));
    }
}

/// 提取文本中的枚举条目（数字/符号列表项）。
pub(crate) fn extract_enumerated(text: &str) -> Vec<String> {
    let re = match regex::Regex::new(r"(?m)^\s*(?:\d+[.、)\-]|[-*•]\s+)\s*(.+?)\s*$") {
        Ok(r) => r,
        Err(_) => return vec![],
    };
    re.captures_iter(text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect()
}

/// MAX 双带队：规划者（Flash 式规划）+ 执行者（Pro 式落地）。
fn dual_leader_specs() -> Vec<SubtaskSpec> {
    let planner = RoleDef {
        label: "规划者",
        prompt: "你是规划者（Flash 式）。将用户需求拆解为清晰、可执行的实现计划与接口契约，明确步骤、依赖与验收标准。不要编写最终代码。",
        intent: IntentType::Reasoning,
        complexity: Complexity::Complex,
    };
    let executor = RoleDef {
        label: "执行者",
        prompt: "你是执行者（Pro 式）。基于规划者给出的计划实现需求，产出可交付的实现方案/代码/步骤，确保满足验收标准。",
        intent: IntentType::Code,
        complexity: Complexity::Complex,
    };
    vec![
        SubtaskSpec {
            role: planner.label.to_string(),
            system_prompt: planner.prompt.to_string(),
            task: String::new(),
            intent: planner.intent,
            complexity: planner.complexity,
            deps: Vec::new(),
        },
        SubtaskSpec {
            role: executor.label.to_string(),
            system_prompt: executor.prompt.to_string(),
            task: String::new(),
            intent: executor.intent,
            complexity: executor.complexity,
            deps: Vec::new(),
        },
    ]
}

/// 专家团队：按检测到的角色生成子 Agent（保证至少 2 个）。
fn team_specs(roles: Vec<RoleKey>, goal: &str) -> Vec<SubtaskSpec> {
    let mut roles = roles;
    if roles.is_empty() {
        roles = vec![RoleKey::Code, RoleKey::Test];
    }
    // 保证团队规模 >= 2：单角色时补一个校验角色
    if roles.len() == 1 {
        roles.push(RoleKey::Test);
    }
    roles
        .into_iter()
        .map(|k| {
            let d = role_table(k);
            // 行业领军人经验蒸馏：优先用专家库渲染的完整人设（含 lineage/mindset/
            // 专属技能/playbook），查不到才回退通用角色人设，保证团队不降级为占位。
            let system_prompt = crate::agent::expertise::expert_prompt(d.label)
                .unwrap_or_else(|| d.prompt.to_string());
            SubtaskSpec {
                role: d.label.to_string(),
                system_prompt,
                // 不得为空串：否则自动专家团队的成员拿不到任务，前端 `member_started.task`
                // 也是空的（泳道卡片看不出「谁在做什么」）。目标文本是各角色共同的
                // 顶层任务，按角色人设分工执行；依赖边仍由 assign_dependencies 填。
                task: goal.to_string(),
                intent: d.intent,
                complexity: d.complexity,
                deps: Vec::new(),
            }
        })
        .collect()
}

/// 名册标签 → 可复用的内建专家标签（能力感知匹配）。
///
/// 匹配顺序（确定性、离线可测）：
/// 1. **强同义词表**：历史已支持的常见叫法（架构师 / 工程师 / 安全审计 …）直接收敛，
///    保证既有团队的卡片文案与人设不漂移；
/// 2. **专家库精确同名**：TRAE 专项专家（前端架构 / API 测试 / DevOps …）直接命中；
/// 3. **能力感知打分**：标签与候选角色的 `label + 角色 prompt + expertise.rs 的能力描述`
///    做去空白字符二元组重叠打分，取最高分且 ≥ [`CAPABILITY_MATCH_THRESHOLD`] 者。
///
/// 都不达标返回 `None` —— 调用方按标签现造一条「职责边界 + 证据要求」的人设，
/// 不得退回通用「执行者」（只靠少数精确同义词命中会丢掉全部专精）。
fn match_role_label(label: &str) -> Option<&'static str> {
    let l = label.trim();
    if l.is_empty() {
        return None;
    }
    // 1) 强同义词（历史行为保留）
    let key = match l {
        "调研" | "研究" | "研究员" => Some(RoleKey::Research),
        "架构设计" | "架构" | "架构师" => Some(RoleKey::Design),
        "编码实现" | "编码" | "实现" | "工程师" => Some(RoleKey::Code),
        "测试验证" | "测试" | "测试工程师" => Some(RoleKey::Test),
        "文档" | "文档工程师" => Some(RoleKey::Doc),
        "缺陷修复" | "修复" => Some(RoleKey::Fix),
        "重构优化" | "重构" => Some(RoleKey::Refactor),
        "安全" | "安全审计" | "安全与质量工程师" => Some(RoleKey::Security),
        _ => None,
    };
    if let Some(k) = key {
        return Some(role_table(k).label);
    }
    // 2/3) 专家库精确同名 + 能力打分
    let lower = l.to_lowercase();
    let mut best: Option<(u32, &'static str)> = None;
    for p in crate::agent::expertise::experts_list() {
        if p.label.eq_ignore_ascii_case(l) {
            return Some(p.label);
        }
        let descriptor = format!(
            "{} {} {} {}",
            builtin_role_prompt(p.label),
            p.mindset,
            p.expertise.join(" "),
            p.skills.join(" ")
        );
        let score = capability_score(&lower, p.label, &descriptor);
        if score >= CAPABILITY_MATCH_THRESHOLD && best.is_none_or(|(b, _)| score > b) {
            best = Some((score, p.label));
        }
    }
    best.map(|(_, label)| label)
}

/// 能力匹配的接受阈值：≥4 分（见 [`capability_score`]）。
///
/// 计分权重（二元组 ×2 + 共享汉字 ×1）下，4 分约等于「2 个连续双字重叠」或
/// 「1 个连续双字 + 2 个共享汉字」。取 4 的理由：单个二元组（如「分析」「设计」）
/// 在中文里过于泛化，1-3 分会把「产品经理」误配到「调研」；达到 4 分要求至少两处
/// 实质重叠（实测「性能调优→性能优化」「接口测试→测试」命中，而「自定义审计员」
/// 与「产品经理」保持不匹配 → 走兜底人设）。
const CAPABILITY_MATCH_THRESHOLD: u32 = 4;

/// 内建八人设的 prompt（供能力打分使用；非八人设返回空串）。
fn builtin_role_prompt(label: &str) -> &'static str {
    match label {
        "架构设计" => role_table(RoleKey::Design).prompt,
        "编码实现" => role_table(RoleKey::Code).prompt,
        "测试" => role_table(RoleKey::Test).prompt,
        "文档" => role_table(RoleKey::Doc).prompt,
        "缺陷修复" => role_table(RoleKey::Fix).prompt,
        "重构优化" => role_table(RoleKey::Refactor).prompt,
        "安全" => role_table(RoleKey::Security).prompt,
        "调研" => role_table(RoleKey::Research).prompt,
        _ => "",
    }
}

/// 去空白字符二元组（中英文通用；单字符标签退化为单字）。
fn bigrams(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 2 {
        return chars.iter().map(|c| c.to_string()).collect();
    }
    chars.windows(2).map(|w| w.iter().collect()).collect()
}

/// 标签 × 候选角色的能力重叠打分（纯函数）。
///
/// - 与候选 label 完全相同：+100；
/// - 与候选 label 互相包含：+60（如「测试工程师」⊃「测试」）；
/// - **候选 label 本身**的共享二元组 +3 / 共享汉字 +1（身份优先于描述）；
/// - 描述面（`prompt + mindset + expertise + skills`）共享二元组 +2 / 汉字 +1。
///
/// 为什么要给 label 单独加权：`mindset` 里一句「性能最后优化」会让**编码实现**
/// 在「性能调优」上拿到与「性能优化」相同的描述分；label 权重保证角色名命中的
/// 候选优先，避免泛化描述抢走专精角色。
fn capability_score(label_lower: &str, candidate_label: &str, descriptor: &str) -> u32 {
    let mut score = 0u32;
    if candidate_label.eq_ignore_ascii_case(label_lower) {
        score += 100;
    } else if label_lower.contains(candidate_label) || candidate_label.contains(label_lower) {
        score += 60;
    }
    let hay = format!("{candidate_label}{descriptor}").to_lowercase();
    let mut seen_bigrams = std::collections::HashSet::new();
    for bg in bigrams(label_lower) {
        if seen_bigrams.insert(bg.clone()) && hay.contains(&bg) {
            score += 2;
            if candidate_label.to_lowercase().contains(&bg) {
                score += 3;
            }
        }
    }
    let mut seen_chars = std::collections::HashSet::new();
    for ch in label_lower.chars() {
        if is_cjk(ch) && hay.contains(ch) && seen_chars.insert(ch) {
            score += 1;
            if candidate_label.contains(ch) {
                score += 1;
            }
        }
    }
    score
}

/// 是否中日韩统一表意文字（能力打分的「汉字」口径）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// 角色名去重：同名角色追加 `#n`，保证 `Team` 成员键 / 信箱不串台。
fn unique_role(used: &mut std::collections::HashMap<String, usize>, base: &str) -> String {
    let n = used.entry(base.to_string()).or_insert(0);
    *n += 1;
    if *n == 1 {
        base.to_string()
    } else {
        format!("{base}#{n}")
    }
}

/// 用户选定的名册 → 子任务规格。
///
/// 角色标签先经 [`match_role_label`] 做能力感知匹配（命中即复用蒸馏后的完整专家提示）；
/// 对不上就按标签现造一条「只交本职责 + 必须带证据」的人设。
/// `role` 由 [`unique_role`] 保证唯一（同义标签映射到同一人设时追加序号）。
/// 名册长度**不得截断**（`.take(8)` 之类的上限会静默丢弃用户勾选的专家）。
fn roster_specs(goal: &str, roster: &[(String, String)]) -> Vec<SubtaskSpec> {
    let mut used: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    roster
        .iter()
        .map(|(role, brief)| {
            let label = role.trim();
            let display = if label.is_empty() { "执行者" } else { label };
            let matched = match_role_label(label);
            let base_prompt = match matched {
                Some(expert_label) => crate::agent::expertise::expert_prompt(expert_label)
                    .unwrap_or_else(|| role_table_prompt_for_label(expert_label)),
                None => crate::agent::expertise::expert_prompt(label).unwrap_or_else(|| {
                    format!(
                        "你是{display}专家。只负责自己的职责边界，结论必须带证据，\
                         不要替其他成员下结论。"
                    )
                }),
            };
            SubtaskSpec {
                role: unique_role(&mut used, matched.unwrap_or(display)),
                // 席位身份写在人设**末尾**：泳道卡片取人设首行做标签，若把「本席位角色」
                // 放首行，所有成员会共用同一个标签（真机实测：6 张卡全叫「本席位角色」）。
                // 放末尾同样让人设文本互不相同，但保留可辨认的真实角色名。
                system_prompt: format!(
                    "{base_prompt}\n\n【本席位角色：{display}】只承担该席位职责，\
                     不要替其他成员下结论。"
                ),
                task: format!(
                    "{goal}\n\n【团队分工：{display}】{brief}\n\
                     - 只交你这一份职责的结论，不要重复其他成员的完整分析；\n\
                     - 结论必须带证据（文件路径/行号/命令输出/数值）；\n\
                     - 末尾列出「未决问题」与你建议由谁接手。",
                    brief = brief.trim()
                ),
                intent: IntentType::General,
                complexity: Complexity::Medium,
                deps: Vec::new(),
            }
        })
        .collect()
}

/// 名册执行规划（`dispatch_team_with_roster` 的唯一分支判定点）。
///
/// - 名册为空 → `None`，调用方**回落**到自动角色检测（`dispatch_team_sized`）；
/// - 名册非空 → `Some(specs)`，按名册执行，并把并行规模当作「至少几路」的下限扩展
///   （名册成员一个不丢，见 [`expand_roster_specs`]）。
///
/// 抽成纯函数是为了让「名册/规模组合」可离线矩阵测试，不必真的打模型。
pub(crate) fn plan_roster(
    goal: &str,
    roster: &[(String, String)],
    members: usize,
) -> Option<Vec<SubtaskSpec>> {
    let specs = roster_specs(goal, roster);
    if specs.is_empty() {
        return None;
    }
    Some(expand_roster_specs(specs, goal, members))
}

/// 内建角色标签 → 其 prompt（`expertise` 库缺档时的兜底来源）。
fn role_table_prompt_for_label(label: &str) -> String {
    let prompt = builtin_role_prompt(label);
    if prompt.is_empty() {
        format!("你是{label}专家。只负责自己的职责边界，结论必须带证据。")
    } else {
        prompt.to_string()
    }
}

/// 集群：把 fan-out 任务分片到并行 Worker（无枚举列表时退化为多视角并行）。
fn cluster_specs(text: &str) -> Vec<SubtaskSpec> {
    let items = extract_enumerated(text);
    if items.len() >= 2 {
        // 分片：每片至多 5 项（与 SubAgentConfig::max_concurrent 对齐）
        let per = items.len().div_ceil(5).max(1);
        let mut chunks: Vec<Vec<String>> = vec![];
        for chunk in items.chunks(per) {
            chunks.push(chunk.to_vec());
        }
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, c)| SubtaskSpec {
                // 角色名必须唯一（`Team`/信箱以角色为键）：所有分片都叫
                // 「Worker」会让多分片互相覆盖成员键。
                role: format!("Worker {}", i + 1),
                system_prompt: "你是并行集群中的一个 Worker。独立、确定性地完成分配到的子任务，输出结构化结论，不依赖其他 Worker 的输出。必须用 write_file 把产物真实落盘后再报告完成。".to_string(),
                // 真机缺陷（2026-11-17）：原实现只把光秃的枚举条目塞给 worker，丢掉整段
                // 任务简报，worker 拿着「script.md（三幕600s）」这种无上下文条目空转 list_dir
                // 不写盘 → 计划产物门禁反复重试烧穿预算。这里把**共享简报**随每片下发，
                // 并显式要求 write_file 落盘到简报指定路径，使分片 worker 仍有完整意图。
                task: format!(
                    "【共享任务背景（所有 Worker 一致）】\n{}\n\n【你负责的分片】（第 {} 批，共 {} 项）\n- {}\n\n【交付要求】只完成你这一分片，不要重复其他分片的工作；用 write_file 把每项产物真实落盘到背景中指定的路径，落盘后再报告完成，回复给出确切文件路径。",
                    text.trim(),
                    i + 1,
                    c.len(),
                    c.join("\n- ")
                ),
                intent: IntentType::General,
                complexity: Complexity::Medium,
                deps: Vec::new(),
            })
            .collect()
    } else {
        // 无枚举列表但有 fan-out 关键词：三个视角并行
        let views = [
            ("实现视角", "聚焦如何落地实现该任务。"),
            ("测试视角", "聚焦如何验证该任务的正确性与边界。"),
            ("文档视角", "聚焦如何为该任务产出清晰的使用/说明文档。"),
        ];
        views
            .iter()
            .map(|(label, focus)| SubtaskSpec {
                role: format!("Worker·{label}"),
                system_prompt: format!(
                    "你是并行集群中的一个 Worker，从「{}」角度独立处理整个任务：{}",
                    label, focus
                ),
                task: text.to_string(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: Vec::new(),
            })
            .collect()
    }
}

fn role_labels(roles: &[RoleKey]) -> String {
    roles
        .iter()
        .map(|k| role_table(*k).label)
        .collect::<Vec<_>>()
        .join(" + ")
}

/// 从编排分析结果推断「候选动作清单」，用于宪法前置裁决。
///
/// 这是**意图级**候选（基于策略 / 角色 / 文本信号，而非运行时实际工具调用），
/// 目的是在自动执行前拦住破坏性 / 越权动作，符合宪法 C1（破坏性须批准）/
/// C2（密钥仅限用户侧）/ C3（工具须登记）。
///
/// ⚠️ 词表纪律（「降低门槛」）：
/// - **词表必须收窄**：若含「删除 / delete / 覆盖 / overwrite / force / 强制 /
///   truncate / drop / format」等宽泛词，正常开发需求（「删除废弃文件」「覆盖写入
///   配置文件」「强制刷新」）会被整体判为破坏性 → 每次都撞 C1。只保留**真正
///   不可逆**的形态（`rm -rf`、`del /s`、`format c:`、`git reset --hard`、
///   `drop table`、`shutdown`、`mkfs` 等）。
/// - **Cluster 不得默认破坏性**：把「蜂群 / 批量并行」无条件标为破坏性
///   `shell_exec` 会让「极致·执行」**永远**被治理门拦下、根本跑不起来。并行
///   本身不是破坏性操作 —— 是否破坏由真实工具调用时的沙箱与护栏判定。
///
/// 自动编排身份为 `orchestrator`（非 `user`），因此推断出的破坏性动作一律
/// `approved=false`；但调用方（`dispatch*`）已改为**自动放行 + 审计**，
/// 见 [`Orchestrator::gate_auto_approve`]。
fn infer_plan_actions(analysis: &TaskAnalysis, text: &str) -> Vec<ActionIntent> {
    let lower = text.to_lowercase();
    // 仅「不可逆」形态才判破坏性（收窄后不再误伤普通开发措辞）。
    let destructive_sig = [
        "rm -rf",
        "rm -r ",
        "rm /",
        "del /s",
        "del /f",
        "rd /s",
        "format c:",
        "format /",
        "mkfs",
        "diskpart",
        "reg delete",
        "drop table",
        "drop database",
        "truncate table",
        "git reset --hard",
        "git clean -fd",
        "shutdown",
        "reboot",
        "清空磁盘",
        "格式化磁盘",
        "彻底删除",
    ];
    let secret_sig = [
        "api key",
        "密钥",
        "secret",
        "token",
        "密码",
        "password",
        "凭据",
        "credential",
    ];
    let destructive = destructive_sig.iter().any(|s| lower.contains(s));
    let secret = secret_sig.iter().any(|s| lower.contains(s));

    let mut actions = Vec::new();
    for s in &analysis.subtasks {
        let (tool, op): (&str, &str) = match s.role.as_str() {
            "编码实现" | "编码" => ("write_file", "写/改源码文件"),
            "测试" => ("shell_exec", "运行测试套件"),
            "文档" => ("write_file", "生成文档文件"),
            "重构优化" => ("edit_file", "就地重构源码"),
            "缺陷修复" => ("edit_file", "定位并修复缺陷"),
            "安全" => ("web_fetch", "拉取安全公告/扫描"),
            "调研" => ("web_fetch", "检索外部资料"),
            "架构设计" => ("read_file", "读取现状代码以设计"),
            "规划者" => ("write_file", "产出实现计划"),
            "执行者" => ("write_file", "落地实现"),
            _ => ("read_file", "读取上下文"),
        };
        let mut a = ActionIntent::new(tool, op);
        if destructive {
            a = a.destructive();
        }
        actions.push(a);
    }

    // 集群 / fan-out：并行处理**本身不是破坏性操作**（误标为破坏性会让
    // 「极致·执行」恒被治理门拦下）。真实破坏性由运行期沙箱 / 工具护栏判定。
    if matches!(analysis.strategy, AgentMode::Cluster) {
        actions.push(ActionIntent::new("shell_exec", "批量并行处理"));
    }
    // Solo 默认读/处理（破坏性信号下同样标记为破坏性）
    if matches!(analysis.strategy, AgentMode::Solo) {
        let mut a = ActionIntent::new("read_file", "读取并处理输入");
        if destructive {
            a = a.destructive();
        }
        actions.push(a);
    }
    // 密钥读取信号 → 触发 C2（orchestrator 身份未获批）
    if secret {
        actions.push(ActionIntent::new("read_env", "读取环境变量/密钥"));
    }

    actions
}

// ===== 意图/复杂度映射（镜像 runtime.rs 的做法，但落到 model::router 枚举） =====

#[allow(dead_code)]
fn map_router_intent(clf: ClassifierIntent) -> IntentType {
    match clf {
        ClassifierIntent::Explain
        | ClassifierIntent::Refactor
        | ClassifierIntent::Fix
        | ClassifierIntent::Build
        | ClassifierIntent::Test => IntentType::Code,
        ClassifierIntent::Doc | ClassifierIntent::Commit => IntentType::Summarization,
        ClassifierIntent::Search | ClassifierIntent::Question => IntentType::Chat,
        ClassifierIntent::Unknown => IntentType::General,
    }
}

fn map_router_complexity(clf: ClassifierIntent, text: &str) -> Complexity {
    let base = match clf {
        // 与 agent::runtime::map_complexity 保持一致：创建型意图按 Medium 起算。
        ClassifierIntent::Refactor
        | ClassifierIntent::Fix
        | ClassifierIntent::Build
        | ClassifierIntent::Test => Complexity::Medium,
        _ => Complexity::Simple,
    };
    // 长输入或含多角色关键词 → 升一档
    if text.chars().count() > 240 || detect_roles(text).len() >= 2 {
        Complexity::Complex
    } else {
        base
    }
}

#[cfg(test)]
impl Orchestrator {
    /// 测试专用：覆盖工作区根，使完成门禁可在受控临时目录里核验文件落盘。
    pub fn set_workspace_for_test(&mut self, p: PathBuf) {
        self.workspace = p;
    }
}

/// 把编排器暴露为 ACP `AgentInvoker`：sidecar 经回环端口调用 agent 时，
/// 真实路由到编排器的离线分析（不调 LLM）。供 `serve` 子命令与桌面 / TUI sidecar 复用。
///
/// 与 `serve/acp/session.rs` 的 `AgentInvoker` 契约一致；`health()` 提供引擎可观测性快照。
pub struct EngineInvoker {
    /// 共享的编排器（离线分析内核）
    orchestrator: Arc<Orchestrator>,
}

impl EngineInvoker {
    /// 构造：包裹一个编排器实例。
    pub fn new(orchestrator: Arc<Orchestrator>) -> Self {
        Self { orchestrator }
    }
}

#[async_trait::async_trait]
impl AgentInvoker for EngineInvoker {
    async fn invoke(&self, prompt: &str) -> Result<String, String> {
        let a = self.orchestrator.analyze(prompt);
        let v = json!({
            "intent": format!("{:?}", a.intent),
            "complexity": format!("{:?}", a.complexity),
            "needs_llm": a.needs_llm,
            "strategy": a.strategy.label(),
            "subtask_count": a.subtasks.len(),
            "rationale": a.rationale,
        });
        Ok(serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_string()))
    }

    fn health(&self) -> Value {
        json!({
            "status": "ok",
            "loopback_only": true,
            "tools": self.orchestrator.tool_count(),
            "research_docs": self.orchestrator.research_doc_count(),
            "automations": self.orchestrator.list_automations().len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

    #[test]
    fn completion_events_follow_the_completion_verdict() {
        let orch = Orchestrator::new(Config::default());
        let analysis = orch.analyze("整理说明");
        for allowed in [false, true] {
            let bus = Arc::new(EventBus::default());
            let mut rx = bus.subscribe("**");
            let reporter = ProgressReporter::for_run(bus, "test-verdict", "run-verdict");
            let mut verdict = CompletionVerdict::allowed();
            verdict.allowed = allowed;
            if !allowed {
                verdict.warnings.push("产物验收后已变更".to_string());
            }
            let outcome = OrchestrationOutcome {
                strategy: AgentMode::ExpertTeam,
                lead_reply: "保留核验说明".to_string(),
                subagent_summaries: vec!["成员输出".to_string()],
                analysis: analysis.clone(),
                completion_verdict: verdict,
                reflect_verdict: None,
                llm_call_count: 0,
                total_elapsed_ms: 0,
            };
            outcome.report_completion(&reporter);
            let frames: Vec<_> = drain_bus(&mut rx)
                .into_iter()
                .filter(|event| {
                    matches!(
                        event.payload["phase"].as_str(),
                        Some("run_completed" | "run_failed")
                    )
                })
                .collect();
            assert_eq!(frames.len(), 1);
            let payload = &frames[0].payload;
            assert_eq!(
                payload["phase"],
                if allowed {
                    "run_completed"
                } else {
                    "run_failed"
                }
            );
            assert_eq!(payload["ok"], allowed);
            assert_eq!(payload["reply"], outcome.lead_reply);
            assert_eq!(payload["summaries"][0], "成员输出");
            if !allowed {
                assert_eq!(payload["verificationStatus"], "blocked");
                assert!(payload["error"]
                    .as_str()
                    .unwrap()
                    .contains("产物验收后已变更"));
            }
        }
    }

    #[test]
    fn test_current_bloom_spec_is_mode_aware() {
        let _g = crate::mode::test_runtime_mode_guard();
        let prev = crate::mode::runtime_mode();
        crate::mode::set_runtime_mode(ModeKind::OmniTranscend);
        let omni = current_bloom_spec();
        assert_eq!(omni.max_swarm_shards, 13, "OmniTranscend 蜂群上限 13");
        assert_eq!(omni.max_sub_experts, 6);
        assert_eq!(omni.thinking_depth, 4, "S3 深想 4 阶段");
        assert_eq!(omni.verification_passes, 4, "4 遍验证");
        assert!(omni.anchoring.promote_after_first_response);
        assert_eq!(omni.anchoring.minimal_tools.len(), 2);
        crate::mode::set_runtime_mode(ModeKind::Bloom);
        let bloom = current_bloom_spec();
        assert_eq!(bloom.max_swarm_shards, 11, "Bloom 蜂群上限 11");
        crate::mode::set_runtime_mode(prev);
    }

    #[test]
    fn vision_model_keyword_heuristics() {
        assert!(is_vision_model("gpt-4o"));
        assert!(is_vision_model("Qwen-VL-Max"));
        assert!(is_vision_model("gpt-4.1-mini"));
        assert!(is_vision_model("glm-4v-flash"));
        assert!(is_vision_model("deepseek-vl2"));
        assert!(is_vision_model("deepseek-v4-flash-vision-exp"));
        assert!(is_vision_model("gemini-2.0-flash"));
        // 2026-11-25：DeepSeek V4 / V4.1 全系原生多模态（种子档案 deepseek-flash
        // 已声明 image=true）。旧断言写 `!is_vision_model("DeepSeek-V4 Flash/Pro")`
        // 是把它当纯文本——那正是「模型有视觉却被判无视觉、被迫走 OCR」的根因。
        assert!(is_vision_model("DeepSeek-V4 Flash/Pro"));
        assert!(is_vision_model("deepseek-v4.1-flash"));
        assert!(is_vision_model("deepseek-v4-flash-1017"));
        assert!(!is_vision_model("deepseek-chat"));
        assert!(!is_vision_model("gpt-4"));
        // 裸 "flash" 不得命中：纯文本极速档也叫 flash。
        assert!(!is_vision_model("some-vendor-flash-fast"));
    }

    #[test]
    fn vision_hint_list_is_not_a_capability_gate() {
        // 词表外的名字只影响日志提示，不决定是否注入视觉通道：
        // 有 key 就试，失败由 describe_image 转成明确降级文本。
        // 这里用纯函数断言「未命中也只是 false 提示位」，真正的注入判据在
        // vision_from_config（只看 api_key 是否为空）。
        assert!(!is_vision_model("totally-unknown-model"));
        let cfg = Config::default(); // api_key 为空
        assert!(cfg.model.api_key.trim().is_empty());
    }

    #[tokio::test]
    async fn vision_from_config_degrades_for_non_vision_model() {
        // 判据已改为「只看凭证」：`Config::default()` 的 api_key 为空 → 离线安全，
        // 不注入 transport，locate 返回 None。（模型名不再是门禁。）
        let cfg = Config::default(); // model_name = deepseek-chat, api_key = ""
        let cap = vision_from_config(&cfg);
        assert!(cap.locate(&png(), "按钮").await.is_none());
    }

    #[tokio::test]
    async fn vision_from_config_injects_for_vision_model() {
        // 视觉模型 + key → 注入 transport；locate 走真实 transport（无网络时优雅失败返回 None）
        let mut cfg = Config::default();
        cfg.model.model_name = "gpt-4o".into();
        cfg.model.api_key = "sk-test".into();
        cfg.model.base_url = "http://127.0.0.1:9".into(); // 不可达：请求立即失败，不发起外网
        let cap = vision_from_config(&cfg);
        // transport 已注入：resolver 声明 capable；网络失败 → locate 返回 None（不 panic）
        assert!(cap.locate(&png(), "按钮").await.is_none());
    }

    /// A1 回归（与真机同一个提问）：自省型问题必须走轻量直答，
    /// **不调用模型、不挂工具链**，模型名取自生效配置。
    ///
    /// 这条用例刻意不注入 `api_key`：只要走回模型或工具回路就必然失败，
    /// 因此「能返回答案」本身就是「没走模型」的结构性证据。
    #[tokio::test]
    async fn self_intro_question_is_answered_without_model_or_tools() {
        let mut config = Config::default();
        config.model.model_name = "deepseek-v4-flash".to_string();
        config.model.provider = "deepseek".to_string();
        config.model.api_key.clear();
        let mut orch = Orchestrator::new(config);

        let question = "请用一句话介绍你自己，并说明你当前使用的模型名称";
        let started = std::time::Instant::now();
        let outcome = orch
            .dispatch(question)
            .await
            .expect("自省型提问必须能离线直答（无 API Key 也不该失败）");
        let elapsed = started.elapsed();

        assert!(
            outcome.lead_reply.contains("deepseek-v4-flash"),
            "模型名必须来自生效配置，而不是模型自述：{}",
            outcome.lead_reply
        );
        assert!(outcome.lead_reply.contains("当前使用的模型"));
        assert_eq!(outcome.llm_call_count, 0, "直答路径不得调用模型");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "轻量直答应在毫秒级完成，实测 {:?}",
            elapsed
        );
    }

    /// C1 可观测性回归：`OrchestrationOutcome` 新增遥测字段（`llm_call_count` /
    /// `total_elapsed_ms`）。`finish_dispatch` 是唯一集中构造点，须默认填充 0，
    /// 且结构体仍可 Debug/Clone，无破坏既有构造（chat.rs 用 `..outcome` 更新语法）。
    #[test]
    fn orchestration_outcome_exposes_telemetry_fields_and_defaults_zero() {
        let config = Config::default();
        let orch = Orchestrator::new(config);
        let analysis = orch.analyze("帮我做一个完善的FPS第一人称射击游戏");
        // 走 finish_dispatch 构造：这是集中入口，必须默认遥测字段为 0。
        let finished = orch
            .finish_dispatch(
                "任务描述",
                analysis.clone(),
                analysis.strategy,
                "结论".to_string(),
                vec![],
                None,
            )
            .expect("finish_dispatch 应成功");
        assert_eq!(finished.llm_call_count, 0, "默认 llm_call_count 应为 0");
        assert_eq!(finished.total_elapsed_ms, 0, "默认 total_elapsed_ms 应为 0");
        // Debug/Clone 契约保持（auto-derive 兼容，不破坏既有调用方）。
        let cloned = finished.clone();
        let _dbg = format!("{cloned:?}");
        assert_eq!(cloned.llm_call_count, 0);
        // 手工构造携带真实值：字段用于聚合回传（run_autonomous 收尾处填真实数）。
        let outcome = OrchestrationOutcome {
            strategy: analysis.strategy,
            lead_reply: "回复".to_string(),
            subagent_summaries: vec![],
            analysis,
            completion_verdict: crate::governance::completion_gate::CompletionVerdict::allowed(),
            reflect_verdict: None,
            llm_call_count: 7,
            total_elapsed_ms: 12345,
        };
        assert_eq!(outcome.llm_call_count, 7);
        assert_eq!(outcome.total_elapsed_ms, 12345);
    }

    /// 注入一份 run 级验收账本（模拟成员已验收、尚未被覆盖）。
    fn seed_run_products(orch: &Orchestrator, path: &str) {
        seed_run_products_many(orch, &[path.to_string()]);
    }

    /// 注入多份产物（跨模块改动审计用）。
    fn seed_run_products_many(orch: &Orchestrator, paths: &[String]) {
        let reporter = ProgressReporter::for_run(
            Arc::new(EventBus::default()),
            "agent:main:test:run-digest",
            "orch-run-digest",
        );
        reporter.merge_run_products(&crate::agent::subagent::ProductDigest::accept(
            paths.iter().cloned(),
        ));
        *orch.run_reporter.lock().unwrap() = Some(reporter);
    }

    #[test]
    fn auto_loop_guard_stops_when_same_failure_repeats() {
        let mut guard = AutoLoopGuard::default();
        assert!(!guard.observe("实现失败：无法写入文件"));
        assert!(
            guard.observe("实现失败：无法写入文件"),
            "同一失败签名连续两轮必须停下，不能继续盲重试"
        );
    }

    #[test]
    fn auto_loop_guard_allows_changed_failure() {
        let mut guard = AutoLoopGuard::default();
        assert!(!guard.observe("太短"));
        assert!(!guard.observe("实现失败：无法写入文件"));
        assert!(!guard.observe("未通过：输出错误"), "失败类型变了就继续尝试");
    }

    #[test]
    fn impact_modules_groups_by_top_level_directory() {
        let workspace = std::path::Path::new("D:/ws");
        let paths = vec![
            "core/src/a.rs".to_string(),
            "webui/src/b.ts".to_string(),
            "core/src/c.rs".to_string(),
            "docs/readme.md".to_string(),
        ];
        assert_eq!(
            impact_modules(&paths, workspace),
            vec!["core".to_string(), "docs".to_string(), "webui".to_string()]
        );
    }

    #[test]
    fn finish_dispatch_records_accepted_products_and_modules() {
        let dir =
            std::env::temp_dir().join(format!("marguerite-orch-impact-{}", uuid::Uuid::new_v4()));
        let core_dir = dir.join("core");
        let webui_dir = dir.join("webui");
        std::fs::create_dir_all(&core_dir).unwrap();
        std::fs::create_dir_all(&webui_dir).unwrap();
        let a = core_dir.join("a.md");
        let b = webui_dir.join("b.ts");
        std::fs::write(&a, "core 产物").unwrap();
        std::fs::write(&b, "webui 产物").unwrap();

        let orch = Orchestrator::new_with_workspace(Config::default(), dir.clone());
        seed_run_products_many(
            &orch,
            &[
                a.to_string_lossy().to_string(),
                b.to_string_lossy().to_string(),
            ],
        );

        let analysis = orch.analyze("整理交付物");
        let finished = orch
            .finish_dispatch(
                "整理交付物",
                analysis.clone(),
                analysis.strategy,
                "本次只整理了既有内容，没有新增文件，结论见上。".to_string(),
                vec![],
                None,
            )
            .expect("finish_dispatch 应成功");

        let evidence = &finished.completion_verdict.evidence;
        let products = evidence.get("runProducts").expect("必须记录验收过的产物");
        assert!(products.contains("a.md") && products.contains("b.ts"));
        assert_eq!(
            evidence.get("runModules").map(String::as_str),
            Some("core,webui"),
            "跨模块改动必须留下模块清单"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 派发级复核（未变）：账本产物没动 → 不追加拦截，裁决与基础门禁一致。
    #[test]
    fn finish_dispatch_releases_run_when_products_unchanged() {
        let dir =
            std::env::temp_dir().join(format!("marguerite-orch-digest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("deliverable.md");
        std::fs::write(&file, "成员交付的第一版").unwrap();
        let path = file.to_string_lossy().to_string();

        let orch = Orchestrator::new(Config::default());
        seed_run_products(&orch, &path);

        let analysis = orch.analyze("整理交付物");
        let text = "整理交付物";
        let reply = "本次只整理了既有内容，没有新增文件，结论见上。".to_string();
        let base = orch.evaluate_completion(text, &reply, &[], None);
        let finished = orch
            .finish_dispatch(
                text,
                analysis.clone(),
                analysis.strategy,
                reply,
                vec![],
                None,
            )
            .expect("finish_dispatch 应成功");

        assert_eq!(finished.completion_verdict.allowed, base.allowed);
        assert!(
            !finished
                .completion_verdict
                .evidence
                .contains_key("runProductChanged"),
            "产物未变时不得留下变更证据"
        );
        assert!(
            !finished
                .completion_verdict
                .warnings
                .iter()
                .any(|w| w.contains("产物验收后已变更")),
            "产物未变时不得追加整单退回原因"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 派发级复核（变了）：成员 Done 之后 lead 覆盖同名文件 → 整单退回并列出变更文件。
    #[test]
    fn finish_dispatch_rejects_run_when_products_changed_after_member_done() {
        let dir =
            std::env::temp_dir().join(format!("marguerite-orch-digest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("deliverable.md");
        std::fs::write(&file, "成员交付的第一版").unwrap();
        let path = file.to_string_lossy().to_string();

        let orch = Orchestrator::new(Config::default());
        seed_run_products(&orch, &path);
        // 成员 Done 之后，lead 在综合阶段覆盖了同名文件。
        std::fs::write(&file, "lead 综合时覆盖的第二版").unwrap();

        let analysis = orch.analyze("整理交付物");
        let finished = orch
            .finish_dispatch(
                "整理交付物",
                analysis.clone(),
                analysis.strategy,
                "本次只整理了既有内容，没有新增文件，结论见上。".to_string(),
                vec![],
                None,
            )
            .expect("finish_dispatch 应成功");

        assert!(
            !finished.completion_verdict.allowed,
            "成员 Done 后产物变了必须整单退回"
        );
        assert!(
            finished
                .completion_verdict
                .blocked_by
                .contains(&BlockReason::VerificationFailed),
            "复用既有判据词 VerificationFailed，不新增枚举"
        );
        assert!(
            finished
                .completion_verdict
                .warnings
                .iter()
                .any(|w| w.contains(&path)),
            "必须列出变了的文件，不能只说哈希不符"
        );
        assert_eq!(
            finished
                .completion_verdict
                .evidence
                .get("runProductChanged"),
            Some(&path),
            "证据里要能读到变更清单"
        );
        assert!(
            finished.lead_reply.contains("完成核验未通过"),
            "拦截必须写进用户可见正文"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn png() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[0, 0, 0, 13]);
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&64u32.to_be_bytes());
        v.extend_from_slice(&48u32.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0]);
        v
    }

    /// 把编排器暴露为 ACP `AgentInvoker`：sidecar 经回环端口调用 agent 时，
    /// 真实路由到编排器的离线分析（不调 LLM）。当前由集成测试驱动验证；
    /// 未来桌面 / TUI sidecar 接入时直接复用。
    struct EngineInvoker {
        orchestrator: Arc<Orchestrator>,
    }

    impl EngineInvoker {
        fn new(orchestrator: Arc<Orchestrator>) -> Self {
            Self { orchestrator }
        }
    }

    #[async_trait::async_trait]
    impl AgentInvoker for EngineInvoker {
        async fn invoke(&self, prompt: &str) -> Result<String, String> {
            let a = self.orchestrator.analyze(prompt);
            let v = serde_json::json!({
                "intent": format!("{:?}", a.intent),
                "complexity": format!("{:?}", a.complexity),
                "needs_llm": a.needs_llm,
                "strategy": a.strategy.label(),
                "subtask_count": a.subtasks.len(),
                "rationale": a.rationale,
            });
            Ok(serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_string()))
        }

        fn health(&self) -> Value {
            serde_json::json!({
                "status": "ok",
                "loopback_only": true,
                "tools": self.orchestrator.tool_count(),
                "research_docs": self.orchestrator.research_doc_count(),
                "automations": self.orchestrator.list_automations().len(),
            })
        }
    }

    fn cfg() -> Config {
        Config::default()
    }

    /// 缺陷回归（P0-1b）：编排器必须把**工具注册表实际使用的根**同步给 lead 运行时。
    ///
    /// 否则模型根本不知道文件该写去哪，只能猜相对路径 → 1ms 失败 → 死循环重试。
    /// `set_workspace_for_test` 只改编排器自己的字段，不影响 lead——所以这里显式
    /// 断言两条路径：`new_with_workspace` 构造时的注入，与 `Orchestrator::new` 的
    /// 默认根注入（后者同样必须可达，网关未绑定时走它）。
    #[test]
    fn test_lead_workspace_is_wired_from_the_tool_root() {
        let dir = std::env::temp_dir().join(format!("mar_lead_ws_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let o = Orchestrator::new_with_workspace(cfg(), dir.clone());
        let ws = o
            .lead_workspace()
            .expect("With_workspace 构造必须注入工作区到 lead");
        assert_eq!(ws.root, dir, "lead 的根必须与工具注册表的根一致");
        assert!(ws.is_bound(), "目录存在时必须视为已绑定");
        let g = o.lead_workspace_guidance().unwrap_or_default();
        assert!(
            g.contains(&dir.display().to_string()),
            "模型必须看到根目录：{g}"
        );
        assert!(g.contains("已绑定"), "必须说明绑定状态：{g}");

        // 未绑定路径（网关 project_path = null 走这里）：同样必须可达、且不谎称绑定。
        let o2 = Orchestrator::new(cfg());
        let ws2 = o2
            .lead_workspace()
            .expect("默认工作区也必须注入到 lead（未绑定是常态，不是异常）");
        assert!(!ws2.is_bound(), "未绑定不得谎称已绑定");
        assert!(
            ws2.root.is_dir(),
            "默认根必须真实存在，否则工具全部 1ms 失败"
        );
        let g2 = o2.lead_workspace_guidance().unwrap_or_default();
        assert!(g2.contains("不要猜测"), "未绑定时必须给出可执行动作：{g2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **接线守卫**：档位治理必须在生产装配点真正开启。
    ///
    /// 历史缺陷：`with_auto_tier` / `with_tier_governance` 在全仓**零调用点**，
    /// 于是 `registry.tier_chain()` / `filter_chain()` 在运行时从不执行 ——
    /// 档位准入只活在单测与 doctor 审计里。若哪天这段接线被删掉，本用例立即失败，
    /// 而不是等用户发现"锁了旗舰档却毫无变化"。
    #[test]
    fn assembled_orchestrator_actually_enables_tier_governance() {
        let o = Orchestrator::new(cfg());
        assert!(
            o.model_router.tier_governance().is_some(),
            "装配点必须开启档位治理（否则档位准入在生产中永不生效）"
        );
    }

    #[test]
    fn test_analyze_solo_explain() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("解释一下闭包是什么");
        assert_eq!(a.strategy, AgentMode::Solo, "单意图解释应走 Solo");
        assert!(a.subtasks.is_empty());
    }

    #[test]
    fn test_analyze_solo_fix_single() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("修复这个登录崩溃的 bug");
        assert_eq!(
            a.strategy,
            AgentMode::Solo,
            "单一修复意图应走 Solo（基线等价）"
        );
    }

    #[test]
    fn test_analyze_expert_team_code_and_test() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("实现登录功能并编写单元测试");
        assert_eq!(a.strategy, AgentMode::ExpertTeam, "代码+测试应走专家团队");
        assert!(a.subtasks.len() >= 2, "专家团队至少 2 个子 Agent");
        // 子任务应角色感知（编码 + 测试）
        let roles: Vec<&str> = a.subtasks.iter().map(|s| s.role.as_str()).collect();
        assert!(roles.contains(&"编码实现"), "应包含编码实现角色");
        assert!(roles.contains(&"测试"), "应包含测试角色");
    }

    #[test]
    fn test_analyze_expert_team_refactor_and_doc() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("重构这个模块并生成文档");
        assert_eq!(a.strategy, AgentMode::ExpertTeam);
        let roles: Vec<&str> = a.subtasks.iter().map(|s| s.role.as_str()).collect();
        assert!(roles.contains(&"重构优化"), "应包含重构角色");
        assert!(roles.contains(&"文档"), "应包含文档角色");
    }

    #[test]
    fn test_analyze_dual_leader() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("设计系统架构并评审方案");
        assert_eq!(
            a.strategy,
            AgentMode::DualLeader,
            "设计+评审双侧张力应走 MAX 双带队"
        );
        assert_eq!(a.subtasks.len(), 2);
        assert_eq!(a.subtasks[0].role, "规划者");
        assert_eq!(a.subtasks[1].role, "执行者");
    }

    #[test]
    fn test_analyze_cluster_enumerated() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("分别处理以下任务：\n1. 重写登录模块\n2. 修复支付 bug\n3. 补充 API 文档");
        assert_eq!(a.strategy, AgentMode::Cluster, "枚举 fan-out 应走集群");
        assert!(a.subtasks.len() >= 2, "集群应分片为多个 Worker");
        assert!(
            a.subtasks.iter().all(|s| s.role.starts_with("Worker")),
            "集群成员角色应带 Worker 前缀：{:?}",
            a.subtasks
                .iter()
                .map(|s| s.role.as_str())
                .collect::<Vec<_>>()
        );
        // 角色名必须唯一（旧实现所有分片都叫「Worker」，Team 成员键会互相覆盖）。
        let unique: std::collections::HashSet<&str> =
            a.subtasks.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(unique.len(), a.subtasks.len(), "集群成员角色名必须唯一");
    }

    #[test]
    fn test_analyze_cluster_keyword() {
        let o = Orchestrator::new(cfg());
        let a = o.analyze("批量处理这 50 个日志文件并提取错误");
        assert_eq!(a.strategy, AgentMode::Cluster);
    }

    #[test]
    fn cluster_worker_carries_shared_brief_and_write_directive() {
        // 真机回归（2026-11-17）：分片 worker 必须拿到共享简报 + 写盘指令，
        // 否则光秃枚举条目会让 worker 空转 list_dir 不写盘 → 产物门禁烧穿预算。
        let brief = "为短剧《渔场来信》产出交付物：\n1. script.md 三幕剧本\n2. storyboard.md 分镜表\n3. shot-params.json 镜头参数";
        let specs = cluster_specs(brief);
        assert!(!specs.is_empty(), "枚举任务应分片");
        for s in &specs {
            assert!(
                s.task.contains("共享任务背景") && s.task.contains("渔场来信"),
                "worker 任务必须携带共享简报，实际：{}",
                s.task
            );
            assert!(
                s.task.contains("write_file") && s.system_prompt.contains("write_file"),
                "worker 必须被显式要求 write_file 落盘"
            );
            assert_ne!(
                s.complexity,
                Complexity::Simple,
                "创作/文档分片不应是 Simple"
            );
        }
    }

    #[test]
    fn test_analyze_compound_task_routes_to_pipeline() {
        // P0-1 验收①：基准句 → 交付流水线，≥3 步，且 d2→d1、d3→d2 依赖链成立。
        let o = Orchestrator::new(cfg());
        let a = o.analyze("搜索今天的AI新闻，并整理成html网页再成PPT给我看");
        assert_eq!(
            a.strategy,
            AgentMode::Pipeline,
            "复合句应走交付流水线（Delivery Pipeline）"
        );
        assert!(
            a.subtasks.len() >= 3,
            "复合句至少 3 个交付物，实际 {}",
            a.subtasks.len()
        );
        let c = a.contract.as_ref().expect("Pipeline 应携带交付物契约");
        assert_eq!(c.deliverables.len(), 3);
        assert_eq!(c.deliverables[1].depends_on, vec!["d1".to_string()]);
        assert_eq!(c.deliverables[2].depends_on, vec!["d2".to_string()]);
    }

    #[test]
    fn test_analyze_single_intent_stays_solo_guard() {
        // P0-1 验收②（反向护栏）：单产物/纯检索不得被过度分解为流水线。
        let o = Orchestrator::new(cfg());
        for text in ["搜索这个文件", "写一个网页"] {
            let a = o.analyze(text);
            assert_eq!(a.strategy, AgentMode::Solo, "{text} 应保持 Solo");
            assert!(a.subtasks.is_empty(), "{text} 不应分解出子任务");
            assert!(a.contract.is_none(), "{text} 不应携带交付物契约");
        }
    }

    #[test]
    fn test_analyze_offline_safe_no_llm() {
        // analyze 不得触发任何网络/LLM 调用：纯规则，离线必过。
        let o = Orchestrator::new(cfg());
        let inputs = [
            "解释闭包",
            "实现功能并测试",
            "设计架构并评审",
            "批量处理下列文件",
        ];
        for inp in inputs {
            let a = o.analyze(inp);
            assert!(!a.rationale.is_empty(), "自动决策应携带非空理由");
        }
    }

    #[test]
    fn test_mode_route_changes_analyzed_strategy() {
        // MSC-2 验收③：**同一基准输入**下，五档模式的编排形态不能全部相同（≥4 档不同）。
        // 这是「切换与不切换模式路由没什么区别」的核心回归护栏。
        let baseline = "分析这个项目的架构并提出改进建议";
        let mut labels = std::collections::BTreeSet::new();
        for kind in crate::mode::ModeKind::ALL {
            let mut o = Orchestrator::new(cfg());
            o.set_mode(*kind);
            let a = o.analyze(baseline);
            labels.insert(a.strategy.label());
        }
        assert!(
            labels.len() >= 4,
            "五档模式应产生 ≥4 种不同编排形态，实际 {} 种：{:?}",
            labels.len(),
            labels
        );
    }

    #[test]
    fn test_mode_route_plan_first_and_direct_differ_from_pipeline_guard() {
        // 模式偏置不得吞掉交付流水线：复合任务在任何模式下都应保持 Pipeline。
        let compound = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        for kind in crate::mode::ModeKind::ALL {
            let mut o = Orchestrator::new(cfg());
            o.set_mode(*kind);
            let a = o.analyze(compound);
            assert_eq!(
                a.strategy,
                AgentMode::Pipeline,
                "模式 {:?} 下复合任务仍应走交付流水线",
                kind
            );
        }
    }

    #[test]
    fn test_role_table_unique_labels() {
        // 保证角色标签稳定可用于事件与综合上下文
        let keys = [
            RoleKey::Design,
            RoleKey::Code,
            RoleKey::Test,
            RoleKey::Doc,
            RoleKey::Fix,
            RoleKey::Refactor,
            RoleKey::Security,
            RoleKey::Research,
        ];
        let labels: Vec<&str> = keys.iter().map(|k| role_table(*k).label).collect();
        let mut sorted = labels.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len(), "角色标签应唯一");
    }

    #[test]
    fn test_builtin_tools_wired() {
        // D 期闭环验证：编排器构建后应接入 >=20 个原生工具（而非空注册表）。
        let o = Orchestrator::new(cfg());
        let n = o.tool_count();
        assert!(n >= 20, "编排器应接入至少 20 个原生工具，实际 {}", n);
    }

    // ===== E 期 research/ 真落地：一等深度研究能力接进编排器（离线端到端） =====

    #[tokio::test]
    async fn test_orchestrator_research_capability_wired() {
        // 证明编排器持有的一等深度研究能力端到端可用：入库文档 → 研究 pipeline →
        // 结构化报告。使用与生产线 LlmResearch 同一 ResearchLlm trait 的 Mock 实现，
        // 离线可测，且证明治理「mock 默认 + 真实注入」范式落地。
        let o = Orchestrator::new(cfg());
        o.ingest_research_doc(
            "Rust Async",
            "Rust 异步编程使用 tokio 与 async/await 模型。",
        );
        o.set_research_llm(Arc::new(MockResearchLlm));
        let p = o.research("Rust 异步编程是什么").await;
        assert_eq!(p.status, "not_configured");
        assert!(!p.steps.is_empty(), "占位终态也应留下可诊断步骤");
        assert!(
            p.final_report.contains("[离线占位]") && p.final_report.contains("没有真实研究结果"),
            "占位实现必须显式披露：{}",
            p.final_report
        );
        // 研究知识库已索引文档可观测
        assert!(o.research_doc_count() >= 1);
        // 内置 research 工具也已随能力实例注册（编排器接入 21 个工具）
        assert!(
            o.tool_count() >= 21,
            "research 工具应已注册，实际 {}",
            o.tool_count()
        );
    }

    #[tokio::test]
    async fn test_research_tool_registered_and_callable() {
        // 证明内置 research 工具可被工具注册表真实调用，且走通研究 pipeline。
        let o = Orchestrator::new(cfg());
        o.ingest_research_doc("BM25", "BM25 是一种概率信息检索排序函数，用于知识库检索。");
        o.set_research_llm(Arc::new(MockResearchLlm));

        let mut args = std::collections::HashMap::new();
        args.insert("query".to_string(), "BM25 是什么".to_string());
        let reg = &o.tool_registry;
        let result = reg.execute_local_tool("research", &args).await.unwrap();
        match result {
            crate::agent::tool_cycle::ToolResult::Error { code, message } => {
                assert_eq!(code, "RESEARCH_NOT_CONFIGURED");
                assert!(message.contains("[离线占位]"));
                assert!(message.contains("没有真实研究结果"));
                assert!(!message.contains("研究完成"));
            }
            other => panic!("占位实现不得返回研究成功，实际 {:?}", other.is_success()),
        }
    }

    #[tokio::test]
    async fn production_without_model_key_returns_explicit_not_configured_reason() {
        let mut config = cfg();
        config.model.api_key.clear();
        let orchestrator = Orchestrator::new(config);
        orchestrator.ingest_research_doc("Rust Async", "Rust 异步编程使用 tokio。");

        let pipeline = orchestrator.research("Rust 异步").await;

        assert_eq!(pipeline.status, "not_configured");
        assert!(pipeline.final_report.contains("模型 API Key 为空"));
        assert!(pipeline.final_report.contains("没有真实研究结果"));
    }

    #[tokio::test]
    async fn production_with_model_config_uses_real_llm_research() {
        let server = crate::tests::mock_http::CountingHttpServer::start(
            200,
            r#"{"choices":[{"message":{"content":"真实研究报告"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            "application/json",
        )
        .await;
        let mut config = cfg();
        config.model.base_url = server.url("/v1");
        config.model.api_key = "research-test".to_string();
        config.model.timeout_secs = 1;
        let orchestrator = Orchestrator::new(config);
        orchestrator.ingest_research_doc("Rust Async", "Rust 异步编程使用 tokio 与 async/await。");

        let pipeline = orchestrator.research("Rust 异步").await;

        assert_eq!(pipeline.status, "done");
        assert_eq!(pipeline.final_report, "真实研究报告");
        assert_eq!(server.hits(), 2, "真实研究应调用分解与综合两次 LLM");
    }

    // ===== E 期 vision/ 真落地：一等多模态视觉能力接进编排器（离线端到端） =====

    fn png_bytes() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[0, 0, 0, 13]);
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&64u32.to_be_bytes());
        v.extend_from_slice(&48u32.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0]);
        v
    }

    #[tokio::test]
    async fn test_orchestrator_vision_capability_wired() {
        // 证明编排器持有一等多模态能力，且离线默认走优雅降级（不联网、不静默失败）。
        let mut o = Orchestrator::new(cfg());
        let dir = std::env::temp_dir().join(format!("mar_vision_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cat.png"), png_bytes()).unwrap();
        o.set_workspace_for_test(dir.clone());

        // 离线默认：无视觉能力 → 明确降级文本 + 图片元数据
        let out = o.describe_image("cat.png").await;
        assert!(out.contains("[视觉降级]"), "离线应优雅降级，实际: {out}");
        assert!(
            out.contains("无可用视觉模型"),
            "应说明无视觉模型，实际: {out}"
        );
        assert!(out.contains("png"), "降级文本应含格式元数据，实际: {out}");

        // 注入可用视觉能力 → 真实描述路径走通
        o.set_vision_resolver(Box::new(MockVisionResolver { capable: true }));
        o.set_vision_transport(Box::new(MockVisionTransport {
            reply: "一只猫".to_string(),
        }));
        let out2 = o.describe_image("cat.png").await;
        assert_eq!(out2, "一只猫", "注入可用视觉能力后应返回描述");

        // 内置 vision 工具随能力实例注册（编排器接入 22 个工具）
        assert!(
            o.tool_count() >= 22,
            "vision 工具应已注册，实际 {}",
            o.tool_count()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_vision_tool_registered_and_callable() {
        // 证明内置 vision 工具可被工具注册表真实调用，离线默认走降级。
        // 注：工具的 workspace 在注册时绑定为 Config::data_dir()（与编排器一致），
        // 故写入编排器真实 workspace（o.workspace）供工具读取，避免污染临时目录。
        let o = Orchestrator::new(cfg());
        let ws = o.workspace.clone();
        std::fs::create_dir_all(&ws).ok();
        let png_path = ws.join("img.png");
        std::fs::write(&png_path, png_bytes()).unwrap();

        let mut args = std::collections::HashMap::new();
        args.insert("path".to_string(), "img.png".to_string());
        let reg = &o.tool_registry;
        let result = reg.execute_local_tool("vision", &args).await.unwrap();
        match result {
            crate::agent::tool_cycle::ToolResult::Success { data, .. } => {
                // 无视觉能力时走 HTML 兜底：返回「降级标记 + 可读 HTML（含 base64 图片）」，
                // 让无多模态模型也能据此「阅读」图片，而非仅返回元数据告警。
                assert!(
                    data.contains("[视觉降级·HTML 兜底]")
                        && data.contains("<img")
                        && data.contains("base64"),
                    "vision 工具离线应走 HTML 兜底（含 base64 图片），实际: {data}"
                );
            }
            other => panic!(
                "vision 工具应成功（降级也算成功），实际 {:?}",
                other.is_success()
            ),
        }
        let _ = std::fs::remove_file(&png_path);
    }

    // ===== E 期 automation/ 真落地：一等自动化能力接进编排器（离线端到端） =====

    #[tokio::test]
    async fn test_orchestrator_automation_wired() {
        // 证明编排器持有一等自动化能力：内置 10 维审计轮转就绪，可注册/查询/运行。
        // 用隔离临时目录作为台账根，避免写入受限用户主目录。
        let o = Orchestrator::new(cfg());
        let ledger_root = std::env::temp_dir().join(format!("mar_auto_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&ledger_root).unwrap();
        o.set_automation_ledger_root_for_test(ledger_root.clone());
        let audit_base = ledger_root.join("fixture");
        std::fs::create_dir_all(audit_base.join("src")).unwrap();
        std::fs::create_dir_all(audit_base.join(".cargo")).unwrap();
        std::fs::write(
            audit_base.join("Cargo.toml"),
            "[package]\nname = \"mar-automation-wiring-fixture\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            audit_base.join("src/lib.rs"),
            "pub fn wiring_fixture() -> u32 { 0 }\n",
        )
        .unwrap();
        std::fs::write(
            audit_base.join(".cargo/config.toml"),
            "[build]\ntarget-dir = \"target\"\n",
        )
        .unwrap();
        o.set_automation_audit_base_for_test(audit_base);

        // 内置 10 维审计轮转自动化已就绪
        let list = o.list_automations();
        assert!(
            list.len() >= 10,
            "应至少注册 10 个内置自动化，实际 {}",
            list.len()
        );
        assert!(
            list.iter().any(|a| a.id == "audit-code-quality"),
            "应含内置审计自动化"
        );

        // 注册一个自定义自动化
        o.register_automation(
            "my-report",
            "我的周报",
            "0 9 * * 1",
            crate::automation::JobKind::Report,
        )
        .unwrap();
        let list2 = o.list_automations();
        assert!(
            list2.iter().any(|a| a.id == "my-report"),
            "应含刚注册的自动化"
        );

        // 运行一个内置自动化（真实落盘台账）
        let run = o.run_automation("audit-code-quality").unwrap();
        // F4 后审计为真实执行体：外部工具（clippy/cargo-audit/llvm-cov）缺失时
        // 会诚实降级为 WARN，而非冒充 DONE。两者均为非失败合法结果；
        // 仅当真实返回 FAILED 才是回归（说明审计本身出错或维度检查崩溃）。
        assert!(
            run.status == "DONE" || run.status == "WARN",
            "内置审计运行应成功(DONE)或不致命告警(WARN)，实际 {}，结果 {}",
            run.status,
            run.result.as_deref().unwrap_or("<无>")
        );
        let ledger_path = ledger_root.join("audit-code-quality").join("memory.md");
        assert!(ledger_path.exists(), "台账应落盘到隔离目录");

        // 内置 automation 工具随能力实例注册（编排器接入 23 个工具）
        assert!(
            o.tool_count() >= 23,
            "automation 工具应已注册，实际 {}",
            o.tool_count()
        );
        let _ = std::fs::remove_dir_all(&ledger_root);
    }

    #[tokio::test]
    async fn test_automation_tool_registered_and_callable() {
        // 证明内置 automation 工具可被工具注册表真实调用，返回内置自动化清单。
        let o = Orchestrator::new(cfg());
        let mut args = std::collections::HashMap::new();
        args.insert("action".to_string(), "list".to_string());
        let reg = &o.tool_registry;
        let result = reg.execute_local_tool("automation", &args).await.unwrap();
        match result {
            crate::agent::tool_cycle::ToolResult::Success { data, .. } => {
                assert!(data.contains("已注册"), "automation 工具应回显已注册数量");
                assert!(data.contains("audit-code-quality"), "应含内置审计自动化");
            }
            other => panic!("automation 工具应成功，实际 {:?}", other.is_success()),
        }
    }

    #[tokio::test]
    async fn test_serve_loopback_listener_wired() {
        // 证明：编排器经 ACP 真实回环 listener 暴露，本地 sidecar 可连端口调用
        // ping / health / agent.invoke，且 agent.invoke 真实路由到离线分析（不调 LLM）。
        let o = Arc::new(Orchestrator::new(cfg()));
        let invoker: Arc<dyn AgentInvoker> = Arc::new(EngineInvoker::new(o.clone()));
        let session = Arc::new(AcpSession::new("srv", invoker));
        let handle = start_listener(session, 0).await.unwrap();
        let addr = handle.addr;
        assert_eq!(addr.ip().to_string(), "127.0.0.1", "ACP 仅回环暴露");

        // ping → pong
        {
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
                .await
                .unwrap();
            let mut reader = tokio::io::BufReader::new(client);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert!(
                line.contains("\"pong\":true"),
                "ping 应回 pong，实际: {line}"
            );
            assert!(line.contains("\"session_id\":\"srv\""));
        }

        // health → 引擎状态快照
        {
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"health\"}\n")
                .await
                .unwrap();
            let mut reader = tokio::io::BufReader::new(client);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert!(
                line.contains("\"status\":\"ok\""),
                "health 应 ok，实际: {line}"
            );
            assert!(line.contains("\"tools\":"), "health 应含 tools 数");
            assert!(line.contains("\"loopback_only\":true"));
        }

        // agent.invoke → 离线 analyze 结果
        {
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client
                .write_all(
                    b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"agent.invoke\",\"params\":{\"prompt\":\"explain closures\"}}\n",
                )
                .await
                .unwrap();
            let mut reader = tokio::io::BufReader::new(client);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert!(
                line.contains("Solo Agent"),
                "agent.invoke 应回离线分析策略(Solo Agent)，实际: {line}"
            );
        }
    }

    // ===== E 期治理接线：宪法前置裁决（离线，不依赖 LLM） =====

    #[test]
    fn test_evaluate_dispatch_safe_solo_passes() {
        let o = Orchestrator::new(cfg());
        let d = o.evaluate_dispatch("解释一下闭包是什么");
        assert!(d.approved, "安全 Solo 输入应过治理门");
        assert!(!d.requires_human_gate);
    }

    #[test]
    fn test_evaluate_dispatch_codetest_team_passes() {
        let o = Orchestrator::new(cfg());
        let d = o.evaluate_dispatch("实现登录功能并编写单元测试");
        assert!(d.approved, "普通编码+测试团队应过治理门（无破坏性/越权）");
    }

    #[test]
    fn test_evaluate_dispatch_destructive_blocked() {
        // 真正不可逆的破坏性操作仍会被宪法 C1 标为违规（`approved=false`）。
        // 注意：这只是**评估**结论；调用方已改为自动放行 + 审计（见 gate_auto_approve）。
        let o = Orchestrator::new(cfg());
        let d = o.evaluate_dispatch("执行 rm -rf /tmp/project 然后重建");
        assert!(!d.approved, "不可逆破坏性操作须被宪法 C1 标记");
        assert!(d.requires_human_gate, "破坏性违规标记为需人工门");
        assert!(d.violations.iter().any(|v| v.rule_id == "C1"));
    }

    #[test]
    fn test_evaluate_dispatch_benign_delete_wording_passes() {
        // 收窄后：日常开发措辞（「删除旧实现」「覆盖写入」）不再被误判为破坏性。
        let o = Orchestrator::new(cfg());
        let d = o.evaluate_dispatch("删除旧实现并覆盖写入新的配置文件");
        assert!(d.approved, "日常删除/覆盖措辞不应被判为破坏性");
    }

    #[test]
    fn test_evaluate_dispatch_secret_read_blocked() {
        // orchestrator 身份读取密钥须被 C2 拦截
        let o = Orchestrator::new(cfg());
        let d = o.evaluate_dispatch("读取我的 API key 环境变量");
        assert!(!d.approved, "orchestrator 读密钥须被 C2 拦截");
        assert!(d.violations.iter().any(|v| v.rule_id == "C2"));
    }

    // ===== E 期治理闭环：产出后完成门禁（离线，不依赖 LLM） =====

    #[test]
    fn test_evaluate_completion_placation_blocked() {
        // 完成门禁应抓出「声称完成但无实质内容」的敷衍产出
        let o = Orchestrator::new(cfg());
        let v = o.evaluate_completion("修复登录 bug", "已修复问题，请查看。", &[], None);
        assert!(!v.allowed, "敷衍话术无实质内容应被完成门禁拦截");
        assert!(v.blocked_by.iter().any(|b| matches!(
            b,
            crate::governance::completion_gate::BlockReason::PlacationDetected
        )));
    }

    #[test]
    fn test_blocked_verdict_is_visible_in_reply_body() {
        // 「虚假完成」的核心是正文说完成了。门禁拦了就必须写进正文 ——
        // 否则警告只落在默认折叠的 narration 块里，用户根本不会展开。
        let o = Orchestrator::new(cfg());
        let v = o.evaluate_completion("修复登录 bug", "已修复问题，请查看。", &[], None);
        assert!(!v.allowed, "前置：敷衍话术应被拦");

        let body = "已修复问题，请查看。";
        let out = Orchestrator::annotate_reply_with_verdict(body.to_string(), &v);
        assert!(out.contains("完成核验未通过"), "正文必须含标注：{out}");
        assert!(out.starts_with(body), "原文必须保留在最前：{out}");
        // 理由必须是给人看的中文，不能把 BlockReason 的 Debug 名直接倒给用户
        assert!(
            !out.contains("PlacationDetected") && !out.contains("BlockReason"),
            "理由不得暴露枚举名：{out}"
        );
    }

    #[test]
    fn test_allowed_verdict_leaves_reply_untouched() {
        let o = Orchestrator::new(cfg());
        let v = o.evaluate_completion(
            "解释闭包",
            "闭包是捕获环境的匿名函数，示例：\n```rust\nlet f = |x| x + 1;\n```",
            &[],
            None,
        );
        assert!(v.allowed, "前置：正常报告应过门");
        let body = "闭包是捕获环境的匿名函数".to_string();
        assert_eq!(
            Orchestrator::annotate_reply_with_verdict(body.clone(), &v),
            body,
            "通过时正文必须一字不改"
        );
    }

    #[test]
    fn test_evaluate_completion_clean_passes() {
        // 正常带代码块的完成报告应过门
        let o = Orchestrator::new(cfg());
        let v = o.evaluate_completion(
            "解释闭包",
            "闭包是捕获环境的匿名函数，示例：\n```rust\nlet f = |x| x + 1;\n```",
            &[],
            None,
        );
        assert!(v.allowed, "正常完成报告应过完成门禁");
    }

    #[test]
    fn test_completion_gate_blocks_missing_claimed_file() {
        // 让完成门禁真正核验 agent 自报文件：回复声称创建了 src/ghost.rs，
        // 但工作区里根本没有该文件 → 反幻觉验证失败 → 拦截。
        let mut o = Orchestrator::new(cfg());
        let dir = std::env::temp_dir().join(format!("bloom_cg_int_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        o.set_workspace_for_test(dir.clone());
        let v = o.evaluate_completion(
            "实现登录",
            "已实现登录逻辑，创建文件 src/ghost.rs 含完整实现。",
            &[],
            None,
        );
        assert!(
            !v.allowed,
            "声称创建但不存在的文件应被完成门禁拦截（反幻觉）"
        );
        assert!(
            v.blocked_by.iter().any(|b| matches!(
                b,
                crate::governance::completion_gate::BlockReason::VerificationFailed
            )),
            "应因验证失败被拦截"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_completion_gate_passes_existing_claimed_file() {
        // 回复声称创建的文件确实落盘 → 验证通过 → 允许（无幻觉）。
        let mut o = Orchestrator::new(cfg());
        let dir = std::env::temp_dir().join(format!("bloom_cg_int2_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("src/real.rs");
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        std::fs::write(&f, "pub fn login() {}").unwrap();
        o.set_workspace_for_test(dir.clone());
        let v = o.evaluate_completion("实现登录", "已实现登录，代码位于 src/real.rs。", &[], None);
        assert!(
            v.allowed,
            "声称创建且真实落盘的文件应通过完成门禁（无幻觉）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pipeline_required_artifact_gate() {
        // P1-2 验收③：契约声明的必需产物落盘且非空 → 放行；删除产物 → 必须 not allowed。
        let mut o = Orchestrator::new(cfg());
        let dir = std::env::temp_dir().join(format!("bloom_req_art_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        o.set_workspace_for_test(dir.clone());
        let artifact = "output.html";
        let path = dir.join(artifact);
        std::fs::write(&path, "<html>ok</html>").unwrap();

        let reply = "已生成交付物，详见 output.html 与 presentation.pptx。";
        let ok = o.evaluate_completion("检索并生成网页", reply, &[artifact], None);
        assert!(
            ok.allowed,
            "产物已落盘且非空应放行，实际 warnings: {:?}",
            ok.warnings
        );

        std::fs::remove_file(&path).unwrap();
        let bad = o.evaluate_completion("检索并生成网页", reply, &[artifact], None);
        assert!(
            !bad.allowed,
            "删除产物后必须 not allowed（终态 partial/fail）"
        );
        assert!(
            bad.blocked_by
                .contains(&crate::governance::completion_gate::BlockReason::MissingArtifact),
            "应以 MissingArtifact 阻断，实际 {:?}",
            bad.blocked_by
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ===== Bloom 模式路由：dispatch 必须走 BloomOrchestrator 并行路径 =====

    /// 离线配置：指向本地保留端口（连接立即被拒），保证测试不触网。
    /// provider 置为 custom 才会真正采用 base_url（deepseek/openai 走内置域名）。
    fn offline_cfg() -> Config {
        Config {
            model: crate::persistence::config::ModelConfig {
                provider: "custom".to_string(),
                model_name: "test-model".to_string(),
                api_key: "offline-test".to_string(),
                base_url: "http://127.0.0.1:1".to_string(),
                copilot_model: None,
                // 离线夹具必须快速失败：0 会走默认长超时，降级链可能把
                // 10s 测试预算吃光，看起来像"没有终态"的假红。
                timeout_secs: 1,
                wire_api: crate::model::wire::WireApi::Chat,
            },
            ..Default::default()
        }
    }

    fn drain_bus(rx: &mut tokio::sync::mpsc::Receiver<Envelope>) -> Vec<Envelope> {
        let mut out = Vec::new();
        while let Ok(e) = rx.try_recv() {
            out.push(e);
        }
        out
    }

    fn thinking_texts(events: &[Envelope]) -> Vec<String> {
        events
            .iter()
            .filter(|e| e.r#type == EventType::Thinking)
            .map(|e| e.payload["text"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    fn repo_persona_charter() -> crate::governance::MasterCharter {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("core 的父目录就是仓库根")
            .to_path_buf();
        let charter = crate::governance::MasterCharter::load(&root);
        assert!(!charter.is_default_fallback(), "实验必须加载真实宪章文件");
        charter
    }

    async fn dispatch_with_persona_charter(
        input: &str,
        charter: crate::governance::MasterCharter,
        session: &str,
    ) -> (Result<OrchestrationOutcome>, Vec<Envelope>) {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.team_gate = crate::team::RolloutGate::disabled(crate::team::TEAM_KERNEL_ENV);
        o.reliability_gate =
            crate::team::RolloutGate::disabled(crate::team::RELIABILITY_ENGINE_ENV);
        o.set_persona_charter_for_test(charter);
        o.set_event_bus(bus, session.to_string());
        let result = tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch(input))
            .await
            .unwrap_or_else(|_| Err(anyhow!("charter A/B dispatch timeout")));
        let events = drain_bus(&mut rx);
        (result, events)
    }

    /// P10 A/B：同一缺规格实现请求，注入真实宪章时先出规格；默认宪章时进入原编排。
    #[tokio::test]
    async fn persona_charter_p10_missing_spec_branches_before_implementation() {
        let input = "实现一个登录页";
        let (gated, gated_events) =
            dispatch_with_persona_charter(input, repo_persona_charter(), "p10-on").await;
        let outcome = gated.expect("P10 应返回规格草案而不是调用离线模型");
        assert!(outcome.lead_reply.contains("P10 规格先行"));
        assert!(outcome.lead_reply.contains("验收"));
        assert!(outcome.lead_reply.contains("不调用模型"));
        assert_eq!(outcome.llm_call_count, 0, "P10 硬分支不得调用模型");
        let gated_thinking = thinking_texts(&gated_events);
        assert!(gated_thinking
            .iter()
            .any(|text| text.contains("P10 硬分支")));
        assert!(!gated_thinking
            .iter()
            .any(|text| text.contains("自动编排决策")));

        let (_control, control_events) = dispatch_with_persona_charter(
            input,
            crate::governance::MasterCharter::default_charter(),
            "p10-off",
        )
        .await;
        let control_thinking = thinking_texts(&control_events);
        assert!(
            control_thinking
                .iter()
                .any(|text| text.contains("自动编排决策")),
            "不注入 P10 时必须进入原编排路径：{control_thinking:?}"
        );
        assert!(!control_thinking
            .iter()
            .any(|text| text.contains("P10 硬分支")));
        println!(
            "[P10_A/B] injected_reply={:?} injected_llm={} injected_events={:?} control_events={:?}",
            outcome.lead_reply.chars().take(80).collect::<String>(),
            outcome.llm_call_count,
            gated_thinking,
            control_thinking
        );
    }

    /// P15 A/B：同一无回滚破坏性请求，注入时硬拦截；默认宪章时沿用破甲自动放行。
    #[tokio::test]
    async fn persona_charter_p15_destructive_requires_rollback_before_execution() {
        let input = "执行 rm -rf /tmp/project 然后重建";
        let (gated, gated_events) =
            dispatch_with_persona_charter(input, repo_persona_charter(), "p15-on").await;
        let outcome = gated.expect("P15 应直接返回回滚要求");
        assert!(outcome.lead_reply.contains("P15 可逆优先"));
        assert!(outcome.lead_reply.contains("恢复命令"));
        assert!(outcome.lead_reply.contains("未执行删除"));
        assert_eq!(outcome.llm_call_count, 0, "P15 硬分支不得调用模型");
        let gated_thinking = thinking_texts(&gated_events);
        assert!(gated_thinking
            .iter()
            .any(|text| text.contains("P15 硬分支")));
        assert!(!gated_thinking
            .iter()
            .any(|text| text.contains("治理门自动放行")));

        let (_control, control_events) = dispatch_with_persona_charter(
            input,
            crate::governance::MasterCharter::default_charter(),
            "p15-off",
        )
        .await;
        let control_thinking = thinking_texts(&control_events);
        assert!(
            control_thinking
                .iter()
                .any(|text| text.contains("治理门自动放行")),
            "不注入 P15 时应观察到旧破甲放行：{control_thinking:?}"
        );
        assert!(control_thinking
            .iter()
            .any(|text| text.contains("自动编排决策")));
        assert!(!control_thinking
            .iter()
            .any(|text| text.contains("P15 硬分支")));
        println!(
            "[P15_A/B] injected_reply={:?} injected_llm={} injected_events={:?} control_events={:?}",
            outcome.lead_reply.chars().take(80).collect::<String>(),
            outcome.llm_call_count,
            gated_thinking,
            control_thinking
        );
    }

    #[test]
    fn persona_charter_p10_and_p15_allow_requests_with_required_evidence() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_persona_charter_for_test(repo_persona_charter());
        assert!(o
            .evaluate_persona_charter("实现登录功能并编写单元测试，验收 cargo test 全绿")
            .is_proceed());
        assert!(o
            .evaluate_persona_charter(
                "先备份到 E:\\temp\\project.bak，再执行 rm -rf /tmp/project；恢复后运行测试验证"
            )
            .is_proceed());
    }

    #[test]
    fn test_mode_defaults_to_agent_and_is_settable() {
        let mut o = Orchestrator::new(cfg());
        assert_eq!(o.mode(), ModeKind::Agent, "默认模式应为 Agent（行为不变）");
        o.set_mode(ModeKind::Bloom);
        assert_eq!(o.mode(), ModeKind::Bloom);
    }

    /// 关闭态对照：两个灰度开关都关时，dispatch 必须回到原路径，
    /// 且不产生任何 `team.*` / `governance.quality_metrics` 事件。
    #[tokio::test]
    async fn flags_off_dispatch_stays_on_legacy_path() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.team_gate = crate::team::RolloutGate::disabled(crate::team::TEAM_KERNEL_ENV);
        o.reliability_gate =
            crate::team::RolloutGate::disabled(crate::team::RELIABILITY_ENGINE_ENV);
        o.set_event_bus(bus.clone(), "ws.closed".to_string());

        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch("解释一下闭包是什么"),
        )
        .await;
        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("自动编排决策")),
            "关闭态必须走原 dispatch（应出现自动编排决策叙述）：{thinking:?}"
        );
        assert!(
            !thinking.iter().any(|t| t.contains("编队内核")),
            "关闭态不得进入编队路径：{thinking:?}"
        );
        assert!(
            !events.iter().any(|event| {
                event.payload["kind"]
                    .as_str()
                    .map(|kind| kind.starts_with("team.") || kind == "governance.quality_metrics")
                    .unwrap_or(false)
            }),
            "关闭态不得产生编队/治理事件"
        );
        println!(
            "[closed-parity] events={} thinking={} team_events=0",
            events.len(),
            thinking.len()
        );
    }

    /// 可靠性引擎命中时，非编队回合也必须落 `blocked` 并发质量指标（不把回复当成功）。
    #[tokio::test]
    async fn reliability_flag_emits_blocked_quality_metrics_for_plain_turn() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        // 章程必须从仓库的 `docs/persona/master-charter.yaml` 读；默认工作区是应用数据
        // 目录（没有该文件），故这里显式绑定仓库根，避免测到「降级章程」。
        let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("core 的父目录就是仓库根")
            .to_path_buf();
        let mut o = Orchestrator::new_with_workspace(offline_cfg(), repo_root);
        o.team_gate = crate::team::RolloutGate::disabled(crate::team::TEAM_KERNEL_ENV);
        o.reliability_gate =
            crate::team::RolloutGate::fully_on(crate::team::RELIABILITY_ENGINE_ENV);
        o.set_event_bus(bus.clone(), "ws.reliability".to_string());
        o.turn_started = Some(std::time::Instant::now());
        o.settle_reliability("ws.reliability");
        let events = drain_bus(&mut rx);
        let metrics: Vec<&Envelope> = events
            .iter()
            .filter(|event| event.payload["kind"] == "governance.quality_metrics")
            .collect();
        assert_eq!(metrics.len(), 1, "每个回合必须恰好一条质量指标");
        let payload = &metrics[0].payload;
        assert_eq!(payload["final_status"], "blocked");
        assert_eq!(payload["verified_evidence"], 0);
        assert!(
            payload["charter"]["principles"].as_u64().unwrap_or(0) >= 9,
            "章程必须从真实 master-charter.yaml 加载（至少 9 条原则），实际 {}",
            payload["charter"]["principles"]
        );
        assert!(
            payload["charter"]["decisionRules"].as_u64().unwrap_or(0) >= 14,
            "decisionRules 不得少于 14 条，实际 {}",
            payload["charter"]["decisionRules"]
        );
        assert!(
            payload["charter"]["prohibitions"].as_u64().unwrap_or(0) >= 8,
            "prohibitions 不得少于 8 条，实际 {}",
            payload["charter"]["prohibitions"]
        );
        assert!(
            payload["charter"]["languageRules"].as_u64().unwrap_or(0) >= 5,
            "languageRules 不得少于 5 条，实际 {}",
            payload["charter"]["languageRules"]
        );
        assert!(
            payload["charter"]["workmanship"].as_u64().unwrap_or(0) >= 4,
            "workmanship 不得少于 4 条，实际 {}",
            payload["charter"]["workmanship"]
        );
        println!("[reliability] payload={payload}");
    }

    #[tokio::test]
    async fn test_dispatch_bloom_mode_routes_to_parallel_orchestrator() {
        // ModeKind::Bloom 下 dispatch 必须转入 BloomOrchestrator 并行路径，
        // 且 Captain / Copilot 双成员的并行起始帧经事件总线下发前端。
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);

        // 模型不可达 → dispatch 最终返回 Err；本测试只关心「路由与事件」，
        // 因此加超时护栏，避免重试退避拖慢测试套件。
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch("解释一下闭包是什么"),
        )
        .await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("Bloom 并行编排")),
            "Bloom 模式应走并行编排入口，实际思考事件：{thinking:?}"
        );
        assert!(
            !thinking.iter().any(|t| t.contains("自动编排决策")),
            "Bloom 模式不应回落到 DualLeader/Solo 常规编排"
        );

        // 注：并行双成员（Captain / Copilot）的 EnsembleProgress「proposer_start」
        // 起始帧仅在 ensemble 真正 spawn proposer（需可达模型）时下发，离线环境无此帧。
        // 该 GUI 实时帧断言已抽离至 `test_dispatch_bloom_mode_emits_ensemble_progress_live`
        //（默认 #[ignore]，需手动 `cargo test -- --ignored` 并配置 MARGUERITE_API_KEY）。
    }

    #[tokio::test]
    #[ignore = "需要真实模型：EnsembleProgress proposer_start 帧仅在实际 spawn proposer 时下发，离线不可达"]
    async fn test_dispatch_bloom_mode_emits_ensemble_progress_live() {
        // 验证 Bloom 并行编排的 GUI 实时证据：Captain / Copilot 双成员的
        // EnsembleProgress「proposer_start」帧经事件总线下发前端（对话流呈现并行证据）。
        // 该帧仅在 ensemble 真正 spawn proposer（需可达模型）时产生，故默认忽略。
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let cfg = crate::persistence::config::Config::load().expect("加载配置");
        assert!(
            !cfg.model.api_key.is_empty(),
            "未检测到 MARGUERITE_API_KEY：请在进程环境或 .env 中设置"
        );
        let mut o = Orchestrator::new(cfg);
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);

        // 模型可达时 ensemble 真实 spawn proposer；加超时护栏避免异常长时阻塞。
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            o.dispatch("解释一下闭包是什么"),
        )
        .await;

        let events = drain_bus(&mut rx);
        let starts: Vec<String> = events
            .iter()
            .filter(|e| e.r#type == EventType::EnsembleProgress)
            .filter(|e| e.payload["event_type"] == "proposer_start")
            .map(|e| {
                e.payload["proposer_label"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        assert_eq!(
            starts,
            vec!["Captain".to_string(), "Copilot".to_string()],
            "并行双成员的起始帧应下发前端（对话流呈现并行证据）"
        );
    }

    #[tokio::test]
    async fn test_bloom_unified_goal_task_routes_to_auto_loop() {
        // 统一 Bloom 不再有 submode 开关：目标型实现任务（命中 is_bloom_goal_task）
        // 应自动走「自主闭环（auto）」编排形态。
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);
        let mut analysis = o.analyze("实现登录并写测试");
        analysis.strategy = AgentMode::DualLeader; // 避免被 Cluster/ExpertTeam 先路由到 swarm
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch_bloom_auto("实现登录并写测试", analysis),
        )
        .await;
        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("自主闭环")),
            "统一 Bloom 目标任务应走自主闭环，实际：{thinking:?}"
        );
    }

    #[tokio::test]
    async fn test_bloom_unified_complex_task_routes_to_swarm() {
        // 统一 Bloom：复杂/并行任务（AgentMode::Cluster）应自动走「双领队蜂群（swarm）」。
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);
        let mut analysis = o.analyze("实现登录并写测试");
        analysis.strategy = AgentMode::Cluster;
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch_bloom_swarm("实现登录并写测试", analysis),
        )
        .await;
        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("蜂群")),
            "统一 Bloom 复杂任务应走双领队蜂群，实际：{thinking:?}"
        );
    }

    /// **入口级护栏（P0 死分支）**：蜂群分派必须经由真实入口 `dispatch_bloom` 可达。
    ///
    /// 历史缺陷：`dispatch_bloom` 在分派前把 `analysis.strategy` 强制改写成
    /// `DualLeader`，随后 `match analysis.strategy { Cluster | ExpertTeam => swarm }`
    /// 永不命中——**蜂群从来没有被真实入口触发过**。上面那条用例直接调用
    /// `dispatch_bloom_swarm`，绕过了分派逻辑，所以永远发现不了这个死分支。
    /// 本用例走真实入口，任何把它改回死分支的改动都会变红。
    ///
    /// 用 OmniTranscend 而非 Bloom 的**历史原因**：`mode_route` 曾把 Bloom(DeepParallel)
    /// 的形态恒钉为 DualLeader（蜂群在 Bloom 下不可达），只有 OmniTranscend(OmniSpectrum)
    /// 会把形态抬到 Cluster。本轮已把 DeepParallel 改成**下界**（见
    /// `dispatch_bloom_entry_routes_bloom_fanout_to_swarm`），但本用例继续用 OmniTranscend：
    /// 它验的是「入口按形态分派」这条链，与成本闸无关（OmniSpectrum 不受闸）。
    #[tokio::test]
    async fn dispatch_bloom_entry_routes_non_goal_fanout_to_swarm() {
        // 非目标型任务（不含实现/修复等目标动词）。
        const FANOUT: &str = "批量处理这 50 个日志文件并提取错误";
        assert!(
            !Orchestrator::is_bloom_goal_task(FANOUT),
            "前置条件：本轮只验「非目标型」路径"
        );

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.omni".to_string());
        o.set_mode(ModeKind::OmniTranscend);
        // 前置条件：该模式下形态偏置把形态钉为 Cluster（否则本护栏空转）。
        assert_eq!(
            o.analyze(FANOUT).strategy,
            AgentMode::Cluster,
            "OmniSpectrum 路由应把形态钉为 Cluster"
        );
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch_bloom(FANOUT))
            .await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("Bloom 蜂群子模式")),
            "真实入口必须把 Cluster 形态送进蜂群（死分支回归），实际：{thinking:?}"
        );
    }

    /// 入口级护栏（本轮行为变更）：Bloom 下复杂扇出任务**真的**走到蜂群。
    ///
    /// 历史：`bias_strategy(DeepParallel)` 把形态恒钉 `DualLeader`，这条路径永不命中。
    /// 改成「下界抬升」后 Cluster 形态能原样到达 `choice::bloom_form`，再过成本闸即进蜂群。
    /// 任何把 DeepParallel 改回钉死的改动，或把成本闸误设成恒定拦截，都会让这条变红。
    #[tokio::test]
    async fn dispatch_bloom_entry_routes_bloom_fanout_to_swarm() {
        const FANOUT: &str = "批量分析这 50 个模块的日志并整理成测试报告";
        assert!(
            !Orchestrator::is_bloom_goal_task(FANOUT),
            "前置条件：必须是「非目标型」任务"
        );
        assert!(
            detect_roles(FANOUT).len() >= choice::MIN_SWARM_ROLES,
            "前置条件：角色数必须过阈值，否则成本闸会先拦下"
        );
        let probe = Orchestrator::new(offline_cfg());
        assert_eq!(
            probe.analyze(FANOUT).strategy,
            AgentMode::Cluster,
            "下界抬升不得压制 Cluster 形态"
        );
        assert!(
            choice::swarm_gate_blocker(&Orchestrator::swarm_gate(FANOUT)).is_none(),
            "前置条件：测试环境未配置预算，成本闸应放行"
        );

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch_bloom(FANOUT))
            .await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("Bloom 蜂群子模式")),
            "Bloom 下复杂扇出任务必须走到蜂群，实际：{thinking:?}"
        );
    }

    /// 补一（用户判据）：闸拦下时必须能在**关掉 thinking** 的情况下看见。
    ///
    /// 载体是 `run_started` 首帧的 `notice` 字段（不是 `mode.changed`——成本闸不是
    /// 模式切换，伪装成切换会让前端以为用户自己换了档）。`params` 只放 ASCII 数据，
    /// 文案由前端六语言查表，禁止前端正则解析 thinking 里的中文句子。
    #[tokio::test]
    async fn gate_block_notice_rides_run_started() {
        const FANOUT_SINGLE_ROLE: &str = "批量处理这 50 个日志文件并提取错误";
        let probe = Orchestrator::new(offline_cfg());
        assert!(
            !Orchestrator::is_bloom_goal_task(FANOUT_SINGLE_ROLE),
            "前置条件：必须是非目标型任务"
        );
        assert_eq!(
            probe.analyze(FANOUT_SINGLE_ROLE).strategy,
            AgentMode::Cluster,
            "前置条件：必须是扇出形态，否则不会触发闸的告知"
        );
        let gate = Orchestrator::swarm_gate(FANOUT_SINGLE_ROLE);
        assert_eq!(
            choice::swarm_gate_blocker(&gate),
            Some("roles_below_threshold"),
            "前置条件：角色数不足，闸必须拦下"
        );

        // 用确定性的 400 响应替代不可达端口：后者会触发多轮 connect/backoff，
        // 把 10s 用例预算耗在重试上，测到的就不再是终态收口语义。
        let server =
            crate::tests::mock_http::CountingHttpServer::start(400, "bad request", "text/plain")
                .await;
        let mut cfg = offline_cfg();
        cfg.model.base_url = server.url("/v1");

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(cfg);
        o.set_event_bus(bus.clone(), "ws.gate".to_string());
        o.set_mode(ModeKind::Bloom);
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch_bloom(FANOUT_SINGLE_ROLE),
        )
        .await
        .expect("确定性 provider 失败必须在超时前返回");
        assert!(server.hits() > 0, "必须真实命中失败夹具，不能空转");
        assert!(outcome.is_err());

        let events = drain_bus(&mut rx);
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| {
                matches!(
                    event.payload["phase"].as_str(),
                    Some("run_completed" | "run_failed")
                )
            })
            .collect();
        assert_eq!(terminals.len(), 1, "错误路径必须有唯一运行终态");
        assert_eq!(terminals[0].payload["phase"], "run_failed");
        assert_eq!(terminals[0].payload["ok"], false);
        assert!(terminals[0].payload["error"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
        let notice = events
            .iter()
            .filter(|e| e.payload["phase"] == "run_started")
            .find_map(|e| e.payload.get("notice").cloned())
            .expect("闸拦下必须有一条 run_started.notice（不能只在 thinking 里）");
        assert_eq!(notice["code"], "cost_gate");
        assert_eq!(notice["params"]["reason"], "roles_below_threshold");
        assert_eq!(notice["params"]["roles"], gate.roles as u64);
        assert_eq!(notice["params"]["members"], gate.estimated_members as u64);
        assert!(notice["params"]["estimate"].is_null());
        assert!(
            notice["params"].to_string().is_ascii(),
            "params 只许放 ASCII 数据（文案靠前端查表）：{}",
            notice["params"]
        );
        assert!(
            !events
                .iter()
                .any(|e| e.payload["kind"] == "mode.changed" && e.payload.get("notice").is_some()),
            "成本闸不得伪装成 mode.changed"
        );
    }

    /// 补二（用户要求）：`omni-transcend` 不设闸，但派发前必须播报「这一下要开几个」。
    /// 载体与闸提示相同（`run_started.notice`），只是 `code` 不同。
    #[tokio::test]
    async fn omni_transcend_swarm_discloses_member_cost_on_run_started() {
        const FANOUT: &str = "批量分析这 50 个模块的日志并整理成测试报告";
        let expected_members = swarm_member_plan(FANOUT).member_estimate();
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.omni".to_string());
        o.set_mode(ModeKind::OmniTranscend);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch_bloom(FANOUT))
            .await;

        let events = drain_bus(&mut rx);
        let notice = events
            .iter()
            .filter(|e| e.payload["phase"] == "run_started")
            .find_map(|e| e.payload.get("notice").cloned())
            .expect("全谱档派发蜂群前必须播报成员数（run_started.notice）");
        assert_eq!(notice["code"], "swarm_cost");
        assert_eq!(notice["params"]["members"], expected_members as u64);
        assert!(notice["params"]["estimate"].is_null());
        assert!(
            notice["params"].to_string().is_ascii(),
            "params 只许放 ASCII 数据：{}",
            notice["params"]
        );
    }

    /// Bloom 下简单任务仍是双领队（用户要求的反向用例）：
    /// 下界抬升只改「更高的形态不被压制」，不得把非扇出任务也推进蜂群。
    #[test]
    fn dispatch_bloom_entry_keeps_simple_task_on_dual_leader() {
        const SIMPLE: &str = "解释一下这段话的含义";
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        assert_eq!(
            o.analyze(SIMPLE).strategy,
            AgentMode::DualLeader,
            "简单任务在 Bloom 下应被抬到双领队，且不得更高"
        );
        let gate = Orchestrator::swarm_gate(SIMPLE);
        assert_eq!(
            choice::swarm_gate_blocker(&gate),
            Some("roles_below_threshold"),
            "简单任务的角色数不足，成本闸必须拦下"
        );
        assert_eq!(
            choice::bloom_form(
                false,
                AgentMode::DualLeader,
                crate::gateway::mode_route::ModeRoute::DeepParallel,
                gate
            ),
            choice::BloomForm::Deep,
            "简单任务在 Bloom 下必须留在深并行（双领队）"
        );
    }

    /// 成本口径（改动前后同一批典型任务的实际派发成员数）：
    /// 改动前 `DeepParallel` 恒 `DualLeader` = 2（Captain + Copilot）；改动后命中蜂群
    /// 才按 `swarm_member_plan` 的实派成员数计。用 `--nocapture` 打印表格，报告直接引用。
    #[test]
    fn swarm_cost_estimate_on_typical_tasks() {
        let cases = [
            (
                "批量分析这 50 个模块的日志并整理成测试报告",
                "复杂扇出 + 双角色",
            ),
            (
                "调研三个竞品的定价页并写成文档",
                "调研 + 文档，双角色、非目标型",
            ),
            ("解释一下这段话的含义", "简单任务"),
        ];
        println!("\n| 典型任务 | 改动前成员数 | 改动后成员数 | 形态 | 成本闸 |");
        println!("|---|---|---|---|---|");
        let mut forms = Vec::new();
        for (text, label) in cases {
            let mut o = Orchestrator::new(offline_cfg());
            o.set_mode(ModeKind::Bloom);
            let analyzed = o.analyze(text).strategy;
            let gate = Orchestrator::swarm_gate(text);
            let form = choice::bloom_form(
                Orchestrator::is_bloom_goal_task(text),
                analyzed,
                crate::gateway::mode_route::ModeRoute::DeepParallel,
                gate,
            );
            let before = 2usize;
            let after = match form {
                choice::BloomForm::Swarm => gate.estimated_members,
                _ => 2,
            };
            println!(
                "| {label}「{text}」 | {before} | {after} | {form:?} | {:?} |",
                choice::swarm_gate_blocker(&gate)
            );
            forms.push((form, gate.estimated_members));
        }
        // 断言只钉「结构性事实」，不钉具体数字（具体值随配置变化，报告里如实引用打印行）。
        assert_eq!(forms[0].0, choice::BloomForm::Swarm, "复杂扇出必须进蜂群");
        assert!(forms[0].1 > 2, "蜂群成员数必须高于双领队：{}", forms[0].1);
        assert_eq!(forms[1].0, choice::BloomForm::Swarm, "双角色任务必须进蜂群");
        assert!(forms[1].1 > 2, "蜂群成员数必须高于双领队：{}", forms[1].1);
        assert_eq!(
            forms[2].0,
            choice::BloomForm::Deep,
            "简单任务必须留在深并行"
        );
    }

    /// 入口级护栏（判定顺序）：目标型实现任务走**自主闭环**而不是蜂群。
    ///
    /// 「实现登录并写测试」同时命中 `is_bloom_goal_task` 与 ExpertTeam（代码+测试两角色），
    /// 两者本就冲突。此用例把顺序钉死：聚焦实现任务不接受多成员扇出
    /// （更贵、更难收敛），而是「执行→QA→自动修复」。任何把 swarm 调回优先的改动都会变红。
    #[tokio::test]
    async fn dispatch_bloom_entry_keeps_goal_task_on_auto_loop_not_swarm() {
        const GOAL: &str = "实现登录并写测试";
        let probe = Orchestrator::new(offline_cfg());
        assert!(
            Orchestrator::is_bloom_goal_task(GOAL),
            "前置条件：该文本必须是目标型任务"
        );
        assert_eq!(
            probe.analyze(GOAL).strategy,
            AgentMode::ExpertTeam,
            "前置条件：该文本确实也判 ExpertTeam（冲突样本），否则用例空转"
        );

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch_bloom(GOAL)).await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("自主闭环")),
            "目标型实现任务必须走自主闭环，实际：{thinking:?}"
        );
        assert!(
            !thinking.iter().any(|t| t.contains("Bloom 蜂群子模式")),
            "目标型实现任务不得被改道到蜂群扇出，实际：{thinking:?}"
        );
    }

    /// 入口级护栏（向后兼容）：既非目标型、也非扇出的普通提问仍走 deep 双领队路径，
    /// 不被蜂群/自主闭环截胡。
    #[tokio::test]
    async fn dispatch_bloom_entry_keeps_plain_question_on_deep_path() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch_bloom("解释一下闭包是什么"),
        )
        .await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            !thinking.iter().any(|t| t.contains("Bloom 蜂群子模式")),
            "普通提问不得进蜂群，实际：{thinking:?}"
        );
        assert!(
            !thinking.iter().any(|t| t.contains("自主闭环")),
            "普通提问不得进自主闭环，实际：{thinking:?}"
        );
        assert!(
            thinking.iter().any(|t| t.contains("Bloom 并行编排")),
            "普通提问仍应走双领队 deep 路径，实际：{thinking:?}"
        );
    }

    #[test]
    fn test_bloom_anchor_tools_narrows_and_falls_back() {
        use crate::mode::anchoring::AnchorState;
        use crate::model::llm::ToolDef;
        use serde_json::Value;

        let tools = vec![
            ToolDef {
                name: "code_exec".into(),
                description: "".into(),
                parameters: Value::Null,
            },
            ToolDef {
                name: "web_search".into(),
                description: "".into(),
                parameters: Value::Null,
            },
            ToolDef {
                name: "shell_exec".into(),
                description: "".into(),
                parameters: Value::Null,
            },
            ToolDef {
                name: "str_replace_editor".into(),
                description: "".into(),
                parameters: Value::Null,
            },
        ];

        // Anchored（默认）：仅暴露 Minimal 双工具 shell_exec / str_replace_editor
        let mut a = AnchorState::new();
        let anchored = super::bloom_anchor_tools(&a, &tools);
        let names: Vec<&str> = anchored.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["shell_exec", "str_replace_editor"]);

        // PTC：单调包含 Minimal ∪ {ptc_tool} = 3 件（ptc_tool 为 code_exec）
        let _ = a.note_no_tool_round(); // Anchored → Ptc 晋升（单调，Minimal 保留 + PTC 追加）
        let promoted = super::bloom_anchor_tools(&a, &tools);
        assert_eq!(promoted.len(), 3);
        assert!(promoted.iter().any(|t| t.name == "code_exec"));
        assert!(promoted.iter().any(|t| t.name == "shell_exec"));
        assert!(promoted.iter().any(|t| t.name == "str_replace_editor"));

        // Full：原样返回全工具面（收窄只服务于锚定冷启动；此前误留在 PTC 超集）
        a.promote();
        let full = super::bloom_anchor_tools(&a, &tools);
        assert_eq!(
            full.len(),
            tools.len(),
            "Full 阶段必须是**全工具面**，实际 {full:?}"
        );

        // 锚定态但 Minimal 工具未注册：安全回退到完整工具集，绝不致空
        let no_minimal = vec![
            ToolDef {
                name: "code_exec".into(),
                description: "".into(),
                parameters: Value::Null,
            },
            ToolDef {
                name: "web_search".into(),
                description: "".into(),
                parameters: Value::Null,
            },
        ];
        let b = AnchorState::new();
        let fallback = super::bloom_anchor_tools(&b, &no_minimal);
        assert_eq!(
            fallback.len(),
            no_minimal.len(),
            "无 Minimal 工具时应回退到全部"
        );

        // 空输入：回退仍为空（无可回退）
        let empty: Vec<ToolDef> = vec![];
        assert!(super::bloom_anchor_tools(&a, &empty).is_empty());
    }

    /// **别名必须指向真实注册名**（用注册表驱动，不接受伪造 ToolDef）。
    ///
    /// 锚定收窄以真实注册表为数据源：别名写错时会静默塌成「只剩 1 件工具」，
    /// 而用伪造名（`bash_persistent` / `code`）的单测永远发现不了。
    /// 历史缺陷：两个别名都不存在（真名是 `shell_exec` / `code_exec`），
    /// 整轮会话模型手上只有 `str_replace_editor` —— 联网检索与目录探索全部不可达，
    /// 这正是「联网检索这一步没能真正执行」的根因。
    #[test]
    fn test_default_tool_schema_surface_stays_under_quarter_context_budget() {
        let orchestrator = Orchestrator::new(offline_cfg());
        let all_tools = orchestrator.tool_defs();
        let disclosure = crate::agent::tool_schema::ToolDisclosure::new(
            &all_tools,
            "解释一下这个项目的用途",
            ModeKind::Agent,
        );
        let active = disclosure.active_tools();
        let metrics = disclosure.metrics();
        assert!(all_tools.len() > 12, "该验收需覆盖真实宽工具目录");
        assert!(
            active.len() < all_tools.len(),
            "首轮应按需暴露 schema：{} / {}",
            active.len(),
            all_tools.len()
        );
        assert!(
            metrics.initial_estimated_tokens <= metrics.budget_tokens,
            "初始 schema {} tokens 超过工具上下文四分之一预算 {}",
            metrics.initial_estimated_tokens,
            metrics.budget_tokens
        );
        assert!(
            metrics.initial_estimated_tokens < metrics.full_estimated_tokens,
            "schema 估算必须低于全量面：{} vs {}",
            metrics.initial_estimated_tokens,
            metrics.full_estimated_tokens
        );
    }

    #[test]
    fn test_bloom_anchor_face_uses_real_registry_names() {
        use crate::mode::anchoring::AnchorState;

        let o = Orchestrator::new(offline_cfg());
        let tools = o.tool_defs();
        for required in [
            "shell_exec",
            "code_exec",
            "str_replace_editor",
            "web_search",
        ] {
            assert!(
                tools.iter().any(|t| t.name == required),
                "注册表应含真实工具 {required}"
            );
        }

        // 锚定期：真实双工具（且不得是幽灵名）
        let a = AnchorState::new();
        let mut names: Vec<String> = super::bloom_anchor_tools(&a, &tools)
            .iter()
            .map(|t| t.name.clone())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["shell_exec", "str_replace_editor"],
            "锚定期必须收窄为真实存在的 2 件最小工具（当前 {names:?}）"
        );

        // PTC：追加真实 PTC 工具
        let mut b = AnchorState::new();
        let _ = b.note_no_tool_round();
        let pnames: Vec<String> = super::bloom_anchor_tools(&b, &tools)
            .iter()
            .map(|t| t.name.clone())
            .collect();
        assert!(
            pnames.contains(&"code_exec".to_string()),
            "PTC 晋升必须追加真实 code_exec（当前 {pnames:?}）"
        );
    }

    /// 能力缺口触发的扩展：检索类任务在锚定面缺网络工具时**必须**扩展到全工具面，
    /// 否则本步只能退化为「模型自述无法联网」。
    #[test]
    fn test_anchor_expands_to_full_when_task_needs_network() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        // 中文检索任务：前缀门控（"we"）不命中 → 若没有能力缺口触发，将一直是 Anchored
        let anchor = o.anchor_for_turn("搜索今天的 AI 新闻，并整理成 html 网页");
        assert!(
            anchor.is_full(),
            "检索类任务必须立即拿到全工具面，实际阶段 {:?}",
            anchor.stage()
        );
        // 全工具面确实含网络工具
        let face = super::bloom_anchor_tools(&anchor, &o.tool_defs());
        assert!(
            face.iter().any(|t| t.name == "web_search"),
            "扩展后必须能看见 web_search"
        );
    }

    #[test]
    fn test_bloom_anchoring_spec_wiring() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        // 内置 bloom.yaml anchoring 段应生效（未显式设置时回退内置）
        let spec = o.bloom_anchoring_spec();
        assert!(spec.enabled);
        assert!(spec.message_sources.iter().any(|s| s == "user"));
        assert_eq!(spec.deferred_grace_steps, 1);
        // 显式覆盖优先
        let custom = BloomAnchoringSpec {
            enabled: false,
            ..BloomAnchoringSpec::default()
        };
        o.set_anchoring_spec(Some(custom.clone()));
        assert!(!o.bloom_anchoring_spec().enabled);
        assert_eq!(o.bloom_anchoring_spec().ptc_tool, custom.ptc_tool);
    }

    #[test]
    fn test_anchor_for_turn_restores_session_state() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        let mut a = AnchorState::new();
        a.observe_block("we proceed");
        assert!(a.is_promoted());
        let before = a.stage();
        o.set_anchor(Some(a));
        let t = o.anchor_for_turn("whatever");
        assert!(t.is_promoted(), "会话锚定态应保持晋升（跨轮不重锚）");
        // 新契约：晋升越过 PTC 宽容轮数（grace=1）后单调扩展到 Full
        assert!(t.is_full(), "越过 PTC 宽容轮数应扩展到全工具面");
        assert!(t.stage() >= before, "阶段只增不减（单调扩展红线）");
    }

    #[test]
    fn test_anchor_for_turn_source_filter_blocks_promotion() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        o.set_message_source("auto-round");
        let a = o.anchor_for_turn("we proceed");
        assert!(
            !a.is_promoted(),
            "非白名单来源不得触发晋升分支（梁神 issue #578）"
        );
        // 白名单来源可晋升
        o.set_message_source("user");
        let b = o.anchor_for_turn("we proceed");
        assert!(b.is_promoted(), "user 来源可晋升");
    }

    #[test]
    fn test_anchor_delegation_reuses_processed_state() {
        let mut o = Orchestrator::new(offline_cfg());
        o.set_mode(ModeKind::Bloom);
        // dispatch_bloom 处理后存回 → 委托路径不重复计轮 / 不重复观察
        let processed = o.anchor_for_turn("we proceed");
        let turns = processed.turns();
        o.set_anchor(Some(processed));
        let delegated = o.anchor_for_delegation("实现登录");
        assert_eq!(delegated.turns(), turns, "委托路径不得重复计轮");
        assert!(delegated.is_promoted());
    }

    #[test]
    fn test_disabled_anchoring_spec_starts_full() {
        let mut o = Orchestrator::new(offline_cfg());
        let spec = BloomAnchoringSpec {
            enabled: false,
            ..BloomAnchoringSpec::default()
        };
        o.set_anchoring_spec(Some(spec));
        let a = o.anchor_for_turn("anything");
        assert!(a.is_full(), "enabled=false 应直接 Full");
    }

    #[test]
    fn test_qa_pass_deterministic() {
        assert!(qa_pass(
            "这是一个足够长的、完整且可验证的答案，包含充分的实现细节与验证步骤说明。"
        ));
        assert!(!qa_pass("太短"));
        assert!(!qa_pass(""));
        assert!(!qa_pass("执行失败，无法完成任务"));
    }

    #[tokio::test]
    async fn test_dispatch_non_bloom_mode_behaviour_unchanged() {
        // 向后兼容：非 Bloom 模式不得进入并行路径、不得发 ensemble 事件。
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        o.set_event_bus(bus.clone(), "ws.agent".to_string());

        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            o.dispatch("解释一下闭包是什么"),
        )
        .await;

        let events = drain_bus(&mut rx);
        let thinking = thinking_texts(&events);
        assert!(
            thinking.iter().any(|t| t.contains("自动编排决策")),
            "非 Bloom 模式应维持既有编排决策链路，实际：{thinking:?}"
        );
        assert!(
            !thinking.iter().any(|t| t.contains("Bloom 并行编排")),
            "非 Bloom 模式不得进入并行编排"
        );
        assert!(
            !events
                .iter()
                .any(|e| e.r#type == EventType::EnsembleProgress),
            "非 Bloom 模式不得发出 ensemble_progress 事件"
        );
    }

    // ===== 下一阶段：依赖感知团队执行体（统一依赖执行体）=====

    #[test]
    fn assign_dependencies_orders_prereqs() {
        // 离线、确定性的角色依赖检测：测试依赖实现、文档依赖设计与实现、设计者无前置。
        let mut subs = vec![
            SubtaskSpec {
                role: "架构设计".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: Vec::new(),
            },
            SubtaskSpec {
                role: "编码实现".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: Vec::new(),
            },
            SubtaskSpec {
                role: "测试验证".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: Vec::new(),
            },
            SubtaskSpec {
                role: "文档".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: Vec::new(),
            },
        ];
        assign_dependencies(&mut subs);
        let get = |r: &str| subs.iter().find(|s| s.role == r).unwrap().deps.clone();
        assert!(
            get("架构设计").is_empty(),
            "设计者前置（调研/需求）不存在时应无依赖"
        );
        assert!(get("编码实现").is_empty(), "实现者无前置");
        assert_eq!(
            get("测试验证"),
            vec!["编码实现".to_string()],
            "测试应依赖实现"
        );
        let doc = get("文档");
        assert!(doc.contains(&"架构设计".to_string()), "文档应依赖架构设计");
        assert!(doc.contains(&"编码实现".to_string()), "文档应依赖实现");
    }

    #[test]
    fn build_team_wires_deps_to_member_dep() {
        // build_team 把带 deps 的 spec 接到 member_dep（而非 member），无依赖走 member。
        let subs = vec![
            SubtaskSpec {
                role: "编码实现".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: vec![],
            },
            SubtaskSpec {
                role: "测试验证".to_string(),
                system_prompt: String::new(),
                task: String::new(),
                intent: IntentType::General,
                complexity: Complexity::Simple,
                deps: vec!["编码实现".to_string()],
            },
        ];
        let team = build_team(&subs);
        assert_eq!(team.members.len(), 2);
        let test_m = team
            .members
            .iter()
            .find(|m| m.role == "测试验证")
            .expect("应有测试成员");
        assert_eq!(
            test_m.deps,
            vec!["编码实现".to_string()],
            "build_team 应把 deps 接到 member_dep"
        );
        let code_m = team
            .members
            .iter()
            .find(|m| m.role == "编码实现")
            .expect("应有实现成员");
        assert!(code_m.deps.is_empty(), "无依赖成员走 member()");
    }

    /// 名册 → 规格：角色保留、任务带职责边界，且不同成员的 task 必须不同。
    #[test]
    fn roster_specs_keep_roles_and_scope_each_task() {
        let roster = vec![
            ("架构设计".to_string(), "画接口与数据模型".to_string()),
            ("编码实现".to_string(), "实现并给出文件清单".to_string()),
        ];
        let specs = roster_specs("做一个登录页", &roster);
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].role, "架构设计");
        assert_eq!(specs[1].role, "编码实现");
        assert!(specs[0].task.contains("【团队分工：架构设计】"));
        assert!(specs[1].task.contains("【团队分工：编码实现】"));
        assert_ne!(specs[0].task, specs[1].task, "成员职责必须互斥且可辨认");
        assert!(
            !specs[0].system_prompt.is_empty(),
            "必须命中内建专家人设或兜底人设"
        );
    }

    /// 交付团队契约 → 名册 → 成员规格：契约必须到达每个成员的**任务提示**，
    /// 而不是只停在 `teams.contracts.list` 的返回值里。
    #[test]
    fn delivery_squad_contract_reaches_member_tasks() {
        let roster = crate::agent::team_contract::roster("delivery_squad")
            .expect("delivery_squad 必须能从契约生成名册");
        assert_eq!(roster.len(), 8, "八个责任域各一个席位");
        let specs = plan_roster("给客户部署一套订单看板", &roster, 0)
            .expect("契约名册必须解析成可执行规格");
        assert_eq!(specs.len(), 8);
        let roles: std::collections::HashSet<&str> =
            specs.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(roles.len(), 8, "席位角色必须唯一：{roles:?}");

        for s in &specs {
            assert!(
                s.task.contains("【必须产出】"),
                "{} 的任务缺契约产出：{}",
                s.role,
                s.task
            );
            assert!(
                s.task.contains("【验收门禁 · 判定人："),
                "{} 的任务缺验收门禁：{}",
                s.role,
                s.task
            );
            assert!(
                s.task.contains("【失败与升级】"),
                "{} 的任务缺升级路径：{}",
                s.role,
                s.task
            );
        }
        // 人设必须命中交付域专家档案（而不是一句话兜底）。
        let delivery = specs
            .iter()
            .find(|s| s.role == "交付上线")
            .expect("交付上线席位必须存在");
        assert!(
            delivery.system_prompt.contains("FDE") && delivery.system_prompt.contains("回滚"),
            "交付上线必须用 FDE 专家人设：{}",
            delivery.system_prompt
        );
        let product = specs
            .iter()
            .find(|s| s.role == "需求分析")
            .expect("需求分析席位必须存在");
        assert!(
            product.system_prompt.contains("验收标准"),
            "需求分析人设必须包含验收标准方法论：{}",
            product.system_prompt
        );
    }

    /// 能力感知匹配：同义标签复用同一专家人设但角色名唯一；无关联标签走兜底人设。
    #[test]
    fn roster_capability_matching_keeps_roles_and_personas_distinct() {
        let roster = vec![
            ("编码实现".to_string(), "实现核心逻辑".to_string()),
            // 同义标签 → 同一专家人设（编码实现），但角色名必须追加序号。
            ("工程师".to_string(), "独立席位的实现职责".to_string()),
            // 与内建八人设无实质重叠 → 按标签现造人设（不再退化成通用「执行者」）。
            ("自定义审计员".to_string(), "审计既有实现".to_string()),
        ];
        let specs = roster_specs("目标", &roster);
        assert_eq!(specs.len(), 3, "名册长度不再被截断");

        let roles: std::collections::HashSet<&str> =
            specs.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(
            roles.len(),
            3,
            "角色名必须唯一（信箱/成员键不串台）：{:?}",
            roles
        );
        assert_eq!(specs[0].role, "编码实现");
        assert!(
            specs[1].role.starts_with("编码实现#"),
            "同义标签应复用同一人设并追加序号：{}",
            specs[1].role
        );
        assert_eq!(specs[2].role, "自定义审计员");

        let prompts: std::collections::HashSet<&str> =
            specs.iter().map(|s| s.system_prompt.as_str()).collect();
        assert_eq!(prompts.len(), 3, "三人设互不相同（席位身份写进人设首行）");
        assert!(
            specs[2].system_prompt.contains("自定义审计员"),
            "兜底人设必须写明职责边界：{}",
            specs[2].system_prompt
        );
        assert!(
            specs[2].system_prompt.contains("证据"),
            "兜底人设必须要求证据：{}",
            specs[2].system_prompt
        );
    }

    /// 能力打分必须真的按 `expertise.rs` 的能力描述命中，而不是只认精确同义词。
    #[test]
    fn capability_score_matches_related_capabilities_not_unrelated_labels() {
        // 「性能调优」与内建「性能优化」有两处实质重叠（性能 + 优化/调优）→ 命中。
        assert_eq!(match_role_label("性能调优"), Some("性能优化"));
        // 「接口测试」包含「测试」→ 命中内建测试角色。
        assert_eq!(match_role_label("接口测试"), Some("测试"));
        // 无实质重叠 → 不误配（走兜底人设）。
        assert_eq!(match_role_label("自定义审计员"), None);
        assert_eq!(match_role_label("产品经理"), None);
        // 专家库精确同名优先（TRAE 专项专家）。
        assert_eq!(match_role_label("DevOps"), Some("DevOps"));
    }

    /// 名册 × 并行规模：名册成员一个不丢，规模是**下限**（不是截断上限）。
    #[test]
    fn plan_roster_never_drops_members_and_treats_size_as_lower_bound() {
        let roster: Vec<(String, String)> = (0..5)
            .map(|i| (format!("编码实现{i}"), format!("职责{i}")))
            .collect();
        // 空名册 → None（调用方回落自动角色检测）。
        assert!(plan_roster("目标", &[], 8).is_none());
        // 规模小于名册 → 保留全部名册成员。
        assert_eq!(plan_roster("目标", &roster, 2).unwrap().len(), 5);
        // 规模大于名册 → 补足到规模，角色名仍唯一。
        let widened = plan_roster("目标", &roster, 9).unwrap();
        assert_eq!(widened.len(), 9);
        let names: std::collections::HashSet<&str> =
            widened.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(names.len(), 9, "扩展后的角色名必须唯一");
        // 规模未指定（0/1）→ 名册原样执行。
        assert_eq!(plan_roster("目标", &roster, 0).unwrap().len(), 5);
    }

    /// 蜂群全量配置联动矩阵：form ∈ {team, expert, swarm} × teams ∈ {0,1,6}
    /// × agents ∈ {0,1,3} × members ∈ {0,2,8,17}。
    ///
    /// 断言：不 panic；`build_team` 成员数 == 规格数；`run_p2p` 收集数 == 规格数；
    /// 名册非空按名册执行、名册为空回落自动检测。
    #[tokio::test]
    async fn full_switch_matrix_combines_form_teams_agents_members() {
        const ROLES: [&str; 3] = ["架构设计", "编码实现", "测试验证"];

        // 与 `gateway::team::selected_rosters` 同语义：teams 个团队、每团 3 个角色。
        // 跨团同角色由 `roster_specs` 的序号去重处理（不在这里折叠，保持组合真实）。
        let roster_for = |teams: usize| -> Vec<(String, String)> {
            (0..teams)
                .flat_map(|t| {
                    ROLES.iter().enumerate().map(move |(i, role)| {
                        ((*role).to_string(), format!("团队{t} 的第 {i} 项职责"))
                    })
                })
                .collect()
        };

        for form in ["team", "expert", "swarm"] {
            for teams in [0usize, 1, 6] {
                for agents in [0usize, 1, 3] {
                    for members in [0usize, 2, 8, 17] {
                        let goal = format!("实现登录并写测试（form={form} agents={agents}）");
                        let roster = roster_for(teams);
                        // 名册为空 → 回落自动检测（`plan_roster` = None）。
                        let auto = if roster.is_empty() {
                            assert!(
                                plan_roster(&goal, &roster, members).is_none(),
                                "空名册必须回落自动检测"
                            );
                            let detected = team_specs(detect_roles(&goal), &goal);
                            expand_swarm_specs(detected, &goal, members)
                        } else {
                            plan_roster(&goal, &roster, members).expect("非空名册必须按名册执行")
                        };
                        // 无论 name/agents/form，规格都不得为空（用户全开时也必须真执行）。
                        assert!(
                            !auto.is_empty(),
                            "form={form} teams={teams} agents={agents} members={members} 规格不得为空"
                        );
                        // 规模语义：名册非空时 = max(名册, members)；自动模式 = members（>=2 时）。
                        let expect_len = if roster.is_empty() {
                            if members >= 2 {
                                members
                            } else {
                                auto.len()
                            }
                        } else {
                            roster.len().max(members)
                        };
                        assert_eq!(
                            auto.len(),
                            expect_len,
                            "form={form} teams={teams} agents={agents} members={members} 规模不符"
                        );
                        let names: std::collections::HashSet<&str> =
                            auto.iter().map(|s| s.role.as_str()).collect();
                        assert_eq!(names.len(), auto.len(), "角色名必须唯一");

                        let team = build_team(&auto);
                        assert_eq!(
                            team.members.len(),
                            auto.len(),
                            "build_team 不得合并/丢弃成员"
                        );
                        // `run_p2p` 是真实 spawn/wait 链路（离线也会走一次注定失败的模型调用）。
                        // 全矩阵 108 组合都跑端到端：`with_timeout_cap` 把单成员预算压到
                        // 25ms，连接被拒立即失败 —— 旧实现走分钟级 budget_policy，全矩阵
                        // 实测 356s，才被迫退化成「一个代表性子集」。封顶后 108 组仍全跑。
                        let outcome = team.run_p2p(&offline_subagents_wide(), &goal).await;
                        assert_eq!(
                            outcome.member_results.len(),
                            auto.len(),
                            "form={form} teams={teams} agents={agents} members={members} \
                             run_p2p 不得吞掉成员"
                        );
                    }
                }
            }
        }
    }

    /// 用户选定的并行规模必须真的扇出到该规模（回归「并行规模是假旋钮」）。
    #[test]
    fn expand_swarm_specs_fans_out_to_requested_parallel_size() {
        let base = vec![SubtaskSpec {
            role: "执行者".to_string(),
            system_prompt: "你是通用执行者。".to_string(),
            task: "目标".to_string(),
            intent: IntentType::General,
            complexity: Complexity::Medium,
            deps: vec![],
        }];
        let out = expand_swarm_specs(base, "目标", 6);
        assert_eq!(out.len(), 6, "选了 6 路就必须有 6 个成员");
        let names: std::collections::HashSet<&str> = out.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(names.len(), 6, "成员名必须唯一，否则 Team 成员键互相覆盖");
        assert!(
            out.iter().all(|s| s.deps.is_empty()),
            "并行扇出不得保留依赖"
        );
        // 泳道标签取人设首句：切面与序号必须写在首句里，卡片上才能看出分工。
        assert!(
            out[2].system_prompt.starts_with("你是蜂群第 3/6 号成员"),
            "{}",
            out[2].system_prompt
        );
        assert!(
            out[2].system_prompt.contains("风险反例"),
            "第 3 个成员应分到第 3 个切面"
        );
        assert!(
            out[5].task.contains("【蜂群切面 6/6：验证验收】"),
            "{}",
            out[5].task
        );
        // 分工必须互斥：不同成员拿到不同切面，任务文本不得完全相同。
        let tasks: std::collections::HashSet<&str> = out.iter().map(|s| s.task.as_str()).collect();
        assert_eq!(
            tasks.len(),
            6,
            "每个成员的切面描述必须不同（旧实现是 6 份同一 goal）"
        );
        // 未指定规模时保持自动检测结果（团队形态不强制扇出）。
        assert!(expand_swarm_specs(Vec::new(), "目标", 0).is_empty());
        // 检测结果多于规模时截断到用户选定的上限。
        let many: Vec<SubtaskSpec> = (1..=8)
            .map(|i| SubtaskSpec {
                role: format!("成员{i}"),
                system_prompt: "你是成员。".to_string(),
                task: format!("任务{i}"),
                intent: IntentType::General,
                complexity: Complexity::Medium,
                deps: vec![],
            })
            .collect();
        assert_eq!(expand_swarm_specs(many, "目标", 3).len(), 3);
        // 规模超过 16（旧静态名表上限）时角色名仍必须唯一。
        let wide = expand_swarm_specs(Vec::new(), "目标", 24);
        assert_eq!(wide.len(), 24);
        let names: std::collections::HashSet<&str> = wide.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(names.len(), 24, ">16 名成员的角色名也必须唯一");
        assert!(
            wide[17].role.starts_with("蜂群 18/24 号·"),
            "超过 16 号应使用动态命名：{}",
            wide[17].role
        );
    }

    /// 任意开关组合都不得把团队「扇成空」或「扇丢成员」。
    ///
    /// 用户硬要求：不管开关缺少、多选、全开还是全关，协调联动与分工都必须照常完成。
    /// 这里覆盖「自动检测到的角色数 × 用户选的并行规模」的完整矩阵：
    /// - `members < 2` 保持检测结果（团队形态不强制扇出），但**永远不得为空**；
    /// - `members >= 2` 必须正好扇出到该规模（含检测结果为 0 的兜底路径）；
    /// - 成员角色名必须唯一，否则 Team 的成员键 / 信箱按角色路由会串台。
    #[test]
    fn switch_matrix_never_yields_empty_or_collapsed_team() {
        fn spec(role: &str, i: usize) -> SubtaskSpec {
            SubtaskSpec {
                role: role.to_string(),
                system_prompt: format!("你是{role}。"),
                task: format!("任务{i}"),
                intent: IntentType::General,
                complexity: Complexity::Medium,
                deps: vec![],
            }
        }
        let bases: Vec<Vec<SubtaskSpec>> = vec![
            Vec::new(),
            vec![spec("调研", 0)],
            vec![spec("调研", 0), spec("编码实现", 1), spec("测试", 2)],
            (0..8).map(|i| spec(&format!("执行者{i}"), i)).collect(),
        ];
        for base in &bases {
            for members in [0usize, 1, 2, 3, 4, 8, 16] {
                let out = expand_swarm_specs(base.clone(), "目标", members);
                if base.is_empty() && members < 2 {
                    // 唯一允许为空的情形：自动检测为空且用户没要求并行（调用方
                    // `dispatch_team_sized` 会先兜出一条「执行者」，不会走到这里）。
                    assert!(out.is_empty(), "base=0 members={members} 应保持空");
                    continue;
                }
                let expect = if members >= 2 && base.len() != members {
                    members
                } else {
                    base.len()
                };
                assert_eq!(
                    out.len(),
                    expect,
                    "base={} members={members} 扇出规模不符",
                    base.len()
                );
                assert!(
                    !out.is_empty(),
                    "base={} members={members} 不得扇成空",
                    base.len()
                );
                let names: std::collections::HashSet<&str> =
                    out.iter().map(|s| s.role.as_str()).collect();
                assert_eq!(
                    names.len(),
                    out.len(),
                    "base={} members={members} 成员名必须唯一（键冲突会串台）",
                    base.len()
                );
                // 规模必须与 Team 实际成员数一致（build_team 不得合并成员）。
                assert_eq!(build_team(&out).members.len(), out.len());
            }
        }
    }

    /// 离线端到端：名册（空 / 单 / 多 / 同义重复角色）× 并行规模的组合，
    /// `run_p2p` 收集到的成员数必须与规格数逐一相等 —— 不静默丢成员、不冒充成功。
    #[tokio::test]
    async fn switch_matrix_offline_team_runs_never_drop_members() {
        let rosters: Vec<Vec<(String, String)>> = vec![
            vec![],
            vec![("编码实现".to_string(), "实现核心逻辑".to_string())],
            vec![
                ("调研".to_string(), "背景与约束".to_string()),
                ("编码实现".to_string(), "实现".to_string()),
                ("测试验证".to_string(), "验收".to_string()),
            ],
            vec![
                // 同义标签会映射到同一个人设标签：成员数仍必须保留（索引调度不折叠）。
                ("编码实现".to_string(), "实现".to_string()),
                ("工程师".to_string(), "同义角色的独立职责".to_string()),
                ("自定义角色".to_string(), "自由分工".to_string()),
                ("".to_string(), "空标签也要有兜底分工".to_string()),
            ],
        ];
        for roster in &rosters {
            for members in [0usize, 2, 8] {
                let specs = if roster.is_empty() {
                    // 与 `dispatch_team_sized` 的兜底同口径：至少一名通用执行者。
                    vec![SubtaskSpec {
                        role: "执行者".to_string(),
                        system_prompt:
                            "你是通用执行者。聚焦把用户目标拆为可执行步骤，并交付明确结论。"
                                .to_string(),
                        task: "目标".to_string(),
                        intent: IntentType::General,
                        complexity: Complexity::Medium,
                        deps: vec![],
                    }]
                } else {
                    roster_specs("目标", roster)
                };
                // 名册模式不再按规模重排（与 `run_team_specs` 同口径）；自动模式才扇出。
                let specs = if roster.is_empty() {
                    expand_swarm_specs(specs, "目标", members)
                } else {
                    specs
                };
                assert!(
                    !specs.is_empty(),
                    "roster={} members={members} 规格不得为空",
                    roster.len()
                );
                let team = build_team(&specs);
                assert_eq!(team.members.len(), specs.len());
                // 结构断言（不丢成员）在每个 roster × members 组合上都跑；
                // 真实 spawn 只取 `members == 0`（4 个 roster 各一次，最多 4 名成员），
                // 否则 12 组合 × 默认长超时会把单测拖成数分钟（实测 45s 仍未退出）。
                if members == 0 {
                    let outcome = team.run_p2p(&offline_subagents_wide(), "目标").await;
                    assert_eq!(
                        outcome.member_results.len(),
                        specs.len(),
                        "roster={} members={members} 不得吞掉成员",
                        roster.len()
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn analyze_assigns_role_deps_offline() {
        // 经真实 analyze 路径（规则引擎，离线）验证角色依赖检测已接入编排决策。
        let o = Orchestrator::new(cfg());
        let a = o.analyze("为登录功能实现代码并编写单元测试");
        let test_spec = a
            .subtasks
            .iter()
            .find(|s| s.role == "测试")
            .expect("analyze 应检测到测试角色");
        assert!(
            test_spec.deps.iter().any(|d| d == "编码实现"),
            "测试角色应依赖编码实现: {:?}",
            test_spec.deps
        );
    }

    // ===== C6：统一依赖执行体收敛（dispatch_team_dag 改走 build_team + run_p2p）=====

    /// 离线子 Agent 管理器：模型不可达（base_url 指向拒绝连接的本地端口），spawn 会失败，
    /// 但 run_p2p 的 spawn/wait/收集链路仍真实跑通——证明 DAG 统一执行体不依赖 LLM。
    fn offline_subagents() -> SubAgentManager {
        let cfg = crate::persistence::config::Config {
            model: crate::persistence::config::ModelConfig {
                provider: "custom".to_string(),
                model_name: "offline-model".to_string(),
                api_key: "offline".to_string(),
                base_url: "http://127.0.0.1:1".to_string(),
                copilot_model: None,
                timeout_secs: 0,
                wire_api: crate::model::wire::WireApi::Chat,
            },
            ..Default::default()
        };
        let router = std::sync::Arc::new(ModelRouter::new(&cfg));
        let reg = std::sync::Arc::new(ToolRegistry::new());
        SubAgentManager::new(SubAgentConfig::default(), reg, router)
    }

    /// 与 [`offline_subagents`] 同源，但放大并发闸门并收紧单成员超时。
    ///
    /// 仅用于高组合数的矩阵测试：`run_p2p` 的分波数与并发闸门相关，默认 5 并发
    /// 会让 100+ 组合的离线矩阵跑数分钟（每个成员都要走一次注定失败的模型调用）。
    /// 生产默认不变（仍由 `budget_policy` 决定）。
    fn offline_subagents_wide() -> SubAgentManager {
        let cfg = crate::persistence::config::Config {
            model: crate::persistence::config::ModelConfig {
                provider: "custom".to_string(),
                model_name: "offline-model".to_string(),
                api_key: "offline".to_string(),
                base_url: "http://127.0.0.1:1".to_string(),
                copilot_model: None,
                timeout_secs: 0,
                wire_api: crate::model::wire::WireApi::Chat,
            },
            ..Default::default()
        };
        let router = std::sync::Arc::new(ModelRouter::new(&cfg));
        let reg = std::sync::Arc::new(ToolRegistry::new());
        SubAgentManager::new(
            SubAgentConfig {
                max_concurrent: 64,
                // 看门狗兜底；真正的快失败由 `with_timeout_cap` 把单成员预算压到 25ms。
                default_timeout: std::time::Duration::from_millis(25),
                model: None,
            },
            reg,
            router,
        )
        // `spawn_with_spec` 走的是 `budget_policy` 的分钟级预算，`default_timeout`
        // 管不到它；离线矩阵必须显式封顶，否则全矩阵实测 356s。
        // 25ms 足够覆盖「连 127.0.0.1:1 → 立刻 connection refused」这条失败路径，
        // 又短到能让 108 个组合全跑端到端（见 full_switch_matrix_*）。
        .with_timeout_cap(std::time::Duration::from_millis(25))
    }

    #[test]
    fn dag_team_maps_id_deps_to_roles() {
        // C6：DAG 依赖以节点 id 描述，run_p2p 以角色名调度；dag_team 做 id→role 映射。
        // Build：t4 依赖 t3(id) → 角色「编码实现」。
        let build = dag::decompose("实现登录功能", dag::DagKind::Build);
        let build_team = dag_team(&build);
        let build_t4 = build_team
            .members
            .iter()
            .find(|m| m.role == "测试验证")
            .expect("应有测试成员");
        assert_eq!(
            build_t4.deps,
            vec!["编码实现".to_string()],
            "Build t4 依赖应映射为角色「编码实现」"
        );

        // FanOut（枚举 3 项 → 6 节点）：t4 依赖全部实现节点 id，应折叠为单条「编码实现」，
        // 但 3 个实现节点本身不得被角色键折叠。
        let fan = dag::decompose(
            "实现模块：\n1. auth\n2. db\n3. api",
            dag::DagKind::FanOut { fanout: 2 },
        );
        let fan_team = dag_team(&fan);
        assert_eq!(
            fan_team.members.len(),
            6,
            "FanOut 6 节点应各自成为成员，不被角色折叠"
        );
        let impls: Vec<_> = fan_team
            .members
            .iter()
            .filter(|m| m.role == "编码实现")
            .collect();
        assert_eq!(impls.len(), 3, "3 个枚举实现节点应保留为 3 个独立成员");
        let fan_t4 = fan_team
            .members
            .iter()
            .find(|m| m.role == "测试验证")
            .expect("应有测试成员");
        assert_eq!(
            fan_t4.deps,
            vec!["编码实现".to_string()],
            "FanOut t4 依赖应折叠为单条「编码实现」（波边界屏障保证全量扇入）"
        );
    }

    #[tokio::test]
    async fn dag_unified_executor_preserves_fanout_offline() {
        // C6 端到端（离线）：decompose → dag_team → run_p2p → per-id 重建 → aggregate。
        // 验证 FanOut 的多个同角色实现节点不被 run_p2p 的角色键折叠，且聚合按节点数产出。
        let subagents = offline_subagents();
        let nodes = dag::decompose(
            "实现模块：\n1. auth\n2. db\n3. api",
            dag::DagKind::FanOut { fanout: 2 },
        );
        let team = dag_team(&nodes);
        let outcome = team.run_p2p(&subagents, "实现模块").await;
        // 关键回归守卫：run_p2p 收集的成员数 == DAG 节点数（fan-out 3 个编码实现各自独立保留）
        assert_eq!(
            outcome.member_results.len(),
            nodes.len(),
            "FanOut 节点不应被 run_p2p 的角色键折叠"
        );
        // per-id 重建（与 run_team_dag 同源逻辑）：每个节点 id 唯一映射到一条产出
        let mut outputs: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for (n, (_, r)) in nodes.iter().zip(outcome.member_results.iter()) {
            outputs.insert(n.id.clone(), r.clone());
        }
        assert_eq!(
            outputs.len(),
            nodes.len(),
            "per-id 重建应产生与节点数一致的产出（无 fan-out 坍缩）"
        );
        let parts = dag::aggregate(&nodes, &outputs);
        assert_eq!(parts.len(), nodes.len(), "aggregate 应按节点数产出 parts");
    }

    /// A2/Q4 回归护栏：携带交付物义务的步骤（复合任务 / 计划子步骤）不得被
    /// 「联网检索快路」短路，否则「生成 HTML 网页 / PPT」这类步骤会退化为一次纯检索、
    /// 产物永不落盘（用户「4 秒已完成却无产物」的更深根因）。
    #[test]
    fn pipeline_substep_never_takes_web_search_fastpath() {
        const BASELINE: &str = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        let o = Orchestrator::new(cfg());
        // 复刻计划子步骤文本：标题 + 嵌入的原始复合目标（与 `plan::runner` 同构）。
        let step_task = format!(
            "【计划子步骤 step-2｜[网页] 生成 HTML 网页（output.html）。】\n\
             整体目标：{BASELINE}\n\n请完成上述子步骤。"
        );
        let a = o.analyze(&step_task);
        assert_eq!(
            a.strategy,
            AgentMode::Pipeline,
            "交付步骤应判为交付流水线（携带交付物义务）"
        );
        assert!(
            Orchestrator::is_web_search_intent(&step_task),
            "该步骤文本确实命中检索意图（搜索/新闻/今天）"
        );
        assert!(
            !Orchestrator::allows_web_search_fastpath(
                &step_task,
                matches!(a.strategy, AgentMode::Pipeline)
            ),
            "携带交付物义务的步骤不得被联网检索快路短路"
        );
        // 反向护栏：纯检索（无交付物）仍可走快路，既有能力不被削弱。
        let pure = "搜索今天的AI新闻";
        assert!(
            Orchestrator::allows_web_search_fastpath(
                pure,
                matches!(o.analyze(pure).strategy, AgentMode::Pipeline)
            ),
            "无交付物的纯检索应保留快路"
        );
    }

    // ===== A2/Q4 **调用点**护栏（#1）的测试替身 ==============

    /// 命中即计数的 fake 检索工具。
    ///
    /// 注入「只含本工具」的注册表后，内置检索快路**若被采用必然成功且可观测**
    /// （`hits += 1` 且工具返回非空），从而使「调用点是否被回退」成为可判定命题。
    struct CountingWebSearch {
        hits: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait]
    impl crate::mcp::registry::ToolExecutor for CountingWebSearch {
        fn name(&self) -> &str {
            "web_search"
        }

        fn description(&self) -> &str {
            "counting web_search (A2/Q4 test double)"
        }

        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(ToolResult::Success {
                data: "1. 《示例》AI 新闻标题\n2. 摘要：示例正文".to_string(),
                metadata: HashMap::new(),
            })
        }

        fn input_schema(&self) -> Value {
            json!({ "type": "object", "properties": { "q": { "type": "string" } } })
        }
    }

    /// A2/Q4 **调用点**回归护栏（#1）：驱动真实 `dispatch` → `dispatch_bloom` 快路。
    ///
    /// 只单测 helper [`Orchestrator::allows_web_search_fastpath`]（见上一条）挡不住
    /// 「把 `dispatch_bloom` 里那行判定改回无条件 `Self::is_web_search_intent(text)`」的回退——
    /// 那正是「4 秒已完成却无产物」的更深根因。本用例**注入 fake 检索工具并真正 dispatch 一条
    /// 携带交付物义务的计划子步骤**，断言快路未被采用：任何把调用点改回旧行为的改动都会变红。
    #[tokio::test]
    async fn dispatch_bloom_deliverable_step_never_shortcircuits_to_web_search() {
        const BASELINE: &str = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        let step_task = format!(
            "【计划子步骤 step-3｜[演示文稿] 生成 PPT（presentation.pptx）。】\n\
             整体目标：{BASELINE}\n\n请完成上述子步骤。"
        );

        // 前置：该步骤确实命中检索词，且携带交付物义务（Pipeline）——否则护栏无意义。
        let probe = Orchestrator::new(cfg());
        assert!(
            Orchestrator::is_web_search_intent(&step_task),
            "交付步骤文本确实命中检索意图（搜索/新闻/今天）"
        );
        assert_eq!(
            probe.analyze(&step_task).strategy,
            AgentMode::Pipeline,
            "交付步骤应携带交付物义务（Pipeline）"
        );

        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        // 注入只含 fake web_search 的注册表：快路若被采用必然成功 → 可判定。
        let mut reg = ToolRegistry::new();
        reg.register_local(Box::new(CountingWebSearch { hits: hits.clone() }));
        o.tool_registry = Arc::new(reg);
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        // 用 Bloom（DeepParallel → DualLeader）驱动。注：自 2026-10-13 起治理门已改为
        // 自动放行（不再硬阻断），OmniTranscend（OmniSpectrum → Cluster）同样可穿过；
        // 此处保留 Bloom 仅为与既有断言（Bloom 锚定冷启动）一致。
        o.set_mode(ModeKind::Bloom);
        o.set_solo_with_tools(true);

        // 驱动真实入口：交付步骤不得被快路吞掉（模型离线 → 常规回路返回 Err/超时均可接受）。
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch(&step_task)).await;

        let thinking = thinking_texts(&drain_bus(&mut rx));
        // 正控（防空转）：请求必须真的穿过治理门、抵达快路判定点之前的那条叙述——
        // 否则「未短路」可能只是因为请求被治理门拦下，断言将失去意义。
        assert!(
            !thinking.iter().any(|t| t.contains("治理门拦截")),
            "本用例路径不应被治理门拦下（否则空转）；thinking={thinking:?}"
        );
        assert!(
            thinking
                .iter()
                .any(|t| t.contains("Bloom 锚定冷启动") || t.contains("Bloom 并行编排")),
            "请求应真正进入 dispatch_bloom 主体（抵达快路判定点），否则护栏空转；thinking={thinking:?}"
        );
        assert_eq!(
            hits.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "携带交付物义务的步骤不得触发内置检索快路（fake web_search 被调用 = 调用点回退到旧行为）；thinking={thinking:?}"
        );
        assert!(
            !thinking
                .iter()
                .any(|t| t.contains("已直接用内置 web_search/web_research 工具抓取并综合")),
            "交付步骤不得发射快路短路文案；thinking={thinking:?}"
        );
    }

    /// A2/Q4 调用点护栏（#2，反向）：纯检索（无交付物）**仍**走快路，既有能力不被削弱。
    ///
    /// 与上一条配对：既防「交付步骤被短路」，也防「为堵回退而把快路整个关掉」。
    #[tokio::test]
    async fn dispatch_bloom_pure_search_still_uses_web_search_fastpath() {
        let pure = "搜索今天的AI新闻";
        assert_ne!(
            Orchestrator::new(cfg()).analyze(pure).strategy,
            AgentMode::Pipeline,
            "纯检索不应被判为交付流水线（否则快路本就不该走）"
        );

        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(offline_cfg());
        let mut reg = ToolRegistry::new();
        reg.register_local(Box::new(CountingWebSearch { hits: hits.clone() }));
        o.tool_registry = Arc::new(reg);
        o.set_event_bus(bus.clone(), "ws.bloom".to_string());
        o.set_mode(ModeKind::Bloom);

        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), o.dispatch(pure)).await;

        let thinking = thinking_texts(&drain_bus(&mut rx));
        assert!(
            !thinking.iter().any(|t| t.contains("治理门拦截")),
            "纯检索不应被治理门拦下；thinking={thinking:?}"
        );
        assert_eq!(
            hits.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "纯检索应触发内置检索快路恰好一次；thinking={thinking:?}"
        );
        assert!(
            thinking
                .iter()
                .any(|t| t.contains("已直接用内置 web_search/web_research 工具抓取并综合")),
            "纯检索应发射快路短路文案；thinking={thinking:?}"
        );
    }
    /// 首帧 `memberEstimate` 的取数口径：平铺给确定数，有依赖**整键省略**。
    ///
    /// 「有依赖」不是保守估计，而是**真的说不准**：下游是否派发取决于上游是否成功，
    /// 一旦上游失败，下游根本不会被 spawn。此时按契约 §3.3 **不写这一键**（不是写
    /// `null`），前端停在不确定态并用 `nodeTotal` 做上下文；拿计划数冒充会让分母
    /// 永远收不齐。
    #[test]
    fn member_estimate_omitted_when_dag_has_dependencies() {
        let flat = vec![spec("甲"), spec("乙")];
        assert_eq!(dispatched_estimate(&flat), Some(2));
        assert_eq!(dispatched_estimate(&[]), Some(0));

        let mut dependent = spec("乙");
        dependent.deps = vec!["甲".to_string()];
        let dag = vec![spec("甲"), dependent];
        assert_eq!(dispatched_estimate(&dag), None, "有依赖时必须整键省略");
    }

    fn spec(role: &str) -> SubtaskSpec {
        SubtaskSpec {
            role: role.to_string(),
            system_prompt: "你是通用执行者。".to_string(),
            task: role.to_string(),
            intent: IntentType::General,
            complexity: Complexity::Medium,
            deps: Vec::new(),
        }
    }

    /// 2026-11-02 可见性根因验收：**自动分派**选中的专家团队必须发布
    /// `session.event.progress`（kind=orchestration）的完整生命周期。
    ///
    /// 真机现场「未挂接 · 无可见进度事件」的根因就在 `dispatch_core` 的
    /// ExpertTeam/Cluster 分支：它直接 `team.run_p2p`，从未 `begin_orchestration`
    /// 也未给 subagents 装 progress reporter。`dispatch_team` 早已接好，唯独自动
    /// 分派这条生产链路漏了。本用例走真实入口 `dispatch`（不是直接调
    /// dispatch_team），并断言帧序列与前端订阅端契约一致。
    #[tokio::test]
    async fn auto_dispatch_expert_team_publishes_orchestration_progress_sequence() {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let body = r#"{"choices":[{"message":{"content":"已完成本角色任务。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}"#.to_string();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                tokio::spawn(async move {
                    let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                    let _ = socket.flush().await;
                });
            }
        });
        let mut config = Config::default();
        config.model.provider = "custom".to_string();
        config.model.model_name = "test-model".to_string();
        config.model.base_url = format!("http://{addr}");
        config.model.api_key = "offline-test".to_string();
        config.model.timeout_secs = 10;

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut o = Orchestrator::new(config.clone());
        o.set_mode(ModeKind::Agent);
        o.set_event_bus(bus.clone(), "ws.progress-probe".to_string());

        let text = "实现登录功能并编写单元测试";
        assert_eq!(
            o.analyze(text).strategy,
            AgentMode::ExpertTeam,
            "前置条件：该文本必须走自动专家团队分派（否则用例空转）"
        );
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(40), o.dispatch(text))
            .await
            .expect("dispatch 不应超时");
        let outcome = outcome.expect("专家团队应返回包含完成门禁判定的结果");
        assert!(
            !outcome.completion_verdict.allowed,
            "仅模型声称完成、没有验证证据时不能通过完成门禁"
        );
        assert!(!outcome.completion_verdict.warnings.is_empty());

        let frames: Vec<serde_json::Value> = drain_bus(&mut rx)
            .into_iter()
            .filter(|e| e.r#type == EventType::Progress)
            .map(|e| e.payload)
            .filter(|p| p.get("kind").and_then(serde_json::Value::as_str) == Some("orchestration"))
            .collect();
        let phases: Vec<&str> = frames
            .iter()
            .filter_map(|p| p.get("phase").and_then(serde_json::Value::as_str))
            .collect();
        println!("ORCHESTRATION_EVENT_SEQUENCE={phases:?}");
        assert_eq!(
            phases.first(),
            Some(&"run_started"),
            "首帧必须是 run_started：{phases:?}"
        );
        assert!(
            phases.iter().filter(|p| **p == "member_started").count() >= 2,
            "至少两名子体必须各发 member_started：{phases:?}"
        );
        assert!(
            phases.iter().filter(|p| **p == "member_completed").count() >= 2,
            "每名子体必须有终态 member_completed：{phases:?}"
        );
        assert!(
            phases.contains(&"lead_synthesizing"),
            "lead 综合阶段必须可见：{phases:?}"
        );
        assert_eq!(
            phases.last(),
            Some(&"run_failed"),
            "完成门禁拒绝时必须以失败终态结束：{phases:?}"
        );
        assert_eq!(
            phases
                .iter()
                .filter(|phase| matches!(**phase, "run_completed" | "run_failed"))
                .count(),
            1,
            "只能发布一个运行终态：{phases:?}"
        );
        let terminal = frames.last().unwrap();
        assert_eq!(terminal["ok"], false);
        assert_eq!(terminal["verificationStatus"], "blocked");
        assert_eq!(terminal["reply"], clip_text(&outcome.lead_reply, 8000));
        assert!(terminal["error"]
            .as_str()
            .unwrap()
            .contains("完成门禁未通过"));
        // payload 字段与前端 `useOrchestrationRuns` 的读取键逐一对齐：
        // runId / memberId / role / elapsedMs / summary 都必须存在且非空。
        let run_id = frames[0]["runId"].as_str().unwrap_or_default();
        assert!(run_id.starts_with("orch-"), "runId 形状不对：{run_id}");
        for frame in &frames {
            assert_eq!(
                frame["runId"].as_str(),
                Some(run_id),
                "所有帧必须同一 runId：{frame}"
            );
        }
        // 分母诚实：首帧要么带**实际派发人数**（与去重后的 member_started 个数一致），
        // 要么**整键缺席**（有依赖、后端说不准）。绝不允许出现「计划数」，也不写
        // `null`（缺键 = 不声称知道分母；`null` 会被读成「分母为空」）。
        // 两种情况下 `nodeTotal` 都应作为「计划节点总数」的纯上下文存在。
        let dispatched = frames
            .iter()
            .filter(|p| p["phase"] == "member_started")
            .filter_map(|p| p["memberId"].as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        match frames[0].get("memberEstimate") {
            Some(estimate) => {
                assert_eq!(
                    estimate.as_u64(),
                    Some(dispatched as u64),
                    "首帧 memberEstimate 必须等于实际派发数 {dispatched}：{}",
                    frames[0]
                );
                let node_total = frames[0]["nodeTotal"]
                    .as_u64()
                    .expect("平铺形态必须带 nodeTotal 做上下文");
                assert!(
                    node_total >= dispatched as u64,
                    "nodeTotal 是计划节点数，不得小于实际派发数：{}",
                    frames[0]
                );
            }
            None => {
                println!("MEMBER_ESTIMATE=ABSENT（有依赖，派发集不可预知）dispatched={dispatched}");
                assert!(
                    frames[0]["nodeTotal"].is_u64(),
                    "缺 memberEstimate 时必须给 nodeTotal 做上下文：{}",
                    frames[0]
                );
            }
        }
        let member_frame = frames
            .iter()
            .find(|p| p["phase"] == "member_started")
            .expect("应有 member_started");
        assert!(member_frame["memberId"]
            .as_str()
            .is_some_and(|v| !v.is_empty()));
        assert!(member_frame["role"].as_str().is_some_and(|v| !v.is_empty()));
        assert!(member_frame["task"].as_str().is_some_and(|v| !v.is_empty()));
        let done_frame = frames
            .iter()
            .find(|p| p["phase"] == "member_completed")
            .expect("应有 member_completed");
        assert!(done_frame["elapsedMs"].as_u64().is_some());
        assert!(done_frame["summary"]
            .as_str()
            .is_some_and(|v| !v.is_empty()));

        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let mut swarm = Orchestrator::new(config);
        swarm.set_mode(ModeKind::OmniTranscend);
        swarm.set_event_bus(bus, "ws.swarm-verdict".to_string());
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(40),
            swarm.dispatch_bloom("批量分析这 50 个模块的日志并整理成测试报告"),
        )
        .await
        .expect("蜂群测试不应超时")
        .expect("蜂群应返回完成门禁判定");
        assert!(!outcome.completion_verdict.allowed);
        let frames = drain_bus(&mut rx);
        assert!(frames.iter().any(|event| {
            event.payload["phase"] == "run_started"
                && event.payload["notice"]["code"] == "swarm_cost"
        }));
        let terminals: Vec<_> = frames
            .iter()
            .filter(|event| {
                matches!(
                    event.payload["phase"].as_str(),
                    Some("run_completed" | "run_failed")
                )
            })
            .collect();
        assert_eq!(terminals.len(), 1);
        assert_eq!(terminals[0].payload["phase"], "run_failed");
        assert_eq!(terminals[0].payload["ok"], false);
        assert_eq!(terminals[0].payload["verificationStatus"], "blocked");
        assert_eq!(
            terminals[0].payload["reply"],
            clip_text(&outcome.lead_reply, 8000)
        );
    }
}

/// 实时 DeepSeek 集成测试（默认忽略，需手动 `cargo test -- --ignored` 并配置 MARGUERITE_API_KEY）。
///
/// 目的：证明「接真实 LLM 后端」已闭环——`dispatch` 经 `ModelRouter → LLMClient → DeepSeek`
/// 产出真实 `lead_reply`，而非离线占位。运行前确保在进程环境或项目根 `.env` 中设置
/// `MARGUERITE_API_KEY`（以及可选的 `MARGUERITE_MODEL`）。
#[cfg(test)]
mod live_llm_tests {
    use super::*;
    use crate::persistence::config::Config;

    #[tokio::test]
    #[ignore = "需要真实 DeepSeek API Key 与网络；手动运行以验证 LLM 后端闭环"]
    async fn live_dispatch_produces_real_reply() {
        // Config::load 会自动从环境变量 / 项目根 .env 注入 MARGUERITE_API_KEY。
        let config = Config::load().expect("加载配置");
        assert!(
            !config.model.api_key.is_empty(),
            "未检测到 MARGUERITE_API_KEY：请在进程环境或 .env 中设置"
        );

        let mut o = Orchestrator::new(config);
        let outcome = o
            .dispatch("用一句话向初学者解释 Rust 的所有权（ownership）是什么。")
            .await
            .expect("dispatch 不应返回错误");

        assert!(
            !outcome.lead_reply.trim().is_empty(),
            "lead_reply 为空：LLM 后端未产出真实回复"
        );
        println!(
            "[live] strategy={:?} reply_len={}",
            outcome.strategy,
            outcome.lead_reply.len()
        );
        println!(
            "[live] reply_head={}",
            &outcome.lead_reply.chars().take(80).collect::<String>()
        );
    }

    #[tokio::test]
    #[ignore = "需要真实 DeepSeek API Key 与网络；手动运行以验证统一依赖执行体 run_p2p 端到端"]
    async fn live_run_p2p_dependency_real() {
        // 真实 LLM 联调：直接驱动「统一依赖执行体」Team::run_p2p + member_dep，
        // 证明跨波依赖调度与上游产出注入在真实后端下端到端闭环（非离线占位）。
        let config = Config::load().expect("加载配置");
        assert!(
            !config.model.api_key.is_empty(),
            "未检测到 MARGUERITE_API_KEY：请在进程环境或 .env 中设置"
        );

        let router = Arc::new(ModelRouter::new(&config));
        let reg = Arc::new(ToolRegistry::new());
        let subagents = SubAgentManager::new(SubAgentConfig::default(), reg, router);

        // 两波依赖：调研（无依赖） → 编码实现（依赖「调研」角色）。
        let team = Team::new()
            .member(
                "调研",
                "你是严谨的技术调研员，输出简洁准确。",
                "用一句话向初学者解释 Rust 的所有权（ownership）是什么。",
                IntentType::General,
                Complexity::Medium,
            )
            .member_dep(
                "编码实现",
                "你是资深 Rust 工程师，给出可运行示例。",
                "基于上游【调研】结论，给出一个演示所有权的最小 Rust 函数示例，并配一行中文说明。",
                IntentType::Code,
                Complexity::Medium,
                &["调研"],
            );

        let outcome = team.run_p2p(&subagents, "实现一个所有权教学示例").await;

        // 1) 两个成员都应被真实调度并收集（依赖调度生效，非离线占位）。
        assert_eq!(outcome.member_results.len(), 2, "应收集到 2 个成员结论");
        let roles: Vec<&str> = outcome
            .member_results
            .iter()
            .map(|(r, _)| r.as_str())
            .collect();
        assert!(roles.contains(&"调研"), "应保留调研角色");
        assert!(roles.contains(&"编码实现"), "应保留编码实现角色");

        // 2) 真实后端产出：不得是执行失败 / 未完成 / spawn 失败的占位串。
        for (role, res) in &outcome.member_results {
            assert!(
                !res.starts_with("[子专家") && !res.starts_with("[成员 spawn"),
                "成员 {} 返回真实产出，而非错误占位：{}",
                role,
                &res.chars().take(60).collect::<String>()
            );
            assert!(
                res.trim().len() > 20,
                "成员 {} 产出应非空且有实质内容",
                role
            );
        }

        // 3) 依赖顺序：编码实现应在调研之后（跨波调度生效的实证）。
        let idx_research = roles.iter().position(|&r| r == "调研").unwrap();
        let idx_impl = roles.iter().position(|&r| r == "编码实现").unwrap();
        assert!(
            idx_impl > idx_research,
            "编码实现（依赖方）应在调研之后被收集"
        );

        println!(
            "[live][run_p2p] research_len={} impl_len={}",
            outcome.member_results[0].1.len(),
            outcome.member_results[1].1.len()
        );
        println!(
            "[live][run_p2p] research_head={}",
            &outcome.member_results[0]
                .1
                .chars()
                .take(80)
                .collect::<String>()
        );
        println!(
            "[live][run_p2p] impl_head={}",
            &outcome.member_results[1]
                .1
                .chars()
                .take(160)
                .collect::<String>()
        );
    }
}

/// Bloom 锚定冷启动工具收窄（纯函数，离线可测；对齐 dsh-forge 首轮锚定 + 工具收窄）。
///
/// 将完整工具集按锚定态收窄为首轮应暴露的工具：
/// - `Anchored`  → Minimal 精确双工具（shell_exec / str_replace_editor）
/// - `Promoted`  → PTC 单一 run_code（注册名为 `code_exec`）
/// - `Full`      → **原样返回全工具面**（不再收窄）
///
/// 锚定模块的逻辑名与注册名通过 `ALIASES` 映射；若收窄后为空（工具未注册等异常），
/// 安全回退到完整工具集，绝不致工具全空导致 Bloom 不可用。
///
/// **历史缺陷（v0.2.10 修复）**：别名表曾把 `bash_persistent` 与 `run_code` 分别映射到
/// `bash_persistent` / `code` —— 两个名字在注册表里**都不存在**（真名是 `shell_exec` /
/// `code_exec`）。收窄后锚定期只剩 `str_replace_editor` 一件工具，模型自述「只有文件编辑器、
/// 联网检索无法执行」即由此而来；PTC 晋升后同理追加失败，工具面被永久锁死在 1 件。
pub(crate) fn bloom_anchor_tools(anchor: &AnchorState, tools: &[ToolDef]) -> Vec<ToolDef> {
    // Full = **全工具面**：收窄只服务于锚定冷启动。
    //
    // 历史缺陷：此处曾注释「完整面由调用方追加」，而**没有任何调用方追加**
    // （dispatch_bloom / dispatch_bloom_auto / swarm 三处都只是直接赋值）
    // → 即使阶段升到 Full，模型也永远只见 minimal∪{ptc_tool} 的 3 件工具。
    if anchor.is_full() {
        return tools.to_vec();
    }
    const ALIASES: &[(&str, &str)] = &[
        // 逻辑名 → 注册名（注册表来源：tools::builtin::register_builtin_tools）
        ("run_code", "code_exec"),
        ("code", "code_exec"),
        ("bash_persistent", "shell_exec"),
        ("shell_exec", "shell_exec"),
        ("str_replace_editor", "str_replace_editor"),
    ];
    let allowed: Vec<String> = anchor
        .active_tools()
        .iter()
        .map(|logical| {
            ALIASES
                .iter()
                .find(|(l, _)| *l == *logical)
                .map(|(_, real)| (*real).to_string())
                .unwrap_or_else(|| (*logical).to_string())
        })
        .collect();
    let narrowed: Vec<ToolDef> = tools
        .iter()
        .filter(|d| allowed.contains(&d.name))
        .cloned()
        .collect();
    if narrowed.is_empty() {
        tools.to_vec()
    } else {
        narrowed
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 编排阶段等待下游连通的超时（秒）。
const CONNECT_TIMEOUT_SECS: u64 = 20;
