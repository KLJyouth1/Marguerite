//! Decision reuse controller: GDR (guard decision) + CCS (native dispatch).
//!
//! Pure logic lives in [`crate::harness::decision_guard`]; this module only
//! does IO orchestration: load a candidate spec, build the receipt from the
//! current observation, run [`verify_guard`](crate::harness::decision_guard::verify_guard),
//! and — only on `Reuse` — hand the stored action to the native dispatch
//! entry. Any doubt at any step returns `None` (fail-closed, back to the
//! reasoning actor).
//!
//! Sketch source: `docs/design/2026-11-06-harnessmm-integration-plan.md` §5.3
//! (controller skeleton) and §5.4 (`compile_guard_spec`); the Python reference
//! `scripts/guard_contract_reference.py` (`DecisionReuseController`) mirrors
//! the same pipeline (guard → require concrete action → native executor →
//! audit). Where the sketch is silent, this module closes the gap explicitly
//! and says so in the item's doc comment:
//!
//! * `Observation` gains `model_identity`: the sketch's receipt view has no
//!   model field, but a `Receipt` cannot be built without one.
//! * The controller gains `session_id` (mirrors `EdgController`) and
//!   `enabled` (mirrors the Python reference and `05-operations-config.json`,
//!   where `controller_enabled` defaults to `false`).
//! * The sketch's `GuardStore` returns bare specs, but a spec carries no
//!   decision payload (decision-reuse §5.1: "`GuardSpec` is `CachedDecision`'s
//!   metadata extension, not a substitute"). The store therefore returns
//!   [`GuardCandidate`] — spec + decision text + concrete parameters —
//!   mirroring [`EdgDecisionRecord`](crate::harness::edg::EdgDecisionRecord).
//! * `compile_guard_spec` takes an [`EdgAssetRecord`] (one `edg_nodes` row).
//!   The asset layer has no explicit `hazard_class` column yet (§3.5 remedy
//!   A, unlanded in `01-edg-schema.md`): until it lands, the compiler returns
//!   `None` for every asset, by design.
//!
//! # Wiring state: unwired
//!
//! This module has no production construction point in this change set: no
//! caller builds a `DecisionReuseController`, no feature flag reads it, and
//! the `GuardStore`/`NativeDispatcher` production adapters do not exist yet
//! (they need an `EdgStore` lookup by node id and a `pub(crate)` wrapper
//! around the private `tool_cycle::dispatch_cached`; see `REPORT.md` in the
//! batch staging area). The controller is default-off (`enabled = false`).

use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::agent::tool_cycle::ToolResult;
use crate::harness::decision_guard::{
    args_schema_hash, env_fingerprint, fnv1a64_hex, is_reusable_action, verify_guard, Fallback,
    GuardDecision, GuardSpec, GuardVerdict, HazardClass, HitKind, IsolationScope, MissReason,
    ModelIdentity, Receipt, GUARD_SCHEMA_VERSION,
};

/// Time-to-live of a compiled spec, in milliseconds. Same 10-minute window
/// `EdgController::spec_for` uses, so a compiled spec and a natively recorded
/// spec expire on the same basis.
pub const COMPILED_SPEC_TTL_MS: u64 = 600_000;

/// Default `min_confidence` for a compiled spec (decision-reuse §5.1).
pub const COMPILED_MIN_CONFIDENCE: f64 = 0.95;

/// Runtime observation at the moment a reuse is considered: the receipt view
/// the guard compares against a stored spec.
///
/// The sketch (§5.3) lists every field here except `model_identity`; it is
/// added because a [`Receipt`] cannot be built without the currently active
/// model identity, and the guard compares it field-by-field (`ModelDrift`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    /// Currently active model identity (the receipt's observed identity).
    pub model_identity: ModelIdentity,
    /// Tool/plugin versions, deterministically ordered.
    pub tool_versions: BTreeMap<String, String>,
    /// Workspace state digest.
    pub workspace_digest: String,
    /// Parameter schema text, byte-for-byte (never re-normalised).
    pub args_schema_json: String,
    /// Concrete parameter text, byte-for-byte (never re-normalised).
    pub action_params_json: String,
    /// Runtime isolation scope of the current session.
    pub scope: IsolationScope,
    /// Injected clock (milliseconds); this module never reads the system clock.
    pub now_ms: u64,
    /// New evidence or a new branch appeared -> force a miss.
    pub new_evidence: bool,
    /// The selector abstained -> force a miss.
    pub selector_abstain: bool,
}

impl Observation {
    /// Build the [`Receipt`] the guard compares against a stored spec.
    /// Every fingerprint is recomputed from the *current* observation; nothing
    /// is imported from the stored asset.
    pub fn to_receipt(&self) -> Receipt {
        Receipt {
            observed_model_identity: self.model_identity.clone(),
            observed_env_fingerprint: env_fingerprint(
                &self.tool_versions,
                &self.workspace_digest,
                &self.model_identity,
            ),
            observed_args_schema_hash: args_schema_hash(&self.args_schema_json),
            observed_action_params_hash: fnv1a64_hex(&self.action_params_json),
            observed_tool_versions: self.tool_versions.clone(),
            observed_scope: self.scope,
            now_ms: self.now_ms,
            new_evidence: self.new_evidence,
            selector_abstain: self.selector_abstain,
        }
    }
}

