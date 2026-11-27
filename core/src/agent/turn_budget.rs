//! 单 turn 自适应预算（A1-4）。
//!
//! 设计原则：**不用死阈值掐断模型**，而是「基线分层 + 进展换额度 + 只拦病态循环」。
//!
//! 1. **基线分层**（步数 / 工具调用 / token，全部可配置）：
//!
//!    | 档位 | 典型场景 | 基线步数 | 工具调用 | token |
//!    |---|---|---|---|---|
//!    | `Chat` | 问答 / 闲聊 / 无工具 | 20 | 40 | 上下文窗口 × 60% |
//!    | `Coding` | 常规编码 / 有工作区 / 拿不准 | 80 | 160 | 上下文窗口 × 60% |
//!    | `LongRun` | 长程 / 复杂 / Bloom / 全谱 | 200 | 400 | 上下文窗口 × 60% |
//!
//!    判定依据：运行时模式、首轮意图（复用 `budget_policy::resolve` 的档位）、
//!    是否挂载工具、是否绑定工作区。拿不准时取**中间档**（Coding），不取最低档。
//!
//! 2. **弹性扩容**：用量达到软上限（默认 80%）时，先判定「本轮有没有实际进展」
//!    （成功的工具结果 / 非空输出 / 命令成功 / 状态推进）。有进展就自动扩容
//!    （每次 +1 个基线，最多到基线 3 倍）；无进展不扩容，继续观察或到顶终止。
//!
//! 3. **只拦病态循环**：同一工具 + 同参连续 3 次、连续 3 轮空转、
//!    审批被拒后重试同一命令 —— 命中立刻终止并给出可读原因，不等预算烧完。
//!
//! 4. **时间**：绝对时长预算默认关闭（`MARGUERITE_TURN_MAX_SECS=0`）；
//!    另有「连续 5 分钟无任何状态变化」的停滞检测（可配置），避免慢模型被误杀。
//!
//! 5. **可配置**（env，全部有默认值）：
//!    - 基线：`MARGUERITE_BUDGET_CHAT_STEPS` / `_CODING_STEPS` / `_LONG_STEPS`
//!    - 工具调用倍数：`MARGUERITE_BUDGET_TOOL_CALL_FACTOR`（默认 2）
//!    - token 比例：`MARGUERITE_BUDGET_TOKEN_RATIO`（默认 0.60）
//!    - 上下文窗口：`MARGUERITE_CONTEXT_WINDOW_TOKENS`（默认 64K，与引擎默认一致）
//!    - 扩容：`MARGUERITE_BUDGET_SOFT_RATIO`（0.80）/ `MARGUERITE_BUDGET_MAX_EXPANSIONS`（2 → 3 倍）
//!    - 停滞：`MARGUERITE_TURN_NO_PROGRESS_SECS`（300）/ `MARGUERITE_TURN_MAX_IDLE_ROUNDS`（3）
//!    - 绝对覆盖：`MARGUERITE_TURN_MAX_STEPS` / `_TOOL_CALLS` / `_SECS` / `_TOKENS`（设了即固定该上限并关闭扩容）
//!
//! 与 Python 侧（pyengine `engine/turn_budget.py`）的 `budget_exhausted` 结果体保持兼容：
//! `{status, budget:{kind,limit,used,remaining}, partial_text, task_id}`。

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// 三个基线档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BudgetTier {
    /// 问答 / 闲聊 / 无工具：20 步。
    #[default]
    Chat,
    /// 常规编码 / 有工作区 / 拿不准：80 步。
    Coding,
    /// 长程 / 复杂 / Bloom / 全谱：200 步。
    LongRun,
}

impl BudgetTier {
    pub fn as_str(self) -> &'static str {
        match self {
            BudgetTier::Chat => "chat",
            BudgetTier::Coding => "coding",
            BudgetTier::LongRun => "long_run",
        }
    }

    /// 基线步数（env 可覆盖）。
    pub fn base_steps(self) -> u32 {
        let (key, fallback) = match self {
            BudgetTier::Chat => ("MARGUERITE_BUDGET_CHAT_STEPS", 20),
            BudgetTier::Coding => ("MARGUERITE_BUDGET_CODING_STEPS", 80),
            BudgetTier::LongRun => ("MARGUERITE_BUDGET_LONG_STEPS", 200),
        };
        env_u32(key).unwrap_or(fallback)
    }
}

/// 判定基线档位（纯函数，便于单测）。
///
/// - 没有挂载工具 → `Chat`（问答不可能跑工具回路，20 步足够）；
/// - 意图档位 `Simple` → `Chat`；`Complex/Deep` → `LongRun`；
/// - 其余（`Standard` / 拿不准）→ `Coding`；绑定工作区时至少 `Coding`；
/// - Bloom / 全谱模式且不是 `Simple` → `LongRun`（强编排本身就是长任务信号）。
pub fn tier_for(
    mode: crate::mode::ModeKind,
    request: &str,
    has_tools: bool,
    has_workspace: bool,
) -> BudgetTier {
    use crate::agent::budget_policy::TaskScale;
    use crate::mode::ModeKind;

    if !has_tools {
        return BudgetTier::Chat;
    }
    let scale = crate::agent::budget_policy::resolve(request, 0, 0).scale;
    match scale {
        TaskScale::Simple => BudgetTier::Chat,
        TaskScale::Standard => {
            if matches!(mode, ModeKind::Bloom | ModeKind::OmniTranscend) {
                BudgetTier::LongRun
            } else {
                BudgetTier::Coding
            }
        }
        TaskScale::Complex | TaskScale::Deep => BudgetTier::LongRun,
    }
    .upgrade_for_workspace(has_workspace)
}

