//! 模型接入元数据与实测证据。档案仍由 `models.json` 管理；本模块只保存
//! 版本、计费与探针证据，不复制端点或模型名，也不按模型名推断能力。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::model::capability_contract::ModelCapabilityContract;
use crate::model::registry::{ModelCapabilities, ModelProfile};

pub const MODEL_ACCESS_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_PROBE_TTL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProbeState {
    Supported,
    Unsupported,
    #[default]
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProbeFailure {
    #[default]
    None,
    ExplicitUnsupported,
    AuthOrQuota,
    NetworkOrGateway,
    InvalidResponse,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProbeUsage {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub total_tokens: Option<u32>,
    pub cached_input_tokens: Option<u32>,
    pub reasoning_tokens: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProbeEvidence {
    pub probed_at_ms: u64,
    pub request_summary: String,
    pub http_status: Option<u16>,
    pub provider_code: Option<String>,
    pub duration_ms: Option<u64>,
    pub sample: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProbeObservation {
    pub state: ProbeState,
    pub failure: ProbeFailure,
    pub evidence: ProbeEvidence,
    pub detail: String,
    pub accepted_value: Option<String>,
    pub usage: Option<ProbeUsage>,
    pub first_token_ms: Option<u64>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ModelProbeReport {
    pub fingerprint: String,
    pub requested_model: String,
    pub actual_model: Option<String>,
    pub routed_to_other_model: Option<bool>,
    pub text: ProbeObservation,
    #[serde(default)]
    pub capabilities: BTreeMap<String, ProbeObservation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PriceWindow {
    pub timezone: String,
    pub start_minute: u16,
    pub end_minute: u16,
    pub input_per_million: f64,
    pub output_per_million: f64,
    pub cache_read_per_million: Option<f64>,
    pub cache_write_per_million: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PricingDeclaration {
    pub currency: String,
    pub input_per_million: Option<f64>,
    pub output_per_million: Option<f64>,
    pub cache_read_per_million: Option<f64>,
    pub cache_write_per_million: Option<f64>,
    #[serde(default)]
    pub windows: Vec<PriceWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelAccessRecord {
    pub schema_version: u32,
    pub revision: String,
    pub quantization: String,
    #[serde(default = "default_probe_ttl_secs")]
    pub probe_ttl_secs: u64,
    #[serde(default)]
    pub pricing: PricingDeclaration,
    /// 仅表示“接入时探测这些候选”，不是支持声明。
    #[serde(default)]
    pub probe_candidates: BTreeSet<String>,
    #[serde(default)]
    pub probe: Option<ModelProbeReport>,
}

const fn default_probe_ttl_secs() -> u64 {
    DEFAULT_PROBE_TTL_SECS
}

impl Default for ModelAccessRecord {
    fn default() -> Self {
        Self {
            schema_version: MODEL_ACCESS_SCHEMA_VERSION,
            revision: String::new(),
            quantization: String::new(),
            probe_ttl_secs: DEFAULT_PROBE_TTL_SECS,
            pricing: PricingDeclaration::default(),
            probe_candidates: BTreeSet::new(),
            probe: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelAccessStore {
    #[serde(default)]
    pub profiles: BTreeMap<String, ModelAccessRecord>,
}

pub fn validate_profile(
    profile: &ModelProfile,
    access: &ModelAccessRecord,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut require = |field: &str, code: &str, message: &str, invalid: bool| {
        if invalid {
            issues.push(ValidationIssue {
                field: field.into(),
                code: code.into(),
                message: message.into(),
            });
        }
    };
    for (field, value) in [
        ("id", profile.id.as_str()),
        ("provider", profile.provider.as_str()),
        ("model", profile.model.as_str()),
    ] {
        require(field, "required", "不能为空", value.trim().is_empty());
    }
    let valid_url = reqwest::Url::parse(profile.base_url.trim())
        .ok()
        .is_some_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        });
    require(
        "base_url",
        "invalid_url",
        "必须是不带内嵌凭据的 HTTP(S) URL",
        !valid_url,
    );
    require(
        "access.schema_version",
        "unsupported_schema",
        "接入契约版本不受支持",
        access.schema_version != MODEL_ACCESS_SCHEMA_VERSION,
    );
    let revision_ok = access
        .revision
        .strip_prefix("weights-sha256:")
        .is_some_and(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        || access
            .revision
            .strip_prefix("provider:")
            .is_some_and(|value| !value.trim().is_empty())
        || access
            .revision
            .strip_prefix("surrogate:")
            .is_some_and(|value| !value.trim().is_empty());
    require(
        "revision",
        "invalid_revision",
        "必须是 provider:、weights-sha256: 或 surrogate: 开头的显式版本",
        !revision_ok,
    );
    require(
        "quantization",
        "unknown_quantization",
        "缓存身份要求显式量化语义，不能是 unknown/unavailable",
        access.quantization.trim().is_empty()
            || matches!(
                access.quantization.trim().to_ascii_lowercase().as_str(),
                "unknown" | "unavailable"
            ),
    );
    let context = &profile.capability.context;
    require(
        "context.default_tokens",
        "required",
        "默认窗口必须大于 0",
        context.default_tokens == 0,
    );
    require(
        "context.max_tokens",
        "inconsistent_window",
        "最大窗口不得小于默认窗口",
        context.max_tokens < context.default_tokens,
    );
    require(
        "context.max_output_tokens",
        "required",
        "输出上限必须大于 0",
        context.max_output_tokens == 0,
    );
    require(
        "probe_ttl_secs",
        "out_of_range",
        "证据有效期须在 60 秒到 7 天之间",
        !(60..=7 * 24 * 60 * 60).contains(&access.probe_ttl_secs),
    );
    let prices = access
        .pricing
        .input_per_million
        .into_iter()
        .chain(access.pricing.output_per_million)
        .chain(access.pricing.cache_read_per_million)
        .chain(access.pricing.cache_write_per_million)
        .chain(access.pricing.windows.iter().flat_map(|window| {
            [
                Some(window.input_per_million),
                Some(window.output_per_million),
                window.cache_read_per_million,
                window.cache_write_per_million,
            ]
            .into_iter()
            .flatten()
        }));
    for price in prices {
        require(
            "pricing",
            "invalid_price",
            "价格必须是非负有限数值",
            !price.is_finite() || price < 0.0,
        );
    }
    for window in &access.pricing.windows {
        require(
            "pricing.windows",
            "invalid_window",
            "分时价格必须包含时区，起止分钟须在 0..1440 内且不同",
            window.timezone.trim().is_empty()
                || window.start_minute >= 1440
                || window.end_minute >= 1440
                || window.start_minute == window.end_minute,
        );
    }
    issues
}

pub fn access_fingerprint(profile: &ModelProfile, access: &ModelAccessRecord) -> String {
    use sha2::Digest;
    let mut metadata = access.clone();
    metadata.probe = None;
    let canonical = serde_json::to_vec(&(
        &profile.id,
        &profile.provider,
        &profile.base_url,
        &profile.model,
        profile.wire_api,
        &profile.capabilities,
        &profile.capability,
        &metadata,
    ))
    .unwrap_or_default();
    format!("{:x}", sha2::Sha256::digest(canonical))
}

impl ModelAccessRecord {
    pub fn is_fresh(&self, profile: &ModelProfile, now_ms: u64) -> bool {
        let Some(report) = &self.probe else {
            return false;
        };
        let at = report.text.evidence.probed_at_ms;
        at > 0
            && now_ms >= at
            && now_ms.saturating_sub(at) <= self.probe_ttl_secs.saturating_mul(1000)
            && report.fingerprint == access_fingerprint(profile, self)
    }

    pub fn connected(&self, profile: &ModelProfile, now_ms: u64) -> bool {
        self.is_fresh(profile, now_ms)
            && self
                .probe
                .as_ref()
                .is_some_and(|report| report.text.state == ProbeState::Supported)
    }

    pub fn observation<'a>(
        &'a self,
        profile: &ModelProfile,
        key: &str,
        now_ms: u64,
    ) -> Option<&'a ProbeObservation> {
        if !self.is_fresh(profile, now_ms) {
            return None;
        }
        let report = self.probe.as_ref()?;
        if key == "text" {
            Some(&report.text)
        } else {
            report.capabilities.get(key)
        }
    }

    pub fn apply_observed_modalities(
        &self,
        profile: &ModelProfile,
        caps: &mut ModelCapabilities,
        now_ms: u64,
    ) {
        for (key, target) in [
            ("image_input", &mut caps.image_input),
            ("image_output", &mut caps.image_output),
            ("audio_input", &mut caps.audio_input),
            ("audio_output", &mut caps.audio_output),
            ("video_output", &mut caps.video_output),
        ] {
            match self
                .observation(profile, key, now_ms)
                .map(|observation| observation.state)
            {
                Some(ProbeState::Supported) => *target = true,
                Some(ProbeState::Unsupported) => *target = false,
                Some(ProbeState::Unverified) | None => {}
            }
        }
    }

    pub fn runtime_contract(
        &self,
        profile: &ModelProfile,
        declared: &ModelCapabilityContract,
        now_ms: u64,
    ) -> ModelCapabilityContract {
        let mut contract = declared.clone();
        let efforts = declared
            .thinking
            .efforts
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for effort in efforts {
            match self.observation(profile, &format!("thinking.{effort}"), now_ms) {
                Some(observation) if observation.state == ProbeState::Supported => {
                    if let (Some(mapping), Some(value)) = (
                        contract.thinking.efforts.get_mut(&effort),
                        observation
                            .accepted_value
                            .as_ref()
                            .filter(|value| !value.is_empty()),
                    ) {
                        mapping.effort = Some(value.clone());
                    }
                }
                Some(observation) if observation.state == ProbeState::Unsupported => {
                    contract.thinking.efforts.remove(&effort);
                }
                _ => {}
            }
        }
        match self
            .observation(profile, "cache_breakpoints", now_ms)
            .map(|observation| observation.state)
        {
            Some(ProbeState::Supported) => {
                contract.cache.semantics =
                    crate::model::capability_contract::CacheSemantics::ExplicitBreakpoints
            }
            Some(ProbeState::Unsupported) => {
                contract.cache.semantics =
                    crate::model::capability_contract::CacheSemantics::Disabled
            }
            Some(ProbeState::Unverified) | None => {}
        }
        contract
    }

    pub fn pairing_contract(
        &self,
        profile: &ModelProfile,
        declared: &ModelCapabilityContract,
        now_ms: u64,
    ) -> ModelCapabilityContract {
        let mut contract = ModelCapabilityContract {
            context: declared.context.clone(),
            ..Default::default()
        };
        for (effort, declared_mapping) in &declared.thinking.efforts {
            if let Some(observation) = self
                .observation(profile, &format!("thinking.{effort}"), now_ms)
                .filter(|observation| observation.state == ProbeState::Supported)
            {
                let mut mapping = declared_mapping.clone();
                if let Some(value) = observation
                    .accepted_value
                    .as_ref()
                    .filter(|value| !value.is_empty())
                {
                    mapping.effort = Some(value.clone());
                }
                contract.thinking.efforts.insert(effort.clone(), mapping);
            }
        }
        if !contract.thinking.efforts.is_empty() {
            contract.thinking.protocol = declared.thinking.protocol;
            contract.thinking.reasoning_billing = declared.thinking.reasoning_billing;
        }
        contract.cache.semantics = match self
            .observation(profile, "cache_breakpoints", now_ms)
            .map(|observation| observation.state)
        {
            Some(ProbeState::Supported) => {
                crate::model::capability_contract::CacheSemantics::ExplicitBreakpoints
            }
            Some(ProbeState::Unsupported) => {
                crate::model::capability_contract::CacheSemantics::Disabled
            }
            Some(ProbeState::Unverified) | None => {
                crate::model::capability_contract::CacheSemantics::Unknown
            }
        };
        contract
    }
}

impl ModelAccessRecord {
    /// 配对层只消费新鲜实测：未测/失败/过期都是 Unknown，不能借表单声明放行。
    pub fn apply_to_capability_entry(
        &self,
        profile: &ModelProfile,
        entry: &mut crate::model::capability_matrix::ModelCapabilityEntry,
        now_ms: u64,
    ) {
        use crate::model::cap::CapabilityState;
        let state = |key: &str| match self
            .observation(profile, key, now_ms)
            .map(|observation| observation.state)
        {
            Some(ProbeState::Supported) => CapabilityState::Supported,
            Some(ProbeState::Unsupported) => CapabilityState::Unsupported,
            Some(ProbeState::Unverified) | None => CapabilityState::Unknown,
        };
        entry.native_tool_calls = state("tool_calls");
        entry.parallel_tool_calls = state("parallel_tool_calls");
        entry.structured_output = state("strict_schema");
        entry.multimodal.text = self
            .observation(profile, "text", now_ms)
            .is_some_and(|observation| observation.state == ProbeState::Supported);
        entry.multimodal.image = self
            .observation(profile, "image_input", now_ms)
            .is_some_and(|observation| observation.state == ProbeState::Supported);
        entry.multimodal.audio = self
            .observation(profile, "audio_input", now_ms)
            .is_some_and(|observation| observation.state == ProbeState::Supported);
        entry.multimodal.video = self
            .observation(profile, "video_input", now_ms)
            .is_some_and(|observation| observation.state == ProbeState::Supported);
        let pairing = self.pairing_contract(profile, &profile.capability, now_ms);
        entry.reasoning.max_effort = [
            crate::model::thinking::ThinkingEffort::Max,
            crate::model::thinking::ThinkingEffort::XHigh,
            crate::model::thinking::ThinkingEffort::Deep,
            crate::model::thinking::ThinkingEffort::Normal,
        ]
        .into_iter()
        .find(|effort| pairing.thinking.supports(*effort))
        .unwrap_or(crate::model::thinking::ThinkingEffort::Off);
        entry.reasoning.mode =
            if entry.reasoning.max_effort == crate::model::thinking::ThinkingEffort::Off {
                crate::model::capability_matrix::ReasoningMode::Off
            } else {
                crate::model::capability_matrix::ReasoningMode::Effort
            };
        if let (Some(input), Some(output)) = (
            self.pricing.input_per_million,
            self.pricing.output_per_million,
        ) {
            if !self.pricing.currency.trim().is_empty() {
                entry.billing = crate::model::capability_matrix::BillingBasis {
                    unit: crate::model::capability_matrix::BillingUnit::PerMillionTokens,
                    input_per_million_tokens_usd: input,
                    output_per_million_tokens_usd: output,
                    per_request_usd: 0.0,
                    source: crate::model::capability_matrix::CostSource::Declared,
                };
            }
        }
    }
}

pub fn store_path() -> std::path::PathBuf {
    crate::persistence::config::Config::config_dir().join("model_access.json")
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn record_for(profile_id: &str) -> Option<ModelAccessRecord> {
    ModelAccessStore::load_from(&store_path())
        .ok()?
        .profiles
        .get(profile_id)
        .cloned()
}

impl ModelAccessStore {
    pub fn load_from(path: &std::path::Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(&raw)
                .map_err(|error| format!("解析接入证据 {} 失败：{error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("读取接入证据 {} 失败：{error}", path.display())),
        }
    }

    pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建接入证据目录 {} 失败：{error}", parent.display()))?;
        }
        let raw = serde_json::to_string_pretty(self)
            .map_err(|error| format!("序列化接入证据失败：{error}"))?;
        crate::persistence::write_json_atomic(path, &raw)
            .map_err(|error| format!("保存接入证据 {} 失败：{error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::capability_contract::{CacheSemantics, ThinkingProtocol};
    use crate::model::registry::ProfileKind;
    use crate::model::tier::{ModelTier, TierCaps};
    use crate::model::wire::WireApi;

    const MOCK_BASE_URL: &str = "http://localhost:18080/v1";

    fn profile() -> ModelProfile {
        ModelProfile {
            id: "p".into(),
            label: "P".into(),
            provider: "custom".into(),
            base_url: MOCK_BASE_URL.into(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "m".into(),
            kind: ProfileKind::Custom,
            builtin: false,
            temperature: 0.0,
            max_tokens: 16,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: WireApi::Chat,
            capabilities: ModelCapabilities {
                declared: true,
                text: true,
                image_input: true,
                ..Default::default()
            },
            capability: ModelCapabilityContract {
                context: crate::model::capability_contract::ContextCapability {
                    default_tokens: 4096,
                    max_tokens: 8192,
                    max_output_tokens: 256,
                    ..Default::default()
                },
                ..Default::default()
            },
            deprecated: None,
        }
    }

    fn access() -> ModelAccessRecord {
        ModelAccessRecord {
            revision: "provider:2026-11-08".into(),
            quantization: "provider-managed".into(),
            ..Default::default()
        }
    }

    fn observation(state: ProbeState, failure: ProbeFailure) -> ProbeObservation {
        ProbeObservation {
            state,
            failure,
            evidence: ProbeEvidence {
                probed_at_ms: 1_000,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn validation_requires_identity_and_a_consistent_window() {
        let mut p = profile();
        let mut a = access();
        assert!(validate_profile(&p, &a).is_empty());
        a.revision.clear();
        a.quantization = "unknown".into();
        p.capability.context.max_tokens = 1024;
        let issues = validate_profile(&p, &a);
        for field in ["revision", "quantization", "context.max_tokens"] {
            assert!(
                issues.iter().any(|issue| issue.field == field),
                "missing {field}: {issues:?}"
            );
        }
    }

    #[test]
    fn text_success_is_connected_only_with_a_matching_unexpired_fingerprint() {
        let p = profile();
        let mut a = access();
        a.probe = Some(ModelProbeReport {
            fingerprint: access_fingerprint(&p, &a),
            text: observation(ProbeState::Supported, ProbeFailure::None),
            ..Default::default()
        });
        assert!(a.connected(&p, 2_000));
        assert!(!a.connected(&p, 1_000 + DEFAULT_PROBE_TTL_SECS * 1000 + 1));
        let mut changed = p.clone();
        changed.model = "other".into();
        assert!(!a.connected(&changed, 2_000));
    }

    #[test]
    fn network_failure_is_unverified_not_unsupported() {
        let p = profile();
        let mut a = access();
        a.probe = Some(ModelProbeReport {
            fingerprint: access_fingerprint(&p, &a),
            text: observation(ProbeState::Unverified, ProbeFailure::Skipped),
            capabilities: BTreeMap::from([(
                "image_input".into(),
                observation(ProbeState::Unverified, ProbeFailure::NetworkOrGateway),
            )]),
            ..Default::default()
        });
        let mut caps = ModelCapabilities {
            declared: true,
            text: true,
            image_input: true,
            ..Default::default()
        };
        a.apply_observed_modalities(&p, &mut caps, 2_000);
        assert!(caps.image_input, "网络故障不得覆盖声明成不支持");
        assert_eq!(
            a.observation(&p, "image_input", 2_000).unwrap().state,
            ProbeState::Unverified
        );
    }

    #[test]
    fn fresh_measurement_wins_and_expired_measurement_falls_back() {
        let p = profile();
        let mut a = access();
        a.probe = Some(ModelProbeReport {
            fingerprint: access_fingerprint(&p, &a),
            text: observation(ProbeState::Unverified, ProbeFailure::Skipped),
            capabilities: BTreeMap::from([(
                "image_input".into(),
                observation(ProbeState::Unsupported, ProbeFailure::ExplicitUnsupported),
            )]),
            ..Default::default()
        });
        let mut caps = ModelCapabilities {
            declared: true,
            text: true,
            image_input: true,
            ..Default::default()
        };
        a.apply_observed_modalities(&p, &mut caps, 2_000);
        assert!(!caps.image_input);
        caps.image_input = true;
        a.apply_observed_modalities(&p, &mut caps, 1_000 + DEFAULT_PROBE_TTL_SECS * 1000 + 1);
        assert!(caps.image_input);
    }

    #[test]
    fn pairing_contract_uses_only_fresh_measurements() {
        let p = profile();
        let mut declared = p.capability.clone();
        declared.thinking.protocol = ThinkingProtocol::ReasoningEffort;
        declared.thinking.efforts.insert(
            "normal".into(),
            crate::model::capability_contract::ThinkingEffortMapping {
                effort: Some("low".into()),
                budget_tokens: None,
            },
        );
        declared.cache.semantics = CacheSemantics::ExplicitBreakpoints;
        let mut a = access();
        a.probe = Some(ModelProbeReport {
            fingerprint: access_fingerprint(&p, &a),
            text: observation(ProbeState::Unverified, ProbeFailure::Skipped),
            capabilities: BTreeMap::from([
                (
                    "thinking.normal".into(),
                    ProbeObservation {
                        accepted_value: Some("low".into()),
                        ..observation(ProbeState::Supported, ProbeFailure::None)
                    },
                ),
                (
                    "cache_breakpoints".into(),
                    observation(ProbeState::Unverified, ProbeFailure::NetworkOrGateway),
                ),
            ]),
            ..Default::default()
        });
        let runtime = a.runtime_contract(&p, &declared, 2_000);
        assert_eq!(runtime.cache.semantics, CacheSemantics::ExplicitBreakpoints);
        let pairing = a.pairing_contract(&p, &declared, 2_000);
        assert!(pairing
            .thinking
            .supports(crate::model::thinking::ThinkingEffort::Normal));
        assert_eq!(pairing.cache.semantics, CacheSemantics::Unknown);
    }

    #[test]
    fn store_roundtrip_preserves_evidence_without_credentials() {
        let dir = std::env::temp_dir().join(format!("mgt-access-{}", uuid::Uuid::new_v4()));
        let path = dir.join("model_access.json");
        let mut store = ModelAccessStore::default();
        store.profiles.insert("p".into(), access());
        store.save_to(&path).unwrap();
        let loaded = ModelAccessStore::load_from(&path).unwrap();
        assert_eq!(loaded, store);
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("api_key"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
