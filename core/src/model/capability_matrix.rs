//! 模型能力矩阵（Capability Matrix）与**纯函数**路由建议。
//!
//! # 解决什么
//!
//! 现有 `ModelProfile` / `TierCaps` / `ModelCapabilities` 各存一部分事实，但没有任何
//! 单一结构能回答「这个模型到底能不能接这次任务」：
//! - 上下文窗口、输出上限、单价在 `TierCaps`；
//! - 图像/音频输入在 `ModelCapabilities`；
//! - 工具调用、结构化输出、流式、并发在 `cap::OfferingCapabilities`（且大多 `Unknown`）。
//!
//! 本模块把它们**归一成一张可序列化的矩阵**，并提供一个不读环境、不发请求、
//! 不依赖 `ModelRouter` 的纯函数 `recommend`：
//! **任务类型 × 难度 × 硬约束 → 候选排序 + 理由码**。
//!
//! # 诚实边界（先读）
//!
//! - **只采信已声明的数据**。档案未显式声明 `tier_caps` 时，上下文/推理/单价来自
//!   **档位准入线**（`ModelTier::caps()`），不是实测值：条目会被标成
//!   [`CapabilitySource::TierCeiling`] / `tier_caps_declared = false`，
//!   路由在 `require_declared_tier_caps = false` 时**放行但标记未验证**，
//!   在严格模式下直接排除。绝不把"缺省填充"当成"已验证能力"。
//! - 工具调用 / 结构化输出 / 并发上限没有声明入口，一律 `Unknown`（并发用 `0` 表示未知）。
//!   未知不会被解释成"支持"：非严格模式放行但写理由码，严格模式排除。
//! - 不猜 provider 私有字段，不读环境变量以外的状态，不做网络探活。
//! - **尚未接线**：本模块只提供纯函数，运行时不参与路由决策，因此**不提供开关**
//!   （不存在「设了环境变量就会改变行为」的假承诺）。接入 `ModelRouter` 时再补开关与门禁。

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::cap::{capabilities_for_model_id, CapabilityState, OfferingCapabilities};
use crate::model::registry::{ModelProfile, ModelRegistry};
use crate::model::thinking::{TaskKind, ThinkingEffort};
use crate::model::tier::{ModelTier, MultimodalCaps, TierCaps};

// 2026-11-02 诚实性收口：原 `MARGUERITE_FEATURE_CAPABILITY_MATRIX_ROUTER` 已删除。
// 模块尚未接生产路由，保留一个「设了也不改变行为」的环境开关等于假承诺；
// 接线时再补开关与门禁。
// ---------------------------------------------------------------------------
// 矩阵 schema（字段全部可被路由/控制台直接消费）
// ---------------------------------------------------------------------------

/// 推理能力的**声明形态**。
///
/// 与 `ThinkingEffort` 不同：那个回答"能想多深"，这个回答"请求体里该注入什么"。
/// `Unknown` 是默认值，表示档案没有声明，绝不按模型名推断。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningMode {
    /// 未声明（不可当作支持）。
    #[default]
    Unknown,
    /// 不支持推理（请求体不注入任何思考字段）。
    Off,
    /// 支持 `reasoning_effort` 档位（low/medium/high）。
    Effort,
    /// 支持独立的思考 token 预算（不通过 effort 表达）。
    TokenBudget,
    /// 同时支持 effort 与 token 预算。
    EffortAndBudget,
}

impl ReasoningMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Off => "off",
            Self::Effort => "effort",
            Self::TokenBudget => "token_budget",
            Self::EffortAndBudget => "effort_and_budget",
        }
    }
}

/// 推理能力声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ReasoningCapability {
    /// 声明形态。
    pub mode: ReasoningMode,
    /// 能表达的最大思考档位；`Off` 表示不支持。
    pub max_effort: ThinkingEffort,
    /// 独立思考预算上限（token）；`0` = 未声明/未知。
    ///
    /// 注意：多数 OpenAI 兼容端点把思考与正文**共享** `max_tokens`，
    /// 此时该字段保持 0，真实上限只能看 [`ModelCapabilityEntry::max_output_tokens`]。
    pub max_budget_tokens: u32,
}

impl ReasoningCapability {
    /// 该能力是否**声明**支持至少 `effort` 档。
    ///
    /// `Unknown` 永远返回 false：没有声明就不算支持（由路由决定放行还是排除）。
    pub fn supports_effort(self, effort: ThinkingEffort) -> bool {
        if effort == ThinkingEffort::Off {
            return true;
        }
        match self.mode {
            ReasoningMode::Effort | ReasoningMode::EffortAndBudget => {
                self.max_effort >= effort && self.max_effort != ThinkingEffort::Off
            }
            // 只有 token 预算、没有 effort 映射：无法按档位请求，判为不支持需求档。
            ReasoningMode::TokenBudget | ReasoningMode::Off | ReasoningMode::Unknown => false,
        }
    }
}

/// 计费口径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BillingUnit {
    /// 未声明（不可用于成本准入）。
    #[default]
    Unknown,
    /// 按输入/输出百万 token 计价。
    PerMillionTokens,
    /// 按请求计价。
    PerRequest,
    /// 免费（本地/回环端点）。
    Free,
}

impl BillingUnit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::PerMillionTokens => "per_million_tokens",
            Self::PerRequest => "per_request",
            Self::Free => "free",
        }
    }
}

/// 单价来源（决定这个数字是"实价"还是"档位上限"）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CostSource {
    /// 未声明（无法用于成本准入）。
    #[default]
    Unverified,
    /// 来自档位准入线，是**上限估计**，不是实价。
    TierCeiling,
    /// 档案显式声明的单价。
    Declared,
    /// 本地/回环端点，实际不产生 provider 费用。
    Free,
}

impl CostSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::TierCeiling => "tier_ceiling",
            Self::Declared => "declared",
            Self::Free => "free",
        }
    }
}

/// 计费口径与价格。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct BillingBasis {
    pub unit: BillingUnit,
    /// 输入百万 token 单价（美元）。
    pub input_per_million_tokens_usd: f64,
    /// 输出百万 token 单价（美元）。
    pub output_per_million_tokens_usd: f64,
    /// 按请求计价时的单次价格（美元）。
    pub per_request_usd: f64,
    pub source: CostSource,
}

impl BillingBasis {
    /// 输出侧每百万 token的可比较成本；`None` = 口径未知、无法做成本准入。
    ///
    /// `PerRequest` 故意返回 `None`：请求计价无法折算成"每百万 token"，
    /// 用它去比 $X/百万会得出系统性错误的结论。
    pub fn comparable_output_cost(self) -> Option<f64> {
        match self.unit {
            BillingUnit::Free => Some(0.0),
            BillingUnit::PerMillionTokens => Some(self.output_per_million_tokens_usd.max(0.0)),
            BillingUnit::PerRequest | BillingUnit::Unknown => None,
        }
    }
}