trait UpgradeForWorkspace {
    fn upgrade_for_workspace(self, has_workspace: bool) -> Self;
}

impl UpgradeForWorkspace for BudgetTier {
    fn upgrade_for_workspace(self, has_workspace: bool) -> Self {
        if has_workspace && self == BudgetTier::Chat {
            BudgetTier::Coding
        } else {
            self
        }
    }
}

/// 一组自适应预算参数（全部可配置；`0` = 关闭该项）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnBudgetLimits {
    /// 基线步数
    pub max_steps: u32,
    /// 基线工具调用次数（0 → 按步数 × 倍数推导）
    pub max_tool_calls: u32,
    /// 绝对时长上限（秒；0 = 关闭，只保留停滞检测）
    pub max_secs: u32,
    /// 基线 token 上限（0 → 按上下文窗口 × 比例推导）
    pub max_tokens: u64,
    /// 停滞检测：连续多少秒无进展即终止（0 = 关闭）
    pub no_progress_secs: u32,
    /// 最多扩容次数（0 = 不扩容；2 → 最多到基线 3 倍）
    pub max_expansions: u32,
    /// 软上限比例（达到即考虑扩容）
    pub soft_ratio: f64,
    /// 连续空转轮数上限（0 = 关闭）
    pub max_idle_rounds: u32,
    /// 基线档位（仅用于展示/诊断）
    pub tier: BudgetTier,
}

impl Default for TurnBudgetLimits {
    fn default() -> Self {
        Self {
            max_steps: 0,
            max_tool_calls: 0,
            max_secs: 0,
            max_tokens: 0,
            no_progress_secs: 0,
            max_expansions: 0,
            soft_ratio: 0.8,
            max_idle_rounds: 0,
            tier: BudgetTier::Chat,
        }
    }
}

impl TurnBudgetLimits {
    /// 是否所有项都关闭（无任何熔断/扩容）。
    pub fn is_disabled(&self) -> bool {
        self.max_steps == 0
            && self.max_tool_calls == 0
            && self.max_secs == 0
            && self.max_tokens == 0
            && self.no_progress_secs == 0
            && self.max_idle_rounds == 0
    }

    /// 按档位构造基线（token 与工具调用在这里按比例/倍数推导）。
    pub fn for_tier(tier: BudgetTier) -> Self {
        let steps = tier.base_steps();
        let factor = env_f64("MARGUERITE_BUDGET_TOOL_CALL_FACTOR").unwrap_or(2.0);
        let context_window = context_window_tokens();
        let ratio = env_f64("MARGUERITE_BUDGET_TOKEN_RATIO")
            .unwrap_or(crate::context::session::TURN_TOKEN_RATIO)
            .clamp(0.1, 1.0);
        Self {
            max_steps: steps,
            max_tool_calls: ((steps as f64) * factor).round() as u32,
            max_secs: 0,
            max_tokens: ((context_window as f64) * ratio) as u64,
            no_progress_secs: env_u32("MARGUERITE_TURN_NO_PROGRESS_SECS").unwrap_or(300),
            max_expansions: env_u32("MARGUERITE_BUDGET_MAX_EXPANSIONS").unwrap_or(2),
            soft_ratio: env_f64("MARGUERITE_BUDGET_SOFT_RATIO")
                .unwrap_or(0.80)
                .clamp(0.3, 1.0),
            max_idle_rounds: env_u32("MARGUERITE_TURN_MAX_IDLE_ROUNDS").unwrap_or(3),
            tier,
        }
    }

    /// 按模式推导（拿不到请求文本时用；拿不准取中间档 Coding）。
    pub fn for_mode(_mode: crate::mode::ModeKind) -> Self {
        Self::for_tier(BudgetTier::Coding)
    }

    /// 按「模式 + 首轮意图 + 工具/工作区」推导基线，再叠加 env 覆盖。
    pub fn for_request(
        mode: crate::mode::ModeKind,
        request: &str,
        has_tools: bool,
        has_workspace: bool,
    ) -> Self {
        let tier = tier_for(mode, request, has_tools, has_workspace);
        Self::for_tier(tier).with_env_overrides()
    }

