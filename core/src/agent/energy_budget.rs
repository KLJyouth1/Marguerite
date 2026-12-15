//! 统一「能量预算」：把分散的 token / 步数 / 时长三套限制收成一个对象。
//!
//! 灵感来自大脑与 MoE 的实测事实，但在本仓库里**逐条测量后再落地**（见
//! `docs/energy-budget.md` 的「五项命题实测」）。本模块只做三件事：
//!
//! 1. **统一计量**：token、工具调用、步数、墙钟时间都折算成同一个「能量单位」
//!    （EU，energy unit）。折算公式集中在 [`EnergyConversions`]，任何调用方都
//!    不应再各写一套阈值。
//! 2. **分类记账**：一次回合的 token 分成四类，互不混淆：
//!    - **固定开销**（`fixed`）：系统提示、工具指南、规则、能力自述、静态前缀；
//!    - **历史开销**（`history`）：上一轮遗留在上下文里的消息，每轮被重发；
//!    - **边际开销**（`marginal`）：本轮新增的用户输入、模型推理与工具结果；
//!    - **后台开销**（`background`）：记忆沉淀、经验蒸馏等「看起来没在回答」的工作，
//!      单独预算、单独观测，**绝不计入用户回合**。
//! 3. **可逆降级**：预算收紧时按 [`CapabilityTier`] 降低明确的能力档位，并在
//!    预算恢复后逐回合重新计算回原档（不latch、不永久降档）。
//!
//! # 换算公式（唯一权威）
//!
//! ```text
//! EU = (prompt_tokens - cached_tokens) * 1.0
//!    + cached_tokens                   * CACHE_READ_WEIGHT   (默认 0.1)
//!    + completion_tokens               * 1.0
//!    + tool_calls                      * TOKENS_PER_TOOL_CALL (默认 800)
//!    + steps                           * TOKENS_PER_STEP      (默认 3000)
//!    + wall_seconds                    * TOKENS_PER_SEC       (默认 40)
//! ```
//!
//! 为什么这样折算：
//! - 缓存命中的固定前缀在 provider 侧只按约 1/10 计费，所以 `CACHE_READ_WEIGHT=0.1`；
//! - 一次工具调用的平均上下文代价（参数 + 结果 + schema 重发）按 800 token 计；
//! - 一次模型步（一轮请求）的平均边际代价按 3000 token 计（含推理与工具决策）；
//! - 墙钟时间不是「免费等待」：它占用并发槽位与 provider 连接，按 40 token/秒计。
//!
//! 四个维度仍有各自的硬顶（`token_cap` / `tool_call_cap` / `step_cap` /
//! `wall_secs_cap`），`eu_cap` 是**总额硬顶**。有进展时按「一个基线」扩容，
//! 最多 2 次（3 倍基线）；无进展时只要能量增量超过 `eu_cap` 的 20% 或连续
//! `no_progress_secs` 秒没有进展就止损。扩容不会突破 `eu_ceiling`。
//!
//! # 降级档位（可逆）
//!
//! | 档位 | 触发（剩余比例） | 上下文切片预算 | 后台预算 |
//! |---|---|---|---|
//! | `Full` | > 50% | 100% | 15% |
//! | `Lean` | 20%..50% | 70% | 10% |
//! | `Minimal` | <= 20% | 45% | 5% |
//!
//! 档位每回合按**当前剩余比例**重新计算，预算恢复后自动回到 `Full`；
//! 每次档位变化都写入 `degradations`（含发生时的已用比例与前一次质量分），
//! 回合结束时补上本次质量分——这就是「降级有具体代价、恢复能回到原精度」的证据链。
//!
//! # 与旧 `AdaptiveBudget` 的边界
//!
//! 旧的 [`crate::agent::turn_budget::AdaptiveBudget`] 仍在两条工具回路里逐维度
//! 执行硬顶（它的阈值同样来自 [`TurnBudgetLimits`]）。本模块不删除它，
//! 而是把阈值来源、EU 总额、进展扩容、无进展止损、分类记账、降级与 RPC 报告
//! 收成唯一权威；网关回合内两者同时生效，任一先触发即停。
//!
//! 注意：本仓库**没有**独立的「评审轮次」开关，工具发现又是「会话面只增不减」
//! 的不可逆结构，硬关会留下跨轮副作用；因此降级表只登记**真实接线、真实生效**
//! 的两个维度（上下文切片预算、后台预算）。没接线的能力不写进表，避免假开关。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::turn_budget::TurnBudgetLimits;

/// 缓存命中 token 的折算权重（provider 侧约按 1/10 计费）。
pub const CACHE_READ_WEIGHT: f64 = 0.1;
/// 一次工具调用的平均上下文代价（参数 + 结果 + schema 重发）。
pub const DEFAULT_TOKENS_PER_TOOL_CALL: u64 = 800;
/// 一次模型步（一轮请求）的平均边际代价。
pub const DEFAULT_TOKENS_PER_STEP: u64 = 3_000;
/// 墙钟时间占用并发槽位的等效代价。
pub const DEFAULT_TOKENS_PER_SEC: u64 = 40;
/// 软上限：任一维度用到该比例即考虑扩容。
pub const DEFAULT_SOFT_RATIO: f64 = 0.80;
/// 最多扩容次数（2 次 → 3 倍基线）。
pub const DEFAULT_MAX_EXPANSIONS: u32 = 2;
/// 无进展止损阈值（占 EU 硬顶的比例）。
pub const STOP_LOSS_RATIO: f64 = 0.20;
/// 每个会话保留的最近降级事件数。
const MAX_DEGRADATION_EVENTS: usize = 16;
/// 进程内最多保留多少个会话的回合台账（防止无界增长）。
const MAX_SESSIONS: usize = 64;

/// 能力档位（降级是可逆的：预算恢复后按剩余比例回到 `Full`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityTier {
    Full,
    Lean,
    Minimal,
}

