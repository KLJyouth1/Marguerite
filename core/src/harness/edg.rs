//! Persistent EDG decisions, reuse audits and usage reconciliation.
//!
//! Decision reuse and knowledge reuse deliberately share neither a hit path nor
//! counters. Only `Verified` decisions with linked native usage events may bypass
//! model reasoning; knowledge records can only supply context to a later native call.

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::harness::decision_guard::{
    args_schema_hash, fnv1a64_hex, verify_guard, Fallback, GuardDecision, GuardSpec, HazardClass,
    IsolationScope, ModelIdentity, Receipt, GUARD_SCHEMA_VERSION,
};

pub const EDG_SCHEMA_VERSION: i64 = 1;
const USAGE_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS usage_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT,
    session TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL,
    prompt_tokens INTEGER NOT NULL DEFAULT 0,
    completion_tokens INTEGER NOT NULL DEFAULT 0,
    total_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
    created_ms INTEGER NOT NULL
);
"#;
const DDL: &str = r#"
CREATE TABLE IF NOT EXISTS edg_decisions (
    node_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    baseline_run_id TEXT,
    intent_fingerprint TEXT NOT NULL,
    intent_text TEXT NOT NULL,
    action_name TEXT NOT NULL,
    action_params_json TEXT NOT NULL CHECK (json_valid(action_params_json)),
    causal_dependencies_json TEXT NOT NULL CHECK (json_valid(causal_dependencies_json)),
    guard_json TEXT NOT NULL CHECK (json_valid(guard_json)),
    guard_policy_hash TEXT NOT NULL,
    env_fingerprint TEXT NOT NULL,
    model_identity_json TEXT NOT NULL CHECK (json_valid(model_identity_json)),
    success_rate REAL,
    misjudge_rate REAL,
    visibility TEXT NOT NULL CHECK (visibility IN ('thread_private','personal','organization','public')),
    version TEXT NOT NULL,
    verification_status TEXT NOT NULL CHECK (verification_status IN ('verified','recommend_only')),
    verification_method TEXT NOT NULL,
    decision_text TEXT NOT NULL,
    baseline_usage_event_ids_json TEXT NOT NULL CHECK (json_valid(baseline_usage_event_ids_json)),
    baseline_prompt_tokens INTEGER NOT NULL,
    baseline_completion_tokens INTEGER NOT NULL,
    baseline_total_tokens INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK (
        verification_status = 'recommend_only'
        OR (success_rate IS NOT NULL AND misjudge_rate IS NOT NULL
            AND json_array_length(baseline_usage_event_ids_json) > 0)
    )
);
CREATE INDEX IF NOT EXISTS idx_edg_lookup
    ON edg_decisions(intent_fingerprint, session_id, intent_text, env_fingerprint);
CREATE TABLE IF NOT EXISTS edg_reuse_audit (
    audit_id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('hit','miss','guard_failure')),
    node_id TEXT,
    session_id TEXT NOT NULL,
    run_id TEXT,
    reason TEXT NOT NULL,
    guard_json TEXT NOT NULL,
    receipt_json TEXT NOT NULL,
    baseline_usage_event_ids_json TEXT NOT NULL,
    saved_prompt_tokens INTEGER,
    saved_completion_tokens INTEGER,
    saved_total_tokens INTEGER,
    accounting_status TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_edg_reuse_audit_kind ON edg_reuse_audit(kind, created_at_ms);
CREATE TABLE IF NOT EXISTS knowledge_reuse_audit (
    audit_id INTEGER PRIMARY KEY AUTOINCREMENT,
    intent_fingerprint TEXT NOT NULL,
    session_id TEXT NOT NULL,
    run_id TEXT,
    baseline_usage_event_ids_json TEXT NOT NULL,
    current_usage_event_ids_json TEXT NOT NULL,
    saved_context_tokens INTEGER,
    reasoning_tokens_saved INTEGER NOT NULL DEFAULT 0 CHECK (reasoning_tokens_saved = 0),
    accounting_status TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgVisibility {
    ThreadPrivate,
    Personal,
    Organization,
    Public,
}

impl EdgVisibility {
    fn as_str(self) -> &'static str {
        match self {
            Self::ThreadPrivate => "thread_private",
            Self::Personal => "personal",
            Self::Organization => "organization",
            Self::Public => "public",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "thread_private" => Self::ThreadPrivate,
            "personal" => Self::Personal,
            "organization" => Self::Organization,
            "public" => Self::Public,
            other => bail!("unknown EDG visibility {other}"),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Verified,
    RecommendOnly,
}

impl VerificationStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::RecommendOnly => "recommend_only",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "verified" => Self::Verified,
            "recommend_only" => Self::RecommendOnly,
            other => bail!("unknown EDG verification status {other}"),
        })
    }
}