    /// 叠加 `MARGUERITE_TURN_MAX_*` 绝对覆盖。
    ///
    /// 任一项被显式设置时，**关闭弹性扩容**（`max_expansions=0`）：运维/测试
    /// 要的是「卡死在这个数」，而不是被自动放宽。
    pub fn with_env_overrides(mut self) -> Self {
        let mut forced = false;
        if let Some(value) = env_u32("MARGUERITE_TURN_MAX_STEPS") {
            self.max_steps = value;
            forced = true;
        }
        if let Some(value) = env_u32("MARGUERITE_TURN_MAX_TOOL_CALLS") {
            self.max_tool_calls = value;
            forced = true;
        }
        if let Some(value) = env_u32("MARGUERITE_TURN_MAX_SECS") {
            self.max_secs = value;
            forced = true;
        }
        if let Some(value) = env_u64("MARGUERITE_TURN_MAX_TOKENS") {
            self.max_tokens = value;
            forced = true;
        }
        if forced {
            self.max_expansions = 0;
        }
        self
    }
}

/// 预算终止原因（可读、可本地化）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetStopReason {
    Steps,
    ToolCalls,
    Tokens,
    /// 绝对时长上限（默认关闭）。
    WallClock,
    /// 连续无进展超时（默认 5 分钟）。
    NoProgressTimeout,
    /// 连续空转轮数到顶。
    IdleRounds,
    /// 扩容已到基线 3 倍，仍有进展但额度用完（可继续执行）。
    Capped,
    /// 病态重复：同一工具 + 同参 3 次。
    PathologicalRepeat,
    /// 审批被拒/超时后仍重试同一命令。
    ApprovalRetry,
}

impl BudgetStopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            BudgetStopReason::Steps => "steps",
            BudgetStopReason::ToolCalls => "tool_calls",
            BudgetStopReason::Tokens => "tokens",
            BudgetStopReason::WallClock => "time",
            BudgetStopReason::NoProgressTimeout => "no_progress",
            BudgetStopReason::IdleRounds => "idle_rounds",
            BudgetStopReason::Capped => "capped",
            BudgetStopReason::PathologicalRepeat => "pathological_repeat",
            BudgetStopReason::ApprovalRetry => "approval_retry",
        }
    }

    /// 是否属于「病态循环」（不是额度问题，不应该给「继续执行」）。
    pub fn is_pathological(self) -> bool {
        matches!(
            self,
            BudgetStopReason::PathologicalRepeat
                | BudgetStopReason::ApprovalRetry
                | BudgetStopReason::IdleRounds
                | BudgetStopReason::NoProgressTimeout
        )
    }
}

/// 每轮的预算决策。
#[derive(Debug, Clone, PartialEq)]
pub enum BudgetDecision {
    Continue,
    /// 自动扩容（有进展时）。
    Expanded {
        step_cap: u32,
        tool_call_cap: u32,
        token_cap: u64,
        expansions: u32,
    },
    /// 接近软上限但无进展：给一次「该收口」提示，不扩容。
    Warn { hint: String },
    /// 终止（携带结构化 breach，供前端展示与错误码回传）。
    Stop {
        reason: BudgetStopReason,
        detail: String,
        breach: BudgetBreach,
    },
}

/// 一次预算终止的结构化描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetBreach {
    pub reason: BudgetStopReason,
    pub limit: u64,
    pub used: u64,
    pub remaining: u64,
    pub tier: BudgetTier,
    pub expansions: u32,
}

impl BudgetBreach {
    pub fn code(&self) -> &'static str {
        "budget_exhausted"
    }

    pub fn kind_str(&self) -> &'static str {
        self.reason.as_str()
    }

    pub fn can_continue(&self) -> bool {
        !self.reason.is_pathological()
    }

    /// 预算耗尽结构化回体（与 Python 侧字段对齐）。
    pub fn to_json(&self, partial_text: &str, task_id: Option<&str>) -> serde_json::Value {
        serde_json::json!({
            "status": self.code(),
            "budget": {
                "kind": self.kind_str(),
                "limit": self.limit,
                "used": self.used,
                "remaining": self.remaining,
                "tier": self.tier.as_str(),
                "expansions": self.expansions,
                "can_continue": self.can_continue(),
            },
            "partial_text": partial_text,
            "task_id": task_id,
        })
    }
}

/// 单 turn 运行时预算状态机。
#[derive(Debug)]
pub struct AdaptiveBudget {
    limits: TurnBudgetLimits,
    step_cap: u32,
    tool_call_cap: u32,
    token_cap: u64,
    steps_used: u32,
    tool_calls_used: u32,
    tokens_used: u64,
    expansions: u32,
    progress_since_expansion: bool,
    idle_rounds: u32,
    warned: bool,
    last_progress_at: Instant,
    started_at: Instant,
    stopped: Option<BudgetBreach>,
}

impl AdaptiveBudget {
    pub fn new(limits: TurnBudgetLimits, now: Instant) -> Self {
        let step_cap = limits.max_steps;
        let tool_call_cap = if limits.max_tool_calls > 0 {
            limits.max_tool_calls
        } else if limits.max_steps > 0 {
            limits.max_steps.saturating_mul(2)
        } else {
            0
        };
        let token_cap = if limits.max_tokens > 0 {
            limits.max_tokens
        } else {
            0
        };
        Self {
            limits,
            step_cap,
            tool_call_cap,
            token_cap,
            steps_used: 0,
            tool_calls_used: 0,
            tokens_used: 0,
            expansions: 0,
            progress_since_expansion: false,
            idle_rounds: 0,
            warned: false,
            last_progress_at: now,
            started_at: now,
            stopped: None,
        }
    }

