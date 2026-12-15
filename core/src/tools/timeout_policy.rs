//! 工具调用超时策略：声明式预算 + 独立执行层 + 结构化错误。
//!
//! 借鉴 DSH `dsh-tool-call-timeout-policy`（2026-11 调研）的三条约定：
//!
//! 1. `timeoutMs` 写在**工具自己的定义**上，不在执行层硬编码；
//! 2. 强制执行住在独立的包装层（`tools/reliability` 的 `execute_with_policy`），
//!    未声明预算的工具原样放行；
//! 3. 超时是**协作式**的：只向工具发取消信号，等它停稳后才把结果替换成
//!    `TOOL_TIMEOUT`，绝不硬杀进程。
//!
//! 第 3 条是本模块最容易被误读的地方：`resolve` 只算 deadline，
//! 它**不保证**工具会在 deadline 处停下。忽略取消信号的工具会继续运行，
//! 调用方会一直等到它自己结束 —— 这是上游明确记录的限制，不是实现缺陷。
//!
//! 默认关闭：`MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY=1`。生产接线在
//! [`crate::tools::reliability`]（经 `mcp::registry::ToolRegistry` 执行段进入）。

/// 功能开关环境变量；默认关闭。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY";
/// 结构化错误码（模型与 UI 共用同一字符串）。
pub const TIMEOUT_CODE: &str = "TOOL_TIMEOUT";
/// 错误类型名（与上游一致）。
pub const TIMEOUT_NAME: &str = "ToolTimeoutError";

/// 全局策略。`max_ms = None` 表示不钳制（与上游「没有全局默认预算」一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimeoutPolicy {
    pub max_ms: Option<u64>,
}

/// 工具定义上的声明值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolTimeout {
    /// `None` = 该工具不设超时。
    pub declared_ms: Option<u64>,
}

/// 解析后的 deadline。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedDeadline {
    /// 实际生效的毫秒数。
    pub effective_ms: u64,
    /// 声明值被全局上限钳制。
    pub clamped: bool,
}

impl TimeoutPolicy {
    /// 解析某个声明的 deadline。`None` 表示该调用不受本策略保护。
    ///
    /// `declared_ms == 0` 与 `None` 同义：0 不是「立即超时」，而是「没配」——
    /// 把 0 当成即时超时会让一个配置笔误变成所有调用必失败。
    pub fn resolve(&self, declared: ToolTimeout) -> Option<ResolvedDeadline> {
        let declared_ms = declared.declared_ms.filter(|ms| *ms > 0)?;
        match self.max_ms {
            Some(max) if declared_ms > max => Some(ResolvedDeadline {
                effective_ms: max,
                clamped: true,
            }),
            _ => Some(ResolvedDeadline {
                effective_ms: declared_ms,
                clamped: false,
            }),
        }
    }
}

/// 模型可见的超时错误文案（与上游逐字对齐，便于对账）。
pub fn timeout_message(elapsed_ms: u64) -> String {
    format!("Error: tool call timed out after {elapsed_ms}ms")
}

/// 取消发生的时机，决定结构化错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancellationPoint {
    /// 已受理但还没进入工具主体。
    BeforeDispatch,
    /// 已进入工具主体。
    AfterDispatch,
}

impl CancellationPoint {
    pub const fn code(self) -> &'static str {
        match self {
            Self::BeforeDispatch => "ABORTED_BEFORE_DISPATCH",
            Self::AfterDispatch => "ABORTED",
        }
    }
}

/// 开关状态。默认关闭：只有显式设为 `1` / `true`（忽略大小写）才启用。
pub fn feature_enabled() -> bool {
    std::env::var(FEATURE_ENV)
        .map(|v| parse_flag(&v))
        .unwrap_or(false)
}

fn parse_flag(raw: &str) -> bool {
    matches!(raw.trim(), "1") || raw.trim().eq_ignore_ascii_case("true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undeclared_tool_is_untouched() {
        let policy = TimeoutPolicy {
            max_ms: Some(60_000),
        };
        assert_eq!(policy.resolve(ToolTimeout::default()), None);
    }

    #[test]
    fn zero_is_treated_as_unset() {
        let policy = TimeoutPolicy {
            max_ms: Some(60_000),
        };
        assert_eq!(
            policy.resolve(ToolTimeout {
                declared_ms: Some(0)
            }),
            None
        );
    }

    #[test]
    fn declared_budget_is_preserved() {
        let policy = TimeoutPolicy { max_ms: None };
        let resolved = policy
            .resolve(ToolTimeout {
                declared_ms: Some(30_000),
            })
            .expect("声明了预算就应有 deadline");
        assert_eq!(resolved.effective_ms, 30_000);
        assert!(!resolved.clamped);
    }

    #[test]
    fn global_cap_clamps_and_marks_it() {
        let policy = TimeoutPolicy {
            max_ms: Some(600_000),
        };
        let resolved = policy
            .resolve(ToolTimeout {
                declared_ms: Some(900_000),
            })
            .expect("超上限仍应返回 deadline");
        assert_eq!(resolved.effective_ms, 600_000);
        assert!(resolved.clamped, "钳制必须可见，不能静默改值");

        let under = policy
            .resolve(ToolTimeout {
                declared_ms: Some(599_999),
            })
            .unwrap();
        assert!(!under.clamped);
    }

    #[test]
    fn timeout_message_is_stable() {
        assert_eq!(
            timeout_message(30_000),
            "Error: tool call timed out after 30000ms"
        );
    }

    #[test]
    fn cancellation_codes_are_distinct() {
        assert_eq!(
            CancellationPoint::BeforeDispatch.code(),
            "ABORTED_BEFORE_DISPATCH"
        );
        assert_eq!(CancellationPoint::AfterDispatch.code(), "ABORTED");
        assert_ne!(
            CancellationPoint::BeforeDispatch.code(),
            CancellationPoint::AfterDispatch.code()
        );
    }

    #[test]
    fn feature_flag_is_off_by_default() {
        assert!(!parse_flag("0"));
        assert!(!parse_flag(""));
        assert!(!parse_flag("off"));
        assert!(parse_flag("1"));
        assert!(parse_flag("true"));
        assert!(parse_flag(" True "));
    }
}
