//! 按需扩张上下文窗口：默认 auto，不为每轮预留最大窗口。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

pub const DEFAULT_AUTO_EXPAND_RATIO: f64 = 0.60;

#[derive(Debug, Clone, PartialEq)]
pub struct AutoExpandInput {
    pub default_window: u32,
    pub max_window: u32,
    pub estimated_tokens: u64,
    pub threshold_ratio: f64,
    pub output_reserve_tokens: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpandTrigger {
    Threshold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenBasis {
    LocalEstimate,
    ProviderUsage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoExpandDecision {
    pub activated: bool,
    pub effective_window: u32,
    pub default_window: u32,
    pub max_window: u32,
    pub estimated_tokens: u64,
    pub threshold_ratio: f64,
    pub threshold_tokens: u64,
    pub output_reserve_tokens: u64,
    pub trigger: Option<ExpandTrigger>,
    pub token_basis: TokenBasis,
    pub local_estimated_tokens: u64,
    pub provider_tokens: Option<u64>,
    pub calibration_delta_tokens: Option<i64>,
    /// 实际用于阈值判断的 token 数（原始估算 × 保守系数；provider 用量时为真实值）。
    pub judged_tokens: u64,
    /// 本次判断使用的保守系数；1.0 表示原始估算、未加系数。
    pub estimate_multiplier: f64,
    /// 保守系数的官方证据来源；`None` 表示没有加系数。
    pub estimate_multiplier_evidence: Option<String>,
    /// 本次判断是否用了保守估算（`true` = 保守，`false` = 原始估算 / 真实用量）。
    pub conservative_estimate: bool,
    pub started_at_ms: u64,
}

/// **有官方证据**「同文本 token 更多」的家族保守系数。
///
/// 目前唯一有官方代际说明的是 Anthropic：官方文档称新一代 tokenizer 对同一段文本
/// 通常产生约多 30% 的 tokens。这里取 `1.3`，**只用于把 1M 激活判断向「更早判超窗」**
/// 的方向偏置，避免把实际已超窗判成「还没到」；它不是精确 tokenizer 比例。
///
/// 只按**模型家族**判定（模型名含 `claude`），不按 provider 协议判定：
/// Anthropic 兼容端点（`custom_anthropic` 等）同样可能服务 Kimi 等非 Claude 模型，
/// 按 provider 加系数就是跨家族类推。
///
/// 没有官方证据的家族返回 `None`，调用方必须保持原始估算，不得自行补系数。
pub fn conservative_estimate_factor(model: &str) -> Option<(f64, &'static str)> {
    let normalized = model.trim().to_ascii_lowercase();
    let is_claude = normalized == "claude"
        || normalized.starts_with("claude-")
        || normalized.starts_with("claude_")
        || normalized.starts_with("claude/")
        || normalized.contains("/claude-")
        || normalized.contains("/claude_");
    if is_claude {
        Some((
            1.3,
            "Anthropic 官方代际说明：新一代 tokenizer 对同文本约多 30% tokens",
        ))
    } else {
        None
    }
}

pub fn decide(input: AutoExpandInput) -> AutoExpandDecision {
    decide_with_factor(input, 1.0, None)
}

/// 带保守系数的判断入口。
///
/// `factor` 只接受有限且 > 1 的值；`NaN` / 无穷 / < 1 一律退回 `1.0`，
/// 避免把判断「乐观化」（系数 < 1 会漏判超窗）。`evidence` 只在真正加系数时保留。
pub fn decide_with_factor(
    input: AutoExpandInput,
    factor: f64,
    evidence: Option<String>,
) -> AutoExpandDecision {
    let ratio = if input.threshold_ratio.is_finite()
        && input.threshold_ratio > 0.0
        && input.threshold_ratio <= 1.0
    {
        input.threshold_ratio
    } else {
        DEFAULT_AUTO_EXPAND_RATIO
    };
    let threshold_tokens = (input.max_window as f64 * ratio).floor() as u64;
    let supported = input.max_window > input.default_window && input.max_window > 0;
    let multiplier = if factor.is_finite() && factor > 1.0 {
        factor
    } else {
        1.0
    };
    let conservative = multiplier > 1.0;
    // `f64 -> u64` 的 `as` 转换在 Rust 中是饱和转换，不会因超大估算回绕。
    let judged_tokens = ((input.estimated_tokens as f64) * multiplier).ceil() as u64;
    let activated = supported && judged_tokens >= threshold_tokens;
    AutoExpandDecision {
        activated,
        effective_window: if activated {
            input.max_window
        } else {
            input.default_window
        },
        default_window: input.default_window,
        max_window: input.max_window,
        estimated_tokens: input.estimated_tokens,
        threshold_ratio: ratio,
        threshold_tokens,
        output_reserve_tokens: input.output_reserve_tokens,
        trigger: activated.then_some(ExpandTrigger::Threshold),
        token_basis: TokenBasis::LocalEstimate,
        local_estimated_tokens: input.estimated_tokens,
        provider_tokens: None,
        calibration_delta_tokens: None,
        judged_tokens,
        estimate_multiplier: multiplier,
        estimate_multiplier_evidence: if conservative { evidence } else { None },
        conservative_estimate: conservative,
        started_at_ms: 0,
    }
}

impl AutoExpandDecision {
    pub fn calibrate(self, provider_tokens: u64) -> Self {
        let mut calibrated = decide(AutoExpandInput {
            default_window: self.default_window,
            max_window: self.max_window,
            estimated_tokens: provider_tokens,
            threshold_ratio: self.threshold_ratio,
            output_reserve_tokens: self.output_reserve_tokens,
        });
        calibrated.token_basis = TokenBasis::ProviderUsage;
        calibrated.local_estimated_tokens = self.local_estimated_tokens;
        calibrated.provider_tokens = Some(provider_tokens);
        calibrated.calibration_delta_tokens =
            Some(provider_tokens as i64 - self.local_estimated_tokens as i64);
        calibrated.started_at_ms = self.started_at_ms;
        calibrated
    }
}

fn decisions() -> &'static Mutex<HashMap<String, AutoExpandDecision>> {
    static DECISIONS: OnceLock<Mutex<HashMap<String, AutoExpandDecision>>> = OnceLock::new();
    DECISIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn begin_turn(session: &str, mut decision: AutoExpandDecision) {
    decision.started_at_ms = crate::cache::now_ms();
    decisions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(session.to_string(), decision);
}

pub fn current_decision(session: &str) -> Option<AutoExpandDecision> {
    decisions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(session)
        .cloned()
}

pub fn is_expanded(session: &str) -> bool {
    current_decision(session).is_some_and(|decision| decision.activated)
}
