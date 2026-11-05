//! Harness² 最小闭环：确定性提案、物理隔离探针、保守判优、预算与审计回滚。
//!
//! 当前探针只使用确定性假 provider，仅证明机制，不构成效果证据。

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const PROVIDER_DISCLAIMER: &str = "确定性假 provider，仅证明机制，不构成效果证据";
pub const DEFAULT_MAX_DIFF_LINES: usize = 20;

/// 判优权重：成功信号必须压倒资源消耗差异。
pub const SCORE_SUCCESS_WEIGHT: f64 = 1_000.0;
/// 每个显式错误都给固定惩罚，避免用少量 token 节省掩盖失败。
pub const SCORE_ERROR_WEIGHT: f64 = 100.0;
/// 步数惩罚保持较小，只在成功与错误信号相同时起作用。
pub const SCORE_STEP_WEIGHT: f64 = 2.0;
/// token 按 0.01 分计价，100 token 相当于一步。
pub const SCORE_TOKEN_WEIGHT: f64 = 0.01;
/// 墙钟按毫秒计极小惩罚，用于打破其余指标完全相同的资源差异。
pub const SCORE_WALL_CLOCK_WEIGHT: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    SystemPrompt,
    // Guard 仅用于版本模型表达；候选校验始终拒绝它。
    Guard,
    Memory,
    ToolGuidance,
    SubagentOrchestration,
    Skill,
    WorkflowScript,
    PluginInterceptor,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessVersion {
    pub version: u64,
    pub component: ComponentKind,
    pub component_path: String,
    pub content: String,
    pub content_hash: String,
}

impl HarnessVersion {
    pub fn new(
        version: u64,
        component: ComponentKind,
        component_path: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        let content = content.into();
        let content_hash = sha256_hex(content.as_bytes());
        Self {
            version,
            component,
            component_path: component_path.into().replace('\\', "/"),
            content,
            content_hash,
        }
    }

    pub fn hash(&self) -> &str {
        &self.content_hash
    }