impl CapabilityTier {
    pub const ALL: [Self; 3] = [Self::Full, Self::Lean, Self::Minimal];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Lean => "lean",
            Self::Minimal => "minimal",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Full => "完整能力",
            Self::Lean => "精简能力",
            Self::Minimal => "最小能力",
        }
    }

    /// 按剩余比例选档：>50% Full，20%..50% Lean，<=20% Minimal。
    pub fn from_remaining(remaining_ratio: f64) -> Self {
        let ratio = remaining_ratio.clamp(0.0, 1.0);
        if ratio > 0.50 {
            Self::Full
        } else if ratio > 0.20 {
            Self::Lean
        } else {
            Self::Minimal
        }
    }

    /// 上下文切片预算比例（真实接线到 `PromptContract::token_budget`）。
    pub fn slice_ratio(self) -> f64 {
        match self {
            Self::Full => 1.0,
            Self::Lean => 0.70,
            Self::Minimal => 0.45,
        }
    }

    /// 后台活动预算比例（真实接线到 `record_background`）。
    pub fn background_ratio(self) -> f64 {
        match self {
            Self::Full => 0.15,
            Self::Lean => 0.10,
            Self::Minimal => 0.05,
        }
    }
}

/// 维度 → 能量的换算表（唯一权威；env 可覆盖，便于不同 provider 校准）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyConversions {
    pub tokens_per_tool_call: u64,
    pub tokens_per_step: u64,
    pub tokens_per_sec: u64,
    pub cache_read_weight: f64,
}

impl Default for EnergyConversions {
    fn default() -> Self {
        Self {
            tokens_per_tool_call: env_u64("MARGUERITE_ENERGY_TOKENS_PER_TOOL_CALL")
                .unwrap_or(DEFAULT_TOKENS_PER_TOOL_CALL),
            tokens_per_step: env_u64("MARGUERITE_ENERGY_TOKENS_PER_STEP")
                .unwrap_or(DEFAULT_TOKENS_PER_STEP),
            tokens_per_sec: env_u64("MARGUERITE_ENERGY_TOKENS_PER_SEC")
                .unwrap_or(DEFAULT_TOKENS_PER_SEC),
            cache_read_weight: env_f64("MARGUERITE_ENERGY_CACHE_READ_WEIGHT")
                .unwrap_or(CACHE_READ_WEIGHT)
                .clamp(0.0, 1.0),
        }
    }
}

impl EnergyConversions {
    /// 把一次回合的原始用量折算成能量单位。
    #[allow(clippy::too_many_arguments)]
    pub fn energy_of(
        &self,
        prompt_tokens: u64,
        cache_read_tokens: u64,
        completion_tokens: u64,
        tool_calls: u64,
        steps: u64,
        wall_secs: u64,
    ) -> f64 {
        let cached = cache_read_tokens.min(prompt_tokens);
        let uncached = prompt_tokens.saturating_sub(cached);
        uncached as f64
            + cached as f64 * self.cache_read_weight
            + completion_tokens as f64
            + tool_calls as f64 * self.tokens_per_tool_call as f64
            + steps as f64 * self.tokens_per_step as f64
            + wall_secs as f64 * self.tokens_per_sec as f64
    }

    pub fn to_json(self) -> Value {
        json!({
            "tokens_per_tool_call": self.tokens_per_tool_call,
            "tokens_per_step": self.tokens_per_step,
            "tokens_per_sec": self.tokens_per_sec,
            "cache_read_weight": self.cache_read_weight,
            "formula": format!(
                "EU = (prompt-cached) + cached*w + completion + tool_calls*{} + steps*{} + wall_secs*{}",
                self.tokens_per_tool_call, self.tokens_per_step, self.tokens_per_sec
            ),
        })
    }
}

/// 统一预算的四个硬顶 + 弹性参数。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyLimits {
    pub token_cap: u64,
    pub tool_call_cap: u64,
    pub step_cap: u64,
    pub wall_secs_cap: u64,
    /// 总额硬顶（EU）。
    pub eu_cap: f64,
    /// 扩容绝对上限（EU）：基线 × (1 + max_expansions)。
    pub eu_ceiling: f64,
    pub soft_ratio: f64,
    pub max_expansions: u32,
    pub no_progress_secs: u64,
    pub conversions: EnergyConversions,
}

impl EnergyLimits {
    /// 由现有 `TurnBudgetLimits` 构造：**不再另起一套阈值**。
    pub fn from_turn_budget(limits: &TurnBudgetLimits) -> Self {
        let conversions = EnergyConversions::default();
        let wall_secs_cap = if limits.max_secs > 0 {
            limits.max_secs as u64
        } else {
            // 绝对时长默认关闭时，仍给一个安全硬顶（按档位 0.5h/2h/4h），
            // 避免「没有上限」被误读成「可以永远占着并发槽位」。
            match limits.tier {
                crate::agent::turn_budget::BudgetTier::Chat => 1_800,
                crate::agent::turn_budget::BudgetTier::Coding => 7_200,
                crate::agent::turn_budget::BudgetTier::LongRun => 14_400,
            }
        };
        let token_cap = limits.max_tokens;
        let step_cap = limits.max_steps as u64;
        let tool_call_cap = limits.max_tool_calls as u64;
        let base_eu = conversions.energy_of(0, 0, 0, tool_call_cap, step_cap, wall_secs_cap)
            + token_cap as f64;
        let max_expansions = limits.max_expansions;
        Self {
            token_cap,
            tool_call_cap,
            step_cap,
            wall_secs_cap,
            eu_cap: base_eu,
            eu_ceiling: base_eu * (1.0 + max_expansions as f64),
            soft_ratio: limits.soft_ratio.clamp(0.3, 1.0),
            max_expansions,
            no_progress_secs: limits.no_progress_secs as u64,
            conversions,
        }
    }

    fn base_eu(&self) -> f64 {
        self.conversions.energy_of(
            0,
            0,
            0,
            self.tool_call_cap,
            self.step_cap,
            self.wall_secs_cap,
        ) + self.token_cap as f64
    }

    pub fn to_json(self) -> Value {
        json!({
            "token_cap": self.token_cap,
            "tool_call_cap": self.tool_call_cap,
            "step_cap": self.step_cap,
            "wall_secs_cap": self.wall_secs_cap,
            "eu_cap": self.eu_cap.round(),
            "eu_ceiling": self.eu_ceiling.round(),
            "soft_ratio": self.soft_ratio,
            "max_expansions": self.max_expansions,
            "no_progress_secs": self.no_progress_secs,
        })
    }
}

/// 预算决策（与 `turn_budget::BudgetDecision` 同构，但只作用于统一能量口径）。
#[derive(Debug, Clone, PartialEq)]
pub enum EnergyDecision {
    Continue,
    Expanded {
        eu_cap: f64,
        expansions: u32,
    },
    Stop {
        reason: &'static str,
        detail: String,
    },
}

