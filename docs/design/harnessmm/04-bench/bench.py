#!/usr/bin/env python3
"""HarnessMM EDG 可复现轨迹评测；只用标准库，不对标论文数字。"""

from __future__ import annotations

import argparse
import copy
import json
import math
import os
from pathlib import Path
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

# 统计提示线：小于该样本量只提示不确定，不作为通过/下架阈值。
SMALL_SAMPLE_LIMIT = 30
# Wilson 95% 区间使用的标准正态分位数，仅用于描述样本不确定性。
WILSON_Z = 1.959963984540054
# live 网络保护默认值，不是性能目标或额外延迟实测。
DEFAULT_LIVE_TIMEOUT_MS = 15000
MAX_LIVE_TIMEOUT_MS = 120000
LIVE_MAX_RESPONSE_BYTES = 4 * 1024 * 1024
PAPER_BOUNDARY = "论文报告值（arXiv:2610.32813）与本脚本输入轨迹计算值无关；本报告不作论文对标结论。"
QUALITY_BOUNDARY = "EDG 只替代推理，不替代执行与校验；只有质量配对样本才计入 token 收益。"
HASH_RE = re.compile(r"^sha256:[0-9a-f]{64}$")
ROOT_REQUIRED = {
    "schema_version", "trace_id", "step_id", "demo", "receipt", "tool", "action",
    "environment_fingerprint", "causal_dependency_hashes", "cache_candidate",
    "native", "cache_replay", "overhead",
}


class TraceError(ValueError):
    """输入轨迹不符合协议。"""


class LiveError(RuntimeError):
    """live 配置、传输或响应不符合协议。"""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def _object(value: object, where: str) -> dict:
    if not isinstance(value, dict):
        raise TraceError(f"{where} 必须是 object")
    return value


def _keys(value: dict, required: set[str], where: str, allowed: set[str] | None = None) -> None:
    missing = sorted(required - set(value))
    if missing:
        raise TraceError(f"{where} 缺字段: {', '.join(missing)}")
    unknown = sorted(set(value) - (allowed if allowed is not None else required))
    if unknown:
        raise TraceError(f"{where} 含未知字段: {', '.join(unknown)}")


def _string(value: object, where: str) -> str:
    if not isinstance(value, str) or not value:
        raise TraceError(f"{where} 必须是非空字符串")
    return value


def _boolean(value: object, where: str) -> bool:
    if type(value) is not bool:
        raise TraceError(f"{where} 必须是 boolean")
    return value


def _non_negative(value: object, where: str) -> int:
    if type(value) is not int or value < 0:
        raise TraceError(f"{where} 必须是非负整数")
    return value


def _hash(value: object, where: str, nullable: bool = False) -> str | None:
    if nullable and value is None:
        return None
    if not isinstance(value, str) or not HASH_RE.fullmatch(value):
        suffix = "或 null" if nullable else ""
        raise TraceError(f"{where} 必须是 sha256:+64 位小写十六进制{suffix}")
    return value


def _hash_list(value: object, where: str) -> list[str]:
    if not isinstance(value, list):
        raise TraceError(f"{where} 必须是数组")
    result = [_hash(item, f"{where}[{index}]") for index, item in enumerate(value)]
    if len(set(result)) != len(result):
        raise TraceError(f"{where} 不得含重复哈希")
    return result


def _validate_quality(value: object, where: str, nullable: bool = False) -> dict | None:
    if nullable and value is None:
        return None
    quality = _object(value, where)
    _keys(quality, {"execution", "mandatory_steps", "verification_steps"}, where)
    execution = _object(quality["execution"], f"{where}.execution")
    _keys(execution, {"attempted", "completed"}, f"{where}.execution")
    _boolean(execution["attempted"], f"{where}.execution.attempted")
    _boolean(execution["completed"], f"{where}.execution.completed")
    mandatory = _object(quality["mandatory_steps"], f"{where}.mandatory_steps")
    _keys(mandatory, {"total", "completed"}, f"{where}.mandatory_steps")
    mandatory_total = _non_negative(mandatory["total"], f"{where}.mandatory_steps.total")
    mandatory_completed = _non_negative(mandatory["completed"], f"{where}.mandatory_steps.completed")
    if mandatory_completed > mandatory_total:
        raise TraceError(f"{where}.mandatory_steps.completed 不得大于 total")
    verification = _object(quality["verification_steps"], f"{where}.verification_steps")
    _keys(verification, {"total", "passed"}, f"{where}.verification_steps")
    verification_total = _non_negative(verification["total"], f"{where}.verification_steps.total")
    verification_passed = _non_negative(verification["passed"], f"{where}.verification_steps.passed")
    if verification_passed > verification_total:
        raise TraceError(f"{where}.verification_steps.passed 不得大于 total")
    return quality


