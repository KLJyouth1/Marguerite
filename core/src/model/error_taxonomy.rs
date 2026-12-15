//! 上游 provider 错误归类（P0-4：不把上游原始正文原样抛给用户）。
//!
//! 背景：此前 `chat_complete` 等把上游返回的**原始响应正文**直接拼进
//! `anyhow!("API error ({status}): {error_text}")`，一路透传到网关 `Error` 事件与前端。
//! DeepSeek 的鉴权失败正文形如 `Your api key: ****gEni is invalid`，于是用户界面
//! 直接看到了 `****gEni`（**上游回显的我方掩码片段，不是我方新增泄漏**，但不应作为
//! 主文案暴露给用户）。
//!
//! 本模块把 provider 失败**归类**为稳定错误码（[`ProviderErrorClass`]），
//! 用户可见文案用中性、可本地化的安全描述；原始正文只保留在 [`ProviderError::detail`]，
//! 供服务端日志（gateway 端 tracing）诊断，**绝不**成为主文案（[`ProviderError`] 的
//! `Display` 只输出 `code: safe_message`）。
//!
//! # 结构化错误上下文（2026-11-02 加固）
//!
//! 真机现场：前端只收到 `OTHER: The model provider request failed.`，而 provider 实际
//! 返回的是 HTTP 402 + `insufficient_quota`。定性原因此前有三处断点：
//!
//! 1. `ProviderErrorClass::from_status` 把 402 / 400 / 404 / 422 一律塞进 `Other`；
//! 2. `ProviderError` 不携带「模型 / provider / HTTP 状态 / provider 错误码 / request_id /
//!    发生时间」，排障只能靠翻 raw body 日志；
//! 3. `agent::runtime` 用 `anyhow!("... {}", e)` 重新拼字符串，`anyhow` 链被截断，
//!    网关的 `code_of` / `user_message_of` 取不到归类，于是最终码退化成 `orchestrator`。
//!
//! 现在 `ProviderError` 自带完整上下文，并给出**语义类别**（[`ProviderErrorClass::semantic_class`]）：
//! `provider_unreachable` / `timeout` / `rate_limited_or_quota` / `auth_invalid` /
//! `refused_by_policy` / `unknown`。稳定错误码（`AUTH_FAILED` 等）保持向后兼容，
//! 前端仍按码本地化；新码（`QUOTA_EXCEEDED` / `REFUSED_BY_POLICY`）由前端按可选处理
//! （交接项：`webui/src/utils/chat/errors.ts` 的 `localizedChatErrorMessage`）。
//!
//! 依赖方向：本模块仅依赖 `std` / `anyhow` / `chrono` / `uuid`，被
//! `model::llm` / `model::router` / `gateway` / `cli` 单向调用，不反向依赖它们（避免环路）。

use std::fmt;

use anyhow::Error as AnyhowError;
use chrono::Utc;
use serde_json::{json, Value};
use uuid::Uuid;

/// provider 错误类别 —— 每类映射一个稳定错误码（与前端 `localizedChatErrorMessage` 对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderErrorClass {
    /// 鉴权失败（HTTP 401/403）：密钥缺失、无效或过期。
    AuthFailed,
    /// 限流（HTTP 429）：请求过于频繁，稍后重试。
    RateLimited,
    /// 额度/余额耗尽（HTTP 402 或 provider 码 `insufficient_quota` 等）：重试无效，
    /// 需要充值 / 换模型 / 换服务商。
    Quota,
    /// 请求超时（连接/读取超时，无 HTTP 状态；由超时判定点显式归类）。
    Timeout,
    /// 网络层失败：连接失败 / 中途断开（无 HTTP 状态，且非超时）。
    Network,
    /// 沙箱出口护栏拦截：网络层失败，但稳定码为 `SANDBOX_NETWORK_BLOCKED`（与
    /// `NETWORK` 区分），且不可重试（非瞬态，重试无效）。
    SandboxBlocked,
    /// 服务端错误（HTTP 5xx）。
    Server,
    /// 被 provider 的内容/使用政策拒绝（HTTP 400/403/422 + policy 类错误码）。
    RefusedByPolicy,
    /// 其它未归类失败（如 400 请求体错误、4xx 非鉴权）。
    Other,
}

