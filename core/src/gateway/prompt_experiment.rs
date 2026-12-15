//! M2 五段契约的灰度实验、安全阀与会话报告。
//!
//! 这个模块负责「接线后的运行期纪律」，而 [`crate::model::prompt_contract`] 只负责纯渲染：
//!
//! - **稳定分桶**：`hash(session_id) % 100`，同一会话永远同一桶（不随机、不来回跳）；
//! - **四个安全阀**：组装超时 / 白名单外的 `prefix_operations` / `required` 不可用 /
//!   连续 N 次相同 diff 异常；
//! - **当场回退**：任一命中 → 本回合不使用新组装，本会话进入 legacy 冷却期；
//! - **结构化记录**：每次组装落一条 [`AssemblyRecord`]，`prompt.contract.report` 可按会话查。
//!
//! 所有开关都从环境变量读取；`gateway/chat.rs` 是 `MARGUERITE_FEATURE_PROMPT_CONTRACT`
//! 的真实读取点（见 `scripts/setting-readpoints.json` 的 wired 登记）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::model::prompt_contract::{
    AssemblyReport, CacheDiffReport, CacheImpact, PrefixOperation, PromptAssembly, SlicePriority,
};

/// 灰度总开关（真实读取点在 `gateway/chat.rs`）。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_PROMPT_CONTRACT";
/// 灰度比例（0..=100，默认 100）。
pub const GRAY_PCT_ENV: &str = "MARGUERITE_PROMPT_CONTRACT_GRAY_PCT";
/// 组装耗时阈值（毫秒，默认 50）。
pub const TIMEOUT_MS_ENV: &str = "MARGUERITE_PROMPT_CONTRACT_TIMEOUT_MS";
/// 连续相同 diff 异常阈值（默认 3）。
pub const ANOMALY_N_ENV: &str = "MARGUERITE_PROMPT_CONTRACT_ANOMALY_N";
/// 回退冷却期（毫秒，默认 5 分钟；到期后重新评估）。
pub const FALLBACK_COOLDOWN_MS_ENV: &str = "MARGUERITE_PROMPT_CONTRACT_FALLBACK_COOLDOWN_MS";

pub const DEFAULT_TIMEOUT_MS: u64 = 50;
pub const DEFAULT_ANOMALY_N: u32 = 3;
/// 异常阈值的合法范围：至少连续 1 次、最多 100 次相同 diff。
const MIN_ANOMALY_N: u64 = 1;
const MAX_ANOMALY_N: u64 = 100;
const MAX_GRAY_PCT: u8 = 100;
pub const DEFAULT_COOLDOWN_MS: u64 = 300_000;
/// 每会话保留的最近组装条数。
pub const MAX_RECENT: usize = 20;

/// 运行期实验配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExperimentConfig {
    pub flag_on: bool,
    pub gray_pct: u8,
    pub timeout_ms: u64,
    pub anomaly_threshold: u32,
    pub fallback_cooldown_ms: u64,
}

impl ExperimentConfig {
    pub fn from_env(flag_on: bool) -> Self {
        Self {
            flag_on,
            gray_pct: env_u64(GRAY_PCT_ENV, u64::from(MAX_GRAY_PCT)).min(u64::from(MAX_GRAY_PCT))
                as u8,
            timeout_ms: env_u64(TIMEOUT_MS_ENV, DEFAULT_TIMEOUT_MS)
                .max(std::num::NonZeroU64::MIN.get()),
            anomaly_threshold: env_u64(ANOMALY_N_ENV, u64::from(DEFAULT_ANOMALY_N))
                .clamp(MIN_ANOMALY_N, MAX_ANOMALY_N) as u32,
            fallback_cooldown_ms: env_u64(FALLBACK_COOLDOWN_MS_ENV, DEFAULT_COOLDOWN_MS),
        }
    }
}

/// 当前 flag 状态（供 RPC / 测试；`gateway/chat.rs` 仍保留自己的真实读取点）。
pub fn feature_on_from_env() -> bool {
    std::env::var(FEATURE_ENV)
        .map(|v| matches!(v.trim(), "1") || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

/// 稳定分桶：FNV-1a 64 → 0..100。同一会话永远落在同一桶。
pub fn stable_bucket(session: &str) -> u8 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in session.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 100) as u8
}

/// 桶是否落在灰度比例内。
pub fn in_cohort(bucket: u8, pct: u8) -> bool {
    bucket < pct.min(100)
}