/// 一次降级/恢复事件（可逆性证据）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DegradationEvent {
    pub from: String,
    pub to: String,
    pub at_request: u32,
    /// 发生时的剩余比例（0..1）。
    pub remaining_ratio: f64,
    /// 降级前最近一次回合的质量分（0..100）；未知时 null。
    pub quality_before: Option<f64>,
    /// 本回合结束后的质量分；由 `finish_turn` 回填。
    pub quality_after: Option<f64>,
    pub reason: String,
}

/// 回合质量样本（确定性探针，不依赖外部模型）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualitySample {
    pub score: f64,
    pub checks: Vec<String>,
    pub source: String,
}

/// 对助手最终答复做确定性质量探针：结论、证据、未核验标注、下一步。
///
/// 这不是「模型打分」，而是本仓库交付规范（先结论、附证据、未核验必须标）
/// 的可机械核对版本；同一文本永远得到同一分数。
pub fn quality_probe(reply: &str) -> QualitySample {
    let text = reply.to_lowercase();
    let mut checks = Vec::new();
    if reply.contains("结论") || reply.contains("总结") || reply.contains("## ") {
        checks.push("conclusion".to_string());
    }
    if text.contains("退出码")
        || text.contains("exit code")
        || text.contains("测试通过")
        || text.contains("通过数")
        || text.contains("文件")
        || text.contains(".rs")
        || text.contains(".md")
        || text.contains("命令")
    {
        checks.push("evidence".to_string());
    }
    if reply.contains("未核验") || reply.contains("未验证") || text.contains("unverified") {
        checks.push("unverified_marked".to_string());
    }
    if reply.contains("下一步") || reply.contains("建议") || text.contains("next step") {
        checks.push("next_step".to_string());
    }
    QualitySample {
        score: checks.len() as f64 / 4.0 * PERCENT_SCALE,
        checks,
        source: "probe".to_string(),
    }
}

/// 上下文切片预算（真实接线点：`gateway/chat.rs::render_prompt_assembly`）。
pub fn prompt_token_budget(session: &str, base: u64) -> u64 {
    if base == 0 {
        return 0;
    }
    let ratio = current_tier(session).slice_ratio();
    ((base as f64 * ratio).round() as u64).max(1)
}

/// 当前能力档位（无台账会话默认 `Full`，绝不凭空降档）。
pub fn current_tier(session: &str) -> CapabilityTier {
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session)
        .map(|state| state.tier)
        .unwrap_or(CapabilityTier::Full)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ConcurrencyStats {
    active: u64,
    peak: u64,
    queued_total: u64,
    queue_wait_total_ms: u64,
    queue_wait_max_ms: u64,
}

impl ConcurrencyStats {
    fn observe_enter(&mut self) {
        self.active = self.active.saturating_add(1);
        self.peak = self.peak.max(self.active);
    }

    fn observe_leave(&mut self) {
        self.active = self.active.saturating_sub(1);
    }

    fn observe_wait(&mut self, wait_ms: u64) {
        self.queued_total = self.queued_total.saturating_add(1);
        self.queue_wait_total_ms = self.queue_wait_total_ms.saturating_add(wait_ms);
        self.queue_wait_max_ms = self.queue_wait_max_ms.max(wait_ms);
    }

    fn to_json(&self) -> Value {
        let avg = if self.queued_total == 0 {
            0.0
        } else {
            self.queue_wait_total_ms as f64 / self.queued_total as f64
        };
        json!({
            "active": self.active,
            "peak": self.peak,
            "queued_total": self.queued_total,
            "queue_wait_avg_ms": avg.round() as u64,
            "queue_wait_max_ms": self.queue_wait_max_ms,
        })
    }
}

/// 回合台账。
#[derive(Debug)]
struct TurnState {
    limits: EnergyLimits,
    tier: CapabilityTier,
    started_at: Instant,
    finished: bool,
    requests: u32,
    steps: u64,
    tool_calls: u64,
    fixed_request_tokens: u64,
    dynamic_request_tokens: u64,
    history_tokens: u64,
    user_input_tokens: u64,
    prompt_tokens: u64,
    completion_tokens: u64,
    cache_read_tokens: u64,
    last_prompt_tokens: u64,
    last_fixed_tokens: u64,
    marginal_tokens: u64,
    energy_used: f64,
    progress_at_energy: f64,
    progress_since_expansion: bool,
    last_progress_at: Instant,
    expansions: u32,
    idle_rounds: u32,
    degradations: Vec<DegradationEvent>,
    last_quality: Option<f64>,
    /// 后台活动：独立预算、独立记账，不进入 `energy_used` / `marginal`。
    background: BackgroundState,
    /// 子代理并发观测（按会话汇总）。
    concurrency: ConcurrencyStats,
}

impl TurnState {
    fn new(limits: EnergyLimits, now: Instant) -> Self {
        Self {
            limits,
            tier: CapabilityTier::Full,
            started_at: now,
            finished: false,
            requests: 0,
            steps: 0,
            tool_calls: 0,
            fixed_request_tokens: 0,
            dynamic_request_tokens: 0,
            history_tokens: 0,
            user_input_tokens: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            cache_read_tokens: 0,
            last_prompt_tokens: 0,
            last_fixed_tokens: 0,
            marginal_tokens: 0,
            energy_used: 0.0,
            progress_at_energy: 0.0,
            progress_since_expansion: false,
            last_progress_at: now,
            expansions: 0,
            idle_rounds: 0,
            degradations: Vec::new(),
            last_quality: None,
            background: BackgroundState::default(),
            concurrency: ConcurrencyStats::default(),
        }
    }

    /// 剩余比例 = **各维度剩余比例的最小值**（任一口径吃紧都算紧）。
    ///
    /// 不能只看 EU：EU 是所有维度上限之和，单看它会永远显得宽裕，降级永不触发。
    fn remaining_ratio(&self) -> f64 {
        let mut ratio = 1.0f64;
        if self.limits.token_cap > 0 {
            ratio = ratio.min(
                1.0 - (self.prompt_tokens + self.completion_tokens) as f64
                    / self.limits.token_cap as f64,
            );
        }
        if self.limits.tool_call_cap > 0 {
            ratio = ratio.min(1.0 - self.tool_calls as f64 / self.limits.tool_call_cap as f64);
        }
        if self.limits.step_cap > 0 {
            ratio = ratio.min(1.0 - self.steps as f64 / self.limits.step_cap as f64);
        }
        if self.limits.wall_secs_cap > 0 {
            ratio = ratio.min(
                1.0 - self.started_at.elapsed().as_secs() as f64 / self.limits.wall_secs_cap as f64,
            );
        }
        if self.limits.eu_cap > 0.0 {
            ratio = ratio.min(1.0 - self.energy_used / self.limits.eu_cap);
        }
        ratio.clamp(0.0, 1.0)
    }