impl ProviderErrorClass {
    /// 稳定错误码（大写蛇形；前端按此后缀做本地化，不解析文案）。
    pub const fn code(self) -> &'static str {
        match self {
            Self::AuthFailed => "AUTH_FAILED",
            Self::RateLimited => "RATE_LIMITED",
            Self::Quota => "QUOTA_EXCEEDED",
            Self::Timeout => "TIMEOUT",
            Self::Network => "NETWORK",
            Self::SandboxBlocked => "SANDBOX_NETWORK_BLOCKED",
            Self::Server => "SERVER",
            Self::RefusedByPolicy => "REFUSED_BY_POLICY",
            Self::Other => "OTHER",
        }
    }

    /// 与用户需求对齐的**语义类别**（不是内部枚举名，也不是用户文案）。
    ///
    /// 写进错误事件的 `error_class` 字段与日志；前端可据此选图标/引导，
    /// 但用户可见文案仍由 `safe_message` + 稳定码提供。
    pub const fn semantic_class(self) -> &'static str {
        match self {
            Self::AuthFailed => "auth_invalid",
            Self::RateLimited | Self::Quota => "rate_limited_or_quota",
            Self::Timeout => "timeout",
            // 5xx 与连接失败对用户是同一个行动：provider 暂时不可用 → 稍后重试。
            Self::Network | Self::Server => "provider_unreachable",
            Self::SandboxBlocked => "provider_unreachable",
            Self::RefusedByPolicy => "refused_by_policy",
            Self::Other => "unknown",
        }
    }

    /// 由 HTTP 状态码归类（网络失败无状态码，由调用方直接给 [`Self::Network`]）。
    ///
    /// 402 归额度（此前落进 `Other`，正是「真实原因被吞掉只回 OTHER」的主因）；
    /// 408 仍归 `Other` —— 408 是「服务端等待请求超时」，与客户端读取超时不是同一件事。
    pub fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => Self::AuthFailed,
            402 => Self::Quota,
            429 => Self::RateLimited,
            500..=599 => Self::Server,
            _ => Self::Other,
        }
    }

    /// 由 HTTP 状态码 + provider 错误码/正文归类（尽量不把真实原因降级成 `Other`）。
    pub fn from_response(status: u16, provider_code: Option<&str>, body: &str) -> Self {
        let code = provider_code.unwrap_or_default().to_ascii_lowercase();
        let body_l = body.to_ascii_lowercase();
        let looks_policy = code.contains("policy")
            || code.contains("content_filter")
            || code.contains("moderation")
            || code.contains("safety")
            || body_l.contains("policy")
            || body_l.contains("content_filter");
        let looks_quota = code.contains("quota")
            || code.contains("billing")
            || code.contains("insufficient_balance")
            || body_l.contains("quota")
            || body_l.contains("insufficient balance");
        match status {
            401 => Self::AuthFailed,
            403 if looks_quota => Self::Quota,
            403 if looks_policy => Self::RefusedByPolicy,
            403 => Self::AuthFailed,
            402 => Self::Quota,
            429 => Self::RateLimited,
            500..=599 => Self::Server,
            400 | 422 if looks_policy => Self::RefusedByPolicy,
            _ if looks_quota => Self::Quota,
            _ => Self::Other,
        }
    }
}

/// 从 provider 错误响应正文里提取稳定的 provider 错误码（诊断用，不作主文案）。
///
/// 兼容三种常见形状：OpenAI/DeepSeek `{"error":{"code":…,"type":…}}`、
/// Anthropic `{"type":"error","error":{"type":…}}`、顶层 `{"code":…}`。
/// 非 JSON / 无字段时返回 `None`（绝不去猜）。
pub fn provider_code_from_body(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let candidates = [
        value.pointer("/error/code"),
        value.pointer("/error/type"),
        value.pointer("/code"),
        value.pointer("/type"),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Some(s) = candidate.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                // 有界：错误码不应成为第二条正文；超长值截断到 64 字符。
                return Some(trimmed.chars().take(64).collect());
            }
        }
    }
    None
}

