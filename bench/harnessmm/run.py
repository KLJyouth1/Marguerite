#!/usr/bin/env python3
from __future__ import annotations

import argparse
import copy
import datetime as dt
import hashlib
import json
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from harnessmm import (  # noqa: E402
    ActorBudgetExceeded,
    DecisionNode,
    EdgController,
    EpisodeState,
    ModelStep,
    failed_result,
    load_dataset,
    parse_openai_response,
    render_report,
    run_episode,
    sha256_text,
    summarize_results,
    vendor_dataset,
)

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def exact_command() -> str:
    return subprocess.list2cmdline([sys.executable, str(Path(__file__).resolve()), *sys.argv[1:]])


def safe_run_id(value: str) -> str:
    if not re.fullmatch(r"[A-Za-z0-9._-]+", value):
        raise ValueError("run id may contain only letters, digits, dot, underscore and hyphen")
    return value


class ActorBudget:
    def __init__(self, cap: int, max_tokens_per_call: int):
        self.cap = cap
        self.max_tokens_per_call = max_tokens_per_call
        self.used = 0

    def before_call(self) -> None:
        if self.used + self.max_tokens_per_call > self.cap:
            raise ActorBudgetExceeded(f"actor budget {self.cap} would be exceeded")

    def record(self, step: ModelStep) -> None:
        self.used += step.actor_tokens


