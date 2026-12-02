//! GuardContract v1 — validated decision reuse for Marguerite.
//!
//! This module is a **pure contract layer**, not a cache. It does not store or
//! retrieve decisions: `core::agent::BloomDecisionCache` remains the single
//! owner of the decision payload (`CachedDecision`). `verify_guard` only answers
//! one question — "may this previously resolved decision be reused right now?".
//!
//! Design constraints (see docs/design/2026-11-06-decision-reuse-refactor.md):
//! - Reuse of existing components instead of a parallel EDG store (dual-implementation drift).
//! - Fail-closed: any failing guard falls back to the original reasoning actor.
//! - Byte-level fingerprints, never semantic similarity. A semantic hit must be
//!   labelled `SemanticHit` by its caller and is NEVER produced here.
//! - Model provider/model/revision/quantization/context are part of the exact
//!   environment. Any change or unknown identity is `ModelDrift`, never a
//!   same-family or approximate reuse.
//! - A `CallbackBypass` certificate proves only that the reasoning callback was
//!   omitted; it does NOT prove the stored action was semantically correct.
//! - Deterministic, zero IO, zero LLM, zero network. Fully unit-testable.
//!
//! Cross-language note: the FNV-1a 64 digest below is deliberately implemented
//! with the standard library only, so the Python reference implementation in
//! `scripts/guard_contract_reference.py` computes byte-identical fingerprints.
//! Comments are in English for the same reason.
//!
//! PRODUCTION WIRING: `harness::edg::EdgController` calls this guard before the
//! Ensemble model path. Persistent storage and usage reconciliation live in
//! `harness::edg`; this module remains pure and performs no IO or LLM calls.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Schema version of this contract. Bump only with a migration.
///
/// v2 (2026-12-02, harnessmm D1 §3.4): `GuardSpec`/`Receipt` each gain an
/// `action_params_hash` binding the *concrete* parameter values, and
/// `verify_guard` compares it right after `args_schema_hash` (see
/// `MissReason::ParamsDrift`). v1 specs (`schema_version = 1`) fail closed
/// with `VersionDrift`; there is no silent compatibility path.
pub const GUARD_SCHEMA_VERSION: u32 = 2;

/// FNV-1a 64-bit digest rendered as 16 lowercase hex chars.
/// Both Rust and Python implementations must produce identical output.
pub fn fnv1a64_hex(input: &str) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

/// Exact identity of the model that produced a cached decision.
///
/// `revision` is deliberately prefixed: `weights-sha256:<64 lowercase hex>` is
/// the strongest identifier, `provider:<version>` is a provider-declared
/// version, and `surrogate:<stable-id>` is an explicitly weaker substitute.
/// Unknown revision or quantization is not reusable. Context values are strings
/// so numeric formatting is part of the exact caller-owned contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelIdentity {
    pub provider: String,
    pub model: String,
    pub revision: String,
    pub quantization: String,
    pub context: BTreeMap<String, String>,
}

impl ModelIdentity {
    pub fn is_complete(&self) -> bool {
        if self.provider.trim().is_empty()
            || self.model.trim().is_empty()
            || self.quantization.trim().is_empty()
            || matches!(
                self.quantization.to_ascii_lowercase().as_str(),
                "unknown" | "unavailable"
            )
        {
            return false;
        }
        let revision_ok = self
            .revision
            .strip_prefix("weights-sha256:")
            .map(|value| {
                value.len() == 64
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
            .or_else(|| {
                self.revision
                    .strip_prefix("provider:")
                    .map(|value| !value.is_empty())
            })
            .or_else(|| {
                self.revision
                    .strip_prefix("surrogate:")
                    .map(|value| !value.is_empty())
            })
            .unwrap_or(false);
        let context_ok = ["context_window", "max_tokens", "thinking", "wire_api"]
            .iter()
            .all(|key| {
                self.context
                    .get(*key)
                    .is_some_and(|value| !value.is_empty())
            })
            && self
                .context
                .get("context_window")
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|value| value > 0)
            && self
                .context
                .get("max_tokens")
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|value| value > 0);
        revision_ok && context_ok
    }
}

