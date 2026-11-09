from __future__ import annotations

import copy
import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from harnessmm import (  # noqa: E402
    DecisionNode,
    EpisodeState,
    EdgController,
    ModelStep,
    evaluate_code,
    parse_openai_response,
    render_report,
    run_episode,
    summarize_results,
    vendor_dataset,
)


TASK = {
    "task_id": "HumanEval/test",
    "prompt": "def add_one(x: int) -> int:\n    \"\"\"Return x + 1.\"\"\"\n",
    "entry_point": "add_one",
    "test": "def check(candidate):\n    assert candidate(1) == 2\n    assert candidate(-1) == 0\n",
}
GOOD_CODE = "def add_one(x: int) -> int:\n    return x + 1\n"
BAD_CODE = "def add_one(x: int) -> int:\n    return x\n"
CONTINUATION = ["run_tests", "submit"]


class FakeProvider:
    def __init__(self, steps):
        self.steps = list(steps)
        self.calls = []

    def complete(self, messages, tools):
        self.calls.append({"messages": copy.deepcopy(messages), "tools": copy.deepcopy(tools)})
        if not self.steps:
            raise AssertionError("fake provider received an unexpected model call")
        return self.steps.pop(0)


def write_step(code=GOOD_CODE, actor=30, continuation=CONTINUATION):
    return ModelStep(
        action="write_solution",
        args={"code": code, "continuation": continuation},
        actor_tokens=actor,
        prompt_tokens=100,
        total_tokens=100 + actor,
        usage_estimated=False,
        raw={"fake": True},
    )


def action_step(action, actor=10):
    return ModelStep(
        action=action,
        args={},
        actor_tokens=actor,
        prompt_tokens=100,
        total_tokens=100 + actor,
        usage_estimated=False,
        raw={"fake": True},
    )


def test_guard_hit_still_requires_real_test_and_submit_guards():
    state = EpisodeState(
        task_hash="task",
        solution_hash="solution",
        completed=["write_solution"],
    )
    controller = EdgController(enabled=True)
    run = DecisionNode("n1", "run_tests", {}, "write_solution", "task", "solution")
    submit = DecisionNode("n2", "submit", {}, "n1", "task", "solution")

    assert controller.decide(run, state).hit
    state.completed.append("n1")
    state.last_test_pass = False
    denied = controller.decide(submit, state)
    assert not denied.hit
    assert denied.reason == "TEST_NOT_PASSED"

    state.last_test_pass = True
    assert controller.decide(submit, state).hit


def test_guard_rejects_drift_and_unexpected_evidence():
    controller = EdgController(enabled=True)
    node = DecisionNode("n1", "run_tests", {}, "write_solution", "task", "solution")
    changed = EpisodeState("task", "changed", ["write_solution"])
    assert controller.decide(node, changed).reason == "SOLUTION_CHANGED"

    unexpected = EpisodeState("task", "solution", ["write_solution"], unexpected_evidence=True)
    assert controller.decide(node, unexpected).reason == "NEW_EVIDENCE"

    disabled = EdgController(enabled=False)
    valid = EpisodeState("task", "solution", ["write_solution"])
    assert disabled.decide(node, valid).reason == "DISABLED"


def test_evaluate_code_compiles_and_runs_official_style_tests():
    result = evaluate_code(TASK, GOOD_CODE, timeout_seconds=5)
    assert result["compile_pass"] is True
    assert result["test_pass"] is True
    assert result["exit_code"] == 0
    assert "HUMANEVAL_TEST_PASS" in result["stdout"]

    bad = evaluate_code(TASK, BAD_CODE, timeout_seconds=5)
    assert bad["compile_pass"] is True
    assert bad["test_pass"] is False
    assert bad["exit_code"] != 0


def test_two_arms_differ_only_by_edg_and_never_skip_execution():
    baseline_provider = FakeProvider([write_step(), action_step("run_tests"), action_step("submit")])
    edg_provider = FakeProvider([write_step()])

    baseline = run_episode(TASK, baseline_provider, edg_enabled=False, max_attempts=3)
    edg = run_episode(TASK, edg_provider, edg_enabled=True, max_attempts=3)

    assert baseline_provider.calls[0]["messages"] == edg_provider.calls[0]["messages"]
    assert baseline_provider.calls[0]["tools"] == edg_provider.calls[0]["tools"]
    assert baseline["model_calls"] == 3
    assert edg["model_calls"] == 1
    assert edg["skipped_callbacks"] == 2
    assert baseline["test_runs"] == edg["test_runs"] == 1
    assert baseline["submit_runs"] == edg["submit_runs"] == 1
    assert baseline["success"] and edg["success"]
    assert baseline["actor_tokens"] == 50
    assert edg["actor_tokens"] == 30
    assert edg["required_steps_complete"]