    pub fn tier(&self) -> BudgetTier {
        self.limits.tier
    }

    pub fn record_step(&mut self) {
        self.steps_used = self.steps_used.saturating_add(1);
    }

    /// 记录一批工具调用；`any_progress` = 本批是否至少有一条实质进展。
    pub fn record_tool_batch(&mut self, calls: u32, any_progress: bool, now: Instant) {
        self.tool_calls_used = self.tool_calls_used.saturating_add(calls);
        if any_progress {
            self.idle_rounds = 0;
            self.progress_since_expansion = true;
            self.last_progress_at = now;
        } else if calls > 0 {
            self.idle_rounds = self.idle_rounds.saturating_add(1);
        }
    }

    pub fn record_tokens(&mut self, tokens: u64) {
        self.tokens_used = self.tokens_used.saturating_add(tokens);
    }

    /// 显式进展信号（状态/计划推进、产生新文件等）。
    pub fn record_progress(&mut self, now: Instant) {
        self.progress_since_expansion = true;
        self.idle_rounds = 0;
        self.last_progress_at = now;
    }

    pub fn steps_used(&self) -> u32 {
        self.steps_used
    }

    pub fn tool_calls_used(&self) -> u32 {
        self.tool_calls_used
    }

    pub fn tokens_used(&self) -> u64 {
        self.tokens_used
    }

    pub fn limits(&self) -> &TurnBudgetLimits {
        &self.limits
    }

    /// 最近一次终止的结构化 breach（未终止时为 `None`）。
    pub fn last_breach(&self) -> Option<&BudgetBreach> {
        self.stopped.as_ref()
    }

