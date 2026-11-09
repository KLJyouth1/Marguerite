//! P-10 真流式 agent 回路 + 输出去冗余（蒸馏 opencode `session/processor.ts`）
//!
//! ## 为什么需要它
//!
//! `runtime::run_tool_loop` 用 `chat_with_tools`（非流式）逐轮**攒齐再吐**：
//! 用户在整轮结束前看不到任何字，工具调用/结果也无从观测。这正是
//! `external/AUDIT_REPORT.md` 标记的 P1 缺口「agent loop 未真正 yield chunk」。
//!
//! ## 蒸馏来源（真读了本机源码）
//!
//! `external/opencode/packages/opencode/src/session/processor.ts`：
//! - **事件分类**（`start-step` / `text-delta` / `tool-call` / `tool-result` /
//!   `tool-error` / `finish-step` / `error`）—— agent 回路吐出的是**带类型的事件流**，
//!   不是一坨最终文本。本模块的 [`AgentEvent`] 是它的极简 Rust 对译。
//! - **doom-loop 检测**（`DOOM_LOOP_THRESHOLD = 3`，processor.ts:24/306-330）——
//!   若最近 N 次工具调用「工具名 + 入参」完全一致，说明模型卡在死循环，
//!   opencode 在此处触发 `permission.ask`；本模块极简为**如实上报并中止**。
//!
//! 未搬运 opencode 的 snapshot/patch、part 持久化、permission 交互、summary
//! 分叉等（依赖其 Effect 运行时与 SQLite part 表，超出极简范围）。
//!
//! ## 设计要点
//!
//! - **DI 接缝**：回路不自己建 HTTP 连接，而是接受一个「给定消息 → 产出
//!   [`StreamReceiver`]」的闭包。因此**无需网络即可单测**真流式行为。
//! - **诚实**：`TextDelta` 是**收到即转发**，不做任何缓冲攒批；事件顺序即真实时序。

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use chrono::Utc;
use tokio::sync::mpsc;

use crate::agent::runtime::parse_tool_args;
use crate::agent::tool_cycle::{
    observe_tool_steps, pauses_task, CircuitBreaker, ToolCall as CycleToolCall, ToolCycle,
    ToolResult,
};
use crate::agent::tool_schema::{discovery_query, ToolDisclosure, DISCOVER_TOOLS_NAME};
use crate::mcp::registry::ToolRegistry;
use crate::model::llm::{LLMChunk, ToolCall as LlmToolCall, ToolDef};
use crate::model::StreamReceiver;
use crate::types::Message;

/// opencode `DOOM_LOOP_THRESHOLD`（processor.ts:24）
///
/// **纠正阈值**：末尾连续这么多次「同名同参」调用 → 判定模型在重复自己，
/// **不中止整轮**，而是在工具结果里注入纠正提示（见 [`DOOM_LOOP_ABORT`]）。
pub const DOOM_LOOP_THRESHOLD: usize = 3;

/// doom-loop **硬中止阈值**：注入纠正提示后仍以完全相同参数重复到此数 → 判定卡死，
/// 如实上报并中止回路。
///
/// 历史缺陷（v0.2.10 修复）：此前只有一档阈值，命中即 `return Err` 炸掉整轮并触发
/// 「降级为纯文本推理」——在单工具锚定面下（模型手上只有 `str_replace_editor`），
/// 「同一编辑工具连续调用 3 次」是**必然发生**的正常轨迹，于是正常任务被误杀。
pub const DOOM_LOOP_ABORT: usize = 5;

/// 退化重复默认阈值：连续同一行重复达到此数即判定模型卡死并停止外发
pub const DEFAULT_REPEAT_THRESHOLD: usize = 3;

/// agent 回路事件（蒸馏 opencode processor.ts 的 stream part 分类）
///
/// 事件按**真实发生顺序**送出：`StepStart` → (`TextDelta`|`Thinking`)* →
/// `StepFinish` → (`ToolCall` → `ToolResult`)* → 下一轮 … → `Done`。
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// 本轮开始（对应 `start-step`），`round` 自 1 计
    StepStart { round: u32 },
    /// 增量正文（对应 `text-delta`）——**收到即转发**，无缓冲
    TextDelta { text: String },
    /// 增量思考链（与正文分离，避免污染输出）
    Thinking { text: String },
    /// 本轮结束（对应 `finish-step`）
    StepFinish { round: u32, reason: Option<String> },
    /// 模型请求调用工具（对应 `tool-call`）；`id` 为模型给出的调用 id（无则 `None`）
    ToolCall {
        id: Option<String>,
        name: String,
        arguments: String,
        /// 引擎真实审批裁决（`approved` / `pending` / `denied`）。
        /// 仅对「直接驱动本机」的高自主工具（computer_use …）有值，其余为 `None`
        /// （不伪造字段）。
        approval: Option<String>,
    },
    /// 工具执行结果（对应 `tool-result` / `tool-error`）；`ok=false` 表示错误或超时。
    /// `id` 与对应 [`AgentEvent::ToolCall`] 的 id 一致 —— 供前端**精确配对**，
    /// 不再靠「工具名 + 时钟」猜身份（那会让同毫秒的同名调用互相吞并 / 结果另起一条）。
    ToolResult {
        id: Option<String>,
        name: String,
        output: String,
        ok: bool,
        /// 与 `ToolCall` 同源的审批裁决（approved / pending / denied）。
        approval: Option<String>,
    },
    /// 检测到 doom-loop：同一工具 + 同一入参连续重复（对应 processor.ts:306-330）
    DoomLoop { tool: String, repeats: usize },
    /// 正文因退化重复被抑制（输出去冗余，如实上报而非静默截断）
    OutputSuppressed { repeated_line: String },
    /// 回路收敛，给出最终文本
    Done { text: String },
    /// 出错（对应 `error`）
    ///
    /// R65/B1：`code` 为**稳定错误码**（来自 `model::error_taxonomy::code_of`，如
    /// `AUTH_FAILED`）；前端按码本地化，而不是回显 `message`（后者可能是上游英文正文
    /// 或内部术语）。无法归类时为 `None`，前端回退到服务端文案。
    Error {
        message: String,
        code: Option<String>,
    },
    /// P2-9 / A1-4：自适应预算终止。`reason` 是用户可读原因，
    /// `can_continue` 表示额度类终止（可点「继续执行」）还是病态循环（不建议继续）。
    BudgetExhausted {
        kind: String,
        limit: u64,
        used: u64,
        remaining: u64,
        partial_text: String,
        reason: String,
        can_continue: bool,
    },
    /// A1-4：预算用量快照（每轮/扩容后下发，前端显示「已用 / 剩余」）。
    BudgetUpdate { payload: serde_json::Value },
}

/// 流式聚合器：边收边分离思考链、边检测退化重复（蓝图 §2.3 输出去冗余）
///
/// **诚实边界**：只抑制「**连续整行完全相同**」达到阈值的退化输出 —— 这是真实存在的
/// 模型卡死失效模式，判定确定性、可单测。**不做**任何语义去重（那会误删合法重复内容）。
#[derive(Debug, Clone)]
pub struct StreamAggregator {
    content: String,
    thinking: String,
    /// 尚未遇到换行的行尾残片
    pending_line: String,
    /// 最近一条完整行
    last_line: String,
    /// 最近一条完整行连续重复次数（含首次出现，故初值 0）
    repeat_run: usize,
    repeat_threshold: usize,
    suppressed: bool,
    /// 触发抑制的那一行（供上报）
    suppressed_line: Option<String>,
}

impl StreamAggregator {
    pub fn new(repeat_threshold: usize) -> Self {
        Self {
            content: String::new(),
            thinking: String::new(),
            pending_line: String::new(),
            last_line: String::new(),
            repeat_run: 0,
            repeat_threshold: repeat_threshold.max(2),
            suppressed: false,
            suppressed_line: None,
        }
    }

    /// 吞入一块，返回**应实际外发**的正文增量；`None` 表示无正文或已被抑制。
    ///
    /// 思考链无论如何都只进 `thinking`，绝不混入正文（输出去冗余的第一层）。
    /// 正文增量**逐字原样**返回 —— 不攒批、不改写，保证 CLI 渲染即真实时序。
    pub fn push(&mut self, chunk: &LLMChunk) -> Option<String> {
        if let Some(t) = &chunk.thinking {
            self.thinking.push_str(t);
        }
        let content = chunk.content.as_deref()?;
        if content.is_empty() {
            return None;
        }
        self.scan_lines(content);
        // 无论是否抑制都完整累积，便于事后审计「到底重复了什么」
        self.content.push_str(content);
        if self.suppressed {
            None
        } else {
            Some(content.to_string())
        }
    }

    /// 逐字符推进行缓冲，在每条**完整行**上做退化重复判定。
    ///
    /// 空行不参与判定 —— 否则段落间的连续空行会被误判为退化输出。
    fn scan_lines(&mut self, content: &str) {
        for ch in content.chars() {
            if ch != '\n' {
                self.pending_line.push(ch);
                continue;
            }
            let line = std::mem::take(&mut self.pending_line)
                .trim_end()
                .to_string();
            if line.is_empty() {
                continue;
            }
            if line == self.last_line {
                self.repeat_run += 1;
            } else {
                self.last_line = line;
                self.repeat_run = 1;
            }
            if self.repeat_run >= self.repeat_threshold && !self.suppressed {
                self.suppressed = true;
                self.suppressed_line = Some(self.last_line.clone());
            }
        }
    }

    /// 已累积的正文（含被抑制前的部分）
    pub fn content(&self) -> &str {
        &self.content
    }

    /// 已累积的思考链（与正文严格分离）
    pub fn thinking(&self) -> &str {
        &self.thinking
    }

    /// 是否已因退化重复停止外发
    pub fn is_suppressed(&self) -> bool {
        self.suppressed
    }

    /// 触发抑制的那一行
    pub fn suppressed_line(&self) -> Option<&str> {
        self.suppressed_line.as_deref()
    }
}

impl Default for StreamAggregator {
    fn default() -> Self {
        Self::new(DEFAULT_REPEAT_THRESHOLD)
    }
}

/// doom-loop 检测（蒸馏 opencode processor.ts:306-330）
///
/// `calls` 为按时序排列的 `(工具名, 入参原文)`。若**末尾连续 `threshold` 次**完全一致，
/// 返回 `Some((工具名, threshold))`，否则 `None`。不足 `threshold` 次一律 `None`
/// （opencode 同样要求 `recentParts.length === DOOM_LOOP_THRESHOLD`）。
///
/// 判定只看**逐字节一致**的 `(名, 参)` —— 入参有任何变化即视为模型仍在推进，
/// 不误伤合法的多次同名调用（如逐个文件读取）。
pub fn detect_doom_loop(calls: &[(String, String)], threshold: usize) -> Option<(String, usize)> {
    if threshold == 0 || calls.len() < threshold {
        return None;
    }
    let tail = &calls[calls.len() - threshold..];
    let first = &tail[0];
    if tail.iter().all(|c| c == first) {
        Some((first.0.clone(), threshold))
    } else {
        None
    }
}

/// 真流式工具回路：逐块转发正文，逐次上报工具调用与结果。
///
/// 与 `runtime::run_tool_loop` 语义一致（plan → act → observe，最终返回收敛文本），
/// 但**不再攒齐再吐**：每收到一个正文增量立刻经 `events` 送出。
///
/// - `history`：须已含本轮 User 消息；回路会把 `Message::Tool` 与最终 `Message::Assistant` 追加进去。
/// - `round_stream`：DI 接缝 —— 给定本轮完整消息序列，产出该轮的 [`StreamReceiver`]。
///   生产接线传 `|msgs| client.chat_stream_with_tools(&msgs, tools)`；测试传合成流。
/// - `events`：事件汇。接收端提前关闭不会中断回路（尽力投递，忽略 send 错误）。
pub async fn run_tool_loop_streaming<F, Fut>(
    history: &mut Vec<Message>,
    registry: Arc<ToolRegistry>,
    events: mpsc::Sender<AgentEvent>,
    max_rounds: u32,
    mut round_stream: F,
) -> Result<String>
where
    F: FnMut(Vec<Message>) -> Fut,
    Fut: Future<Output = Result<StreamReceiver>>,
{
    run_tool_loop_streaming_inner(
        history,
        StreamingLoopParams {
            registry,
            disclosure: None,
            events,
            max_rounds,
            session: None,
            limits: crate::agent::turn_budget::limits_from_env(),
            checkpoint: None,
            provider_base_url: None,
            network_recovery_policy: None,
        },
        move |messages, _tools| round_stream(messages),
    )
    .await
}

/// 带按需 schema 发现的流式工具回路。旧入口仍保持固定工具面的兼容契约。
pub async fn run_tool_loop_streaming_with_disclosure<F, Fut>(
    history: &mut Vec<Message>,
    registry: Arc<ToolRegistry>,
    disclosure: ToolDisclosure,
    events: mpsc::Sender<AgentEvent>,
    max_rounds: u32,
    round_stream: F,
) -> Result<String>
where
    F: FnMut(Vec<Message>, Vec<ToolDef>) -> Fut,
    Fut: Future<Output = Result<StreamReceiver>>,
{
    run_tool_loop_streaming_inner(
        history,
        StreamingLoopParams {
            registry,
            disclosure: Some(disclosure),
            events,
            max_rounds,
            session: None,
            limits: crate::agent::turn_budget::limits_from_env(),
            checkpoint: None,
            provider_base_url: None,
            network_recovery_policy: None,
        },
        round_stream,
    )
    .await
}