/// 模型能力矩阵中的一条档案（**路由直接消费**的结构）。
///
/// 字段语义与来源见模块头。`tier_caps_declared` 是"这些上下文/推理/成本数字是不是
/// 用户显式声明"的唯一判据 —— 不能靠数值反推（与 `tier::judge` 同一纪律）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCapabilityEntry {
    /// 档案 id（`models.json` 主键）。
    pub profile_id: String,
    pub provider: String,
    pub model: String,
    /// 档案接入端点。路由器用它核对同身份候选，避免把同名模型的能力跨端点套用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// 上下文窗口（token）。
    pub context_window: u32,
    /// `context_window` 是否有档案显式声明（协议契约或已声明的 `tier_caps`）。
    ///
    /// false 时的数值只是档位准入线/缺省展示值，不能用于“已确认上下文不足”的改选。
    #[serde(default)]
    pub context_window_declared: bool,
    /// 单次最大输出 token（含共享的思考预算）。
    pub max_output_tokens: u32,
    /// 原生工具调用。
    pub native_tool_calls: CapabilityState,
    /// 并行工具调用。
    pub parallel_tool_calls: CapabilityState,
    /// 结构化输出（JSON schema / response_format）。
    pub structured_output: CapabilityState,
    /// 稳定流式输出。
    pub streaming: CapabilityState,
    /// 推理模式与思考预算。
    pub reasoning: ReasoningCapability,
    /// 多模态**输入**（`image` = 读图，`audio` = 音频理解，`video` = 视频理解）。
    pub multimodal: MultimodalCaps,
    /// 各模态是否有明确证据。`false` 表示名称保守识别/缺省值，不能当作“明确不支持”。
    #[serde(default)]
    pub multimodal_evidence: MultimodalEvidence,
    /// 并发上限；`0` = 未声明/未知。
    pub concurrency_limit: u32,
    /// 计费口径。
    pub billing: BillingBasis,
    /// 所属模型档位。
    pub tier: ModelTier,
    /// 上下文/推理/成本是否来自档案显式声明的 `tier_caps`。
    pub tier_caps_declared: bool,
    /// 多模态是否来自用户显式声明（`capabilities.declared`）。
    pub capabilities_declared: bool,
}

impl ModelCapabilityEntry {
    /// 构造一条"全未知"的条目：所有能力默认 `Unknown`，绝不假装支持。
    pub fn new(
        profile_id: impl Into<String>,
        provider: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            profile_id: profile_id.into(),
            provider: provider.into(),
            model: model.into(),
            base_url: None,
            context_window: 0,
            context_window_declared: false,
            max_output_tokens: 0,
            native_tool_calls: CapabilityState::Unknown,
            parallel_tool_calls: CapabilityState::Unknown,
            structured_output: CapabilityState::Unknown,
            streaming: CapabilityState::Unknown,
            reasoning: ReasoningCapability::default(),
            multimodal: MultimodalCaps::default(),
            multimodal_evidence: MultimodalEvidence::default(),
            concurrency_limit: UNLIMITED_CONCURRENCY,
            billing: BillingBasis::default(),
            tier: ModelTier::Balanced,
            tier_caps_declared: false,
            capabilities_declared: false,
        }
    }

    /// 从注册表档案推导（声明优先；未声明时用档位准入线并标记未验证）。
    ///
    /// 上下文窗口的取值规则与 [`ModelProfile::to_llm_config`] **逐字一致**，
    /// 避免"路由看到的窗口"和"压缩看到的窗口"是两个数。
    pub fn from_profile(p: &ModelProfile) -> Self {
        let declared = p.tier_caps_declared;
        let tier_caps: TierCaps = if declared { p.tier_caps } else { p.tier.caps() };
        let context_declared =
            p.capability.context.default_tokens > 0 || (declared && p.tier_caps.context_window > 0);
        // 与 `ModelProfile::to_llm_config()` 同优先级：协议契约 > 显式 tier_caps > 档位缺省。
        let context_window = if p.capability.context.default_tokens > 0 {
            p.capability.context.default_tokens
        } else if declared && p.tier_caps.context_window > 0 {
            p.tier_caps.context_window
        } else {
            p.tier.caps().context_window
        };
        let offer = capabilities_for_model_id(&p.model);

        Self {
            profile_id: p.id.clone(),
            provider: p.provider.clone(),
            model: p.model.clone(),
            base_url: Some(p.base_url.clone()),
            context_window,
            context_window_declared: context_declared,
            max_output_tokens: p.max_tokens,
            native_tool_calls: offer.native_tool_calls,
            parallel_tool_calls: offer.parallel_tool_calls,
            structured_output: offer.structured_output,
            streaming: streaming_state(p, &offer),
            reasoning: reasoning_of(declared, tier_caps),
            multimodal: multimodal_of(p, declared, tier_caps),
            multimodal_evidence: multimodal_evidence_of(p, declared),
            // 档案结构里没有并发声明位：保持 0（未知），不按 provider 猜。
            concurrency_limit: UNLIMITED_CONCURRENCY,
            billing: billing_of(p, declared, tier_caps),
            tier: p.tier,
            tier_caps_declared: declared,
            capabilities_declared: p.capabilities.declared,
        }
    }

    /// 是否所有关键事实都已显式声明（严格路由的最小准入条件）。
    pub fn is_fully_declared(&self) -> bool {
        self.tier_caps_declared && self.capabilities_declared
    }
}

fn reasoning_of(declared: bool, caps: TierCaps) -> ReasoningCapability {
    if !declared {
        // 未声明就是未知：不因为档位写着 Balanced 就假设它支持 effort。
        return ReasoningCapability::default();
    }
    let max_effort = caps.max_reasoning;
    let mode = if max_effort == ThinkingEffort::Off {
        ReasoningMode::Off
    } else {
        ReasoningMode::Effort
    };
    ReasoningCapability {
        mode,
        max_effort,
        // 独立思考预算没有声明入口（与 max_tokens 共享时也拿不到真实上限）。
        max_budget_tokens: 0,
    }
}

fn multimodal_of(p: &ModelProfile, declared: bool, caps: TierCaps) -> MultimodalCaps {
    if declared {
        return caps.multimodal;
    }
    // 未声明档位能力时，多模态只能依赖 `effective_capabilities()`（用户声明或保守识别）。
    // `ModelCapabilities` 没有视频**输入**字段，故 video 保持 false（不猜）。
    let eff = p.effective_capabilities();
    MultimodalCaps {
        text: true,
        image: eff.image_input,
        audio: eff.audio_input,
        video: false,
    }
}