#[derive(Debug, Clone)]
pub struct EdgDecisionRecord {
    pub spec: GuardSpec,
    pub session_id: String,
    pub baseline_run_id: Option<String>,
    pub intent_text: String,
    pub action_params_json: String,
    pub causal_dependencies_json: String,
    pub success_rate: Option<f64>,
    pub misjudge_rate: Option<f64>,
    pub visibility: EdgVisibility,
    pub version: String,
    pub verification_status: VerificationStatus,
    pub verification_method: String,
    pub decision_text: String,
    pub baseline_usage_event_ids: Vec<i64>,
    pub baseline_prompt_tokens: u64,
    pub baseline_completion_tokens: u64,
    pub baseline_total_tokens: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageTotals {
    pub prompt: u64,
    pub completion: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct DecisionAudit {
    pub kind: &'static str,
    pub node_id: Option<String>,
    pub session_id: String,
    pub run_id: Option<String>,
    pub reason: String,
    pub guard_json: String,
    pub receipt_json: String,
    pub baseline_usage_event_ids: Vec<i64>,
    pub saved: Option<UsageTotals>,
    pub accounting_status: String,
}

#[derive(Debug, Clone)]
pub struct KnowledgeAudit {
    pub intent_fingerprint: String,
    pub session_id: String,
    pub run_id: Option<String>,
    pub baseline_usage_event_ids: Vec<i64>,
    pub current_usage_event_ids: Vec<i64>,
    pub saved_context_tokens: Option<i64>,
    pub accounting_status: String,
}

pub struct EdgStore {
    conn: Mutex<Connection>,
    usage: Mutex<Connection>,
}

impl EdgStore {
    pub fn open(edg_path: impl AsRef<Path>, usage_path: impl AsRef<Path>) -> Result<Self> {
        create_parent(edg_path.as_ref())?;
        create_parent(usage_path.as_ref())?;
        let conn = Connection::open(edg_path.as_ref())?;
        let usage = Connection::open(usage_path.as_ref())?;
        for db in [&conn, &usage] {
            db.execute_batch("PRAGMA busy_timeout=5000; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        }
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > EDG_SCHEMA_VERSION {
            bail!("unsupported EDG schema version {version}");
        }
        conn.execute_batch(DDL)?;
        usage.execute_batch(USAGE_DDL)?;
        if version < EDG_SCHEMA_VERSION {
            conn.execute_batch(&format!("PRAGMA user_version={EDG_SCHEMA_VERSION}"))?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
            usage: Mutex::new(usage),
        })
    }

    pub fn upsert(&self, record: EdgDecisionRecord) -> Result<()> {
        let guard_json = serde_json::to_string(&record.spec)?;
        let model_json = serde_json::to_string(&record.spec.model_identity)?;
        let baseline_ids = serde_json::to_string(&record.baseline_usage_event_ids)?;
        let now = now_ms();
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("EDG connection poisoned"))?;
        conn.execute(
            "INSERT INTO edg_decisions (
                node_id, session_id, baseline_run_id, intent_fingerprint, intent_text,
                action_name, action_params_json, causal_dependencies_json, guard_json,
                guard_policy_hash, env_fingerprint, model_identity_json, success_rate,
                misjudge_rate, visibility, version, verification_status, verification_method,
                decision_text, baseline_usage_event_ids_json, baseline_prompt_tokens,
                baseline_completion_tokens, baseline_total_tokens, updated_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)
             ON CONFLICT(node_id) DO UPDATE SET
                session_id=excluded.session_id, baseline_run_id=excluded.baseline_run_id,
                intent_fingerprint=excluded.intent_fingerprint, intent_text=excluded.intent_text,
                action_name=excluded.action_name, action_params_json=excluded.action_params_json,
                causal_dependencies_json=excluded.causal_dependencies_json,
                guard_json=excluded.guard_json, guard_policy_hash=excluded.guard_policy_hash,
                env_fingerprint=excluded.env_fingerprint, model_identity_json=excluded.model_identity_json,
                success_rate=excluded.success_rate, misjudge_rate=excluded.misjudge_rate,
                visibility=excluded.visibility, version=excluded.version,
                verification_status=excluded.verification_status,
                verification_method=excluded.verification_method, decision_text=excluded.decision_text,
                baseline_usage_event_ids_json=excluded.baseline_usage_event_ids_json,
                baseline_prompt_tokens=excluded.baseline_prompt_tokens,
                baseline_completion_tokens=excluded.baseline_completion_tokens,
                baseline_total_tokens=excluded.baseline_total_tokens, updated_at_ms=excluded.updated_at_ms",
            params![
                record.spec.node_id,
                record.session_id,
                record.baseline_run_id,
                record.spec.intent_fingerprint,
                record.intent_text,
                record.spec.action_name,
                record.action_params_json,
                record.causal_dependencies_json,
                guard_json,
                guard_policy_hash(&record.spec),
                record.spec.env_fingerprint,
                model_json,
                record.success_rate,
                record.misjudge_rate,
                record.visibility.as_str(),
                record.version,
                record.verification_status.as_str(),
                record.verification_method,
                record.decision_text,
                baseline_ids,
                record.baseline_prompt_tokens as i64,
                record.baseline_completion_tokens as i64,
                record.baseline_total_tokens as i64,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn lookup_exact(&self, intent: &str, session_id: &str) -> Result<Vec<EdgDecisionRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("EDG connection poisoned"))?;
        let mut stmt = conn.prepare(
            "SELECT node_id, session_id, baseline_run_id, intent_fingerprint, intent_text,
                    action_params_json, causal_dependencies_json, guard_json, success_rate,
                    misjudge_rate, visibility, version, verification_status, verification_method,
                    decision_text, baseline_usage_event_ids_json, baseline_prompt_tokens,
                    baseline_completion_tokens, baseline_total_tokens
             FROM edg_decisions
             WHERE intent_fingerprint=?1 AND session_id=?2 AND intent_text=?3
             ORDER BY updated_at_ms DESC LIMIT 2",
        )?;
        let rows = stmt.query_map(params![fnv1a64_hex(intent), session_id, intent], |row| {
            let spec: GuardSpec = serde_json::from_str(&row.get::<_, String>(7)?).map_err(|e| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    e,
                )))
            })?;
            let visibility = EdgVisibility::parse(&row.get::<_, String>(10)?).map_err(|e| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    e,
                )))
            })?;
            let verification_status = VerificationStatus::parse(&row.get::<_, String>(12)?)
                .map_err(|e| {
                    rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        e,
                    )))
                })?;
            let baseline_usage_event_ids: Vec<i64> =
                serde_json::from_str(&row.get::<_, String>(15)?).map_err(|e| {
                    rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        e,
                    )))
                })?;
            Ok(EdgDecisionRecord {
                spec,
                session_id: row.get(1)?,
                baseline_run_id: row.get(2)?,
                intent_text: row.get(4)?,
                action_params_json: row.get(5)?,
                causal_dependencies_json: row.get(6)?,
                success_rate: row.get(8)?,
                misjudge_rate: row.get(9)?,
                visibility,
                version: row.get(11)?,
                verification_status,
                verification_method: row.get(13)?,
                decision_text: row.get(14)?,
                baseline_usage_event_ids,
                baseline_prompt_tokens: row.get::<_, i64>(16)?.max(0) as u64,
                baseline_completion_tokens: row.get::<_, i64>(17)?.max(0) as u64,
                baseline_total_tokens: row.get::<_, i64>(18)?.max(0) as u64,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn usage_event_ids_for_run(&self, run_id: Option<&str>) -> Vec<i64> {
        let Some(run_id) = run_id.filter(|value| !value.is_empty()) else {
            return Vec::new();
        };
        let Ok(usage) = self.usage.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = usage.prepare("SELECT id FROM usage_events WHERE run_id=?1 ORDER BY id")
        else {
            return Vec::new();
        };
        stmt.query_map([run_id], |row| row.get(0))
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .collect()
    }

    pub fn usage_event_totals(&self, ids: &[i64]) -> Option<UsageTotals> {
        if ids.is_empty() {
            return None;
        }
        let placeholders = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "SELECT COUNT(*), COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0), COALESCE(SUM(total_tokens),0) FROM usage_events WHERE id IN ({placeholders})"
        );
        let usage = self.usage.lock().ok()?;
        let mut stmt = usage.prepare(&sql).ok()?;
        let values: Vec<Box<dyn rusqlite::ToSql>> = ids
            .iter()
            .map(|id| Box::new(*id) as Box<dyn rusqlite::ToSql>)
            .collect();
        let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|value| value.as_ref()).collect();
        stmt.query_row(refs.as_slice(), |row| {
            let count = row.get::<_, i64>(0)?;
            Ok((
                count,
                row.get::<_, i64>(1)?.max(0) as u64,
                row.get::<_, i64>(2)?.max(0) as u64,
                row.get::<_, i64>(3)?.max(0) as u64,
            ))
        })
        .optional()
        .ok()
        .flatten()
        .and_then(|(count, prompt, completion, total)| {
            (count == ids.len() as i64).then_some(UsageTotals {
                prompt,
                completion,
                total,
            })
        })
    }

    pub fn record_decision_audit(&self, audit: DecisionAudit) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("EDG connection poisoned"))?;
        let (prompt, completion, total) = audit
            .saved
            .map(|saved| {
                (
                    Some(saved.prompt as i64),
                    Some(saved.completion as i64),
                    Some(saved.total as i64),
                )
            })
            .unwrap_or((None, None, None));
        conn.execute(
            "INSERT INTO edg_reuse_audit (
                kind, node_id, session_id, run_id, reason, guard_json, receipt_json,
                baseline_usage_event_ids_json, saved_prompt_tokens, saved_completion_tokens,
                saved_total_tokens, accounting_status, created_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                audit.kind,
                audit.node_id,
                audit.session_id,
                audit.run_id,
                audit.reason,
                audit.guard_json,
                audit.receipt_json,
                serde_json::to_string(&audit.baseline_usage_event_ids)?,
                prompt,
                completion,
                total,
                audit.accounting_status,
                now_ms(),
            ],
        )?;
        Ok(())
    }

    pub fn record_knowledge_audit(&self, audit: KnowledgeAudit) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("EDG connection poisoned"))?;
        conn.execute(
            "INSERT INTO knowledge_reuse_audit (
                intent_fingerprint, session_id, run_id, baseline_usage_event_ids_json,
                current_usage_event_ids_json, saved_context_tokens, reasoning_tokens_saved,
                accounting_status, created_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,0,?7,?8)",
            params![
                audit.intent_fingerprint,
                audit.session_id,
                audit.run_id,
                serde_json::to_string(&audit.baseline_usage_event_ids)?,
                serde_json::to_string(&audit.current_usage_event_ids)?,
                audit.saved_context_tokens,
                audit.accounting_status,
                now_ms(),
            ],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn audit_count(&self, table: &str, kind: &str) -> i64 {
        let conn = self.conn.lock().unwrap();
        if table == "knowledge" {
            return conn
                .query_row("SELECT COUNT(*) FROM knowledge_reuse_audit", [], |row| {
                    row.get(0)
                })
                .unwrap();
        }
        conn.query_row(
            "SELECT COUNT(*) FROM edg_reuse_audit WHERE kind=?1",
            [kind],
            |row| row.get(0),
        )
        .unwrap()
    }
}