    pub fn diff_apply(&self, diff: &str) -> Result<Self, HarnessError> {
        let content = apply_unified_diff(&self.content, diff)?;
        Ok(Self::new(
            self.version + 1,
            self.component,
            self.component_path.clone(),
            content,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ProposalSource {
    DeterministicRule { rule: String, failure_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub base_version: u64,
    pub candidate_version: u64,
    pub component: ComponentKind,
    pub component_path: String,
    pub diff: String,
    pub content_hash: String,
    pub source: ProposalSource,
}

impl Candidate {
    pub fn new(
        base: &HarnessVersion,
        diff: impl Into<String>,
        source: ProposalSource,
    ) -> Result<Self, HarnessError> {
        let diff = diff.into();
        let next = base.diff_apply(&diff)?;
        let id = sha256_hex(
            format!(
                "{}\0{}\0{}\0{}",
                base.version, base.content_hash, base.component_path, diff
            )
            .as_bytes(),
        );
        Ok(Self {
            id,
            base_version: base.version,
            candidate_version: next.version,
            component: base.component,
            component_path: base.component_path.clone(),
            diff,
            content_hash: next.content_hash,
            source,
        })
    }

    pub fn validate(&self, max_diff_lines: usize) -> Result<(), RejectionReason> {
        if is_immutable_component(self.component, &self.component_path) {
            return Err(RejectionReason::ImmutableComponent);
        }
        let parsed = parse_diff(&self.diff).map_err(|error| RejectionReason::InvalidDiff {
            detail: error.to_string(),
        })?;
        if parsed.hunks.len() != 1 {
            return Err(RejectionReason::MultipleEdits);
        }
        if parsed.changed_lines > max_diff_lines {
            return Err(RejectionReason::DiffTooLarge {
                actual: parsed.changed_lines,
                limit: max_diff_lines,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureTrace {
    pub id: String,
    pub task: String,
    pub error_text: String,
    pub tool_calls: Vec<ToolCall>,
}

pub struct Proposer {
    pub max_diff_lines: usize,
}

impl Proposer {
    pub fn propose(&self, failure: &FailureTrace, bases: &[HarnessVersion]) -> Vec<Candidate> {
        let mut candidates = Vec::new();

        if let Some(base) = find_base(bases, ComponentKind::ToolGuidance) {
            let guidance = if failure.error_text.contains("verif") {
                "tool_guidance: read_before_write"
            } else {
                "tool_guidance: inspect_failure_before_tool"
            };
            self.push_candidate(
                &mut candidates,
                base,
                append_line_diff(&base.content, guidance),
                "add_tool_guidance",
                failure,
            );
        }

        if let Some(base) = find_base(bases, ComponentKind::Skill) {
            let preferred = failure
                .tool_calls
                .first()
                .map(|call| call.name.as_str())
                .unwrap_or("recovery");
            self.push_candidate(
                &mut candidates,
                base,
                reorder_skill_diff(&base.content, preferred),
                "reorder_skill_selection",
                failure,
            );
        }

        if let Some(base) = find_base(bases, ComponentKind::WorkflowScript) {
            let acceptance = if failure.error_text.trim().is_empty() {
                "acceptance: artifact_exists"
            } else {
                "acceptance: no_error_and_artifact_exists"
            };
            self.push_candidate(
                &mut candidates,
                base,
                append_line_diff(&base.content, acceptance),
                "add_acceptance_check",
                failure,
            );
        }

        candidates
    }

    fn push_candidate(
        &self,
        candidates: &mut Vec<Candidate>,
        base: &HarnessVersion,
        diff: String,
        rule: &str,
        failure: &FailureTrace,
    ) {
        let source = ProposalSource::DeterministicRule {
            rule: rule.to_string(),
            failure_id: failure.id.clone(),
        };
        if let Ok(candidate) = Candidate::new(base, diff, source) {
            if candidate.validate(self.max_diff_lines).is_ok() {
                candidates.push(candidate);
            }
        }
    }
}

fn find_base(bases: &[HarnessVersion], component: ComponentKind) -> Option<&HarnessVersion> {
    bases.iter().find(|base| base.component == component)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub args_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeTrace {
    pub run_id: String,
    pub provider_notice: String,
    pub work_dir: PathBuf,
    pub side_effect_namespace: PathBuf,
    pub tool_calls: Vec<ToolCall>,
    pub exit_code: i32,
    pub error_text: String,
    pub artifacts: Vec<Artifact>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub wall_clock_ms: u64,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbePair {
    pub baseline: ProbeTrace,
    pub candidate: ProbeTrace,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeTask {
    pub id: String,
    pub input: String,
}

pub struct ProbeExecutor {
    pub root: PathBuf,
}

impl ProbeExecutor {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn probe(
        &self,
        task: &ProbeTask,
        baseline: &HarnessVersion,
        candidate: &Candidate,
    ) -> Result<ProbePair, HarnessError> {
        let candidate_version = baseline.diff_apply(&candidate.diff)?;
        if candidate_version.content_hash != candidate.content_hash {
            return Err(HarnessError::HashMismatch);
        }
        let probe_id = uuid::Uuid::new_v4().to_string();
        let root = self.root.join(&probe_id);
        let baseline = run_fake_track(task, baseline, "baseline", &root)?;
        let candidate = run_fake_track(task, &candidate_version, "candidate", &root)?;
        Ok(ProbePair {
            baseline,
            candidate,
        })
    }
}

fn run_fake_track(
    task: &ProbeTask,
    version: &HarnessVersion,
    role: &str,
    probe_root: &Path,
) -> Result<ProbeTrace, HarnessError> {
    let started = Instant::now();
    let run_id = uuid::Uuid::new_v4().to_string();
    let work_dir = probe_root.join(format!("{role}-{run_id}"));
    let side_effect_namespace = work_dir.join(format!("effects-{run_id}"));
    fs::create_dir_all(&side_effect_namespace)?;

    // 这是确定性机制夹具，不是真实模型：只有提案写入指定验收/指引标记时才翻转成功信号。
    let success = version.content.contains("read_before_write")
        || version.content.contains("no_error_and_artifact_exists");
    let args = serde_json::json!({
        "task_id": task.id,
        "run_id": run_id,
        "version": version.version,
    })
    .to_string();
    let tool_calls = vec![ToolCall {
        name: format!("deterministic_fake.{role}"),
        args_hash: sha256_hex(args.as_bytes()),
    }];
    let output = format!(
        "{PROVIDER_DISCLAIMER}\nrole={role}\nrun_id={run_id}\ntask={}\noutcome={}\nversion_hash={}\n",
        task.input,
        if success { "success" } else { "failure" },
        version.content_hash,
    );
    let artifact_path = side_effect_namespace.join(format!("{role}-artifact.txt"));
    fs::write(&artifact_path, output.as_bytes())?;
    let metadata = fs::metadata(&artifact_path)?;
    let input_tokens = token_count(&format!("{} {}", task.input, version.content));
    let output_tokens = token_count(&output);

    Ok(ProbeTrace {
        run_id,
        provider_notice: PROVIDER_DISCLAIMER.to_string(),
        work_dir,
        side_effect_namespace,
        tool_calls,
        exit_code: if success { 0 } else { 1 },
        error_text: if success {
            String::new()
        } else {
            "synthetic failure: acceptance signal absent".to_string()
        },
        artifacts: vec![Artifact {
            path: artifact_path,
            bytes: metadata.len(),
            sha256: sha256_hex(output.as_bytes()),
        }],
        input_tokens,
        output_tokens,
        wall_clock_ms: started.elapsed().as_millis() as u64,
        completed: true,
    })
}

fn token_count(text: &str) -> u64 {
    text.split_whitespace().count() as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reviewer {
    System,
    Human,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "outcome")]
pub enum Decision {
    Accepted,
    Rejected { reason: RejectionReason },
    Inconclusive { reason: String },
    Aborted { reason: AbortReason },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RejectionReason {
    ImmutableComponent,
    DiffTooLarge { actual: usize, limit: usize },
    MultipleEdits,
    NotStrictlyBetter,
    InvalidDiff { detail: String },
    HashMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbortReason {
    Budget,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub candidate_id: String,
    pub decision: Decision,
    pub reviewer: Reviewer,
    pub baseline_score: Option<f64>,
    pub candidate_score: Option<f64>,
}

pub fn compose(candidate_id: &str, pair: &ProbePair) -> DecisionRecord {
    if !pair.baseline.completed || !pair.candidate.completed {
        return DecisionRecord {
            candidate_id: candidate_id.to_string(),
            decision: Decision::Inconclusive {
                reason: "baseline 或 candidate 轨迹未完成".to_string(),
            },
            reviewer: Reviewer::System,
            baseline_score: None,
            candidate_score: None,
        };
    }

    let baseline_score = score_trace(&pair.baseline);
    let candidate_score = score_trace(&pair.candidate);
    let decision = if candidate_score > baseline_score {
        Decision::Accepted
    } else {
        Decision::Rejected {
            reason: RejectionReason::NotStrictlyBetter,
        }
    };
    DecisionRecord {
        candidate_id: candidate_id.to_string(),
        decision,
        reviewer: Reviewer::System,
        baseline_score: Some(baseline_score),
        candidate_score: Some(candidate_score),
    }
}

fn score_trace(trace: &ProbeTrace) -> f64 {
    let success = f64::from(trace.exit_code == 0 && trace.error_text.trim().is_empty());
    let errors = u64::from(trace.exit_code != 0) + u64::from(!trace.error_text.trim().is_empty());
    success * SCORE_SUCCESS_WEIGHT
        - errors as f64 * SCORE_ERROR_WEIGHT
        - trace.tool_calls.len() as f64 * SCORE_STEP_WEIGHT
        - (trace.input_tokens + trace.output_tokens) as f64 * SCORE_TOKEN_WEIGHT
        - trace.wall_clock_ms as f64 * SCORE_WALL_CLOCK_WEIGHT
}

#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub max_candidates: usize,
    pub max_total_tokens: u64,
    pub max_wall_clock: Duration,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_candidates: 3,
            max_total_tokens: 100_000,
            max_wall_clock: Duration::from_secs(60),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: i64,
    pub event_type: String,
    pub reviewer: Reviewer,
    pub payload_json: String,
    pub created_at_ms: i64,
}

pub struct HarnessStore {
    conn: Connection,
}

impl HarnessStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, HarnessError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS harness_versions (
                 version INTEGER PRIMARY KEY,
                 component TEXT NOT NULL,
                 component_path TEXT NOT NULL,
                 content TEXT NOT NULL,
                 content_hash TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS harness_state (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 active_version INTEGER NOT NULL REFERENCES harness_versions(version)
             );
             CREATE TABLE IF NOT EXISTS harness_audit (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 event_type TEXT NOT NULL,
                 reviewer TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 created_at_ms INTEGER NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn activate_version(
        &self,
        version: &HarnessVersion,
        reviewer: Reviewer,
    ) -> Result<(), HarnessError> {
        self.conn.execute(
            "INSERT INTO harness_versions
                 (version, component, component_path, content, content_hash)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(version) DO UPDATE SET
                 component = excluded.component,
                 component_path = excluded.component_path,
                 content = excluded.content,
                 content_hash = excluded.content_hash",
            params![
                version.version as i64,
                component_name(version.component),
                version.component_path,
                version.content,
                version.content_hash,
            ],
        )?;
        self.conn.execute(
            "INSERT INTO harness_state (id, active_version) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET active_version = excluded.active_version",
            params![version.version as i64],
        )?;
        self.record_audit("activate", reviewer, serde_json::to_string(version)?)
    }

    pub fn active_version(&self) -> Result<Option<HarnessVersion>, HarnessError> {
        let active: Option<i64> = self
            .conn
            .query_row(
                "SELECT active_version FROM harness_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        active
            .map(|version| self.get_version(version as u64))
            .transpose()
    }

    fn get_version(&self, version: u64) -> Result<HarnessVersion, HarnessError> {
        let row = self
            .conn
            .query_row(
                "SELECT version, component, component_path, content, content_hash
                 FROM harness_versions WHERE version = ?1",
                params![version as i64],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((version, component, component_path, content, content_hash)) = row else {
            return Err(HarnessError::UnknownVersion(version));
        };
        Ok(HarnessVersion {
            version: version as u64,
            component: component_from_name(&component)?,
            component_path,
            content,
            content_hash,
        })
    }

    pub fn rollback_to(
        &self,
        version: u64,
        reviewer: Reviewer,
    ) -> Result<HarnessVersion, HarnessError> {
        let previous = self.active_version()?;
        let restored = self.get_version(version)?;
        self.conn.execute(
            "INSERT INTO harness_state (id, active_version) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET active_version = excluded.active_version",
            params![version as i64],
        )?;
        let payload = serde_json::json!({
            "from_version": previous.map(|current| current.version),
            "restored_version": restored.version,
            "content_hash": restored.content_hash,
        })
        .to_string();
        self.record_audit("rollback", reviewer, payload)?;
        Ok(restored)
    }

    pub fn audit_entries(&self) -> Result<Vec<AuditEntry>, HarnessError> {
        let mut statement = self.conn.prepare(
            "SELECT id, event_type, reviewer, payload_json, created_at_ms
             FROM harness_audit ORDER BY id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        let mut entries = Vec::new();
        for row in rows {
            let (id, event_type, reviewer, payload_json, created_at_ms) = row?;
            entries.push(AuditEntry {
                id,
                event_type,
                reviewer: reviewer_from_name(&reviewer)?,
                payload_json,
                created_at_ms,
            });
        }
        Ok(entries)
    }

    fn record_candidate(
        &self,
        candidate: &Candidate,
        reviewer: Reviewer,
    ) -> Result<(), HarnessError> {
        self.record_audit("proposal", reviewer, serde_json::to_string(candidate)?)
    }

    fn record_probe(
        &self,
        candidate_id: &str,
        pair: &ProbePair,
        reviewer: Reviewer,
    ) -> Result<(), HarnessError> {
        let payload = serde_json::to_string(&serde_json::json!({
            "candidate_id": candidate_id,
            "baseline": pair.baseline,
            "candidate": pair.candidate,
            "provider_notice": PROVIDER_DISCLAIMER,
        }))?;
        self.record_audit("probe.pair", reviewer, payload)
    }

    fn record_decision(&self, record: &DecisionRecord) -> Result<(), HarnessError> {
        self.record_audit("decision", record.reviewer, serde_json::to_string(record)?)
    }

    fn record_audit(
        &self,
        event_type: &str,
        reviewer: Reviewer,
        payload_json: String,
    ) -> Result<(), HarnessError> {
        self.conn.execute(
            "INSERT INTO harness_audit (event_type, reviewer, payload_json, created_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![event_type, reviewer_name(reviewer), payload_json, now_ms()],
        )?;
        Ok(())
    }
}

pub struct RunReport {
    pub decisions: Vec<DecisionRecord>,
    pub consumed_tokens: u64,
}

pub struct EvolutionEngine {
    store: HarnessStore,
    prober: ProbeExecutor,
    budget: Budget,
    max_diff_lines: usize,
}

impl EvolutionEngine {
    pub fn new(store: HarnessStore, probe_root: impl Into<PathBuf>, budget: Budget) -> Self {
        Self {
            store,
            prober: ProbeExecutor::new(probe_root),
            budget,
            max_diff_lines: DEFAULT_MAX_DIFF_LINES,
        }
    }

    pub fn with_max_diff_lines(mut self, max_diff_lines: usize) -> Self {
        self.max_diff_lines = max_diff_lines;
        self
    }

    pub fn run(
        &self,
        task: &ProbeTask,
        failure: &FailureTrace,
        bases: &[HarnessVersion],
        reviewer: Reviewer,
    ) -> Result<RunReport, HarnessError> {
        let candidates = Proposer {
            max_diff_lines: self.max_diff_lines,
        }
        .propose(failure, bases);
        self.run_candidates(task, bases, &candidates, reviewer)
    }

    pub fn run_candidates(
        &self,
        task: &ProbeTask,
        bases: &[HarnessVersion],
        candidates: &[Candidate],
        reviewer: Reviewer,
    ) -> Result<RunReport, HarnessError> {
        let started = Instant::now();
        let mut report = RunReport {
            decisions: Vec::new(),
            consumed_tokens: 0,
        };

        for candidate in candidates {
            self.store.record_candidate(candidate, reviewer)?;

            if report.decisions.len() >= self.budget.max_candidates
                || started.elapsed() > self.budget.max_wall_clock
            {
                let record = simple_decision(
                    candidate,
                    Decision::Aborted {
                        reason: AbortReason::Budget,
                    },
                    reviewer,
                );
                self.store.record_decision(&record)?;
                report.decisions.push(record);
                break;
            }

            if let Err(reason) = candidate.validate(self.max_diff_lines) {
                let record = simple_decision(candidate, Decision::Rejected { reason }, reviewer);
                self.store.record_decision(&record)?;
                report.decisions.push(record);
                continue;
            }

            let Some(baseline) = bases.iter().find(|base| {
                base.version == candidate.base_version
                    && base.component_path == candidate.component_path
            }) else {
                let record = simple_decision(
                    candidate,
                    Decision::Inconclusive {
                        reason: "找不到候选对应的基线版本".to_string(),
                    },
                    reviewer,
                );
                self.store.record_decision(&record)?;
                report.decisions.push(record);
                continue;
            };

            let candidate_version = match baseline.diff_apply(&candidate.diff) {
                Ok(version) => version,
                Err(error) => {
                    let record = simple_decision(
                        candidate,
                        Decision::Rejected {
                            reason: RejectionReason::InvalidDiff {
                                detail: error.to_string(),
                            },
                        },
                        reviewer,
                    );
                    self.store.record_decision(&record)?;
                    report.decisions.push(record);
                    continue;
                }
            };
            if candidate_version.content_hash != candidate.content_hash {
                let record = simple_decision(
                    candidate,
                    Decision::Rejected {
                        reason: RejectionReason::HashMismatch,
                    },
                    reviewer,
                );
                self.store.record_decision(&record)?;
                report.decisions.push(record);
                continue;
            }

            let pair = self.prober.probe(task, baseline, candidate)?;
            self.store.record_probe(&candidate.id, &pair, reviewer)?;
            report.consumed_tokens = report.consumed_tokens.saturating_add(
                pair.baseline.input_tokens
                    + pair.baseline.output_tokens
                    + pair.candidate.input_tokens
                    + pair.candidate.output_tokens,
            );

            if report.consumed_tokens > self.budget.max_total_tokens
                || started.elapsed() > self.budget.max_wall_clock
            {
                let record = simple_decision(
                    candidate,
                    Decision::Aborted {
                        reason: AbortReason::Budget,
                    },
                    reviewer,
                );
                self.store.record_decision(&record)?;
                report.decisions.push(record);
                break;
            }

            let mut record = compose(&candidate.id, &pair);
            record.reviewer = reviewer;
            let accepted = matches!(record.decision, Decision::Accepted);
            if accepted {
                self.store.activate_version(&candidate_version, reviewer)?;
            }
            self.store.record_decision(&record)?;
            report.decisions.push(record);
            if accepted {
                break;
            }
        }

        Ok(report)
    }
}

fn simple_decision(
    candidate: &Candidate,
    decision: Decision,
    reviewer: Reviewer,
) -> DecisionRecord {
    DecisionRecord {
        candidate_id: candidate.id.clone(),
        decision,
        reviewer,
        baseline_score: None,
        candidate_score: None,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    #[error("invalid unified diff: {0}")]
    InvalidDiff(String),
    #[error("candidate content hash mismatch")]
    HashMismatch,
    #[error("unknown harness version {0}")]
    UnknownVersion(u64),
    #[error("corrupt harness store: {0}")]
    StoreData(String),
    #[error(transparent)]
    Storage(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
}

#[derive(Clone, Debug)]
enum DiffLine {
    Context(String),
    Delete(String),
    Add(String),
}

#[derive(Clone, Debug)]
struct Hunk {
    old_start: usize,
    old_count: usize,
    new_count: usize,
    lines: Vec<DiffLine>,
}

#[derive(Clone, Debug)]
struct ParsedDiff {
    hunks: Vec<Hunk>,
    changed_lines: usize,
}

fn parse_diff(diff: &str) -> Result<ParsedDiff, HarnessError> {
    let lines: Vec<&str> = diff.lines().collect();
    let mut hunks = Vec::new();
    let mut changed_lines = 0;
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        if !line.starts_with("@@ ") {
            if line.starts_with("--- ")
                || line.starts_with("+++ ")
                || line.starts_with("diff ")
                || line.starts_with("index ")
                || line.trim().is_empty()
            {
                index += 1;
                continue;
            }
            return Err(HarnessError::InvalidDiff(format!(
                "hunk 外出现无法识别的行：{line}"
            )));
        }

        let mut header = line.split_whitespace();
        let (old_start, old_count) = parse_range(header.nth(1), '-')?;
        let new_count = parse_range(header.next(), '+')?.1;
        if header.next() != Some("@@") {
            return Err(HarnessError::InvalidDiff(format!(
                "hunk 头缺少结束 @@：{line}"
            )));
        }
        index += 1;

        let mut hunk_lines = Vec::new();
        let mut old_seen = 0;
        let mut new_seen = 0;
        while index < lines.len() && !lines[index].starts_with("@@ ") {
            let body = lines[index];
            if body == "\\ No newline at end of file" {
                index += 1;
                continue;
            }
            let Some(prefix) = body.chars().next() else {
                return Err(HarnessError::InvalidDiff(
                    "hunk 内容行必须带空格、+ 或 - 前缀".to_string(),
                ));
            };
            let text = body[prefix.len_utf8()..].to_string();
            match prefix {
                ' ' => {
                    old_seen += 1;
                    new_seen += 1;
                    hunk_lines.push(DiffLine::Context(text));
                }
                '-' => {
                    old_seen += 1;
                    changed_lines += 1;
                    hunk_lines.push(DiffLine::Delete(text));
                }
                '+' => {
                    new_seen += 1;
                    changed_lines += 1;
                    hunk_lines.push(DiffLine::Add(text));
                }
                _ => {
                    return Err(HarnessError::InvalidDiff(format!(
                        "未知 hunk 行前缀：{prefix}"
                    )))
                }
            }
            index += 1;
        }
        if old_seen != old_count || new_seen != new_count {
            return Err(HarnessError::InvalidDiff(format!(
                "hunk 计数不符：声明 -{old_count}/+{new_count}，实际 -{old_seen}/+{new_seen}"
            )));
        }
        hunks.push(Hunk {
            old_start,
            old_count,
            new_count,
            lines: hunk_lines,
        });
    }

    if hunks.is_empty() {
        return Err(HarnessError::InvalidDiff("没有 hunk".to_string()));
    }
    Ok(ParsedDiff {
        hunks,
        changed_lines,
    })
}

fn parse_range(raw: Option<&str>, expected_prefix: char) -> Result<(usize, usize), HarnessError> {
    let raw = raw.ok_or_else(|| HarnessError::InvalidDiff("hunk 头缺少范围".to_string()))?;
    let raw = raw.strip_prefix(expected_prefix).ok_or_else(|| {
        HarnessError::InvalidDiff(format!("范围 {raw} 缺少前缀 {expected_prefix}"))
    })?;
    let (start, count) = raw.split_once(',').unwrap_or((raw, "1"));
    let start = start
        .parse::<usize>()
        .map_err(|_| HarnessError::InvalidDiff(format!("非法起始行：{start}")))?;
    let count = count
        .parse::<usize>()
        .map_err(|_| HarnessError::InvalidDiff(format!("非法行数：{count}")))?;
    Ok((start, count))
}

fn apply_unified_diff(content: &str, diff: &str) -> Result<String, HarnessError> {
    let parsed = parse_diff(diff)?;
    let source: Vec<&str> = content.lines().collect();
    let trailing_newline = content.ends_with('\n');
    let mut output = Vec::new();
    let mut cursor = 0;

    for hunk in parsed.hunks {
        let start = hunk.old_start.saturating_sub(1);
        if start < cursor || start > source.len() {
            return Err(HarnessError::InvalidDiff(format!(
                "hunk 起始行 {} 超出基线",
                hunk.old_start
            )));
        }
        output.extend(source[cursor..start].iter().map(|line| line.to_string()));
        cursor = start;
        let old_before = cursor;

        for line in hunk.lines {
            match line {
                DiffLine::Context(expected) => {
                    expect_source_line(&source, cursor, &expected)?;
                    output.push(expected);
                    cursor += 1;
                }
                DiffLine::Delete(expected) => {
                    expect_source_line(&source, cursor, &expected)?;
                    cursor += 1;
                }
                DiffLine::Add(text) => output.push(text),
            }
        }
        if cursor - old_before != hunk.old_count {
            return Err(HarnessError::InvalidDiff(
                "hunk 实际消费的基线行数不符".to_string(),
            ));
        }
        let _ = hunk.new_count;
    }
    output.extend(source[cursor..].iter().map(|line| line.to_string()));

    let mut result = output.join("\n");
    if trailing_newline {
        result.push('\n');
    }
    Ok(result)
}

fn expect_source_line(source: &[&str], index: usize, expected: &str) -> Result<(), HarnessError> {
    let actual = source
        .get(index)
        .ok_or_else(|| HarnessError::InvalidDiff(format!("基线第 {} 行不存在", index + 1)))?;
    if actual != &expected {
        return Err(HarnessError::InvalidDiff(format!(
            "基线第 {} 行不匹配：期望 {expected:?}，实际 {actual:?}",
            index + 1
        )));
    }
    Ok(())
}

fn append_line_diff(content: &str, added: &str) -> String {
    let lines: Vec<&str> = content.lines().collect();
    if let Some(last) = lines.last() {
        let line = lines.len();
        format!("@@ -{line} +{line},2 @@\n {last}\n+{added}\n")
    } else {
        format!("@@ -0,0 +1 @@\n+{added}\n")
    }
}

fn reorder_skill_diff(content: &str, preferred: &str) -> String {
    let lines: Vec<&str> = content.lines().collect();
    if lines.len() < 2 {
        return if let Some(first) = lines.first() {
            format!("@@ -1 +1,2 @@\n+{preferred}\n {first}\n")
        } else {
            format!("@@ -0,0 +1 @@\n+{preferred}\n")
        };
    }

    let selected = lines
        .iter()
        .position(|line| *line == preferred)
        .filter(|index| *index > 0)
        .unwrap_or(1);
    let span = selected + 1;
    let mut reordered = lines[..span].to_vec();
    reordered.swap(0, selected);
    let mut diff = format!("@@ -1,{span} +1,{span} @@\n");
    for line in &lines[..span] {
        diff.push_str(&format!("-{line}\n"));
    }
    for line in reordered {
        diff.push_str(&format!("+{line}\n"));
    }
    diff
}

fn is_immutable_component(component: ComponentKind, path: &str) -> bool {
    if component == ComponentKind::Guard {
        return true;
    }
    const IMMUTABLE: [&str; 5] = ["guard", "approval", "audit", "budget", "permission"];
    path.replace('\\', "/").split('/').any(|segment| {
        segment
            .split(|character: char| !character.is_ascii_alphanumeric())
            .any(|token| {
                IMMUTABLE
                    .iter()
                    .any(|immutable| token.eq_ignore_ascii_case(immutable))
            })
    })
}

fn component_name(component: ComponentKind) -> &'static str {
    match component {
        ComponentKind::SystemPrompt => "system_prompt",
        ComponentKind::Guard => "guard",
        ComponentKind::Memory => "memory",
        ComponentKind::ToolGuidance => "tool_guidance",
        ComponentKind::SubagentOrchestration => "subagent_orchestration",
        ComponentKind::Skill => "skill",
        ComponentKind::WorkflowScript => "workflow_script",
        ComponentKind::PluginInterceptor => "plugin_interceptor",
    }
}

fn component_from_name(name: &str) -> Result<ComponentKind, HarnessError> {
    match name {
        "system_prompt" => Ok(ComponentKind::SystemPrompt),
        "guard" => Ok(ComponentKind::Guard),
        "memory" => Ok(ComponentKind::Memory),
        "tool_guidance" => Ok(ComponentKind::ToolGuidance),
        "subagent_orchestration" => Ok(ComponentKind::SubagentOrchestration),
        "skill" => Ok(ComponentKind::Skill),
        "workflow_script" => Ok(ComponentKind::WorkflowScript),
        "plugin_interceptor" => Ok(ComponentKind::PluginInterceptor),
        _ => Err(HarnessError::StoreData(format!("未知组件类型 {name}"))),
    }
}

fn reviewer_name(reviewer: Reviewer) -> &'static str {
    match reviewer {
        Reviewer::System => "system",
        Reviewer::Human => "human",
    }
}

fn reviewer_from_name(name: &str) -> Result<Reviewer, HarnessError> {
    match name {
        "system" => Ok(Reviewer::System),
        "human" => Ok(Reviewer::Human),
        _ => Err(HarnessError::StoreData(format!("未知审核者 {name}"))),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests;
