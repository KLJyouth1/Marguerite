//! 压缩阈值解析：把「窗口 / 输出预留 / 余量」折算成可执行的触发点与保留预算。
//!
//! 借鉴 DSH `dsh-compaction-basic` 的默认口径（2026-11 调研）：
//! 触发点 `floor(min(W × thresholdRatio, W − O − headroomTokens))`，
//! 近期逐字保留预算为 `(W − O) × retainRatio`（或显式绝对值）。
//! 它解决的问题是「阈值写死成一个百分比」：窗口小、输出预留大时，
//! 百分比阈值会先把上下文挤到溢出，而不是先压缩。
//!
//! # 边界（诚实标注）
//!
//! - 本模块只做**纯计算**，不决定压缩算法，也不发模型请求。
//! - DSH 的默认余量是 65,536 tokens；小窗口（如 32K）会因此直接判
//!   `HeadroomExhausted` —— 这不是缺陷，是「小窗口必须显式降余量」的硬约束。
//! - **尚未接线**：本模块只有纯计算与单测，运行时没有调用点，因此**不提供开关**
//!   （不存在「设了环境变量就会改变行为」的假承诺）。接入压缩链路时再补开关与门禁。

use serde::{Deserialize, Serialize};

/// 与 DSH `dsh-compaction-basic` 同值的默认触发比例。
pub const DEFAULT_THRESHOLD_RATIO: f64 = 0.8;
/// 与 DSH 同值的默认额外余量（tokens）。
pub const DEFAULT_HEADROOM_TOKENS: u64 = 65_536;
/// 与 DSH 同值的默认逐字保留比例。
pub const DEFAULT_RETAIN_RATIO: f64 = 0.16;

/// 逐字保留预算的两种写法（互斥）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum RetainBudget {
    /// 占 `W − O` 的比例，(0, 1]。
    Ratio(f64),
    /// 绝对 token 数。
    Tokens(u64),
}

impl Default for RetainBudget {
    fn default() -> Self {
        Self::Ratio(DEFAULT_RETAIN_RATIO)
    }
}

/// 压缩策略（可配置部分）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CompactionPolicy {
    /// 窗口比例，必须在 (0, 1]。
    pub threshold_ratio: f64,
    /// 输出预留之外的额外余量。
    pub headroom_tokens: u64,
    /// 近期逐字保留预算。
    pub retain: RetainBudget,
    /// 是否允许自动压缩（false = 只允许手动）。
    pub auto: bool,
}

impl Default for CompactionPolicy {
    fn default() -> Self {
        Self {
            threshold_ratio: DEFAULT_THRESHOLD_RATIO,
            headroom_tokens: DEFAULT_HEADROOM_TOKENS,
            retain: RetainBudget::default(),
            auto: true,
        }
    }
}

/// 解析后的可执行参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedCompaction {
    /// 压力（已用 token）达到该值即触发压缩（含下界）。
    pub trigger_tokens: u64,
    /// 压缩后逐字保留的近期预算。
    pub retain_tokens: u64,
}

/// 配置或窗口不合法时的拒绝原因。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompactionPolicyError {
    #[error("窗口为 0，无法解析压缩阈值")]
    ZeroWindow,
    #[error("threshold_ratio 必须在 (0, 1] 内，实际 {value}")]
    InvalidThresholdRatio { value: String },
    #[error("retain_ratio 必须在 (0, 1] 内，实际 {value}")]
    InvalidRetainRatio { value: String },
    #[error(
        "窗口 {window} 不足以容纳输出预留 {output_reserve} 与余量 {headroom}（W − O − B ≤ 0）"
    )]
    HeadroomExhausted {
        window: u64,
        output_reserve: u64,
        headroom: u64,
    },
    #[error("保留预算 {retain} 必须小于触发点 {trigger}")]
    RetainNotBelowTrigger { retain: u64, trigger: u64 },
}

impl CompactionPolicy {
    /// 解析触发点与保留预算。
    ///
    /// `window_tokens` 是模型上下文窗口；`output_reserve_tokens` 是对本次请求
    /// 预留的输出上限。两者都来自**已路由的**模型，不允许猜测。
    pub fn resolve(
        &self,
        window_tokens: u64,
        output_reserve_tokens: u64,
    ) -> Result<ResolvedCompaction, CompactionPolicyError> {
        if window_tokens == 0 {
            return Err(CompactionPolicyError::ZeroWindow);
        }
        if !valid_ratio(self.threshold_ratio) {
            return Err(CompactionPolicyError::InvalidThresholdRatio {
                value: format!("{}", self.threshold_ratio),
            });
        }
        if let RetainBudget::Ratio(r) = self.retain {
            if !valid_ratio(r) {
                return Err(CompactionPolicyError::InvalidRetainRatio {
                    value: format!("{r}"),
                });
            }
        }

        let Some(available) = window_tokens
            .checked_sub(output_reserve_tokens)
            .and_then(|v| v.checked_sub(self.headroom_tokens))
        else {
            return Err(CompactionPolicyError::HeadroomExhausted {
                window: window_tokens,
                output_reserve: output_reserve_tokens,
                headroom: self.headroom_tokens,
            });
        };

        let by_ratio = floor_tokens(window_tokens, self.threshold_ratio);
        let trigger_tokens = by_ratio.min(available);
        let retain_tokens = match self.retain {
            RetainBudget::Ratio(r) => floor_tokens(window_tokens - output_reserve_tokens, r),
            RetainBudget::Tokens(t) => t,
        };
        if retain_tokens >= trigger_tokens {
            return Err(CompactionPolicyError::RetainNotBelowTrigger {
                retain: retain_tokens,
                trigger: trigger_tokens,
            });
        }
        Ok(ResolvedCompaction {
            trigger_tokens,
            retain_tokens,
        })
    }