#[derive(Debug, Clone)]
pub struct ReuseOutcome {
    pub decision: String,
    pub saved: UsageTotals,
}

pub struct EdgController {
    store: std::sync::Arc<EdgStore>,
    session_id: String,
    run_id: Option<String>,
    model_identity: ModelIdentity,
    workspace_digest: String,
}

impl EdgController {
    pub fn new(
        store: std::sync::Arc<EdgStore>,
        session_id: String,
        run_id: Option<String>,
        model_identity: ModelIdentity,
        workspace_digest: String,
    ) -> Self {
        Self {
            store,
            session_id,
            run_id,
            model_identity,
            workspace_digest,
        }
    }

    pub fn native_usage_event_ids(&self) -> Vec<i64> {
        self.store.usage_event_ids_for_run(self.run_id.as_deref())
    }

    fn tool_versions(&self) -> std::collections::BTreeMap<String, String> {
        std::collections::BTreeMap::from([
            ("core".into(), env!("CARGO_PKG_VERSION").into()),
            ("ensemble".into(), "1".into()),
        ])
    }

    fn spec_for(&self, intent: &str, verified: bool) -> GuardSpec {
        let mut spec = GuardSpec {
            schema_version: GUARD_SCHEMA_VERSION,
            node_id: fnv1a64_hex(&format!("{}\u{1f}{}", self.session_id, intent)),
            intent_fingerprint: fnv1a64_hex(intent),
            action_name: "ensemble.answer".into(),
            model_identity: self.model_identity.clone(),
            env_fingerprint: String::new(),
            args_schema_hash: args_schema_hash("{\"prompt\":\"string\"}"),
            // v2: bound below from the same concrete parameters that
            // `execution_fingerprint` folds into `env_fingerprint`.
            action_params_hash: String::new(),
            tool_versions: self.tool_versions(),
            hazard_class: HazardClass::ReadOnly,
            isolation_scope: IsolationScope::Personal,
            min_confidence: 0.95,
            confidence: if verified { 1.0 } else { 0.0 },
            expires_at_ms: (now_ms() + 600_000).max(0) as u64,
            fallback_on_miss: Fallback::InvokeActor,
        };
        let action_params =
            serde_json::to_string(&json!({"prompt": intent})).unwrap_or_else(|_| "{}".into());
        spec.action_params_hash = fnv1a64_hex(&action_params);
        spec.env_fingerprint = execution_fingerprint(&spec, &action_params, &self.workspace_digest);
        spec
    }