/// One reuse candidate: a stored spec bundled with the payload it guards.
/// Mirrors [`EdgDecisionRecord`](crate::harness::edg::EdgDecisionRecord)
/// (spec + decision text + concrete parameters) so layer 1 can return a
/// decision and layer 2 can dispatch an action without a second lookup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardCandidate {
    pub spec: GuardSpec,
    /// Decision text the spec guards (from the record, not the guard table).
    pub decision_text: String,
    /// Concrete parameter JSON the spec's `action_params_hash` binds.
    /// Empty when the record carries no concrete parameters: such a node can
    /// only be recommended, never auto-executed.
    pub action_params_json: String,
}

/// Read side of the guard store. Implementations must be fail-closed: a store
/// error surfaces as `Err`, and the controller treats it as "no reuse".
/// The production adapter reads from `EdgStore` (`lookup_exact` for
/// `load_by_intent`); `load_by_node_id` needs one new
/// `SELECT ... WHERE node_id = ?` query there (wiring step, not this batch).
/// The standalone `guard_specs` table (`guard-contract-v1.sql`) has no Rust
/// reader by design — see the module docs — so no adapter reads it.
pub trait GuardStore: Send + Sync {
    fn load_by_intent(&self, intent: &str, session_id: &str) -> Result<Vec<GuardCandidate>>;
    fn load_by_node_id(&self, node_id: &str) -> Result<Option<GuardCandidate>>;
}

/// One audit row for one guard evaluation. `saved_tokens = 0` means
/// "not measured", never "saved nothing": the caller owns the token ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardAuditEntry {
    pub node_id: String,
    pub session_id: String,
    pub decision: GuardDecision,
    pub reason: MissReason,
    pub hit_kind: HitKind,
    pub confidence: f64,
    pub saved_tokens: u64,
    pub at_ms: u64,
    pub scope: IsolationScope,
}

impl GuardAuditEntry {
    pub fn new(
        session_id: &str,
        spec: &GuardSpec,
        receipt: &Receipt,
        verdict: &GuardVerdict,
        at_ms: u64,
    ) -> Self {
        Self {
            node_id: spec.node_id.clone(),
            session_id: session_id.to_string(),
            decision: verdict.decision,
            reason: verdict.reason,
            hit_kind: verdict.hit_kind,
            confidence: verdict.confidence,
            saved_tokens: 0,
            at_ms,
            scope: receipt.observed_scope,
        }
    }
}

/// Audit sink. Infallible by contract: recording an audit row must never fail
/// the reuse path itself. Implementations that need mutation use interior
/// mutability (the controller only holds `&self`).
pub trait AuditSink: Send + Sync {
    fn record(&self, entry: GuardAuditEntry);
}

/// Discarding sink, for tests and for paths where audit is wired later.
#[derive(Debug, Default)]
pub struct NoopAuditSink;

impl AuditSink for NoopAuditSink {
    fn record(&self, _entry: GuardAuditEntry) {}
}

/// Native dispatch entry the reused action must go through. The adapter wraps
/// `tool_cycle::dispatch_cached` — the same entry the reasoning actor uses —
/// so reuse can never bypass approval, scope preflight, or the tool cache.
/// The adapter does not exist yet: `dispatch_cached` is private, so the
/// wiring step must add a `pub(crate)` wrapper in `tool_cycle.rs` first.
/// The trait takes no timeout: the adapter applies the dispatch budget from
/// its own configuration.
#[async_trait]
pub trait NativeDispatcher: Send + Sync {
    async fn dispatch(&self, action_name: &str, args: &HashMap<String, String>) -> ToolResult;
}

/// Result of layer 1: a reused decision text with the verdict that allowed it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReusedDecision {
    pub node_id: String,
    pub decision_text: String,
    pub verdict: GuardVerdict,
}

/// Result of layer 2: a reused action executed through the native entry.
#[derive(Debug)]
pub struct DispatchOutcome {
    pub node_id: String,
    pub action_name: String,
    pub verdict: GuardVerdict,
    pub result: ToolResult,
    /// 0 = not measured; the caller owns the token ledger.
    pub saved_tokens: u64,
}

/// Decision reuse controller (GDR layer 1 + CCS layer 2).
///
/// Layer 1 (`try_reuse_decision`): build one receipt from the current
/// observation, evaluate every candidate the store returns for the intent in
/// order, audit each evaluation, return the first `Reuse` (decision text only
/// — no execution). Layer 2 (`dispatch_reused_action`): load one node by id,
/// evaluate the guard, and — only on `Reuse` and only when the node carries
/// concrete parameters — execute through [`NativeDispatcher`].
///
/// A store error in layer 1 is a miss (fail-closed, no audit row: there was
/// no guard evaluation to audit); in layer 2 it propagates as `Err`, because
/// the caller asked for one specific node and silence would hide a broken
/// store.
pub struct DecisionReuseController<S, A, D> {
    pub specs: S,
    pub audit: A,
    pub executor: D,
    pub session_id: String,
    /// Default-off. `05-operations-config.json` sets `controller_enabled`
    /// to `false`; the controller must stay disabled until an operator flips it.
    pub enabled: bool,
}