    /// 前端可见的用量快照（`session.event.status` `kind=budget.update`）。
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": "budget.update",
            "tier": self.limits.tier.as_str(),
            "steps_used": self.steps_used,
            "steps_limit": self.step_cap,
            "tool_calls_used": self.tool_calls_used,
            "tool_calls_limit": self.tool_call_cap,
            "tokens_used": self.tokens_used,
            "tokens_limit": self.token_cap,
            "remaining_steps": self.step_cap.saturating_sub(self.steps_used),
            "remaining_tool_calls": self.tool_call_cap.saturating_sub(self.tool_calls_used),
            "remaining_tokens": self.token_cap.saturating_sub(self.tokens_used),
            "expansions": self.expansions,
            "max_expansions": self.limits.max_expansions,
            "idle_rounds": self.idle_rounds,
            "no_progress_secs": self.limits.no_progress_secs,
        })
    }

    /// 每轮开头评估：扩容 / 提示 / 终止 / 继续。
    pub fn decide(&mut self, now: Instant) -> BudgetDecision {
        if let Some(breach) = &self.stopped {
            return BudgetDecision::Stop {
                reason: breach.reason,
                detail: format_breach(breach, self),
                breach: breach.clone(),
            };
        }
        // 1) 病态停滞：连续 N 轮空转。
        if self.limits.max_idle_rounds > 0 && self.idle_rounds >= self.limits.max_idle_rounds {
            return self.stop(BudgetStopReason::IdleRounds, "连续多轮没有产生任何进展");
        }
        // 2) 病态停滞：连续 N 秒无进展（默认 5 分钟）。
        if self.limits.no_progress_secs > 0 {
            let idle = now.saturating_duration_since(self.last_progress_at);
            if idle >= Duration::from_secs(self.limits.no_progress_secs as u64) {
                return self.stop(
                    BudgetStopReason::NoProgressTimeout,
                    &format!(
                        "连续 {} 秒没有任何状态变化",
                        self.limits.no_progress_secs
                    ),
                );
            }
        }
        // 3) 绝对时长（默认关闭）。
        if self.limits.max_secs > 0 {
            let elapsed = now.saturating_duration_since(self.started_at);
            if elapsed >= Duration::from_secs(self.limits.max_secs as u64) {
                return self.stop(
                    BudgetStopReason::WallClock,
                    "绝对时长预算已耗尽",
                );
            }
        }
        // 4) 硬顶：任一维度达到当前上限。
        let over = self.over_cap();
        if let Some((reason, limit, used)) = over {
            if self.progress_since_expansion
                && self.expansions < self.limits.max_expansions
                && self.limits.max_expansions > 0
            {
                return self.expand();
            }
            if self.expansions > 0
                && self.expansions >= self.limits.max_expansions
                && self.progress_since_expansion
            {
                return self.stop(
                    BudgetStopReason::Capped,
                    "已达到基线 3 倍的弹性上限（本轮有进展，可继续执行）",
                );
            }
            return self.stop(reason, &format!("{reason:?} 达到上限（{used}/{limit}）"));
        }
        // 5) 软上限：有进展就扩容；无进展只给一次收口提示。
        if self.near_soft() {
            if self.progress_since_expansion
                && self.expansions < self.limits.max_expansions
                && self.limits.max_expansions > 0
            {
                return self.expand();
            }
            if !self.warned {
                self.warned = true;
                return BudgetDecision::Warn {
                    hint: self.wrap_up_hint(),
                };
            }
        }
        BudgetDecision::Continue
    }

    /// 病态循环立即终止入口（同一工具+同参 3 次 / 审批后重试）。
    pub fn stop_pathological(
        &mut self,
        reason: BudgetStopReason,
        detail: &str,
    ) -> BudgetDecision {
        self.stop(reason, detail)
    }

    fn stop(&mut self, reason: BudgetStopReason, detail: &str) -> BudgetDecision {
        let (limit, used) = match reason {
            BudgetStopReason::Steps => (self.step_cap as u64, self.steps_used as u64),
            BudgetStopReason::ToolCalls => {
                (self.tool_call_cap as u64, self.tool_calls_used as u64)
            }
            BudgetStopReason::Tokens => (self.token_cap, self.tokens_used),
            BudgetStopReason::WallClock => (
                self.limits.max_secs as u64,
                self.started_at.elapsed().as_secs(),
            ),
            _ => (self.step_cap as u64, self.steps_used as u64),
        };
        let breach = BudgetBreach {
            reason,
            limit,
            used,
            remaining: limit.saturating_sub(used),
            tier: self.limits.tier,
            expansions: self.expansions,
        };
        self.stopped = Some(breach.clone());
        BudgetDecision::Stop {
            reason,
            detail: detail.to_string(),
            breach,
        }
    }

    fn expand(&mut self) -> BudgetDecision {
        self.expansions = self.expansions.saturating_add(1);
        let base_steps = self.limits.max_steps.max(1);
        let base_calls = if self.limits.max_tool_calls > 0 {
            self.limits.max_tool_calls
        } else {
            base_steps.saturating_mul(2)
        };
        let base_tokens = if self.limits.max_tokens > 0 {
            self.limits.max_tokens
        } else {
            context_window_tokens() as u64
        };
        // 每次 +1 个基线，最多到基线 3 倍。
        self.step_cap = self.step_cap.saturating_add(base_steps);
        self.tool_call_cap = self.tool_call_cap.saturating_add(base_calls);
        self.token_cap = self.token_cap.saturating_add(base_tokens);
        self.progress_since_expansion = false;
        self.warned = false;
        BudgetDecision::Expanded {
            step_cap: self.step_cap,
            tool_call_cap: self.tool_call_cap,
            token_cap: self.token_cap,
            expansions: self.expansions,
        }
    }

    fn over_cap(&self) -> Option<(BudgetStopReason, u64, u64)> {
        if self.step_cap > 0 && self.steps_used >= self.step_cap {
            return Some((
                BudgetStopReason::Steps,
                self.step_cap as u64,
                self.steps_used as u64,
            ));
        }
        if self.tool_call_cap > 0 && self.tool_calls_used >= self.tool_call_cap {
            return Some((
                BudgetStopReason::ToolCalls,
                self.tool_call_cap as u64,
                self.tool_calls_used as u64,
            ));
        }
        if self.token_cap > 0 && self.tokens_used >= self.token_cap {
            return Some((
                BudgetStopReason::Tokens,
                self.token_cap,
                self.tokens_used,
            ));
        }
        None
    }

    fn near_soft(&self) -> bool {
        let ratio = self.limits.soft_ratio.clamp(0.3, 1.0);
        (self.step_cap > 0 && self.steps_used as f64 >= self.step_cap as f64 * ratio)
            || (self.tool_call_cap > 0
                && self.tool_calls_used as f64 >= self.tool_call_cap as f64 * ratio)
            || (self.token_cap > 0
                && self.tokens_used as f64 >= self.token_cap as f64 * ratio)
    }

    fn wrap_up_hint(&self) -> String {
        format!(
            "【回合预算提醒】本轮已接近当前额度（步数 {}/{step_cap}、工具调用 {}/{tool_call_cap}、\
             token {}/{token_cap}）。请优先收口：停止不必要的工具调用，基于已有证据给出结论；\
             确有未完成的关键步骤才继续，不要为了「多做几步」重复调用。",
            self.steps_used,
            self.tool_calls_used,
            self.tokens_used,
            step_cap = self.step_cap,
            tool_call_cap = self.tool_call_cap,
            token_cap = self.token_cap,
        )
    }
}