    pub fn record_native(
        &self,
        intent: &str,
        decision: &str,
        baseline_usage_event_ids: Vec<i64>,
        requested_status: VerificationStatus,
        verification_method: &str,
    ) -> Result<()> {
        let totals = self.store.usage_event_totals(&baseline_usage_event_ids);
        let verified = requested_status == VerificationStatus::Verified && totals.is_some();
        if requested_status == VerificationStatus::Verified && totals.is_none() {
            self.store.record_decision_audit(DecisionAudit {
                kind: "guard_failure",
                node_id: None,
                session_id: self.session_id.clone(),
                run_id: self.run_id.clone(),
                reason: "USAGE_RECONCILE_FAILED".into(),
                guard_json: "{}".into(),
                receipt_json: "{}".into(),
                baseline_usage_event_ids: baseline_usage_event_ids.clone(),
                saved: None,
                accounting_status: "unreconciled".into(),
            })?;
        }
        let action_params_json = serde_json::to_string(&json!({"prompt": intent}))?;
        let record = EdgDecisionRecord {
            spec: self.spec_for(intent, verified),
            session_id: self.session_id.clone(),
            baseline_run_id: self.run_id.clone(),
            intent_text: intent.into(),
            action_params_json,
            causal_dependencies_json: serde_json::to_string(
                &baseline_usage_event_ids
                    .iter()
                    .map(|id| format!("usage:{id}"))
                    .collect::<Vec<_>>(),
            )?,
            success_rate: verified.then_some(1.0),
            misjudge_rate: verified.then_some(0.0),
            visibility: EdgVisibility::ThreadPrivate,
            version: "1".into(),
            verification_status: if verified {
                VerificationStatus::Verified
            } else {
                VerificationStatus::RecommendOnly
            },
            verification_method: if verified {
                verification_method.into()
            } else {
                "missing_verification_or_usage".into()
            },
            decision_text: decision.into(),
            baseline_usage_event_ids: baseline_usage_event_ids.clone(),
            baseline_prompt_tokens: totals.map_or(0, |value| value.prompt),
            baseline_completion_tokens: totals.map_or(0, |value| value.completion),
            baseline_total_tokens: totals.map_or(0, |value| value.total),
        };
        self.store.upsert(record)
    }