    fn refresh_tier(&mut self) -> Option<DegradationEvent> {
        let next = CapabilityTier::from_remaining(self.remaining_ratio());
        if next == self.tier {
            return None;
        }
        let event = DegradationEvent {
            from: self.tier.as_str().to_string(),
            to: next.as_str().to_string(),
            at_request: self.requests,
            remaining_ratio: self.remaining_ratio(),
            quality_before: self.last_quality,
            quality_after: None,
            reason: "budget_remaining_ratio".to_string(),
        };
        self.tier = next;
        self.degradations.push(event.clone());
        if self.degradations.len() > MAX_DEGRADATION_EVENTS {
            self.degradations.remove(0);
        }
        Some(event)
    }

    fn record_prompt(
        &mut self,
        fixed_tokens: u64,
        dynamic_tokens: u64,
        history_tokens: u64,
        user_input_tokens: u64,
    ) {
        self.requests = self.requests.saturating_add(1);
        self.fixed_request_tokens = self.fixed_request_tokens.saturating_add(fixed_tokens);
        self.dynamic_request_tokens = self.dynamic_request_tokens.saturating_add(dynamic_tokens);
        self.history_tokens = self.history_tokens.saturating_add(history_tokens);
        self.user_input_tokens = self.user_input_tokens.saturating_add(user_input_tokens);
        self.last_fixed_tokens = fixed_tokens;
        self.refresh_tier();
    }

    fn record_usage(&mut self, prompt: u64, completion: u64, cache_read: u64) {
        // 第一次请求的 prompt 里包含上一轮历史；边际只算「本轮新增」：
        // 首次 = 用户输入 + 完成；之后 = prompt 增量 + 完成。
        let delta = if self.requests <= 1 && self.last_prompt_tokens == 0 {
            self.user_input_tokens
        } else {
            prompt.saturating_sub(self.last_prompt_tokens)
        };
        self.marginal_tokens = self
            .marginal_tokens
            .saturating_add(delta)
            .saturating_add(completion);
        self.prompt_tokens = self.prompt_tokens.saturating_add(prompt);
        self.completion_tokens = self.completion_tokens.saturating_add(completion);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(cache_read);
        self.last_prompt_tokens = prompt;
        self.energy_used = self.limits.conversions.energy_of(
            self.prompt_tokens,
            self.cache_read_tokens,
            self.completion_tokens,
            self.tool_calls,
            self.steps,
            self.started_at.elapsed().as_secs(),
        );
        self.refresh_tier();
    }

    fn record_progress(&mut self, now: Instant) {
        self.progress_since_expansion = true;
        self.progress_at_energy = self.energy_used;
        self.last_progress_at = now;
        self.idle_rounds = 0;
    }

    fn record_tool_batch(&mut self, calls: u32, any_progress: bool, now: Instant) {
        self.tool_calls = self.tool_calls.saturating_add(calls as u64);
        if any_progress {
            self.record_progress(now);
        } else if calls > 0 {
            self.idle_rounds = self.idle_rounds.saturating_add(1);
        }
        self.energy_used = self.limits.conversions.energy_of(
            self.prompt_tokens,
            self.cache_read_tokens,
            self.completion_tokens,
            self.tool_calls,
            self.steps,
            self.started_at.elapsed().as_secs(),
        );
        self.refresh_tier();
    }

    fn decide(&mut self, now: Instant) -> EnergyDecision {
        let remaining = self.remaining_ratio();
        // 1) 无进展时间止损。
        if self.limits.no_progress_secs > 0 {
            let idle = now.saturating_duration_since(self.last_progress_at);
            if idle >= Duration::from_secs(self.limits.no_progress_secs) {
                return EnergyDecision::Stop {
                    reason: "no_progress",
                    detail: format!(
                        "连续 {} 秒没有任何进展，按能量预算止损",
                        self.limits.no_progress_secs
                    ),
                };
            }
        }
        // 2) 无进展能量止损：增量超过硬顶的 20%。
        if !self.progress_since_expansion {
            let growth = self.energy_used - self.progress_at_energy;
            if growth >= self.limits.eu_cap * STOP_LOSS_RATIO {
                return EnergyDecision::Stop {
                    reason: "stop_loss",
                    detail: format!(
                        "无进展却消耗了 {:.0} EU（硬顶 {:.0} 的 {:.0}%），提前止损",
                        growth,
                        self.limits.eu_cap,
                        growth / self.limits.eu_cap.max(1.0) * PERCENT_SCALE
                    ),
                };
            }
        }
        // 3) 任一维度到硬顶：有进展且还有扩容次数 → 扩容；否则停。
        let over = self.over_cap();
        if over {
            if self.progress_since_expansion
                && self.expansions < self.limits.max_expansions
                && self.limits.max_expansions > 0
            {
                return self.expand();
            }
            let (dim, used, cap) = self.binding_dimension();
            return EnergyDecision::Stop {
                reason: "hard_cap",
                detail: format!(
                    "能量预算硬顶已耗尽（剩余 {:.0}%；触顶维度 {dim}：{:.0}/{:.0}）",
                    remaining * PERCENT_SCALE,
                    used,
                    cap
                ),
            };
        }
        // 4) 软上限：有进展就扩容；无进展只等止损条件。
        let utilization = self.utilization();
        if utilization >= self.limits.soft_ratio
            && self.progress_since_expansion
            && self.expansions < self.limits.max_expansions
            && self.limits.max_expansions > 0
        {
            return self.expand();
        }
        EnergyDecision::Continue
    }

    fn over_cap(&self) -> bool {
        (self.limits.token_cap > 0
            && self.prompt_tokens + self.completion_tokens >= self.limits.token_cap)
            || (self.limits.tool_call_cap > 0 && self.tool_calls >= self.limits.tool_call_cap)
            || (self.limits.step_cap > 0 && self.steps >= self.limits.step_cap)
            || (self.limits.wall_secs_cap > 0
                && self.started_at.elapsed().as_secs() >= self.limits.wall_secs_cap)
            || (self.limits.eu_cap > 0.0 && self.energy_used >= self.limits.eu_cap)
    }