impl<S, A, D> DecisionReuseController<S, A, D>
where
    S: GuardStore,
    A: AuditSink,
    D: NativeDispatcher,
{
    pub fn new(specs: S, audit: A, executor: D, session_id: String, enabled: bool) -> Self {
        Self {
            specs,
            audit,
            executor,
            session_id,
            enabled,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Layer 1 (GDR): return the first candidate whose spec reuses under the
    /// current observation. Each evaluated candidate leaves one audit row —
    /// a hit *and* every miss must leave a trace.
    pub fn try_reuse_decision(&self, intent: &str, obs: &Observation) -> Option<ReusedDecision> {
        if !self.enabled {
            return None;
        }
        let candidates = match self.specs.load_by_intent(intent, &self.session_id) {
            Ok(candidates) => candidates,
            Err(_) => return None,
        };
        let receipt = obs.to_receipt();
        for candidate in candidates {
            let verdict = verify_guard(&candidate.spec, &receipt);
            self.audit.record(GuardAuditEntry::new(
                &self.session_id,
                &candidate.spec,
                &receipt,
                &verdict,
                obs.now_ms,
            ));
            if verdict.decision == GuardDecision::Reuse {
                return Some(ReusedDecision {
                    node_id: candidate.spec.node_id.clone(),
                    decision_text: candidate.decision_text.clone(),
                    verdict,
                });
            }
        }
        None
    }

    /// Layer 2 (CCS): guard, then native execution through the same entry
    /// the reasoning actor uses. A node without concrete parameters can only
    /// be recommended, never auto-executed (the Python reference's
    /// `no_concrete_action`): the guard failure is audited as a `SchemaDrift`
    /// miss, mirroring the Python reference exactly. An empty action name is
    /// the same failure (an empty name passes the guard's blacklist check,
    /// so the check must live here).
    pub async fn dispatch_reused_action(
        &self,
        node_id: &str,
        obs: &Observation,
    ) -> Result<Option<DispatchOutcome>> {
        if !self.enabled {
            return Ok(None);
        }
        let Some(candidate) = self.specs.load_by_node_id(node_id)? else {
            return Ok(None);
        };
        let receipt = obs.to_receipt();
        let verdict = verify_guard(&candidate.spec, &receipt);
        if verdict.decision != GuardDecision::Reuse {
            self.audit.record(GuardAuditEntry::new(
                &self.session_id,
                &candidate.spec,
                &receipt,
                &verdict,
                obs.now_ms,
            ));
            return Ok(None);
        }
        let args = match parse_action_args(&candidate.action_params_json) {
            Some(args) if !candidate.spec.action_name.trim().is_empty() => args,
            _ => {
                let downgraded = GuardVerdict {
                    decision: GuardDecision::Miss,
                    reason: MissReason::SchemaDrift,
                    hit_kind: HitKind::None,
                    confidence: verdict.confidence,
                };
                self.audit.record(GuardAuditEntry::new(
                    &self.session_id,
                    &candidate.spec,
                    &receipt,
                    &downgraded,
                    obs.now_ms,
                ));
                return Ok(None);
            }
        };
        let result = self
            .executor
            .dispatch(&candidate.spec.action_name, &args)
            .await;
        self.audit.record(GuardAuditEntry::new(
            &self.session_id,
            &candidate.spec,
            &receipt,
            &verdict,
            obs.now_ms,
        ));
        Ok(Some(DispatchOutcome {
            node_id: candidate.spec.node_id.clone(),
            action_name: candidate.spec.action_name.clone(),
            verdict,
            result,
            saved_tokens: 0,
        }))
    }
}

/// Parse concrete parameters into dispatcher arguments. Only a flat object
/// of string values is dispatchable; anything else (empty text, unparseable
/// JSON, non-object, non-string values) is "no concrete action". An empty
/// object `{}` is a valid empty argument list, not an absence.
fn parse_action_args(json: &str) -> Option<HashMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let obj = value.as_object()?;
    let mut args = HashMap::new();
    for (key, val) in obj {
        args.insert(key.clone(), val.as_str()?.to_string());
    }
    Some(args)
}

/// One `edg_nodes` row, as the compiler sees it. Field names follow
/// `01-edg-schema.md`; `hazard_class` and `verification_status` do not exist
/// in that DDL yet (§3.5 remedy A, unlanded) and are supplied by the caller
/// from whatever the asset layer records today — when the asset cannot name a
/// hazard class, the caller passes `None` and the compiler refuses.
/// `confidence` is the caller-measured reuse success rate (0.0 when
/// unmeasured: the compiled spec then fails closed with `LowConfidence`,
/// never with a fabricated rate).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgAssetRecord {
    pub id: String,
    pub action_name: String,
    pub action_params_schema: String,
    /// Concrete parameters; `None` means "not stored" (recommend-only node).
    pub action_params: Option<String>,
    /// SHA-256 integrity reference of the schema (`sha256:...`); compared
    /// only for presence, never recomputed — core has no JCS canonicalizer,
    /// so integrity belongs to the asset write/import path.
    pub params_schema_hash: Option<String>,
    /// SHA-256 integrity reference of the parameters (`sha256:...`).
    pub action_params_hash: Option<String>,
    /// The asset's recorded environment JSON (`env_fingerprint` column).
    pub env_fingerprint: String,
    /// The asset's recorded guard JSON (`guard_schema` column); the model
    /// identity is parsed from it, never stamped from the local observation.
    pub guard_schema: String,
    /// The asset's locally-observed library scope (resolves the integration
    /// plan §3.3 ambiguity "改写为本地观测域": the scope is read from the
    /// asset row and compared by the guard as usual, so `ScopeMismatch`
    /// stays live).
    pub scope: IsolationScope,
    /// Declared risk class, if the asset records one.
    pub risk_class: Option<AssetRiskClass>,
    /// Declared hazard class, if the asset records one (§3.5 remedy A).
    pub hazard_class: Option<HazardClass>,
    pub verification_status: AssetVerificationStatus,
    /// Measured reuse success rate (0.0 when unmeasured).
    pub confidence: f64,
}

