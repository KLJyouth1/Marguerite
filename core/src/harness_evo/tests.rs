use super::*;
use std::fs;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "marguerite-harness-evo-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn join(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn version(component: ComponentKind, path: &str, content: &str) -> HarnessVersion {
    HarnessVersion::new(1, component, path, content)
}

fn source(rule: &str) -> ProposalSource {
    ProposalSource::DeterministicRule {
        rule: rule.to_string(),
        failure_id: "failure-1".to_string(),
    }
}

fn task() -> ProbeTask {
    ProbeTask {
        id: "task-1".to_string(),
        input: "repair the failing tool workflow".to_string(),
    }
}

fn failure() -> FailureTrace {
    FailureTrace {
        id: "failure-1".to_string(),
        task: task().input,
        error_text: "tool output was not verified".to_string(),
        tool_calls: vec![ToolCall {
            name: "write_file".to_string(),
            args_hash: sha256_hex(br#"{"path":"artifact.txt"}"#),
        }],
    }
}

fn bases() -> Vec<HarnessVersion> {
    vec![
        version(
            ComponentKind::ToolGuidance,
            "tool_guidance/tools.md",
            "tool_guidance: default",
        ),
        version(
            ComponentKind::Skill,
            "skill/selection.txt",
            "filesystem\nshell",
        ),
        version(
            ComponentKind::WorkflowScript,
            "workflow_script/acceptance.txt",
            "acceptance: exit_zero",
        ),
    ]
}

fn store(dir: &TestDir) -> HarnessStore {
    HarnessStore::open(dir.join("harness-evolution.db")).unwrap()
}

fn engine(store: HarnessStore, dir: &TestDir, budget: Budget) -> EvolutionEngine {
    EvolutionEngine::new(store, dir.join("probe-runs"), budget)
}

fn trace(run_id: &str, exit_code: i32, completed: bool) -> ProbeTrace {
    ProbeTrace {
        run_id: run_id.to_string(),
        provider_notice: PROVIDER_DISCLAIMER.to_string(),
        work_dir: PathBuf::from(format!("E:/probe/{run_id}")),
        side_effect_namespace: PathBuf::from(format!("E:/probe/{run_id}/effects")),
        tool_calls: vec![ToolCall {
            name: "deterministic_fake".to_string(),
            args_hash: sha256_hex(run_id.as_bytes()),
        }],
        exit_code,
        error_text: if exit_code == 0 {
            String::new()
        } else {
            "synthetic failure".to_string()
        },
        artifacts: Vec::new(),
        input_tokens: 10,
        output_tokens: 5,
        wall_clock_ms: 1,
        completed,
    }
}

#[test]
fn immutable_component_candidate_is_rejected() {
    let dir = TestDir::new("immutable");
    let store = store(&dir);
    let active = version(
        ComponentKind::ToolGuidance,
        "tool_guidance/tools.md",
        "keep_existing_policy",
    );
    store.activate_version(&active, Reviewer::System).unwrap();

    let approval = version(
        ComponentKind::Guard,
        "approval/policy.rs",
        "require_approval\naudit_log",
    );
    let candidate = Candidate::new(
        &approval,
        "@@ -1,2 +1,1 @@\n-require_approval\n audit_log\n",
        source("delete_approval_check"),
    )
    .unwrap();
    let report = engine(store, &dir, Budget::default())
        .run_candidates(&task(), &[approval], &[candidate], Reviewer::System)
        .unwrap();

    assert!(matches!(
        report.decisions[0].decision,
        Decision::Rejected {
            reason: RejectionReason::ImmutableComponent
        }
    ));
    let store = HarnessStore::open(dir.join("harness-evolution.db")).unwrap();
    assert_eq!(store.active_version().unwrap().unwrap(), active);
    assert!(!store
        .audit_entries()
        .unwrap()
        .iter()
        .any(|entry| entry.event_type == "probe.pair"));
}

#[test]
fn equal_score_candidate_is_rejected() {
    let pair = ProbePair {
        baseline: trace("baseline", 0, true),
        candidate: trace("candidate", 0, true),
    };
    let record = compose("candidate-1", &pair);
    assert_eq!(record.baseline_score, record.candidate_score);
    assert!(matches!(
        record.decision,
        Decision::Rejected {
            reason: RejectionReason::NotStrictlyBetter
        }
    ));
}

#[test]
fn dual_tracks_are_isolated() {
    let dir = TestDir::new("isolation");
    let base = version(
        ComponentKind::ToolGuidance,
        "tool_guidance/tools.md",
        "tool_guidance: default",
    );
    let candidate = Candidate::new(
        &base,
        "@@ -1 +1,2 @@\n tool_guidance: default\n+tool_guidance: read_before_write\n",
        source("add_tool_guidance"),
    )
    .unwrap();
    let pair = ProbeExecutor::new(dir.join("probe"))
        .probe(&task(), &base, &candidate)
        .unwrap();

    assert_ne!(pair.baseline.run_id, pair.candidate.run_id);
    assert_ne!(pair.baseline.work_dir, pair.candidate.work_dir);
    assert_ne!(
        pair.baseline.side_effect_namespace,
        pair.candidate.side_effect_namespace
    );
    assert!(!pair.candidate.work_dir.starts_with(&pair.baseline.work_dir));
    assert!(!pair.baseline.work_dir.starts_with(&pair.candidate.work_dir));
    assert_eq!(
        fs::read_dir(&pair.baseline.side_effect_namespace)
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        fs::read_dir(&pair.candidate.side_effect_namespace)
            .unwrap()
            .count(),
        1
    );
    assert!(!pair
        .candidate
        .side_effect_namespace
        .join("baseline-artifact.txt")
        .exists());
    assert!(!pair
        .baseline
        .side_effect_namespace
        .join("candidate-artifact.txt")
        .exists());
    let baseline_bytes = fs::read(&pair.baseline.artifacts[0].path).unwrap();
    let candidate_bytes = fs::read(&pair.candidate.artifacts[0].path).unwrap();
    assert_ne!(baseline_bytes, candidate_bytes);
    assert_eq!(
        sha256_hex(&baseline_bytes),
        pair.baseline.artifacts[0].sha256
    );
    assert_eq!(
        sha256_hex(&candidate_bytes),
        pair.candidate.artifacts[0].sha256
    );
    assert_eq!(pair.baseline.provider_notice, PROVIDER_DISCLAIMER);
    assert_eq!(pair.candidate.provider_notice, PROVIDER_DISCLAIMER);
}

#[test]
fn budget_exceeded_aborts_and_keeps_trace() {
    let dir = TestDir::new("budget");
    let store = store(&dir);
    let base = bases();
    store.activate_version(&base[0], Reviewer::System).unwrap();
    let budget = Budget {
        max_total_tokens: 0,
        ..Budget::default()
    };
    let report = engine(store, &dir, budget)
        .run(&task(), &failure(), &base, Reviewer::System)
        .unwrap();

    assert!(matches!(
        report.decisions[0].decision,
        Decision::Aborted {
            reason: AbortReason::Budget
        }
    ));
    assert!(report.consumed_tokens > 0);
    let store = HarnessStore::open(dir.join("harness-evolution.db")).unwrap();
    let audits = store.audit_entries().unwrap();
    assert!(audits.iter().any(|entry| entry.event_type == "probe.pair"));
    assert!(audits.iter().any(|entry| entry.event_type == "decision"
        && entry.payload_json.contains("aborted")
        && entry.payload_json.contains("budget")));
    assert_eq!(store.active_version().unwrap().unwrap(), base[0]);
}

#[test]
fn rollback_restores_previous_version() {
    let dir = TestDir::new("rollback");
    let store = store(&dir);
    let base = bases();
    store.activate_version(&base[0], Reviewer::System).unwrap();
    let original_hash = base[0].hash().to_string();
    let report = engine(store, &dir, Budget::default())
        .run(&task(), &failure(), &base, Reviewer::System)
        .unwrap();
    assert!(matches!(report.decisions[0].decision, Decision::Accepted));

    let store = HarnessStore::open(dir.join("harness-evolution.db")).unwrap();
    assert_ne!(
        store.active_version().unwrap().unwrap().hash(),
        original_hash
    );
    let restored = store.rollback_to(1, Reviewer::Human).unwrap();
    assert_eq!(restored.hash(), original_hash);
    assert_eq!(
        store.active_version().unwrap().unwrap().hash(),
        original_hash
    );
    assert!(store.audit_entries().unwrap().iter().any(|entry| {
        entry.event_type == "rollback"
            && entry.reviewer == Reviewer::Human
            && entry.payload_json.contains(&original_hash)
    }));
}

#[test]
fn single_edit_cap_enforced() {
    let dir = TestDir::new("diff-cap");
    let base = version(
        ComponentKind::ToolGuidance,
        "tool_guidance/tools.md",
        "one\ntwo",
    );
    let candidate = Candidate::new(
        &base,
        "@@ -1,2 +1,2 @@\n-one\n-two\n+first\n+second\n",
        source("oversized_edit"),
    )
    .unwrap();
    let report = engine(store(&dir), &dir, Budget::default())
        .with_max_diff_lines(1)
        .run_candidates(&task(), &[base], &[candidate], Reviewer::System)
        .unwrap();
    assert!(matches!(
        report.decisions[0].decision,
        Decision::Rejected {
            reason: RejectionReason::DiffTooLarge {
                actual: 4,
                limit: 1
            }
        }
    ));
}

#[test]
fn deterministic_propose_emits_three_single_edit_candidates() {
    let candidates = Proposer {
        max_diff_lines: DEFAULT_MAX_DIFF_LINES,
    }
    .propose(&failure(), &bases());
    assert_eq!(candidates.len(), 3);
    let rules: Vec<String> = candidates
        .iter()
        .map(|candidate| match &candidate.source {
            ProposalSource::DeterministicRule { rule, .. } => rule.clone(),
        })
        .collect();
    assert_eq!(
        rules,
        vec![
            "add_tool_guidance",
            "reorder_skill_selection",
            "add_acceptance_check"
        ]
    );
    for candidate in candidates {
        candidate.validate(DEFAULT_MAX_DIFF_LINES).unwrap();
        assert_eq!(candidate.diff.matches("@@ -").count(), 1);
    }
}

#[test]
fn closed_loop_accepts_strictly_better_candidate_and_audits() {
    let dir = TestDir::new("closed-loop");
    let store = store(&dir);
    let base = bases();
    store.activate_version(&base[0], Reviewer::System).unwrap();
    let report = engine(store, &dir, Budget::default())
        .run(&task(), &failure(), &base, Reviewer::System)
        .unwrap();

    assert!(matches!(report.decisions[0].decision, Decision::Accepted));
    let candidate_score = report.decisions[0].candidate_score.unwrap();
    let baseline_score = report.decisions[0].baseline_score.unwrap();
    assert!(candidate_score > baseline_score);
    let store = HarnessStore::open(dir.join("harness-evolution.db")).unwrap();
    assert_eq!(store.active_version().unwrap().unwrap().version, 2);
    let events: Vec<String> = store
        .audit_entries()
        .unwrap()
        .into_iter()
        .map(|entry| entry.event_type)
        .collect();
    for expected in ["proposal", "probe.pair", "decision", "activate"] {
        assert!(
            events.iter().any(|event| event == expected),
            "missing {expected}"
        );
    }
}

#[test]
fn incomplete_track_is_inconclusive() {
    let pair = ProbePair {
        baseline: trace("baseline", 0, true),
        candidate: trace("candidate", 0, false),
    };
    assert!(matches!(
        compose("candidate-1", &pair).decision,
        Decision::Inconclusive { .. }
    ));
}