/// 模态事实的证据来源。只有用户显式声明/档位声明或新鲜实测才算“已知”；
/// 名称保守识别只提供正向猜测，不能反过来证明某模态不支持。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MultimodalEvidence {
    pub text: bool,
    pub image: bool,
    pub audio: bool,
    pub video: bool,
}

fn multimodal_evidence_of(p: &ModelProfile, tier_declared: bool) -> MultimodalEvidence {
    let declared = p.capabilities.declared;
    MultimodalEvidence {
        // 文本是所有对话档案的保底能力；其余项必须有明确声明。
        text: true,
        image: declared || tier_declared,
        audio: declared || tier_declared,
        video: declared || tier_declared,
    }
}

fn streaming_state(p: &ModelProfile, offer: &OfferingCapabilities) -> CapabilityState {
    if p.tier_caps_declared {
        return if p.tier_caps.streaming_stable {
            CapabilityState::Supported
        } else {
            CapabilityState::Unsupported
        };
    }
    // 静态表只对少数型号给出结论；其余保持 Unknown。
    offer.streaming
}

fn billing_of(p: &ModelProfile, declared: bool, caps: TierCaps) -> BillingBasis {
    if crate::model::byok::is_keyless_endpoint(&p.provider, &p.base_url) {
        return BillingBasis {
            unit: BillingUnit::Free,
            input_per_million_tokens_usd: 0.0,
            output_per_million_tokens_usd: 0.0,
            per_request_usd: 0.0,
            source: CostSource::Free,
        };
    }
    BillingBasis {
        unit: BillingUnit::PerMillionTokens,
        input_per_million_tokens_usd: caps.cost_per_m_in.max(0.0),
        output_per_million_tokens_usd: caps.cost_per_m_out.max(0.0),
        per_request_usd: 0.0,
        source: if declared {
            CostSource::Declared
        } else {
            CostSource::TierCeiling
        },
    }
}

/// 能力矩阵（按 profile id 排序，保证输出确定）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CapabilityMatrix {
    #[serde(default)]
    entries: BTreeMap<String, ModelCapabilityEntry>,
}

impl CapabilityMatrix {
    /// 从 `models.json` 的注册表全量推导。
    pub fn from_registry(registry: &ModelRegistry) -> Self {
        let mut matrix = Self::default();
        let access =
            crate::model::access::ModelAccessStore::load_from(&crate::model::access::store_path())
                .unwrap_or_default();
        let now_ms = crate::model::access::now_ms();
        for profile in registry.list() {
            let mut entry = ModelCapabilityEntry::from_profile(profile);
            if let Some(record) = access.profiles.get(&profile.id) {
                record.apply_to_capability_entry(profile, &mut entry, now_ms);
            }
            matrix.insert(entry);
        }
        matrix
    }

    /// 插入/覆盖一条（供 RPC 装配或测试注入）。
    pub fn insert(&mut self, entry: ModelCapabilityEntry) {
        self.entries.insert(entry.profile_id.clone(), entry);
    }

    pub fn get(&self, profile_id: &str) -> Option<&ModelCapabilityEntry> {
        self.entries.get(profile_id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 按 id 升序迭代（BTreeMap 的确定性顺序）。
    pub fn iter(&self) -> impl Iterator<Item = &ModelCapabilityEntry> {
        self.entries.values()
    }

    /// 纯函数路由建议：任务 × 难度 × 约束 → 候选排序 + 理由码。
    ///
    /// 不读时钟、不读环境、不发请求；同一输入必然得到同一输出。
    pub fn recommend(&self, request: &CapabilityRouteRequest) -> CapabilityRouteDecision {
        let preferred = preferred_tier(request.task, request.difficulty);
        let mut global = vec![ReasonCode::TaskTierMapping];
        let mut eligible: Vec<CandidateEvaluation> = Vec::new();
        let mut excluded: Vec<CandidateEvaluation> = Vec::new();
        let mut pinned_eval: Option<CandidateEvaluation> = None;

        for entry in self.iter() {
            let mut reasons = Vec::new();
            let ok = evaluate(entry, request, &mut reasons);
            let evaluation = CandidateEvaluation {
                profile_id: entry.profile_id.clone(),
                tier: entry.tier,
                context_window: entry.context_window,
                output_cost_usd_per_million: entry.billing.comparable_output_cost(),
                reasons,
            };
            if request.pinned_profile.as_deref() == Some(entry.profile_id.as_str()) {
                pinned_eval = Some(evaluation.clone());
            }
            if ok {
                eligible.push(evaluation);
            } else {
                excluded.push(evaluation);
            }
        }

        let selected = match request.pinned_profile.as_deref() {
            Some(pin) => match pinned_eval.as_ref() {
                Some(e) if eligible.iter().any(|x| x.profile_id == e.profile_id) => {
                    global.push(ReasonCode::PinnedCandidate);
                    Some(pin.to_string())
                }
                Some(_) => {
                    // 用户钉住的模型不满足硬约束：如实报告冲突，绝不静默换成别的模型。
                    global.push(ReasonCode::PinnedConflict);
                    None
                }
                None => {
                    global.push(ReasonCode::PinnedMissing);
                    None
                }
            },
            None => None,
        };

        eligible.sort_by(compare_candidates(preferred));
        let selected = selected.or_else(|| {
            if request.pinned_profile.is_some() {
                // 钉住冲突/缺失时不得回退到自动选择（否则等于悄悄改写用户选择）。
                return None;
            }
            eligible.first().map(|e| e.profile_id.clone())
        });

        if selected.is_none() && request.pinned_profile.is_none() {
            global.push(ReasonCode::NoEligibleCandidate);
        } else if selected.is_some() && request.pinned_profile.is_none() {
            global.extend(selected_reasons(&eligible, preferred));
        }

        CapabilityRouteDecision {
            preferred_tier: preferred,
            selected,
            ranked: eligible,
            excluded,
            reason_codes: dedup(global),
        }
    }
}

/// 路由难度（与 `router::classify::TaskComplexity` 的三档一一映射：
/// `Low → Light` / `Medium → Standard` / `High → Hard`）。
///
/// 刻意不在本模块直接依赖 `router`：`router/mod.rs` 声明了「router 单向调用 model，
/// 不反向依赖」的依赖方向，映射由接线层负责，避免模块环。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Light,
    Standard,
    Hard,
}

impl Difficulty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Hard => "hard",
        }
    }
}