fn push_fingerprint_field(canonical: &mut String, key: &str, value: &str) {
    canonical.push_str(key);
    canonical.push('=');
    canonical.push_str(&value.len().to_string());
    canonical.push(':');
    canonical.push_str(value);
    canonical.push('\n');
}

/// Environment fingerprint over exact model identity, key-sorted tool/plugin
/// versions and a caller-supplied workspace digest. Length-prefixed values avoid
/// delimiter ambiguity; model/context changes therefore change the fingerprint.
pub fn env_fingerprint(
    tool_versions: &BTreeMap<String, String>,
    workspace_digest: &str,
    model_identity: &ModelIdentity,
) -> String {
    let mut canonical = String::new();
    for (key, value) in tool_versions {
        push_fingerprint_field(&mut canonical, &format!("tool.{key}"), value);
    }
    for (key, value) in [
        ("provider", &model_identity.provider),
        ("model", &model_identity.model),
        ("revision", &model_identity.revision),
        ("quantization", &model_identity.quantization),
    ] {
        push_fingerprint_field(&mut canonical, &format!("model.{key}"), value);
    }
    for (key, value) in &model_identity.context {
        push_fingerprint_field(&mut canonical, &format!("model.context.{key}"), value);
    }
    push_fingerprint_field(&mut canonical, "workspace.digest", workspace_digest);
    fnv1a64_hex(&canonical)
}

/// Byte-level digest of the deterministic serialization of an argument schema.
/// The caller owns serialization stability (sorted keys, fixed whitespace,
/// fixed numeric format). This function deliberately does NO semantic
/// normalisation: semantic equality with different bytes is a cache miss.
pub fn args_schema_hash(schema_json: &str) -> String {
    fnv1a64_hex(schema_json)
}

/// Which action hazards may ever be auto-reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HazardClass {
    ReadOnly,
    IdempotentWrite,
    Destructive,
    NetworkSideEffect,
    Credentialed,
}

/// Cache isolation domain. Defaults to Personal; cross-domain reuse is a miss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IsolationScope {
    #[default]
    Personal,
    Org,
    Community,
}

/// What to do when a guard does not pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fallback {
    /// Return control to the original reasoning actor (fail-closed).
    InvokeActor,
    /// Only surface the node as a reference case; never auto-execute.
    RecommendOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardDecision {
    Reuse,
    Miss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissReason {
    None,
    NewEvidence,
    SelectorAbstain,
    Expired,
    HazardBlocked,
    ScopeMismatch,
    LowConfidence,
    ModelDrift,
    EnvDrift,
    SchemaDrift,
    /// v2: the concrete parameter values differ (see `action_params_hash`).
    /// Shape drift is `SchemaDrift`; value drift is `ParamsDrift`.
    ParamsDrift,
    VersionDrift,
}

/// The three hit kinds are mutually exclusive and MUST NOT be summed together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitKind {
    ExactHit,
    SemanticHit,
    CallbackBypass,
    None,
}

/// Metadata attached to one `BloomDecisionCache::CachedDecision` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardSpec {
    pub schema_version: u32,
    pub node_id: String,
    /// Digest of the literal intent text (byte-exact).
    pub intent_fingerprint: String,
    /// Concrete action whose side effects are being considered for reuse.
    pub action_name: String,
    pub model_identity: ModelIdentity,
    pub env_fingerprint: String,
    pub args_schema_hash: String,
    /// v2: FNV-1a 64 over the *concrete* parameter bytes (not the schema).
    /// Locks parameter values, not just their shape: any byte change in the
    /// concrete parameters is a `ParamsDrift` miss ("a tiny parameter change
    /// is a direct cache miss"). Computed by the caller from the exact bytes
    /// it is about to execute; never normalised, never inferred.
    pub action_params_hash: String,
    pub tool_versions: BTreeMap<String, String>,
    pub hazard_class: HazardClass,
    pub isolation_scope: IsolationScope,
    pub min_confidence: f64,
    /// Historical success rate of this node.
    pub confidence: f64,
    /// Same epoch basis as `CachedDecision::expires_at_ms`.
    pub expires_at_ms: u64,
    pub fallback_on_miss: Fallback,
}