/// 本回合的灰度决策。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptPlan {
    /// flag 关闭。
    Disabled,
    /// flag 开启但会话不在灰度桶。
    LegacyCohort { bucket: u8, pct: u8 },
    /// 本会话安全阀已触发，冷却期内强制 legacy。
    Fallback {
        reason: PromptFallback,
        detail: String,
        until_ms: u64,
    },
    /// 本回合走新组装。
    Experiment { bucket: u8, pct: u8 },
}

impl PromptPlan {
    pub fn use_new(&self) -> bool {
        matches!(self, Self::Experiment { .. })
    }
}

/// 安全阀原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptFallback {
    /// 组装耗时超过阈值。
    AssemblyTimeout,
    /// `prefix_operations` 出现白名单之外的改写。
    UnexpectedPrefixRewrite,
    /// `required` 切片被驱逐或无法准入。
    RequiredSliceEvicted,
    /// 连续 N 次出现相同的 diff 异常。
    RepeatedDiffAnomaly,
    /// 会话已在冷却期，本回合直接 legacy。
    SessionFallback,
}

impl PromptFallback {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AssemblyTimeout => "assembly_timeout",
            Self::UnexpectedPrefixRewrite => "unexpected_prefix_rewrite",
            Self::RequiredSliceEvicted => "required_slice_evicted",
            Self::RepeatedDiffAnomaly => "repeated_diff_anomaly",
            Self::SessionFallback => "session_fallback",
        }
    }
}

/// 一次回退的持久状态（含冷却窗口）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackState {
    pub reason: PromptFallback,
    pub detail: String,
    pub at_ms: u64,
    pub until_ms: u64,
}

/// 段级占比（报告 RPC 消费）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionShare {
    pub kind: String,
    pub tokens: u64,
    pub share_ratio: f64,
}

/// 一次组装的摘要（不存完整 prompt 文本，避免报告本身膨胀）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyRecord {
    pub seq: u64,
    pub at_ms: u64,
    pub mode: String,
    pub elapsed_ms: u64,
    pub stable_tokens: u64,
    pub volatile_tokens: u64,
    pub used_tokens: u64,
    pub remaining_tokens: u64,
    pub token_budget: u64,
    pub sections: Vec<SectionShare>,
    pub evictions: usize,
    pub prefix_operations: usize,
    pub prefix_ops: Vec<String>,
    pub required_unavailable: bool,
    pub fallback: Option<PromptFallback>,
    pub fallback_reason: Option<String>,
    pub stable_fingerprint: String,
    pub volatile_fingerprint: String,
    pub first_divergence: Option<String>,
    /// 校准后的估算（CJK 0.60/字）；与 `stable_tokens` 的保守估算分开标注。
    #[serde(default)]
    pub calibrated_stable_tokens: u64,
    #[serde(default)]
    pub calibrated_used_tokens: u64,
    /// 结构估算口径标签：报告消费方不得把它当成 provider 真实值。
    #[serde(default = "structural_source")]
    pub estimate_source: String,
}

/// 结构估算口径标签。
fn structural_source() -> String {
    "structural_estimate".to_string()
}

/// 一次回合的真实 provider 计量（来自 `usage_events` 台账的回合增量）。
///
/// `cache_hit_tokens` / `cache_miss_tokens` 为 `None` 表示 provider **没有返回**
/// 缓存字段（不是 0 命中）；`cache_fields_reported=false` 用同一条事实。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageRecord {
    /// 数据来源固定为 `provider`，防止与结构估算混读。
    pub source: String,
    pub at_ms: u64,
    /// 关联的 assembly seq；本回合没有走新组装时为 `None`。
    pub assembly_seq: Option<u64>,
    pub model: String,
    /// 本回合所有 provider 调用累计的输入/输出 token（真实值）。
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// `None` = provider 未返回缓存字段。
    pub cache_hit_tokens: Option<u64>,
    pub cache_miss_tokens: Option<u64>,
    pub cache_fields_reported: bool,
    /// 本回合 provider 调用次数（用于判断是否含子体/工具回路）。
    pub provider_events: u64,
}

/// 四个安全阀的执行结果。
#[derive(Debug, Clone, PartialEq)]
pub struct SafetyVerdict {
    pub fallback: Option<PromptFallback>,
    pub detail: String,
    pub triggered: Vec<PromptFallback>,
    pub diff: Option<CacheDiffReport>,
}

/// 连续异常计数器（纯逻辑，供单测直接构造）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnomalyCounter {
    last_signature: Option<String>,
    consecutive: u32,
}