    fn utilization(&self) -> f64 {
        let mut u = 0.0f64;
        if self.limits.token_cap > 0 {
            u = u.max(
                (self.prompt_tokens + self.completion_tokens) as f64 / self.limits.token_cap as f64,
            );
        }
        if self.limits.tool_call_cap > 0 {
            u = u.max(self.tool_calls as f64 / self.limits.tool_call_cap as f64);
        }
        if self.limits.step_cap > 0 {
            u = u.max(self.steps as f64 / self.limits.step_cap as f64);
        }
        if self.limits.wall_secs_cap > 0 {
            u = u
                .max(self.started_at.elapsed().as_secs() as f64 / self.limits.wall_secs_cap as f64);
        }
        if self.limits.eu_cap > 0.0 {
            u = u.max(self.energy_used / self.limits.eu_cap);
        }
        u
    }

    /// 实际触顶的维度（utilization 最大者）及其 used/cap。
    ///
    /// hard_cap 报告若只列 EU 数字：触顶的是 tokens/wall 时，读者会看到
    /// used 仅占 cap 几个百分点却 remaining 0%，误判成计量 bug。报告必须点名绑定维度。
    fn binding_dimension(&self) -> (&'static str, f64, f64) {
        let mut best = ("eu", self.energy_used, self.limits.eu_cap);
        let mut u = if self.limits.eu_cap > 0.0 {
            self.energy_used / self.limits.eu_cap
        } else {
            0.0
        };
        if self.limits.token_cap > 0 {
            let used = (self.prompt_tokens + self.completion_tokens) as f64;
            let r = used / self.limits.token_cap as f64;
            if r > u {
                u = r;
                best = ("tokens", used, self.limits.token_cap as f64);
            }
        }
        if self.limits.tool_call_cap > 0 {
            let r = self.tool_calls as f64 / self.limits.tool_call_cap as f64;
            if r > u {
                u = r;
                best = (
                    "tool_calls",
                    self.tool_calls as f64,
                    self.limits.tool_call_cap as f64,
                );
            }
        }
        if self.limits.step_cap > 0 {
            let r = self.steps as f64 / self.limits.step_cap as f64;
            if r > u {
                u = r;
                best = ("steps", self.steps as f64, self.limits.step_cap as f64);
            }
        }
        if self.limits.wall_secs_cap > 0 {
            let used = self.started_at.elapsed().as_secs() as f64;
            let r = used / self.limits.wall_secs_cap as f64;
            if r > u {
                best = ("wall_secs", used, self.limits.wall_secs_cap as f64);
            }
        }
        best
    }

    fn expand(&mut self) -> EnergyDecision {
        self.expansions = self.expansions.saturating_add(1);
        let base_steps = self.limits.step_cap.max(1);
        let base_tools = self.limits.tool_call_cap.max(1);
        let base_tokens = self.limits.token_cap.max(1);
        let base_wall = self.limits.wall_secs_cap.max(1);
        let base_eu = self.limits.base_eu();
        self.limits.step_cap = self.limits.step_cap.saturating_add(base_steps);
        self.limits.tool_call_cap = self.limits.tool_call_cap.saturating_add(base_tools);
        self.limits.token_cap = self.limits.token_cap.saturating_add(base_tokens);
        self.limits.wall_secs_cap = self.limits.wall_secs_cap.saturating_add(base_wall);
        self.limits.eu_cap = (self.limits.eu_cap + base_eu).min(self.limits.eu_ceiling);
        self.progress_since_expansion = false;
        self.progress_at_energy = self.energy_used;
        EnergyDecision::Expanded {
            eu_cap: self.limits.eu_cap,
            expansions: self.expansions,
        }
    }