/// 本次请求的硬约束。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct RouteConstraints {
    /// 需要的上下文 token 下限。
    pub min_context_tokens: u32,
    /// 是否需要原生工具调用。
    pub requires_tools: bool,
    /// 是否需要并行工具调用。
    pub requires_parallel_tools: bool,
    /// 是否需要结构化输出。
    pub requires_structured_output: bool,
    /// 必需的多模态输入（`text` 默认 true；`image` 等按需置 true）。
    pub required_modalities: MultimodalCaps,
    /// 可接受的输出单价上限（美元/百万 token）。
    pub max_output_usd_per_million: Option<f64>,
    /// 严格模式：未显式声明 `tier_caps` 的档案直接排除。
    ///
    /// 默认 false = 沿用仓库既有纪律「未声明则信任档位声明，但标记未验证」；
    /// 把成本/上下文当作硬红线时（如买量评测）应置 true。
    pub require_declared_tier_caps: bool,
}

/// 路由请求。
#[derive(Debug, Clone, PartialEq)]
pub struct CapabilityRouteRequest {
    pub task: TaskKind,
    pub difficulty: Difficulty,
    pub constraints: RouteConstraints,
    /// 用户钉住的档案 id（等价 `pin_active_model`）；命中则必须优先且不被静默替换。
    pub pinned_profile: Option<String>,
}

impl Default for CapabilityRouteRequest {
    fn default() -> Self {
        Self {
            task: TaskKind::Chat,
            difficulty: Difficulty::Standard,
            constraints: RouteConstraints::default(),
            pinned_profile: None,
        }
    }
}

/// 单个候选的评估结果（`ranked` 为通过硬约束者，`excluded` 为被拒者）。
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateEvaluation {
    pub profile_id: String,
    pub tier: ModelTier,
    pub context_window: u32,
    pub output_cost_usd_per_million: Option<f64>,
    /// 逐项判定理由（含通过项与被拒项）。
    pub reasons: Vec<ReasonCode>,
}

/// 路由结论。`selected` 为 `None` 时，`reason_codes` 必含
/// [`ReasonCode::NoEligibleCandidate`] 或 [`ReasonCode::PinnedConflict`] /
/// [`ReasonCode::PinnedMissing`]。
#[derive(Debug, Clone, PartialEq)]
pub struct CapabilityRouteDecision {
    pub preferred_tier: ModelTier,
    pub selected: Option<String>,
    pub ranked: Vec<CandidateEvaluation>,
    pub excluded: Vec<CandidateEvaluation>,
    /// 全局理由码（为什么选这一档、为什么选它/没得选）。
    pub reason_codes: Vec<ReasonCode>,
}

/// 稳定理由码（前端/日志按字符串消费，不解析中文说明）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
    /// 本次难度/任务映射到了某档。
    TaskTierMapping,
    /// 档案的核心能力已显式声明。
    CapabilityVerified,
    /// 档案的核心能力未显式声明（按档位声明放行，但未验证）。
    CapabilityUnverified,
    /// 上下文满足需求。
    ContextSufficient,
    /// 上下文不足。
    ContextInsufficient,
    /// 声明不支持工具调用。
    ToolCallingUnsupported,
    /// 工具调用能力未声明（非严格模式放行）。
    ToolCallingUnknown,
    /// 声明不支持并行工具调用。
    ParallelToolsUnsupported,
    /// 并行工具调用能力未声明（非严格模式放行）。
    ParallelToolsUnknown,
    /// 声明不支持结构化输出。
    StructuredOutputUnsupported,
    /// 结构化输出能力未声明（非严格模式放行）。
    StructuredOutputUnknown,
    /// 缺少本次必需的多模态输入能力。
    ModalityUnsupported,
    /// 推理档位低于本次需求。
    ReasoningBelowNeed,
    /// 推理能力未声明（非严格模式放行）。
    ReasoningUnknown,
    /// 输出单价超过上限。
    CostOverCeiling,
    /// 计费口径未知，无法验证成本上限。
    CostUnknown,
    /// 与目标档位完全一致。
    TierExact,
    /// 与目标档位相邻。
    TierAdjacent,
    /// 与目标档位相差两档。
    TierDistant,
    /// 同档距离下成本更低。
    CostPreferred,
    /// 同成本下上下文更大。
    ContextPreferred,
    /// 前面都打平时按 id 字典序（保证确定性）。
    LexicographicTiebreak,
    /// 用户钉住的模型可用且被选中。
    PinnedCandidate,
    /// 用户钉住的模型不在矩阵里。
    PinnedMissing,
    /// 用户钉住的模型不满足硬约束（如实报告，不静默替换）。
    PinnedConflict,
    /// 没有任何候选满足硬约束。
    NoEligibleCandidate,
}

impl ReasonCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TaskTierMapping => "task_tier_mapping",
            Self::CapabilityVerified => "capability_verified",
            Self::CapabilityUnverified => "capability_unverified",
            Self::ContextSufficient => "context_sufficient",
            Self::ContextInsufficient => "context_insufficient",
            Self::ToolCallingUnsupported => "tool_calling_unsupported",
            Self::ToolCallingUnknown => "tool_calling_unknown",
            Self::ParallelToolsUnsupported => "parallel_tools_unsupported",
            Self::ParallelToolsUnknown => "parallel_tools_unknown",
            Self::StructuredOutputUnsupported => "structured_output_unsupported",
            Self::StructuredOutputUnknown => "structured_output_unknown",
            Self::ModalityUnsupported => "modality_unsupported",
            Self::ReasoningBelowNeed => "reasoning_below_need",
            Self::ReasoningUnknown => "reasoning_unknown",
            Self::CostOverCeiling => "cost_over_ceiling",
            Self::CostUnknown => "cost_unknown",
            Self::TierExact => "tier_exact",
            Self::TierAdjacent => "tier_adjacent",
            Self::TierDistant => "tier_distant",
            Self::CostPreferred => "cost_preferred",
            Self::ContextPreferred => "context_preferred",
            Self::LexicographicTiebreak => "lexicographic_tiebreak",
            Self::PinnedCandidate => "pinned_candidate",
            Self::PinnedMissing => "pinned_missing",
            Self::PinnedConflict => "pinned_conflict",
            Self::NoEligibleCandidate => "no_eligible_candidate",
        }
    }
}

/// 任务类型 × 难度 → 目标档位（确定性表，理由码 `task_tier_mapping`）。
pub fn preferred_tier(task: TaskKind, difficulty: Difficulty) -> ModelTier {
    use Difficulty::{Hard, Light, Standard};
    use TaskKind::{Chat, Code, Long, Reasoning, Tool};
    match (task, difficulty) {
        (Chat, Light) | (Chat, Standard) => ModelTier::Turbo,
        (Chat, Hard) => ModelTier::Balanced,
        (Code, Light) | (Code, Standard) => ModelTier::Balanced,
        (Code, Hard) => ModelTier::Flagship,
        (Reasoning, Light) => ModelTier::Balanced,
        (Reasoning, Standard) | (Reasoning, Hard) => ModelTier::Flagship,
        (Tool, Light) => ModelTier::Turbo,
        (Tool, Standard) => ModelTier::Balanced,
        (Tool, Hard) => ModelTier::Flagship,
        (Long, Light) => ModelTier::Balanced,
        (Long, Standard) | (Long, Hard) => ModelTier::Flagship,
    }
}