/// 流式工具回路的静态参数。
///
/// 存在的理由：公开入口此前有 8 个位置参数，触发 `clippy::too_many_arguments`
/// 且调用方极易写错顺序（`session` 与 `limits` 都是 `Option`/结构体，错位不会被
/// 类型检查抓住）。收成一个具名结构体后入口只剩 3 个参数。
pub struct StreamingLoopParams {
    pub registry: Arc<ToolRegistry>,
    pub disclosure: Option<ToolDisclosure>,
    pub events: mpsc::Sender<AgentEvent>,
    pub max_rounds: u32,
    pub session: Option<String>,
    pub limits: crate::agent::turn_budget::TurnBudgetLimits,
    /// 回合级断点库；`None` = 不落断点（测试入口/无会话）。
    ///
    /// 生产由 `runtime.rs` 传入进程级共享库；单测传临时库以验证续跑。
    pub checkpoint: Option<crate::agent::turn_checkpoint::SharedTurnCheckpoint>,
    /// Provider 根地址；网络退避后用 HEAD 做轻量恢复探测。
    pub provider_base_url: Option<String>,
    /// 测试可注入毫秒级恢复策略；生产传 `None`，继续从环境读取原退避常量。
    pub network_recovery_policy: Option<crate::agent::network_recovery::NetworkRecoveryPolicy>,
}

/// 带显式单 turn 预算的流式回路（A1-4：按模式/请求体量区分预算）。
pub async fn run_tool_loop_streaming_with_limits<F, Fut>(
    history: &mut Vec<Message>,
    params: StreamingLoopParams,
    round_stream: F,
) -> Result<String>
where
    F: FnMut(Vec<Message>, Vec<ToolDef>) -> Fut,
    Fut: Future<Output = Result<StreamReceiver>>,
{
    run_tool_loop_streaming_inner(history, params, round_stream).await
}

/// 带按需 schema 发现 + 会话标识的流式工具回路（E12）。
///
/// `session` 用于在工具输出**真正写进 `Message::Tool` 时**计入上下文令牌台账。
/// 事件桥（`gateway::chat`）随后收到同一条 `ToolResult` 时会按同一 `call_id`
/// 认领失败并跳过，故两条路径不会重复计数。
pub async fn run_tool_loop_streaming_with_disclosure_and_session<F, Fut>(
    history: &mut Vec<Message>,
    registry: Arc<ToolRegistry>,
    disclosure: ToolDisclosure,
    events: mpsc::Sender<AgentEvent>,
    max_rounds: u32,
    session: Option<String>,
    round_stream: F,
) -> Result<String>
where
    F: FnMut(Vec<Message>, Vec<ToolDef>) -> Fut,
    Fut: Future<Output = Result<StreamReceiver>>,
{
    run_tool_loop_streaming_inner(
        history,
        StreamingLoopParams {
            registry,
            disclosure: Some(disclosure),
            events,
            max_rounds,
            session,
            limits: crate::agent::turn_budget::limits_from_env(),
            checkpoint: None,
            provider_base_url: None,
            network_recovery_policy: None,
        },
        round_stream,
    )
    .await
}

/// 回合断点写入器：fence 来自认领（`Fresh`/`Resumed`），迟到写入被库拒绝后停写。
struct TurnCheckpointWriter {
    store: crate::agent::turn_checkpoint::SharedTurnCheckpoint,
    cp: crate::agent::turn_checkpoint::TurnCheckpoint,
    /// 认领时已存在的副作用序号条数：下标 `< restored_effects` 才是「上一进程留下」，
    /// 本进程新记的序号不得被当成「可能已执行过」。
    restored_effects: usize,
    /// 已被更新的 writer 接管：此后只读不写，绝不覆盖更新的一轮状态。
    lost: bool,
}

impl TurnCheckpointWriter {
    /// 认领当前回合；返回 `(writer, 恢复的批次, 起始 round, 是否已被其他 writer 接管)`。
    ///
    /// 只有 `turn_anchor` 可用（`session + turn-<n>`）时才认领：没有稳定回合标识
    /// 就没有可复现的断点键，此时宁可不落断点，也不伪造。
    fn claim(
        store: crate::agent::turn_checkpoint::SharedTurnCheckpoint,
        session: &str,
        history: &mut Vec<Message>,
    ) -> (
        Option<Self>,
        Option<crate::agent::turn_checkpoint::BatchState>,
        u32,
        bool,
    ) {
        use crate::agent::turn_checkpoint::{CheckpointMessage, Claim, TurnCheckpoint};
        let Some(anchor) = crate::session::turn_anchor::current() else {
            return (None, None, 1, false);
        };
        if anchor.session != session {
            return (None, None, 1, false);
        }
        let claim = {
            let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
            guard.claim(session, &anchor.turn, "stream-loop")
        };
        match claim {
            Claim::Fresh { fence } => {
                let mut cp = TurnCheckpoint::empty(session, &anchor.turn, "stream-loop", fence);
                cp.messages = history.iter().map(Into::into).collect();
                (
                    Some(Self {
                        store,
                        cp,
                        restored_effects: 0,
                        lost: false,
                    }),
                    None,
                    1,
                    false,
                )
            }
            Claim::Resumed { checkpoint } => {
                // 从断点恢复转录，而不是整轮重来。
                let restored: Vec<Message> = checkpoint
                    .messages
                    .iter()
                    .map(CheckpointMessage::to_message)
                    .collect();
                if !restored.is_empty() {
                    history.clear();
                    history.extend(restored);
                }
                let round = checkpoint.round.max(1);
                let batch = checkpoint.batch.clone();
                tracing::info!(
                    target: "marguerite.turn_checkpoint",
                    session = %checkpoint.session,
                    turn = %checkpoint.turn,
                    round,
                    pending = batch.as_ref().map(|b| b.calls.len().saturating_sub(b.next_index)).unwrap_or(0),
                    effects = checkpoint.effects.len(),
                    fence = checkpoint.fence,
                    "回合断点已接管：从断点继续（不整轮重来）"
                );
                let restored_effects = checkpoint.effects.len();
                (
                    Some(Self {
                        store,
                        cp: *checkpoint,
                        restored_effects,
                        lost: false,
                    }),
                    batch,
                    round,
                    false,
                )
            }
            Claim::Completed => (None, None, 1, false),
            Claim::Stale => (None, None, 1, true),
        }
    }

    fn save(
        &mut self,
        history: &[Message],
        round: u32,
        batch: Option<crate::agent::turn_checkpoint::BatchState>,
    ) -> Result<()> {
        if self.lost {
            return Err(anyhow!(
                "turn_checkpoint_stale: 回合已被其他 writer 接管，本次不重复执行"
            ));
        }
        self.cp.round = round;
        self.cp.messages = history.iter().map(Into::into).collect();
        self.cp.batch = batch;
        let outcome = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .save(&self.cp);
        self.after_write(outcome);
        if self.lost {
            return Err(anyhow!(
                "turn_checkpoint_stale: 回合已被其他 writer 接管，本次不重复执行"
            ));
        }
        Ok(())
    }

    fn complete(&mut self, history: &[Message], round: u32) -> Result<()> {
        if self.lost {
            return Err(anyhow!(
                "turn_checkpoint_stale: 回合已被其他 writer 接管，本次不重复执行"
            ));
        }
        self.cp.round = round;
        self.cp.messages = history.iter().map(Into::into).collect();
        self.cp.batch = None;
        let outcome = self
            .store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .complete(&self.cp);
        self.after_write(outcome);
        if self.lost {
            return Err(anyhow!(
                "turn_checkpoint_stale: 回合已被其他 writer 接管，本次不重复执行"
            ));
        }
        Ok(())
    }

    fn after_write(&mut self, outcome: crate::agent::turn_checkpoint::SaveOutcome) {
        use crate::agent::turn_checkpoint::SaveOutcome;
        match outcome {
            SaveOutcome::Saved => {}
            SaveOutcome::StaleFence => {
                self.lost = true;
                tracing::warn!(
                    target: "marguerite.turn_checkpoint",
                    session = %self.cp.session,
                    turn = %self.cp.turn,
                    fence = self.cp.fence,
                    "回合断点写入被拒（stale fence）：已被更新的回合接管，本 writer 停写"
                );
            }
            SaveOutcome::Failed => {
                tracing::warn!(
                    target: "marguerite.turn_checkpoint",
                    session = %self.cp.session,
                    "回合断点写入失败（忽略，不阻断对话）"
                );
            }
        }
    }

    /// 记录一次外写（幂等键与 `tools::reliability` 同源）。
    ///
    /// 返回 `(序号, 是否为上一进程留下的记录)`；只有后者才允许触发「不可重放」判定。
    fn note_effect(
        &mut self,
        tool: &str,
        call: &LlmToolCall,
        args: &HashMap<String, String>,
        record_new: bool,
    ) -> Option<(crate::agent::turn_checkpoint::EffectOccurrence, bool)> {
        if !crate::tools::reliability::classify_tool(tool).uses_ledger() {
            return None;
        }
        // 只在「认领前就存在」的序号里找同一次调用；本进程刚记的序号不能算历史外写。
        if let Some(existing) = self
            .cp
            .effects
            .iter()
            .take(self.restored_effects)
            .find(|e| e.call_id == call.id && e.tool == tool)
        {
            return Some((existing.clone(), true));
        }
        if !record_new {
            return None;
        }
        let scope = crate::tools::reliability::ToolExecutionScope::ambient();
        let key = crate::tools::reliability::idempotency_key(&scope, tool, args);
        let occurrence = crate::agent::turn_checkpoint::EffectOccurrence {
            seq: self.cp.effects.len() as u64 + 1,
            tool: tool.to_string(),
            call_id: call.id.clone(),
            idem_key: key,
        };
        self.cp.effects.push(occurrence.clone());
        Some((occurrence, false))
    }
}

/// 断点结果 → 运行时结果（`output` 是原始文本，避免重复加 `[工具错误]` 前缀）。
fn checkpoint_outcome_to_result(
    outcome: &crate::agent::turn_checkpoint::ToolOutcome,
) -> ToolResult {
    if outcome.ok {
        ToolResult::Success {
            data: outcome.output.clone(),
            metadata: HashMap::new(),
        }
    } else {
        ToolResult::Error {
            code: outcome
                .code
                .clone()
                .unwrap_or_else(|| "TOOL_ERROR".to_string()),
            message: outcome.output.clone(),
        }
    }
}

/// 运行时结果 → 断点结果。
fn tool_result_to_checkpoint(
    call: &LlmToolCall,
    result: &ToolResult,
    replayed: bool,
) -> crate::agent::turn_checkpoint::ToolOutcome {
    let pending = crate::agent::turn_checkpoint::PendingCall {
        id: call.id.clone(),
        name: call.name.clone(),
        arguments: call.arguments.clone(),
    };
    match result {
        ToolResult::Success { data, .. } => crate::agent::turn_checkpoint::ToolOutcome {
            call: pending,
            ok: true,
            output: data.clone(),
            code: None,
            replayed,
        },
        ToolResult::Error { message, code } => crate::agent::turn_checkpoint::ToolOutcome {
            call: pending,
            ok: false,
            output: message.clone(),
            code: Some(code.clone()),
            replayed,
        },
        ToolResult::Timeout {
            tool_name,
            duration,
        } => crate::agent::turn_checkpoint::ToolOutcome {
            call: pending,
            ok: false,
            output: format!("工具 `{tool_name}` 超时（{}ms）", duration.as_millis()),
            code: Some(crate::tools::timeout_policy::TIMEOUT_CODE.to_string()),
            replayed,
        },
    }
}

/// 构造当前批次的断点快照：`next_index` = 下一个待执行下标。
fn build_batch_state(
    calls: &[LlmToolCall],
    results: &[ToolResult],
    replayed: &[bool],
    next_index: usize,
    thinking: &Option<String>,
) -> crate::agent::turn_checkpoint::BatchState {
    let done = calls
        .iter()
        .take(results.len())
        .zip(results.iter())
        .zip(replayed.iter().copied().chain(std::iter::repeat(false)))
        .map(|((call, result), replayed)| tool_result_to_checkpoint(call, result, replayed))
        .collect();
    crate::agent::turn_checkpoint::BatchState {
        calls: calls
            .iter()
            .map(|call| crate::agent::turn_checkpoint::PendingCall {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: call.arguments.clone(),
            })
            .collect(),
        done,
        next_index,
        thinking: thinking.clone(),
    }
}

/// 工具结果 → 事件/文本载荷（成功原样；错误带稳定码前缀；超时单独文案）。
fn result_event_payload(res: &ToolResult) -> (String, bool) {
    match res {
        ToolResult::Success { data, .. } => (data.clone(), true),
        ToolResult::Error { message, code } => (format!("[工具错误 {code}] {message}"), false),
        ToolResult::Timeout { tool_name, .. } => (format!("[工具超时] {tool_name}"), false),
    }
}

/// 恢复时判定：现有账本是否已明确「同键已完成」。
///
/// 只有明确 `completed` 才允许让工具层走「复用缓存结果」路径（不会真派发）；
/// 其余（`started` / `unknown` / 无记录）一律按 unknown 处理，绝不重放副作用。
fn ledger_has_completed(session: &str, turn: &str, idem_key: &str) -> bool {
    let filter = crate::tools::reliability::LedgerFilter {
        session: Some(session.to_string()),
        turn: Some(turn.to_string()),
        state: Some("completed".to_string()),
    };
    crate::tools::reliability::global()
        .list_ledger_entries(&filter, 500)
        .map(|entries| entries.iter().any(|e| e.idem_key == idem_key))
        .unwrap_or(false)
}