impl AnomalyCounter {
    /// 观察一次 diff；返回是否达到阈值。
    pub fn observe(&mut self, diff: Option<&CacheDiffReport>, threshold: u32) -> bool {
        let Some(diff) = diff else {
            self.reset();
            return false;
        };
        if diff.cache_impact != CacheImpact::Negative {
            self.reset();
            return false;
        }
        let signature = anomaly_signature(diff);
        if self.last_signature.as_deref() == Some(signature.as_str()) {
            self.consecutive = self.consecutive.saturating_add(1);
        } else {
            self.last_signature = Some(signature);
            self.consecutive = 1;
        }
        self.consecutive >= threshold.max(1)
    }

    fn reset(&mut self) {
        self.last_signature = None;
        self.consecutive = 0;
    }
}

/// 相同 diff 异常的签名：判定口径 + 首个差异段 + 丢失的稳定 token。
pub fn anomaly_signature(diff: &CacheDiffReport) -> String {
    format!(
        "{}|{}|{}",
        diff.audit_verdict,
        diff.first_divergence_scope
            .map(|scope| scope.as_str())
            .unwrap_or("none"),
        diff.lost_stable_tokens
    )
}

#[derive(Default)]
struct SessionState {
    fallback: Option<FallbackState>,
    recent: VecDeque<AssemblyRecord>,
    /// 真实 provider 台账的回合增量（与 `recent` 分开存：结构估算与真实计量绝不混用）。
    usage: VecDeque<ProviderUsageRecord>,
    previous: Option<PromptAssembly>,
    anomaly: AnomalyCounter,
    seq: u64,
}

fn sessions() -> &'static Mutex<HashMap<String, SessionState>> {
    static STORE: OnceLock<Mutex<HashMap<String, SessionState>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_sessions() -> std::sync::MutexGuard<'static, HashMap<String, SessionState>> {
    sessions()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 生产入口：按当前 flag / 环境配置决定本会话本回合的灰度。
pub fn plan(session: &str, flag_on: bool, now_ms: u64) -> PromptPlan {
    let config = ExperimentConfig::from_env(flag_on);
    plan_with_config(session, &config, now_ms)
}

/// 纯配置入口（测试用，不读环境）。
pub fn plan_with_config(session: &str, config: &ExperimentConfig, now_ms: u64) -> PromptPlan {
    if !config.flag_on {
        return PromptPlan::Disabled;
    }
    let bucket = stable_bucket(session);
    let mut store = lock_sessions();
    let state = store.entry(session.to_string()).or_default();
    if let Some(fallback) = state.fallback.clone() {
        if now_ms < fallback.until_ms {
            return PromptPlan::Fallback {
                reason: fallback.reason,
                detail: fallback.detail,
                until_ms: fallback.until_ms,
            };
        }
        // 冷却期结束：重新评估。清掉旧的 previous/anomaly，避免用回退前的旧前缀做 diff。
        state.fallback = None;
        state.previous = None;
        state.anomaly = AnomalyCounter::default();
        tracing::info!(
            session = %session,
            "prompt_contract 灰度冷却期结束，重新进入分桶评估"
        );
    }
    if in_cohort(bucket, config.gray_pct) {
        PromptPlan::Experiment {
            bucket,
            pct: config.gray_pct,
        }
    } else {
        PromptPlan::LegacyCohort {
            bucket,
            pct: config.gray_pct,
        }
    }
}

/// 安全阀评估：命中即写回退状态，并要求本回合改用 legacy。
pub fn evaluate(
    session: &str,
    assembly: &PromptAssembly,
    elapsed_ms: u64,
    now_ms: u64,
) -> SafetyVerdict {
    let config = ExperimentConfig::from_env(feature_on_from_env());
    evaluate_with_config(session, assembly, elapsed_ms, &config, now_ms)
}