/// 档位距离（0 = 完全一致，2 = 最远）。
pub fn tier_distance(a: ModelTier, b: ModelTier) -> u8 {
    fn rank(t: ModelTier) -> u8 {
        match t {
            ModelTier::Turbo => 0,
            ModelTier::Balanced => 1,
            ModelTier::Flagship => 2,
        }
    }
    rank(a).abs_diff(rank(b))
}

/// 逐项评估一个档案是否满足硬约束；`reasons` 累积通过项与拒绝项。
fn evaluate(
    entry: &ModelCapabilityEntry,
    request: &CapabilityRouteRequest,
    reasons: &mut Vec<ReasonCode>,
) -> bool {
    let c = &request.constraints;
    let mut ok = true;

    // 1) 核心事实是否已声明（严格模式当硬门槛；非严格模式只标记）。
    if entry.tier_caps_declared {
        reasons.push(ReasonCode::CapabilityVerified);
    } else {
        reasons.push(ReasonCode::CapabilityUnverified);
        if c.require_declared_tier_caps {
            ok = false;
        }
    }

    // 2) 上下文。只有显式声明的窗口才能据此判定不足；未声明时填入的是档位缺省值，
    //    把它当硬事实会把未知模型错误排除（与 native_tool_calls 的三态纪律一致）。
    // 两个「充分」分支合并成一条布尔式：clippy 的 if_same_then_else 指出的正是
    // 这里并无第二套语义 —— 0 门槛、未声明、已声明且达标，三者都只能推出「充分」。
    if c.min_context_tokens == 0
        || !entry.context_window_declared
        || entry.context_window >= c.min_context_tokens
    {
        reasons.push(ReasonCode::ContextSufficient);
    } else {
        reasons.push(ReasonCode::ContextInsufficient);
        ok = false;
    }

    // 3) 工具 / 并行工具 / 结构化输出（三态：Unsupported 必拒，Unknown 仅严格模式拒）。
    let strict = c.require_declared_tier_caps;
    ok &= tri_state_gate(
        entry.native_tool_calls,
        c.requires_tools,
        ReasonCode::ToolCallingUnsupported,
        ReasonCode::ToolCallingUnknown,
        strict,
        reasons,
    );
    ok &= tri_state_gate(
        entry.parallel_tool_calls,
        c.requires_parallel_tools,
        ReasonCode::ParallelToolsUnsupported,
        ReasonCode::ParallelToolsUnknown,
        strict,
        reasons,
    );
    ok &= tri_state_gate(
        entry.structured_output,
        c.requires_structured_output,
        ReasonCode::StructuredOutputUnsupported,
        ReasonCode::StructuredOutputUnknown,
        strict,
        reasons,
    );

    // 4) 多模态输入是硬约束：没有证据就是不支持（不因非严格模式放行）。
    if !entry.multimodal.satisfies_modalities(c.required_modalities) {
        reasons.push(ReasonCode::ModalityUnsupported);
        ok = false;
    }

    // 5) 推理档位：只有 Hard 难度要求至少 Deep（与 `tier::TierCaps` 准入线一致）。
    if request.difficulty == Difficulty::Hard {
        ok &= reasoning_gate(entry.reasoning, strict, reasons);
    }

    // 6) 成本上限。
    if let Some(ceiling) = c.max_output_usd_per_million {
        match entry.billing.comparable_output_cost() {
            Some(cost) if cost <= ceiling.max(0.0) => {}
            Some(_) => {
                reasons.push(ReasonCode::CostOverCeiling);
                ok = false;
            }
            None => {
                reasons.push(ReasonCode::CostUnknown);
                // 无法验证成本上限时，严格模式拒绝；宽松模式放行但保留理由码。
                if strict {
                    ok = false;
                }
            }
        }
    }

    ok
}

fn tri_state_gate(
    state: CapabilityState,
    required: bool,
    unsupported: ReasonCode,
    unknown: ReasonCode,
    strict: bool,
    reasons: &mut Vec<ReasonCode>,
) -> bool {
    if !required {
        return true;
    }
    match state {
        CapabilityState::Supported => true,
        CapabilityState::Unsupported => {
            reasons.push(unsupported);
            false
        }
        CapabilityState::Unknown => {
            reasons.push(unknown);
            !strict
        }
    }
}

fn reasoning_gate(
    reasoning: ReasoningCapability,
    strict: bool,
    reasons: &mut Vec<ReasonCode>,
) -> bool {
    match reasoning.mode {
        ReasoningMode::Unknown => {
            reasons.push(ReasonCode::ReasoningUnknown);
            !strict
        }
        ReasoningMode::Off => {
            reasons.push(ReasonCode::ReasoningBelowNeed);
            false
        }
        ReasoningMode::Effort | ReasoningMode::EffortAndBudget => {
            if reasoning.supports_effort(ThinkingEffort::Deep) {
                true
            } else {
                reasons.push(ReasonCode::ReasoningBelowNeed);
                false
            }
        }
        ReasoningMode::TokenBudget => {
            if reasoning.max_budget_tokens > 0 {
                true
            } else {
                reasons.push(ReasonCode::ReasoningBelowNeed);
                false
            }
        }
    }
}

/// 排序：档位距离 → 输出成本（低者优先）→ 上下文（大者优先）→ id 字典序。
fn compare_candidates(
    preferred: ModelTier,
) -> impl Fn(&CandidateEvaluation, &CandidateEvaluation) -> Ordering {
    move |a, b| {
        let da = tier_distance(a.tier, preferred);
        let db = tier_distance(b.tier, preferred);
        let cost = |e: &CandidateEvaluation| e.output_cost_usd_per_million.unwrap_or(f64::MAX);
        da.cmp(&db)
            .then_with(|| cost(a).partial_cmp(&cost(b)).unwrap_or(Ordering::Equal))
            .then_with(|| b.context_window.cmp(&a.context_window))
            .then_with(|| a.profile_id.cmp(&b.profile_id))
    }
}

