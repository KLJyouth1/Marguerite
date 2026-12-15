//! 动态超时解析器：把散在多处的超时来源收敛成**一条有明确优先级的链**。
//!
//! # 要解决的问题
//!
//! 超时预算此前由四段互不知情的代码分别决定：
//!
//! 1. 模型在参数里写的 `timeout_sec`（`tool_cycle::ToolCall::new`）；
//! 2. 工具名静态表（[`crate::agent::tool_cycle::default_timeout_for`]）；
//! 3. `shell_exec` / `computer_use` 的长任务特征推断；
//! 4. [`crate::agent::timeout_learning`] 的耗时观测。
//!
//! 它们之间**没有优先级声明**：新增一个来源时，调用方只能靠「谁先返回用谁」的
//! 隐式顺序，运维也没有任何现场覆盖手段（改预算必须改代码或等模型自觉写参数）。
//!
//! 本模块把这条链显式化，并给每一层一个可上报的来源标签（[`TimeoutSource`]），
//! 让「这次为什么是 900s」在日志与排障里一眼可读。
//!
//! # 优先级（从高到低）
//!
//! | 层 | 来源 | 语义 |
//! |---|---|---|
//! | ① | [`TimeoutSource::ModelDeclared`] | 模型显式 `timeout_sec` + 收尾余量 |
//! | ② | [`TimeoutSource::Env`] | 环境变量现场覆盖（运维不改代码就能止血） |
//! | ③ | [`TimeoutSource::Config`] | 系统配置里的持久偏好 |
//! | ④ | [`TimeoutSource::BackendTier`] | 终端 / computer_use / MCP 的后端档下限 |
//! | ⑤ | [`TimeoutSource::Learned`] | 真实耗时观测（只增不减） |
//! | ⑥ | [`TimeoutSource::StaticDefault`] | 工具名静态默认表 |
//!
//! ①–③ 是**绝对覆盖**：命中即采用该值，不再叠加下面的层。
//! ④–⑥ 是**只增不减的预算下限**：逐层取 `max`，因此观测永远不会把预算改小
//! （见 [`crate::agent::timeout_learning`] 的模块头红线）。
//!
//! # 诚实边界
//!
//! - 全程受 [`crate::agent::budget_policy::MAX_STEP_SECS`] 钳制；被钳制时
//!   [`ResolvedTimeout::clamped`] 为真，调用方必须把它如实报出去，不得静默改值。
//! - ③ 的配置段接线尚未落地：[`TimeoutOverrides::config_secs`] 是为它预留的入参，
//!   当前调用方传 `None`。**不要**因为字段存在就宣称「配置层已生效」。
//! - ⑤ 依赖进程内观测，进程重启后回落（见该模块的持久化状态）。

use std::collections::HashMap;
use std::time::Duration;

/// 预算最终来自哪一层（排障与埋点用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutSource {
    /// 模型在参数里显式写了 `timeout_sec`。
    ModelDeclared,
    /// 环境变量覆盖。
    Env,
    /// 系统配置覆盖。
    Config,
    /// 终端 / computer_use / MCP 的后端档下限。
    BackendTier,
    /// 真实耗时观测（只增不减）。
    Learned,
    /// 工具名静态默认表。
    StaticDefault,
    /// 调用方在构造后用 `ToolCall::with_timeout` 硬覆盖（外层兜底不加余量）。
    CallerOverride,
}

impl TimeoutSource {
    /// 稳定标签（写日志 / 写埋点用；不要随意改字符串）。
    pub const fn label(self) -> &'static str {
        match self {
            Self::ModelDeclared => "model",
            Self::Env => "env",
            Self::Config => "config",
            Self::BackendTier => "backend-tier",
            Self::Learned => "learned",
            Self::StaticDefault => "static-default",
            Self::CallerOverride => "caller",
        }
    }
}

/// 后端档：决定「不低于多少」的预算下限。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendTier {
    /// 普通工具：不下调也不上调。
    #[default]
    Default,
    /// 终端命令：按长任务特征放宽。
    Terminal,
    /// 屏幕/窗口操控：含 UI 等待与导出批处理。
    ComputerUse,
    /// MCP：跨进程 / 跨网络，含握手与工具列举。
    Mcp,
}

/// 解析结果：预算 + 来源 + 是否被硬上限钳制。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedTimeout {
    pub timeout: Duration,
    pub source: TimeoutSource,
    /// 预算被 `MAX_STEP_SECS` 钳制。必须如实上报，不得静默改值。
    pub clamped: bool,
}