/// 归类后的 provider 错误。
///
/// - `message`：中性、可本地化的安全描述（**不含**上游原始正文）；
/// - `detail`：上游原始正文（**仅供服务端日志诊断**；前端不展示原始正文，只保留稳定
///   错误码），绝不作为主文案；
/// - 上下文：`model` / `provider` / `http_status` / `provider_code` / `request_id` /
///   `occurred_at` —— 全部可在错误事件里核对，排障不再需要猜。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    class: ProviderErrorClass,
    message: String,
    detail: String,
    http_status: Option<u16>,
    provider_code: Option<String>,
    request_id: String,
    model: String,
    provider: String,
    occurred_at: String,
}

impl ProviderError {
    /// 由类别 + 原始正文构造（无已知状态码；安全文案不含状态码）。
    pub fn new(class: ProviderErrorClass, detail: impl Into<String>) -> Self {
        Self {
            class,
            message: safe_message(class, None),
            detail: detail.into(),
            http_status: None,
            provider_code: None,
            request_id: new_request_id(),
            model: String::new(),
            provider: String::new(),
            occurred_at: Utc::now().to_rfc3339(),
        }
    }

    /// 沙箱出口护栏拦截（`egress_guard::check` 拒绝外联）：独立归类为
    /// [`ProviderErrorClass::SandboxBlocked`]，稳定码 `SANDBOX_NETWORK_BLOCKED`。
    /// 安全文案走无状态码网络失败分支；护栏给出的具体拦截原因只进 detail（诊断用）。
    pub fn sandbox_network_blocked(detail: impl Into<String>) -> Self {
        Self::new(ProviderErrorClass::SandboxBlocked, detail)
    }

    /// 由 HTTP 状态码 + 原始正文构造（经 [`ProviderErrorClass::from_status`] 归类）。
    pub fn from_status(status: u16, detail: impl Into<String>) -> Self {
        let class = ProviderErrorClass::from_status(status);
        Self {
            class,
            message: safe_message(class, Some(status)),
            detail: detail.into(),
            http_status: Some(status),
            provider_code: None,
            request_id: new_request_id(),
            model: String::new(),
            provider: String::new(),
            occurred_at: Utc::now().to_rfc3339(),
        }
    }

    /// 由 HTTP 状态码 + 上游正文构造：同时提取 provider 错误码并按「状态 + 错误码」归类。
    ///
    /// 402 / 429 / 403-policy 等真实原因都从这里进入结构化上下文，而不是被压成 `OTHER`。
    pub fn from_http_response(status: u16, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        let provider_code = provider_code_from_body(&detail);
        let class = ProviderErrorClass::from_response(status, provider_code.as_deref(), &detail);
        Self {
            class,
            message: safe_message(class, Some(status)),
            detail,
            http_status: Some(status),
            provider_code,
            request_id: new_request_id(),
            model: String::new(),
            provider: String::new(),
            occurred_at: Utc::now().to_rfc3339(),
        }
    }

    /// 补全请求上下文（模型名 / provider 标识）。返回 `self` 便于链式构造。
    pub fn with_request_context(
        mut self,
        model: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        self.model = model.into();
        self.provider = provider.into();
        self
    }

