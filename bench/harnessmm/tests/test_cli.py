from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))

from harnessmm import ActorBudgetExceeded, ModelStep, run_episode  # noqa: E402


def test_replay_cli_is_offline_deterministic_and_executes_required_steps(tmp_path):
    fixture = HERE / "fixtures" / "replay.json"
    outputs = []
    for name in ("replay-a", "replay-b"):
        output = tmp_path / name
        completed = subprocess.run(
            [sys.executable, str(HERE / "run.py"), "replay", "--fixture", str(fixture), "--output", str(output)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
            timeout=30,
        )
        assert completed.returncode == 0, completed.stderr
        outputs.append(output)
    first = json.loads((outputs[0] / "summary.json").read_text(encoding="utf-8"))
    second = json.loads((outputs[1] / "summary.json").read_text(encoding="utf-8"))
    assert first == second
    assert first["mode"] == "replay"
    assert first["replay_validation"]["passed"] is True
    assert first["arms"]["edg_off"]["test_runs"] == 1
    assert first["arms"]["edg_on"]["test_runs"] == 1
    assert first["arms"]["edg_on"]["skipped_callbacks"] == 2
    assert first["comparison"]["estimated"] is True
    assert first["comparison"]["actor_token_reduction"] is None
    assert (outputs[0] / "report.md").is_file()


def test_actor_budget_abort_preserves_real_usage_and_invalidates_run():
    task = {
        "task_id": "HumanEval/budget",
        "prompt": "def f() -> int:\n    pass\n",
        "entry_point": "f",
        "test": "def check(candidate):\n    assert candidate() == 1\n",
    }

    class Provider:
        def complete(self, messages, tools):
            raise ActorBudgetExceeded("cap reached")

    result = run_episode(task, Provider(), edg_enabled=True)
    assert result["usage_estimated"] is True
    assert result["required_steps_complete"] is False
    assert "ACTOR_BUDGET_EXCEEDED" in result["protocol_errors"]
    assert result["actor_tokens"] == 0
