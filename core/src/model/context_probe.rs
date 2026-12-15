//! 上下文窗口**真实探测**：档案没声明时，用最小代价的实测把窗口收敛出来。
//!
//! # 要解决的问题
//!
//! [`crate::model::capability_matrix::ModelCapabilityEntry::context_window`] 有一个
//! 诚实的伴随字段 `context_window_declared`：为 `false` 时那个数字只是**档位准入线 /
//! 缺省展示值**，不能拿来判定「上下文不够」。但下游（压缩、裁剪、路由改选）又确实
//! 需要一个数 —— 于是过去只能二选一：要么用错数字，要么完全不敢用。
//!
//! 本模块提供第三条路：**实测**。
//!
//! # 探测流程
//!
//! 1. 档案已声明（`context_window_declared == true`）→ **直接返回档案值，不发任何请求**。
//! 2. 命中缓存（7 天内）→ 直接返回缓存值。
//! 3. 否则发一次**基线最小请求**（`max_tokens = 1`）：既验证端点可用，又用
//!    `usage.prompt_tokens` **自校准**「字符 → token」比例（不同 tokenizer 差异很大，
//!    写死 4 字符/token 会在长窗口上产生系统性偏差）。
//! 4. 基线通过后，在 `[PROBE_MIN_WINDOW, PROBE_MAX_WINDOW]` 上**二分收敛**：
//!    provider 接受 → 下界上移；provider 明确报 `context_length_exceeded` → 上界下移。
//!    迭代次数与收敛容差都有硬上限，**不会无限二分**。
//!
//! # 诚实边界（不可越界）
//!
//! - **任何失败都回落档案值，并如实标 `declared = false`**。探测失败 ≠ 档案值正确，
//!   因此 [`WindowSource::ProfileFallback`] 必须被下游当作「未知」处理，
//!   绝不能因为「反正有个数」就把它当已确认窗口。
//! - 探测成功也**不会**把 `declared` 改成 `true`：那是「档案显式声明」的语义，
//!   实测值是另一回事（[`WindowSource::Probed`]）。
//! - provider 若在**基线最小请求**上就报超限，说明真实窗口低于
//!   [`PROBE_MIN_WINDOW`]；本模块**不猜**更小的值，直接回落档案值并记日志。
//! - **默认关闭**（[`probe_enabled`]）：一次窗口探测会真实消耗 token 预算，
//!   不能在用户不知情时自动发生。开启方式：`MARGUERITE_CONTEXT_PROBE=1`。
//! - 探测必须跑在慢路径（网关的 `SLOW_RUNTIME` / `spawn_slow_dispatch`），
//!   **不得**在 WebSocket 事件循环里同步等待 —— 本模块是 async 的，但由调用方决定
//!   挂在哪个 runtime 上。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

/// 探测结果的缓存有效期（毫秒）。
///
/// 7 天：模型窗口不会频繁变；但也不能永久缓存 —— 供应商扩容/换权重后旧值会失真。
pub const PROBE_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1_000;

/// 探测请求的 `max_tokens`：只触发预填充，不产生有意义的输出，成本可忽略。
pub const PROBE_MAX_TOKENS: u32 = 1;

/// 二分下界（token）：低于此值不再往下探（基线就报超限时回落档案值）。
pub const PROBE_MIN_WINDOW: u64 = 4_096;

/// 二分上界（token）：防止把探测变成一次天价请求。
pub const PROBE_MAX_WINDOW: u64 = 1_000_000;

/// 二分收敛容差（token）：区间宽度小于它即停止。
pub const PROBE_TOLERANCE_TOKENS: u64 = 8_192;

/// 二分最大迭代次数（硬上限，防止异常 provider 让循环跑不完）。
pub const PROBE_MAX_ITERATIONS: u32 = 8;

/// 单次探测提示词的字符上限（防止构造出超大字符串撑爆内存）。
pub const MAX_PROBE_PROMPT_CHARS: usize = 8 * 1024 * 1024;