/// ①–③ 三层覆盖入参。`None` = 该层未配置。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimeoutOverrides {
    /// 环境变量覆盖（秒）。
    pub env_secs: Option<u64>,
    /// 系统配置覆盖（秒）。
    pub config_secs: Option<u64>,
}

/// 全局覆盖环境变量：作用于所有工具。
pub const ENV_GLOBAL: &str = "MARGUERITE_TOOL_TIMEOUT_SECS";
/// 单工具覆盖环境变量的前缀；实际变量名为 `{前缀}{工具名大写，非字母数字换 _}`。
pub const ENV_TOOL_PREFIX: &str = "MARGUERITE_TOOL_TIMEOUT_SECS_";

impl TimeoutOverrides {
    /// 按工具名读环境变量：先看单工具变量，再看全局变量。
    ///
    /// 单工具优先于全局：现场止血通常只针对一个失控的工具，不该顺手改掉全部预算。
    pub fn from_env(tool: &str) -> Self {
        let per_tool = format!("{ENV_TOOL_PREFIX}{}", env_suffix_for(tool));
        Self {
            env_secs: read_env_secs(&per_tool).or_else(|| read_env_secs(ENV_GLOBAL)),
            config_secs: None,
        }
    }

    /// 显式指定配置层（③）的接线入口；当前生产调用方尚未接入。
    pub fn with_config(mut self, secs: Option<u64>) -> Self {
        self.config_secs = secs;
        self
    }
}