/// Risk classes of the asset layer (`01-edg-schema.md`
/// `edg_high_risk_tools` and integration plan §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetRiskClass {
    ReadOnly,
    IdempotentWrite,
    Delete,
    ArbitraryExecution,
    NetworkSubmit,
    Payment,
    InteractiveControl,
    UnknownExternal,
}

impl AssetRiskClass {
    /// Parse a stored risk-class string. Unknown strings fail closed
    /// (`None`): the compiler refuses rather than guessing a hazard class.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "read_only" => Self::ReadOnly,
            "idempotent_write" => Self::IdempotentWrite,
            "delete" => Self::Delete,
            "arbitrary_execution" => Self::ArbitraryExecution,
            "network_submit" => Self::NetworkSubmit,
            "payment" => Self::Payment,
            "interactive_control" => Self::InteractiveControl,
            "unknown_external" => Self::UnknownExternal,
            _ => return None,
        })
    }

    /// §3.5 mapping table (risk class -> runtime hazard class).
    /// `NetworkSubmit` is a side effect; `UnknownExternal` is credentialed
    /// and therefore never reusable.
    pub fn to_hazard_class(self) -> HazardClass {
        match self {
            Self::ReadOnly => HazardClass::ReadOnly,
            Self::IdempotentWrite => HazardClass::IdempotentWrite,
            Self::Delete | Self::ArbitraryExecution | Self::Payment | Self::InteractiveControl => {
                HazardClass::Destructive
            }
            Self::NetworkSubmit => HazardClass::NetworkSideEffect,
            Self::UnknownExternal => HazardClass::Credentialed,
        }
    }
}

/// Verification status of an asset node (`01-edg-schema.md`
/// `edg_nodes.verification_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetVerificationStatus {
    Unverified,
    RacedPassed,
    Retired,
}

impl AssetVerificationStatus {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "unverified" => Self::Unverified,
            "raced_passed" => Self::RacedPassed,
            "retired" => Self::Retired,
            _ => return None,
        })
    }
}

/// Parse a library-scope string (`edg_schema_meta.owner_scope`) into the
/// runtime scope. Unknown values fail closed (`None`).
pub fn scope_from_library(value: &str) -> Option<IsolationScope> {
    Some(match value {
        "personal" => IsolationScope::Personal,
        "organization" => IsolationScope::Org,
        "community" => IsolationScope::Community,
        _ => return None,
    })
}

/// Parse the model identity out of an asset's `guard_schema` JSON
/// (`env_fingerprint.model`). The identity is parsed, never stamped from the
/// local observation: stamping would make `ModelDrift` un-firable for
/// compiled specs (the spec would always match whatever model is running).
/// Unparsable or incomplete JSON fails closed (`None`).
fn model_identity_from_guard_schema(guard_schema_json: &str) -> Option<ModelIdentity> {
    let value: serde_json::Value = serde_json::from_str(guard_schema_json).ok()?;
    let model = value.get("env_fingerprint")?.get("model")?;
    let context = model.get("context")?.as_object()?;
    let mut ctx = BTreeMap::new();
    for (key, val) in context {
        ctx.insert(key.clone(), val.as_str()?.to_string());
    }
    let identity = ModelIdentity {
        provider: model.get("provider")?.as_str()?.to_string(),
        model: model.get("model")?.as_str()?.to_string(),
        revision: model.get("revision")?.as_str()?.to_string(),
        quantization: model.get("quantization")?.as_str()?.to_string(),
        context: ctx,
    };
    if identity.is_complete() {
        Some(identity)
    } else {
        None
    }
}

/// Compare the recorded OS against the local OS. Records are platform
/// strings like `"windows"`/`"linux"`/`"macos"`; `std::env::consts::OS`
/// reports `"darwin"` for macOS, so the two spellings are normalised before
/// comparing. Missing, unparseable, or mismatching records fail closed.
fn recorded_os_matches_local(env_fingerprint_json: &str) -> bool {
    let value: serde_json::Value = match serde_json::from_str(env_fingerprint_json) {
        Ok(value) => value,
        Err(_) => return false,
    };
    let recorded = match value
        .get("os")
        .and_then(|os| os.get("system"))
        .and_then(|system| system.as_str())
    {
        Some(recorded) => recorded.to_ascii_lowercase(),
        None => return false,
    };
    let recorded = if recorded == "darwin" {
        "macos".to_string()
    } else {
        recorded
    };
    let local = std::env::consts::OS;
    let local = if local == "darwin" { "macos" } else { local };
    recorded == local
}