fn format_breach(breach: &BudgetBreach, budget: &AdaptiveBudget) -> String {
    let tier = match breach.tier {
        BudgetTier::Chat => "问答档",
        BudgetTier::Coding => "编码档",
        BudgetTier::LongRun => "长程档",
    };
    match breach.reason {
        BudgetStopReason::PathologicalRepeat => {
            "同一工具与完全相同参数连续调用 3 次，疑似死循环，已立即终止".to_string()
        }
        BudgetStopReason::ApprovalRetry => {
            "审批被拒绝/超时后仍重试同一命令，已立即终止".to_string()
        }
        BudgetStopReason::IdleRounds => {
            format!(
                "连续 {} 轮工具调用都没有产生进展（失败或空结果），已终止",
                budget.limits.max_idle_rounds
            )
        }
        BudgetStopReason::NoProgressTimeout => {
            format!(
                "连续 {} 秒没有任何状态变化，判定为停滞并终止",
                budget.limits.no_progress_secs
            )
        }
        BudgetStopReason::Capped => format!(
            "{tier}已用满弹性扩容上限（基线 {} 倍）：步数 {}/{}、工具调用 {}/{}、token {}/{}。\
             可点击「继续执行」再开一轮（上下文保留）。",
            budget.limits.max_expansions + 1,
            breach.used,
            breach.limit,
            budget.tool_calls_used,
            budget.tool_call_cap,
            budget.tokens_used,
            budget.token_cap,
        ),
        BudgetStopReason::Steps => format!(
            "{tier}步数预算耗尽（{}/{}），已终止本轮",
            breach.used, breach.limit
        ),
        BudgetStopReason::ToolCalls => format!(
            "{tier}工具调用预算耗尽（{}/{}），已终止本轮",
            breach.used, breach.limit
        ),
        BudgetStopReason::Tokens => format!(
            "{tier}token 预算耗尽（{}/{}），已终止本轮",
            breach.used, breach.limit
        ),
        BudgetStopReason::WallClock => format!(
            "本轮绝对时长预算（{} 秒）已耗尽，已终止本轮",
            breach.limit
        ),
    }
}

/// 当前生效的模型上下文窗口（A1-4 的 token 基线来源）。
///
/// 解析顺序（越具体越优先）：
/// 1. `MARGUERITE_CONTEXT_WINDOW_TOKENS`（显式覆盖，运维/测试用）；
/// 2. **当前会话**台账里的 `context_window`（控制台会话级覆盖，1M 窗口走这里）；
/// 3. `models.json` 里 active 档案的生效窗口（`ModelSelector::active_config`）；
/// 4. 引擎默认 64K（`CONTEXT_WINDOW_DEFAULT`）。
///
/// 为什么不再直接写死 64K：长上下文模型（128K / 1M）会被「60% × 64K」提前掐断，
/// 与「有进展就继续」的自适应口径冲突。token 上限 = 窗口 × 60%（比例可配）。
pub fn context_window_tokens() -> u32 {
    if let Some(value) = env_u32("MARGUERITE_CONTEXT_WINDOW_TOKENS").filter(|v| *v > 0) {
        return value;
    }
    // 会话级覆盖：`usage::SESSION` 在网关回合内已 scope，取不到会话就跳过。
    if let Some(session) = crate::usage::current_session() {
        let window = crate::context::session::context_window_of(&session);
        if window > 0 {
            return window.min(u32::MAX as u64) as u32;
        }
    }
    let path = crate::model::selector::models_path();
    // `models.json` 不存在时不能用种子默认档案冒充用户选择（同 `selector` 的判据）。
    if path.exists() {
        if let Ok(selector) = crate::model::selector::ModelSelector::load() {
            if let Some(config) = selector.active_config() {
                let window = config.context_window;
                if window > 0 {
                    return window;
                }
            }
        }
    }
    crate::context::session::ENGINE_DEFAULT_WINDOW as u32
}

/// 给定窗口的基准 token 上限（默认比例，不含 env 覆盖）。
///
/// 与 [`TurnBudgetLimits::for_tier`] 共用 `context::session::TURN_TOKEN_RATIO`，
/// 供「窗口未知时压缩触发点 < 回合 token 上限」的不变量对账（不复制第二份比例）。
pub fn token_cap_for_window(window: u64) -> u64 {
    (window as f64 * crate::context::session::TURN_TOKEN_RATIO) as u64
}

/// 从任意错误链中识别「预算耗尽」并返回稳定码。
pub fn budget_code_of(err: &anyhow::Error) -> Option<&'static str> {
    err.chain()
        .any(|cause| cause.to_string().contains("budget_exhausted"))
        .then_some("budget_exhausted")
}

/// 预算耗尽的用户可读文案（含类别与用量/上限）。
pub fn budget_message_of(err: &anyhow::Error) -> Option<String> {
    for cause in err.chain() {
        let text = cause.to_string();
        let marker = "budget_exhausted:";
        let Some(start) = text.find(marker) else {
            continue;
        };
        let body = text.get(start + marker.len()..)?.trim();
        let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
            continue;
        };
        let kind = value
            .get("budget")
            .and_then(|b| b.get("kind"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let label = match kind {
            "steps" => "步数",
            "tool_calls" => "工具调用次数",
            "tokens" => "token",
            "no_progress" => "停滞",
            "idle_rounds" => "空转",
            "capped" => "弹性额度",
            "pathological_repeat" => "病态重复",
            "approval_retry" => "审批后重试",
            _ => "回合",
        };
        let used = value
            .get("budget")
            .and_then(|b| b.get("used"))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let limit = value
            .get("budget")
            .and_then(|b| b.get("limit"))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        return Some(format!(
            "本轮{label}预算已耗尽（已用 {used} / 上限 {limit}），已终止本轮。"
        ));
    }
    None
}

/// 无模式上下文的入口（CLI / 单测）：Coding 档 + env 覆盖。
pub fn limits_from_env() -> TurnBudgetLimits {
    TurnBudgetLimits::for_tier(BudgetTier::Coding).with_env_overrides()
}

fn env_u32(key: &str) -> Option<u32> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
}