/// Observable state at the moment a reuse is considered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    pub observed_model_identity: ModelIdentity,
    pub observed_env_fingerprint: String,
    pub observed_args_schema_hash: String,
    /// v2: FNV-1a 64 over the concrete parameter bytes observed right now.
    /// Compared against `spec.action_params_hash` immediately after the
    /// schema comparison (see `verify_guard`).
    pub observed_action_params_hash: String,
    pub observed_tool_versions: BTreeMap<String, String>,
    pub observed_scope: IsolationScope,
    /// Injected clock; this module never reads the system clock.
    pub now_ms: u64,
    /// New evidence or a new branch appeared -> force a miss.
    pub new_evidence: bool,
    /// The selector abstained -> force a miss.
    pub selector_abstain: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardVerdict {
    pub decision: GuardDecision,
    pub reason: MissReason,
    pub hit_kind: HitKind,
    pub confidence: f64,
}

/// Destructive, network-side-effect and credentialed actions are never
/// auto-reusable. This mirrors `core::agent::tool_cache.rs`, which already
/// excludes write/send/delete/create operations from result caching.
pub fn is_reusable_hazard(class: HazardClass) -> bool {
    matches!(class, HazardClass::ReadOnly | HazardClass::IdempotentWrite)
}

/// Hard-coded action blacklist. This is intentionally NOT configurable: a
/// destructive / external-submit / payment action can never become reusable by
/// relabelling it ReadOnly or flipping a feature flag.
pub fn is_reusable_action(action_name: &str, class: HazardClass) -> bool {
    if !is_reusable_hazard(class) {
        return false;
    }
    let normalized = action_name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>();
    if matches!(normalized.as_str(), "shell_exec" | "code_exec") {
        return false;
    }
    if normalized.starts_with("payment_")
        || normalized.starts_with("stripe_")
        || normalized.starts_with("paypal_")
    {
        return false;
    }
    const BLOCKED_TOKENS: &[&str] = &[
        "delete", "remove", "submit", "upload", "publish", "send", "post", "put", "patch",
        "payment", "pay", "checkout", "charge", "refund", "transfer",
    ];
    !normalized
        .split('_')
        .filter(|token| !token.is_empty())
        .any(|token| BLOCKED_TOKENS.contains(&token))
}

/// Verdict constructor for a rejected reuse.
fn miss(reason: MissReason, confidence: f64) -> GuardVerdict {
    GuardVerdict {
        decision: GuardDecision::Miss,
        reason,
        hit_kind: HitKind::None,
        confidence,
    }
}