    /// 压力是否达到触发点。边界含下界（与 `context::pressure` 的档位口径一致）。
    pub fn should_compact(&self, resolved: ResolvedCompaction, pressure_tokens: u64) -> bool {
        self.auto && pressure_tokens >= resolved.trigger_tokens
    }
}

fn valid_ratio(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= 1.0
}

/// `floor(tokens × ratio)`，并钳制到 u64（窗口是安全整数，不会溢出）。
fn floor_tokens(tokens: u64, ratio: f64) -> u64 {
    let scaled = (tokens as f64 * ratio).floor();
    if scaled <= 0.0 {
        0
    } else if scaled >= u64::MAX as f64 {
        u64::MAX
    } else {
        scaled as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: u64, expected: u64) {
        assert_eq!(actual, expected);
    }

    #[test]
    fn default_policy_matches_upstream_formula() {
        // W=200k, O=8k, B=65536 → min(160000, 126272) = 126272
        // retain = floor((200000-8192) * 0.16) = 30689
        let resolved = CompactionPolicy::default()
            .resolve(200_000, 8_192)
            .expect("合法窗口应解析成功");
        assert_close(resolved.trigger_tokens, 126_272);
        assert_close(resolved.retain_tokens, 30_689);
    }

    #[test]
    fn ratio_is_capped_by_headroom() {
        // 大窗口时余量不是瓶颈：W=1M → min(800000, 926464) = 800000
        let resolved = CompactionPolicy::default()
            .resolve(1_000_000, 16_384)
            .expect("大窗口应解析成功");
        assert_eq!(resolved.trigger_tokens, 800_000);
    }

    #[test]
    fn small_window_requires_explicit_lower_headroom() {
        // 32K 窗口 + 默认 65,536 余量必然失败：这是上游的诚实边界
        let err = CompactionPolicy::default()
            .resolve(32_000, 4_096)
            .expect_err("小窗口应拒绝默认余量");
        assert!(matches!(
            err,
            CompactionPolicyError::HeadroomExhausted { .. }
        ));

        let policy = CompactionPolicy {
            headroom_tokens: 8_192,
            ..CompactionPolicy::default()
        };
        let resolved = policy.resolve(32_000, 4_096).expect("降余量后可解析");
        // min(25600, 32000-4096-8192=19712) = 19712
        assert_eq!(resolved.trigger_tokens, 19_712);
    }

    #[test]
    fn invalid_ratios_are_rejected() {
        for ratio in [0.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            let policy = CompactionPolicy {
                threshold_ratio: ratio,
                ..CompactionPolicy::default()
            };
            let err = policy.resolve(200_000, 8_192).expect_err("非法比例应拒绝");
            assert!(matches!(
                err,
                CompactionPolicyError::InvalidThresholdRatio { .. }
            ));
        }
    }

    #[test]
    fn retain_must_be_below_trigger() {
        let policy = CompactionPolicy {
            threshold_ratio: 0.5,
            headroom_tokens: 0,
            retain: RetainBudget::Tokens(120_000),
            auto: true,
        };
        // trigger = min(100000, 200000) = 100000；retain=120000 ≥ trigger
        let err = policy
            .resolve(200_000, 0)
            .expect_err("保留预算不得吞掉触发点");
        assert!(matches!(
            err,
            CompactionPolicyError::RetainNotBelowTrigger { .. }
        ));
    }

    #[test]
    fn zero_window_is_rejected() {
        let err = CompactionPolicy::default()
            .resolve(0, 0)
            .expect_err("零窗口无意义");
        assert_eq!(err, CompactionPolicyError::ZeroWindow);
    }

    #[test]
    fn should_compact_is_inclusive_and_respects_auto() {
        let policy = CompactionPolicy::default();
        let resolved = policy.resolve(200_000, 8_192).unwrap();
        assert!(!policy.should_compact(resolved, resolved.trigger_tokens - 1));
        assert!(policy.should_compact(resolved, resolved.trigger_tokens));

        let manual = CompactionPolicy {
            auto: false,
            ..CompactionPolicy::default()
        };
        assert!(!manual.should_compact(resolved, resolved.trigger_tokens + 1));
    }
}
