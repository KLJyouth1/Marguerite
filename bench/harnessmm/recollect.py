#!/usr/bin/env python3
"""Rebuild quality fields from stored evidence without model calls or token changes."""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import shutil
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from harnessmm import parse_openai_response, render_report, sha256_text, summarize_results  # noqa: E402

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")


def write_json(path: Path, value: Any) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def _write_codes(source: Path, task: dict[str, Any]) -> list[str]:
    codes = []
    for relative in task.get("raw_response_paths", []):
        payload = json.loads((source / relative).read_text(encoding="utf-8"))
        step = parse_openai_response(payload)
        if step.action == "write_solution" and isinstance(step.args.get("code"), str):
            codes.append(step.args["code"])
    return codes


def recollect_task(source: Path, original: dict[str, Any]) -> dict[str, Any]:
    task = copy.deepcopy(original)
    writes = _write_codes(source, task)
    if writes and len(writes) != task["attempts"]:
        raise ValueError(f"{task['arm']}/{task['task_id']}: write count differs from raw evidence")
    history = task["test_history"]
    for entry in history:
        attempt = entry["attempt"]
        computed = ""
        if 1 <= attempt <= len(writes):
            computed = sha256_text(writes[attempt - 1])
        existing = entry.get("solution_sha256", "")
        if existing and computed and existing != computed:
            raise ValueError(f"{task['arm']}/{task['task_id']}: tested solution hash contradicts raw evidence")
        if computed:
            entry["solution_sha256"] = computed

    if history:
        first = history[0]
        task["pass_at_1"] = bool(
            first.get("solution_sha256")
            and first["solution_sha256"] == sha256_text(task["initial_code"])
            and first["test_pass"]
        )
        task["tested_solution_hash"] = history[-1].get("solution_sha256", "")
    else:
        task["pass_at_1"] = False
        task["tested_solution_hash"] = ""

    repairs = 0
    for index, entry in enumerate(history):
        next_attempt = history[index + 1]["attempt"] if index + 1 < len(history) else task["attempts"]
        if not entry["test_pass"] and next_attempt > entry["attempt"]:
            repairs += 1
    task["repairs"] = repairs
    final_tested = bool(
        task["final_code"]
        and history
        and task["tested_solution_hash"] == sha256_text(task["final_code"])
    )
    task["artifact_complete"] = final_tested and (not task["success"] or task["submit_runs"] == 1)
    task["required_steps_complete"] = bool(
        final_tested
        and (not task["success"] or (task["submit_runs"] == 1 and task["test_pass"]))
        and "NATIVE_CALL_LIMIT" not in task["protocol_errors"]
    )
    return task


def recollect_run(source: Path, output: Path, command: str) -> None:
    if output.exists():
        raise FileExistsError(f"refusing to overwrite existing recollection: {output}")
    shutil.copytree(source, output)
    baseline_original = [json.loads(path.read_text(encoding="utf-8")) for path in sorted((source / "tasks" / "edg_off").glob("*.json"))]
    edg_original = [json.loads(path.read_text(encoding="utf-8")) for path in sorted((source / "tasks" / "edg_on").glob("*.json"))]
    baseline = [recollect_task(source, task) for task in baseline_original]
    edg = [recollect_task(source, task) for task in edg_original]

    token_fields = ("actor_tokens", "prompt_tokens", "total_tokens", "model_calls", "usage_estimated")
    for before, after in zip(baseline_original + edg_original, baseline + edg, strict=True):
        for field in token_fields:
            if before[field] != after[field]:
                raise AssertionError(f"token ledger changed for {after['arm']}/{after['task_id']}:{field}")
        write_json(output / "tasks" / after["arm"] / f"{after['task_id'].replace('/', '_')}.json", after)

    config = json.loads((source / "config.json").read_text(encoding="utf-8"))
    original_summary_bytes = (source / "summary.json").read_bytes()
    original_summary = json.loads(original_summary_bytes)
    summary = summarize_results(baseline, edg)
    summary.update({
        "mode": original_summary.get("mode", "live"),
        "run_id": output.name,
        "actor_budget_used": original_summary.get("actor_budget_used"),
        "actor_budget_cap": original_summary.get("actor_budget_cap"),
        "recollection": {
            "network_calls": 0,
            "token_fields_unchanged": True,
            "source_run_id": original_summary.get("run_id", source.name),
            "source_summary_sha256": hashlib.sha256(original_summary_bytes).hexdigest(),
            "recollector_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        },
    })
    config["command"] = config.get("command", "") + "\n" + command
    config["recollected_from"] = str(source)
    config["recollected_from_config_sha256"] = hashlib.sha256((source / "config.json").read_bytes()).hexdigest()
    write_json(output / "summary.json", summary)
    write_json(output / "config.json", config)
    (output / "report.md").write_text(render_report(summary, baseline, edg, config), encoding="utf-8", newline="\n")
    with (output / "console.log").open("a", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps({"event": "recollected", "network_calls": 0, "source": str(source)}, ensure_ascii=False) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    command = f"{sys.executable} {Path(__file__).resolve()} --input {args.input.resolve()} --output {args.output.resolve()}"
    recollect_run(args.input.resolve(), args.output.resolve(), command)
    print(json.dumps({"event": "recollected", "network_calls": 0, "output": str(args.output)}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