/// The single guard predicate. Checks are ordered so that the cheapest and most
/// safety-critical failures surface first. Every failure is fail-closed.
///
/// Order (v2, 12 steps; harnessmm D1 §3.4): schema_version → new_evidence →
/// selector_abstain → expired → hazard → scope → confidence → model → env →
/// schema → **params (v2)** → versions. The order is part of the contract:
/// `scripts/guard_contract_reference.py --check-rust` enforces it, and the
/// Python reference must fail in the same order for the same rejection.
pub fn verify_guard(spec: &GuardSpec, receipt: &Receipt) -> GuardVerdict {
    let confidence = spec.confidence;

    if spec.schema_version != GUARD_SCHEMA_VERSION {
        return miss(MissReason::VersionDrift, confidence);
    }
    if receipt.new_evidence {
        return miss(MissReason::NewEvidence, confidence);
    }
    if receipt.selector_abstain {
        return miss(MissReason::SelectorAbstain, confidence);
    }
    if receipt.now_ms >= spec.expires_at_ms {
        return miss(MissReason::Expired, confidence);
    }
    if !is_reusable_action(&spec.action_name, spec.hazard_class) {
        return miss(MissReason::HazardBlocked, confidence);
    }
    if spec.isolation_scope != receipt.observed_scope {
        return miss(MissReason::ScopeMismatch, confidence);
    }
    if spec.confidence < spec.min_confidence {
        return miss(MissReason::LowConfidence, confidence);
    }
    if !spec.model_identity.is_complete()
        || !receipt.observed_model_identity.is_complete()
        || spec.model_identity != receipt.observed_model_identity
    {
        return miss(MissReason::ModelDrift, confidence);
    }
    if spec.env_fingerprint != receipt.observed_env_fingerprint {
        return miss(MissReason::EnvDrift, confidence);
    }
    if spec.args_schema_hash != receipt.observed_args_schema_hash {
        return miss(MissReason::SchemaDrift, confidence);
    }
    // v2: concrete parameter values. Deliberately placed after the schema
    // comparison and before the tool-version comparison (harnessmm D1 §3.4):
    // shape drift reports first, value drift second, version drift last.
    // Must NOT move before the hazard check: "cheapest and most
    // safety-critical first" would otherwise lose the "block high-risk
    // first" semantics.
    if spec.action_params_hash != receipt.observed_action_params_hash {
        return miss(MissReason::ParamsDrift, confidence);
    }
    if spec.tool_versions != receipt.observed_tool_versions {
        return miss(MissReason::VersionDrift, confidence);
    }

    GuardVerdict {
        decision: GuardDecision::Reuse,
        reason: MissReason::None,
        // Only byte-exact reuse is produced here. SemanticHit / CallbackBypass
        // are assigned by the caller with their own evidence and must never be
        // inferred from a GuardSpec alone.
        hit_kind: HitKind::ExactHit,
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert("core".to_string(), "0.2.22".to_string());
        map.insert("tool.fs".to_string(), "1.4.0".to_string());
        map
    }

    fn model() -> ModelIdentity {
        ModelIdentity {
            provider: "ollama".into(),
            model: "qwen3:4b".into(),
            revision: format!("weights-sha256:{}", "a".repeat(64)),
            quantization: "Q4_K_M".into(),
            context: BTreeMap::from([
                ("context_window".into(), "262144".into()),
                ("max_tokens".into(), "4096".into()),
                ("thinking".into(), "off".into()),
                ("wire_api".into(), "chat".into()),
            ]),
        }
    }

    fn env_digest() -> String {
        env_fingerprint(&versions(), "workspace:abc123", &model())
    }

    fn spec() -> GuardSpec {
        GuardSpec {
            schema_version: GUARD_SCHEMA_VERSION,
            node_id: "node-1".to_string(),
            intent_fingerprint: fnv1a64_hex("run the test suite"),
            action_name: "ensemble.answer".into(),
            model_identity: model(),
            env_fingerprint: env_digest(),
            args_schema_hash: args_schema_hash("{\"cmd\":\"cargo test\"}"),
            action_params_hash: fnv1a64_hex("{\"prompt\":\"run the test suite\"}"),
            tool_versions: versions(),
            hazard_class: HazardClass::ReadOnly,
            isolation_scope: IsolationScope::Personal,
            min_confidence: 0.95,
            confidence: 0.99,
            expires_at_ms: 10_000,
            fallback_on_miss: Fallback::InvokeActor,
        }
    }

    fn receipt() -> Receipt {
        Receipt {
            observed_model_identity: model(),
            observed_env_fingerprint: env_digest(),
            observed_args_schema_hash: args_schema_hash("{\"cmd\":\"cargo test\"}"),
            observed_action_params_hash: fnv1a64_hex("{\"prompt\":\"run the test suite\"}"),
            observed_tool_versions: versions(),
            observed_scope: IsolationScope::Personal,
            now_ms: 1_000,
            new_evidence: false,
            selector_abstain: false,
        }
    }

    #[test]
    fn fnv_empty_is_the_known_offset_basis_vector() {
        // Cross-language anchor: the Python reference must return the same value.
        assert_eq!(fnv1a64_hex(""), "cbf29ce484222325");
    }

    #[test]
    fn fnv_known_vector_is_stable() {
        assert_eq!(fnv1a64_hex("a"), "af63dc4c8601ec8c");
        assert_eq!(fnv1a64_hex("foobar"), "85944171f73967e8");
    }

    #[test]
    fn env_fingerprint_is_order_independent() {
        let mut reversed = BTreeMap::new();
        reversed.insert("tool.fs".to_string(), "1.4.0".to_string());
        reversed.insert("core".to_string(), "0.2.22".to_string());
        assert_eq!(
            env_digest(),
            env_fingerprint(&reversed, "workspace:abc123", &model())
        );
    }

    #[test]
    fn env_fingerprint_changes_with_workspace() {
        assert_ne!(
            env_digest(),
            env_fingerprint(&versions(), "workspace:changed", &model())
        );
    }

    #[test]
    fn model_fingerprint_matches_python_reference_vector() {
        assert_eq!(env_digest(), "246fddd938ebb64a");
    }

    #[test]
    fn schema_hash_is_byte_level_not_semantic() {
        let a = args_schema_hash("{\"cmd\":\"cargo test\"}");
        let b = args_schema_hash("{\"cmd\": \"cargo test\"}");
        assert_ne!(
            a, b,
            "semantically equal but different bytes must be a miss"
        );
    }

    #[test]
    fn params_hash_is_byte_level_not_semantic() {
        // v2: a tiny change in the concrete parameter *values* is a miss,
        // even when the parameter *shape* (schema) is unchanged.
        let a = fnv1a64_hex("{\"prompt\":\"run the test suite\"}");
        let b = fnv1a64_hex("{\"prompt\":\"run the test suits\"}");
        assert_ne!(a, b, "one changed parameter value must be a miss");
        let verdict = verify_guard(
            &GuardSpec {
                action_params_hash: b,
                ..spec()
            },
            &receipt(),
        );
        assert_eq!(verdict.decision, GuardDecision::Miss);
        assert_eq!(verdict.reason, MissReason::ParamsDrift);
    }

    #[test]
    fn v1_spec_is_rejected_by_version_drift() {
        // v2 bump is fail-closed: a v1 spec (schema_version = 1) is never
        // silently accepted, even when every other check would pass.
        let verdict = verify_guard(
            &GuardSpec {
                schema_version: 1,
                ..spec()
            },
            &receipt(),
        );
        assert_eq!(verdict.decision, GuardDecision::Miss);
        assert_eq!(verdict.reason, MissReason::VersionDrift);
    }

    #[test]
    fn hazard_blacklist_blocks_high_risk_actions() {
        assert!(is_reusable_hazard(HazardClass::ReadOnly));
        assert!(is_reusable_hazard(HazardClass::IdempotentWrite));
        assert!(!is_reusable_hazard(HazardClass::Destructive));
        assert!(!is_reusable_hazard(HazardClass::NetworkSideEffect));
        assert!(!is_reusable_hazard(HazardClass::Credentialed));
    }

    #[test]
    fn all_guards_pass_produces_exact_hit_only() {
        let verdict = verify_guard(&spec(), &receipt());
        assert_eq!(verdict.decision, GuardDecision::Reuse);
        assert_eq!(verdict.reason, MissReason::None);
        assert_eq!(verdict.hit_kind, HitKind::ExactHit);
        assert_eq!(verdict.confidence, 0.99);
    }

    #[test]
    fn each_guard_failure_yields_its_own_reason() {
        let base = spec();
        let base_receipt = receipt();

        let cases: Vec<(&str, GuardSpec, Receipt, MissReason)> = vec![
            (
                "env drift",
                GuardSpec {
                    env_fingerprint: "0000000000000000".into(),
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::EnvDrift,
            ),
            (
                "schema drift",
                GuardSpec {
                    args_schema_hash: "1111111111111111".into(),
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::SchemaDrift,
            ),
            (
                "version drift",
                GuardSpec {
                    tool_versions: {
                        let mut m = versions();
                        m.insert("core".into(), "0.2.23".into());
                        m
                    },
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::VersionDrift,
            ),
            (
                "expired",
                GuardSpec {
                    expires_at_ms: 999,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::Expired,
            ),
            (
                "hazard blocked",
                GuardSpec {
                    hazard_class: HazardClass::Destructive,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::HazardBlocked,
            ),
            (
                "scope mismatch",
                GuardSpec {
                    isolation_scope: IsolationScope::Community,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::ScopeMismatch,
            ),
            (
                "low confidence",
                GuardSpec {
                    confidence: 0.40,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::LowConfidence,
            ),
            (
                "params drift",
                GuardSpec {
                    action_params_hash: "2222222222222222".into(),
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::ParamsDrift,
            ),
            (
                "params checked after schema",
                GuardSpec {
                    args_schema_hash: "1111111111111111".into(),
                    action_params_hash: "2222222222222222".into(),
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::SchemaDrift,
            ),
            (
                "params checked before versions",
                GuardSpec {
                    action_params_hash: "2222222222222222".into(),
                    tool_versions: {
                        let mut m = versions();
                        m.insert("core".into(), "0.2.23".into());
                        m
                    },
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::ParamsDrift,
            ),
            (
                "schema version drift (v1 spec)",
                GuardSpec {
                    schema_version: 1,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::VersionDrift,
            ),
            (
                "schema version drift (future spec)",
                GuardSpec {
                    schema_version: 3,
                    ..base.clone()
                },
                base_receipt.clone(),
                MissReason::VersionDrift,
            ),
            (
                "new evidence",
                base.clone(),
                Receipt {
                    new_evidence: true,
                    ..base_receipt.clone()
                },
                MissReason::NewEvidence,
            ),
            (
                "selector abstain",
                base.clone(),
                Receipt {
                    selector_abstain: true,
                    ..base_receipt.clone()
                },
                MissReason::SelectorAbstain,
            ),
        ];

        for (label, s, r, expected) in cases {
            let verdict = verify_guard(&s, &r);
            assert_eq!(verdict.decision, GuardDecision::Miss, "case {label}");
            assert_eq!(verdict.reason, expected, "case {label}");
            assert_eq!(verdict.hit_kind, HitKind::None, "case {label}");
        }
    }

    #[test]
    fn miss_never_produces_a_semantic_hit_or_bypass() {
        let mut s = spec();
        s.hazard_class = HazardClass::Credentialed;
        let verdict = verify_guard(&s, &receipt());
        assert_ne!(verdict.hit_kind, HitKind::SemanticHit);
        assert_ne!(verdict.hit_kind, HitKind::CallbackBypass);
        assert_eq!(verdict.hit_kind, HitKind::None);
    }

    #[test]
    fn model_identity_change_forces_miss() {
        let mut provider = model();
        provider.provider = "vllm".into();
        let mut model_name = model();
        model_name.model = "qwen3:8b".into();
        let mut revision = model();
        revision.revision = format!("weights-sha256:{}", "b".repeat(64));
        let mut quantization = model();
        quantization.quantization = "Q8_0".into();
        let mut context_window = model();
        context_window
            .context
            .insert("context_window".into(), "131072".into());
        let mut thinking = model();
        thinking.context.insert("thinking".into(), "high".into());
        let mut unknown_revision = model();
        unknown_revision.revision = "unknown".into();
        let mut unknown_quantization = model();
        unknown_quantization.quantization = "unknown".into();

        let cases = vec![
            ("provider", provider),
            ("model", model_name),
            ("revision", revision),
            ("quantization", quantization),
            ("context_window", context_window),
            ("thinking", thinking),
            ("unknown_revision", unknown_revision),
            ("unknown_quantization", unknown_quantization),
        ];
        for (label, identity) in cases {
            let changed = Receipt {
                observed_model_identity: identity,
                ..receipt()
            };
            let verdict = verify_guard(&spec(), &changed);
            assert_eq!(verdict.decision, GuardDecision::Miss, "case {label}");
            assert_eq!(verdict.reason, MissReason::ModelDrift, "case {label}");
            assert_ne!(
                env_digest(),
                env_fingerprint(
                    &versions(),
                    "workspace:abc123",
                    &changed.observed_model_identity
                ),
                "fingerprint must change: {label}"
            );
        }
    }

    #[test]
    fn high_risk_actions_are_blocked_even_when_mislabeled_read_only() {
        for action in [
            "delete_file",
            "remove_dir",
            "http_post",
            "browser_submit",
            "payment_charge",
            "stripe_create_charge",
            "shell_exec",
            "code_exec",
        ] {
            let candidate = GuardSpec {
                action_name: action.into(),
                hazard_class: HazardClass::ReadOnly,
                ..spec()
            };
            let verdict = verify_guard(&candidate, &receipt());
            assert_eq!(verdict.decision, GuardDecision::Miss, "case {action}");
            assert_eq!(verdict.reason, MissReason::HazardBlocked, "case {action}");
        }
        assert_eq!(
            verify_guard(&spec(), &receipt()).decision,
            GuardDecision::Reuse
        );
    }

    #[test]
    fn guard_is_pure_and_repeatable() {
        let first = verify_guard(&spec(), &receipt());
        let second = verify_guard(&spec(), &receipt());
        assert_eq!(first, second);
    }
}