/// 流式中断后的续跑输入：checkpoint 保留半截助手消息；请求额外带一条
/// 不重复前缀的临时指引（临时指引不进入最终历史）。
fn partial_retry_messages(
    history: &[Message],
    agg: &StreamAggregator,
) -> Option<(Vec<Message>, Vec<Message>)> {
    if agg.content().is_empty() && agg.thinking().is_empty() {
        return None;
    }
    let mut checkpoint = history.to_vec();
    checkpoint.push(Message::Assistant {
        content: agg.content().to_string(),
        thinking: (!agg.thinking().is_empty()).then(|| agg.thinking().to_string()),
        timestamp: Utc::now(),
    });
    let mut request = checkpoint.clone();
    request.push(Message::System {
        content: "上一次模型响应在网络中断前已输出以上助手内容。请从中断点继续，不要重复已输出内容，不要重新执行任何已完成工具调用。"
            .to_string(),
        timestamp: Utc::now(),
    });
    Some((checkpoint, request))
}

/// 在同一模型 round 内等待网络恢复。退避期间只发状态，不发 Error；
/// `chat.abort` 可直接中止本 future，因此等待与探测都可被用户取消。
async fn wait_for_provider_network(
    events: &mpsc::Sender<AgentEvent>,
    recovery: &mut crate::agent::network_recovery::NetworkRecovery,
    provider_base_url: Option<&str>,
    round: u32,
    code: Option<&str>,
) -> bool {
    loop {
        let Some(delay) = recovery.next_delay(round) else {
            tracing::warn!(
                target: "marguerite.network_recovery",
                round,
                attempts = recovery.attempts(),
                elapsed_ms = recovery.elapsed_ms(),
                "网络恢复预算耗尽：保留断点，转人工继续"
            );
            return false;
        };
        let delay_ms = delay.as_millis() as u64;
        let waiting_at_ms = crate::agent::task_checkpoint::now_ms();
        let _ = events
            .send(AgentEvent::BudgetUpdate {
                payload: serde_json::json!({
                    "kind": "retry_scheduled",
                    "scope": "provider",
                    "phase": "waiting_network",
                    "code": code,
                    "round": round,
                    "attempt": recovery.attempts(),
                    "max_attempts": recovery.max_attempts(),
                    "delay_ms": delay_ms,
                    "elapsed_ms": recovery.elapsed_ms(),
                    "max_wait_ms": recovery.max_wait_ms(),
                    "waiting_at_ms": waiting_at_ms,
                    "cancelable": true,
                }),
            })
            .await;
        tracing::info!(
            target: "marguerite.network_recovery",
            round,
            attempt = recovery.attempts(),
            delay_ms,
            waiting_at_ms,
            "网络中断，等待恢复"
        );
        tokio::time::sleep(delay).await;
        if let Some(url) = provider_base_url {
            if let Err(err) = crate::agent::network_recovery::probe_provider(url).await {
                tracing::info!(
                    target: "marguerite.network_recovery",
                    round,
                    error = %err,
                    "网络恢复探测仍不可达，继续有界等待"
                );
                continue;
            }
        }
        let recovered_at_ms = crate::agent::task_checkpoint::now_ms();
        let _ = events
            .send(AgentEvent::BudgetUpdate {
                payload: serde_json::json!({
                    "kind": "retry_scheduled",
                    "scope": "provider",
                    "phase": "network_recovered",
                    "round": round,
                    "attempt": recovery.attempts(),
                    "recovered_at_ms": recovered_at_ms,
                }),
            })
            .await;
        tracing::info!(
            target: "marguerite.network_recovery",
            round,
            recovered_at_ms,
            "网络已恢复：自动续跑原模型 round"
        );
        return true;
    }
}