/// 纯配置入口（测试用，不读环境）。
pub fn evaluate_with_config(
    session: &str,
    assembly: &PromptAssembly,
    elapsed_ms: u64,
    config: &ExperimentConfig,
    now_ms: u64,
) -> SafetyVerdict {
    let mut store = lock_sessions();
    let state = store.entry(session.to_string()).or_default();
    if let Some(fallback) = state.fallback.clone() {
        if now_ms < fallback.until_ms {
            return SafetyVerdict {
                fallback: Some(PromptFallback::SessionFallback),
                detail: format!(
                    "{}（原回退原因：{}，冷却至 {}ms）",
                    PromptFallback::SessionFallback.as_str(),
                    fallback.reason.as_str(),
                    fallback.until_ms
                ),
                triggered: vec![PromptFallback::SessionFallback],
                diff: None,
            };
        }
        state.fallback = None;
        state.previous = None;
        state.anomaly = AnomalyCounter::default();
    }

    let diff = state
        .previous
        .as_ref()
        .map(|previous| previous.diff(assembly));
    let mut triggered: Vec<PromptFallback> = Vec::new();
    let mut details: Vec<String> = Vec::new();

    if elapsed_ms > config.timeout_ms {
        triggered.push(PromptFallback::AssemblyTimeout);
        details.push(format!(
            "assembly_timeout: {}ms > {}ms",
            elapsed_ms, config.timeout_ms
        ));
    }

    let unexpected: Vec<&'static str> = assembly
        .report
        .prefix_operations
        .iter()
        .filter(|op| !expected_prefix_operation(**op))
        .map(|op| op.as_str())
        .collect();
    if !unexpected.is_empty() {
        triggered.push(PromptFallback::UnexpectedPrefixRewrite);
        details.push(format!(
            "unexpected_prefix_rewrite: {}",
            unexpected.join(", ")
        ));
    }

    if required_unavailable(&assembly.report) {
        triggered.push(PromptFallback::RequiredSliceEvicted);
        details.push("required_slice_evicted: required 切片被驱逐或无法准入".to_string());
    }

    if state
        .anomaly
        .observe(diff.as_ref(), config.anomaly_threshold)
    {
        triggered.push(PromptFallback::RepeatedDiffAnomaly);
        details.push(format!(
            "repeated_diff_anomaly: 连续 {} 次相同 diff 异常",
            state.anomaly.consecutive
        ));
    }

    let primary = triggered.first().copied();
    let detail = details.join("; ");
    let record = build_record(
        state,
        assembly,
        elapsed_ms,
        now_ms,
        diff.as_ref(),
        primary,
        &detail,
    );

    if let Some(reason) = primary {
        let fallback = FallbackState {
            reason,
            detail: detail.clone(),
            at_ms: now_ms,
            until_ms: now_ms.saturating_add(config.fallback_cooldown_ms),
        };
        state.fallback = Some(fallback);
        state.previous = None;
        tracing::warn!(
            session = %session,
            reason = reason.as_str(),
            detail = %detail,
            elapsed_ms,
            stable_tokens = record.stable_tokens,
            volatile_tokens = record.volatile_tokens,
            evictions = record.evictions,
            prefix_operations = record.prefix_operations,
            stable_fingerprint = %record.stable_fingerprint,
            "prompt_contract 安全阀触发：本会话立即回退 legacy"
        );
    } else {
        state.previous = Some(assembly.clone());
    }

    state.recent.push_back(record);
    while state.recent.len() > MAX_RECENT {
        state.recent.pop_front();
    }
    state.seq = state.seq.saturating_add(1);

    SafetyVerdict {
        fallback: primary,
        detail,
        triggered,
        diff,
    }
}

fn build_record(
    state: &mut SessionState,
    assembly: &PromptAssembly,
    elapsed_ms: u64,
    now_ms: u64,
    diff: Option<&CacheDiffReport>,
    fallback: Option<PromptFallback>,
    detail: &str,
) -> AssemblyRecord {
    let budget = &assembly.report.budget;
    AssemblyRecord {
        seq: state.seq,
        at_ms: now_ms,
        mode: assembly.mode.as_str().to_string(),
        elapsed_ms,
        stable_tokens: budget.stable_section_tokens,
        volatile_tokens: budget
            .slice_used_tokens
            .saturating_add(budget.user_input_tokens),
        used_tokens: budget.used_tokens,
        remaining_tokens: budget.remaining_tokens,
        token_budget: budget.token_budget,
        sections: assembly
            .report
            .sections
            .iter()
            .map(|section| SectionShare {
                kind: section.kind.as_str().to_string(),
                tokens: section.tokens,
                share_ratio: section.share_ratio,
            })
            .collect(),
        evictions: assembly.report.evictions.len(),
        prefix_operations: assembly.report.prefix_operations.len(),
        prefix_ops: assembly
            .report
            .prefix_operations
            .iter()
            .map(|op| op.as_str().to_string())
            .collect(),
        required_unavailable: required_unavailable(&assembly.report),
        fallback,
        fallback_reason: fallback.map(|_| detail.to_string()),
        stable_fingerprint: assembly.report.stable_fingerprint.clone(),
        volatile_fingerprint: assembly.report.volatile_fingerprint.clone(),
        first_divergence: diff.and_then(|d| {
            d.first_divergence_scope
                .map(|scope| scope.as_str().to_string())
        }),
        calibrated_stable_tokens: crate::context::session::estimate_tokens_calibrated(
            &assembly.stable_prefix,
        ),
        calibrated_used_tokens: crate::context::session::estimate_tokens_calibrated(&assembly.text),
        estimate_source: structural_source(),
    }
}