    /// 覆盖 request_id（同一次请求的多个错误副本保持同一个 id）。
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        let id = request_id.into();
        if !id.trim().is_empty() {
            self.request_id = id;
        }
        self
    }

    /// 覆盖诊断正文（聚合多候选失败明细时使用；仍只进日志，不进用户文案）。
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// 错误类别。
    pub fn class(&self) -> ProviderErrorClass {
        self.class
    }

    /// 稳定错误码（见 [`ProviderErrorClass::code`]）。
    pub fn code(&self) -> &'static str {
        self.class.code()
    }

    /// 语义类别（`provider_unreachable` / `timeout` / `rate_limited_or_quota` /
    /// `auth_invalid` / `refused_by_policy` / `unknown`）。
    pub fn semantic_class(&self) -> &'static str {
        self.class.semantic_class()
    }

    /// 中性安全文案（用户可见）。
    pub fn safe_message(&self) -> &str {
        &self.message
    }

    /// 上游原始正文（诊断用，不得作为用户主文案）。
    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// HTTP 状态码（网络/超时失败为 `None`）。
    pub fn http_status(&self) -> Option<u16> {
        self.http_status
    }

    /// provider 错误码（响应体里的 `error.code` / `error.type`）。
    pub fn provider_code(&self) -> Option<&str> {
        self.provider_code.as_deref()
    }

    /// 本次请求的关联 id（每次 HTTP 尝试生成一个，随请求头发往 provider）。
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// 模型名（未补全上下文时为空串）。
    pub fn model(&self) -> &str {
        &self.model
    }

    /// provider 标识（未补全上下文时为空串）。
    pub fn provider(&self) -> &str {
        &self.provider
    }

    /// 发生时间（RFC3339，UTC）。
    pub fn occurred_at(&self) -> &str {
        &self.occurred_at
    }

    /// 结构化上下文（写进 `session.event.error` 的 payload，前端/日志可直接核对）。
    ///
    /// 只含可核对的字段：模型、provider、HTTP 状态、provider 错误码、request_id、时间、
    /// 语义类别。**不含** `detail`（上游正文只进服务端日志）。
    pub fn context_json(&self) -> Value {
        json!({
            "model": self.model,
            "provider": self.provider,
            "http_status": self.http_status,
            "provider_code": self.provider_code,
            "request_id": self.request_id,
            "occurred_at": self.occurred_at,
            "error_class": self.semantic_class(),
        })
    }
}

impl fmt::Display for ProviderError {
    /// **只**输出 `code: safe_message` —— 绝不含 `detail`（防上游正文回显）。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message)
    }
}

impl std::error::Error for ProviderError {}

/// 生成一次 HTTP 尝试的关联 id（`req-<uuid>`）。provider 侧日志若回传同名头，
/// 两边即可按同一 id 对账。
pub fn new_request_id() -> String {
    format!("req-{}", Uuid::new_v4())
}

/// 中性安全文案（英文兜底，最终由前端按错误码本地化）。
fn safe_message(class: ProviderErrorClass, status: Option<u16>) -> String {
    let with_status = |base: &str| match status {
        Some(s) => format!("{base} (HTTP {s})"),
        None => base.to_string(),
    };
    match class {
        ProviderErrorClass::AuthFailed => with_status(
            "The model provider rejected the API key. Check the key in Settings and retry.",
        ),
        ProviderErrorClass::RateLimited => {
            with_status("The model provider rate-limited the request. Please retry shortly.")
        }
        ProviderErrorClass::Quota => with_status(
            "The model provider rejected the request because the account quota or balance is exhausted. Check billing or switch models.",
        ),
        ProviderErrorClass::Timeout => {
            "The model provider did not respond in time (request timed out).".to_string()
        }
        ProviderErrorClass::Network => {
            "Could not reach the model provider (network error).".to_string()
        }
        ProviderErrorClass::SandboxBlocked => {
            "The model provider request was blocked by the sandbox network guard.".to_string()
        }
        ProviderErrorClass::Server => {
            with_status("The model provider is temporarily unavailable. Please retry later.")
        }
        ProviderErrorClass::RefusedByPolicy => with_status(
            "The model provider refused this request under its content or usage policy.",
        ),
        ProviderErrorClass::Other => with_status("The model provider request failed."),
    }
}

/// 从任意 `anyhow` 错误链中提取最内层 [`ProviderError`]（若存在）。
///
/// `anyhow` 的 `chain()` 会遍历 context 链，逐层 `downcast_ref`，
/// 因此即使错误经编排层 `?` 层层包裹，仍能取回原始归类。
pub fn provider_error_of(err: &AnyhowError) -> Option<&ProviderError> {
    err.chain().find_map(|e| e.downcast_ref::<ProviderError>())
}

/// 从任意 `anyhow` 错误链中提取稳定错误码（无归类时返回 `None`）。
pub fn code_of(err: &AnyhowError) -> Option<&'static str> {
    provider_error_of(err).map(ProviderError::code)
}