def _validate_model_identity(value: object, where: str) -> dict:
    model = _object(value, where)
    _keys(model, {"provider", "model", "revision", "quantization", "context"}, where)
    for key in ("provider", "model", "revision", "quantization"):
        _string(model[key], f"{where}.{key}")
    revision = model["revision"]
    revision_ok = (
        bool(re.fullmatch(r"weights-sha256:[0-9a-f]{64}", revision))
        or (revision.startswith("provider:") and len(revision) > len("provider:"))
        or (revision.startswith("surrogate:") and len(revision) > len("surrogate:"))
    )
    if not revision_ok:
        raise TraceError(f"{where}.revision 必须是 weights-sha256 / provider / surrogate 的精确标识")
    if model["quantization"].lower() in ("unknown", "unavailable"):
        raise TraceError(f"{where}.quantization 未知时禁止自动复用")
    context = _object(model["context"], f"{where}.context")
    required = {"context_window", "max_tokens", "thinking", "wire_api"}
    missing = sorted(required - set(context))
    if missing:
        raise TraceError(f"{where}.context 缺字段: {', '.join(missing)}")
    for key in required:
        _string(context[key], f"{where}.context.{key}")
    for key in ("context_window", "max_tokens"):
        if not context[key].isdigit() or int(context[key]) <= 0:
            raise TraceError(f"{where}.context.{key} 必须是十进制正整数字符串")
    return model


def _validate_environment(value: object, where: str) -> dict:
    environment = _object(value, where)
    _keys(environment, {"os", "working_dir", "key_files", "tool_versions", "model"}, where)
    _validate_model_identity(environment["model"], f"{where}.model")
    os_info = _object(environment["os"], f"{where}.os")
    _keys(os_info, {"system", "release", "arch"}, f"{where}.os")
    for key in os_info:
        _string(os_info[key], f"{where}.os.{key}")
    working_dir = _object(environment["working_dir"], f"{where}.working_dir")
    _keys(working_dir, {"mode", "normalized_hash"}, f"{where}.working_dir")
    if working_dir["mode"] not in ("absolute", "workspace_relative"):
        raise TraceError(f"{where}.working_dir.mode 非法")
    _hash(working_dir["normalized_hash"], f"{where}.working_dir.normalized_hash")
    if not isinstance(environment["key_files"], list):
        raise TraceError(f"{where}.key_files 必须是数组")
    for index, item in enumerate(environment["key_files"]):
        key_file = _object(item, f"{where}.key_files[{index}]")
        _keys(key_file, {"path", "sha256"}, f"{where}.key_files[{index}]")
        path = _string(key_file["path"], f"{where}.key_files[{index}].path")
        if path.startswith(("/", "\\")) or ".." in path.split("/") or "\\" in path:
            raise TraceError(f"{where}.key_files[{index}].path 必须是安全的 / 相对路径")
        _hash(key_file["sha256"], f"{where}.key_files[{index}].sha256")
    versions = _object(environment["tool_versions"], f"{where}.tool_versions")
    if not versions:
        raise TraceError(f"{where}.tool_versions 不得为空")
    for name, version in versions.items():
        _string(name, f"{where}.tool_versions key")
        _string(version, f"{where}.tool_versions.{name}")
    return environment