fn env_f64(key: &str) -> Option<f64> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

/// 同一工具 + 同参连续出现到该次数即判定病态（A1-4：3 次）。
pub const PATHOLOGICAL_REPEAT_LIMIT: usize = 3;

/// 从时序调用日志里找出连续同名同参的工具（达到 `limit`）。
pub fn detect_repeated_call(
    call_log: &[(String, String)],
    limit: usize,
) -> Option<(String, usize)> {
    if limit == 0 || call_log.len() < limit {
        return None;
    }
    if limit == 1 {
        return call_log.first().map(|call| (call.0.clone(), 1));
    }
    let mut run = 1usize;
    for idx in 1..call_log.len() {
        if call_log[idx] == call_log[idx - 1] {
            run += 1;
            if run >= limit {
                return Some((call_log[idx].0.clone(), run));
            }
        } else {
            run = 1;
        }
    }
    None
}

/// 审批被拒后重试同一命令的判定键。
pub fn call_signature(tool: &str, args: &str) -> String {
    format!("{tool}\u{1f}{args}")
}

/// 记录审批拒绝/超时/无通道的调用签名（供下一轮检查）。
pub fn is_approval_blocked(code: &str) -> bool {
    matches!(
        code,
        "APPROVAL_DENIED" | "APPROVAL_TIMEOUT" | "APPROVAL_UNAVAILABLE"
    )
}