/// 从任意 `anyhow` 错误链中提取语义类别（无归类时返回 `None`）。
pub fn semantic_class_of(err: &AnyhowError) -> Option<&'static str> {
    provider_error_of(err).map(ProviderError::semantic_class)
}

/// 从任意 `anyhow` 错误链中提取结构化上下文（无归类时返回 `None`）。
pub fn context_of(err: &AnyhowError) -> Option<Value> {
    provider_error_of(err).map(ProviderError::context_json)
}

// ---------------------------------------------------------------------------
// 故障转移混合失败（多候选、不同原因）
//
// 为什么不能挑一个类别冒充全局原因：主候选 401、备用候选 503 时，回 `AUTH_FAILED`
// 会让用户去修一把没问题的 key（真实误诊路径）。但也不能只回一句裸 `anyhow`：
// 那样网关拿不到任何结构化信息，前端只能看到一串内部 detail。
//
// 折中：保留一个**独立的** `FailoverError` 类型（不是 `ProviderError`，因此
// `code_of` 仍然返回 None，既有契约不变），但携带全部候选的结构化上下文。
// 网关识别后给出稳定码 `FAILOVER_MIXED` + 中性文案 + attempts 数组。
// ---------------------------------------------------------------------------

/// 混合故障转移失败的稳定错误码。
pub const FAILOVER_MIXED: &str = "FAILOVER_MIXED";

/// 多候选、不同原因的故障转移失败（`anyhow` 链可 downcast）。
///
/// 命名带 `Mixed` 前缀：`model::bloom_failover` 已有一个 `FailoverError`（Bloom 候选
/// 跳过/失败决策），两者语义不同，不能同名（同名 re-export 会直接编译冲突）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixedFailoverError {
    attempts: Vec<ProviderError>,
    detail: String,
}

impl MixedFailoverError {
    pub fn new(attempts: Vec<ProviderError>, detail: impl Into<String>) -> Self {
        Self {
            attempts,
            detail: detail.into(),
        }
    }

    pub fn code(&self) -> &'static str {
        FAILOVER_MIXED
    }

    /// 语义类别：多个不同原因 → `unknown`（不冒充单一原因）。
    pub fn semantic_class(&self) -> &'static str {
        "unknown"
    }

    pub fn safe_message(&self) -> &'static str {
        "All model provider candidates failed for different reasons. Check provider settings or retry later."
    }

    pub fn attempts(&self) -> &[ProviderError] {
        &self.attempts
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// 结构化上下文：`attempts` 数组，每项带 model/provider/http_status/request_id 等。
    pub fn context_json(&self) -> Value {
        json!({
            "error_class": self.semantic_class(),
            "attempts": self.attempts.iter().map(ProviderError::context_json).collect::<Vec<_>>(),
        })
    }
}

impl fmt::Display for MixedFailoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.safe_message())
    }
}

impl std::error::Error for MixedFailoverError {}

/// 从任意 `anyhow` 错误链中提取 [`MixedFailoverError`]（若存在）。
pub fn mixed_failover_of(err: &AnyhowError) -> Option<&MixedFailoverError> {
    err.chain()
        .find_map(|e| e.downcast_ref::<MixedFailoverError>())
}

/// 混合失败的结构化上下文（无该类型时返回 `None`）。
pub fn mixed_failover_context_of(err: &AnyhowError) -> Option<Value> {
    mixed_failover_of(err).map(MixedFailoverError::context_json)
}

// ---------------------------------------------------------------------------
// 计划执行失败码（R65/B1）
//
// 背景（真机现象）：计划子步骤失败时，`plan::runner` 把**内部术语**串
// （`计划子步骤 step-2 执行失败：<内层错误>`）直接作为错误事件正文下发，前端原样
// 展示，用户看到的是编排实现细节而非可行动的说明。
//
// 修复原则（与 provider 错误归类同构）：后端只给出**稳定错误码 + 结构化上下文**
// （`step_id` / `step_title`），中性英文兜底文案；用户可见的本地化文案由前端按码
// 组装（`webui/src/utils/chat/errors.ts`），绝不把内部术语拼进主文案。
// ---------------------------------------------------------------------------