def validate_step(value: object, where: str = "trace") -> dict:
    step = _object(value, where)
    _keys(step, ROOT_REQUIRED, where)
    if step["schema_version"] != "harnessmm-edg-trace/v1":
        raise TraceError(f"{where}.schema_version 必须为 harnessmm-edg-trace/v1")
    _string(step["trace_id"], f"{where}.trace_id")
    _string(step["step_id"], f"{where}.step_id")
    _boolean(step["demo"], f"{where}.demo")

    receipt = _object(step["receipt"], f"{where}.receipt")
    _keys(receipt, {"receipt_hash", "receipt_ref", "recorded_at_ms", "result_hash"}, f"{where}.receipt")
    _hash(receipt["receipt_hash"], f"{where}.receipt.receipt_hash")
    _string(receipt["receipt_ref"], f"{where}.receipt.receipt_ref")
    _non_negative(receipt["recorded_at_ms"], f"{where}.receipt.recorded_at_ms")
    _hash(receipt["result_hash"], f"{where}.receipt.result_hash")

    tool = _object(step["tool"], f"{where}.tool")
    _keys(tool, {"name", "version", "plugin_version", "high_risk"}, f"{where}.tool")
    for key in ("name", "version", "plugin_version"):
        _string(tool[key], f"{where}.tool.{key}")
    _boolean(tool["high_risk"], f"{where}.tool.high_risk")

    action = _object(step["action"], f"{where}.action")
    _keys(action, {"name", "params", "params_schema", "params_schema_hash", "action_params_hash"}, f"{where}.action")
    _string(action["name"], f"{where}.action.name")
    _object(action["params"], f"{where}.action.params")
    _object(action["params_schema"], f"{where}.action.params_schema")
    _hash(action["params_schema_hash"], f"{where}.action.params_schema_hash")
    _hash(action["action_params_hash"], f"{where}.action.action_params_hash", nullable=True)
    _validate_environment(step["environment_fingerprint"], f"{where}.environment_fingerprint")
    _hash_list(step["causal_dependency_hashes"], f"{where}.causal_dependency_hashes")

    candidate = step["cache_candidate"]
    if candidate is not None:
        candidate = _object(candidate, f"{where}.cache_candidate")
        candidate_required = {
            "asset_id", "tool_name", "action_name", "params_schema_hash", "action_params_hash",
            "environment_fingerprint", "tool_version", "plugin_version", "causal_dependency_hashes",
            "verification_status", "auto_reuse_eligible", "high_risk",
        }
        _keys(candidate, candidate_required, f"{where}.cache_candidate")
        for key in ("asset_id", "tool_name", "action_name", "tool_version", "plugin_version"):
            _string(candidate[key], f"{where}.cache_candidate.{key}")
        _hash(candidate["params_schema_hash"], f"{where}.cache_candidate.params_schema_hash")
        _hash(candidate["action_params_hash"], f"{where}.cache_candidate.action_params_hash", nullable=True)
        _validate_environment(candidate["environment_fingerprint"], f"{where}.cache_candidate.environment_fingerprint")
        _hash_list(candidate["causal_dependency_hashes"], f"{where}.cache_candidate.causal_dependency_hashes")
        if candidate["verification_status"] not in ("unverified", "raced_passed", "retired"):
            raise TraceError(f"{where}.cache_candidate.verification_status 非法")
        _boolean(candidate["auto_reuse_eligible"], f"{where}.cache_candidate.auto_reuse_eligible")
        _boolean(candidate["high_risk"], f"{where}.cache_candidate.high_risk")

    native = _object(step["native"], f"{where}.native")
    _keys(native, {"actual_model_tokens", "duration_ms", "success", "result_hash", "quality"}, f"{where}.native")
    _non_negative(native["actual_model_tokens"], f"{where}.native.actual_model_tokens")
    _non_negative(native["duration_ms"], f"{where}.native.duration_ms")
    _boolean(native["success"], f"{where}.native.success")
    _hash(native["result_hash"], f"{where}.native.result_hash")
    _validate_quality(native["quality"], f"{where}.native.quality")
    if receipt["result_hash"] != native["result_hash"]:
        raise TraceError(f"{where}: receipt.result_hash 必须等于 native.result_hash")

    replay = _object(step["cache_replay"], f"{where}.cache_replay")
    replay_required = {"observed", "actual_model_tokens", "duration_ms", "success", "result_hash", "fallback_to_native", "quality"}
    _keys(replay, replay_required, f"{where}.cache_replay")
    observed = _boolean(replay["observed"], f"{where}.cache_replay.observed")
    if observed:
        _non_negative(replay["actual_model_tokens"], f"{where}.cache_replay.actual_model_tokens")
        _non_negative(replay["duration_ms"], f"{where}.cache_replay.duration_ms")
        _boolean(replay["success"], f"{where}.cache_replay.success")
        _hash(replay["result_hash"], f"{where}.cache_replay.result_hash")
        _boolean(replay["fallback_to_native"], f"{where}.cache_replay.fallback_to_native")
        _validate_quality(replay["quality"], f"{where}.cache_replay.quality")
    else:
        for key in replay_required - {"observed"}:
            if replay[key] is not None:
                raise TraceError(f"{where}.cache_replay.{key} 在未观察时必须为 null")

    overhead = _object(step["overhead"], f"{where}.overhead")
    overhead_required = {"lookup_duration_ms", "guard_duration_ms", "lookup_tokens", "guard_tokens", "retrieval_tokens"}
    _keys(overhead, overhead_required, f"{where}.overhead")
    for key in overhead_required:
        _non_negative(overhead[key], f"{where}.overhead.{key}")
    return step


