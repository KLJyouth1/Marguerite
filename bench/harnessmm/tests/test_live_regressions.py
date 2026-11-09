from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from harnessmm import ModelStep, run_episode  # noqa: E402

TASK = {
    "task_id": "HumanEval/repeated-write",
    "prompt": "def add_one(x: int) -> int:\n    pass\n",
    "entry_point": "add_one",
    "test": "def check(candidate):\n    assert candidate(1) == 2\n",
}
CODE = "def add_one(x: int) -> int:\n    return x + 1\n"


class Provider:
    def __init__(self, actions):
        self.actions = list(actions)

    def complete(self, messages, tools):
        action, args = self.actions.pop(0)
        return ModelStep(action, args, 1, 1, 2, False, {"recorded": True})


def write(code=CODE):
    return "write_solution", {"code": code, "continuation": ["run_tests", "submit"]}


def test_rewrite_before_first_test_is_not_a_skipped_required_step():
    result = run_episode(
        TASK,
        Provider([write(), write(), ("run_tests", {}), ("submit", {})]),
        edg_enabled=False,
    )
    assert result["success"] is True
    assert result["attempts"] == 2
    assert result["test_runs"] == 1
    assert result["pass_at_1"] is True
    assert result["repairs"] == 0
    assert result["required_steps_complete"] is True


def test_changed_code_before_first_test_is_not_pass_at_1_but_is_fully_validated():
    changed = "def add_one(x: int) -> int:\n    return x + 2 - 1\n"
    result = run_episode(
        TASK,
        Provider([write(), write(changed), ("run_tests", {}), ("submit", {})]),
        edg_enabled=False,
    )
    assert result["success"] is True
    assert result["pass_at_1"] is False
    assert result["required_steps_complete"] is True
    assert result["test_history"][-1]["solution_sha256"] == result["tested_solution_hash"]


def test_string_wrapped_code_is_normalized_in_both_arms_and_still_tested():
    result = run_episode(
        TASK,
        Provider([("write_solution", {"code": {"type": "string", "content": CODE}, "continuation": ["run_tests", "submit"]})]),
        edg_enabled=True,
    )
    assert result["success"] is True
    assert result["final_code"] == CODE
    assert result["test_runs"] == 1
    assert result["skipped_callbacks"] == 2
    assert result["required_steps_complete"] is True