async fn run_tool_loop_streaming_inner<F, Fut>(
    history: &mut Vec<Message>,
    params: StreamingLoopParams,
    mut round_stream: F,
) -> Result<String>
where
    F: FnMut(Vec<Message>, Vec<ToolDef>) -> Fut,
    Fut: Future<Output = Result<StreamReceiver>>,
{
    let StreamingLoopParams {
        registry,
        mut disclosure,
        events,
        max_rounds,
        session,
        limits: budget_limits,
        checkpoint,
        provider_base_url,
        network_recovery_policy,
    } = params;
    let cycle = ToolCycle::new(registry).with_session(session.clone());
    // P3-1 长任务熔断：每条 turn 一个熔断器（`task_id` 同时是可回滚点标识）。
    // 每条 turn 新建 → 上一次任务的错误计数不会继承到下一次（状态有界）。
    let mut breaker = CircuitBreaker::new(format!(
        "tool-turn-{}-{}",
        session.as_deref().unwrap_or("agent"),
        crate::agent::task_checkpoint::now_ms()
    ));
    // 按时序累积的 `(工具名, 入参)`，仅用于 doom-loop 判定
    let mut call_log: Vec<(String, String)> = Vec::new();
    // A1-4：自适应预算（基线分层 + 有进展才扩容 + 只拦病态循环）。
    let mut budget =
        crate::agent::turn_budget::AdaptiveBudget::new(budget_limits, std::time::Instant::now());
    // 审批被拒/超时后，同一命令再次出现 → 立即终止（不等 3 次重复）。
    let mut approval_blocked = crate::agent::turn_budget::ApprovalBlockedSet::new();
    // 自省型直答轮的探测命令守卫（只拦 netstat/Get-Process/ps 这类本机探测）。
    let request_text = history
        .iter()
        .rev()
        .find_map(|message| match message {
            Message::User { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .unwrap_or_default()
        .to_string();
    // W4.4：反脚本守卫的「本 turn 已纠偏能力」必须跨轮保留（第二次放行），
    // 不能每轮清空——否则模型每次重试都会再被拒一次，直到预算耗尽。
    let mut corrected_capabilities = std::collections::HashSet::new();
    // 回合级断点：有稳定回合锚点才落盘；有未完成断点则从这里续跑。
    let (mut cp_writer, resume_batch, start_round, checkpoint_stale) =
        match (checkpoint, session.as_deref()) {
            (Some(store), Some(sess)) => {
                let (writer, batch, round, stale) =
                    TurnCheckpointWriter::claim(store, sess, history);
                (writer, batch, round, stale)
            }
            _ => (None, None, 1, false),
        };
    if checkpoint_stale {
        return Err(anyhow!(
            "turn_checkpoint_stale: 回合已被其他 writer 接管，本次不重复执行"
        ));
    }
    let mut resume_round: Option<(u32, crate::agent::turn_checkpoint::BatchState)> =
        resume_batch.map(|batch| (start_round, batch));
    let mut network_recovery = network_recovery_policy.map_or_else(
        crate::agent::network_recovery::NetworkRecovery::from_env,
        crate::agent::network_recovery::NetworkRecovery::new,
    );

    for round in start_round..=max_rounds {
        budget.record_step();
        if let Some(session_key) = session.as_deref() {
            crate::agent::energy_budget::record_step(session_key);
            if let Some(stop) = crate::agent::energy_budget::decide_for(session_key) {
                if stop.get("kind").and_then(serde_json::Value::as_str)
                    == Some("budget.energy.stop")
                {
                    return Err(anyhow!("budget_exhausted: {stop}"));
                }
            }
        }
        let mut round_messages = history.clone();
        match budget.decide(std::time::Instant::now()) {
            crate::agent::turn_budget::BudgetDecision::Continue => {}
            crate::agent::turn_budget::BudgetDecision::Expanded { .. } => {
                let _ = events
                    .send(AgentEvent::BudgetUpdate {
                        payload: budget.snapshot(),
                    })
                    .await;
            }
            crate::agent::turn_budget::BudgetDecision::Warn { hint } => {
                // 只注进本轮请求，不写进历史（一次性提醒不该固化成永久上下文）。
                round_messages.push(Message::System {
                    content: hint,
                    timestamp: Utc::now(),
                });
            }
            crate::agent::turn_budget::BudgetDecision::Stop {
                reason,
                detail,
                breach,
            } => {
                let partial_text = crate::agent::runtime::last_assistant_text(history);
                let _ = events
                    .send(AgentEvent::BudgetExhausted {
                        kind: breach.kind_str().to_string(),
                        limit: breach.limit,
                        used: breach.used,
                        remaining: breach.remaining,
                        partial_text: partial_text.clone(),
                        reason: format!("{detail}（{}）", reason.as_str()),
                        can_continue: breach.can_continue(),
                    })
                    .await;
                return Err(anyhow!(
                    "budget_exhausted: {}",
                    breach.to_json(&partial_text, None)
                ));
            }
        }
        let _ = events.send(AgentEvent::StepStart { round }).await;

        // 恢复批次：跳过本轮模型请求，直接从 pending 调用继续（不整轮重来）。
        let resumed_batch = match resume_round.take() {
            Some((batch_round, batch)) if batch_round == round => Some((batch_round, batch)),
            other => {
                // round 不匹配（理论上不发生）：保留批次，下一轮再消费。
                resume_round = other;
                None
            }
        };
        let mut results: Vec<ToolResult> = Vec::new();
        let mut replayed_flags: Vec<bool> = Vec::new();
        let mut tool_calls: Vec<LlmToolCall> = Vec::new();
        let round_thinking: Option<String>;

        if let Some((_, batch)) = resumed_batch {
            tool_calls = batch
                .calls
                .iter()
                .map(|c| LlmToolCall {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    arguments: c.arguments.clone(),
                })
                .collect();
            results = batch
                .done
                .iter()
                .map(checkpoint_outcome_to_result)
                .collect();
            replayed_flags = batch.done.iter().map(|o| o.replayed).collect();
            round_thinking = batch.thinking.clone();
            tracing::info!(
                target: "marguerite.turn_checkpoint",
                round,
                total = batch.calls.len(),
                done = batch.done.len(),
                pending = batch.calls.len().saturating_sub(batch.next_index),
                "回合断点续跑：跳过第 {round} 轮模型请求，从 pending 调用继续"
            );
            // 事件不在这里发：ToolCall 在下方的统一循环里按全部调用发出，
            // ToolResult 在结果回灌处发出 —— 只发一次，避免恢复造成重复卡片。
            let _ = events
                .send(AgentEvent::StepFinish {
                    round,
                    reason: Some("resumed_from_checkpoint".to_string()),
                })
                .await;
        } else {
            // 本轮模型请求前落断点：崩溃在流式阶段时，重试会从本轮重新请求，
            // 已完成的批次则从 pending 调用继续。
            if let Some(w) = cp_writer.as_mut() {
                w.save(history, round, None)?;
            }
            let active_tools = disclosure
                .as_ref()
                .map(ToolDisclosure::active_tools)
                .unwrap_or_default();
            let mut agg = StreamAggregator::default();
            let mut finish_reason: Option<String>;
            let mut reported_suppression;
            let mut continue_partial = false;
            'model_attempt: loop {
                if !continue_partial {
                    agg = StreamAggregator::default();
                }
                continue_partial = false;
                finish_reason = None;
                reported_suppression = false;
                let mut rx = match round_stream(round_messages.clone(), active_tools.clone()).await
                {
                    Ok(rx) => rx,
                    Err(e) => {
                        let code = crate::model::error_taxonomy::code_of(&e).map(str::to_string);
                        if crate::agent::network_recovery::is_retryable_provider_error(&e)
                            && tool_calls.is_empty()
                        {
                            if let Some((checkpoint_messages, resume_messages)) =
                                partial_retry_messages(history, &agg)
                            {
                                if let Some(w) = cp_writer.as_mut() {
                                    w.save(&checkpoint_messages, round, None)?;
                                }
                                round_messages = resume_messages;
                                continue_partial = true;
                            }
                            if wait_for_provider_network(
                                &events,
                                &mut network_recovery,
                                provider_base_url.as_deref(),
                                round,
                                code.as_deref(),
                            )
                            .await
                            {
                                continue 'model_attempt;
                            }
                        }
                        let message = e.to_string();
                        let _ = events.send(AgentEvent::Error { message, code }).await;
                        return Err(e);
                    }
                };

                // ---- 真流式核心：收到一块立刻转发一块，绝不攒齐再吐 ----
                while let Some(item) = rx.recv().await {
                    let chunk = match item {
                        Ok(c) => c,
                        Err(e) => {
                            let code =
                                crate::model::error_taxonomy::code_of(&e).map(str::to_string);
                            if crate::agent::network_recovery::is_retryable_provider_error(&e)
                                && tool_calls.is_empty()
                            {
                                if let Some((checkpoint_messages, resume_messages)) =
                                    partial_retry_messages(history, &agg)
                                {
                                    if let Some(w) = cp_writer.as_mut() {
                                        w.save(&checkpoint_messages, round, None)?;
                                    }
                                    round_messages = resume_messages;
                                    continue_partial = true;
                                }
                                if wait_for_provider_network(
                                    &events,
                                    &mut network_recovery,
                                    provider_base_url.as_deref(),
                                    round,
                                    code.as_deref(),
                                )
                                .await
                                {
                                    continue 'model_attempt;
                                }
                            }
                            let message = e.to_string();
                            let _ = events.send(AgentEvent::Error { message, code }).await;
                            return Err(e);
                        }
                    };

                    // A1-4：累计本 turn token（流末给出的 usage）。
                    if let Some(u) = &chunk.usage {
                        budget.record_tokens(u.total_tokens as u64);
                        if let Some(sess) = session.as_deref() {
                            crate::context::budget_ledger::reconcile_and_store(
                                sess,
                                crate::context::budget_ledger::ProviderUsage {
                                    prompt_tokens: u.prompt_tokens as u64,
                                    completion_tokens: u.completion_tokens as u64,
                                    cache_read_tokens: u.cache_read_input_tokens as u64,
                                    cache_creation_tokens: u.cache_creation_input_tokens as u64,
                                    reasoning_tokens: u.reasoning_tokens as u64,
                                },
                            );
                        }
                    }
                    if let Some(t) = &chunk.thinking {
                        if !t.is_empty() {
                            let _ = events.send(AgentEvent::Thinking { text: t.clone() }).await;
                        }
                    }

                    match agg.push(&chunk) {
                        Some(delta) => {
                            let _ = events.send(AgentEvent::TextDelta { text: delta }).await;
                        }
                        None => {
                            // 抑制只上报一次，且如实说明是哪一行触发的
                            if agg.is_suppressed() && !reported_suppression {
                                reported_suppression = true;
                                let _ = events
                                    .send(AgentEvent::OutputSuppressed {
                                        repeated_line: agg
                                            .suppressed_line()
                                            .unwrap_or_default()
                                            .to_string(),
                                    })
                                    .await;
                            }
                        }
                    }

                    if let Some(calls) = chunk.tool_calls {
                        tool_calls.extend(calls);
                    }
                    if let Some(r) = chunk.finish_reason {
                        finish_reason = Some(r);
                    }
                }
                break;
            }

            let _ = events
                .send(AgentEvent::StepFinish {
                    round,
                    reason: finish_reason,
                })
                .await;

            // 无工具调用 → 回路收敛
            // P2-B 兼容层：本地权重可能把动作写在 content 里（tool_calls 恒为空），
            // 先尝试桥接成标准工具调用；桥得上就继续走工具执行，而不是当成最终答复收敛。
            if tool_calls.is_empty() {
                if let Some(bridged) = crate::model::llm::bridge_content_action(agg.content()) {
                    tool_calls.push(bridged);
                }
            }
            if tool_calls.is_empty() {
                let text = agg.content().to_string();
                let thinking = if agg.thinking().is_empty() {
                    None
                } else {
                    Some(agg.thinking().to_string())
                };
                history.push(Message::Assistant {
                    content: text.clone(),
                    thinking,
                    timestamp: Utc::now(),
                });
                if let Some(w) = cp_writer.as_mut() {
                    w.complete(history, round)?;
                }
                let _ = events.send(AgentEvent::Done { text: text.clone() }).await;
                return Ok(text);
            }
            round_thinking = if agg.thinking().is_empty() {
                None
            } else {
                Some(agg.thinking().to_string())
            };
        }

        // 病态循环检测（A1-4）：同一工具 + 完全相同参数连续 3 次 → 立即终止。
        // 不再等预算烧完；原因写进结果体，前端可读。
        for tc in &tool_calls {
            call_log.push((tc.name.clone(), tc.arguments.clone()));
        }
        if let Some((tool, repeats)) = crate::agent::turn_budget::detect_repeated_call(
            &call_log,
            crate::agent::turn_budget::PATHOLOGICAL_REPEAT_LIMIT,
        ) {
            let detail = format!("工具 `{tool}` 连续 {repeats} 次以完全相同参数调用");
            let decision = budget.stop_pathological(
                crate::agent::turn_budget::BudgetStopReason::PathologicalRepeat,
                &detail,
            );
            let partial_text = crate::agent::runtime::last_assistant_text(history);
            if let crate::agent::turn_budget::BudgetDecision::Stop { breach, .. } = decision {
                let _ = events
                    .send(AgentEvent::BudgetExhausted {
                        kind: breach.kind_str().to_string(),
                        limit: breach.limit,
                        used: breach.used,
                        remaining: breach.remaining,
                        partial_text: partial_text.clone(),
                        reason: detail,
                        can_continue: breach.can_continue(),
                    })
                    .await;
                return Err(anyhow!(
                    "budget_exhausted: {}",
                    breach.to_json(&partial_text, None)
                ));
            }
        }
        // 审批被拒/超时后重试同一命令 → 立即终止（一次重复就够，不累计 3 次）。
        if let Some(retried) = tool_calls.iter().find(|tc| {
            approval_blocked.contains(&crate::agent::turn_budget::call_signature(
                &tc.name,
                &tc.arguments,
            ))
        }) {
            let detail = format!("审批被拒绝/超时后仍重试同一命令：`{}`", retried.name);
            let decision = budget.stop_pathological(
                crate::agent::turn_budget::BudgetStopReason::ApprovalRetry,
                &detail,
            );
            let partial_text = crate::agent::runtime::last_assistant_text(history);
            if let crate::agent::turn_budget::BudgetDecision::Stop { breach, .. } = decision {
                let _ = events
                    .send(AgentEvent::BudgetExhausted {
                        kind: breach.kind_str().to_string(),
                        limit: breach.limit,
                        used: breach.used,
                        remaining: breach.remaining,
                        partial_text: partial_text.clone(),
                        reason: detail,
                        can_continue: breach.can_continue(),
                    })
                    .await;
                return Err(anyhow!(
                    "budget_exhausted: {}",
                    breach.to_json(&partial_text, None)
                ));
            }
        }
        // 旧版 doom-loop 仍保留为兜底（纠正提示给非连续重复场景）。
        let repeated: Option<(String, usize)> = match detect_doom_loop(&call_log, DOOM_LOOP_ABORT) {
            Some((tool, repeats)) => {
                let _ = events
                    .send(AgentEvent::DoomLoop {
                        tool: tool.clone(),
                        repeats,
                    })
                    .await;
                return Err(anyhow!(
                    "检测到 doom-loop：工具 `{tool}` 连续 {repeats} 次同名同参调用，已中止回路"
                ));
            }
            None => detect_doom_loop(&call_log, DOOM_LOOP_THRESHOLD),
        };
        if let Some((tool, repeats)) = &repeated {
            let _ = events
                .send(AgentEvent::Thinking {
                    text: format!(
                        "> 检测到重复调用：工具 `{tool}` 已连续 {repeats} 次以相同参数调用；\
已注入纠正提示，不中止整轮。"
                    ),
                })
                .await;
        }

        // 真实审批裁决（与 `runtime::run_tool_loop` 同一判据）：只对「直接驱动本机」
        // 的高自主工具产出 approval，其余工具为 None。
        let approval_session = session.as_deref().unwrap_or("");
        let approvals: Vec<Option<crate::guard::permission_matrix::ToolApproval>> = tool_calls
            .iter()
            .map(|tc| {
                // 参数解析失败 → None：参数级信任条目因此不命中（fail-closed）
                let parsed = serde_json::from_str::<serde_json::Value>(&tc.arguments).ok();
                crate::guard::permission_matrix::decide_tool(
                    &tc.name,
                    approval_session,
                    parsed.as_ref(),
                )
            })
            .collect();
        // 已完成的调用（恢复批次）已在上面回放过事件，这里只发未执行的调用。
        for (i, tc) in tool_calls.iter().enumerate().skip(results.len()) {
            let approval = approvals
                .get(i)
                .and_then(|a| a.as_ref())
                .map(|a| a.status.to_string());
            let _ = events
                .send(AgentEvent::ToolCall {
                    id: tc.id.clone(),
                    name: tc.name.clone(),
                    arguments: tc.arguments.clone(),
                    approval,
                })
                .await;
        }

        // P2：发现工具只扩充下一轮可见 schema，不进入执行注册表；真实工具仍走原 ToolCycle。
        // 按模型返回顺序串行收集结果，保证每个 ToolCall 都有同序 ToolResult。
        let tool_batch_started = std::time::Instant::now();
        for (i, tc) in tool_calls.iter().enumerate().skip(results.len()) {
            let args = parse_tool_args(&tc.arguments);
            let semantics = crate::tools::reliability::classify_tool(&tc.name);
            let discovery_call = disclosure
                .as_ref()
                .is_some_and(|d| d.is_discovery_tool(&tc.name));
            let schema_permitted = disclosure
                .as_ref()
                .is_none_or(|d| d.permits(&tc.name));
            // 矩阵拒绝 / 需确认但无宿主 → 不执行（fail-closed），结果里写明真实原因。
            let approval_error: Option<ToolResult> =
                approvals.get(i).and_then(|a| a.as_ref()).and_then(|a| {
                    if a.status == "denied" {
                        Some(ToolResult::Error {
                            message: format!(
                                "审批拒绝（denied）：{}",
                                a.reason.as_deref().unwrap_or("权限矩阵拒绝")
                            ),
                            code: "APPROVAL_DENIED".to_string(),
                        })
                    } else if a.status == "pending"
                        && !crate::guard::gateway::agent_approval_host_present()
                    {
                        Some(ToolResult::Error {
                            message: format!(
                                "审批待定（pending）：{}；当前没有可用的宿主审批通道，\
                                 已按 fail-closed 拒绝执行。",
                                a.reason.as_deref().unwrap_or("需要人工确认")
                            ),
                            code: "APPROVAL_PENDING".to_string(),
                        })
                    } else {
                        None
                    }
                });
            let precheck_passed = approval_error.is_none() && !discovery_call && schema_permitted;
            let self_probe_error = if precheck_passed {
                crate::agent::introspection::self_probe_denial(
                    &request_text,
                    &tc.name,
                    &tc.arguments,
                )
            } else {
                None
            };
            let capability_error = if precheck_passed && self_probe_error.is_none() {
                crate::agent::capability_guard::check(
                    &tc.name,
                    &args,
                    &disclosure
                        .as_ref()
                        .map(|d| {
                            d.active_tools()
                                .into_iter()
                                .map(|tool| tool.name)
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default(),
                    &mut corrected_capabilities,
                )
            } else {
                None
            };
            let may_execute = precheck_passed
                && self_probe_error.is_none()
                && capability_error.is_none();

            // 只有真正进入执行分派时才登记外写。审批/schema/守卫拒绝从未产生副作用，
            // 不得让恢复路径把这些调用误报成 TOOL_OUTCOME_UNKNOWN。
            let mut skip_unknown: Option<String> = None;
            if let Some(w) = cp_writer.as_mut() {
                let (effect, pre_existing) = match w.note_effect(&tc.name, tc, &args, may_execute) {
                    Some((occurrence, restored)) => (Some(occurrence), restored),
                    None => (None, false),
                };
                if pre_existing && !semantics.is_idempotent() {
                    let completed = match crate::session::turn_anchor::current() {
                        Some(anchor) => effect
                            .as_ref()
                            .map(|e| {
                                ledger_has_completed(&anchor.session, &anchor.turn, &e.idem_key)
                            })
                            .unwrap_or(false),
                        // 无稳定回合锚点：无法证明账本同键，按未知处理（宁可不重放）。
                        None => false,
                    };
                    if !completed {
                        skip_unknown = Some(
                            effect
                                .as_ref()
                                .map(|e| e.idem_key.clone())
                                .unwrap_or_default(),
                        );
                    }
                }
                // 执行前落盘：pending = 本调用，done = 已完成的同批结果。
                let batch = build_batch_state(
                    &tool_calls,
                    &results,
                    &replayed_flags,
                    i,
                    &round_thinking,
                );
                if may_execute {
                    w.save(history, round, Some(batch))?;
                }
            }
            let replayed = skip_unknown.is_some();

            let result: Result<Vec<ToolResult>> = if let Some(key) = skip_unknown {
                tracing::warn!(
                    target: "marguerite.turn_checkpoint",
                    tool = %tc.name,
                    idem_key = %key,
                    "回合断点恢复：该外写已登记但结局未知，本次不重放（标记 unknown）"
                );
                Ok(vec![ToolResult::Error {
                    code: crate::tools::reliability::OUTCOME_UNKNOWN_CODE.to_string(),
                    message: format!(
                        "工具 `{}` 在本回合早前已开始执行，但恢复时无法证明其结局\
                         （副作用可能已发生）。为避免重复外写，本次未重放：请先核验外部状态\
                         （文件/订单/消息）再决定是否手动重试。[idem_key={key}]",
                        tc.name
                    ),
                }])
            } else if let Some(err) = approval_error {
                Ok(vec![err])
            } else if discovery_call {
                if let Some(disclosure) = disclosure.as_mut() {
                    let args = serde_json::from_str::<serde_json::Value>(&tc.arguments)
                        .unwrap_or(serde_json::Value::Null);
                    let output = discovery_query(&args)
                        .map(|query| disclosure.discover(query))
                        .unwrap_or_else(|| "发现工具需要提供字符串参数 query。".to_string());
                    Ok(vec![ToolResult::Success {
                        data: output,
                        metadata: HashMap::new(),
                    }])
                } else {
                    cycle
                        .execute_sequential(vec![CycleToolCall::new(&tc.name, args)])
                        .await
                }
            } else if !schema_permitted {
                Ok(vec![ToolResult::Error {
                    message: format!(
                        "工具 `{}` 尚未加载参数 schema。请先调用 `{}` 并描述所需能力，再在下一轮调用该工具。",
                        tc.name, DISCOVER_TOOLS_NAME
                    ),
                    code: "TOOL_SCHEMA_NOT_LOADED".to_string(),
                }])
            } else if let Some((code, message)) = self_probe_error {
                // A1：直答轮里禁止用 shell 探测本机（netstat / Get-Process / ps），
                // 结果直接写回模型并要求它直接作答，而不是执行后再等下一轮重试。
                Ok(vec![ToolResult::Error { message, code }])
            } else if let Some(blocked) = capability_error {
                Ok(vec![blocked])
            } else {
                cycle
                    .execute_sequential(vec![CycleToolCall::new(&tc.name, args)])
                    .await
            };
            match result {
                Ok(mut one) => {
                    let produced = one.len();
                    results.append(&mut one);
                    for _ in 0..produced {
                        replayed_flags.push(replayed);
                    }
                    // 执行后推进 pending 下标：崩溃在「已执行、未回灌转录」之间时，
                    // 恢复会跳过这次调用（结果已在 done 里）。
                    if let Some(w) = cp_writer.as_mut() {
                        let batch = build_batch_state(
                            &tool_calls,
                            &results,
                            &replayed_flags,
                            i + 1,
                            &round_thinking,
                        );
                        w.save(history, round, Some(batch))?;
                    }
                }
                Err(e) => {
                    let message = e.to_string();
                    let code = crate::model::error_taxonomy::code_of(&e).map(str::to_string);
                    let _ = events.send(AgentEvent::Error { message, code }).await;
                    return Err(e);
                }
            }
        }
        // A1-4：把本批「调用数 + 是否有实质进展」记进自适应预算。
        // 进展判据：工具成功（命令成功 / 产生文件 / 返回非空结果都走 Success）。
        let any_progress = results
            .iter()
            .any(|result| matches!(result, ToolResult::Success { .. }));
        budget.record_tool_batch(
            tool_calls.len() as u32,
            any_progress,
            std::time::Instant::now(),
        );
        if let Some(session_key) = session.as_deref() {
            crate::agent::energy_budget::record_tool_batch(
                session_key,
                tool_calls.len() as u32,
                any_progress,
            );
        }
        // 审批被拒/超时：记录签名，下一轮同命令再出现即立即终止。
        for (tc, result) in tool_calls.iter().zip(results.iter()) {
            if let ToolResult::Error { code, .. } = result {
                if crate::agent::turn_budget::is_approval_blocked(code) {
                    approval_blocked.insert(crate::agent::turn_budget::call_signature(
                        &tc.name,
                        &tc.arguments,
                    ));
                }
            }
        }
        let _ = events
            .send(AgentEvent::BudgetUpdate {
                payload: budget.snapshot(),
            })
            .await;

        // P3-1 唯一收口：本批工具执行完后按「调用 ↔ 结果」同序对齐喂熔断器。
        // 错误驱动命中即「暂停 + 落回滚点」，把控制权交回操作员：不 abort 进程、
        // 不丢已完成步骤；「同参数连续 3 步」仍归下面 doom-loop 的两档机制裁决。
        let cycle_calls: Vec<CycleToolCall> = tool_calls
            .iter()
            .map(|tc| CycleToolCall::new(&tc.name, parse_tool_args(&tc.arguments)))
            .collect();
        let circuit = observe_tool_steps(
            &mut breaker,
            &cycle_calls,
            &results,
            crate::agent::task_checkpoint::now_ms(),
        );
        if pauses_task(&circuit) {
            // 失败后重规划是允许的阶段边界：只标记一次，下一轮路由才重算；
            // 普通单次工具报错不触发，避免同一回合内技能说明反复换批。
            if let Some(session) = session.as_deref() {
                crate::agent::sparse_activation::CapabilityRouter::global().request_replan(session);
            }
            let reason = circuit
                .reason
                .clone()
                .map(|r| r.to_string())
                .unwrap_or_else(|| "未知原因".to_string());
            let checkpoint_id = circuit
                .checkpoint_id
                .clone()
                .unwrap_or_else(|| breaker.task_id().to_string());
            let paused = crate::agent::task_checkpoint::default_store()
                .ok()
                .and_then(|store| {
                    breaker.pause_with_rollback_point(
                        &store,
                        session.as_deref().unwrap_or("agent"),
                        "智能体流式工具回路",
                    )
                });
            let message = if paused.is_some() {
                format!("工具回路已暂停（可回滚）：checkpoint_id={checkpoint_id}；原因：{reason}")
            } else {
                format!("工具回路已暂停，但回滚点写入失败：checkpoint_id={checkpoint_id}；原因：{reason}")
            };
            if paused.is_some() {
                tracing::warn!(
                    checkpoint_id = %checkpoint_id,
                    %reason,
                    "工具回路熔断：已暂停并落回滚点，等待操作员回滚/重放"
                );
            } else {
                tracing::warn!(
                    checkpoint_id = %checkpoint_id,
                    %reason,
                    "工具回路熔断：已暂停，但回滚点写入失败"
                );
            }
            let _ = events
                .send(AgentEvent::Error {
                    message: message.clone(),
                    code: Some("CIRCUIT_TRIPPED".to_string()),
                })
                .await;
            return Err(anyhow!("circuit_tripped: {message}"));
        } else if circuit.tripped {
            // 同参数重复已在上面交由 doom-loop 处理：复位熔断器，
            // 否则一次重复会永久占住熔断态，让错误驱动判定再也报不出来。
            breaker.resume();
        }
        let tool_batch_elapsed_ms = tool_batch_started.elapsed().as_millis() as u64;

        // 回传 reasoning_content（DeepSeek thinking 模式要求多轮回传）
        // 必须在 Tool 消息之前插入，messages_to_api 会将其合并到 assistant.tool_calls 消息
        if round_thinking.is_some() {
            history.push(Message::Assistant {
                content: String::new(),
                thinking: round_thinking.clone(),
                timestamp: Utc::now(),
            });
        }

        for (idx, (tc, res)) in tool_calls.iter().zip(results).enumerate() {
            let (mut output, ok) = result_event_payload(&res);
            crate::agent::sparse_activation::CapabilityRouter::global().record_tool_result(
                session.as_deref(),
                &tc.name,
                ok,
                &tc.arguments,
            );
            // 同参重复的纠正提示：注进工具结果本身，模型下一轮必然读到；
            // 只提醒、不改判定（`ok` 仍如实反映真实执行结果）。
            if let Some((tool, repeats)) = &repeated {
                if *tool == tc.name {
                    output = format!(
                        "[重复调用提醒] 你已连续 {repeats} 次以**完全相同的参数**调用 `{}`；\
相同的参数不会得到不同结果。请改变参数、换用其它工具，或直接给出结论。\n\n{output}",
                        tc.name
                    );
                }
            }
            // E12：工具输出**真正进入模型上下文**的点，就是下面这条 `Message::Tool`
            // 入历史处（`output` 即模型下一轮读到的完整文本，含重复调用提醒）。
            // 在此按完整文本记一次账：`call_id` 与事件桥 payload 的 `id` 同源，
            // 网关桥随后收到同一条 `ToolResult` 时会按该键认领失败并跳过 —— 只记一次。
            // 注意必须在 `events.send` **之前**记账：桥上后到的那条一定能看到已登记的键。
            // 入口截流（M1-T3）：**模型历史与上下文台账共用这一份**。
            // 台账口径是「真正进入模型上下文的东西」（`overhead_tokens`），按原文计
            // 会让用量表与压缩阈值一起骗人；事件流与复盘台账仍记原文（审计要全文）。
            let context_output =
                crate::context::middle_truncate::truncate_for_context(&tc.name, &output);
            if let Some(sess) = session.as_deref() {
                crate::context::session::record_tool_output_at_context(
                    sess,
                    tc.id.as_deref(),
                    &tc.name,
                    &context_output,
                );
                // 复盘证据：与网关桥/计划 tap 共用同一幂等键（call_id），
                // 谁先看到谁落盘，不会重复写行。
                crate::persistence::session::append_tool_activity(
                    sess,
                    tc.id.as_deref(),
                    &tc.name,
                    &tc.arguments,
                    &output,
                    (tool_calls.len() == 1).then_some(tool_batch_elapsed_ms),
                    Some(ok),
                );
            }
            let _ = events
                .send(AgentEvent::ToolResult {
                    id: tc.id.clone(),
                    name: tc.name.clone(),
                    output: output.clone(),
                    ok,
                    approval: approvals
                        .get(idx)
                        .and_then(|a| a.as_ref())
                        .map(|a| a.status.to_string()),
                })
                .await;
            // 工具结果回灌历史，供下一轮模型观测（observe）。
            // 间接注入防线（P0）：浏览器/网页/OCR 这类外部可写内容在**进上下文**时
            // 包上不可信标记；事件与台账仍用原文（见上方 event_bus 调用）。
            history.push(Message::Tool {
                name: tc.name.clone(),
                input: tc.arguments.clone(),
                // D11：进上下文前中间截断（与 runtime / multi_strategy 同一入口）。
                output: crate::security::spotlight::wrap_if_untrusted(&tc.name, &context_output),
                timestamp: Utc::now(),
                // 单轮单工具 → 该批耗时即该工具耗时；多工具批无法拆分 → None（诚实）。
                elapsed_ms: (tool_calls.len() == 1).then_some(tool_batch_elapsed_ms),
            });
        }
        // 批次已回灌转录：落「轮间断点」（batch=None，round=下一轮）。
        // 崩溃在下一轮模型请求之前时，恢复直接从下一轮开始，不重放任何工具。
        if let Some(w) = cp_writer.as_mut() {
            w.save(history, round.saturating_add(1), None)?;
        }
    }

    Err(anyhow!(
        "工具回路超过最大轮数 {max_rounds}，未能收敛到最终回复"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::registry::ToolExecutor;
    use crate::model::llm::ToolCall as LlmToolCall;
    use async_trait::async_trait;

    fn text_chunk(s: &str) -> LLMChunk {
        LLMChunk {
            content: Some(s.to_string()),
            thinking: None,
            finish_reason: None,
            tool_calls: None,
            usage: None,
        }
    }

    fn thinking_chunk(s: &str) -> LLMChunk {
        LLMChunk {
            content: None,
            thinking: Some(s.to_string()),
            finish_reason: None,
            tool_calls: None,
            usage: None,
        }
    }

    fn finish_chunk(reason: &str) -> LLMChunk {
        LLMChunk {
            content: None,
            thinking: None,
            finish_reason: Some(reason.to_string()),
            tool_calls: None,
            usage: None,
        }
    }

    fn tool_chunk(name: &str, arguments: &str) -> LLMChunk {
        LLMChunk {
            content: None,
            thinking: None,
            finish_reason: Some("tool_calls".to_string()),
            tool_calls: Some(vec![LlmToolCall {
                id: None,
                name: name.to_string(),
                arguments: arguments.to_string(),
            }]),
            usage: None,
        }
    }

    /// 把若干块合成一个 StreamReceiver（无网络）
    fn synthetic_stream(chunks: Vec<LLMChunk>) -> StreamReceiver {
        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            for c in chunks {
                if tx.send(Ok(c)).await.is_err() {
                    return;
                }
            }
        });
        rx
    }

    fn error_stream(msg: &str) -> StreamReceiver {
        let (tx, rx) = mpsc::channel(4);
        let msg = msg.to_string();
        tokio::spawn(async move {
            let _ = tx.send(Err(anyhow!("{msg}"))).await;
        });
        rx
    }

    struct EchoTool;

    #[async_trait]
    impl ToolExecutor for EchoTool {
        fn name(&self) -> &str {
            "read_file"
        }
        fn description(&self) -> &str {
            "echo for stream loop tests"
        }
        async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
            Ok(ToolResult::Success {
                data: format!("echo:{}", args.get("m").cloned().unwrap_or_default()),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type":"object","properties":{"m":{"type":"string"}}})
        }
    }

    fn echo_registry() -> Arc<ToolRegistry> {
        let mut r = ToolRegistry::new();
        r.register_local(Box::new(EchoTool));
        Arc::new(r)
    }

    fn user(s: &str) -> Message {
        Message::User {
            content: s.to_string(),
            timestamp: Utc::now(),
        }
    }

    async fn drain(mut rx: mpsc::Receiver<AgentEvent>) -> Vec<AgentEvent> {
        let mut out = Vec::new();
        while let Some(e) = rx.recv().await {
            out.push(e);
        }
        out
    }

    // ---------- StreamAggregator ----------

    #[test]
    fn aggregator_separates_thinking_from_content() {
        let mut agg = StreamAggregator::default();
        agg.push(&thinking_chunk("let me think"));
        agg.push(&text_chunk("answer"));
        assert_eq!(agg.content(), "answer");
        assert_eq!(agg.thinking(), "let me think");
    }

    #[test]
    fn aggregator_emits_content_deltas_verbatim() {
        let mut agg = StreamAggregator::default();
        assert_eq!(agg.push(&text_chunk("he")), Some("he".to_string()));
        assert_eq!(agg.push(&text_chunk("llo")), Some("llo".to_string()));
        assert_eq!(agg.content(), "hello");
    }

    #[test]
    fn aggregator_returns_none_for_thinking_only_chunk() {
        let mut agg = StreamAggregator::default();
        assert_eq!(agg.push(&thinking_chunk("hmm")), None);
    }

    #[test]
    fn aggregator_suppresses_degenerate_repetition() {
        let mut agg = StreamAggregator::new(3);
        // 同一行连续 3 次 → 判定退化重复
        agg.push(&text_chunk("loop\n"));
        agg.push(&text_chunk("loop\n"));
        assert!(!agg.is_suppressed(), "两次重复还不该抑制");
        agg.push(&text_chunk("loop\n"));
        assert!(agg.is_suppressed(), "第三次同行应触发抑制");
        assert_eq!(agg.suppressed_line(), Some("loop"));
        // 抑制后不再外发
        assert_eq!(agg.push(&text_chunk("loop\n")), None);
    }

    #[test]
    fn aggregator_does_not_suppress_distinct_lines() {
        let mut agg = StreamAggregator::new(3);
        for s in ["a\n", "b\n", "c\n", "d\n", "e\n"] {
            assert!(agg.push(&text_chunk(s)).is_some());
        }
        assert!(!agg.is_suppressed());
    }

    // ---------- doom-loop ----------

    #[test]
    fn detect_doom_loop_flags_identical_repeats() {
        let calls = vec![
            ("ls".to_string(), "{}".to_string()),
            ("read_file".to_string(), "{\"m\":\"x\"}".to_string()),
            ("read_file".to_string(), "{\"m\":\"x\"}".to_string()),
            ("read_file".to_string(), "{\"m\":\"x\"}".to_string()),
        ];
        assert_eq!(
            detect_doom_loop(&calls, 3),
            Some(("read_file".to_string(), 3))
        );
    }

    #[test]
    fn detect_doom_loop_ignores_varied_args() {
        let calls = vec![
            ("read_file".to_string(), "{\"m\":\"a\"}".to_string()),
            ("read_file".to_string(), "{\"m\":\"b\"}".to_string()),
            ("read_file".to_string(), "{\"m\":\"c\"}".to_string()),
        ];
        assert_eq!(detect_doom_loop(&calls, 3), None);
    }

    #[test]
    fn detect_doom_loop_needs_full_threshold() {
        let calls = vec![
            ("read_file".to_string(), "{}".to_string()),
            ("read_file".to_string(), "{}".to_string()),
        ];
        assert_eq!(detect_doom_loop(&calls, 3), None);
    }

    // ---------- 真流式回路 ----------

    #[tokio::test]
    async fn stream_loop_yields_text_deltas_before_done() {
        let mut history = vec![user("hi")];
        let (tx, rx) = mpsc::channel(64);
        let mut round = 0usize;
        let text = run_tool_loop_streaming(&mut history, echo_registry(), tx, 4, move |_msgs| {
            round += 1;
            assert_eq!(round, 1, "无工具调用应只跑一轮");
            async move {
                Ok(synthetic_stream(vec![
                    text_chunk("Hel"),
                    text_chunk("lo!"),
                    finish_chunk("stop"),
                ]))
            }
        })
        .await
        .expect("loop should converge");

        assert_eq!(text, "Hello!");
        let events = drain(rx).await;
        // 真流式证据：两个 TextDelta 在 Done 之前，且是分开的两块
        let deltas: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec!["Hel", "lo!"], "增量须逐块转发，不得攒批");
        let done_idx = events
            .iter()
            .position(|e| matches!(e, AgentEvent::Done { .. }))
            .expect("Done event");
        let last_delta_idx = events
            .iter()
            .rposition(|e| matches!(e, AgentEvent::TextDelta { .. }))
            .expect("TextDelta event");
        assert!(last_delta_idx < done_idx, "增量必须先于 Done 到达");
        // 历史回写最终回复
        assert!(matches!(history.last(), Some(Message::Assistant { .. })));
    }

    #[tokio::test]
    async fn stream_loop_emits_step_boundaries() {
        let mut history = vec![user("hi")];
        let (tx, rx) = mpsc::channel(64);
        run_tool_loop_streaming(&mut history, echo_registry(), tx, 4, |_m| async {
            Ok(synthetic_stream(vec![
                text_chunk("ok"),
                finish_chunk("stop"),
            ]))
        })
        .await
        .unwrap();
        let events = drain(rx).await;
        assert!(events.contains(&AgentEvent::StepStart { round: 1 }));
        assert!(events.contains(&AgentEvent::StepFinish {
            round: 1,
            reason: Some("stop".to_string())
        }));
    }

    #[tokio::test]
    async fn stream_loop_executes_tools_and_continues() {
        let mut history = vec![user("echo x")];
        let (tx, rx) = mpsc::channel(64);
        let mut round = 0u32;
        let text = run_tool_loop_streaming(&mut history, echo_registry(), tx, 4, move |_msgs| {
            round += 1;
            let r = round;
            async move {
                if r == 1 {
                    Ok(synthetic_stream(vec![tool_chunk(
                        "read_file",
                        "{\"m\":\"x\"}",
                    )]))
                } else {
                    Ok(synthetic_stream(vec![
                        text_chunk("done"),
                        finish_chunk("stop"),
                    ]))
                }
            }
        })
        .await
        .unwrap();

        assert_eq!(text, "done");
        let events = drain(rx).await;
        assert!(events.contains(&AgentEvent::ToolCall {
            id: None,
            name: "read_file".to_string(),
            arguments: "{\"m\":\"x\"}".to_string(),
            // echo 不在审批面内 → 不伪造 approval 字段。
            approval: None,
        }));
        assert!(events.contains(&AgentEvent::ToolResult {
            id: None,
            name: "read_file".to_string(),
            output: "echo:x".to_string(),
            ok: true,
            approval: None,
        }));
        // 工具结果回灌历史
        assert!(history
            .iter()
            .any(|m| matches!(m, Message::Tool { name, output, .. } if name == "read_file" && output == "echo:x")));
        // 两轮 StepStart
        assert!(events.contains(&AgentEvent::StepStart { round: 2 }));
    }

    #[tokio::test]
    async fn stream_loop_loads_discovered_schema_on_next_request() {
        let mut history = vec![user("解释一下这段代码")];
        let mut tools = vec![
            ToolDef {
                name: "read_file".into(),
                description: "读取文件".into(),
                parameters: serde_json::json!({"type":"object"}),
            },
            ToolDef {
                name: "office_automation".into(),
                description: "创建 Excel 工作簿".into(),
                parameters: serde_json::json!({"type":"object","properties":{"action":{"type":"string"}}}),
            },
        ];
        tools.extend((0..20).map(|i| ToolDef {
            name: format!("special_{i}"),
            description: "专用能力".into(),
            parameters: serde_json::json!({"type":"object"}),
        }));
        let disclosure = ToolDisclosure::new(&tools, "解释项目用途", crate::mode::ModeKind::Agent);
        let (tx, rx) = mpsc::channel(64);
        let visible = Arc::new(std::sync::Mutex::new(Vec::<Vec<String>>::new()));
        let seen = visible.clone();
        let text = run_tool_loop_streaming_with_disclosure(
            &mut history,
            echo_registry(),
            disclosure,
            tx,
            4,
            move |_messages, active| {
                let names = active
                    .iter()
                    .map(|tool| tool.name.clone())
                    .collect::<Vec<_>>();
                seen.lock().unwrap().push(names.clone());
                let round = seen.lock().unwrap().len();
                async move {
                    if round == 1 {
                        assert!(!names.iter().any(|name| name == "office_automation"));
                        Ok(synthetic_stream(vec![tool_chunk(
                            DISCOVER_TOOLS_NAME,
                            r#"{"query":"操作 Excel 工作簿"}"#,
                        )]))
                    } else {
                        assert!(names.iter().any(|name| name == "office_automation"));
                        Ok(synthetic_stream(vec![
                            text_chunk("完成"),
                            finish_chunk("stop"),
                        ]))
                    }
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(text, "完成");
        assert_eq!(visible.lock().unwrap().len(), 2);
        assert!(history.iter().any(|message| matches!(
            message,
            Message::Tool { name, output, .. }
                if name == DISCOVER_TOOLS_NAME && output.contains("office_automation")
        )));
        let _ = drain(rx).await;
    }

    #[tokio::test]
    async fn stream_loop_stops_on_pathological_repeat_after_three_calls() {
        let mut history = vec![user("go")];
        let (tx, rx) = mpsc::channel(64);
        // A1-4：同一工具 + 同参连续 3 次即病态 → 立即终止（不再等到 5 次）。
        let result = run_tool_loop_streaming(&mut history, echo_registry(), tx, 20, |_m| async {
            Ok(synthetic_stream(vec![tool_chunk(
                "read_file",
                "{\"m\":\"x\"}",
            )]))
        })
        .await;
        assert!(result.is_err(), "同参连续 3 次应中止回路");
        let events = drain(rx).await;
        match events
            .iter()
            .find(|e| matches!(e, AgentEvent::BudgetExhausted { .. }))
        {
            Some(AgentEvent::BudgetExhausted {
                kind, can_continue, ..
            }) => {
                assert_eq!(kind, "pathological_repeat", "应如实上报病态重复");
                assert!(!can_continue, "病态循环不应给「继续执行」");
            }
            other => panic!("须上报 BudgetExhausted 病态重复事件：{other:?}"),
        }
        // 只应跑到第 3 轮（3 次调用后在下一次判定处终止）。
        let starts = events
            .iter()
            .filter(|e| matches!(e, AgentEvent::StepStart { .. }))
            .count();
        assert!(starts <= 3, "应在第 3 轮附近中止，实跑 {starts} 轮");
    }

    /// **关键回归**：同参重复达「纠正阈值」时**绝不中止整轮** ——
    /// A1-4 回归：同一工具同参连续 3 次 → 立即终止（产品口径：重复 3 次即病态）。
    #[tokio::test]
    async fn stream_loop_stops_three_identical_calls() {
        let mut history = vec![user("go")];
        let (tx, _rx) = mpsc::channel(64);
        let result = run_tool_loop_streaming(&mut history, echo_registry(), tx, 8, |_m| async {
            Ok(synthetic_stream(vec![tool_chunk(
                "read_file",
                "{\"m\":\"same\"}",
            )]))
        })
        .await;
        assert!(result.is_err(), "同参连续 3 次必须终止");
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("pathological_repeat"),
            "终止原因应可识别：{err}"
        );
    }

    #[tokio::test]
    async fn stream_loop_propagates_stream_error() {
        let mut history = vec![user("hi")];
        let (tx, rx) = mpsc::channel(64);
        let result = run_tool_loop_streaming(&mut history, echo_registry(), tx, 4, |_m| async {
            Ok(error_stream("upstream exploded"))
        })
        .await;
        assert!(result.is_err());
        let events = drain(rx).await;
        assert!(
            events.iter().any(|e| matches!(
                e,
                AgentEvent::Error { message, .. } if message.contains("upstream exploded")
            )),
            "须如实上报上游错误，实际事件：{events:?}"
        );
        // R65/B1：未归类错误 → `code` 为 None（前端回退到服务端文案，不误报稳定码）。
        assert!(
            events
                .iter()
                .all(|e| !matches!(e, AgentEvent::Error { code: Some(_), .. })),
            "纯字符串错误不应伪造稳定码，实际事件：{events:?}"
        );
    }

    /// R65/B1：内层已归类的错误（provider AUTH_FAILED）→ 事件带稳定码，
    /// 前端据此本地化，而不是展示 `code: message` 英文正文。
    #[tokio::test]
    async fn stream_loop_attaches_stable_code_when_classified() {
        let mut history = vec![user("hi")];
        let (tx, rx) = mpsc::channel(64);
        let boom = || {
            anyhow::Error::new(crate::model::error_taxonomy::ProviderError::from_status(
                401,
                "raw upstream body",
            ))
        };
        let result = run_tool_loop_streaming(&mut history, echo_registry(), tx, 4, move |_m| {
            let boom = boom();
            async move { Err(boom) }
        })
        .await;
        assert!(result.is_err());
        let events = drain(rx).await;
        assert!(
            events.iter().any(|e| matches!(
                e,
                AgentEvent::Error { code: Some(c), .. } if c == "AUTH_FAILED"
            )),
            "已归类错误须带稳定码 AUTH_FAILED，实际事件：{events:?}"
        );
        // 用户可见文案不得回显上游原始正文。
        assert!(
            events.iter().all(|e| !matches!(
                e,
                AgentEvent::Error { message, .. } if message.contains("raw upstream body")
            )),
            "不得回显上游原始正文：{events:?}"
        );
    }

    #[tokio::test]
    async fn stream_loop_respects_max_rounds() {
        let mut history = vec![user("go")];
        let (tx, _rx) = mpsc::channel(256);
        let mut n = 0u32;
        // 每轮换入参，避开 doom-loop，专测轮数上限
        let result = run_tool_loop_streaming(&mut history, echo_registry(), tx, 3, move |_m| {
            n += 1;
            let args = format!("{{\"m\":\"{n}\"}}");
            async move { Ok(synthetic_stream(vec![tool_chunk("read_file", &args)])) }
        })
        .await;
        assert!(result.is_err(), "超过 max_rounds 应报错");
        assert!(
            result.unwrap_err().to_string().contains("3"),
            "错误须点明轮数上限"
        );
    }

    // ---------- E12：工具输出 → 上下文令牌台账 ----------

    /// 40k 字符工具输出的「生产方」（完整文本进入 `Message::Tool.output`）。
    struct BigOutputTool;

    #[async_trait]
    impl ToolExecutor for BigOutputTool {
        fn name(&self) -> &str {
            "codebase_search"
        }
        fn description(&self) -> &str {
            "E12 回归：返回 4 万字符输出"
        }
        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            Ok(ToolResult::Success {
                data: "x".repeat(40_000),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type":"object"})
        }
    }

    /// E12 回归（M1 Task 3 改写）：工具输出的三个去向**各有各的正确口径**。
    ///
    /// 旧断言只有一条「历史里就是全文 40 000 字符」，它把三个本应不同的口径压成
    /// 同一个；入口截流（D11）接上后那条断言既不再成立、也不该削弱成「随便截一点」：
    /// - **事件流**：给前端与审计看，必须全文（截了用户就看不到日志）；
    /// - **模型历史**：受入口截流约束，只带头尾 + **真能取回**的指纹；
    /// - **台账 `overhead_tokens`**：按「真正进入模型上下文的文本」计量 ——
    ///   截流后必须按截断后计，否则用量表与压缩阈值会一起偏小。
    ///
    /// 另：修复前本回路自身不记账，只靠网关事件桥（异步、且部分事件只有摘要）→
    /// `overhead_tokens` 恒为 0、压缩阈值永远晚到。这条也一并钉在这里。
    #[tokio::test]
    async fn stream_loop_splits_tool_output_across_events_history_and_ledger() {
        let mut reg = ToolRegistry::new();
        reg.register_local(Box::new(BigOutputTool));
        let registry = Arc::new(reg);
        let session = format!("mgt-e12-stream-{}", uuid::Uuid::new_v4());
        let mut history = vec![user("读大输出")];
        let (tx, rx) = mpsc::channel(64);
        let mut round = 0u32;
        let result = run_tool_loop_streaming_inner(
            &mut history,
            StreamingLoopParams {
                registry,
                disclosure: None,
                events: tx,
                max_rounds: 4,
                session: Some(session.clone()),
                limits: crate::agent::turn_budget::limits_from_env(),
                checkpoint: None,
                provider_base_url: None,
                network_recovery_policy: None,
            },
            move |_m, _tools| {
                round += 1;
                async move {
                    if round == 1 {
                        Ok(synthetic_stream(vec![tool_chunk("codebase_search", "{}")]))
                    } else {
                        Ok(synthetic_stream(vec![
                            text_chunk("完成"),
                            finish_chunk("stop"),
                        ]))
                    }
                }
            },
        )
        .await;
        assert!(result.is_ok(), "回路应正常收敛：{result:?}");
        // ① 历史：短于原文，且**如实标注**被截 + 给出真能取回的指纹
        let tool_out = history
            .iter()
            .find_map(|m| match m {
                Message::Tool { output, .. } => Some(output.clone()),
                _ => None,
            })
            .expect("回路应追加 Message::Tool");
        assert!(
            tool_out.len() < 40_000,
            "入口截流应生效：{}",
            tool_out.len()
        );
        assert!(
            tool_out.contains("中间省略"),
            "不得静默丢弃：{}",
            &tool_out[..tool_out.len().min(200)]
        );
        let fp = tool_out
            .split("tool_output_retrieve(\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .expect("截断标注必须给出取回指纹")
            .to_string();

        // ② 取回：逐字节等于原文 —— 假承诺 → 真兑现的唯一证明
        let full = crate::context::spool::retrieve(&fp).expect("指纹必须取得回");
        assert_eq!(full.len(), 40_000, "取回必须逐字节等于原文");
        assert_eq!(full, "x".repeat(40_000));

        // ③ 事件流：仍是全文（前端与审计不因截流而瞎）
        let events = drain(rx).await;
        assert!(
            events.iter().any(|e| matches!(
                e,
                AgentEvent::ToolResult { output, .. } if output.len() == 40_000
            )),
            "ToolResult 事件应携带完整输出"
        );

        // ④ 台账：按**进入模型的截断后文本**计量，而不是按原文
        let expected = crate::context::session::estimate_tokens(&tool_out);
        assert!(expected > 5_000, "截断后仍应是上万 token 量级：{expected}");
        let status = crate::context::session::context_status(&session);
        assert_eq!(
            status["overhead_tokens"].as_u64(),
            Some(expected),
            "台账要等于模型实际看到的：{status}"
        );
        assert!(
            crate::context::session::estimate_tokens(&full) > expected,
            "自证：原文口径确实更大，否则上面那条断言是空断言"
        );

        let _ = std::fs::remove_file(
            crate::persistence::config::Config::data_dir()
                .join("context")
                .join(format!("{session}.json")),
        );
    }

    // ---------- 回合级断点续跑 ----------

    /// 可计数的外写工具：先计数，再挂起（模拟「副作用已发生、结果未回」时进程被杀）。
    ///
    /// 名字用 `fs_write`：审批规则表默认 allow（无破坏性参数），
    /// 而 `tools::reliability` 不认它为幂等写（`write_file` 才是），按非幂等写记账，
    /// 因此能真实覆盖「副作用不重放」路径。
    struct CountingWriteTool {
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    #[async_trait]
    impl ToolExecutor for CountingWriteTool {
        fn name(&self) -> &str {
            "fs_write"
        }
        fn description(&self) -> &str {
            "count a side effect then hang"
        }
        async fn execute(&self, _args: &HashMap<String, String>) -> Result<ToolResult> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            Ok(ToolResult::Success {
                data: "never".to_string(),
                metadata: HashMap::new(),
            })
        }
        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({"type":"object"})
        }
    }

    fn cp_store_path() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt_cp_stream_{}_{}",
            std::process::id(),
            crate::agent::task_checkpoint::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("turn-checkpoints.db")
    }

    #[tokio::test]
    async fn stale_checkpoint_fence_stops_old_execution_before_next_model_round() {
        use crate::agent::turn_checkpoint::{Claim, SharedTurnCheckpoint, TurnCheckpointStore};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let session = format!("mgt-cp-stale-{}", uuid::Uuid::new_v4());
        let anchor = crate::session::turn_anchor::TurnAnchor::from_persisted_count(&session, 1)
            .expect("anchor");
        let shared: SharedTurnCheckpoint = Arc::new(std::sync::Mutex::new(
            TurnCheckpointStore::open(Some(cp_store_path())).unwrap(),
        ));
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_seen = calls.clone();
        let store_seen = shared.clone();
        let session_seen = session.clone();
        let mut history = vec![user("旧执行体必须停止")];
        let (tx, _rx) = mpsc::channel(64);

        let result = crate::session::turn_anchor::scope(anchor, async move {
            run_tool_loop_streaming_inner(
                &mut history,
                StreamingLoopParams {
                    registry: echo_registry(),
                    disclosure: None,
                    events: tx,
                    max_rounds: 4,
                    session: Some(session.clone()),
                    limits: crate::agent::turn_budget::limits_from_env(),
                    checkpoint: Some(shared),
                    provider_base_url: None,
                    network_recovery_policy: None,
                },
                move |_m, _tools| {
                    let round = calls_seen.fetch_add(1, Ordering::SeqCst) + 1;
                    let result = if round == 1 {
                        let taken = store_seen.lock().unwrap().claim(
                            &session_seen,
                            "turn-1",
                            "new-writer",
                        );
                        assert!(matches!(taken, Claim::Resumed { .. }));
                        Ok(synthetic_stream(vec![tool_chunk("read_file", "{\"m\":\"x\"}")]))
                    } else {
                        Ok(synthetic_stream(vec![
                            text_chunk("旧执行体不应完成"),
                            finish_chunk("stop"),
                        ]))
                    };
                    std::future::ready(result)
                },
            )
            .await
        })
        .await;

        let error = result.expect_err("stale 后旧执行体必须终止").to_string();
        assert!(error.contains("turn_checkpoint_stale"), "{error}");
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "stale 后不得再请求下一轮模型"
        );
    }

    /// kill -9 语义：任务在工具执行中被 abort（进程内等价于强杀，checkpoint 已落盘），
    /// 恢复后 pending=1 且只续跑一次；同一副作用计数恒为 1（不重放）。
    #[tokio::test]
    async fn turn_checkpoint_resumes_pending_call_without_replaying_side_effect() {
        use crate::agent::turn_checkpoint::{Claim, SharedTurnCheckpoint, TurnCheckpointStore};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let session = format!("mgt-cp-sess-{}", uuid::Uuid::new_v4());
        let turn = "turn-1";
        let anchor = crate::session::turn_anchor::TurnAnchor::from_persisted_count(&session, 1)
            .expect("anchor");
        let store = Arc::new(std::sync::Mutex::new(
            TurnCheckpointStore::open(Some(cp_store_path())).unwrap(),
        ));
        let shared: SharedTurnCheckpoint = store.clone();
        let counter = Arc::new(AtomicUsize::new(0));
        let mut reg = ToolRegistry::new();
        reg.register_local(Box::new(CountingWriteTool {
            calls: counter.clone(),
        }));
        let registry = Arc::new(reg);

        // ---- 第一次运行：在工具执行中 abort ----
        {
            let registry = registry.clone();
            let shared = shared.clone();
            let counter_run = counter.clone();
            let session_run = session.clone();
            // anchor 必须复制一份给被 spawn 的任务，否则外层 `async move` 会把
            // 它整体移走，后续恢复路径就无法再克隆同一个回合锚点（E0382）。
            let anchor_run = anchor.clone();
            let handle = tokio::spawn(async move {
                let mut history = vec![user("执行一次外写")];
                let (tx, _rx) = mpsc::channel(64);
                let _ = crate::session::turn_anchor::scope(anchor_run, async move {
                    run_tool_loop_streaming_inner(
                        &mut history,
                        StreamingLoopParams {
                            registry,
                            disclosure: None,
                            events: tx,
                            max_rounds: 4,
                            session: Some(session_run),
                            limits: crate::agent::turn_budget::limits_from_env(),
                            checkpoint: Some(shared),
                            provider_base_url: None,
                            network_recovery_policy: None,
                        },
                        move |_m, _tools| async move {
                            Ok(synthetic_stream(vec![tool_chunk(
                                "fs_write",
                                "{\"path\":\"probe.txt\",\"content\":\"1\"}",
                            )]))
                        },
                    )
                    .await
                })
                .await;
            });
            // 等工具真正进入主体（计数 1），此时 pending 断点必已落盘（先落盘后执行）。
            let mut observed = 0usize;
            for _ in 0..500 {
                observed = counter_run.load(Ordering::SeqCst);
                if observed > 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            assert_eq!(observed, 1, "工具应已进入执行主体");
            handle.abort();
            let _ = handle.await;
        }

        // ---- 断点事实：pending=1，副作用序号已落库 ----
        let (pending, effects) = {
            let store = store.lock().unwrap();
            let cp = store.load(&session, turn).expect("断点必须已落盘");
            let batch = cp.batch.expect("应有在飞的工具批次");
            (batch.calls.len() - batch.next_index, cp.effects.len())
        };
        assert_eq!(pending, 1, "恢复前 pending 必须恰为 1");
        assert_eq!(effects, 1, "副作用序号必须已落库");
        println!("RESUME_PENDING={pending} EFFECTS={effects}");

        // ---- 第二次运行：从断点续跑（不得再请求第 1 轮模型，也不得重放副作用）----
        let mut history = vec![user("执行一次外写")];
        let (tx, rx) = mpsc::channel(64);
        let model_rounds = Arc::new(AtomicUsize::new(0));
        let model_rounds_seen = model_rounds.clone();
        let text = crate::session::turn_anchor::scope(anchor.clone(), async {
            run_tool_loop_streaming_inner(
                &mut history,
                StreamingLoopParams {
                    registry: registry.clone(),
                    disclosure: None,
                    events: tx,
                    max_rounds: 4,
                    session: Some(session.clone()),
                    limits: crate::agent::turn_budget::limits_from_env(),
                    checkpoint: Some(shared.clone()),
                    provider_base_url: None,
                    network_recovery_policy: None,
                },
                move |_m, _tools| {
                    model_rounds_seen.fetch_add(1, Ordering::SeqCst);
                    async move {
                        Ok(synthetic_stream(vec![
                            text_chunk("已恢复并继续"),
                            finish_chunk("stop"),
                        ]))
                    }
                },
            )
            .await
        })
        .await
        .expect("恢复应收敛");
        assert_eq!(text, "已恢复并继续");
        assert_eq!(
            model_rounds.load(Ordering::SeqCst),
            1,
            "恢复只应请求下一轮模型（第 1 轮从断点继续，不整轮重来）"
        );
        assert_eq!(
            counter.load(Ordering::SeqCst),
            1,
            "同一副作用只执行一次（恢复时不得重放）"
        );
        println!(
            "SIDE_EFFECT_CALLS={} MODEL_ROUNDS={}",
            counter.load(Ordering::SeqCst),
            model_rounds.load(Ordering::SeqCst)
        );
        // 恢复产出的结果必须明确是 unknown，而不是伪造成功
        let events = drain(rx).await;
        assert!(
            events.iter().any(|e| matches!(
                e,
                AgentEvent::ToolResult { ok: false, output, .. }
                    if output.contains(crate::tools::reliability::OUTCOME_UNKNOWN_CODE)
            )),
            "pending 调用必须以 unknown 明确标记：{events:?}"
        );
        // 回合完成后不得再次被恢复
        let mut store = store.lock().unwrap();
        assert!(
            matches!(store.claim(&session, turn, "stream-loop"), Claim::Completed),
            "已完成的回合不得再续跑"
        );
        assert!(store.list_running().is_empty());
    }

    #[tokio::test]
    async fn transient_network_error_waits_and_retries_same_round_without_failing_turn() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_seen = attempts.clone();
        let mut history = vec![user("断网后自动继续")];
        let (tx, rx) = mpsc::channel(64);
        let text = run_tool_loop_streaming_inner(
            &mut history,
            StreamingLoopParams {
                registry: Arc::new(ToolRegistry::new()),
                disclosure: None,
                events: tx,
                max_rounds: 1,
                session: None,
                limits: crate::agent::turn_budget::limits_from_env(),
                checkpoint: None,
                provider_base_url: None,
                network_recovery_policy: None,
            },
            move |_m, _tools| {
                let attempt = attempts_seen.fetch_add(1, Ordering::SeqCst) + 1;
                // 显式返回 Future：闭包需要 FnMut，不能把 attempts_seen 移进 async 块。
                let result: Result<StreamReceiver> = if attempt == 1 {
                    Err(crate::model::error_taxonomy::ProviderError::new(
                        crate::model::error_taxonomy::ProviderErrorClass::Network,
                        "connection refused by programmable provider",
                    )
                    .into())
                } else {
                    Ok(synthetic_stream(vec![
                        text_chunk("网络恢复后继续"),
                        finish_chunk("stop"),
                    ]))
                };
                std::future::ready(result)
            },
        )
        .await
        .expect("可重试网络错误必须自动等待后续跑，而不是终止回合");

        assert_eq!(text, "网络恢复后继续");
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            2,
            "同一 round 应自动重试一次"
        );
        let events = drain(rx).await;
        assert!(
            events.iter().any(|event| matches!(
                event,
                AgentEvent::BudgetUpdate { payload }
                    if payload.get("kind").and_then(serde_json::Value::as_str) == Some("retry_scheduled")
                        && payload.get("phase").and_then(serde_json::Value::as_str) == Some("waiting_network")
            )),
            "等待期间必须发出 waiting_network 状态而不是错误终态：{events:?}"
        );
        assert!(
            events
                .iter()
                .all(|event| !matches!(event, AgentEvent::Error { .. })),
            "自动恢复成功前不得把回合打成失败：{events:?}"
        );
    }

    /// 真断网：端口先拒绝连接，随后才监听；HEAD 探测与真实 SSE 请求都经过该端口。
    #[tokio::test]
    async fn real_refused_then_listening_provider_automatically_resumes_after_recovery() {
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let reservation = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("reserve provider port");
        let addr = reservation.local_addr().expect("provider addr");
        drop(reservation); // 此刻端口无人监听：第一次真实请求必然拒连。
        let base_url = format!("http://{addr}");
        let first_failure_at_ms = Arc::new(AtomicU64::new(0));
        let first_failure_server = first_failure_at_ms.clone();
        let listening_at_ms = Arc::new(AtomicU64::new(0));
        let listening_at_server = listening_at_ms.clone();
        let head_requests = Arc::new(AtomicUsize::new(0));
        let post_requests = Arc::new(AtomicUsize::new(0));
        let head_requests_server = head_requests.clone();
        let post_requests_server = post_requests.clone();
        let server = tokio::spawn(async move {
            for _ in 0..500 {
                if first_failure_server.load(Ordering::SeqCst) > 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert!(
                first_failure_server.load(Ordering::SeqCst) > 0,
                "首次真实请求必须先被拒绝了，才允许 provider 开始监听"
            );
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .expect("provider starts listening after the outage");
            listening_at_server.store(crate::agent::task_checkpoint::now_ms(), Ordering::SeqCst);
            eprintln!("FAKE_PROVIDER_LISTENING addr={addr}");
            // 首次超时请求的迟到 POST 可能先于恢复 HEAD 到达；持续监听，不能用固定
            // 两个连接把真正的恢复请求挡在已退出的 listener 之外。
            loop {
                let (mut socket, _) = listener.accept().await.expect("accept probe/request");
                let request_bytes = crate::tests::mock_http::read_request_full(&mut socket).await;
                let request = String::from_utf8_lossy(&request_bytes);
                eprintln!(
                    "FAKE_PROVIDER_REQUEST {}",
                    request.lines().next().unwrap_or("empty")
                );
                if request.starts_with("HEAD ") {
                    head_requests_server.fetch_add(1, Ordering::SeqCst);
                    socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await
                        .expect("write HEAD response");
                } else {
                    assert!(
                        request.starts_with("POST /v1/chat/completions "),
                        "{request}"
                    );
                    post_requests_server.fetch_add(1, Ordering::SeqCst);
                    let body = concat!(
                        "data: {\"choices\":[{\"delta\":{\"content\":\"真实断网后自动续\"},\"finish_reason\":null}]}\n\n",
                        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                        "data: [DONE]\n\n"
                    );
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    socket
                        .write_all(response.as_bytes())
                        .await
                        .expect("write SSE response");
                }
            }
        });

        let attempts = Arc::new(AtomicUsize::new(0));
        let first_attempt_at_ms = Arc::new(AtomicU64::new(0));
        let second_attempt_at_ms = Arc::new(AtomicU64::new(0));
        let attempts_seen = attempts.clone();
        let first_seen = first_attempt_at_ms.clone();
        let second_seen = second_attempt_at_ms.clone();
        let first_failure_seen = first_failure_at_ms.clone();
        let client = crate::model::llm::LLMClient::new(crate::model::llm::LLMConfig {
            provider: crate::model::llm::LLMProvider::DeepSeek,
            model: "programmable-offline-provider".into(),
            api_key: "not-a-real-secret".into(),
            base_url: base_url.clone(),
            timeout_secs: 2,
            ..Default::default()
        });
        let mut history = vec![user("先断网再恢复")];
        let (tx, rx) = mpsc::channel(64);
        let text = run_tool_loop_streaming_inner(
            &mut history,
            StreamingLoopParams {
                registry: Arc::new(ToolRegistry::new()),
                disclosure: None,
                events: tx,
                max_rounds: 1,
                session: None,
                limits: crate::agent::turn_budget::limits_from_env(),
                checkpoint: None,
                provider_base_url: Some(base_url),
                network_recovery_policy: Some(
                    crate::agent::network_recovery::NetworkRecoveryPolicy {
                        max_attempts: 8,
                        max_wait: std::time::Duration::from_secs(10),
                        base_delay: std::time::Duration::from_millis(5),
                        max_delay: std::time::Duration::from_millis(20),
                    },
                ),
            },
            move |messages, tools| {
                let client = client.clone();
                let attempt = attempts_seen.fetch_add(1, Ordering::SeqCst) + 1;
                let now = crate::agent::task_checkpoint::now_ms();
                if attempt == 1 {
                    first_seen.store(now, Ordering::SeqCst);
                } else {
                    second_seen.store(now, Ordering::SeqCst);
                }
                eprintln!("FAKE_PROVIDER_CLIENT_ATTEMPT attempt={attempt} now={now}");
                let first_failure_seen = first_failure_seen.clone();
                async move {
                    let mut source = client.chat_stream_with_tools(&messages, &tools).await?;
                    let (forward_tx, forward_rx) = mpsc::channel(64);
                    tokio::spawn(async move {
                        while let Some(item) = source.recv().await {
                            if let Err(err) = &item {
                                eprintln!("FAKE_PROVIDER_STREAM_ERROR attempt={attempt} error={err:?}");
                                if attempt == 1 {
                                    let failed_at = crate::agent::task_checkpoint::now_ms();
                                    first_failure_seen.store(failed_at, Ordering::SeqCst);
                                    eprintln!("FAKE_PROVIDER_FIRST_REFUSED now={failed_at}");
                                }
                            }
                            if forward_tx.send(item).await.is_err() {
                                break;
                            }
                        }
                    });
                    Ok(forward_rx)
                }
            },
        )
        .await
        .expect("网络监听恢复后必须无需用户点击自动续跑");
        let done_at_ms = crate::agent::task_checkpoint::now_ms();
        server.abort();
        let _ = server.await;
        assert!(
            head_requests.load(Ordering::SeqCst) >= 1,
            "恢复前必须真实发出 HEAD"
        );
        assert!(
            post_requests.load(Ordering::SeqCst) >= 1,
            "恢复后必须真实发出 POST"
        );

        let first = first_attempt_at_ms.load(Ordering::SeqCst);
        let listening = listening_at_ms.load(Ordering::SeqCst);
        let second = second_attempt_at_ms.load(Ordering::SeqCst);
        println!(
            "NETWORK_FIRST_ATTEMPT_MS={first} NETWORK_LISTEN_MS={listening} NETWORK_SECOND_ATTEMPT_MS={second} NETWORK_DONE_MS={done_at_ms}"
        );
        assert_eq!(text, "真实断网后自动续");
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        assert!(first < listening, "第一次请求必须发生在拒连阶段");
        assert!(second >= listening, "自动续跑必须发生在网络恢复之后");
        assert!(done_at_ms >= second);
        let events = drain(rx).await;
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::BudgetUpdate { payload }
                if payload.get("phase").and_then(serde_json::Value::as_str) == Some("waiting_network")
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::BudgetUpdate { payload }
                if payload.get("phase").and_then(serde_json::Value::as_str) == Some("network_recovered")
        )));
        assert!(events
            .iter()
            .all(|event| !matches!(event, AgentEvent::Error { .. })));
    }

    #[tokio::test]
    async fn midstream_network_error_resumes_without_duplicating_partial_text() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_seen = attempts.clone();
        let mut history = vec![user("保留流式断点")];
        let (tx, rx) = mpsc::channel(64);
        let text = run_tool_loop_streaming_inner(
            &mut history,
            StreamingLoopParams {
                registry: Arc::new(ToolRegistry::new()),
                disclosure: None,
                events: tx,
                max_rounds: 1,
                session: None,
                limits: crate::agent::turn_budget::limits_from_env(),
                checkpoint: None,
                provider_base_url: None,
            network_recovery_policy: None,
            },
            move |messages, _tools| {
                let attempt = attempts_seen.fetch_add(1, Ordering::SeqCst) + 1;
                async move {
                    if attempt == 1 {
                        let (stream_tx, stream_rx) = mpsc::channel(64);
                        stream_tx.send(Ok(text_chunk("前半"))).await.expect("partial chunk");
                        stream_tx
                            .send(Err(crate::model::error_taxonomy::ProviderError::new(
                                crate::model::error_taxonomy::ProviderErrorClass::Network,
                                "midstream disconnect",
                            )
                            .into()))
                            .await
                            .expect("midstream network error");
                        drop(stream_tx);
                        return Ok(stream_rx);
                    }
                    assert!(
                        messages.iter().any(|message| matches!(
                            message,
                            Message::Assistant { content, .. } if content == "前半"
                        )),
                        "续跑请求必须携带已输出的半截助手消息"
                    );
                    assert!(
                        messages.iter().any(|message| matches!(
                            message,
                            Message::System { content, .. } if content.contains("不要重复已输出内容")
                        )),
                        "续跑请求必须明确要求不重复前缀"
                    );
                    Ok(synthetic_stream(vec![
                        text_chunk("后半"),
                        finish_chunk("stop"),
                    ]))
                }
            },
        )
        .await
        .expect("流式中途断网也必须自动等待并续跑");

        assert_eq!(text, "前半后半");
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        let events = drain(rx).await;
        let deltas: Vec<&str> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec!["前半", "后半"], "已输出前缀不得重放");
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::BudgetUpdate { payload }
                if payload.get("phase").and_then(serde_json::Value::as_str) == Some("waiting_network")
        )));
        assert!(events
            .iter()
            .all(|event| !matches!(event, AgentEvent::Error { .. })));
    }

    #[tokio::test]
    async fn simultaneous_sessions_keep_independent_network_recovery_budgets() {
        async fn exercise(session: &str) -> (usize, Vec<AgentEvent>) {
            let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let attempts_seen = attempts.clone();
            let mut history = vec![user("并行断网")];
            let (tx, rx) = mpsc::channel(64);
            let text = run_tool_loop_streaming_inner(
                &mut history,
                StreamingLoopParams {
                    registry: Arc::new(ToolRegistry::new()),
                    disclosure: None,
                    events: tx,
                    max_rounds: 1,
                    session: Some(session.to_string()),
                    limits: crate::agent::turn_budget::limits_from_env(),
                    checkpoint: None,
                    provider_base_url: None,
                    network_recovery_policy: None,
                },
                move |_m, _tools| {
                    let attempt =
                        attempts_seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    async move {
                        if attempt == 1 {
                            return Err(crate::model::error_taxonomy::ProviderError::new(
                                crate::model::error_taxonomy::ProviderErrorClass::Network,
                                "offline",
                            )
                            .into());
                        }
                        Ok(synthetic_stream(vec![
                            text_chunk("已恢复"),
                            finish_chunk("stop"),
                        ]))
                    }
                },
            )
            .await
            .expect("每个会话都应独立恢复");
            assert_eq!(text, "已恢复");
            (
                attempts.load(std::sync::atomic::Ordering::SeqCst),
                drain(rx).await,
            )
        }

        let ((attempts_a, events_a), (attempts_b, events_b)) = tokio::join!(
            exercise("network-recovery-session-a"),
            exercise("network-recovery-session-b"),
        );
        assert_eq!(attempts_a, 2);
        assert_eq!(attempts_b, 2);
        for events in [&events_a, &events_b] {
            assert!(events.iter().any(|event| matches!(
                event,
                AgentEvent::BudgetUpdate { payload }
                    if payload.get("phase").and_then(serde_json::Value::as_str) == Some("waiting_network")
            )));
            assert!(events
                .iter()
                .all(|event| !matches!(event, AgentEvent::Error { .. })));
        }
    }

    #[tokio::test]
    async fn waiting_network_task_can_be_cancelled_without_turning_into_failure() {
        let (tx, mut rx) = mpsc::channel(64);
        let handle = tokio::spawn(async move {
            let mut history = vec![user("取消等待")];
            run_tool_loop_streaming_inner(
                &mut history,
                StreamingLoopParams {
                    registry: Arc::new(ToolRegistry::new()),
                    disclosure: None,
                    events: tx,
                    max_rounds: 1,
                    session: None,
                    limits: crate::agent::turn_budget::limits_from_env(),
                    checkpoint: None,
                    provider_base_url: None,
                    network_recovery_policy: None,
                },
                move |_m, _tools| async move {
                    Err(crate::model::error_taxonomy::ProviderError::new(
                        crate::model::error_taxonomy::ProviderErrorClass::Network,
                        "still offline",
                    )
                    .into())
                },
            )
            .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                let event = rx.recv().await.expect("waiting event");
                if matches!(
                    event,
                    AgentEvent::BudgetUpdate { ref payload }
                        if payload.get("phase").and_then(serde_json::Value::as_str) == Some("waiting_network")
                ) {
                    break;
                }
            }
        })
        .await
        .expect("must enter waiting_network before cancellation");
        handle.abort();
        let joined = handle.await;
        assert!(joined.expect_err("cancelled task").is_cancelled());
    }
}