def load_trace(path: str | os.PathLike[str]) -> list[dict]:
    trace_path = Path(path)
    steps: list[dict] = []
    with trace_path.open("r", encoding="utf-8-sig") as handle:
        for line_number, line in enumerate(handle, start=1):
            if not line.strip():
                continue
            try:
                value = json.loads(line)
            except json.JSONDecodeError as error:
                raise TraceError(f"第 {line_number} 行 JSON 无效: {error.msg}") from error
            steps.append(validate_step(value, f"第 {line_number} 行"))
    if not steps:
        raise TraceError("轨迹为空，无法计算指标")
    return steps


def quality_passed(value: object) -> bool:
    if not isinstance(value, dict):
        return False
    execution = value.get("execution", {})
    mandatory = value.get("mandatory_steps", {})
    verification = value.get("verification_steps", {})
    return (
        execution.get("attempted") is True
        and execution.get("completed") is True
        and mandatory.get("total", 0) == mandatory.get("completed")
        and verification.get("total", 0) > 0
        and verification.get("total") == verification.get("passed")
    )


def decide(step: dict) -> tuple[str, list[str]]:
    candidate = step["cache_candidate"]
    if candidate is None:
        return "miss", ["NO_CANDIDATE"]
    reasons: list[str] = []
    comparisons = (
        (step["tool"]["name"], candidate["tool_name"], "TOOL_NAME_MISMATCH"),
        (step["action"]["name"], candidate["action_name"], "ACTION_NAME_MISMATCH"),
        (step["action"]["params_schema_hash"], candidate["params_schema_hash"], "PARAMS_SCHEMA_HASH_MISMATCH"),
        (step["action"]["action_params_hash"], candidate["action_params_hash"], "ACTION_PARAMS_HASH_MISMATCH"),
        (step["environment_fingerprint"], candidate["environment_fingerprint"], "ENVIRONMENT_FINGERPRINT_MISMATCH"),
        (step["tool"]["version"], candidate["tool_version"], "TOOL_VERSION_MISMATCH"),
        (step["tool"]["plugin_version"], candidate["plugin_version"], "PLUGIN_VERSION_MISMATCH"),
        (step["causal_dependency_hashes"], candidate["causal_dependency_hashes"], "CAUSAL_DEPENDENCY_MISMATCH"),
    )
    for actual, expected, reason in comparisons:
        if actual != expected:
            reasons.append(reason)
    if step["action"]["action_params_hash"] is None or candidate["action_params_hash"] is None:
        reasons.append("ACTION_PARAMS_UNAVAILABLE")
    if candidate["verification_status"] != "raced_passed":
        reasons.append("VERIFICATION_NOT_PASSED")
    if candidate["auto_reuse_eligible"] is not True:
        reasons.append("AUTO_REUSE_NOT_ELIGIBLE")
    if step["tool"]["high_risk"] or candidate["high_risk"]:
        reasons.append("HIGH_RISK_BLOCKED")
        return "blocked", reasons
    return ("miss", reasons) if reasons else ("hit", [])


def wilson_interval(successes: int, trials: int) -> dict:
    if trials == 0:
        return {"method": "Wilson score", "level": 0.95, "successes": 0, "trials": 0, "lower": None, "upper": None, "note": "无样本，未计算区间"}
    proportion = successes / trials
    z_squared = WILSON_Z * WILSON_Z
    denominator = 1 + z_squared / trials
    center = (proportion + z_squared / (2 * trials)) / denominator
    margin = WILSON_Z * math.sqrt(proportion * (1 - proportion) / trials + z_squared / (4 * trials * trials)) / denominator
    note = f"样本少（n={trials}<{SMALL_SAMPLE_LIMIT}），区间仅作不确定性提示" if trials < SMALL_SAMPLE_LIMIT else f"n={trials}；区间仍不代表总体保证"
    return {
        "method": "Wilson score", "level": 0.95, "successes": successes, "trials": trials,
        "lower": max(0.0, center - margin), "upper": min(1.0, center + margin), "note": note,
    }