/// 工具名 → 环境变量后缀：非 ASCII 字母数字一律换成 `_`，避免生成非法变量名。
fn env_suffix_for(tool: &str) -> String {
    tool.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// 读一个「秒数」环境变量；`0` / 负数 / 非数字一律视为未配置（不是「立即超时」）。
///
/// 把 `0` 当成未配置是有意的：一次配置笔误不该让所有工具调用必失败。
fn read_env_secs(name: &str) -> Option<u64> {
    let raw = std::env::var(name).ok()?;
    match raw.trim().parse::<u64>() {
        Ok(secs) if secs > 0 => Some(secs),
        _ => {
            tracing::warn!(
                env = name,
                value = %raw,
                "工具超时环境变量非法（需为正整数秒），按未配置处理"
            );
            None
        }
    }
}

/// 按优先级解析一次工具调用的超时预算。
///
/// `tool` / `args` 与 [`crate::agent::tool_cycle::ToolCall`] 的字段同义；
/// `backend` 由调用方按工具所属后端给出。
pub fn resolve(
    tool: &str,
    args: &HashMap<String, String>,
    backend: BackendTier,
    overrides: &TimeoutOverrides,
) -> ResolvedTimeout {
    let ceiling = Duration::from_secs(crate::agent::budget_policy::MAX_STEP_SECS);

    // ① 模型显式声明：最高优先级，外加收尾余量。
    if let Some(declared) = crate::agent::tool_cycle::model_declared_timeout(args) {
        return finish(declared, TimeoutSource::ModelDeclared, ceiling);
    }

    // ② 环境变量：运维现场覆盖。
    if let Some(secs) = overrides.env_secs.filter(|secs| *secs > 0) {
        return finish(Duration::from_secs(secs), TimeoutSource::Env, ceiling);
    }

    // ③ 系统配置：持久偏好。
    if let Some(secs) = overrides.config_secs.filter(|secs| *secs > 0) {
        return finish(Duration::from_secs(secs), TimeoutSource::Config, ceiling);
    }

    // ④–⑥ 逐层取 max（只增不减），因此低层永远不会把高层已经放宽的预算改小。
    let mut budget = crate::agent::tool_cycle::default_timeout_for(tool);
    let mut source = TimeoutSource::StaticDefault;

    if let Some(tier) = crate::agent::tool_cycle::backend_tier_timeout(tool, args, backend) {
        if tier > budget {
            budget = tier;
            source = TimeoutSource::BackendTier;
        }
    }

    let key = crate::agent::timeout_learning::observation_key(tool, args);
    if let Some(learned) = crate::agent::timeout_learning::global().suggest(&key, budget, ceiling) {
        budget = learned;
        source = TimeoutSource::Learned;
    }

    finish(budget, source, ceiling)
}

/// 用同一条优先级链解析一个**已有静态默认**的预算。
///
/// 供非「工具调用」的超时复用同一条链（HTTP 控制面、`tools/list`、重连退避等）：
/// env > 配置 > 静态默认，并统一钳制到 `MAX_STEP_SECS`。
///
/// 故意**不**引入「后端档 / 观测」两层：那两层只对工具调用有意义，
/// 把它们套到控制面超时上只会让排障变难。
pub fn resolve_with_static_default(
    static_default: Duration,
    overrides: &TimeoutOverrides,
) -> ResolvedTimeout {
    let ceiling = Duration::from_secs(crate::agent::budget_policy::MAX_STEP_SECS);
    if let Some(secs) = overrides.env_secs.filter(|secs| *secs > 0) {
        return finish(Duration::from_secs(secs), TimeoutSource::Env, ceiling);
    }
    if let Some(secs) = overrides.config_secs.filter(|secs| *secs > 0) {
        return finish(Duration::from_secs(secs), TimeoutSource::Config, ceiling);
    }
    finish(static_default, TimeoutSource::StaticDefault, ceiling)
}

/// 统一钳制到硬上限，并把「被钳制」如实带回。
fn finish(timeout: Duration, source: TimeoutSource, ceiling: Duration) -> ResolvedTimeout {
    if timeout > ceiling {
        ResolvedTimeout {
            timeout: ceiling,
            source,
            clamped: true,
        }
    } else {
        ResolvedTimeout {
            timeout,
            source,
            clamped: false,
        }
    }
}

// ── 网关响应写超时（审计 R2）─────────────────────────────────────────────
//
// 写超时原先是 `gateway/server.rs` 里的硬编码常量。把它挪到本模块，是为了让
// 「超时预算只有一处真源」成立：网关不再自带超时策略，改策略只需改这里。
//
// 故意**不**走上面的优先级链：写超时不针对某个工具，也没有耗时观测可言，
// 套上 ④–⑥ 只会把「这一帧为什么被断」变得无法归因。

/// 写超时基线（秒）：小帧（心跳、tick、错误帧）沿用 10s，与收拢前行为一致。
pub const SEND_TIMEOUT_BASE_SECS: u64 = 10;

/// 写超时的体积宽限（秒 / MiB）。
///
/// 审计 R2：把写超时写成固定 10s，等于把「大响应 + 慢链路」直接翻译成断连。
/// 小帧不动（不改变心跳/tick 的失败语义），只给大帧按体积放宽窗口。
pub const SEND_TIMEOUT_PER_MIB_SECS: u64 = 2;

/// 写超时上界（秒）：无论响应多大，都不让单条连接把事件循环挂到不可恢复。
pub const SEND_TIMEOUT_MAX_SECS: u64 = 60;

const BYTES_PER_MIB: usize = 1024 * 1024;

/// 按响应体量算写超时：`基线 + 每 MiB 宽限`，再钳到上界。
pub fn send_timeout_for(bytes: usize) -> Duration {
    let mib = u32::try_from(bytes / BYTES_PER_MIB).unwrap_or(u32::MAX);
    Duration::from_secs(SEND_TIMEOUT_BASE_SECS)
        .saturating_add(Duration::from_secs(SEND_TIMEOUT_PER_MIB_SECS).saturating_mul(mib))
        .min(Duration::from_secs(SEND_TIMEOUT_MAX_SECS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn ceiling() -> Duration {
        Duration::from_secs(crate::agent::budget_policy::MAX_STEP_SECS)
    }

    #[test]
    fn static_default_wins_when_nothing_else_applies() {
        let resolved = resolve(
            "media",
            &HashMap::new(),
            BackendTier::Default,
            &TimeoutOverrides::default(),
        );
        assert_eq!(resolved.source, TimeoutSource::StaticDefault);
        assert_eq!(
            resolved.timeout,
            crate::agent::tool_cycle::default_timeout_for("media")
        );
        assert!(!resolved.clamped);
    }

    #[test]
    fn model_declared_beats_env_and_config() {
        let resolved = resolve(
            "shell_exec",
            &args(&[("timeout_sec", "120")]),
            BackendTier::Terminal,
            &TimeoutOverrides {
                env_secs: Some(5),
                config_secs: Some(7),
            },
        );
        assert_eq!(resolved.source, TimeoutSource::ModelDeclared);
        // 模型值 + 收尾余量，且不超过硬上限
        assert!(resolved.timeout > Duration::from_secs(120));
        assert!(resolved.timeout <= ceiling());
    }

    #[test]
    fn env_beats_config() {
        let resolved = resolve(
            "media",
            &HashMap::new(),
            BackendTier::Default,
            &TimeoutOverrides {
                env_secs: Some(45),
                config_secs: Some(7),
            },
        );
        assert_eq!(resolved.source, TimeoutSource::Env);
        assert_eq!(resolved.timeout, Duration::from_secs(45));
    }

    #[test]
    fn config_beats_backend_tier() {
        let resolved = resolve(
            "shell_exec",
            &args(&[("command", "cargo build")]),
            BackendTier::Terminal,
            &TimeoutOverrides {
                env_secs: None,
                config_secs: Some(7),
            },
        );
        assert_eq!(resolved.source, TimeoutSource::Config);
        assert_eq!(resolved.timeout, Duration::from_secs(7));
    }

    #[test]
    fn backend_tier_raises_but_never_lowers() {
        let raised = resolve(
            "shell_exec",
            &args(&[("command", "cargo build --release")]),
            BackendTier::Terminal,
            &TimeoutOverrides::default(),
        );
        assert_eq!(raised.source, TimeoutSource::BackendTier);
        assert!(raised.timeout >= Duration::from_secs(900));

        // 默认档不得把已经很高的静态默认改小
        let untouched = resolve(
            "blender",
            &HashMap::new(),
            BackendTier::Default,
            &TimeoutOverrides::default(),
        );
        assert_eq!(untouched.source, TimeoutSource::StaticDefault);
        assert_eq!(
            untouched.timeout,
            crate::agent::tool_cycle::default_timeout_for("blender")
        );
    }

    #[test]
    fn ceiling_clamps_and_reports_it() {
        let resolved = resolve(
            "media",
            &HashMap::new(),
            BackendTier::Default,
            &TimeoutOverrides {
                env_secs: Some(u64::MAX / 2),
                config_secs: None,
            },
        );
        assert_eq!(resolved.timeout, ceiling());
        assert!(resolved.clamped, "钳制必须可见，不能静默改值");
    }

    #[test]
    fn env_suffix_is_sanitised() {
        assert_eq!(env_suffix_for("shell_exec"), "SHELL_EXEC");
        assert_eq!(env_suffix_for(" media "), "MEDIA");
        assert_eq!(env_suffix_for("a-b.c"), "A_B_C");
    }

    #[test]
    fn static_default_helper_honours_env_config_and_ceiling() {
        let base = Duration::from_secs(10);
        let plain = resolve_with_static_default(base, &TimeoutOverrides::default());
        assert_eq!(plain.source, TimeoutSource::StaticDefault);
        assert_eq!(plain.timeout, base);

        let env = resolve_with_static_default(
            base,
            &TimeoutOverrides {
                env_secs: Some(45),
                config_secs: Some(7),
            },
        );
        assert_eq!(env.source, TimeoutSource::Env);
        assert_eq!(env.timeout, Duration::from_secs(45));

        let cfg = resolve_with_static_default(
            base,
            &TimeoutOverrides {
                env_secs: None,
                config_secs: Some(7),
            },
        );
        assert_eq!(cfg.source, TimeoutSource::Config);

        let clamped = resolve_with_static_default(
            base,
            &TimeoutOverrides {
                env_secs: Some(u64::MAX / 2),
                config_secs: None,
            },
        );
        assert_eq!(clamped.timeout, ceiling());
        assert!(clamped.clamped);
    }

    #[test]
    fn zero_and_garbage_env_are_treated_as_unset() {
        assert!(read_env_secs("MARGUERITE_TEST_TIMEOUT_NEVER_SET_XYZ").is_none());
    }

    #[test]
    fn small_frames_keep_the_ten_second_baseline() {
        // 心跳 / tick / 错误帧的失败语义不能因为这次收拢而改变。
        assert_eq!(send_timeout_for(0), Duration::from_secs(10));
        assert_eq!(send_timeout_for(1024), Duration::from_secs(10));
        assert_eq!(send_timeout_for(BYTES_PER_MIB - 1), Duration::from_secs(10));
    }

    #[test]
    fn large_frames_widen_by_whole_mib_only() {
        assert_eq!(send_timeout_for(BYTES_PER_MIB), Duration::from_secs(12));
        assert_eq!(
            send_timeout_for(4 * BYTES_PER_MIB + BYTES_PER_MIB - 1),
            Duration::from_secs(18)
        );
    }

    #[test]
    fn write_timeout_never_exceeds_the_ceiling() {
        assert_eq!(
            send_timeout_for(usize::MAX),
            Duration::from_secs(SEND_TIMEOUT_MAX_SECS)
        );
        assert_eq!(
            send_timeout_for(1024 * BYTES_PER_MIB),
            Duration::from_secs(SEND_TIMEOUT_MAX_SECS)
        );
    }
}