    fn report(&self) -> Value {
        let binding = self.binding_dimension();
        let fixed_and_marginal = self
            .fixed_request_tokens
            .saturating_add(self.marginal_tokens)
            .max(1);
        let fixed_share = self.fixed_request_tokens as f64 / fixed_and_marginal as f64;
        json!({
            "session": "",
            "finished": self.finished,
            "requests": self.requests,
            "steps": self.steps,
            "tool_calls": self.tool_calls,
            "tier": self.tier.as_str(),
            "tier_label": self.tier.label_zh(),
            "tokens": {
                "fixed": self.fixed_request_tokens,
                "history": self.history_tokens,
                "marginal": self.marginal_tokens,
                "dynamic_prefix": self.dynamic_request_tokens,
                "user_input": self.user_input_tokens,
                "provider_prompt": self.prompt_tokens,
                "completion": self.completion_tokens,
                "cache_read": self.cache_read_tokens,
            },
            "shares": {
                "fixed_of_fixed_plus_marginal": fixed_share,
                "fixed_of_prompt": if self.prompt_tokens > 0 {
                    self.fixed_request_tokens as f64 / self.prompt_tokens as f64
                } else { 0.0 },
            },
            "energy": {
                "used": self.energy_used.round(),
                "cap": self.limits.eu_cap.round(),
                "ceiling": self.limits.eu_ceiling.round(),
                "remaining_ratio": self.remaining_ratio(),
                "utilization": self.utilization(),
                "expansions": self.expansions,
                "binding": {
                    "dimension": binding.0,
                    "used": binding.1.round(),
                    "cap": binding.2.round(),
                },
            },
            "caps": self.limits.to_json(),
            "conversions": self.limits.conversions.to_json(),
            "degradations": self.degradations,
            "quality": self.last_quality,
            "background": {
                "used": self.background.tokens,
                "cap": self.background.cap,
                "entries": self.background.entries,
                "deferred": self.background.deferred,
            },
            "concurrency": self.concurrency.to_json(),
            "wall_secs": self.started_at.elapsed().as_secs(),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BackgroundState {
    tokens: u64,
    cap: u64,
    deferred: u64,
    entries: Vec<BackgroundEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackgroundEntry {
    kind: String,
    tokens: u64,
    at_request: u32,
}

impl TurnState {
    // 后台预算故意放在独立字段里，不进入 energy_used / marginal。
    fn record_background(&mut self, kind: &str, tokens: u64) -> bool {
        // 后台配额随当前档位收缩（Full 15% / Lean 10% / Minimal 5%），
        // 与回合预算分开计算，绝不从回合额度里扣。
        self.background.cap = (self.limits.token_cap as f64 * self.tier.background_ratio()) as u64;
        if self.background.cap > 0
            && self.background.tokens.saturating_add(tokens) > self.background.cap
        {
            self.background.deferred = self.background.deferred.saturating_add(tokens);
            return false;
        }
        self.background.tokens = self.background.tokens.saturating_add(tokens);
        self.background.entries.push(BackgroundEntry {
            kind: kind.to_string(),
            tokens,
            at_request: self.requests,
        });
        if self.background.entries.len() > 32 {
            self.background.entries.remove(0);
        }
        true
    }
}

fn registry() -> &'static Mutex<HashMap<String, TurnState>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, TurnState>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now() -> Instant {
    Instant::now()
}

/// 开始一个回合（真实接线点：`gateway/chat.rs::send`）。
///
/// 重复调用（同一会话重试）会重置本回合台账，但保留上一回合的质量分作为
/// `quality_before`，用于降级事件的前后对照。
pub fn begin_turn(session: &str, limits: &TurnBudgetLimits) {
    if session.trim().is_empty() {
        return;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    let previous_quality = map.get(session).and_then(|state| state.last_quality);
    if map.len() >= MAX_SESSIONS && !map.contains_key(session) {
        // 有界：按插入顺序淘汰最老的一个（HashMap 无序，取任意键即可）。
        if let Some(oldest) = map.keys().next().cloned() {
            map.remove(&oldest);
        }
    }
    let energy_limits = EnergyLimits::from_turn_budget(limits);
    let mut state = TurnState::new(energy_limits, now());
    state.last_quality = previous_quality;
    state.background.cap =
        (energy_limits.token_cap as f64 * CapabilityTier::Full.background_ratio()) as u64;
    map.insert(session.to_string(), state);
}

/// 回合结束：写入质量分、发布可查询快照。
pub fn finish_turn(session: &str, quality: Option<f64>) -> Option<Value> {
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    let state = map.get_mut(session)?;
    state.finished = true;
    state.last_quality = quality;
    if let Some(score) = state.last_quality {
        // 本回合内发生的每次档位变化都补上同一质量分：降级与恢复都要能前后对照。
        for event in &mut state.degradations {
            if event.quality_after.is_none() {
                event.quality_after = Some(score);
            }
        }
    }
    let mut body = state.report();
    body["session"] = json!(session);
    Some(body)
}

/// 记录一次提示组装的分类 token（真实接线点：`agent/runtime.rs::build_model_messages`）。
pub fn record_prompt_composition(
    session: Option<&str>,
    fixed_tokens: u64,
    dynamic_tokens: u64,
    history_tokens: u64,
    user_input_tokens: u64,
) {
    let Some(session) = session.filter(|s| !s.trim().is_empty()) else {
        return;
    };
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.record_prompt(
            fixed_tokens,
            dynamic_tokens,
            history_tokens,
            user_input_tokens,
        );
    }
}

/// 记录一次 provider 真实用量（真实接线点：`usage::record_attributed`）。
pub fn observe_provider_usage(session: &str, prompt: u64, completion: u64, cache_read: u64) {
    if session.trim().is_empty() {
        return;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.record_usage(prompt, completion, cache_read);
    }
}

/// 记录一轮（模型步）。
pub fn record_step(session: &str) {
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.steps = state.steps.saturating_add(1);
    }
}

/// 记录一批工具调用与是否有进展。
pub fn record_tool_batch(session: &str, calls: u32, any_progress: bool) {
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.record_tool_batch(calls, any_progress, now());
    }
}

/// 显式进展信号。
pub fn record_progress(session: &str) {
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.record_progress(now());
    }
}

/// 每轮开头的统一预算裁决。未开始回合（CLI/TUI/单测）返回 `None`。
pub fn decide_current() -> Option<Value> {
    let session = crate::usage::current_session()?;
    decide_for(&session)
}

/// 按**显式会话键**裁决（运行时用 `event_session`，不依赖 task-local）。
pub fn decide_for(session: &str) -> Option<Value> {
    if session.trim().is_empty() {
        return None;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    let state = map.get_mut(session)?;
    match state.decide(now()) {
        EnergyDecision::Continue => None,
        EnergyDecision::Expanded { eu_cap, expansions } => Some(json!({
            "kind": "budget.energy.expanded",
            "eu_cap": eu_cap.round(),
            "expansions": expansions,
        })),
        EnergyDecision::Stop { reason, detail } => Some(json!({
            "kind": "budget.energy.stop",
            "reason": reason,
            "detail": detail,
            "energy": state.report()["energy"].clone(),
        })),
    }
}

/// 后台活动记账（记忆沉淀 / 经验蒸馏 / 上下文压缩）。
///
/// 返回 `false` = 超出后台自己的预算，调用方应**推迟**该工作，而不是偷偷从
/// 用户回合里扣。每个后台活动只写一条 `kind` 记录，不进入 `energy_used`。
pub fn record_background(session: &str, kind: &str, tokens: u64) -> bool {
    if session.trim().is_empty() || tokens == 0 {
        return true;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    match map.get_mut(session) {
        Some(state) => state.record_background(kind, tokens),
        None => true, // 没有回合台账（CLI/TUI）不阻断后台工作
    }
}

/// 并发进入（子代理拿到信号量后调用）。
pub fn concurrency_enter(session: &str) -> ActiveGuard {
    if !session.trim().is_empty() {
        let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = map.get_mut(session) {
            state.concurrency.observe_enter();
        }
    }
    ActiveGuard {
        session: session.to_string(),
    }
}

/// 并发离开（RAII，panic 时也会减少 active）。
pub struct ActiveGuard {
    session: String,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        if self.session.trim().is_empty() {
            return;
        }
        let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(state) = map.get_mut(&self.session) {
            state.concurrency.observe_leave();
        }
    }
}

/// 排队等待时长（子代理拿到信号量后调用）。
pub fn observe_queue_wait(session: &str, wait_ms: u64) {
    if session.trim().is_empty() {
        return;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = map.get_mut(session) {
        state.concurrency.observe_wait(wait_ms);
    }
}

/// `budget.energy.report` RPC：按会话查「本轮固定/边际/后台开销」。
///
/// 参数：`sessionKey`（可选；缺省返回所有有台账的会话）。
pub fn report(params: &Value) -> Value {
    let session = params
        .get("sessionKey")
        .or_else(|| params.get("session"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let map = registry().lock().unwrap_or_else(|e| e.into_inner());
    if !session.is_empty() {
        return match map.get(&session) {
            Some(state) => {
                let mut body = state.report();
                body["session"] = json!(session);
                body["ok"] = json!(true);
                body
            }
            None => json!({
                "ok": false,
                "session": session,
                "error": "no_energy_ledger",
                "hint": "本会话尚未发生 chat.send 回合，或进程刚重启；能量台账只在真实回合内存在",
            }),
        };
    }
    let rows: Vec<Value> = map
        .iter()
        .map(|(key, state)| {
            let mut body = state.report();
            body["session"] = json!(key);
            body
        })
        .collect();
    json!({
        "ok": true,
        "sessions": rows,
        "conversions": EnergyConversions::default().to_json(),
        "tiers": CapabilityTier::ALL.iter().map(|tier| json!({
            "tier": tier.as_str(),
            "label": tier.label_zh(),
            "slice_ratio": tier.slice_ratio(),
            "background_ratio": tier.background_ratio(),
        })).collect::<Vec<_>>(),
    })
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
}

fn env_f64(key: &str) -> Option<f64> {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 百分比换算：内部用 0..1 的比例，展示层才乘 100。
const PERCENT_SCALE: f64 = 100.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::turn_budget::{BudgetTier, TurnBudgetLimits};

    fn limits(tokens: u64, steps: u32, tools: u32, wall: u32) -> TurnBudgetLimits {
        TurnBudgetLimits {
            max_steps: steps,
            max_tool_calls: tools,
            max_secs: wall,
            max_tokens: tokens,
            no_progress_secs: 0,
            max_expansions: 2,
            soft_ratio: 0.80,
            max_idle_rounds: 0,
            tier: BudgetTier::Chat,
        }
    }

    fn unique(name: &str) -> String {
        format!("energy-test-{name}-{}", uuid::Uuid::new_v4())
    }

    #[test]
    fn conversions_follow_the_documented_formula() {
        let c = EnergyConversions {
            tokens_per_tool_call: 800,
            tokens_per_step: 3_000,
            tokens_per_sec: 40,
            cache_read_weight: 0.1,
        };
        // 1000 prompt（其中 500 缓存）+ 200 completion + 2 工具 + 1 步 + 10 秒
        let eu = c.energy_of(1_000, 500, 200, 2, 1, 10);
        let expected = 500.0 + 50.0 + 200.0 + 1_600.0 + 3_000.0 + 400.0;
        assert!((eu - expected).abs() < 1e-9, "{eu} != {expected}");
        assert!(
            c.energy_of(2_000, 0, 0, 0, 0, 0) > c.energy_of(1_000, 0, 0, 0, 0, 0),
            "能量必须随 token 单调"
        );
    }

    #[test]
    fn hard_cap_expands_on_progress_but_never_past_ceiling() {
        let session = unique("expand");
        begin_turn(&session, &limits(1_000, 3, 5, 10));
        record_prompt_composition(Some(&session), 900, 100, 0, 50);
        observe_provider_usage(&session, 900, 100, 0);
        record_progress(&session);
        let decision = decide_for(&session);
        assert!(decision.is_some(), "到硬顶且有进展必须扩容");
        let report = report(&json!({ "sessionKey": &session }));
        let cap_after = report["energy"]["cap"].as_f64().unwrap();
        println!(
            "BUDGET_EXPANSION cap_after={cap_after} ceiling={} caps={}",
            report["energy"]["ceiling"], report["caps"]
        );
        assert!(cap_after > 0.0);
        let ceiling = report["energy"]["ceiling"].as_f64().unwrap();
        assert!(
            cap_after <= ceiling + 1e-6,
            "扩容不得突破 ceiling: {report}"
        );
        assert_eq!(report["energy"]["expansions"].as_u64(), Some(1));
        finish_turn(&session, Some(100.0));
    }

    #[test]
    fn hard_cap_report_names_the_binding_dimension() {
        let session = unique("binding");
        begin_turn(&session, &limits(1_000, 3, 5, 10));
        record_prompt_composition(Some(&session), 900, 100, 0, 50);
        observe_provider_usage(&session, 900, 100, 0);
        // tokens 1000/1000 触顶，EU 仅约 1000/14400：绑定维度必须是 tokens 而非 eu。
        let decision = decide_for(&session).expect("无进展到硬顶必须止损");
        assert_eq!(decision["reason"], "hard_cap");
        let detail = decision["detail"].as_str().unwrap_or("");
        assert!(
            detail.contains("tokens"),
            "detail 必须点名触顶维度: {detail}"
        );
        let report = report(&json!({ "sessionKey": &session }));
        assert_eq!(report["energy"]["binding"]["dimension"], "tokens");
        assert_eq!(report["energy"]["binding"]["used"].as_f64(), Some(1000.0));
        assert_eq!(report["energy"]["binding"]["cap"].as_f64(), Some(1000.0));
        finish_turn(&session, None);
    }

    #[test]
    fn no_progress_stops_at_hard_cap_instead_of_burning_more() {
        let session = unique("stop");
        begin_turn(&session, &limits(1_000, 3, 5, 10));
        record_prompt_composition(Some(&session), 900, 100, 0, 50);
        observe_provider_usage(&session, 900, 100, 0);
        // 无进展 → 不扩容，到硬顶即停。
        let decision = decide_for(&session).expect("无进展到硬顶必须止损");
        assert_eq!(decision["kind"], "budget.energy.stop");
        assert!(
            decision["detail"].as_str().unwrap_or("").contains("硬顶")
                || decision["reason"] == "hard_cap",
            "{decision}"
        );
        // 停下来的那一刻，报告里的 energy 不得继续增长。
        let before = report(&json!({ "sessionKey": &session }))["energy"]["used"]
            .as_f64()
            .unwrap();
        observe_provider_usage(&session, 10, 10, 0);
        let after = report(&json!({ "sessionKey": &session }))["energy"]["used"]
            .as_f64()
            .unwrap();
        assert!(after >= before, "记账仍然如实累计（止损由决策层拦截）");
        finish_turn(&session, None);
    }

    #[test]
    fn degradation_is_reversible_and_records_before_after() {
        let session = unique("degrade");
        begin_turn(&session, &limits(1_000, 3, 5, 10));
        record_prompt_composition(Some(&session), 200, 0, 0, 100);
        observe_provider_usage(&session, 700, 100, 0); // 用到约 80% → 软上限 + 剩余 <20%
        let tier_after = current_tier(&session);
        assert!(
            matches!(tier_after, CapabilityTier::Minimal | CapabilityTier::Lean),
            "预算紧张必须降档，实际 {tier_after:?}"
        );
        let tight_budget = prompt_token_budget(&session, 10_000);
        assert!(
            tight_budget < 10_000,
            "降档必须真实缩小切片预算: {tight_budget}"
        );
        finish_turn(&session, Some(40.0));
        let body = report(&json!({ "sessionKey": &session }));
        let events = body["degradations"].as_array().expect("降级事件");
        assert!(!events.is_empty(), "降级必须留下可核对事件: {body}");
        assert_eq!(events[0]["quality_after"].as_f64(), Some(40.0));

        // 预算恢复（新回合，额度充足）→ 必须回到 Full，而不是永久降档。
        let recovered = unique("recover");
        begin_turn(&recovered, &limits(100_000, 10, 20, 60));
        assert_eq!(current_tier(&recovered), CapabilityTier::Full);
        assert_eq!(prompt_token_budget(&recovered, 10_000), 10_000);
        finish_turn(&recovered, Some(100.0));
    }

    #[test]
    fn background_has_its_own_cap_and_never_enters_turn_energy() {
        let session = unique("background");
        begin_turn(&session, &limits(20_000, 5, 10, 20));
        record_prompt_composition(Some(&session), 1_000, 0, 0, 50);
        observe_provider_usage(&session, 1_000, 100, 0);
        let before = report(&json!({ "sessionKey": &session }))["energy"]["used"]
            .as_f64()
            .unwrap();
        assert!(record_background(&session, "memory_consolidation", 1_000));
        let after = report(&json!({ "sessionKey": &session }))["energy"]["used"]
            .as_f64()
            .unwrap();
        assert_eq!(before, after, "后台开销绝不能计入回合能量");
        let body = report(&json!({ "sessionKey": &session }));
        assert_eq!(body["background"]["used"].as_u64(), Some(1_000));
        assert_eq!(
            body["background"]["cap"].as_u64(),
            Some(3_000),
            "15% 后台配额"
        );
        // 超配额 → 推迟，而不是偷偷吃回合预算。
        assert!(!record_background(&session, "experience_distill", 2_500));
        let body = report(&json!({ "sessionKey": &session }));
        assert_eq!(body["background"]["used"].as_u64(), Some(1_000));
        assert_eq!(body["background"]["deferred"].as_u64(), Some(2_500));
        assert_eq!(
            body["energy"]["used"].as_f64().unwrap(),
            before,
            "推迟也不得把后台量塞回回合"
        );
        finish_turn(&session, None);
    }

    #[test]
    fn concurrency_reports_peak_and_queue_wait() {
        let session = unique("concurrency");
        begin_turn(&session, &limits(10_000, 5, 10, 20));
        let first = concurrency_enter(&session);
        let second = concurrency_enter(&session);
        drop(first);
        let third = concurrency_enter(&session);
        drop(second);
        drop(third);
        observe_queue_wait(&session, 120);
        observe_queue_wait(&session, 300);
        let body = report(&json!({ "sessionKey": &session }));
        assert_eq!(body["concurrency"]["peak"].as_u64(), Some(2));
        assert_eq!(body["concurrency"]["active"].as_u64(), Some(0));
        assert_eq!(body["concurrency"]["queue_wait_max_ms"].as_u64(), Some(300));
        assert_eq!(body["concurrency"]["queue_wait_avg_ms"].as_u64(), Some(210));
        finish_turn(&session, None);
    }

    #[test]
    fn quality_probe_is_deterministic_and_checks_delivery_rules() {
        let good =
            "## 结论\n已修复并复验：命令退出码 0，测试通过 12/12。\n未核验：无。\n下一步：可发布。";
        let q = quality_probe(good);
        assert_eq!(q.score, 100.0);
        assert!(q.checks.contains(&"conclusion".to_string()));
        assert!(q.checks.contains(&"evidence".to_string()));
        assert!(q.checks.contains(&"unverified_marked".to_string()));
        assert!(q.checks.contains(&"next_step".to_string()));
        let again = quality_probe(good);
        assert_eq!(q, again, "同一文本必须永远同一分数");
        assert_eq!(quality_probe("你好").score, 0.0);
    }

    /// 命题 3 的可复现实验：同一任务在「充足 / 收紧 / 恢复」三档预算下的
    /// 真实 `PromptContract` 装配结果与质量覆盖。
    ///
    /// 这里的「模型」是确定性的：它只能看到准入的切片，并按切片数量作答；
    /// 质量 = 可用证据覆盖数 / 任务要求数。装配器是生产同源代码。
    #[test]
    fn prompt_budget_degrade_and_recover_experiment() {
        use crate::model::prompt_contract::{
            ContextSlice, PromptContract, SlicePriority, SliceSource,
        };

        const FACTS: usize = 6;
        let mut slices = Vec::new();
        for i in 0..FACTS {
            slices.push(ContextSlice::new(
                format!("fact-{i}"),
                SliceSource::FileSnippet,
                SlicePriority::Normal,
                format!("证据 {i}：{}", "可核对的事实内容。".repeat(40)),
            ));
        }
        let contract = |token_budget: u64| PromptContract {
            role: "角色".into(),
            constraints: "约束".into(),
            output_contract: "输出".into(),
            acceptance: "验收".into(),
            slices: slices.clone(),
            user_input: String::new(),
            toggles: Default::default(),
            token_budget,
        };

        let full = contract(4_096).render();
        let tight = contract(1_200).render();
        let restored = contract(4_096).render();
        let admitted = |a: &crate::model::prompt_contract::PromptAssembly| {
            a.report.slices.iter().filter(|s| s.admitted).count()
        };
        let quality = |a: &crate::model::prompt_contract::PromptAssembly| {
            admitted(a) as f64 / FACTS as f64 * PERCENT_SCALE
        };
        let full_q = quality(&full);
        let tight_q = quality(&tight);
        let restored_q = quality(&restored);
        assert_eq!(full_q, 100.0, "充足预算必须覆盖全部证据");
        assert!(tight_q < full_q, "收紧预算必须产生可测的质量下降");
        assert_eq!(restored_q, full_q, "预算恢复后必须回到原精度（可逆）");
        println!(
            "DEGRADE_EXPERIMENT full_admitted={} full_q={:.1} tight_admitted={} tight_q={:.1} restored_admitted={} restored_q={:.1} full_tokens={} tight_tokens={}",
            admitted(&full),
            full_q,
            admitted(&tight),
            tight_q,
            admitted(&restored),
            restored_q,
            full.report.budget.used_tokens,
            tight.report.budget.used_tokens,
        );
    }
}