def evaluate_replay(steps: list[dict], mode: str = "replay") -> dict:
    native_tokens_total = sum(step["native"]["actual_model_tokens"] for step in steps)
    native_duration_total = sum(step["native"]["duration_ms"] for step in steps)
    lookup_count = len(steps)
    hit_count = miss_count = blocked_count = 0
    observed_hit_count = unobserved_hit_count = misuse_count = 0
    accounted_count = 0
    accounted_native_tokens = accounted_cached_tokens = 0
    accounted_native_duration = accounted_cached_duration = 0
    paired_count = paired_hit_count = 0
    paired_native_tokens = paired_cached_tokens = 0
    paired_native_duration = paired_cached_duration = 0
    native_quality_pass_count = cached_quality_pass_count = 0
    result_mismatch_count = cache_quality_failure_count = 0
    step_results: list[dict] = []

    for step in steps:
        decision, reasons = decide(step)
        if decision == "hit":
            hit_count += 1
        elif decision == "blocked":
            blocked_count += 1
        else:
            miss_count += 1

        native = step["native"]
        overhead = step["overhead"]
        overhead_tokens = overhead["lookup_tokens"] + overhead["guard_tokens"] + overhead["retrieval_tokens"]
        overhead_ms = overhead["lookup_duration_ms"] + overhead["guard_duration_ms"]
        native_quality = native["success"] and quality_passed(native["quality"])
        native_quality_pass_count += int(native_quality)
        replay = step["cache_replay"]
        observed_hit = decision == "hit" and replay["observed"]
        misuse = False
        result_match = True
        cached_quality = False
        accounted = True

        if decision == "hit" and not replay["observed"]:
            unobserved_hit_count += 1
            accounted = False
            cached_tokens = cached_duration = None
        else:
            if observed_hit:
                observed_hit_count += 1
                cached_tokens = replay["actual_model_tokens"] + overhead_tokens
                cached_duration = replay["duration_ms"] + overhead_ms
                if replay["fallback_to_native"]:
                    cached_tokens += native["actual_model_tokens"]
                    cached_duration += native["duration_ms"]
                result_match = replay["result_hash"] == native["result_hash"]
                cached_quality = replay["success"] and quality_passed(replay["quality"])
                misuse = (not replay["success"]) or (not result_match) or (not cached_quality)
                misuse_count += int(misuse)
                result_mismatch_count += int(not result_match)
                cache_quality_failure_count += int(not cached_quality)
            else:
                cached_tokens = native["actual_model_tokens"] + overhead_tokens
                cached_duration = native["duration_ms"] + overhead_ms
                cached_quality = native_quality
            cached_quality_pass_count += int(cached_quality)
            accounted_count += 1
            accounted_native_tokens += native["actual_model_tokens"]
            accounted_cached_tokens += cached_tokens
            accounted_native_duration += native["duration_ms"]
            accounted_cached_duration += cached_duration

        quality_paired = accounted and native_quality and cached_quality and result_match
        if quality_paired:
            paired_count += 1
            paired_hit_count += int(decision == "hit")
            paired_native_tokens += native["actual_model_tokens"]
            paired_cached_tokens += cached_tokens
            paired_native_duration += native["duration_ms"]
            paired_cached_duration += cached_duration

        step_results.append({
            "trace_id": step["trace_id"], "step_id": step["step_id"],
            "receipt_hash": step["receipt"]["receipt_hash"], "decision": decision,
            "reason_codes": reasons, "observed": observed_hit, "misuse": misuse,
            "result_match": result_match, "native_quality_passed": native_quality,
            "cached_quality_passed": cached_quality if accounted else None,
            "quality_paired": quality_paired,
            "native_model_tokens": native["actual_model_tokens"],
            "cached_model_tokens": cached_tokens,
            "native_duration_ms": native["duration_ms"], "cached_duration_ms": cached_duration,
            "validation_ms": overhead_ms, "overhead_tokens": overhead_tokens,
        })

    paired_net_tokens = paired_native_tokens - paired_cached_tokens if paired_count else None
    paired_latency_delta = paired_cached_duration - paired_native_duration if paired_count else None
    raw_net = accounted_native_tokens - accounted_cached_tokens if accounted_count else None
    contains_demo = any(step["demo"] for step in steps)
    sample_note = (
        f"样本少（lookup n={lookup_count}<{SMALL_SAMPLE_LIMIT}）；只描述输入轨迹，不能外推。"
        if lookup_count < SMALL_SAMPLE_LIMIT else
        f"lookup n={lookup_count}；仍只代表本输入轨迹，不构成总体保证。"
    )
    return {
        "ok": True,
        "mode": mode,
        "contains_demo": contains_demo,
        "evidence_scope": "demo_fixture" if contains_demo else "recorded_trace_replay",
        "paper_boundary": PAPER_BOUNDARY,
        "quality_boundary": QUALITY_BOUNDARY,
        "sample": {
            "lookup_count": lookup_count, "hit_count": hit_count, "miss_count": miss_count,
            "blocked_count": blocked_count, "reuse_attempt_count": observed_hit_count,
            "unobserved_hit_count": unobserved_hit_count, "misuse_count": misuse_count,
            "note": sample_note,
        },
        "native_path": {
            "step_count": lookup_count, "actual_model_tokens": native_tokens_total,
            "duration_ms": native_duration_total, "quality_pass_count": native_quality_pass_count,
        },
        "cached_path": {
            "accounted_step_count": accounted_count,
            "accounting_coverage": accounted_count / lookup_count,
            "accounted_native_model_tokens": accounted_native_tokens if accounted_count else None,
            "accounted_cached_model_tokens": accounted_cached_tokens if accounted_count else None,
            "raw_net_token_delta_est": raw_net,
            "note": "raw_net_token_delta_est 未做质量门，不得单独作为收益宣称。",
        },
        "quality_gate": {
            "cached_quality_pass_count": cached_quality_pass_count,
            "quality_paired_step_count": paired_count,
            "quality_paired_hit_count": paired_hit_count,
            "quality_excluded_step_count": lookup_count - paired_count,
            "result_mismatch_count": result_mismatch_count,
            "cache_quality_failure_count": cache_quality_failure_count,
        },
        "quality_gated_token": {
            "sample_count": paired_count,
            "hit_sample_count": paired_hit_count,
            "native_model_tokens": paired_native_tokens if paired_count else None,
            "cached_model_tokens": paired_cached_tokens if paired_count else None,
            "net_token_saved_est": paired_net_tokens,
            "net_token_saved_rate": paired_net_tokens / paired_native_tokens if paired_count and paired_native_tokens > 0 else None,
            "note": "仅在原生与缓存路径均执行完成、mandatory steps 完整、至少一项 verification 全通过且结果哈希一致时计算；miss 的检索/守卫开销计入配对净额。",
        },
        "latency": {
            "validation_ms": sum(result["validation_ms"] for result in step_results),
            "overhead_tokens": sum(result["overhead_tokens"] for result in step_results),
            "quality_paired_native_duration_ms": paired_native_duration if paired_count else None,
            "quality_paired_cached_duration_ms": paired_cached_duration if paired_count else None,
            "quality_paired_delta_ms": paired_latency_delta,
            "note": "毫秒不换算成 token；未观察命中不进入配对延迟。",
        },
        "confidence": {
            "hit_rate": wilson_interval(hit_count, lookup_count),
            "misuse_rate": wilson_interval(misuse_count, observed_hit_count),
            "quality_paired_hit_rate": wilson_interval(paired_hit_count, observed_hit_count),
            "note": "Wilson 区间只描述二项计数的不确定性；token 与延迟不据此伪造置信区间。",
        },
        "step_results": step_results,
    }


