from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))

from harnessmm import ModelStep, run_episode, summarize_results  # noqa: E402

TASK = {
    "task_id": "HumanEval/verify",
    "prompt": "def add_one(x: int) -> int:\n    pass\n",
    "entry_point": "add_one",
    "test": "def check(candidate):\n    assert candidate(1) == 2\n",
}
CODE = "def add_one(x: int) -> int:\n    return x + 1\n"


class Provider:
    def __init__(self, actions):
        self.actions = list(actions)
        self.index = 0

    def complete(self, messages, tools):
        self.index += 1
        action, args = self.actions.pop(0)
        raw = {
            "choices": [{"message": {"tool_calls": [{
                "id": f"call-{self.index}",
                "type": "function",
                "function": {"name": action, "arguments": json.dumps(args)},
            }]}}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7},
        }
        return ModelStep(action, args, 2, 5, 7, False, raw, f"call-{self.index}")


def make_run(tmp_path):
    spec = importlib.util.spec_from_file_location("harnessmm_cli", HERE / "run.py")
    cli = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cli)
    source = tmp_path / "run"
    write = ("write_solution", {"code": CODE, "continuation": ["run_tests", "submit"]})
    baseline = run_episode(TASK, Provider([write, ("run_tests", {}), ("submit", {})]), False)
    edg = run_episode(TASK, Provider([write]), True)
    cli.save_episode(source, baseline)
    cli.save_episode(source, edg)
    summary = summarize_results([baseline], [edg])
    cli.write_json(source / "summary.json", summary)
    dataset = tmp_path / "dataset.jsonl"
    dataset.write_text(json.dumps(TASK) + "\n", encoding="utf-8")
    cli.write_json(source / "config.json", {"command": "fake", "model": "fake", "dataset_tasks": 1, "dataset": str(dataset)})
    return source, baseline, edg


def load_verifier():
    spec = importlib.util.spec_from_file_location("harnessmm_verify", HERE / "verify.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_verify_run_recomputes_usage_reduction_and_reexecutes_artifacts(tmp_path):
    source, _, _ = make_run(tmp_path)
    verify = load_verifier()
    report = verify.verify_run(source)
    assert report["passed"] is True
    assert report["checks"]["raw_usage"]["passed"] is True
    assert report["checks"]["summary_math"]["passed"] is True
    assert report["checks"]["artifact_reexecution"]["passed"] is True
    assert report["network_calls"] == 0


def test_verify_run_rejects_raw_usage_tampering(tmp_path):
    source, _, _ = make_run(tmp_path)
    raw_path = source / "raw" / "edg_off" / "HumanEval_verify" / "call-001.json"
    payload = json.loads(raw_path.read_text(encoding="utf-8"))
    payload["usage"]["completion_tokens"] += 1
    raw_path.write_text(json.dumps(payload), encoding="utf-8")
    verify = load_verifier()
    report = verify.verify_run(source)
    assert report["passed"] is False
    assert report["checks"]["raw_usage"]["passed"] is False


def test_verify_run_accepts_product_request_response_envelope(tmp_path):
    source, _, _ = make_run(tmp_path)
    for path in (source / "raw").rglob("*.json"):
        payload = json.loads(path.read_text(encoding="utf-8"))
        path.write_text(json.dumps({"request": {"messages": []}, "response": payload}), encoding="utf-8")
    verify = load_verifier()
    report = verify.verify_run(source)
    assert report["passed"] is True
    assert report["checks"]["raw_usage"]["passed"] is True


def test_verify_product_usage_db_matches_raw_ledger(tmp_path):
    import sqlite3

    source, baseline, edg = make_run(tmp_path)
    summary_path = source / "summary.json"
    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    summary["mode"] = "product-proxy-live"
    summary_path.write_text(json.dumps(summary), encoding="utf-8")
    for task in (baseline, edg):
        config_dir = source / "work" / task["arm"] / task["task_id"].replace("/", "_") / "config"
        config_dir.mkdir(parents=True)
        connection = sqlite3.connect(config_dir / "usage.db")
        connection.execute("CREATE TABLE usage_events (prompt_tokens INTEGER, completion_tokens INTEGER, total_tokens INTEGER)")
        for _ in range(task["model_calls"]):
            connection.execute("INSERT INTO usage_events VALUES (5, 2, 7)")
        connection.commit()
        connection.close()
    verify = load_verifier()
    report = verify.verify_run(source)
    assert report["passed"] is True
    assert report["checks"]["product_usage_db"]["passed"] is True