/// 基线提示词的重复次数（自校准用）。
const PROBE_BASELINE_REPEATS: usize = 64;

/// 开启探测的环境变量。
pub const ENV_CONTEXT_PROBE: &str = "MARGUERITE_CONTEXT_PROBE";

/// 探测是否启用（默认关闭：探测会真实消耗 token 预算）。
pub fn probe_enabled() -> bool {
    matches!(
        std::env::var(ENV_CONTEXT_PROBE).ok().as_deref(),
        Some("1") | Some("true") | Some("TRUE") | Some("yes")
    )
}

/// 探测目标：`(provider, model)` 是缓存键，`base_url` 用于排除同名不同端点。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProbeTarget {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
}

impl ProbeTarget {
    pub fn new(provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            base_url: None,
        }
    }

    pub fn with_base_url(mut self, base_url: Option<String>) -> Self {
        self.base_url = base_url;
        self
    }
}

/// 一次最小请求的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// provider 接受了该规模的提示词，并回报 `usage.prompt_tokens`。
    Accepted { prompt_tokens: u64 },
    /// provider **明确**报告上下文超限。
    ContextLengthExceeded,
    /// 其它失败（网络 / 鉴权 / 限流 / 未知）：**不得**当成超限。
    Failed(String),
}

/// 探测传输层：由调用方提供「发一次最小请求」的能力。
///
/// 抽成 trait 是为了让本模块不依赖具体 HTTP 客户端，也便于单测注入假实现
/// （**单测一律注入假传输，不发任何真实请求**）。
#[async_trait]
pub trait ContextProbeTransport: Send + Sync {
    async fn probe(&self, target: &ProbeTarget, prompt: &str) -> ProbeOutcome;
}

/// 窗口数值的来源（下游必须按来源区别对待）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSource {
    /// 档案显式声明（唯一可以当「已确认」用的来源）。
    Declared,
    /// 本模块实测收敛得到。
    Probed,
    /// 探测未进行或失败，回落档案值 —— **必须按未知处理**。
    ProfileFallback,
}

/// 解析结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowReport {
    /// 上下文窗口（token）。
    pub context_window: u64,
    /// 档案是否显式声明（实测**不会**把它变成 true）。
    pub declared: bool,
    pub source: WindowSource,
    /// 实际发出的探测请求数（观测/成本核算用）。
    pub probes: u32,
}

impl WindowReport {
    /// 下游是否可以把该窗口当作「已确认」使用。
    pub fn is_confirmed(&self) -> bool {
        matches!(self.source, WindowSource::Declared | WindowSource::Probed)
    }
}

#[derive(Debug, Clone, Copy)]
struct CacheEntry {
    report: WindowReport,
    at_ms: u64,
}

/// 缓存键：`(provider, model, base_url)`。base_url 参与进键，是因为同一模型名
/// 在不同端点（官方 / 自建代理）上窗口可以完全不同，只按 `(provider, model)` 缓存
/// 会把 A 端点探到的窗口算到 B 端点头上。
type ProbeCacheKey = (String, String, Option<String>);

/// 上下文窗口探测器（带 `(provider, model)` 缓存）。
pub struct ContextProbe {
    transport: Arc<dyn ContextProbeTransport>,
    cache: Mutex<HashMap<ProbeCacheKey, CacheEntry>>,
}

impl std::fmt::Debug for ContextProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextProbe")
            .field("cached", &self.cached_count())
            .finish()
    }
}