class OllamaProvider:
    def __init__(self, endpoint: str, model: str, seed: int, temperature: float, max_tokens: int, timeout: int, budget: ActorBudget):
        self.endpoint = endpoint.rstrip("/")
        self.model = model
        self.seed = seed
        self.temperature = temperature
        self.max_tokens = max_tokens
        self.timeout = timeout
        self.budget = budget

    def complete(self, messages: list[dict[str, Any]], tools: list[dict[str, Any]]) -> ModelStep:
        self.budget.before_call()
        payload = {
            "model": self.model,
            "messages": messages,
            "tools": tools,
            "tool_choice": "auto",
            "temperature": self.temperature,
            "seed": self.seed,
            "max_tokens": self.max_tokens,
            "think": False,
            "chat_template_kwargs": {"enable_thinking": False},
            "stream": False,
        }
        request = urllib.request.Request(
            self.endpoint + "/v1/chat/completions",
            data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(request, timeout=self.timeout) as response:
                raw = json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")[:4000]
            raise RuntimeError(f"Ollama HTTP {exc.code}: {detail}") from exc
        step = parse_openai_response(raw)
        self.budget.record(step)
        return step


def require_local_model(endpoint: str, model: str, timeout: int) -> str:
    parsed = urllib.parse.urlparse(endpoint)
    if parsed.hostname not in {"127.0.0.1", "localhost", "::1"}:
        raise ValueError("live mode is restricted to a loopback Ollama endpoint")
    with urllib.request.urlopen(endpoint.rstrip("/") + "/api/tags", timeout=timeout) as response:
        tags = json.loads(response.read().decode("utf-8"))
    matches = [entry for entry in tags.get("models", []) if entry.get("name") == model or entry.get("model") == model]
    if not matches:
        raise ValueError(f"local model not installed: {model}")
    if matches[0].get("remote_host"):
        raise ValueError("remote/cloud Ollama models are not allowed in this live benchmark")
    return matches[0].get("digest", "unknown")


def recorded_step(action: str, args: dict[str, Any], usage: dict[str, int], index: int) -> ModelStep:
    return ModelStep(
        action=action,
        args=args,
        actor_tokens=usage["actor_tokens"],
        prompt_tokens=usage["prompt_tokens"],
        total_tokens=usage["total_tokens"],
        usage_estimated=True,
        raw={"recorded": True, "index": index, "usage": usage},
        tool_call_id=f"recorded-{index}",
    )


class RecordedProvider:
    def __init__(self, steps: list[ModelStep]):
        self.steps = list(steps)

    def complete(self, messages: list[dict[str, Any]], tools: list[dict[str, Any]]) -> ModelStep:
        if not self.steps:
            raise AssertionError("replay consumed all recorded steps")
        return self.steps.pop(0)


def replay(args: argparse.Namespace) -> int:
    fixture = json.loads(args.fixture.read_text(encoding="utf-8"))
    if fixture.get("schema") != "harnessmm-replay/v1" or not fixture.get("synthetic_usage"):
        raise ValueError("replay fixture must declare synthetic_usage=true")
    task = fixture["task"]
    write_args = {"code": fixture["code"], "continuation": fixture["continuation"]}
    baseline_steps = [
        recorded_step("write_solution", write_args, fixture["recorded_usage"]["write"], 1),
        recorded_step("run_tests", {}, fixture["recorded_usage"]["action"], 2),
        recorded_step("submit", {}, fixture["recorded_usage"]["action"], 3),
    ]
    edg_steps = [recorded_step("write_solution", write_args, fixture["recorded_usage"]["write"], 1)]
    baseline = run_episode(task, RecordedProvider(baseline_steps), edg_enabled=False)
    edg = run_episode(task, RecordedProvider(edg_steps), edg_enabled=True)
    baseline_tasks = [baseline]
    edg_tasks = [edg]
    summary = summarize_results(baseline_tasks, edg_tasks)

    task_hash = sha256_text(task["prompt"] + task["test"])
    solution_hash = sha256_text(fixture["code"])
    node = DecisionNode("replay-node", "run_tests", {}, "write_solution", task_hash, solution_hash)
    guard_checks = {
        "hit": EdgController(True).decide(node, EpisodeState(task_hash, solution_hash, ["write_solution"])).hit,
        "disabled": EdgController(False).decide(node, EpisodeState(task_hash, solution_hash, ["write_solution"])).reason == "DISABLED",
        "solution_drift": EdgController(True).decide(node, EpisodeState(task_hash, "changed", ["write_solution"])).reason == "SOLUTION_CHANGED",
        "new_evidence": EdgController(True).decide(node, EpisodeState(task_hash, solution_hash, ["write_solution"], unexpected_evidence=True)).reason == "NEW_EVIDENCE",
    }
    passed = (
        all(guard_checks.values())
        and baseline["success"] and edg["success"]
        and baseline["test_runs"] == edg["test_runs"] == 1
        and baseline["submit_runs"] == edg["submit_runs"] == 1
        and edg["skipped_callbacks"] == 2
        and baseline["required_steps_complete"] and edg["required_steps_complete"]
    )
    summary.update({
        "mode": "replay",
        "replay_validation": {
            "passed": passed,
            "network_calls": 0,
            "synthetic_usage": True,
            "guard_checks": guard_checks,
            "note": "Mechanism validation only; recorded synthetic usage never enters live conclusions.",
        },
    })
    output = args.output
    output.mkdir(parents=True, exist_ok=True)
    config = {
        "command": exact_command(),
        "model": "recorded/no-network",
        "seed": 0,
        "temperature": 0,
        "max_tokens": "recorded",
        "dataset_tasks": 1,
        "dataset_total": "synthetic fixture",
        "actor_token_budget": 0,
    }
    write_json(output / "summary.json", summary)
    write_json(output / "tasks" / "edg_off.json", baseline_tasks)
    write_json(output / "tasks" / "edg_on.json", edg_tasks)
    (output / "report.md").write_text(render_report(summary, baseline_tasks, edg_tasks, config), encoding="utf-8", newline="\n")
    print(json.dumps({"mode": "replay", "passed": passed, "network_calls": 0, "output": str(output)}, ensure_ascii=False))
    return 0 if passed else 1


def save_episode(output: Path, result: dict[str, Any]) -> None:
    arm = result["arm"]
    task_part = result["task_id"].replace("/", "_")
    serializable = copy.deepcopy(result)
    raw_responses = serializable.pop("raw_responses")
    raw_paths = []
    for entry in raw_responses:
        relative = Path("raw") / arm / task_part / f"call-{entry['call']:03d}.json"
        write_json(output / relative, entry["response"])
        raw_paths.append(str(relative).replace("\\", "/"))
    serializable["raw_response_paths"] = raw_paths
    write_json(output / "tasks" / arm / f"{task_part}.json", serializable)
    for kind in ("initial", "final"):
        code = result[f"{kind}_code"]
        if code:
            path = output / "artifacts" / arm / f"{task_part}-{kind}.py"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(code, encoding="utf-8", newline="\n")


def live(args: argparse.Namespace) -> int:
    run_id = safe_run_id(args.run_id or dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ-live"))
    output = args.output or HERE / "results" / run_id
    output.mkdir(parents=True, exist_ok=True)
    console_path = output / "console.log"

    def emit(value: Any) -> None:
        line = json.dumps(value, ensure_ascii=False, sort_keys=True)
        print(line, flush=True)
        with console_path.open("a", encoding="utf-8", newline="\n") as handle:
            handle.write(line + "\n")

    model_digest = require_local_model(args.endpoint, args.model, args.timeout)
    dataset = load_dataset(args.dataset, args.limit)
    if not dataset:
        raise ValueError("empty dataset")
    manifest_bytes = args.manifest.read_bytes() if args.manifest else b""
    budget = ActorBudget(args.actor_budget, args.max_tokens)
    config = {
        "run_id": run_id,
        "command": exact_command(),
        "mode": "live",
        "endpoint": args.endpoint,
        "model": args.model,
        "model_digest": model_digest,
        "seed": args.seed,
        "temperature": args.temperature,
        "max_tokens": args.max_tokens,
        "max_attempts": args.max_attempts,
        "actor_token_budget": args.actor_budget,
        "dataset": str(args.dataset),
        "dataset_tasks": len(dataset),
        "dataset_total": 164,
        "dataset_manifest_sha256": hashlib.sha256(manifest_bytes).hexdigest() if manifest_bytes else "N/A",
        "dataset_subset_sha256": hashlib.sha256(args.dataset.read_bytes()).hexdigest(),
        "harnessmm_py_sha256": hashlib.sha256((HERE / "harnessmm.py").read_bytes()).hexdigest(),
        "run_py_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "console_log": "console.log",
    }
    write_json(output / "config.json", config)
    emit({"event": "run_started", "run_id": run_id, "tasks": len(dataset), "actor_budget": args.actor_budget})

    baseline_tasks = []
    edg_tasks = []
    for task in dataset:
        arms = []
        for enabled in (False, True):
            provider = OllamaProvider(args.endpoint, args.model, args.seed, args.temperature, args.max_tokens, args.timeout, budget)
            try:
                result = run_episode(task, provider, edg_enabled=enabled, max_attempts=args.max_attempts)
            except Exception as exc:
                result = failed_result(task["task_id"], enabled, f"{type(exc).__name__}: {exc}")
            save_episode(output, result)
            arms.append(result)
        baseline, edg = arms
        baseline_tasks.append(baseline)
        edg_tasks.append(edg)
        emit({
            "event": "task_finished",
            "task_id": task["task_id"],
            "baseline_actor": baseline["actor_tokens"],
            "edg_actor": edg["actor_tokens"],
            "baseline_success": baseline["success"],
            "edg_success": edg["success"],
            "baseline_test_runs": baseline["test_runs"],
            "edg_test_runs": edg["test_runs"],
            "budget_used": budget.used,
        })

    summary = summarize_results(baseline_tasks, edg_tasks)
    summary.update({"mode": "live", "run_id": run_id, "actor_budget_used": budget.used, "actor_budget_cap": args.actor_budget})
    write_json(output / "summary.json", summary)
    report = render_report(summary, baseline_tasks, edg_tasks, config)
    (output / "report.md").write_text(report, encoding="utf-8", newline="\n")
    emit({
        "event": "run_finished",
        "run_id": run_id,
        "goal_attained": summary["goal_attained"],
        "quality": summary["quality"]["status"],
        "actor_reduction": summary["comparison"]["actor_token_reduction"],
        "total_reduction": summary["comparison"]["total_token_reduction"],
        "actor_budget_used": budget.used,
        "report": str(output / "report.md"),
    })
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Bench-local HarnessMM EDG replay and live comparison")
    subparsers = parser.add_subparsers(dest="mode", required=True)

    prepare = subparsers.add_parser("prepare")
    prepare.add_argument("--source", type=Path, required=True)
    prepare.add_argument("--limit", type=int, default=20)
    prepare.add_argument("--output", type=Path, default=HERE / "data" / "humaneval-first20.jsonl")
    prepare.add_argument("--manifest", type=Path, default=HERE / "data" / "humaneval-first20.manifest.json")

    replay_parser = subparsers.add_parser("replay")
    replay_parser.add_argument("--fixture", type=Path, default=HERE / "fixtures" / "replay.json")
    replay_parser.add_argument("--output", type=Path, default=HERE / "results" / "replay-latest")

    live_parser = subparsers.add_parser("live")
    live_parser.add_argument("--dataset", type=Path, default=HERE / "data" / "humaneval-first20.jsonl")
    live_parser.add_argument("--manifest", type=Path, default=HERE / "data" / "humaneval-first20.manifest.json")
    live_parser.add_argument("--limit", type=int, default=10)
    live_parser.add_argument("--endpoint", default="http://127.0.0.1:11434")
    live_parser.add_argument("--model", default="qwen3:4b")
    live_parser.add_argument("--seed", type=int, default=42)
    live_parser.add_argument("--temperature", type=float, default=0.0)
    live_parser.add_argument("--max-tokens", type=int, default=2048)
    live_parser.add_argument("--max-attempts", type=int, default=3)
    live_parser.add_argument("--actor-budget", type=int, default=204800)
    live_parser.add_argument("--timeout", type=int, default=180)
    live_parser.add_argument("--run-id")
    live_parser.add_argument("--output", type=Path)
    return parser


def main() -> int:
    args = build_parser().parse_args()
    if args.mode == "prepare":
        count = vendor_dataset(args.source, args.output, args.manifest, args.limit)
        print(json.dumps({"task_count": count, "output": str(args.output), "manifest": str(args.manifest)}, ensure_ascii=False))
        return 0
    if args.mode == "replay":
        return replay(args)
    return live(args)


if __name__ == "__main__":
    raise SystemExit(main())
