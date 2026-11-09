#!/usr/bin/env python3
"""Independent evidence checks for a HarnessMM run. No model/network calls."""
from __future__ import annotations

import argparse
import json
import math
import sqlite3
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from harnessmm import evaluate_code, load_dataset, sha256_text, summarize_results  # noqa: E402

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")


def write_json(path: Path, value: Any) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def _same_number(left: Any, right: Any) -> bool:
    if left is None or right is None:
        return left is right
    if isinstance(left, (int, float)) and isinstance(right, (int, float)):
        return math.isclose(left, right, rel_tol=0.0, abs_tol=1e-12)
    return left == right


def verify_run(run_dir: Path) -> dict[str, Any]:
    config = json.loads((run_dir / "config.json").read_text(encoding="utf-8"))
    summary = json.loads((run_dir / "summary.json").read_text(encoding="utf-8"))
    baseline = [json.loads(path.read_text(encoding="utf-8")) for path in sorted((run_dir / "tasks" / "edg_off").glob("*.json"))]
    edg = [json.loads(path.read_text(encoding="utf-8")) for path in sorted((run_dir / "tasks" / "edg_on").glob("*.json"))]
    tasks = baseline + edg
    raw_errors = []
    for task in tasks:
        prompt_tokens = 0
        actor_tokens = 0
        total_tokens = 0
        complete_usage = True
        paths = task.get("raw_response_paths", [])
        for relative in paths:
            path = (run_dir / relative).resolve()
            if run_dir.resolve() not in path.parents:
                raw_errors.append(f"{task['arm']}/{task['task_id']}: raw path escapes run directory")
                continue
            if not path.is_file():
                raw_errors.append(f"{task['arm']}/{task['task_id']}: missing {relative}")
                complete_usage = False
                continue
            payload = json.loads(path.read_text(encoding="utf-8"))
            if "request" in payload and "response" in payload:
                payload = payload["response"]
            usage = payload.get("usage") or {}
            prompt = usage.get("prompt_tokens")
            actor = usage.get("completion_tokens")
            total = usage.get("total_tokens")
            if not isinstance(prompt, int) or not isinstance(actor, int):
                complete_usage = False
                continue
            if not isinstance(total, int):
                total = prompt + actor
            prompt_tokens += prompt
            actor_tokens += actor
            total_tokens += total
        expected = (task["model_calls"], task["prompt_tokens"], task["actor_tokens"], task["total_tokens"])
        actual = (len(paths), prompt_tokens, actor_tokens, total_tokens)
        if expected != actual:
            raw_errors.append(f"{task['arm']}/{task['task_id']}: calls/prompt/actor/total {actual} != {expected}")
        if task["usage_estimated"] == complete_usage and paths:
            raw_errors.append(f"{task['arm']}/{task['task_id']}: usage_estimated disagrees with raw usage")

    recomputed = summarize_results(baseline, edg)
    math_errors = []
    if recomputed["arms"] != summary["arms"]:
        math_errors.append("arm metrics differ from per-task recomputation")
    for key in ("estimated", "token_accounting_eligible", "main_conclusion_eligible"):
        if recomputed["comparison"][key] != summary["comparison"][key]:
            math_errors.append(f"comparison.{key} differs")
    for key in ("actor_token_reduction", "total_token_reduction"):
        if not _same_number(recomputed["comparison"][key], summary["comparison"][key]):
            math_errors.append(f"comparison.{key} differs")

    dataset_path = Path(config["dataset"])
    task_definitions = {task["task_id"]: task for task in load_dataset(dataset_path)}
    artifact_errors = []
    artifact_details = []
    for task in tasks:
        definition = task_definitions.get(task["task_id"])
        if definition is None:
            artifact_errors.append(f"{task['arm']}/{task['task_id']}: task definition missing")
            continue
        artifact = run_dir / "artifacts" / task["arm"] / f"{task['task_id'].replace('/', '_')}-final.py"
        if not artifact.is_file():
            artifact_errors.append(f"{task['arm']}/{task['task_id']}: final artifact missing")
            continue
        if artifact.read_text(encoding="utf-8") != task["final_code"]:
            artifact_errors.append(f"{task['arm']}/{task['task_id']}: artifact bytes differ from task JSON")
            continue
        if task.get("tested_solution_hash") and task["tested_solution_hash"] != sha256_text(task["final_code"]):
            artifact_errors.append(f"{task['arm']}/{task['task_id']}: tested hash is not final code")
            continue
        evaluation = evaluate_code(definition, task["final_code"])
        artifact_details.append({"arm": task["arm"], "task_id": task["task_id"], **evaluation})
        if evaluation["compile_pass"] != task["compile_pass"] or evaluation["test_pass"] != task["test_pass"]:
            artifact_errors.append(f"{task['arm']}/{task['task_id']}: independent execution result differs")

    required_errors = [
        f"{task['arm']}/{task['task_id']}: required steps incomplete"
        for task in tasks
        if not task["required_steps_complete"]
    ]
    product_db_errors = []
    if summary.get("mode") == "product-proxy-live":
        for task in tasks:
            database = run_dir / "work" / task["arm"] / task["task_id"].replace("/", "_") / "config" / "usage.db"
            if not database.is_file():
                product_db_errors.append(f"{task['arm']}/{task['task_id']}: usage.db missing")
                continue
            try:
                connection = sqlite3.connect(database.resolve().as_uri() + "?mode=ro", uri=True)
                try:
                    row = connection.execute(
                        "SELECT COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(completion_tokens), 0), COALESCE(SUM(total_tokens), 0) FROM usage_events"
                    ).fetchone()
                finally:
                    connection.close()
            except sqlite3.Error as exc:
                product_db_errors.append(f"{task['arm']}/{task['task_id']}: {exc}")
                continue
            expected = (task["prompt_tokens"], task["actor_tokens"], task["total_tokens"])
            if tuple(row) != expected:
                product_db_errors.append(f"{task['arm']}/{task['task_id']}: usage.db {tuple(row)} != raw {expected}")
    checks = {
        "raw_usage": {"passed": not raw_errors, "errors": raw_errors},
        "summary_math": {"passed": not math_errors, "errors": math_errors},
        "artifact_reexecution": {"passed": not artifact_errors, "errors": artifact_errors, "results": artifact_details},
        "required_steps": {"passed": not required_errors, "errors": required_errors},
    }
    if summary.get("mode") == "product-proxy-live":
        checks["product_usage_db"] = {"passed": not product_db_errors, "errors": product_db_errors}
    return {
        "schema": "harnessmm-verification/v1",
        "run_id": summary.get("run_id", run_dir.name),
        "passed": all(check["passed"] for check in checks.values()),
        "goal_attained": summary.get("goal_attained", False),
        "network_calls": 0,
        "checks": checks,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", type=Path, required=True)
    args = parser.parse_args()
    report = verify_run(args.input.resolve())
    write_json(args.input / "verification.json", report)
    print(json.dumps({
        "run_id": report["run_id"],
        "passed": report["passed"],
        "goal_attained": report["goal_attained"],
        "network_calls": 0,
        "checks": {name: check["passed"] for name, check in report["checks"].items()},
    }, ensure_ascii=False))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
