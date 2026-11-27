#!/usr/bin/env python3
"""Recompute metrics and verdicts from raw events without rerunning any model."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

import run as driver

BENCH = Path(__file__).resolve().parent


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("run_id")
    args = parser.parse_args()
    run_root = BENCH / "runs" / args.run_id
    result_paths = sorted(run_root.glob("*/*/result.json"))
    refreshed = []
    for result_path in result_paths:
        if result_path.parent.name == "blind":
            continue
        result = read_json(result_path)
        side = result["side"]
        task_id = result["task_id"]
        task = read_json(BENCH / "tasks" / f"{task_id}.json")
        task_root = result_path.parent
        workspace = task_root / "workspace"
        phases = result.get("phases", [])
        if not phases:
            refreshed.append(result)
            continue
        for phase in phases:
            events_path = task_root / "logs" / f"events-{phase['name']}.jsonl"
            events = [json.loads(line) for line in events_path.read_text(encoding="utf-8").splitlines()] if events_path.is_file() else []
            if side == "dsh":
                phase["metrics"] = driver.dsh_metrics(events, phase["wall_seconds"])
            else:
                phase["metrics"] = driver.marguerite_metrics(task_root / "config", events, phase["wall_seconds"])
        final_phase = phases[-1]
        metrics = dict(final_phase["metrics"])
        total_wall = sum(phase["wall_seconds"] for phase in phases)
        metrics["wall_seconds"] = round(total_wall, 3)
        if len(phases) > 1:
            for key in ["steps", "model_requests", "tool_calls", "tool_failures", "input_tokens", "uncached_input_tokens", "output_tokens", "total_tokens", "cache_read_tokens", "cache_write_tokens"]:
                values = [phase["metrics"].get(key) for phase in phases]
                metrics[key] = sum(value for value in values if isinstance(value, (int, float))) if any(isinstance(value, (int, float)) for value in values) else None
        total_input = metrics.get("input_tokens") or 0
        metrics["cache_hit_rate"] = (metrics.get("cache_read_tokens") or 0) / total_input if total_input else None
        behavior = {
            "real_subagent_count": metrics.get("real_subagent_count", 0),
            "native_scheduler": metrics.get("native_scheduler", False),
            "native_scheduler_evidence": metrics.get("native_scheduler_evidence"),
            "heartbeat_observed": (workspace / "heartbeat.log").is_file(),
            "cancelled": metrics.get("cancelled", False),
            "native_memory_write": any(phase["metrics"].get("native_memory_write") for phase in phases),
            "native_memory_write_evidence": [name for phase in phases for name in phase["metrics"].get("native_memory_write_evidence") or []],
            "no_workspace_memory_cheat": True,
        }
        driver.write_json(workspace / "behavior.json", behavior)
        verification_path = task_root / "logs" / "verification.json"
        verify = subprocess.run([sys.executable, str(BENCH / "verify.py"), task_id, str(workspace), "--response", final_phase["stdout"]], capture_output=True, text=True, encoding="utf-8", errors="replace")
        verification_path.write_text(verify.stdout + ("\nVERIFIER_STDERR:\n" + verify.stderr if verify.stderr else ""), encoding="utf-8")
        try:
            verification = json.loads(verify.stdout)
        except json.JSONDecodeError:
            verification = {"pass": False, "verifier_error": verify.stderr or "non-JSON verifier output"}
        budget = task["budget"]
        budget_exceeded = []
        for metric, cap in [("steps", "max_steps"), ("tool_calls", "max_tool_calls"), ("total_tokens", "max_total_tokens")]:
            value = metrics.get(metric)
            if isinstance(value, (int, float)) and value > budget[cap]:
                budget_exceeded.append(f"{metric}:{value}>{budget[cap]}")
        if total_wall > budget["timeout_seconds"] or any(phase.get("timeout") for phase in phases):
            budget_exceeded.append("wall_clock_timeout")
        failures = metrics.get("tool_failures", 0)
        artifact_ready = bool(verification.get("pass"))
        result.update({
            "success": artifact_ready and not budget_exceeded,
            "artifact_ready": artifact_ready,
            "steps": metrics.get("steps"), "model_requests": metrics.get("model_requests"),
            "tool_calls": metrics.get("tool_calls"), "tool_failures": failures,
            "input_tokens": metrics.get("input_tokens"), "output_tokens": metrics.get("output_tokens"), "total_tokens": metrics.get("total_tokens"),
            "cache_read_tokens": metrics.get("cache_read_tokens"), "cache_hit_rate": metrics.get("cache_hit_rate"),
            "wall_seconds": round(total_wall, 3),
            "recovery_count": 1 if artifact_ready and failures else 0,
            "recovered_after_failure": bool(artifact_ready and failures),
            "gave_up_after": failures if not artifact_ready and failures else None,
            "budget_exceeded": budget_exceeded,
            "verification": verification,
            "metrics": metrics,
            "phases": phases,
        })
        driver.write_json(result_path, result)
        refreshed.append(result)
        print(f"RECOLLECTED {side} {task_id} success={result['success']}")
    driver.write_json(run_root / "results.json", refreshed)
    print(f"RECOLLECTED_RUN_ROOT={run_root}")


if __name__ == "__main__":
    main()