def _percent(value: float | None) -> str:
    return "未计算" if value is None else f"{value * 100:.2f}%"


def _interval(value: dict) -> str:
    if value["trials"] == 0:
        return "无样本"
    return f"95% Wilson [{_percent(value['lower'])}, {_percent(value['upper'])}]"


def render_console(report: dict) -> str:
    sample = report["sample"]
    token = report["quality_gated_token"]
    quality = report["quality_gate"]
    hit_rate = sample["hit_count"] / sample["lookup_count"]
    misuse_rate = sample["misuse_count"] / sample["reuse_attempt_count"] if sample["reuse_attempt_count"] else None
    paired_hit_rate = quality["quality_paired_hit_count"] / sample["reuse_attempt_count"] if sample["reuse_attempt_count"] else None
    title = "演示桩数据，非产品实测" if report["contains_demo"] else "输入轨迹计算，非 live 产品实测"
    rows = [
        ("命中率", f"{sample['hit_count']}/{sample['lookup_count']}", _percent(hit_rate), _interval(report["confidence"]["hit_rate"])),
        ("误复用率", f"{sample['misuse_count']}/{sample['reuse_attempt_count']}", _percent(misuse_rate), _interval(report["confidence"]["misuse_rate"])),
        ("质量配对命中率", f"{quality['quality_paired_hit_count']}/{sample['reuse_attempt_count']}", _percent(paired_hit_rate), _interval(report["confidence"]["quality_paired_hit_rate"])),
        ("质量配对 token 净节省（估算）", str(token["sample_count"]), str(token["net_token_saved_est"]) if token["net_token_saved_est"] is not None else "未计算", _percent(token["net_token_saved_rate"])),
        ("检索+守卫 token 开销", str(sample["lookup_count"]), str(report["latency"]["overhead_tokens"]), "不把毫秒换算成 token"),
        ("检索+守卫校验耗时", str(sample["lookup_count"]), f"{report['latency']['validation_ms']} ms", "输入轨迹记录值"),
        ("质量配对净延迟差", str(token["sample_count"]), f"{report['latency']['quality_paired_delta_ms']} ms" if report["latency"]["quality_paired_delta_ms"] is not None else "未计算", "cached − native"),
        ("质量排除步数", str(quality["quality_excluded_step_count"]), str(quality["quality_excluded_step_count"]), "这些命中不计 token 收益"),
        ("未观察命中", str(sample["unobserved_hit_count"]), str(sample["unobserved_hit_count"]), "不补 0、不猜 token/耗时"),
    ]
    headers = ("指标", "样本数", "输入轨迹计算值", "置信/口径")
    widths = [max(len(str(row[index])) for row in [headers, *rows]) for index in range(4)]
    lines = [
        f"HarnessMM EDG {report['mode'].upper()} | {title}",
        report["paper_boundary"],
        report["quality_boundary"],
        sample["note"],
        " | ".join(str(headers[index]).ljust(widths[index]) for index in range(4)),
        "-+-".join("-" * width for width in widths),
    ]
    lines.extend(" | ".join(str(row[index]).ljust(widths[index]) for index in range(4)) for row in rows)
    return "\n".join(lines)