/// 白名单：只有「切片搬到尾部」「用户输入搬到尾部」是预期动作。
pub fn expected_prefix_operation(op: PrefixOperation) -> bool {
    matches!(
        op,
        PrefixOperation::ContextSlicesMovedToTail | PrefixOperation::UserInputMovedToTail
    )
}

/// `required` 切片被驱逐（列出）或无法准入（`RequiredOverBudget`）。
pub fn required_unavailable(report: &AssemblyReport) -> bool {
    report
        .evictions
        .iter()
        .any(|eviction| eviction.evicted_priority == SlicePriority::Required)
        || report
            .slices
            .iter()
            .any(|slice| slice.priority == SlicePriority::Required && !slice.admitted)
}

/// `prompt.contract.report` RPC：按会话查最近 N 次组装与回退状态。
pub fn report(params: &Value) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if session.is_empty() {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "session 不能为空",
        });
    }
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 50) as usize;
    let flag_on = feature_on_from_env();
    let config = ExperimentConfig::from_env(flag_on);
    let bucket = stable_bucket(session);
    let store = lock_sessions();
    let state = store.get(session);
    let observed_at_ms = now_ms();
    let fallback = state
        .and_then(|s| s.fallback.clone())
        .filter(|fallback| observed_at_ms < fallback.until_ms);
    let assemblies: Vec<AssemblyRecord> = state
        .map(|s| {
            let start = s.recent.len().saturating_sub(limit);
            s.recent.iter().skip(start).cloned().collect()
        })
        .unwrap_or_default();
    let usage: Vec<ProviderUsageRecord> = state
        .map(|s| {
            let start = s.usage.len().saturating_sub(limit);
            s.usage.iter().skip(start).cloned().collect()
        })
        .unwrap_or_default();
    report_payload(session, &config, bucket, fallback, assemblies, usage)
}

/// 回合结束后写入真实 provider 计量（由 `chat.rs` 的回合用量守卫调用）。
///
/// 与 [`evaluate`] 的组装记录分开存：前者是结构估算，后者是 provider 台账增量。
pub fn note_turn_usage(session: &str, record: ProviderUsageRecord) {
    let mut store = lock_sessions();
    let state = store.entry(session.to_string()).or_default();
    state.usage.push_back(record);
    while state.usage.len() > MAX_RECENT {
        state.usage.pop_front();
    }
}

/// 当前会话最近一次组装的 seq（没有组装时返回 `None`）。
pub fn last_seq(session: &str) -> Option<u64> {
    let store = lock_sessions();
    store
        .get(session)
        .and_then(|state| state.recent.back().map(|record| record.seq))
}

