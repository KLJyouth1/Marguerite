#!/usr/bin/env python3
"""Bench-local, episode-local EDG prototype. Not a product integration."""
from __future__ import annotations

import copy
import difflib
import gzip
import hashlib
import json
import subprocess
import sys
import tempfile
import time
import unicodedata
from dataclasses import dataclass
from pathlib import Path
from typing import Any

PAPER_ACTOR_REDUCTION = 0.8793
PAPER_URL = "https://arxiv.org/abs/2610.32813"
DATASET_URL = "https://github.com/openai/human-eval/blob/master/data/HumanEval.jsonl.gz"


class ActorBudgetExceeded(RuntimeError):
    pass


TOOL_SURFACE = [
    {
        "type": "function",
        "function": {
            "name": "write_solution",
            "description": "Write the complete standalone Python solution. Do not run tests here.",
            "parameters": {
                "type": "object",
                "properties": {
                    "code": {"type": "string", "description": "Complete Python source, including imports and the requested function."},
                    "continuation": {
                        "type": "array",
                        "items": {"type": "string", "enum": ["run_tests", "submit"]},
                        "description": "Literal future decisions. Use [run_tests, submit] after every write; guards still execute and verify every step.",
                    },
                },
                "required": ["code", "continuation"],
                "additionalProperties": False,
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "run_tests",
            "description": "Compile the current solution and execute the official HumanEval checks. This action always really executes.",
            "parameters": {"type": "object", "properties": {}, "additionalProperties": False},
        },
    },
    {
        "type": "function",
        "function": {
            "name": "submit",
            "description": "Submit the current solution only after run_tests has passed. Submission never replaces compilation or tests.",
            "parameters": {"type": "object", "properties": {}, "additionalProperties": False},
        },
    },
]

SYSTEM_PROMPT = """You solve one HumanEval task through the provided tools.
Call exactly one tool per assistant turn. First call write_solution with complete standalone Python code and continuation [run_tests, submit]. The continuation is identical data in both harness modes; it never means that execution or validation may be skipped.
After write_solution, if no continuation executes automatically, call run_tests. After a passing run_tests, call submit. After a failing run_tests, call write_solution with the corrected complete code and the same continuation. Never call submit after a failure.
Return only tool calls, not prose. Do not include tests, examples, prints, or markdown in the solution code."""


def sha256_text(value: str) -> str:
    normalized = unicodedata.normalize("NFC", value).replace("\r\n", "\n").replace("\r", "\n")
    return hashlib.sha256(normalized.encode("utf-8")).hexdigest()


@dataclass
class ModelStep:
    action: str
    args: dict[str, Any]
    actor_tokens: int
    prompt_tokens: int
    total_tokens: int
    usage_estimated: bool
    raw: dict[str, Any]
    tool_call_id: str = "recorded-call"


@dataclass
class DecisionNode:
    node_id: str
    action: str
    args: dict[str, Any]
    predecessor: str
    task_hash: str
    solution_hash: str


@dataclass
class EpisodeState:
    task_hash: str
    solution_hash: str
    completed: list[str]
    last_test_pass: bool | None = None
    unexpected_evidence: bool = False


@dataclass
class GuardDecision:
    hit: bool
    reason: str


class EdgController:
    """Minimal episode-local GDR: exact hashes, causal order and fail-closed guards."""

    def __init__(self, enabled: bool):
        self.enabled = enabled

    def decide(self, node: DecisionNode, state: EpisodeState) -> GuardDecision:
        if not self.enabled:
            return GuardDecision(False, "DISABLED")
        if node.action not in {"run_tests", "submit"}:
            return GuardDecision(False, "TOOL_NOT_REUSABLE")
        if node.args != {}:
            return GuardDecision(False, "PARAMS_CHANGED")
        if node.task_hash != state.task_hash:
            return GuardDecision(False, "TASK_CHANGED")
        if node.solution_hash != state.solution_hash:
            return GuardDecision(False, "SOLUTION_CHANGED")
        if node.predecessor not in state.completed:
            return GuardDecision(False, "CAUSAL_DEPENDENCY_MISSING")
        if state.unexpected_evidence:
            return GuardDecision(False, "NEW_EVIDENCE")
        if node.action == "submit" and state.last_test_pass is not True:
            return GuardDecision(False, "TEST_NOT_PASSED")
        return GuardDecision(True, "HIT")


def graph_from_continuation(task_hash: str, solution_hash: str, continuation: Any) -> list[DecisionNode]:
    if continuation != ["run_tests", "submit"]:
        return []
    return [
        DecisionNode("edg-1-run-tests", "run_tests", {}, "write_solution", task_hash, solution_hash),
        DecisionNode("edg-2-submit", "submit", {}, "edg-1-run-tests", task_hash, solution_hash),
    ]


def parse_openai_response(payload: dict[str, Any]) -> ModelStep:
    usage = payload.get("usage") or {}
    prompt = usage.get("prompt_tokens")
    actor = usage.get("completion_tokens")
    total = usage.get("total_tokens")
    complete = isinstance(prompt, int) and isinstance(actor, int) and prompt >= 0 and actor >= 0
    if complete and not isinstance(total, int):
        total = prompt + actor
    if not isinstance(total, int):
        complete = False
    usage_estimated = not complete

    action = "invalid"
    args: dict[str, Any] = {}
    call_id = "missing-tool-call"
    try:
        message = payload["choices"][0]["message"]
        call = message["tool_calls"][0]
        call_id = call.get("id") or call_id
        action = call["function"]["name"]
        parsed = json.loads(call["function"].get("arguments") or "{}")
        if isinstance(parsed, dict):
            args = parsed
        else:
            action = "invalid"
    except (KeyError, IndexError, TypeError, json.JSONDecodeError):
        action = "invalid"
    return ModelStep(
        action=action,
        args=args,
        actor_tokens=actor if isinstance(actor, int) else 0,
        prompt_tokens=prompt if isinstance(prompt, int) else 0,
        total_tokens=total if isinstance(total, int) else 0,
        usage_estimated=usage_estimated,
        raw=payload,
        tool_call_id=call_id,
    )


def evaluate_code(task: dict[str, Any], code: str, timeout_seconds: int = 15) -> dict[str, Any]:
    started = time.perf_counter()
    try:
        compile(code, "<candidate>", "exec")
    except SyntaxError as exc:
        return {
            "compile_pass": False,
            "test_pass": False,
            "exit_code": None,
            "stdout": "",
            "stderr": f"{type(exc).__name__}: {exc}",
            "duration_ms": round((time.perf_counter() - started) * 1000, 3),
        }

    script = (
        code
        + "\n\n"
        + task["test"]
        + f"\n\ncheck({task['entry_point']})\nprint('HUMANEVAL_TEST_PASS')\n"
    )
    with tempfile.TemporaryDirectory(prefix="harnessmm-eval-") as temp_dir:
        script_path = Path(temp_dir) / "evaluate.py"
        script_path.write_text(script, encoding="utf-8", newline="\n")
        try:
            completed = subprocess.run(
                [sys.executable, "-I", str(script_path)],
                cwd=temp_dir,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=timeout_seconds,
                check=False,
            )
            stdout = completed.stdout[-8000:]
            stderr = completed.stderr[-8000:]
            passed = completed.returncode == 0 and "HUMANEVAL_TEST_PASS" in completed.stdout
            return {
                "compile_pass": True,
                "test_pass": passed,
                "exit_code": completed.returncode,
                "stdout": stdout,
                "stderr": stderr,
                "duration_ms": round((time.perf_counter() - started) * 1000, 3),
            }
        except subprocess.TimeoutExpired as exc:
            stdout = exc.stdout.decode("utf-8", "replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
            stderr = exc.stderr.decode("utf-8", "replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
            return {
                "compile_pass": True,
                "test_pass": False,
                "exit_code": None,
                "stdout": stdout[-8000:],
                "stderr": (stderr + "\nTIMEOUT").strip()[-8000:],
                "duration_ms": round((time.perf_counter() - started) * 1000, 3),
            }


def _empty_result(task_id: str, edg_enabled: bool) -> dict[str, Any]:
    return {
        "task_id": task_id,
        "arm": "edg_on" if edg_enabled else "edg_off",
        "model_calls": 0,
        "actor_tokens": 0,
        "prompt_tokens": 0,
        "total_tokens": 0,
        "usage_estimated": False,
        "attempts": 0,
        "repairs": 0,
        "test_runs": 0,
        "submit_runs": 0,
        "skipped_callbacks": 0,
        "human_interventions": 0,
        "pass_at_1": False,
        "compile_pass": False,
        "test_pass": False,
        "success": False,
        "submitted": False,
        "artifact_complete": False,
        "required_steps_complete": False,
        "protocol_errors": [],
        "guard_events": [],
        "test_history": [],
        "raw_responses": [],
        "initial_code": "",
        "final_code": "",
        "tested_solution_hash": "",
    }


def run_episode(task: dict[str, Any], provider: Any, edg_enabled: bool, max_attempts: int = 3) -> dict[str, Any]:
    result = _empty_result(task["task_id"], edg_enabled)
    controller = EdgController(edg_enabled)
    task_hash = sha256_text(task["prompt"] + task["test"])
    messages = [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": "Solve this exact HumanEval task.\n\n" + task["prompt"]},
    ]
    tools = copy.deepcopy(TOOL_SURFACE)
    state: EpisodeState | None = None
    last_evaluation: dict[str, Any] | None = None
    first_test_recorded = False
    repair_pending = False
    max_native_calls = max_attempts * 5

    def append_assistant_and_tool(step: ModelStep, observation: dict[str, Any], call_id: str | None = None) -> None:
        identifier = call_id or step.tool_call_id
        messages.append({
            "role": "assistant",
            "content": None,
            "tool_calls": [{
                "id": identifier,
                "type": "function",
                "function": {"name": step.action, "arguments": json.dumps(step.args, ensure_ascii=False)},
            }],
        })
        messages.append({"role": "tool", "tool_call_id": identifier, "content": json.dumps(observation, ensure_ascii=False)})

    def record_usage(step: ModelStep) -> None:
        result["model_calls"] += 1
        result["actor_tokens"] += step.actor_tokens
        result["prompt_tokens"] += step.prompt_tokens
        result["total_tokens"] += step.total_tokens
        result["usage_estimated"] = result["usage_estimated"] or step.usage_estimated
        result["raw_responses"].append({"call": result["model_calls"], "response": step.raw})

    def run_real_tests(step: ModelStep, reused_node: DecisionNode | None = None) -> dict[str, Any]:
        nonlocal last_evaluation, first_test_recorded, repair_pending, state
        evaluation = evaluate_code(task, result["final_code"])
        last_evaluation = evaluation
        tested_hash = sha256_text(result["final_code"])
        result["tested_solution_hash"] = tested_hash
        result["test_runs"] += 1
        result["test_history"].append({
            "attempt": result["attempts"],
            "reused": reused_node is not None,
            "solution_sha256": tested_hash,
            **evaluation,
        })
        result["compile_pass"] = evaluation["compile_pass"]
        result["test_pass"] = evaluation["test_pass"]
        if not first_test_recorded:
            result["pass_at_1"] = tested_hash == sha256_text(result["initial_code"]) and evaluation["test_pass"]
            first_test_recorded = True
        repair_pending = not evaluation["test_pass"]
        if state is not None:
            state.last_test_pass = evaluation["test_pass"]
        observation = {
            "status": "passed" if evaluation["test_pass"] else "failed",
            "compile_pass": evaluation["compile_pass"],
            "exit_code": evaluation["exit_code"],
            "stdout": evaluation["stdout"],
            "stderr": evaluation["stderr"],
            "solution_sha256": tested_hash,
        }
        if reused_node is None:
            append_assistant_and_tool(step, observation)
        else:
            reused_step = ModelStep("run_tests", {}, 0, 0, 0, False, {"edg_reused": True}, reused_node.node_id)
            append_assistant_and_tool(reused_step, observation, reused_node.node_id)
            state.completed.append(reused_node.node_id)
        return observation

    while result["model_calls"] < max_native_calls and not result["submitted"]:
        if result["attempts"] >= max_attempts and (last_evaluation is None or not last_evaluation["test_pass"]):
            break
        try:
            step = provider.complete(messages, tools)
        except ActorBudgetExceeded:
            result["usage_estimated"] = True
            result["protocol_errors"].append("ACTOR_BUDGET_EXCEEDED")
            break
        record_usage(step)

        if step.action == "write_solution":
            raw_code = step.args.get("code")
            if (
                isinstance(raw_code, dict)
                and set(raw_code) == {"type", "content"}
                and raw_code.get("type") == "string"
                and isinstance(raw_code.get("content"), str)
            ):
                code = raw_code["content"]
            else:
                code = raw_code
            if not isinstance(code, str) or not code.strip():
                error_code = "EMPTY_CODE" if code is None or not str(code).strip() else "CODE_SCHEMA_INVALID"
                result["protocol_errors"].append(error_code)
                append_assistant_and_tool(step, {"status": "error", "code": error_code})
                continue
            result["attempts"] += 1
            if repair_pending:
                result["repairs"] += 1
                repair_pending = False
            result["final_code"] = code
            if result["attempts"] == 1:
                result["initial_code"] = code
            state = EpisodeState(task_hash, sha256_text(code), ["write_solution"])
            last_evaluation = None
            result["test_pass"] = False
            result["compile_pass"] = False
            observation = {"status": "written", "solution_sha256": state.solution_hash, "tests_executed": False}
            append_assistant_and_tool(step, observation)

            nodes = graph_from_continuation(task_hash, state.solution_hash, step.args.get("continuation"))
            if edg_enabled and not nodes:
                result["guard_events"].append({"action": "continuation", "hit": False, "reason": "INVALID_GRAPH"})
            for node in nodes:
                decision = controller.decide(node, state)
                result["guard_events"].append({"node_id": node.node_id, "action": node.action, "hit": decision.hit, "reason": decision.reason})
                if not decision.hit:
                    break
                if node.action == "run_tests":
                    result["skipped_callbacks"] += 1
                    run_real_tests(step, node)
                    continue
                if node.action == "submit":
                    result["skipped_callbacks"] += 1
                    result["submit_runs"] += 1
                    result["submitted"] = True
                    result["success"] = True
                    state.completed.append(node.node_id)
                    break
            continue

        if step.action == "run_tests":
            if state is None:
                result["protocol_errors"].append("TEST_BEFORE_WRITE")
                append_assistant_and_tool(step, {"status": "error", "code": "TEST_BEFORE_WRITE"})
                continue
            run_real_tests(step)
            continue

        if step.action == "submit":
            if state is None or last_evaluation is None or not last_evaluation["test_pass"]:
                result["protocol_errors"].append("SUBMIT_WITHOUT_PASS")
                append_assistant_and_tool(step, {"status": "error", "code": "SUBMIT_WITHOUT_PASS"})
                continue
            result["submit_runs"] += 1
            result["submitted"] = True
            result["success"] = True
            append_assistant_and_tool(step, {"status": "submitted", "tests_executed": True})
            break

        result["protocol_errors"].append("INVALID_TOOL_CALL")
        append_assistant_and_tool(step, {"status": "error", "code": "INVALID_TOOL_CALL"})

    if result["model_calls"] >= max_native_calls and not result["submitted"]:
        result["protocol_errors"].append("NATIVE_CALL_LIMIT")
    final_was_tested = (
        bool(result["final_code"])
        and result["test_runs"] > 0
        and result["tested_solution_hash"] == sha256_text(result["final_code"])
    )
    result["artifact_complete"] = final_was_tested and (not result["success"] or result["submit_runs"] == 1)
    result["required_steps_complete"] = (
        final_was_tested
        and (not result["success"] or (result["submit_runs"] == 1 and result["test_pass"]))
        and "NATIVE_CALL_LIMIT" not in result["protocol_errors"]
    )
    return result


def failed_result(task_id: str, edg_enabled: bool, error: str) -> dict[str, Any]:
    result = _empty_result(task_id, edg_enabled)
    result["usage_estimated"] = True
    result["protocol_errors"] = ["PROVIDER_OR_RUNNER_ERROR"]
    result["error"] = error
    return result


def vendor_dataset(source_gz: Path, output_jsonl: Path, manifest_path: Path, limit: int) -> int:
    source_bytes = source_gz.read_bytes()
    with gzip.open(source_gz, "rt", encoding="utf-8") as handle:
        rows = [json.loads(line) for line in handle if line.strip()]
    if limit < 1 or limit > len(rows):
        raise ValueError(f"limit must be in 1..{len(rows)}")
    selected = rows[:limit]
    encoded_lines = [json.dumps(row, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n" for row in selected]
    subset_bytes = "".join(encoded_lines).encode("utf-8")
    output_jsonl.write_bytes(subset_bytes)
    manifest = {
        "schema": "harnessmm-dataset-manifest/v1",
        "source_url": DATASET_URL,
        "source_file": source_gz.name,
        "source_sha256": hashlib.sha256(source_bytes).hexdigest(),
        "source_task_count": len(rows),
        "selection": "first N tasks in official file order; no cherry-picking",
        "task_count": len(selected),
        "subset_file": output_jsonl.name,
        "subset_sha256": hashlib.sha256(subset_bytes).hexdigest(),
        "tasks": [
            {"task_id": row["task_id"], "sha256": hashlib.sha256(line.encode("utf-8")).hexdigest()}
            for row, line in zip(selected, encoded_lines, strict=True)
        ],
    }
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    return len(selected)


def load_dataset(path: Path, limit: int | None = None) -> list[dict[str, Any]]:
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    return rows[:limit] if limit is not None else rows


def _rate(count: int, total: int) -> float:
    return count / total if total else 0.0


def _arm_metrics(tasks: list[dict[str, Any]]) -> dict[str, Any]:
    count = len(tasks)
    return {
        "tasks": count,
        "actor_tokens": sum(task["actor_tokens"] for task in tasks),
        "prompt_tokens": sum(task["prompt_tokens"] for task in tasks),
        "total_tokens": sum(task["total_tokens"] for task in tasks),
        "usage_estimated_tasks": sum(bool(task["usage_estimated"]) for task in tasks),
        "model_calls": sum(task["model_calls"] for task in tasks),
        "skipped_callbacks": sum(task["skipped_callbacks"] for task in tasks),
        "successes": sum(bool(task["success"]) for task in tasks),
        "success_rate": _rate(sum(bool(task["success"]) for task in tasks), count),
        "pass_at_1_successes": sum(bool(task["pass_at_1"]) for task in tasks),
        "pass_at_1": _rate(sum(bool(task["pass_at_1"]) for task in tasks), count),
        "compile_pass_rate": _rate(sum(bool(task["compile_pass"]) for task in tasks), count),
        "repairs": sum(task["repairs"] for task in tasks),
        "mean_repairs": _rate(sum(task["repairs"] for task in tasks), count),
        "test_runs": sum(task["test_runs"] for task in tasks),
        "mean_test_runs": _rate(sum(task["test_runs"] for task in tasks), count),
        "submit_runs": sum(task["submit_runs"] for task in tasks),
        "human_interventions": sum(task["human_interventions"] for task in tasks),
        "required_steps_complete": all(task["required_steps_complete"] for task in tasks),
        "artifacts_complete": all(task["artifact_complete"] for task in tasks),
    }


def summarize_results(baseline: list[dict[str, Any]], edg: list[dict[str, Any]]) -> dict[str, Any]:
    if [task["task_id"] for task in baseline] != [task["task_id"] for task in edg]:
        raise ValueError("arms must contain identical task IDs in identical order")
    base = _arm_metrics(baseline)
    treatment = _arm_metrics(edg)
    estimated = bool(base["usage_estimated_tasks"] or treatment["usage_estimated_tasks"])
    required = base["required_steps_complete"] and treatment["required_steps_complete"]
    not_regressed = (
        treatment["success_rate"] >= base["success_rate"]
        and treatment["pass_at_1"] >= base["pass_at_1"]
        and treatment["compile_pass_rate"] >= base["compile_pass_rate"]
        and treatment["artifacts_complete"]
        and required
    )
    improved = not_regressed and (
        treatment["success_rate"] > base["success_rate"]
        or treatment["pass_at_1"] > base["pass_at_1"]
        or treatment["compile_pass_rate"] > base["compile_pass_rate"]
        or treatment["mean_repairs"] < base["mean_repairs"]
        or treatment["mean_test_runs"] < base["mean_test_runs"]
        or treatment["human_interventions"] < base["human_interventions"]
    )
    status = "下降" if not not_regressed else ("提升" if improved else "持平")

    def reduction(metric: str) -> float | None:
        if estimated or not required or base[metric] <= 0:
            return None
        return (base[metric] - treatment[metric]) / base[metric]

    actor_reduction = reduction("actor_tokens")
    total_reduction = reduction("total_tokens")
    counter_reasons = []
    if not not_regressed:
        counter_reasons.append("SUCCESS_OR_QUALITY_REGRESSION")
    if not required:
        counter_reasons.append("REQUIRED_STEP_SKIPPED")
    main_eligible = not estimated and required and not_regressed
    beats = actor_reduction is not None and actor_reduction > PAPER_ACTOR_REDUCTION
    goal = main_eligible and improved and beats
    return {
        "schema": "harnessmm-summary/v1",
        "implementation": "bench/harnessmm/ independent episode-local EDG prototype; not a product capability",
        "arms": {"edg_off": base, "edg_on": treatment},
        "comparison": {
            "estimated": estimated,
            "token_accounting_eligible": required,
            "main_conclusion_eligible": main_eligible,
            "actor_token_reduction": actor_reduction,
            "total_token_reduction": total_reduction,
            "actor_definition": "sum of provider usage.completion_tokens over all actor calls",
            "total_definition": "sum of provider usage.total_tokens, including repeatedly submitted context",
            "formula": "(edg_off - edg_on) / edg_off",
        },
        "quality": {
            "not_regressed": not_regressed,
            "improved": improved,
            "status": status,
            "endpoints": ["success_rate", "pass_at_1", "compile_pass_rate", "required_steps_complete", "artifact_complete"],
            "secondary_endpoints": ["mean_repairs", "mean_test_runs", "human_interventions"],
        },
        "paper_comparison": {
            "source": PAPER_URL,
            "source_correction": "The supplied arXiv:2610.28123 is an astrophysics paper; HarnessMM is arXiv:2610.32813.",
            "deepseek_actor_reduction": PAPER_ACTOR_REDUCTION,
            "beats_paper_actor_reduction": beats,
            "directly_comparable": False,
            "note": "Different harness, local model, episode-local prototype and fixed subset; never equate with the paper's full evaluation.",
        },
        "run_valid": main_eligible,
        "goal_attained": goal,
        "counterexample": {"present": bool(counter_reasons), "reasons": counter_reasons},
    }


def _percent(value: float | None) -> str:
    return "N/A" if value is None else f"{value:.2%}"


def _bool(value: Any) -> str:
    return "是" if value else "否"


def _diff(old: str, new: str, task_id: str) -> str:
    return "".join(difflib.unified_diff(
        old.splitlines(keepends=True),
        new.splitlines(keepends=True),
        fromfile=f"edg_off/{task_id}.py",
        tofile=f"edg_on/{task_id}.py",
    ))


def render_report(summary: dict[str, Any], baseline: list[dict[str, Any]], edg: list[dict[str, Any]], config: dict[str, Any]) -> str:
    comparison = summary["comparison"]
    quality = summary["quality"]
    lines = [
        "# Marguerite HarnessMM 双臂实测报告",
        "",
        f"**结论：{'达成' if summary['goal_attained'] else '未达成'}。** 质量：**{quality['status']}**；超过论文 87.93% Actor 降幅：**{_bool(summary['paper_comparison']['beats_paper_actor_reduction'])}**。",
        "",
        "> 这是 `bench/harnessmm/` 内的独立 episode-local EDG 原型实测，不是 Marguerite 产品内已上线的 EDG 能力。EDG 只替代重复模型回调；写代码、编译、运行测试与提交均真实执行。",
        "",
        "## 论文出处与编号勘误",
        "",
        "- HarnessMM 原文：[arXiv:2610.32813](https://arxiv.org/abs/2610.32813)，Yuhua Jiang、Chang Xu、Feifei Gao、Li Zhao 等，2026-10-23。",
        "- 任务输入给出的 `arXiv:2610.28123` 实际是太阳物理论文，不是 HarnessMM。论文的 87.93% / 29.54% / 成功率数字全部来自 2610.32813，不是本仓实测。",
        "- 本实验模型、harness、题集规模与原型均不同，只做数值对照，不宣称严格复现。",
        "",
        "## 可复现命令与环境",
        "",
        "```powershell",
        str(config.get("command", "")),
        "```",
        "",
        f"- 模型：`{config.get('model')}`；temperature=`{config.get('temperature')}`；seed=`{config.get('seed')}`；max_tokens/次=`{config.get('max_tokens')}`。",
        f"- 模型 digest：`{config.get('model_digest', 'N/A')}`。",
        f"- 数据集：本次 {config.get('dataset_tasks')} 题 / 官方 {config.get('dataset_total', 164)} 题；**不是论文的完整集，不可直接等同**。选题顺序为官方文件前 N 题，无挑题。",
        f"- 数据集 manifest SHA-256：`{config.get('dataset_manifest_sha256', 'N/A')}`；subset SHA-256：`{config.get('dataset_subset_sha256', 'N/A')}`。",
        f"- Actor token 预算硬上限：`{config.get('actor_token_budget', 'N/A')}`；人工干预：两臂均为 0。",
        "",
        "## 主指标（真实 usage，不用字符估算）",
        "",
        "Actor = 各次 provider 响应 `usage.completion_tokens` 之和；总 token = `usage.total_tokens` 之和，包含重复投递上下文。两组口径分列。",
        "",
        "| 指标 | EDG 关（基线） | EDG 开 |",
        "|---|---:|---:|",
    ]
    base = summary["arms"]["edg_off"]
    treatment = summary["arms"]["edg_on"]
    for label, key in [
        ("Actor tokens", "actor_tokens"),
        ("总 tokens", "total_tokens"),
        ("模型回调", "model_calls"),
        ("跳过回调", "skipped_callbacks"),
        ("最终成功率", "success_rate"),
        ("pass@1（首次代码）", "pass_at_1"),
        ("编译通过率", "compile_pass_rate"),
        ("返工次数", "repairs"),
        ("真实测试次数", "test_runs"),
        ("提交次数", "submit_runs"),
        ("人工干预", "human_interventions"),
    ]:
        left = _percent(base[key]) if key.endswith("rate") or key == "pass_at_1" else base[key]
        right = _percent(treatment[key]) if key.endswith("rate") or key == "pass_at_1" else treatment[key]
        lines.append(f"| {label} | {left} | {right} |")
    lines += [
        "",
        f"- **Actor token 降幅：{_percent(comparison['actor_token_reduction'])}**。算法：`(baseline_actor - edg_actor) / baseline_actor`。",
        f"- **总 token 降幅：{_percent(comparison['total_token_reduction'])}**。此口径含重复上下文，不与论文 Actor 数字混用。",
        f"- token 主结论可用：**{_bool(comparison['main_conclusion_eligible'])}**；estimated=`{str(comparison['estimated']).lower()}`。",
        f"- 必需步骤完整：**{_bool(comparison['token_accounting_eligible'])}**；若任一步被缓存吞掉，降幅置为 N/A，本版判不成立。",
        "",
        "## 质量门槛",
        "",
        f"- 成功率、pass@1、编译率、产物完整性与必需步骤均不回退：**{_bool(quality['not_regressed'])}**。",
        f"- 可比质量指标是否提升：**{_bool(quality['improved'])}**（无提升即记「持平」，不冒充达成质量向上目标）。",
        f"- 反例保留：**{_bool(summary['counterexample']['present'])}**；原因：`{', '.join(summary['counterexample']['reasons']) or '无'}`。",
        "",
        "## 逐题 token 对照",
        "",
        "| 题目 | 基线 Actor | EDG Actor | ΔActor | 基线总 token | EDG 总 token | 基线回调 | EDG 回调 | EDG 跳过 |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for left, right in zip(baseline, edg, strict=True):
        lines.append(
            f"| {left['task_id']} | {left['actor_tokens']} | {right['actor_tokens']} | {right['actor_tokens'] - left['actor_tokens']} | "
            f"{left['total_tokens']} | {right['total_tokens']} | {left['model_calls']} | {right['model_calls']} | {right['skipped_callbacks']} |"
        )
    lines += [
        "",
        "## 逐题质量对照",
        "",
        "| 题目 | 最终代码差异 | pass@1 基线→EDG | 最终成功 基线→EDG | 编译 基线→EDG | 返工 基线→EDG | 测试 基线→EDG | 必需步骤 基线→EDG | 人工干预 基线→EDG |",
        "|---|---|---|---|---|---:|---:|---|---:|",
    ]
    differences = []
    for left, right in zip(baseline, edg, strict=True):
        same = left["final_code"] == right["final_code"]
        diff_text = _diff(left["final_code"], right["final_code"], left["task_id"])
        if not same:
            differences.append((left["task_id"], diff_text))
        lines.append(
            f"| {left['task_id']} | {'相同' if same else '不同（见下方 unified diff）'} | "
            f"{_bool(left['pass_at_1'])}→{_bool(right['pass_at_1'])} | {_bool(left['success'])}→{_bool(right['success'])} | "
            f"{_bool(left['compile_pass'])}→{_bool(right['compile_pass'])} | {left['repairs']}→{right['repairs']} | "
            f"{left['test_runs']}→{right['test_runs']} | {_bool(left['required_steps_complete'])}→{_bool(right['required_steps_complete'])} | "
            f"{left['human_interventions']}→{right['human_interventions']} |"
        )
    lines += ["", "## 守卫命中与未命中原因", ""]
    for arm_name, tasks in [("EDG 关", baseline), ("EDG 开", edg)]:
        counts: dict[str, int] = {}
        for task in tasks:
            for event in task["guard_events"]:
                if not event["hit"]:
                    counts[event["reason"]] = counts.get(event["reason"], 0) + 1
        lines.append(f"- {arm_name}：`{json.dumps(counts, ensure_ascii=False, sort_keys=True)}`")
    failures = [task for task in baseline + edg if not task["success"] or not task["required_steps_complete"] or task["protocol_errors"]]
    lines += ["", "## 失败用例清单", ""]
    if not failures:
        lines.append("- 无。")
    for task in failures:
        lines.append(f"- `{task['arm']} / {task['task_id']}`：success={task['success']}，required={task['required_steps_complete']}，errors=`{task['protocol_errors']}`，error=`{task.get('error', '')}`。")
    lines += ["", "## 代码差异原文", ""]
    if not differences:
        lines.append("两臂逐题最终代码全部相同。")
    for task_id, diff_text in differences:
        lines += [f"### {task_id}", "", "```diff", diff_text.rstrip(), "```", ""]
    lines += ["## 原始输出与估算披露", "", "原始 provider 响应在 `raw/`，逐题记录在 `tasks/`，代码在 `artifacts/`。以下为汇总 JSON 原文；测试 stdout/stderr 保存在逐题 JSON 的 `test_history`，失败详情不以模型自述替代。", "", "```json", json.dumps(summary, ensure_ascii=False, indent=2), "```", ""]
    if comparison["estimated"]:
        lines.append("**存在估算或缺失 usage：本 run 不进主结论表，Actor/总 token 降幅为 N/A。**")
    else:
        lines.append("本次纳入汇总的 provider 响应均含真实 usage；没有 `字数/4` 估算，没有把跳过回调换算成虚构 token。")
    lines += ["", "## 来源", "", f"- [HarnessMM 论文]({PAPER_URL})", f"- [HumanEval 官方数据]({DATASET_URL})", ""]
    return "\n".join(lines)