impl ContextProbe {
    pub fn new(transport: Arc<dyn ContextProbeTransport>) -> Self {
        Self {
            transport,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// 缓存条目数（诊断用）。
    pub fn cached_count(&self) -> usize {
        self.cache.lock().map(|c| c.len()).unwrap_or(0)
    }

    /// 清空缓存（运维重置 / 单测隔离）。
    pub fn clear(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.clear();
        }
    }

    fn cache_key(target: &ProbeTarget) -> ProbeCacheKey {
        (
            target.provider.clone(),
            target.model.clone(),
            target.base_url.clone(),
        )
    }

    /// 读缓存（未命中或已过期返回 `None`）。
    pub fn cached(&self, target: &ProbeTarget) -> Option<WindowReport> {
        let cache = self.cache.lock().ok()?;
        let entry = cache.get(&Self::cache_key(target))?;
        if crate::agent::timeout_learning::now_ms().saturating_sub(entry.at_ms) > PROBE_TTL_MS {
            return None;
        }
        // 命中缓存 = 本次调用**一个请求都没发**。`probes` 必须归零：它进成本核算，
        // 直接回放入库时的计数会把同一次探测在每一轮都重复计一遍。
        Some(WindowReport {
            probes: 0,
            ..entry.report
        })
    }

    /// 解析上下文窗口（真实时钟 + 真实开关）。
    ///
    /// `profile_window` / `declared` 来自
    /// [`crate::model::capability_matrix::ModelCapabilityEntry`]。
    pub async fn resolve(
        &self,
        target: &ProbeTarget,
        profile_window: u32,
        declared: bool,
    ) -> WindowReport {
        self.resolve_with(
            target,
            profile_window,
            declared,
            crate::agent::timeout_learning::now_ms(),
            probe_enabled(),
        )
        .await
    }

    /// 解析上下文窗口（注入时钟与开关；测试用，避免真实等待与环境变量竞争）。
    pub async fn resolve_with(
        &self,
        target: &ProbeTarget,
        profile_window: u32,
        declared: bool,
        now_ms: u64,
        enabled: bool,
    ) -> WindowReport {
        let profile = u64::from(profile_window);

        // ① 档案已声明：直接用，不发任何请求。
        if declared && profile > 0 {
            return WindowReport {
                context_window: profile,
                declared: true,
                source: WindowSource::Declared,
                probes: 0,
            };
        }

        // ② 缓存命中。
        if let Ok(cache) = self.cache.lock() {
            if let Some(entry) = cache.get(&Self::cache_key(target)) {
                if now_ms.saturating_sub(entry.at_ms) <= PROBE_TTL_MS {
                    return WindowReport {
                        probes: 0,
                        ..entry.report
                    };
                }
            }
        }

        // ③ 未开启探测：回落档案值，如实标未声明。
        if !enabled {
            return Self::fallback(profile, 0, "探测未开启");
        }

        let report = self.run_probe(target, profile).await;
        if matches!(report.source, WindowSource::Probed) {
            if let Ok(mut cache) = self.cache.lock() {
                cache.insert(
                    Self::cache_key(target),
                    CacheEntry {
                        report,
                        at_ms: now_ms,
                    },
                );
            }
        }
        report
    }

    fn fallback(profile: u64, probes: u32, why: &str) -> WindowReport {
        tracing::warn!(
            reason = why,
            context_window = profile,
            "上下文窗口探测未得出结论，回落档案值（declared=false，下游必须按未知处理）"
        );
        WindowReport {
            context_window: profile,
            declared: false,
            source: WindowSource::ProfileFallback,
            probes,
        }
    }

    /// 基线校准 + 二分收敛。
    async fn run_probe(&self, target: &ProbeTarget, profile: u64) -> WindowReport {
        let mut probes = 0u32;

        // 基线：最小请求，验证端点并自校准字符→token 比例。
        let baseline = baseline_prompt();
        probes += 1;
        let baseline_tokens = match self.transport.probe(target, &baseline).await {
            ProbeOutcome::Accepted { prompt_tokens } if prompt_tokens > 0 => prompt_tokens,
            ProbeOutcome::Accepted { .. } => {
                return Self::fallback(profile, probes, "基线未回报 prompt_tokens");
            }
            ProbeOutcome::ContextLengthExceeded => {
                // 真实窗口低于 PROBE_MIN_WINDOW：不猜更小的值。
                return Self::fallback(profile, probes, "基线即超限（窗口低于探测下界）");
            }
            ProbeOutcome::Failed(reason) => {
                return Self::fallback(profile, probes, &format!("基线失败：{reason}"));
            }
        };
        let chars_per_token = baseline.chars().count() as f64 / baseline_tokens as f64;
        if !chars_per_token.is_finite() || chars_per_token <= 0.0 {
            return Self::fallback(profile, probes, "校准比例非法");
        }

        let mut low = PROBE_MIN_WINDOW.min(PROBE_MAX_WINDOW);
        let mut high = PROBE_MAX_WINDOW;
        let mut iterations = 0u32;

        while high.saturating_sub(low) > PROBE_TOLERANCE_TOKENS && iterations < PROBE_MAX_ITERATIONS
        {
            iterations += 1;
            let mid = low + (high - low) / 2;
            let chars = (mid as f64 * chars_per_token).ceil();
            if chars > MAX_PROBE_PROMPT_CHARS as f64 {
                // 造不出这么大的提示词：诚实放弃，不把它当成「超限」。
                return Self::fallback(profile, probes, "探测提示词超过内存护栏");
            }
            let prompt = padded_prompt(chars as usize);
            probes += 1;
            match self.transport.probe(target, &prompt).await {
                ProbeOutcome::Accepted { .. } => low = mid,
                ProbeOutcome::ContextLengthExceeded => {
                    high = mid.saturating_sub(1);
                }
                ProbeOutcome::Failed(reason) => {
                    return Self::fallback(profile, probes, &format!("二分探测失败：{reason}"));
                }
            }
            if high <= low {
                break;
            }
        }

        WindowReport {
            context_window: low,
            declared: false,
            source: WindowSource::Probed,
            probes,
        }
    }
}

/// 基线提示词（固定、可复现）。
fn baseline_prompt() -> String {
    "marguerite ".repeat(PROBE_BASELINE_REPEATS)
}

/// 按目标字符数构造填充提示词。
fn padded_prompt(chars: usize) -> String {
    const UNIT: &str = "marguerite ";
    let mut out = String::with_capacity(chars + UNIT.len());
    while out.len() < chars {
        out.push_str(UNIT);
    }
    out
}

/// 判断错误文本是否是 provider 明确的「上下文超限」。
///
/// 只认**明确**措辞；未知错误一律走 [`ProbeOutcome::Failed`]，
/// 否则「网络抖动」会被误当成「窗口很小」，把预算永久压低。
pub fn looks_like_context_length_exceeded(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "context_length_exceeded",
        "maximum context length",
        "context window",
        "too many tokens",
        "reduce the length",
        "prompt is too long",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// 基于 [`crate::model::llm::LLMClient`] 的真实探测传输。
///
/// 构造时把 `max_tokens` 压到 [`PROBE_MAX_TOKENS`]，只触发预填充、不产生有意义输出。
#[derive(Debug, Clone)]
pub struct LlmProbeTransport {
    client: crate::model::llm::LLMClient,
}

impl LlmProbeTransport {
    pub fn new(mut config: crate::model::llm::LLMConfig) -> Self {
        config.max_tokens = PROBE_MAX_TOKENS;
        Self {
            client: crate::model::llm::LLMClient::new(config),
        }
    }
}

#[async_trait]
impl ContextProbeTransport for LlmProbeTransport {
    async fn probe(&self, _target: &ProbeTarget, prompt: &str) -> ProbeOutcome {
        let messages = [crate::types::Message::User {
            content: prompt.to_string(),
            timestamp: chrono::Utc::now(),
        }];
        match self.client.chat_complete(&messages).await {
            Ok(response) => ProbeOutcome::Accepted {
                prompt_tokens: u64::from(response.usage.prompt_tokens),
            },
            Err(e) => {
                let text = format!("{e:#}");
                if looks_like_context_length_exceeded(&text) {
                    ProbeOutcome::ContextLengthExceeded
                } else {
                    ProbeOutcome::Failed(text)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// 假传输：按「阈值」决定接受还是超限；不发的任何真实请求。
    struct FakeTransport {
        limit: u64,
        fail_after: Option<u32>,
        calls: AtomicU32,
        baseline_tokens: u64,
    }

    impl FakeTransport {
        fn new(limit: u64) -> Self {
            Self {
                limit,
                fail_after: None,
                calls: AtomicU32::new(0),
                baseline_tokens: fake_baseline_tokens(),
            }
        }

        fn failing(limit: u64, fail_after: u32) -> Self {
            Self {
                limit,
                fail_after: Some(fail_after),
                calls: AtomicU32::new(0),
                baseline_tokens: fake_baseline_tokens(),
            }
        }
    }

    /// 假传输的基线回报必须与它自己的「10 字符/token」规则自洽。
    ///
    /// 写死 128 会让被测代码校准出 5.5 字符/token，而假传输按 10 字符/token 判定超限，
    /// 两个比例不一致 → 收敛值落在 120000×(10/5.5) ≈ 218000，把「不得越过真实上限」变成假绿。
    fn fake_baseline_tokens() -> u64 {
        (baseline_prompt().len() as u64 / 10).max(1)
    }

    #[async_trait]
    impl ContextProbeTransport for FakeTransport {
        async fn probe(&self, _target: &ProbeTarget, prompt: &str) -> ProbeOutcome {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(limit) = self.fail_after {
                if n > limit {
                    return ProbeOutcome::Failed("模拟网络抖动".to_string());
                }
            }
            // 基线（第一次）固定回报校准值
            if n == 1 {
                return ProbeOutcome::Accepted {
                    prompt_tokens: self.baseline_tokens,
                };
            }
            // 后续按提示词规模判定：约 10 字符/token
            let approx_tokens = (prompt.len() as u64) / 10;
            if approx_tokens > self.limit {
                ProbeOutcome::ContextLengthExceeded
            } else {
                ProbeOutcome::Accepted {
                    prompt_tokens: approx_tokens,
                }
            }
        }
    }

    fn target() -> ProbeTarget {
        ProbeTarget::new("openai", "gpt-x")
    }

    #[tokio::test]
    async fn declared_profile_short_circuits_without_any_request() {
        let probe = ContextProbe::new(Arc::new(FakeTransport::new(100_000)));
        let report = probe.resolve_with(&target(), 200_000, true, 0, true).await;
        assert_eq!(report.source, WindowSource::Declared);
        assert_eq!(report.context_window, 200_000);
        assert!(report.declared);
        assert_eq!(report.probes, 0, "已声明的档案不得发任何探测请求");
        assert!(report.is_confirmed());
    }

    #[tokio::test]
    async fn probe_is_off_by_default_and_falls_back_honestly() {
        let probe = ContextProbe::new(Arc::new(FakeTransport::new(100_000)));
        let report = probe.resolve_with(&target(), 32_000, false, 0, false).await;
        assert_eq!(report.source, WindowSource::ProfileFallback);
        assert_eq!(report.context_window, 32_000);
        assert!(!report.declared, "回落值绝不能被标成已声明");
        assert!(!report.is_confirmed());
        assert_eq!(report.probes, 0, "未开启时不得发任何请求");
    }

    #[tokio::test]
    async fn binary_search_converges_and_never_reports_declared() {
        let probe = ContextProbe::new(Arc::new(FakeTransport::new(120_000)));
        let report = probe.resolve_with(&target(), 8_000, false, 0, true).await;

        assert_eq!(report.source, WindowSource::Probed);
        assert!(!report.declared, "实测值不是档案声明");
        assert!(report.is_confirmed());
        // 收敛到真实上限附近（容差内），且不得越过它
        assert!(
            report.context_window <= 120_000,
            "收敛值越过真实上限：{}",
            report.context_window
        );
        assert!(
            report.context_window >= 120_000 - PROBE_TOLERANCE_TOKENS * 2,
            "收敛值离真实上限太远：{}",
            report.context_window
        );
        assert!(report.probes >= 2, "至少要有基线 + 一次二分");
        assert!(
            report.probes <= PROBE_MAX_ITERATIONS + 2,
            "迭代必须有硬上限"
        );
    }

    #[tokio::test]
    async fn transport_failure_falls_back_and_is_not_cached() {
        let probe = ContextProbe::new(Arc::new(FakeTransport::failing(120_000, 1)));
        let report = probe.resolve_with(&target(), 8_000, false, 0, true).await;

        assert_eq!(report.source, WindowSource::ProfileFallback);
        assert_eq!(report.context_window, 8_000);
        assert!(!report.declared);
        assert!(!report.is_confirmed());
        assert_eq!(probe.cached_count(), 0, "失败的探测不得写缓存");
    }

    #[tokio::test]
    async fn baseline_overflow_falls_back_instead_of_guessing_smaller() {
        struct AlwaysExceeded;
        #[async_trait]
        impl ContextProbeTransport for AlwaysExceeded {
            async fn probe(&self, _t: &ProbeTarget, _p: &str) -> ProbeOutcome {
                ProbeOutcome::ContextLengthExceeded
            }
        }
        let probe = ContextProbe::new(Arc::new(AlwaysExceeded));
        let report = probe.resolve_with(&target(), 8_000, false, 0, true).await;

        assert_eq!(report.source, WindowSource::ProfileFallback);
        assert_eq!(report.context_window, 8_000, "不得凭空猜一个更小的窗口");
        assert!(!report.declared);
    }

    #[tokio::test]
    async fn cache_is_reused_within_ttl_and_expires_after() {
        let probe = ContextProbe::new(Arc::new(FakeTransport::new(120_000)));
        let first = probe
            .resolve_with(&target(), 8_000, false, 1_000, true)
            .await;
        assert_eq!(first.source, WindowSource::Probed);
        assert_eq!(probe.cached_count(), 1);

        // TTL 内：即使探测已关闭也必须命中缓存
        let cached = probe
            .resolve_with(&target(), 8_000, false, 1_001, false)
            .await;
        assert_eq!(cached.source, WindowSource::Probed);
        assert_eq!(cached.context_window, first.context_window);
        assert_eq!(cached.probes, 0, "命中缓存不得再发请求");

        // TTL 之外：缓存失效，且探测已关闭 → 回落
        let stale = probe
            .resolve_with(&target(), 8_000, false, 1_000 + PROBE_TTL_MS + 1, false)
            .await;
        assert_eq!(
            stale.source,
            WindowSource::ProfileFallback,
            "过期缓存不得被继续当作结论"
        );
    }

    #[test]
    fn only_explicit_overflow_wording_counts() {
        assert!(looks_like_context_length_exceeded(
            "This model's maximum context length is 8192 tokens"
        ));
        assert!(looks_like_context_length_exceeded(
            r#"{"error":{"code":"context_length_exceeded"}}"#
        ));
        // 网络/鉴权错误绝不能被当成超限
        assert!(!looks_like_context_length_exceeded(
            "connection reset by peer"
        ));
        assert!(!looks_like_context_length_exceeded("401 Unauthorized"));
        assert!(!looks_like_context_length_exceeded("rate limit exceeded"));
    }

    #[test]
    fn padded_prompt_respects_target_length() {
        let p = padded_prompt(1000);
        assert!(p.len() >= 1000);
        assert!(p.len() < 1000 + 32, "不得无界增长");
        assert_eq!(
            baseline_prompt().len(),
            "marguerite ".len() * PROBE_BASELINE_REPEATS
        );
    }
}
