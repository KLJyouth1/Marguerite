-- Marguerite GuardContract v2 — SQLite DDL
-- Scope: metadata extension for core::agent::BloomDecisionCache::CachedDecision.
-- This file does NOT create community asset tables (see docs/design/session-asset-architecture.md,
-- status: design draft / tables not landed). It does NOT add login, payment or quota tables.
-- Runtime ownership: Rust gateway is the single writer. Python reference implementation is read-only
-- and MUST NOT be registered as an RPC method (guards against dual-implementation drift).
--
-- v2 delta (harnessmm D1 §3.4, 2026-12-02):
--   * schema_version = 2; v1 rows fail closed with VersionDrift.
--   * guard_specs gains action_params_hash: FNV-1a 64 over the CONCRETE parameter
--     bytes (not the schema). Shape drift is SchemaDrift; value drift is ParamsDrift.
--   * guard_audit.miss_reason gains 'ParamsDrift'.
--   * §3.1 fix: the v1 CHECKs only enforced length = 16, while the JSON schema
--     forces ^[0-9a-f]{16}$. Every fingerprint column now also rejects any
--     non-hex character (NOT GLOB '*[^0-9a-f]*'), matching the JSON schema.
-- The v1 file (guard-contract-v1.sql) is frozen and untouched; a migration from
-- v1 to v2 is a wiring step, not part of this change set.
--
-- Honest boundary: these tables are a SCHEMA ONLY. No migration is applied and no runtime code
-- writes to them in this change set. Wiring is a separate RED->GREEN step.

PRAGMA foreign_keys = ON;

-- One guard spec per cached decision node.
CREATE TABLE IF NOT EXISTS guard_specs (
    schema_version      INTEGER NOT NULL DEFAULT 2 CHECK (schema_version = 2),
    node_id             TEXT    PRIMARY KEY,
    intent_fingerprint  TEXT    NOT NULL
        CHECK (length(intent_fingerprint) = 16
               AND intent_fingerprint NOT GLOB '*[^0-9a-f]*'),
    action_name         TEXT    NOT NULL,
    -- Exact provider/model/revision/quantization/context payload; unknown identity fails closed.
    model_identity_json TEXT    NOT NULL CHECK (json_valid(model_identity_json)),
    env_fingerprint     TEXT    NOT NULL
        CHECK (length(env_fingerprint) = 16
               AND env_fingerprint NOT GLOB '*[^0-9a-f]*'),
    args_schema_hash    TEXT    NOT NULL
        CHECK (length(args_schema_hash) = 16
               AND args_schema_hash NOT GLOB '*[^0-9a-f]*'),
    -- v2: FNV-1a 64 over the concrete parameter bytes. Any byte change in the
    -- concrete parameters is a ParamsDrift miss, even when the schema matches.
    action_params_hash  TEXT    NOT NULL
        CHECK (length(action_params_hash) = 16
               AND action_params_hash NOT GLOB '*[^0-9a-f]*'),
    -- Canonical JSON with keys sorted. Deterministic serialization is the caller's contract.
    tool_versions_json  TEXT    NOT NULL,
    hazard_class        TEXT    NOT NULL
        CHECK (hazard_class IN
            ('ReadOnly','IdempotentWrite','Destructive','NetworkSideEffect','Credentialed')),
    isolation_scope     TEXT    NOT NULL DEFAULT 'Personal'
        CHECK (isolation_scope IN ('Personal','Org','Community')),
    min_confidence      REAL    NOT NULL DEFAULT 0.95
        CHECK (min_confidence >= 0.0 AND min_confidence <= 1.0),
    confidence          REAL    NOT NULL DEFAULT 1.0
        CHECK (confidence >= 0.0 AND confidence <= 1.0),
    expires_at_ms       INTEGER NOT NULL CHECK (expires_at_ms >= 0),
    fallback_on_miss    TEXT    NOT NULL DEFAULT 'InvokeActor'
        CHECK (fallback_on_miss IN ('InvokeActor','RecommendOnly')),
    created_at_ms       INTEGER NOT NULL,
    -- Version binding: a guard is valid only for the artifact version it was validated against.
    artifact_version    TEXT    NOT NULL DEFAULT '',
    -- Hard invariant: destructive/network/credentialed hazards are never auto-reusable.
    CHECK (hazard_class IN ('Destructive','NetworkSideEffect','Credentialed')
           OR fallback_on_miss IN ('InvokeActor','RecommendOnly'))
);

CREATE INDEX IF NOT EXISTS idx_guard_specs_expires
    ON guard_specs (expires_at_ms);
CREATE INDEX IF NOT EXISTS idx_guard_specs_scope
    ON guard_specs (isolation_scope);

-- Append-only audit: every hit AND every miss must leave a trace.
-- hit_kind values are mutually exclusive and MUST NOT be summed into one "hit rate":
--   ExactHit        = byte-identical intent + all guards satisfied
--   SemanticHit     = threshold-based, explicitly NOT an exact hit
--   CallbackBypass  = certificate only proves the reasoning callback was omitted;
--                     it does NOT prove the stored action was semantically correct.
CREATE TABLE IF NOT EXISTS guard_audit (
    audit_id            INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id             TEXT    NOT NULL,
    session_id          TEXT    NOT NULL DEFAULT '',
    decision            TEXT    NOT NULL CHECK (decision IN ('Reuse','Miss')),
    miss_reason         TEXT    NOT NULL DEFAULT 'None'
        CHECK (miss_reason IN
            ('None','ModelDrift','EnvDrift','SchemaDrift','ParamsDrift','VersionDrift','Expired',
             'HazardBlocked','ScopeMismatch','LowConfidence','NewEvidence','SelectorAbstain')),
    hit_kind            TEXT    NOT NULL DEFAULT 'None'
        CHECK (hit_kind IN ('ExactHit','SemanticHit','CallbackBypass','None')),
    receipt_json        TEXT    NOT NULL,
    guard_json          TEXT    NOT NULL,
    -- Reported by the caller from a real measurement; 0 means "not measured", never fabricated.
    token_saved         INTEGER NOT NULL DEFAULT 0 CHECK (token_saved >= 0),
    -- Wall-clock cost of the guard check itself (microseconds). Cache overhead must be visible.
    guard_cost_us       INTEGER NOT NULL DEFAULT 0 CHECK (guard_cost_us >= 0),
    recorded_at_ms      INTEGER NOT NULL,
    FOREIGN KEY (node_id) REFERENCES guard_specs (node_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_guard_audit_node
    ON guard_audit (node_id);
CREATE INDEX IF NOT EXISTS idx_guard_audit_kind
    ON guard_audit (hit_kind, recorded_at_ms);

-- Derived view for the cost/cache ledger. Deliberately keeps the three hit kinds in
-- separate columns so no downstream report can accidentally add them together.
CREATE VIEW IF NOT EXISTS v_guard_ledger AS
SELECT
    COUNT(*)                                                    AS checks,
    SUM(CASE WHEN hit_kind = 'ExactHit'       THEN 1 ELSE 0 END) AS exact_hits,
    SUM(CASE WHEN hit_kind = 'SemanticHit'    THEN 1 ELSE 0 END) AS semantic_hits,
    SUM(CASE WHEN hit_kind = 'CallbackBypass' THEN 1 ELSE 0 END) AS callback_bypasses,
    SUM(CASE WHEN decision = 'Miss'           THEN 1 ELSE 0 END) AS misses,
    SUM(token_saved)                                             AS token_saved_total,
    SUM(guard_cost_us)                                          AS guard_cost_us_total
FROM guard_audit;