    pub fn try_reuse(&self, intent: &str) -> Option<ReuseOutcome> {
        if self.session_id.trim().is_empty() {
            let _ = self.store.record_decision_audit(DecisionAudit {
                kind: "miss",
                node_id: None,
                session_id: self.session_id.clone(),
                run_id: self.run_id.clone(),
                reason: "SESSION_REQUIRED".into(),
                guard_json: "{}".into(),
                receipt_json: "{}".into(),
                baseline_usage_event_ids: vec![],
                saved: None,
                accounting_status: "unreconciled".into(),
            });
            return None;
        }
        let rows = match self.store.lookup_exact(intent, &self.session_id) {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(%error, "EDG lookup failed");
                let _ = self.store.record_decision_audit(DecisionAudit {
                    kind: "guard_failure",
                    node_id: None,
                    session_id: self.session_id.clone(),
                    run_id: self.run_id.clone(),
                    reason: "LOOKUP_FAILED".into(),
                    guard_json: "{}".into(),
                    receipt_json: "{}".into(),
                    baseline_usage_event_ids: vec![],
                    saved: None,
                    accounting_status: "unreconciled".into(),
                });
                return None;
            }
        };
        if rows.len() != 1 {
            let _ = self.store.record_decision_audit(DecisionAudit {
                kind: if rows.is_empty() {
                    "miss"
                } else {
                    "guard_failure"
                },
                node_id: None,
                session_id: self.session_id.clone(),
                run_id: self.run_id.clone(),
                reason: if rows.is_empty() {
                    "NO_CANDIDATE"
                } else {
                    "AMBIGUOUS_CANDIDATE"
                }
                .into(),
                guard_json: "{}".into(),
                receipt_json: "{}".into(),
                baseline_usage_event_ids: vec![],
                saved: None,
                accounting_status: "unreconciled".into(),
            });
            return None;
        }
        let record = &rows[0];
        let baseline = self
            .store
            .usage_event_totals(&record.baseline_usage_event_ids);
        let reconciled = baseline
            == Some(UsageTotals {
                prompt: record.baseline_prompt_tokens,
                completion: record.baseline_completion_tokens,
                total: record.baseline_total_tokens,
            });
        let eligible = record.verification_status == VerificationStatus::Verified
            && record.visibility == EdgVisibility::ThreadPrivate
            && !record.baseline_usage_event_ids.is_empty()
            && reconciled;
        if !eligible {
            let _ = self.store.record_decision_audit(DecisionAudit {
                kind: if reconciled { "miss" } else { "guard_failure" },
                node_id: Some(record.spec.node_id.clone()),
                session_id: self.session_id.clone(),
                run_id: self.run_id.clone(),
                reason: if reconciled {
                    "UNVERIFIED"
                } else {
                    "USAGE_RECONCILE_FAILED"
                }
                .into(),
                guard_json: serde_json::to_string(&record.spec).unwrap_or_else(|_| "{}".into()),
                receipt_json: "{}".into(),
                baseline_usage_event_ids: record.baseline_usage_event_ids.clone(),
                saved: None,
                accounting_status: if reconciled {
                    "reconciled"
                } else {
                    "unreconciled"
                }
                .into(),
            });
            return None;
        }
        let mut current_spec = record.spec.clone();
        current_spec.model_identity = self.model_identity.clone();
        current_spec.tool_versions = self.tool_versions();
        current_spec.env_fingerprint = execution_fingerprint(
            &current_spec,
            &record.action_params_json,
            &self.workspace_digest,
        );
        let receipt = Receipt {
            observed_model_identity: current_spec.model_identity.clone(),
            observed_env_fingerprint: current_spec.env_fingerprint.clone(),
            observed_args_schema_hash: current_spec.args_schema_hash.clone(),
            // v2: the concrete parameters actually about to be reused,
            // hashed the same way `spec_for` hashed them.
            observed_action_params_hash: fnv1a64_hex(&record.action_params_json),
            observed_tool_versions: current_spec.tool_versions.clone(),
            observed_scope: IsolationScope::Personal,
            now_ms: now_ms().max(0) as u64,
            new_evidence: false,
            selector_abstain: false,
        };
        let verdict = verify_guard(&record.spec, &receipt);
        if verdict.decision == GuardDecision::Reuse {
            let saved = baseline.expect("eligible baseline is present");
            let _ = self.store.record_decision_audit(DecisionAudit {
                kind: "hit",
                node_id: Some(record.spec.node_id.clone()),
                session_id: self.session_id.clone(),
                run_id: self.run_id.clone(),
                reason: "EXACT_GUARDED_HIT".into(),
                guard_json: serde_json::to_string(&record.spec).unwrap_or_else(|_| "{}".into()),
                receipt_json: serde_json::to_string(&receipt).unwrap_or_else(|_| "{}".into()),
                baseline_usage_event_ids: record.baseline_usage_event_ids.clone(),
                saved: Some(saved),
                accounting_status: "reconciled".into(),
            });
            return Some(ReuseOutcome {
                decision: record.decision_text.clone(),
                saved,
            });
        }
        let _ = self.store.record_decision_audit(DecisionAudit {
            kind: "miss",
            node_id: Some(record.spec.node_id.clone()),
            session_id: self.session_id.clone(),
            run_id: self.run_id.clone(),
            reason: format!("{:?}", verdict.reason),
            guard_json: serde_json::to_string(&record.spec).unwrap_or_else(|_| "{}".into()),
            receipt_json: serde_json::to_string(&receipt).unwrap_or_else(|_| "{}".into()),
            baseline_usage_event_ids: record.baseline_usage_event_ids.clone(),
            saved: None,
            accounting_status: "reconciled".into(),
        });
        None
    }

    pub fn record_knowledge_reuse(
        &self,
        intent: &str,
        baseline_usage_event_ids: Vec<i64>,
        current_usage_event_ids: Vec<i64>,
    ) -> Result<()> {
        let baseline = self.store.usage_event_totals(&baseline_usage_event_ids);
        let current = self.store.usage_event_totals(&current_usage_event_ids);
        let saved = baseline
            .zip(current)
            .map(|(before, after)| before.prompt as i64 - after.prompt as i64);
        self.store.record_knowledge_audit(KnowledgeAudit {
            intent_fingerprint: fnv1a64_hex(intent),
            session_id: self.session_id.clone(),
            run_id: self.run_id.clone(),
            baseline_usage_event_ids,
            current_usage_event_ids,
            saved_context_tokens: saved,
            accounting_status: if saved.is_some() {
                "reconciled"
            } else {
                "not_measured"
            }
            .into(),
        })
    }
}