/// 计划子步骤执行失败（内层错误无法进一步归类时使用）。
pub const PLAN_STEP_FAILED: &str = "PLAN_STEP_FAILED";
/// 计划子步骤未产出其标题声明的交付物。
pub const PLAN_STEP_ARTIFACT_MISSING: &str = "PLAN_STEP_ARTIFACT_MISSING";
/// 计划聚合结论未通过完成门禁（四检查 / 产物契约未满足），终态降为 partial。
pub const PLAN_COMPLETION_BLOCKED: &str = "PLAN_COMPLETION_BLOCKED";

/// 计划步骤失败的稳定错误码：优先沿用内层已归类的 provider 码（如 `AUTH_FAILED`），
/// 否则回退到 [`PLAN_STEP_FAILED`]。前端据此选文案模板，而非解析内部文案。
pub fn plan_step_code(err: &AnyhowError) -> &'static str {
    code_of(err).unwrap_or(PLAN_STEP_FAILED)
}

/// 用户可见文案：有归类时用其安全文案；否则退回错误自身 `Display`（调用方决定兜底）。
pub fn user_message_of(err: &AnyhowError) -> Option<String> {
    provider_error_of(err).map(|p| p.safe_message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_http_status_codes() {
        assert_eq!(
            ProviderErrorClass::from_status(401),
            ProviderErrorClass::AuthFailed
        );
        assert_eq!(
            ProviderErrorClass::from_status(403),
            ProviderErrorClass::AuthFailed
        );
        assert_eq!(
            ProviderErrorClass::from_status(429),
            ProviderErrorClass::RateLimited
        );
        assert_eq!(
            ProviderErrorClass::from_status(402),
            ProviderErrorClass::Quota
        );
        assert_eq!(
            ProviderErrorClass::from_status(503),
            ProviderErrorClass::Server
        );
        assert_eq!(
            ProviderErrorClass::from_status(400),
            ProviderErrorClass::Other
        );
    }

    #[test]
    fn stable_codes_are_distinct_and_stable() {
        assert_eq!(ProviderErrorClass::AuthFailed.code(), "AUTH_FAILED");
        assert_eq!(ProviderErrorClass::RateLimited.code(), "RATE_LIMITED");
        assert_eq!(ProviderErrorClass::Quota.code(), "QUOTA_EXCEEDED");
        assert_eq!(ProviderErrorClass::Timeout.code(), "TIMEOUT");
        assert_eq!(ProviderErrorClass::Network.code(), "NETWORK");
        assert_eq!(ProviderErrorClass::Server.code(), "SERVER");
        assert_eq!(
            ProviderErrorClass::RefusedByPolicy.code(),
            "REFUSED_BY_POLICY"
        );
        assert_eq!(ProviderErrorClass::Other.code(), "OTHER");
        // 超时不来自 HTTP 状态（由超时判定点显式归类），from_status 不产出 Timeout。
        assert_ne!(
            ProviderErrorClass::from_status(408),
            ProviderErrorClass::Timeout
        );
    }

    #[test]
    fn semantic_classes_match_the_agreed_vocabulary() {
        for (class, semantic) in [
            (ProviderErrorClass::AuthFailed, "auth_invalid"),
            (ProviderErrorClass::RateLimited, "rate_limited_or_quota"),
            (ProviderErrorClass::Quota, "rate_limited_or_quota"),
            (ProviderErrorClass::Timeout, "timeout"),
            (ProviderErrorClass::Network, "provider_unreachable"),
            (ProviderErrorClass::Server, "provider_unreachable"),
            (ProviderErrorClass::RefusedByPolicy, "refused_by_policy"),
            (ProviderErrorClass::Other, "unknown"),
        ] {
            assert_eq!(class.semantic_class(), semantic, "{class:?}");
        }
    }

    /// 402 + `insufficient_quota` 必须归额度，而不是被压成 OTHER（真机主因）。
    #[test]
    fn http_402_insufficient_quota_is_classified_as_quota() {
        let body = r#"{"error":{"code":"insufficient_quota","type":"insufficient_quota","message":"quota"}}"#;
        let err = ProviderError::from_http_response(402, body);
        assert_eq!(err.class(), ProviderErrorClass::Quota);
        assert_eq!(err.code(), "QUOTA_EXCEEDED");
        assert_eq!(err.semantic_class(), "rate_limited_or_quota");
        assert_eq!(err.http_status(), Some(402));
        assert_eq!(err.provider_code(), Some("insufficient_quota"));
        assert!(
            !err.to_string().contains("insufficient_quota"),
            "错误码不得进用户文案"
        );
    }

    /// 403 + 内容政策错误码 → 政策拒绝；403 无政策信号 → 鉴权失败（不误伤）。
    #[test]
    fn policy_refusal_is_distinguished_from_auth_failure() {
        let policy = ProviderError::from_http_response(
            403,
            r#"{"error":{"code":"content_policy_violation","message":"blocked"}}"#,
        );
        assert_eq!(policy.class(), ProviderErrorClass::RefusedByPolicy);
        assert_eq!(policy.code(), "REFUSED_BY_POLICY");
        assert_eq!(policy.semantic_class(), "refused_by_policy");

        let auth = ProviderError::from_http_response(
            403,
            r#"{"error":{"code":"permission_denied","message":"forbidden"}}"#,
        );
        assert_eq!(auth.class(), ProviderErrorClass::AuthFailed);
    }

    /// 结构化上下文六件套必须齐全且可核对。
    #[test]
    fn context_json_carries_auditable_fields() {
        let err =
            ProviderError::from_http_response(402, r#"{"error":{"code":"insufficient_quota"}}"#)
                .with_request_context("deepseek-v4-flash", "deepseek")
                .with_request_id("req-test-1");
        let ctx = err.context_json();
        assert_eq!(ctx["model"], "deepseek-v4-flash");
        assert_eq!(ctx["provider"], "deepseek");
        assert_eq!(ctx["http_status"], 402);
        assert_eq!(ctx["provider_code"], "insufficient_quota");
        assert_eq!(ctx["request_id"], "req-test-1");
        assert_eq!(ctx["error_class"], "rate_limited_or_quota");
        assert!(
            ctx["occurred_at"]
                .as_str()
                .unwrap_or_default()
                .contains('T'),
            "发生时间必须是 RFC3339: {ctx}"
        );
        assert!(ctx.get("detail").is_none(), "上下文不得携带上游原始正文");
    }

    /// P2-13：超时错误给出稳定 TIMEOUT 码，安全文案不泄露原始正文。
    #[test]
    fn timeout_class_has_stable_code_and_safe_message() {
        let err = ProviderError::new(ProviderErrorClass::Timeout, "raw upstream timeout body");
        assert_eq!(err.code(), "TIMEOUT");
        assert_eq!(err.semantic_class(), "timeout");
        assert!(err.safe_message().contains("timed out"));
        assert!(!err.to_string().contains("raw upstream timeout body"));
    }

    /// P0-4 验收核心：喂入含上游回显片段（`****gEni`）的原始正文 →
    /// **用户可见文案（Display / safe_message）不含该片段**，但 detail 保留（可诊断）。
    #[test]
    fn upstream_body_is_not_exposed_as_user_message() {
        let raw = "Your api key: ****gEni is invalid";
        let err = ProviderError::from_status(401, raw);

        let visible = err.to_string();
        assert!(
            !visible.contains("****gEni"),
            "用户可见文案不得回显上游正文片段: {visible}"
        );
        assert!(
            !err.safe_message().contains("****gEni"),
            "safe_message 不得回显上游正文片段: {}",
            err.safe_message()
        );
        // 原始正文仍可在 detail 中取回（仅服务端日志诊断用；前端不展示）
        assert_eq!(err.detail(), raw);
        assert_eq!(err.code(), "AUTH_FAILED");
    }

    #[test]
    fn extracts_classification_through_anyhow_context_chain() {
        let inner = anyhow::Error::new(ProviderError::from_status(403, "forbidden detail"));
        let wrapped = inner.context("orchestrator failed");
        assert_eq!(code_of(&wrapped), Some("AUTH_FAILED"));
        assert_eq!(
            provider_error_of(&wrapped).map(ProviderError::class),
            Some(ProviderErrorClass::AuthFailed)
        );
        assert_eq!(
            user_message_of(&wrapped)
                .as_deref()
                .map(|m| m.contains("forbidden detail")),
            Some(false),
            "user_message_of 不得含原始正文"
        );
        assert!(
            context_of(&wrapped).is_some(),
            "经 context 链包裹后仍必须能取回结构化上下文"
        );
    }

    /// 回归：`anyhow!("... {}", e)` 会截断链（真机 `OTHER` 直出主文案的根因）。
    #[test]
    fn formatted_anyhow_string_breaks_the_chain_documented() {
        let inner = anyhow::Error::new(ProviderError::from_status(402, "quota"));
        let broken = anyhow::anyhow!("Chat completion failed: {}", inner);
        assert!(
            code_of(&broken).is_none(),
            "本断言记录缺陷：格式化字符串丢失链；生产代码必须用 .context() 而非 anyhow!(...{{}})"
        );
        let good = inner.context("Chat completion failed");
        assert_eq!(code_of(&good), Some("QUOTA_EXCEEDED"));
    }

    /// 混合故障转移：`code_of` 保持 None（不冒充单一类别），但 `FailoverError`
    /// 必须携带全部候选的结构化上下文（网关据此发 `FAILOVER_MIXED`）。
    #[test]
    fn mixed_failover_keeps_code_none_but_carries_every_attempt() {
        let a = ProviderError::from_status(401, "bad key")
            .with_request_context("model-a", "provider-a")
            .with_request_id("req-a");
        let b = ProviderError::from_status(503, "upstream down")
            .with_request_context("model-b", "provider-b")
            .with_request_id("req-b");
        let mixed = MixedFailoverError::new(vec![a, b], "a: 401 | b: 503");
        let err = anyhow::Error::new(mixed.clone());
        assert!(
            code_of(&err).is_none(),
            "混合失败不得被归成单一 ProviderError 码"
        );
        let found = mixed_failover_of(&err).expect("必须能 downcast 到 FailoverError");
        assert_eq!(found.code(), FAILOVER_MIXED);
        assert_eq!(found.semantic_class(), "unknown");
        assert_eq!(found.attempts().len(), 2);
        let ctx = mixed_failover_context_of(&err).expect("必须给出结构化上下文");
        let attempts = ctx["attempts"].as_array().expect("attempts 必须是数组");
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0]["request_id"], "req-a");
        assert_eq!(attempts[0]["http_status"], 401);
        assert_eq!(attempts[1]["request_id"], "req-b");
        assert_eq!(attempts[1]["http_status"], 503);
        assert!(
            !err.to_string().contains("bad key"),
            "用户可见文案不得含候选原始正文"
        );
    }

    /// R65/B1：计划步骤失败码——内层已归类时沿用 provider 码，否则回退 PLAN_STEP_FAILED。
    #[test]
    fn plan_step_code_prefers_classified_provider_code() {
        let classified = anyhow::Error::new(ProviderError::from_status(401, "raw"));
        assert_eq!(plan_step_code(&classified), "AUTH_FAILED");
        let plain = anyhow::anyhow!("计划子步骤 step-2 执行失败：内部细节");
        assert_eq!(plan_step_code(&plain), PLAN_STEP_FAILED);
    }

    /// 计划失败码是稳定、互异的字符串常量（前端按码本地化，不得随意改写）。
    #[test]
    fn plan_failure_codes_are_stable() {
        assert_eq!(PLAN_STEP_FAILED, "PLAN_STEP_FAILED");
        assert_eq!(PLAN_STEP_ARTIFACT_MISSING, "PLAN_STEP_ARTIFACT_MISSING");
        assert_eq!(PLAN_COMPLETION_BLOCKED, "PLAN_COMPLETION_BLOCKED");
        assert_ne!(PLAN_STEP_FAILED, PLAN_STEP_ARTIFACT_MISSING);
    }

    #[test]
    fn returns_none_for_plain_errors() {
        let plain = anyhow::anyhow!("some internal failure");
        assert!(provider_error_of(&plain).is_none());
        assert!(code_of(&plain).is_none());
        assert!(semantic_class_of(&plain).is_none());
        assert!(context_of(&plain).is_none());
    }
}