fn selected_reasons(ranked: &[CandidateEvaluation], preferred: ModelTier) -> Vec<ReasonCode> {
    let Some(winner) = ranked.first() else {
        return Vec::new();
    };
    let mut out = vec![match tier_distance(winner.tier, preferred) {
        0 => ReasonCode::TierExact,
        1 => ReasonCode::TierAdjacent,
        _ => ReasonCode::TierDistant,
    }];
    if let Some(runner_up) = ranked.get(1) {
        let winner_distance = tier_distance(winner.tier, preferred);
        let runner_distance = tier_distance(runner_up.tier, preferred);
        if winner_distance == runner_distance {
            let wc = winner.output_cost_usd_per_million.unwrap_or(f64::MAX);
            let rc = runner_up.output_cost_usd_per_million.unwrap_or(f64::MAX);
            if wc < rc {
                out.push(ReasonCode::CostPreferred);
            } else if wc == rc {
                if winner.context_window > runner_up.context_window {
                    out.push(ReasonCode::ContextPreferred);
                } else {
                    out.push(ReasonCode::LexicographicTiebreak);
                }
            }
        }
    }
    out
}

fn dedup(codes: Vec<ReasonCode>) -> Vec<ReasonCode> {
    let mut out = Vec::with_capacity(codes.len());
    for code in codes {
        if !out.contains(&code) {
            out.push(code);
        }
    }
    out
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 0 = 不限并发（能力矩阵的约定值）。
const UNLIMITED_CONCURRENCY: u32 = 0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::registry::ProfileKind;

    fn declared_profile(id: &str, model: &str, tier: ModelTier, caps: TierCaps) -> ModelProfile {
        ModelProfile {
            id: id.into(),
            label: id.into(),
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            api_key: "k".into(),
            api_key_env: String::new(),
            model: model.into(),
            kind: ProfileKind::Cloud,
            builtin: false,
            temperature: 0.7,
            max_tokens: 8192,
            tier,
            tier_caps: caps,
            tier_caps_declared: true,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability: Default::default(),
            deprecated: None,
        }
    }

    fn undeclared_profile(id: &str, model: &str, tier: ModelTier) -> ModelProfile {
        ModelProfile {
            tier_caps_declared: false,
            tier_caps: TierCaps::default(),
            ..declared_profile(id, model, tier, TierCaps::default())
        }
    }

    fn entry(id: &str, tier: ModelTier, context: u32, cost: f64) -> ModelCapabilityEntry {
        let mut e = ModelCapabilityEntry::new(id, "custom", id);
        e.tier = tier;
        e.context_window = context;
        e.context_window_declared = true;
        e.max_output_tokens = 4096;
        e.tier_caps_declared = true;
        e.capabilities_declared = true;
        e.billing = BillingBasis {
            unit: BillingUnit::PerMillionTokens,
            input_per_million_tokens_usd: cost,
            output_per_million_tokens_usd: cost,
            per_request_usd: 0.0,
            source: CostSource::Declared,
        };
        e
    }

    fn request(task: TaskKind, difficulty: Difficulty) -> CapabilityRouteRequest {
        CapabilityRouteRequest {
            task,
            difficulty,
            constraints: RouteConstraints::default(),
            pinned_profile: None,
        }
    }

    // ---------------------------------------------------------- schema 推导

    #[test]
    fn declared_profile_exposes_declared_facts() {
        let mut caps = ModelTier::Flagship.caps();
        caps.context_window = 1_000_000;
        caps.cost_per_m_in = 1.32;
        caps.cost_per_m_out = 3.96;
        caps.max_reasoning = ThinkingEffort::Max;
        let p = declared_profile(
            "deepseek-v4-pro",
            "deepseek-v4-pro",
            ModelTier::Flagship,
            caps,
        );
        let e = ModelCapabilityEntry::from_profile(&p);

        assert_eq!(e.context_window, 1_000_000, "上下文必须来自档案声明");
        assert_eq!(e.max_output_tokens, 8192);
        assert!(e.tier_caps_declared);
        assert_eq!(e.billing.source, CostSource::Declared);
        assert!((e.billing.output_per_million_tokens_usd - 3.96).abs() < 1e-9);
        assert_eq!(e.reasoning.mode, ReasoningMode::Effort);
        assert_eq!(e.reasoning.max_effort, ThinkingEffort::Max);
        assert_eq!(
            e.streaming,
            CapabilityState::Supported,
            "声明 streaming_stable=true 应落为 Supported"
        );
        // 工具能力没有声明入口：必须保持 Unknown，不得猜成支持。
        assert_eq!(e.native_tool_calls, CapabilityState::Unknown);
        assert_eq!(e.concurrency_limit, 0, "0 = 未声明/未知");
    }

    #[test]
    fn undeclared_profile_uses_tier_ceiling_and_marks_unverified() {
        let p = undeclared_profile(
            "deepseek-v4-flash",
            "deepseek-v4-flash",
            ModelTier::Balanced,
        );
        let e = ModelCapabilityEntry::from_profile(&p);

        // 未声明时上下文取档位准入线（与 to_llm_config 同口径），不是 1M。
        assert_eq!(e.context_window, ModelTier::Balanced.caps().context_window);
        assert!(!e.tier_caps_declared);
        assert_eq!(e.billing.source, CostSource::TierCeiling);
        assert_eq!(e.reasoning.mode, ReasoningMode::Unknown);
        assert!(
            !e.multimodal.image,
            "纯文本型号未声明时不得凭空获得图像能力"
        );
    }

    #[test]
    fn undeclared_multimodal_uses_effective_capabilities() {
        let p = undeclared_profile("qwen-vl", "qwen-vl-max", ModelTier::Balanced);
        let e = ModelCapabilityEntry::from_profile(&p);
        assert!(!e.tier_caps_declared);
        assert!(
            e.multimodal.image,
            "名字可保守识别为视觉型号时，未声明档位能力也应保留读图"
        );
    }

    #[test]
    fn local_endpoint_bills_free() {
        let mut p = declared_profile(
            "ollama-local",
            "llama3",
            ModelTier::Balanced,
            ModelTier::Balanced.caps(),
        );
        p.provider = "ollama".into();
        p.base_url = "http://localhost:11434".into();
        let e = ModelCapabilityEntry::from_profile(&p);
        assert_eq!(e.billing.unit, BillingUnit::Free);
        assert_eq!(e.billing.source, CostSource::Free);
        assert_eq!(e.billing.comparable_output_cost(), Some(0.0));
    }

    #[test]
    fn missing_capability_is_not_reported_as_supported() {
        let e = ModelCapabilityEntry::new("x", "custom", "x");
        assert_eq!(e.native_tool_calls, CapabilityState::Unknown);
        assert_eq!(e.structured_output, CapabilityState::Unknown);
        assert_eq!(e.streaming, CapabilityState::Unknown);
        assert_eq!(e.reasoning.mode, ReasoningMode::Unknown);
        assert_eq!(e.billing.unit, BillingUnit::Unknown);
        assert_eq!(e.billing.comparable_output_cost(), None);
        assert!(e.multimodal.text, "文本是唯一保底能力");
    }

    // ---------------------------------------------------------- 档位映射

    #[test]
    fn preferred_tier_table_is_semantic_and_deterministic() {
        assert_eq!(
            preferred_tier(TaskKind::Chat, Difficulty::Light),
            ModelTier::Turbo
        );
        assert_eq!(
            preferred_tier(TaskKind::Code, Difficulty::Light),
            ModelTier::Balanced
        );
        assert_eq!(
            preferred_tier(TaskKind::Reasoning, Difficulty::Standard),
            ModelTier::Flagship
        );
        assert_eq!(
            preferred_tier(TaskKind::Tool, Difficulty::Standard),
            ModelTier::Balanced
        );
        assert_eq!(
            preferred_tier(TaskKind::Long, Difficulty::Hard),
            ModelTier::Flagship
        );
        // 同一输入重复调用必须一致（纯函数）。
        for _ in 0..5 {
            assert_eq!(
                preferred_tier(TaskKind::Code, Difficulty::Hard),
                ModelTier::Flagship
            );
        }
    }

    #[test]
    fn tier_distance_is_symmetric_and_bounded() {
        assert_eq!(tier_distance(ModelTier::Turbo, ModelTier::Turbo), 0);
        assert_eq!(tier_distance(ModelTier::Turbo, ModelTier::Balanced), 1);
        assert_eq!(tier_distance(ModelTier::Turbo, ModelTier::Flagship), 2);
        assert_eq!(
            tier_distance(ModelTier::Flagship, ModelTier::Turbo),
            tier_distance(ModelTier::Turbo, ModelTier::Flagship)
        );
    }

    // ---------------------------------------------------------- 硬约束

    #[test]
    fn context_constraint_excludes_small_windows() {
        let small = entry("small", ModelTier::Balanced, 65_536, 1.0);
        let big = entry("big", ModelTier::Flagship, 1_000_000, 3.9);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(small);
        matrix.insert(big);

        let mut req = request(TaskKind::Long, Difficulty::Standard);
        req.constraints.min_context_tokens = 1_000_000;
        let d = matrix.recommend(&req);

        assert_eq!(d.selected.as_deref(), Some("big"));
        assert!(d.excluded.iter().any(|e| {
            e.profile_id == "small" && e.reasons.contains(&ReasonCode::ContextInsufficient)
        }));
        assert!(!d.reason_codes.contains(&ReasonCode::ContextInsufficient));
    }

    #[test]
    fn modality_constraint_is_hard_even_in_loose_mode() {
        let text_only = entry("text-only", ModelTier::Balanced, 200_000, 1.0);
        let mut vision = entry("vision", ModelTier::Balanced, 200_000, 1.0);
        vision.multimodal.image = true;
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(text_only);
        matrix.insert(vision);

        let mut req = request(TaskKind::Chat, Difficulty::Standard);
        req.constraints.required_modalities.image = true;
        let d = matrix.recommend(&req);

        assert_eq!(d.selected.as_deref(), Some("vision"));
        assert_eq!(d.excluded.len(), 1);
        assert_eq!(d.excluded[0].profile_id, "text-only");
        assert!(d.excluded[0]
            .reasons
            .contains(&ReasonCode::ModalityUnsupported));
    }

    #[test]
    fn tool_constraint_excludes_unsupported_and_flags_unknown() {
        let mut supported = entry("tools-ok", ModelTier::Balanced, 200_000, 1.0);
        supported.native_tool_calls = CapabilityState::Supported;
        let mut unsupported = entry("tools-no", ModelTier::Balanced, 200_000, 1.0);
        unsupported.native_tool_calls = CapabilityState::Unsupported;
        let unknown = entry("tools-unknown", ModelTier::Balanced, 200_000, 1.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(supported);
        matrix.insert(unsupported);
        matrix.insert(unknown);

        let mut req = request(TaskKind::Tool, Difficulty::Standard);
        req.constraints.requires_tools = true;
        let d = matrix.recommend(&req);

        // 宽松模式：Unsupported 必拒；Unknown 放行但带 Unknown 理由。
        assert_eq!(d.selected.as_deref(), Some("tools-ok"));
        assert!(d.ranked.iter().any(|e| e.profile_id == "tools-unknown"
            && e.reasons.contains(&ReasonCode::ToolCallingUnknown)));
        assert!(d.excluded.iter().any(|e| {
            e.profile_id == "tools-no" && e.reasons.contains(&ReasonCode::ToolCallingUnsupported)
        }));
    }

    #[test]
    fn strict_mode_excludes_unknown_tool_capability() {
        let mut supported = entry("tools-ok", ModelTier::Balanced, 200_000, 1.0);
        supported.native_tool_calls = CapabilityState::Supported;
        let unknown = entry("tools-unknown", ModelTier::Balanced, 200_000, 1.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(supported);
        matrix.insert(unknown);

        let mut req = request(TaskKind::Tool, Difficulty::Standard);
        req.constraints.requires_tools = true;
        req.constraints.require_declared_tier_caps = true;
        let d = matrix.recommend(&req);

        assert_eq!(d.selected.as_deref(), Some("tools-ok"));
        assert!(d.excluded.iter().any(|e| e.profile_id == "tools-unknown"));
        assert!(d
            .excluded
            .iter()
            .any(|e| e.reasons.contains(&ReasonCode::ToolCallingUnknown)));
    }

    #[test]
    fn hard_difficulty_requires_deep_reasoning() {
        let mut deep = entry("deep", ModelTier::Flagship, 1_000_000, 3.0);
        deep.reasoning = ReasoningCapability {
            mode: ReasoningMode::Effort,
            max_effort: ThinkingEffort::Deep,
            max_budget_tokens: 0,
        };
        let mut shallow = entry("shallow", ModelTier::Flagship, 1_000_000, 1.0);
        shallow.reasoning = ReasoningCapability {
            mode: ReasoningMode::Effort,
            max_effort: ThinkingEffort::Normal,
            max_budget_tokens: 0,
        };
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(deep);
        matrix.insert(shallow);

        let d = matrix.recommend(&request(TaskKind::Reasoning, Difficulty::Hard));
        assert_eq!(d.selected.as_deref(), Some("deep"));
        assert!(d.excluded.iter().any(|e| {
            e.profile_id == "shallow" && e.reasons.contains(&ReasonCode::ReasoningBelowNeed)
        }));
    }

    #[test]
    fn cost_ceiling_excludes_expensive_and_unknown_is_conservative_in_strict_mode() {
        let cheap = entry("cheap", ModelTier::Balanced, 200_000, 1.5);
        let pricey = entry("pricey", ModelTier::Balanced, 200_000, 30.0);
        let mut unknown = ModelCapabilityEntry::new("unknown", "custom", "unknown");
        unknown.tier = ModelTier::Balanced;
        unknown.context_window = 200_000;
        unknown.tier_caps_declared = true;
        unknown.capabilities_declared = true;
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(cheap);
        matrix.insert(pricey);
        matrix.insert(unknown);

        let mut req = request(TaskKind::Chat, Difficulty::Standard);
        req.constraints.max_output_usd_per_million = Some(5.0);
        let d = matrix.recommend(&req);
        assert_eq!(
            d.selected.as_deref(),
            Some("cheap"),
            "未知成本在宽松模式放行"
        );
        assert!(d.excluded.iter().any(|e| {
            e.profile_id == "pricey" && e.reasons.contains(&ReasonCode::CostOverCeiling)
        }));

        let mut strict = req;
        strict.constraints.require_declared_tier_caps = true;
        let d = matrix.recommend(&strict);
        assert!(
            d.excluded
                .iter()
                .any(|e| e.profile_id == "unknown" && e.reasons.contains(&ReasonCode::CostUnknown)),
            "严格模式下无法验证成本必须拒绝"
        );
    }

    // ---------------------------------------------------------- 排序与理由

    #[test]
    fn ranking_prefers_exact_tier_then_lower_cost() {
        // Balanced 任务：balanced 优先于 turbo（距离 1）与 flagship（距离 1），
        // 同距离下价格低者优先；价格相同则上下文大者优先；都相同则 id 字典序。
        let balanced_cheap = entry("balanced-cheap", ModelTier::Balanced, 100_000, 2.0);
        let balanced_pricey = entry("balanced-pricey", ModelTier::Balanced, 500_000, 9.0);
        let turbo = entry("turbo", ModelTier::Turbo, 50_000, 1.0);
        let flagship = entry("flagship", ModelTier::Flagship, 1_000_000, 4.0);
        let mut matrix = CapabilityMatrix::default();
        for e in [balanced_cheap, balanced_pricey, turbo, flagship] {
            matrix.insert(e);
        }

        let d = matrix.recommend(&request(TaskKind::Code, Difficulty::Standard));
        let ids: Vec<&str> = d.ranked.iter().map(|e| e.profile_id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["balanced-cheap", "balanced-pricey", "turbo", "flagship"],
            "同档优先、同档内便宜优先，其余按档位距离"
        );
        assert_eq!(d.selected.as_deref(), Some("balanced-cheap"));
        assert!(d.reason_codes.contains(&ReasonCode::TierExact));
        assert!(d.reason_codes.contains(&ReasonCode::CostPreferred));
    }

    #[test]
    fn ranking_is_deterministic_for_identical_candidates() {
        let a = entry("aaa", ModelTier::Balanced, 100_000, 2.0);
        let b = entry("bbb", ModelTier::Balanced, 100_000, 2.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(b);
        matrix.insert(a);

        let d1 = matrix.recommend(&request(TaskKind::Code, Difficulty::Standard));
        let d2 = matrix.recommend(&request(TaskKind::Code, Difficulty::Standard));
        assert_eq!(d1, d2, "同输入必须同输出");
        assert_eq!(d1.selected.as_deref(), Some("aaa"), "打平时按 id 字典序");
        assert!(d1.reason_codes.contains(&ReasonCode::LexicographicTiebreak));
    }

    #[test]
    fn pinned_candidate_wins_when_eligible() {
        let a = entry("a", ModelTier::Balanced, 200_000, 2.0);
        let b = entry("b", ModelTier::Flagship, 1_000_000, 1.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(a);
        matrix.insert(b);

        let mut req = request(TaskKind::Code, Difficulty::Hard);
        req.pinned_profile = Some("a".into());
        let d = matrix.recommend(&req);

        assert_eq!(d.selected.as_deref(), Some("a"));
        assert!(d.reason_codes.contains(&ReasonCode::PinnedCandidate));
        // 钉住不等于"绕过硬约束"：它必须真的通过评估。
        assert!(d.ranked.iter().any(|e| e.profile_id == "a"));
    }

    #[test]
    fn pinned_conflict_is_reported_not_silently_replaced() {
        let pinned = entry("pinned-small", ModelTier::Turbo, 16_384, 0.5);
        let fallback = entry("fallback-big", ModelTier::Flagship, 1_000_000, 4.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(pinned);
        matrix.insert(fallback);

        let mut req = request(TaskKind::Long, Difficulty::Standard);
        req.constraints.min_context_tokens = 1_000_000;
        req.pinned_profile = Some("pinned-small".into());
        let d = matrix.recommend(&req);

        assert_eq!(d.selected, None, "钉住模型不满足约束时不得回退到自动选择");
        assert!(d.reason_codes.contains(&ReasonCode::PinnedConflict));
        // 有其它可用候选，只是被用户钉住的模型冲突：不能谎报「无候选」。
        assert!(!d.reason_codes.contains(&ReasonCode::NoEligibleCandidate));
        assert!(d.excluded.iter().any(|e| e.profile_id == "pinned-small"));
    }

    #[test]
    fn pinned_missing_is_reported() {
        let a = entry("a", ModelTier::Balanced, 200_000, 1.0);
        let mut matrix = CapabilityMatrix::default();
        matrix.insert(a);

        let mut req = request(TaskKind::Chat, Difficulty::Light);
        req.pinned_profile = Some("ghost".into());
        let d = matrix.recommend(&req);

        assert_eq!(d.selected, None);
        assert!(d.reason_codes.contains(&ReasonCode::PinnedMissing));
    }

    #[test]
    fn no_candidates_yields_structured_failure() {
        let matrix = CapabilityMatrix::default();
        let d = matrix.recommend(&request(TaskKind::Chat, Difficulty::Light));
        assert_eq!(d.selected, None);
        assert!(d.ranked.is_empty());
        assert!(d.reason_codes.contains(&ReasonCode::NoEligibleCandidate));
    }

    // ---------------------------------------------------------- 稳定性守卫

    #[test]
    fn reason_codes_are_stable_strings() {
        assert_eq!(ReasonCode::TaskTierMapping.as_str(), "task_tier_mapping");
        assert_eq!(ReasonCode::PinnedConflict.as_str(), "pinned_conflict");
        assert_eq!(
            ReasonCode::NoEligibleCandidate.as_str(),
            "no_eligible_candidate"
        );
        assert_eq!(
            ReasonCode::ContextInsufficient.as_str(),
            "context_insufficient"
        );
        assert_eq!(ReasonCode::CostOverCeiling.as_str(), "cost_over_ceiling");
        assert_eq!(ReasoningMode::Unknown.as_str(), "unknown");
        assert_eq!(BillingUnit::PerMillionTokens.as_str(), "per_million_tokens");
        assert_eq!(CostSource::TierCeiling.as_str(), "tier_ceiling");
        assert_eq!(Difficulty::Hard.as_str(), "hard");
    }
}