fn create_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn guard_policy_hash(spec: &GuardSpec) -> String {
    fnv1a64_hex(
        &serde_json::to_string(&json!({
            "action_name": spec.action_name,
            "args_schema_hash": spec.args_schema_hash,
            "tool_versions": spec.tool_versions,
            "hazard_class": spec.hazard_class,
            "isolation_scope": spec.isolation_scope,
            "min_confidence": spec.min_confidence,
            "fallback_on_miss": spec.fallback_on_miss,
        }))
        .unwrap_or_else(|_| "{}".into()),
    )
}

pub fn execution_fingerprint(
    spec: &GuardSpec,
    action_params_json: &str,
    workspace_digest: &str,
) -> String {
    let base = crate::harness::decision_guard::env_fingerprint(
        &spec.tool_versions,
        workspace_digest,
        &spec.model_identity,
    );
    fnv1a64_hex(&format!(
        "{base}\n{}\n{}\n{}\n{}",
        spec.action_name,
        spec.args_schema_hash,
        guard_policy_hash(spec),
        fnv1a64_hex(action_params_json)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::decision_guard::{
        args_schema_hash, env_fingerprint, Fallback, GuardSpec, HazardClass, IsolationScope,
        ModelIdentity, GUARD_SCHEMA_VERSION,
    };
    use std::collections::BTreeMap;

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

    fn record() -> EdgDecisionRecord {
        let model = model();
        let tools = BTreeMap::from([("core".into(), "0.2.22".into())]);
        let env = env_fingerprint(&tools, "workspace:test", &model);
        EdgDecisionRecord {
            spec: GuardSpec {
                schema_version: GUARD_SCHEMA_VERSION,
                node_id: "node-storage-1".into(),
                intent_fingerprint: fnv1a64_hex("same task"),
                action_name: "ensemble.answer".into(),
                model_identity: model,
                env_fingerprint: env,
                args_schema_hash: args_schema_hash("{\"prompt\":\"string\"}"),
                // v2: must match `action_params_json` below, same bytes.
                action_params_hash: fnv1a64_hex("{\"prompt\":\"same task\"}"),
                tool_versions: tools,
                hazard_class: HazardClass::ReadOnly,
                isolation_scope: IsolationScope::Personal,
                min_confidence: 0.95,
                confidence: 1.0,
                expires_at_ms: 10_000,
                fallback_on_miss: Fallback::InvokeActor,
            },
            session_id: "thread-1".into(),
            baseline_run_id: Some("run-native-1".into()),
            intent_text: "same task".into(),
            action_params_json: "{\"prompt\":\"same task\"}".into(),
            causal_dependencies_json: "[\"usage:1\"]".into(),
            success_rate: Some(1.0),
            misjudge_rate: Some(0.0),
            visibility: EdgVisibility::ThreadPrivate,
            version: "1".into(),
            verification_status: VerificationStatus::Verified,
            verification_method: "regression_suite".into(),
            decision_text: "verified answer".into(),
            baseline_usage_event_ids: vec![1],
            baseline_prompt_tokens: 100,
            baseline_completion_tokens: 20,
            baseline_total_tokens: 120,
        }
    }

    fn controller_store(tag: &str) -> (std::sync::Arc<EdgStore>, std::path::PathBuf) {
        // 每次调用一个全新目录：只用 pid+tag 时，上一次运行（或 pid 复用）留下的
        // edg.db 会被直接打开，历史审计行让 `audit_count` 从 1 变成 2（实测：
        // 三条用例同一次全量跑全红，重跑又全绿）。夹具必须自带唯一性与清理。
        let root = std::env::temp_dir().join(format!(
            "mq-edg-controller-{}-{tag}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = std::sync::Arc::new(
            EdgStore::open(root.join("edg.db"), root.join("usage.db")).unwrap(),
        );
        let usage = rusqlite::Connection::open(root.join("usage.db")).unwrap();
        usage.execute(
            "INSERT INTO usage_events (run_id, session, model, prompt_tokens, completion_tokens, total_tokens, created_ms) VALUES ('run-native-1','thread-1','qwen3:4b',100,20,120,1)",
            [],
        ).unwrap();
        (store, root)
    }

    fn controller(store: &std::sync::Arc<EdgStore>, identity: ModelIdentity) -> EdgController {
        EdgController::new(
            store.clone(),
            "thread-1".into(),
            Some("run-current-1".into()),
            identity,
            "workspace:test".into(),
        )
    }

    #[test]
    fn verified_controller_hit_returns_decision_and_reconciled_savings() {
        let (store, _root) = controller_store("hit");
        let native = controller(&store, model());
        native
            .record_native(
                "same task",
                "verified answer",
                vec![1],
                VerificationStatus::Verified,
                "regression_suite",
            )
            .unwrap();
        let hit = native
            .try_reuse("same task")
            .expect("verified decision should be reused");
        assert_eq!(hit.decision, "verified answer");
        assert_eq!(hit.saved.total, 120);
        assert_eq!(store.audit_count("decision", "hit"), 1);
    }

    #[test]
    fn model_identity_change_falls_back_instead_of_reusing() {
        let (store, _root) = controller_store("model-drift");
        let native = controller(&store, model());
        native
            .record_native(
                "same task",
                "verified answer",
                vec![1],
                VerificationStatus::Verified,
                "regression_suite",
            )
            .unwrap();
        let mut changed = model();
        changed.model = "qwen3:8b".into();
        let current = controller(&store, changed);
        assert!(current.try_reuse("same task").is_none());
        assert_eq!(store.audit_count("decision", "miss"), 1);
    }

    #[test]
    fn recommend_only_record_falls_back_even_with_usage() {
        let (store, _root) = controller_store("recommend-only");
        let native = controller(&store, model());
        native
            .record_native(
                "same task",
                "candidate answer",
                vec![1],
                VerificationStatus::RecommendOnly,
                "no_regression_suite",
            )
            .unwrap();
        assert!(native.try_reuse("same task").is_none());
        assert_eq!(store.audit_count("decision", "miss"), 1);
    }

    #[test]
    fn sqlite_roundtrip_preserves_decision_contract() {
        let root = std::env::temp_dir().join(format!("mq-edg-storage-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let store = EdgStore::open(root.join("edg.db"), root.join("usage.db")).unwrap();
        store.upsert(record()).unwrap();
        let rows = store.lookup_exact("same task", "thread-1").unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.spec.action_name, "ensemble.answer");
        assert_eq!(row.action_params_json, "{\"prompt\":\"same task\"}");
        assert_eq!(row.causal_dependencies_json, "[\"usage:1\"]");
        assert_eq!(row.spec.model_identity.provider, "ollama");
        assert_eq!(
            row.spec.model_identity.revision,
            format!("weights-sha256:{}", "a".repeat(64))
        );
        assert_eq!(row.visibility, EdgVisibility::ThreadPrivate);
        assert_eq!(row.verification_status, VerificationStatus::Verified);
        assert_eq!(row.success_rate, Some(1.0));
        assert_eq!(row.misjudge_rate, Some(0.0));
        assert_eq!(row.baseline_usage_event_ids, vec![1]);
    }
}