def _live_url(raw_url: str) -> str:
    parsed = urllib.parse.urlparse(raw_url)
    if parsed.scheme not in ("http", "https") or not parsed.hostname:
        raise LiveError("LIVE_URL_INVALID", "gateway URL 必须是有效的 http/https JSON-RPC 地址")
    if parsed.hostname not in ("127.0.0.1", "localhost", "::1"):
        raise LiveError("LIVE_REMOTE_DENIED", "为避免把轨迹参数外发，live 仅允许回环网关")
    if parsed.username or parsed.password or parsed.query or parsed.fragment:
        raise LiveError("LIVE_URL_INVALID", "gateway URL 不得含 userinfo、query 或 fragment")
    return raw_url


def _observe_live(url: str, step: dict, timeout_ms: int, token: str | None) -> dict:
    payload = {"jsonrpc": "2.0", "id": step["step_id"], "method": "edg.bench.observe", "params": {"step": step}}
    headers = {"Content-Type": "application/json", "Accept": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(url, data=json.dumps(payload, ensure_ascii=False).encode("utf-8"), headers=headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=timeout_ms / 1000) as response:
            body = response.read(LIVE_MAX_RESPONSE_BYTES + 1)
    except urllib.error.HTTPError as error:
        raise LiveError("LIVE_HTTP_ERROR", f"网关返回 HTTP {error.code}；未读取或转发响应正文") from error
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise LiveError("LIVE_TRANSPORT_FAILED", f"真实网关调用失败：{type(error).__name__}；未自动重试") from error
    if len(body) > LIVE_MAX_RESPONSE_BYTES:
        raise LiveError("LIVE_RESPONSE_TOO_LARGE", "网关响应超过本地协议大小上限")
    try:
        envelope = json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise LiveError("LIVE_RESPONSE_INVALID", "网关响应不是 UTF-8 JSON") from error
    if not isinstance(envelope, dict) or envelope.get("jsonrpc") != "2.0" or envelope.get("id") != step["step_id"]:
        raise LiveError("LIVE_RESPONSE_INVALID", "JSON-RPC id 或版本不匹配")
    if "error" in envelope:
        error = envelope["error"]
        code = error.get("code", "unknown") if isinstance(error, dict) else "unknown"
        raise LiveError("LIVE_RPC_ERROR", f"网关拒绝 edg.bench.observe，JSON-RPC code={code}；不伪造 live 指标")
    result = envelope.get("result")
    if not isinstance(result, dict):
        raise LiveError("LIVE_RESPONSE_INVALID", "result 必须是 object")
    _keys(result, {"step_id", "cache_replay", "overhead"}, "live.result", allowed={"step_id", "cache_replay", "overhead"})
    if result["step_id"] != step["step_id"]:
        raise LiveError("LIVE_RESPONSE_INVALID", "result.step_id 不匹配")
    merged = copy.deepcopy(step)
    merged["cache_replay"] = result["cache_replay"]
    merged["overhead"] = result["overhead"]
    return validate_step(merged, f"live.{step['step_id']}")


def run_live(steps: list[dict], gateway_url: str, timeout_ms: int, token: str | None) -> dict:
    url = _live_url(gateway_url)
    if any(step["tool"]["high_risk"] or (step["cache_candidate"] or {}).get("high_risk") for step in steps):
        raise LiveError("LIVE_HIGH_RISK_BLOCKED", "此协议原型不执行高危轨迹；请先在宿主完成独立高危审批并移除这些步骤")
    observed_steps = [_observe_live(url, step, timeout_ms, token) for step in steps]
    report = evaluate_replay(observed_steps, mode="live")
    report["evidence_scope"] = "configured_loopback_gateway_observation"
    report["live"] = {"gateway": "loopback", "method": "edg.bench.observe", "request_count": len(steps), "retry_count": 0}
    return report


def _write_json(path: str | None, report: dict) -> None:
    serialized = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if path:
        destination = Path(path)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(serialized, encoding="utf-8", newline="\n")
        print(f"JSON_OUT={destination}")
    else:
        print("JSON_REPORT")
        print(serialized, end="")


def _common_arguments(parser: argparse.ArgumentParser) -> None:
    default_trace = Path(__file__).resolve().with_name("sample-trace.jsonl")
    parser.add_argument("--trace", default=str(default_trace), help="JSONL 轨迹路径")
    parser.add_argument("--json-out", help="JSON 报告输出路径；省略时同时打印到 stdout")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="mode", required=True)
    replay = subparsers.add_parser("replay", help="只读轨迹，不调用网关")
    _common_arguments(replay)
    live = subparsers.add_parser("live", help="调用真实回环网关 edg.bench.observe")
    _common_arguments(live)
    live.add_argument("--gateway-url", default=os.environ.get("MARGUERITE_GATEWAY_URL"), help="完整 JSON-RPC URL，也可用 MARGUERITE_GATEWAY_URL")
    live.add_argument("--timeout-ms", type=int, default=DEFAULT_LIVE_TIMEOUT_MS)
    live.add_argument("--confirm-execution", action="store_true", help="确认 live 会向真实网关发送轨迹并可能执行")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.mode == "live" and not args.gateway_url:
            raise LiveError("LIVE_NOT_CONFIGURED", "未配置真实网关：请提供 --gateway-url 或 MARGUERITE_GATEWAY_URL；未运行 live")
        steps = load_trace(args.trace)
        if args.mode == "replay":
            report = evaluate_replay(steps)
        else:
            if not args.confirm_execution:
                raise LiveError("LIVE_CONFIRMATION_REQUIRED", "live 可能产生真实执行；请显式添加 --confirm-execution")
            if not 1 <= args.timeout_ms <= MAX_LIVE_TIMEOUT_MS:
                raise LiveError("LIVE_TIMEOUT_INVALID", f"timeout-ms 必须在 1..{MAX_LIVE_TIMEOUT_MS}")
            report = run_live(steps, args.gateway_url, args.timeout_ms, os.environ.get("MARGUERITE_BENCH_TOKEN"))
        print(render_console(report))
        _write_json(args.json_out, report)
        return 0
    except LiveError as error:
        print(json.dumps({"ok": False, "code": error.code, "error": str(error)}, ensure_ascii=False), file=sys.stderr)
        return 2
    except (TraceError, OSError) as error:
        print(json.dumps({"ok": False, "code": "TRACE_INVALID", "error": str(error)}, ensure_ascii=False), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    raise SystemExit(main())
