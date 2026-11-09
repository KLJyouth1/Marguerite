from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))

from harnessmm import ModelStep, run_episode, sha256_text, summarize_results  # noqa: E402

TASK = {
    "task_id": "HumanEval/recollect",
    "prompt": "def add_one(x: int) -> int:\n    pass\n",
    "entry_point": "add_one",
    "test": "def check(candidate):\n    assert candidate(1) == 2\n",
}
CODE = "def add_one(x: int) -> int:\n    return x + 1\n"
CHANGED = "def add_one(x: int) -> int:\n    return x + 2 - 1\n"


def raw(action, args, index):
    return {
        "choices": [{"message": {"tool_calls": [{
            "id": f"call-{index}",
            "type": "function",
            "function": {"name": action, "arguments": json.dumps(args)},
        }]}}],
        "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7},
    }


class Provider:
    def __init__(self, actions):
        self.actions = list(actions)
        self.index = 0

    def complete(self, messages, tools):
        self.index += 1
        action, args = self.actions.pop(0)
        return ModelStep(action, args, 2, 5, 7, False, raw(action, args, self.index), f"call-{self.index}")


def write(code):
    return "write_solution", {"code": code, "continuation": ["run_tests", "submit"]}


def test_recollect_repairs_quality_without_changing_token_ledger(tmp_path):
    spec = importlib.util.spec_from_file_location("harnessmm_cli", HERE / "run.py")
    cli = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cli)
    spec2 = importlib.util.spec_from_file_location("harnessmm_recollect", HERE / "recollect.py")
    recollect = importlib.util.module_from_spec(spec2)
    spec2.loader.exec_module(recollect)

    source = tmp_path / "source"
    baseline = run_episode(TASK, Provider([write(CODE), write(CHANGED), ("run_tests", {}), ("submit", {})]), False)
    edg = run_episode(TASK, Provider([write(CODE)]), True)
    cli.save_episode(source, baseline)
    cli.save_episode(source, edg)
    config = {"command": "original live command", "model": "fake", "seed": 42, "temperature": 0, "dataset_tasks": 1, "dataset_total": 164}
    cli.write_json(source / "config.json", config)
    cli.write_json(source / "summary.json", summarize_results([baseline], [edg]))

    stored_path = source / "tasks" / "edg_off" / "HumanEval_recollect.json"
    stored = json.loads(stored_path.read_text(encoding="utf-8"))
    stored["pass_at_1"] = True
    stored["repairs"] = 1
    stored["required_steps_complete"] = False
    stored["tested_solution_hash"] = ""
    stored["test_history"][0].pop("solution_sha256")
    cli.write_json(stored_path, stored)

    output = tmp_path / "recollected"
    recollect.recollect_run(source, output, "recollect command")
    corrected = json.loads((output / "tasks" / "edg_off" / "HumanEval_recollect.json").read_text(encoding="utf-8"))
    original = json.loads(stored_path.read_text(encoding="utf-8"))
    assert original["pass_at_1"] is True
    assert corrected["pass_at_1"] is False
    assert corrected["repairs"] == 0
    assert corrected["required_steps_complete"] is True
    assert corrected["tested_solution_hash"] == sha256_text(CHANGED)
    assert corrected["actor_tokens"] == original["actor_tokens"]
    assert corrected["total_tokens"] == original["total_tokens"]
    summary = json.loads((output / "summary.json").read_text(encoding="utf-8"))
    assert summary["recollection"]["network_calls"] == 0
    assert summary["recollection"]["token_fields_unchanged"] is True
    assert (output / "report.md").is_file()