/// 维护已拒绝签名的集合类型别名（便于调用方声明）。
pub type ApprovalBlockedSet = HashSet<String>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::ModeKind;

    fn limits_for(tier: BudgetTier) -> TurnBudgetLimits {
        TurnBudgetLimits {
            max_steps: tier.base_steps(),
            max_tool_calls: tier.base_steps() * 2,
            max_secs: 0,
            max_tokens: 100,
            no_progress_secs: 0,
            max_expansions: 2,
            soft_ratio: 0.8,
            max_idle_rounds: 0,
            tier,
        }
    }

    #[test]
    fn tier_baselines_are_20_80_200() {
        assert_eq!(BudgetTier::Chat.base_steps(), 20);
        assert_eq!(BudgetTier::Coding.base_steps(), 80);
        assert_eq!(BudgetTier::LongRun.base_steps(), 200);
    }

    #[test]
    fn tier_selection_uses_signals_and_middle_ground() {
        let chat = tier_for(ModeKind::Agent, "你好", true, false);
        assert_eq!(chat, BudgetTier::Chat);
        // 无工具 → 问答档
        assert_eq!(tier_for(ModeKind::Agent, "重构支付模块", false, true), BudgetTier::Chat);
        // 编码信号 → 长程/编码（拿不准取中间档）
        let coding = tier_for(ModeKind::Agent, "帮我改一下这个文件", true, false);
        assert!(matches!(coding, BudgetTier::Coding | BudgetTier::LongRun));
        // 绑定工作区时问答档抬到中间档
        assert_eq!(tier_for(ModeKind::Agent, "你好", true, true), BudgetTier::Coding);
        // Bloom + 非 Simple → 长程
        assert_eq!(
            tier_for(ModeKind::Bloom, "帮我改一下这个文件", true, false),
            BudgetTier::LongRun
        );
    }

    #[test]
    fn adaptive_expands_on_progress_up_to_three_times() {
        let limits = limits_for(BudgetTier::Chat); // 20 步 / 40 调用
        let mut budget = AdaptiveBudget::new(limits, Instant::now());
        // 16 步（80%）有进展 → 扩容到 40 步
        budget.steps_used = 16;
        budget.progress_since_expansion = true;
        let decision = budget.decide(Instant::now());
        match decision {
            BudgetDecision::Expanded { step_cap, expansions, .. } => {
                assert_eq!(step_cap, 40);
                assert_eq!(expansions, 1);
            }
            other => panic!("80% 有进展应扩容: {other:?}"),
        }
        // 第二次扩容到 60（3 倍）
        budget.steps_used = 32;
        budget.progress_since_expansion = true;
        match budget.decide(Instant::now()) {
            BudgetDecision::Expanded { step_cap, expansions, .. } => {
                assert_eq!(step_cap, 60);
                assert_eq!(expansions, 2);
            }
            other => panic!("应第二次扩容: {other:?}"),
        }
        // 第三次到顶：有进展也只给可继续的 Capped
        budget.steps_used = 60;
        budget.progress_since_expansion = true;
        match budget.decide(Instant::now()) {
            BudgetDecision::Stop { reason, .. } => {
                assert_eq!(reason, BudgetStopReason::Capped);
            }
            other => panic!("3 倍后应终止: {other:?}"),
        }
    }

    #[test]
    fn no_progress_does_not_expand() {
        let limits = limits_for(BudgetTier::Chat);
        let mut budget = AdaptiveBudget::new(limits, Instant::now());
        budget.steps_used = 16;
        // 无进展 → 只给提醒，不扩容
        match budget.decide(Instant::now()) {
            BudgetDecision::Warn { hint } => assert!(hint.contains("收口")),
            other => panic!("无进展应只提醒: {other:?}"),
        }
        // 到硬顶仍无进展 → 终止
        budget.steps_used = 20;
        match budget.decide(Instant::now()) {
            BudgetDecision::Stop { reason, .. } => {
                assert_eq!(reason, BudgetStopReason::Steps);
            }
            other => panic!("无进展到顶应终止: {other:?}"),
        }
    }

    #[test]
    fn no_progress_timeout_triggers_after_five_minutes() {
        let mut limits = limits_for(BudgetTier::Coding);
        limits.no_progress_secs = 300;
        let start = Instant::now();
        let mut budget = AdaptiveBudget::new(limits, start);
        // 刚开始不应触发
        assert_eq!(budget.decide(start), BudgetDecision::Continue);
        // 5 分钟后无进展 → 停滞终止
        match budget.decide(start + Duration::from_secs(301)) {
            BudgetDecision::Stop { reason, detail, .. } => {
                assert_eq!(reason, BudgetStopReason::NoProgressTimeout);
                assert!(detail.contains("300"), "{detail}");
            }
            other => panic!("应触发停滞检测: {other:?}"),
        }
    }

    #[test]
    fn idle_rounds_stop_after_three_empty_batches() {
        let mut limits = limits_for(BudgetTier::Coding);
        limits.max_idle_rounds = 3;
        let mut budget = AdaptiveBudget::new(limits, Instant::now());
        for _ in 0..2 {
            budget.record_tool_batch(1, false, Instant::now());
            assert_eq!(budget.decide(Instant::now()), BudgetDecision::Continue);
        }
        budget.record_tool_batch(1, false, Instant::now());
        match budget.decide(Instant::now()) {
            BudgetDecision::Stop { reason, .. } => {
                assert_eq!(reason, BudgetStopReason::IdleRounds);
            }
            other => panic!("连续 3 轮空转应终止: {other:?}"),
        }
    }

    #[test]
    fn pathological_repeat_detects_three_identical_calls() {
        let log = vec![
            ("shell_exec".to_string(), "rm -rf x".to_string()),
            ("shell_exec".to_string(), "rm -rf x".to_string()),
            ("shell_exec".to_string(), "rm -rf x".to_string()),
        ];
        let hit = detect_repeated_call(&log, PATHOLOGICAL_REPEAT_LIMIT).expect("应命中 3 次");
        assert_eq!(hit.0, "shell_exec");
        assert_eq!(hit.1, 3);
        let varied = vec![
            ("a".to_string(), "1".to_string()),
            ("a".to_string(), "2".to_string()),
            ("a".to_string(), "1".to_string()),
        ];
        assert!(detect_repeated_call(&varied, 3).is_none());
    }

    #[test]
    fn approval_retry_signatures_are_recognized() {
        assert!(is_approval_blocked("APPROVAL_DENIED"));
        assert!(is_approval_blocked("APPROVAL_TIMEOUT"));
        // 无审批通道重试同一调用只会得到同样结果，按"被挡"处理。
        assert!(is_approval_blocked("APPROVAL_UNAVAILABLE"));
        // 工作区边界是「规则禁止」，不是「等人」：不得进审批重试签名，
        // 否则「换审批通道再试」会被当成合法重试理由。
        assert!(!is_approval_blocked("WORKSPACE_BOUNDARY_DENIED"));
        assert!(!is_approval_blocked("EXECUTION_ERROR"));
        assert_eq!(call_signature("shell", "{}"), "shell\u{1f}{}");
    }

    #[test]
    fn wrapped_budget_error_keeps_structured_user_message() {
        let body = serde_json::json!({
            "status": "budget_exhausted",
            "budget": {"kind": "tokens", "used": 20, "limit": 10},
            "partial_text": "",
            "task_id": null,
        });
        let error = anyhow::anyhow!("budget_exhausted: {body}").context("outer tool loop");
        assert_eq!(budget_code_of(&error), Some("budget_exhausted"));
        let message = budget_message_of(&error).expect("wrapped budget message");
        assert!(message.contains("token"), "{message}");
        assert!(message.contains("20"), "{message}");
        assert!(message.contains("10"), "{message}");
    }

    #[test]
    fn disabled_limits_stay_disabled() {
        let limits = TurnBudgetLimits::default();
        assert!(limits.is_disabled());
        let mut budget = AdaptiveBudget::new(limits, Instant::now());
        budget.steps_used = 999;
        assert_eq!(budget.decide(Instant::now()), BudgetDecision::Continue);
    }
}