def test_failed_test_falls_back_to_same_repair_loop_in_both_arms():
    baseline_provider = FakeProvider([
        write_step(BAD_CODE),
        action_step("run_tests"),
        write_step(GOOD_CODE),
        action_step("run_tests"),
        action_step("submit"),
    ])
    edg_provider = FakeProvider([write_step(BAD_CODE), write_step(GOOD_CODE)])

    baseline = run_episode(TASK, baseline_provider, edg_enabled=False, max_attempts=3)
    edg = run_episode(TASK, edg_provider, edg_enabled=True, max_attempts=3)

    assert not baseline["pass_at_1"] and not edg["pass_at_1"]
    assert baseline["success"] and edg["success"]
    assert baseline["repairs"] == edg["repairs"] == 1
    assert baseline["test_runs"] == edg["test_runs"] == 2
    assert edg["submit_runs"] == 1
    assert any(event["reason"] == "TEST_NOT_PASSED" for event in edg["guard_events"])


def test_missing_usage_is_explicit_and_excluded_from_main_reduction():
    payload = {"choices": [{"message": {"tool_calls": [{
        "id": "1",
        "type": "function",
        "function": {"name": "submit", "arguments": "{}"},
    }]}}]}
    step = parse_openai_response(payload)
    assert step.usage_estimated
    assert step.actor_tokens == 0

    base = run_episode(TASK, FakeProvider([write_step(), action_step("run_tests"), action_step("submit")]), False)
    edg = run_episode(TASK, FakeProvider([write_step()]), True)
    edg["usage_estimated"] = True
    summary = summarize_results([base], [edg])
    assert summary["comparison"]["estimated"] is True
    assert summary["comparison"]["actor_token_reduction"] is None
    assert summary["comparison"]["main_conclusion_eligible"] is False


def test_quality_regression_is_counterexample_not_success():
    base = run_episode(TASK, FakeProvider([write_step(), action_step("run_tests"), action_step("submit")]), False)
    edg = run_episode(TASK, FakeProvider([write_step()]), True)
    edg["success"] = False
    edg["pass_at_1"] = False
    summary = summarize_results([base], [edg])
    assert summary["run_valid"] is False
    assert summary["quality"]["not_regressed"] is False
    assert summary["counterexample"]["present"] is True
    assert summary["goal_attained"] is False


def test_skipped_required_step_invalidates_token_accounting():
    base = run_episode(TASK, FakeProvider([write_step(), action_step("run_tests"), action_step("submit")]), False)
    edg = run_episode(TASK, FakeProvider([write_step()]), True)
    edg["required_steps_complete"] = False
    edg["test_runs"] = 0
    summary = summarize_results([base], [edg])
    assert summary["comparison"]["token_accounting_eligible"] is False
    assert summary["comparison"]["actor_token_reduction"] is None
    assert summary["run_valid"] is False


def test_equal_quality_is_reported_as_not_improved():
    base = run_episode(TASK, FakeProvider([write_step(), action_step("run_tests"), action_step("submit")]), False)
    edg = run_episode(TASK, FakeProvider([write_step()]), True)
    summary = summarize_results([base], [edg])
    assert summary["quality"]["not_regressed"] is True
    assert summary["quality"]["improved"] is False
    assert summary["quality"]["status"] == "持平"
    assert summary["goal_attained"] is False


def test_vendor_dataset_records_hashes_and_exact_task_count(tmp_path):
    import gzip

    source = tmp_path / "source.jsonl.gz"
    with gzip.open(source, "wt", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps(TASK, ensure_ascii=False) + "\n")
        handle.write(json.dumps({**TASK, "task_id": "HumanEval/other"}, ensure_ascii=False) + "\n")
    output = tmp_path / "subset.jsonl"
    manifest = tmp_path / "manifest.json"
    written = vendor_dataset(source, output, manifest, limit=1)
    assert written == 1
    metadata = json.loads(manifest.read_text(encoding="utf-8"))
    assert metadata["task_count"] == 1
    assert metadata["source_sha256"]
    assert metadata["subset_sha256"]
    assert len(metadata["tasks"][0]["sha256"]) == 64
    assert len(output.read_text(encoding="utf-8").splitlines()) == 1


def test_report_contains_quality_pairs_counterexample_and_paper_correction():
    base = run_episode(TASK, FakeProvider([write_step(), action_step("run_tests"), action_step("submit")]), False)
    edg = run_episode(TASK, FakeProvider([write_step()]), True)
    summary = summarize_results([base], [edg])
    report = render_report(
        summary,
        [base],
        [edg],
        config={
            "command": "python bench/harnessmm/run.py live --limit 1",
            "dataset_tasks": 1,
            "dataset_total": 164,
            "model": "qwen3:4b",
            "seed": 42,
            "temperature": 0,
        },
    )
    assert "逐题质量对照" in report
    assert "arXiv:2610.32813" in report
    assert "2610.28123" in report
    assert "不是论文的完整集" in report
    assert "bench/harnessmm/" in report
    assert "HumanEval/test" in report