fn report_payload(
    session: &str,
    config: &ExperimentConfig,
    bucket: u8,
    fallback: Option<FallbackState>,
    assemblies: Vec<AssemblyRecord>,
    usage: Vec<ProviderUsageRecord>,
) -> Value {
    let in_gray = config.flag_on && in_cohort(bucket, config.gray_pct) && fallback.is_none();
    let count = assemblies.len();
    let usage_count = usage.len();
    let latest_usage = usage.last().cloned();
    json!({
        "ok": true,
        "session": session,
        "flag": config.flag_on,
        "grayPct": config.gray_pct,
        "bucket": bucket,
        "inGray": in_gray,
        "timeoutMs": config.timeout_ms,
        "anomalyThreshold": config.anomaly_threshold,
        "fallbackCooldownMs": config.fallback_cooldown_ms,
        "fallback": fallback.as_ref().map(|f| json!({
            "reason": f.reason.as_str(),
            "detail": f.detail.clone(),
            "atMs": f.at_ms,
            "untilMs": f.until_ms,
        })),
        // 结构估算：只描述我们的装配，不是 provider 命中率。
        "estimateSource": "structural_estimate",
        "assemblies": assemblies,
        "count": count,
        // 真实 provider 计量：来自 usage_events 台账的回合增量。
        // `cacheHitTokens` / `cacheMissTokens` 为 null = provider 未返回缓存字段。
        "usageSource": "provider",
        "usage": usage,
        "usageCount": usage_count,
        "latestProviderUsage": latest_usage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::prompt_contract::{
        BudgetReport, ContextSlice, PromptContract, RenderMode, SectionToggles, SlicePriority,
        SliceSource,
    };

    fn config(flag_on: bool, timeout_ms: u64, anomaly: u32) -> ExperimentConfig {
        ExperimentConfig {
            flag_on,
            gray_pct: 100,
            timeout_ms,
            anomaly_threshold: anomaly,
            fallback_cooldown_ms: 60_000,
        }
    }

    fn simple_contract() -> PromptContract {
        PromptContract {
            role: "你是执行智能体。".repeat(4),
            constraints: "不得伪造结果。".repeat(4),
            output_contract: "先结论，再证据。".repeat(4),
            acceptance: "每条验收点必须有证据。".repeat(4),
            slices: vec![ContextSlice::new(
                "memory",
                SliceSource::Memory,
                SlicePriority::High,
                "记忆：上一轮已确认不要修改禁区。".to_string(),
            )],
            user_input: "继续。".to_string(),
            toggles: SectionToggles::default(),
            token_budget: 4096,
        }
    }

    fn negative_diff() -> CacheDiffReport {
        CacheDiffReport {
            mode: RenderMode::StablePrefix,
            audit_verdict: "cache_invalidated".to_string(),
            prefix_reusable: false,
            appended_only: false,
            audit_first_divergence: Some("stable_system".to_string()),
            first_divergence_scope: Some(crate::model::prompt_contract::SegmentScope::Section(
                crate::model::prompt_contract::SectionKind::OutputContract,
            )),
            stable_prefix_tokens: 100,
            reusable_stable_tokens: 0,
            lost_stable_tokens: 100,
            cache_impact: CacheImpact::Negative,
        }
    }

    fn empty_report() -> AssemblyReport {
        AssemblyReport {
            mode: RenderMode::StablePrefix,
            budget: BudgetReport {
                token_budget: 0,
                budget_unlimited: false,
                stable_section_tokens: 0,
                cacheable_prefix_tokens: 0,
                user_input_tokens: 0,
                slice_budget_tokens: 0,
                slice_used_tokens: 0,
                used_tokens: 0,
                remaining_tokens: 0,
                estimated_total_tokens: 0,
                over_budget: false,
            },
            sections: Vec::new(),
            slices: Vec::new(),
            evictions: Vec::new(),
            prefix_operations: Vec::new(),
            stable_fingerprint: "s".to_string(),
            volatile_fingerprint: "v".to_string(),
        }
    }

    #[test]
    fn stable_bucket_is_stable_and_in_range() {
        for session in ["sess-a", "sess-b", "sess-c", "会话-中文"] {
            let first = stable_bucket(session);
            assert!(first < 100);
            assert_eq!(first, stable_bucket(session), "同一会话必须同一桶");
        }
    }

    #[test]
    fn cohort_mapping_respects_ratio() {
        assert!(!in_cohort(0, 0));
        assert!(in_cohort(0, 1));
        assert!(in_cohort(49, 50));
        assert!(!in_cohort(50, 50));
        assert!(in_cohort(99, 100));
    }

    #[test]
    fn flag_off_always_disabled() {
        let plan = plan_with_config("sess-off", &config(false, 50, 3), 0);
        assert_eq!(plan, PromptPlan::Disabled);
        assert!(!plan.use_new());
    }

    #[test]
    fn same_session_stays_in_same_bucket_across_turns() {
        let cfg = config(true, 50, 3);
        let a = plan_with_config("sess-gray", &cfg, 0);
        let b = plan_with_config("sess-gray", &cfg, 10_000);
        match (a, b) {
            (
                PromptPlan::Experiment { bucket: ba, .. },
                PromptPlan::Experiment { bucket: bb, .. },
            ) => assert_eq!(ba, bb),
            (
                PromptPlan::LegacyCohort { bucket: ba, .. },
                PromptPlan::LegacyCohort { bucket: bb, .. },
            ) => {
                assert_eq!(ba, bb)
            }
            other => panic!("同一会话不应在桶之间跳变: {other:?}"),
        }
    }

    #[test]
    fn timeout_valve_falls_back() {
        let session = "sess-timeout";
        let assembly = simple_contract().render();
        let verdict = evaluate_with_config(session, &assembly, 80, &config(true, 50, 3), 1000);
        assert_eq!(verdict.fallback, Some(PromptFallback::AssemblyTimeout));
        assert!(verdict.detail.contains("80ms > 50ms"));
        let plan = plan_with_config(session, &config(true, 50, 3), 2000);
        assert!(matches!(plan, PromptPlan::Fallback { .. }));
        // 冷却期结束后重新评估：不在 fallback 状态里永久钉死。
        let resumed = plan_with_config(session, &config(true, 50, 3), 61_001);
        assert!(matches!(
            resumed,
            PromptPlan::Experiment { .. } | PromptPlan::LegacyCohort { .. }
        ));
    }

    #[test]
    fn unexpected_prefix_operation_falls_back() {
        let session = "sess-unexpected";
        let contract = PromptContract {
            toggles: SectionToggles::without(
                crate::model::prompt_contract::SectionKind::OutputContract,
            ),
            ..simple_contract()
        };
        let assembly = contract.render();
        assert!(assembly
            .report
            .prefix_operations
            .iter()
            .any(|op| matches!(op, PrefixOperation::StableSectionDisabled { .. })));
        let verdict = evaluate_with_config(session, &assembly, 1, &config(true, 50, 3), 1000);
        assert_eq!(
            verdict.fallback,
            Some(PromptFallback::UnexpectedPrefixRewrite)
        );
        assert!(verdict.detail.contains("stable_section_disabled"));
    }

    #[test]
    fn required_slice_over_budget_falls_back() {
        let session = "sess-required";
        let mut contract = PromptContract::new();
        // 静态段非空：否则 render 会记录 StableSectionEmpty，安全阀会先命中
        // UnexpectedPrefixRewrite，测不到 required 这一条。
        contract.role = "执行智能体".to_string();
        contract.constraints = "不得伪造结果".to_string();
        contract.output_contract = "先结论再证据".to_string();
        contract.acceptance = "每条验收点必须有证据".to_string();
        contract.token_budget = 20;
        contract.slices = vec![ContextSlice::new(
            "must-have",
            SliceSource::Memory,
            SlicePriority::Required,
            "必选记忆".repeat(200),
        )];
        let assembly = contract.render();
        assert!(assembly
            .report
            .slices
            .iter()
            .any(|s| s.priority == SlicePriority::Required && !s.admitted));
        let verdict = evaluate_with_config(session, &assembly, 1, &config(true, 50, 3), 1000);
        assert_eq!(verdict.fallback, Some(PromptFallback::RequiredSliceEvicted));
    }

    #[test]
    fn required_eviction_is_also_detected() {
        let mut report = empty_report();
        report
            .evictions
            .push(crate::model::prompt_contract::EvictionRecord {
                evicted_id: "required".to_string(),
                evicted_source: SliceSource::Memory,
                evicted_priority: SlicePriority::Required,
                evicted_tokens: 10,
                by_id: "hog".to_string(),
                by_source: SliceSource::Other,
                by_priority: SlicePriority::Normal,
            });
        assert!(required_unavailable(&report));
    }

    #[test]
    fn repeated_same_diff_anomaly_hits_threshold() {
        let mut counter = AnomalyCounter::default();
        let diff = negative_diff();
        assert!(!counter.observe(Some(&diff), 3));
        assert!(!counter.observe(Some(&diff), 3));
        assert!(counter.observe(Some(&diff), 3), "第 3 次必须触发");
        // 换成正向 diff 后计数清零。
        let mut positive = diff.clone();
        positive.cache_impact = CacheImpact::Positive;
        positive.prefix_reusable = true;
        positive.lost_stable_tokens = 0;
        assert!(!counter.observe(Some(&positive), 3));
        assert_eq!(counter.consecutive, 0);
    }

    #[test]
    fn repeated_diff_anomaly_valve_falls_back_on_third() {
        let session = "sess-anomaly";
        let cfg = config(true, 50, 3);
        let a = simple_contract().render();
        let mut changed = simple_contract();
        changed.role = "完全不同的角色段".to_string();
        let b = changed.render();
        assert_eq!(
            a.diff(&b).cache_impact,
            CacheImpact::Negative,
            "稳定段变化必须是负向 diff"
        );
        let mut last = None;
        for round in 0..3 {
            {
                let mut store = lock_sessions();
                let state = store.entry(session.to_string()).or_default();
                state.previous = Some(a.clone());
            }
            last = Some(evaluate_with_config(session, &b, 1, &cfg, 1000 + round));
            if round < 2 {
                assert!(
                    last.as_ref().and_then(|v| v.fallback).is_none(),
                    "前两次不应回退"
                );
            }
        }
        assert_eq!(
            last.and_then(|v| v.fallback),
            Some(PromptFallback::RepeatedDiffAnomaly)
        );
        let plan = plan_with_config(session, &cfg, 1000 + 10);
        assert!(matches!(plan, PromptPlan::Fallback { .. }));
    }

    #[test]
    fn last_seq_points_at_the_record_that_was_just_written() {
        let session = "sess-last-seq";
        assert_eq!(last_seq(session), None);
        let assembly = simple_contract().render();
        let verdict = evaluate_with_config(session, &assembly, 1, &config(true, 50, 3), 1000);
        assert!(verdict.fallback.is_none());
        let records = {
            let store = lock_sessions();
            store
                .get(session)
                .map(|state| state.recent.back().map(|record| record.seq))
                .unwrap_or_default()
        };
        assert_eq!(last_seq(session), records);
        assert_eq!(last_seq(session), Some(0));
    }

    #[test]
    fn report_rpc_returns_empty_for_unknown_session() {
        let value = report(&json!({"session": "sess-unknown", "limit": 5}));
        assert_eq!(value["ok"], true);
        assert_eq!(value["count"], 0);
        assert!(value["assemblies"].is_array());
        assert_eq!(value["fallback"], Value::Null);
    }

    #[test]
    fn prefix_operation_whitelist_is_explicit() {
        assert!(expected_prefix_operation(
            PrefixOperation::ContextSlicesMovedToTail
        ));
        assert!(expected_prefix_operation(
            PrefixOperation::UserInputMovedToTail
        ));
        assert!(!expected_prefix_operation(
            PrefixOperation::StableSectionDisabled {
                kind: crate::model::prompt_contract::SectionKind::Role
            }
        ));
        assert!(!expected_prefix_operation(
            PrefixOperation::StableSectionEmpty {
                kind: crate::model::prompt_contract::SectionKind::Role
            }
        ));
        assert!(!expected_prefix_operation(
            PrefixOperation::VolatileSectionDisabled {
                kind: crate::model::prompt_contract::SectionKind::ContextSlices
            }
        ));
    }

    #[test]
    fn report_payload_shape_matches_contract() {
        let session = "sess-report";
        let cfg = config(true, 50, 3);
        let assembly = simple_contract().render();
        let verdict = evaluate_with_config(session, &assembly, 2, &cfg, 1000);
        assert!(verdict.fallback.is_none());
        let records: Vec<AssemblyRecord> = {
            let store = lock_sessions();
            store
                .get(session)
                .map(|state| state.recent.iter().cloned().collect())
                .unwrap_or_default()
        };
        let value = report_payload(
            session,
            &cfg,
            stable_bucket(session),
            None,
            records,
            Vec::new(),
        );
        assert_eq!(value["ok"], true);
        assert_eq!(value["session"], session);
        assert_eq!(value["inGray"], true);
        assert_eq!(value["count"], 1);
        assert_eq!(value["estimateSource"], "structural_estimate");
        assert_eq!(value["usageSource"], "provider");
        assert_eq!(value["usageCount"], 0);
        assert_eq!(value["latestProviderUsage"], Value::Null);
        let first = &value["assemblies"][0];
        assert!(first["sections"].is_array());
        assert_eq!(first["evictions"], 0);
        assert_eq!(first["prefix_operations"], 2);
        assert_eq!(first["fallback"], Value::Null);
        assert!(first["stable_fingerprint"].is_string());
        assert!(first["volatile_fingerprint"].is_string());
        assert!(first["used_tokens"].is_number());
        assert!(first["remaining_tokens"].is_number());
        assert!(first["calibrated_stable_tokens"].is_number());
        assert!(first["calibrated_used_tokens"].is_number());
        assert_eq!(first["estimate_source"], "structural_estimate");
    }

    #[test]
    fn provider_usage_null_when_cache_fields_absent() {
        let record = ProviderUsageRecord {
            source: "provider".to_string(),
            at_ms: 100,
            assembly_seq: Some(3),
            model: "deepseek-flash".to_string(),
            prompt_tokens: 200,
            completion_tokens: 10,
            total_tokens: 210,
            cache_hit_tokens: None,
            cache_miss_tokens: None,
            cache_fields_reported: false,
            provider_events: 1,
        };
        let value = serde_json::to_value(&record).unwrap();
        assert_eq!(value["cacheHitTokens"], Value::Null);
        assert_eq!(value["cacheMissTokens"], Value::Null);
        assert_eq!(value["cacheFieldsReported"], false);
    }

    #[test]
    fn provider_usage_computes_miss_only_when_reported() {
        let record = ProviderUsageRecord {
            source: "provider".to_string(),
            at_ms: 101,
            assembly_seq: Some(4),
            model: "deepseek-flash".to_string(),
            prompt_tokens: 1818,
            completion_tokens: 5,
            total_tokens: 1823,
            cache_hit_tokens: Some(1408),
            cache_miss_tokens: Some(410),
            cache_fields_reported: true,
            provider_events: 1,
        };
        assert_eq!(
            record.cache_miss_tokens,
            Some(record.prompt_tokens - record.cache_hit_tokens.unwrap())
        );
        assert!(record.cache_fields_reported);
    }

    #[test]
    fn report_rejects_missing_session() {
        let value = report(&json!({}));
        assert_eq!(value["ok"], false);
        assert_eq!(value["code"], "INVALID_REQUEST");
    }
}