/// Compile an asset-layer node (`edg_nodes` row) into a runtime [`GuardSpec`]
/// (integration plan §5.4, seven steps). Returns `None` — never a partial or
/// guessed spec — when any step cannot be grounded. Each step's mapping is
/// pinned here:
///
/// 1. `hazard_class` is mandatory. Missing → `None` (§3.5 remedy A:
///    the asset schema gains the field, and compilation refuses a node that
///    has no hazard class at all).
/// 2. Double-check (`§3.5`): a declared reusable hazard is downgraded to
///    `Destructive` when the risk class maps to a non-reusable hazard, or
///    when the action name is blacklist-flagged by the guard's own
///    `is_reusable_action` check. Downgrades only; a stricter declaration
///    is never relaxed.
/// 3. `args_schema_hash` is the FNV of the stored schema *bytes*; the stored
///    `params_schema_hash` (SHA-256) is an integrity reference only and is
///    not recomputed (no JCS canonicalizer in core — that belongs to the
///    asset write/import path).
/// 4. The environment is recomputed from the *local* observation. The
///    asset's recorded OS is only a plausibility gate: a mismatch or an
///    unparseable record is `None` (a Windows-asset on a Linux host cannot
///    be reused, it can only be re-verified).
/// 5. `scope` is copied from the asset's locally-observed library scope.
/// 6. Only `RacedPassed` assets compile (`unverified`/`retired` → `None`).
///    `GuardSpec` has no `auto_reuse_eligible` field; the status gate here
///    is what that field would have been.
/// 7. The spec's `action_params_hash` is the FNV of the *current concrete
///    parameters*; the stored hash (`sha256:...`) is an integrity reference
///    only. No stored parameters, or empty current parameters → `None`.
pub fn compile_guard_spec(asset: &EdgAssetRecord, obs: &Observation) -> Option<GuardSpec> {
    // 1. Hazard class is mandatory; its absence is a compile refusal.
    let mut hazard = asset.hazard_class?;
    // 2. Double-check: risk class and action-name blacklist can only
    //    downgrade a reusable declaration to Destructive, never upgrade.
    if let Some(risk) = asset.risk_class {
        let mapped = risk.to_hazard_class();
        if matches!(hazard, HazardClass::ReadOnly | HazardClass::IdempotentWrite)
            && !matches!(mapped, HazardClass::ReadOnly | HazardClass::IdempotentWrite)
        {
            hazard = HazardClass::Destructive;
        }
    }
    if !is_reusable_action(&asset.action_name, hazard) {
        hazard = HazardClass::Destructive;
    }
    // Model identity is parsed from the asset's guard JSON (never stamped
    // from the local observation — see `model_identity_from_guard_schema`).
    let model_identity = model_identity_from_guard_schema(&asset.guard_schema)?;
    // 3. args_schema_hash = FNV over the stored schema bytes.
    let args_schema_hash = args_schema_hash(&asset.action_params_schema);
    // 4. The recorded OS must be plausible; the spec's env fingerprint is
    //    recomputed locally.
    if !recorded_os_matches_local(&asset.env_fingerprint) {
        return None;
    }
    let env_fingerprint = env_fingerprint(
        &obs.tool_versions,
        &obs.workspace_digest,
        &obs.model_identity,
    );
    // 5. Scope is the asset's locally-observed library scope.
    let scope = asset.scope;
    // 6. Only raced-passed assets compile.
    if asset.verification_status != AssetVerificationStatus::RacedPassed {
        return None;
    }
    // 7. Concrete parameters are mandatory; their hash is the FNV of the
    //    exact bytes about to be executed.
    let _stored_params_hash = asset.action_params_hash.as_deref()?;
    let _stored_params = asset.action_params.as_deref()?;
    if obs.action_params_json.trim().is_empty() {
        return None;
    }
    let action_params_hash = fnv1a64_hex(&obs.action_params_json);

    Some(GuardSpec {
        schema_version: GUARD_SCHEMA_VERSION,
        node_id: asset.id.clone(),
        // Stand-in: the guard never compares `intent_fingerprint` (the
        // Bloom cache keys on the byte-exact intent string), so the asset id
        // is the most stable node identity available.
        intent_fingerprint: fnv1a64_hex(&asset.id),
        action_name: asset.action_name.clone(),
        model_identity,
        env_fingerprint,
        args_schema_hash,
        action_params_hash,
        tool_versions: obs.tool_versions.clone(),
        hazard_class: hazard,
        isolation_scope: scope,
        min_confidence: COMPILED_MIN_CONFIDENCE,
        confidence: asset.confidence,
        expires_at_ms: obs.now_ms.saturating_add(COMPILED_SPEC_TTL_MS),
        fallback_on_miss: Fallback::InvokeActor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn local_os() -> &'static str {
        std::env::consts::OS
    }

    fn model() -> ModelIdentity {
        let mut context = BTreeMap::new();
        context.insert("context_window".into(), "131072".into());
        context.insert("max_tokens".into(), "8192".into());
        context.insert("thinking".into(), "off".into());
        context.insert("wire_api".into(), "chat-completions".into());
        ModelIdentity {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
            revision: "provider:2026-10-31".into(),
            quantization: "fp8".into(),
            context,
        }
    }

    fn tools() -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        versions.insert("core".into(), "0.2.25".into());
        versions.insert("python-runtime".into(), "3.12".into());
        versions
    }

    fn guard_schema_json() -> String {
        // The recorded model must be the same identity the observation uses
        // (otherwise the compiled spec would immediately fail ModelDrift).
        serde_json::json!({
            "guard_version": "edg-guard/v2",
            "env": {
                "model": {
                    "provider": "deepseek",
                    "model": "deepseek-chat",
                    "revision": "provider:2026-10-31",
                    "quantization": "fp8",
                    "context": {
                        "context_window": "131072",
                        "max_tokens": "8192",
                        "thinking": "off",
                        "wire_api": "chat-completions"
                    }
                }
            },
            "env_fingerprint": {
                "model": {
                    "provider": "deepseek",
                    "model": "deepseek-chat",
                    "revision": "provider:2026-10-31",
                    "quantization": "fp8",
                    "context": {
                        "context_window": "131072",
                        "max_tokens": "8192",
                        "thinking": "off",
                        "wire_api": "chat-completions"
                    }
                }
            }
        })
        .to_string()
    }

    fn asset() -> EdgAssetRecord {
        EdgAssetRecord {
            id: "node-asset-1".into(),
            action_name: "read_file".into(),
            action_params_schema: "{\"path\":\"string\"}".into(),
            action_params: Some("{\"path\":\"README.md\"}".into()),
            params_schema_hash: Some(
                "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            ),
            action_params_hash: Some(
                "sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210".into(),
            ),
            env_fingerprint: serde_json::json!({
                "os": {"system": local_os(), "release": "10.0.22631"}
            })
            .to_string(),
            guard_schema: guard_schema_json(),
            scope: IsolationScope::Personal,
            risk_class: Some(AssetRiskClass::ReadOnly),
            hazard_class: Some(HazardClass::ReadOnly),
            verification_status: AssetVerificationStatus::RacedPassed,
            confidence: 0.98,
        }
    }

    fn observation() -> Observation {
        Observation {
            model_identity: model(),
            tool_versions: tools(),
            workspace_digest: "workspace-state-digest".into(),
            args_schema_json: "{\"path\":\"string\"}".into(),
            action_params_json: "{\"path\":\"README.md\"}".into(),
            scope: IsolationScope::Personal,
            now_ms: 1_000,
            new_evidence: false,
            selector_abstain: false,
        }
    }

    #[test]
    fn compile_happy_path_binds_params_env_and_model() {
        let obs = observation();
        let spec = compile_guard_spec(&asset(), &obs).expect("valid asset must compile");
        assert_eq!(spec.schema_version, 2);
        assert_eq!(spec.node_id, "node-asset-1");
        assert_eq!(spec.action_name, "read_file");
        assert_eq!(spec.hazard_class, HazardClass::ReadOnly);
        assert_eq!(spec.isolation_scope, IsolationScope::Personal);
        assert_eq!(
            spec.args_schema_hash,
            args_schema_hash("{\"path\":\"string\"}")
        );
        assert_eq!(
            spec.action_params_hash,
            fnv1a64_hex("{\"path\":\"README.md\"}")
        );
        assert_eq!(spec.model_identity, model());
        assert_eq!(
            spec.env_fingerprint,
            env_fingerprint(
                &obs.tool_versions,
                &obs.workspace_digest,
                &obs.model_identity
            )
        );
        assert_eq!(spec.min_confidence, 0.95);
        assert_eq!(spec.confidence, 0.98);
        assert_eq!(spec.expires_at_ms, 1_000 + 600_000);
        // The compiled spec reuses under the very observation it was compiled from.
        assert_eq!(
            verify_guard(&spec, &obs.to_receipt()).decision,
            GuardDecision::Reuse
        );
    }

    #[test]
    fn compile_refuses_missing_hazard_class() {
        let mut asset = asset();
        asset.hazard_class = None;
        assert!(compile_guard_spec(&asset, &observation()).is_none());
    }

    #[test]
    fn compile_refuses_unverified_and_retired() {
        let obs = observation();
        let mut asset = asset();
        asset.verification_status = AssetVerificationStatus::Unverified;
        assert!(compile_guard_spec(&asset, &obs).is_none());
        asset.verification_status = AssetVerificationStatus::Retired;
        assert!(compile_guard_spec(&asset, &obs).is_none());
    }

    #[test]
    fn compile_refuses_missing_params() {
        let obs = observation();
        let mut missing_params = asset();
        missing_params.action_params = None;
        assert!(compile_guard_spec(&missing_params, &obs).is_none());
        let mut missing_hash = asset();
        missing_hash.action_params_hash = None;
        assert!(compile_guard_spec(&missing_hash, &obs).is_none());
        assert!(compile_guard_spec(
            &asset(),
            &Observation {
                action_params_json: "   ".into(),
                ..observation()
            }
        )
        .is_none());
    }

    #[test]
    fn compile_refuses_os_mismatch() {
        let obs = observation();
        let mut asset = asset();
        let other_os = if local_os() == "windows" {
            "linux"
        } else {
            "windows"
        };
        asset.env_fingerprint = serde_json::json!({
            "os": {"system": other_os, "release": "10.0.22631"}
        })
        .to_string();
        assert!(compile_guard_spec(&asset, &obs).is_none());
    }

    #[test]
    fn compile_downgrades_risk_class_mismatch_to_destructive() {
        let obs = observation();
        let mut asset = asset();
        asset.risk_class = Some(AssetRiskClass::Delete);
        let spec = compile_guard_spec(&asset, &obs).expect("must compile, downgraded");
        assert_eq!(spec.hazard_class, HazardClass::Destructive);
    }

    #[test]
    fn compile_downgrades_blacklisted_action_to_destructive() {
        let obs = observation();
        let mut asset = asset();
        asset.action_name = "delete_file".into();
        let spec = compile_guard_spec(&asset, &obs).expect("must compile, downgraded");
        assert_eq!(spec.hazard_class, HazardClass::Destructive);
    }

    #[test]
    fn compile_never_relaxes_a_stricter_declaration() {
        let obs = observation();
        let mut asset = asset();
        asset.hazard_class = Some(HazardClass::Destructive);
        asset.risk_class = Some(AssetRiskClass::ReadOnly);
        let spec = compile_guard_spec(&asset, &obs).expect("must compile");
        assert_eq!(spec.hazard_class, HazardClass::Destructive);
    }

    #[test]
    fn compile_refuses_unparsable_guard_schema() {
        let obs = observation();
        let mut asset = asset();
        asset.guard_schema = "{not json".into();
        assert!(compile_guard_spec(&asset, &obs).is_none());
    }

    #[test]
    fn risk_class_mapping_matches_integration_plan_table() {
        assert_eq!(
            AssetRiskClass::ReadOnly.to_hazard_class(),
            HazardClass::ReadOnly
        );
        assert_eq!(
            AssetRiskClass::IdempotentWrite.to_hazard_class(),
            HazardClass::IdempotentWrite
        );
        for risk in [
            AssetRiskClass::Delete,
            AssetRiskClass::ArbitraryExecution,
            AssetRiskClass::Payment,
            AssetRiskClass::InteractiveControl,
        ] {
            assert_eq!(risk.to_hazard_class(), HazardClass::Destructive);
        }
        assert_eq!(
            AssetRiskClass::NetworkSubmit.to_hazard_class(),
            HazardClass::NetworkSideEffect
        );
        assert_eq!(
            AssetRiskClass::UnknownExternal.to_hazard_class(),
            HazardClass::Credentialed
        );
        assert_eq!(
            AssetRiskClass::parse("delete"),
            Some(AssetRiskClass::Delete)
        );
        assert_eq!(AssetRiskClass::parse("nope"), None);
    }

    // --- controller fakes (Arc-backed, so tests can inspect them) ---

    #[derive(Default)]
    struct MemGuardStore {
        by_intent: HashMap<(String, String), Vec<GuardCandidate>>,
        by_node: HashMap<String, GuardCandidate>,
    }

    impl MemGuardStore {
        fn insert(&mut self, intent: &str, session_id: &str, candidate: GuardCandidate) {
            self.by_intent
                .entry((intent.to_string(), session_id.to_string()))
                .or_default()
                .push(candidate.clone());
            self.by_node
                .insert(candidate.spec.node_id.clone(), candidate);
        }
    }

    impl GuardStore for MemGuardStore {
        fn load_by_intent(&self, intent: &str, session_id: &str) -> Result<Vec<GuardCandidate>> {
            Ok(self
                .by_intent
                .get(&(intent.to_string(), session_id.to_string()))
                .cloned()
                .unwrap_or_default())
        }

        fn load_by_node_id(&self, node_id: &str) -> Result<Option<GuardCandidate>> {
            Ok(self.by_node.get(node_id).cloned())
        }
    }

    #[derive(Clone, Default)]
    struct VecAuditSink {
        entries: std::sync::Arc<Mutex<Vec<GuardAuditEntry>>>,
    }

    impl AuditSink for VecAuditSink {
        fn record(&self, entry: GuardAuditEntry) {
            self.entries.lock().unwrap().push(entry);
        }
    }

    /// One recorded dispatcher call: `(action_name, args)`.
    type RecordedCall = (String, HashMap<String, String>);

    #[derive(Clone, Default)]
    struct FakeDispatcher {
        calls: std::sync::Arc<Mutex<Vec<RecordedCall>>>,
    }

    #[async_trait]
    impl NativeDispatcher for FakeDispatcher {
        async fn dispatch(&self, action_name: &str, args: &HashMap<String, String>) -> ToolResult {
            self.calls
                .lock()
                .unwrap()
                .push((action_name.to_string(), args.clone()));
            ToolResult::Success {
                data: "ok".to_string(),
                metadata: HashMap::new(),
            }
        }
    }

    fn controller_with_candidate() -> (
        DecisionReuseController<MemGuardStore, VecAuditSink, FakeDispatcher>,
        VecAuditSink,
        FakeDispatcher,
    ) {
        let obs = observation();
        let spec = compile_guard_spec(&asset(), &obs).expect("fixture must compile");
        let candidate = GuardCandidate {
            spec,
            decision_text: "read README.md".into(),
            action_params_json: "{\"path\":\"README.md\"}".into(),
        };
        let mut store = MemGuardStore::default();
        store.insert("read the readme", "session-1", candidate);
        let audit = VecAuditSink::default();
        let dispatcher = FakeDispatcher::default();
        let controller = DecisionReuseController::new(
            store,
            audit.clone(),
            dispatcher.clone(),
            "session-1".to_string(),
            true,
        );
        (controller, audit, dispatcher)
    }

    #[test]
    fn layer1_reuses_first_matching_candidate_and_audits() {
        let (controller, audit, _) = controller_with_candidate();
        let reused = controller
            .try_reuse_decision("read the readme", &observation())
            .expect("must reuse");
        assert_eq!(reused.node_id, "node-asset-1");
        assert_eq!(reused.decision_text, "read README.md");
        assert_eq!(reused.verdict.decision, GuardDecision::Reuse);
        let entries = audit.entries.lock().unwrap();
        assert_eq!(entries.len(), 1, "one audit row per evaluated candidate");
        assert_eq!(entries[0].decision, GuardDecision::Reuse);
        assert_eq!(entries[0].node_id, "node-asset-1");
    }

    #[test]
    fn layer1_miss_returns_none_and_audits_params_drift() {
        let (controller, audit, _) = controller_with_candidate();
        let mut obs = observation();
        obs.action_params_json = "{\"path\":\"OTHER.md\"}".into();
        assert!(controller
            .try_reuse_decision("read the readme", &obs)
            .is_none());
        let entries = audit.entries.lock().unwrap();
        assert_eq!(entries.len(), 1, "a miss must leave a trace too");
        assert_eq!(entries[0].decision, GuardDecision::Miss);
        assert_eq!(entries[0].reason, MissReason::ParamsDrift);
    }

    #[test]
    fn layer1_disabled_returns_none_without_audit() {
        let (controller, audit, _) = controller_with_candidate();
        let disabled = DecisionReuseController::new(
            controller.specs,
            controller.audit,
            controller.executor,
            "session-1".to_string(),
            false,
        );
        assert!(disabled
            .try_reuse_decision("read the readme", &observation())
            .is_none());
        assert_eq!(audit.entries.lock().unwrap().len(), 0);
    }

    #[test]
    fn layer1_unknown_intent_returns_none_without_audit() {
        let (controller, audit, _) = controller_with_candidate();
        assert!(controller
            .try_reuse_decision("unknown intent", &observation())
            .is_none());
        assert_eq!(audit.entries.lock().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn layer2_dispatches_through_native_entry_on_reuse() {
        let (controller, audit, dispatcher) = controller_with_candidate();
        let outcome = controller
            .dispatch_reused_action("node-asset-1", &observation())
            .await
            .expect("store ok")
            .expect("must dispatch");
        assert_eq!(outcome.action_name, "read_file");
        assert_eq!(outcome.verdict.decision, GuardDecision::Reuse);
        assert!(matches!(outcome.result, ToolResult::Success { .. }));
        let calls = dispatcher.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "read_file");
        assert_eq!(
            calls[0].1.get("path").map(String::as_str),
            Some("README.md")
        );
        assert_eq!(audit.entries.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn layer2_guard_miss_does_not_dispatch() {
        let (controller, audit, dispatcher) = controller_with_candidate();
        let mut obs = observation();
        obs.action_params_json = "{\"path\":\"OTHER.md\"}".into();
        let outcome = controller
            .dispatch_reused_action("node-asset-1", &obs)
            .await
            .expect("store ok");
        assert!(outcome.is_none());
        assert_eq!(dispatcher.calls.lock().unwrap().len(), 0);
        let entries = audit.entries.lock().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].reason, MissReason::ParamsDrift);
    }

    #[tokio::test]
    async fn layer2_node_without_params_is_recommend_only() {
        let obs = observation();
        let spec = compile_guard_spec(&asset(), &obs).expect("fixture must compile");
        let mut store = MemGuardStore::default();
        store.insert(
            "read the readme",
            "session-1",
            GuardCandidate {
                spec,
                decision_text: "read README.md".into(),
                action_params_json: String::new(),
            },
        );
        let audit = VecAuditSink::default();
        let dispatcher = FakeDispatcher::default();
        let controller = DecisionReuseController::new(
            store,
            audit.clone(),
            dispatcher.clone(),
            "session-1".to_string(),
            true,
        );
        let outcome = controller
            .dispatch_reused_action("node-asset-1", &obs)
            .await
            .expect("store ok");
        assert!(outcome.is_none());
        assert_eq!(dispatcher.calls.lock().unwrap().len(), 0);
        let entries = audit.entries.lock().unwrap();
        assert_eq!(entries.len(), 1, "no-concrete-action is audited as a miss");
        assert_eq!(entries[0].reason, MissReason::SchemaDrift);
    }

    #[tokio::test]
    async fn layer2_unknown_node_returns_none() {
        let (controller, _, _) = controller_with_candidate();
        let outcome = controller
            .dispatch_reused_action("no-such-node", &observation())
            .await
            .expect("store ok");
        assert!(outcome.is_none());
    }
}
