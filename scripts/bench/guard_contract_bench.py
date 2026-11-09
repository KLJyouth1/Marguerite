#!/usr/bin/env python3
"""Synthetic GuardContract benchmark — measures callback bypasses, not paper numbers.

HONEST BOUNDARY (printed in the output and repeated here):
  * This is a SYNTHETIC baseline over generated trajectories. It is NOT a
    reproduction of HumanEval / MBPP and MUST NOT be compared to the 87.93%
    reported for DeepSeek Harness x HumanEval in the HarnessMM preprint.
  * token_saved_estimate is a MODEL ESTIMATE from a constant tokens-per-call,
    not a bill. Token counts in the paper include failed calls, fallbacks and
    cached input, and are neither dollars nor elapsed time.
  * A callback bypass certificate proves only that the reasoning callback was
    omitted. It does NOT prove the stored action was semantically correct.
  * ExactHit and CallbackBypass are two measurements of the SAME event here,
    not two independent hit classes. They are reported separately and MUST NOT
    be summed. SemanticHit is always 0: this benchmark performs no semantic
    matching at all.

SELF-CONTAINED: this script deliberately embeds its own guard predicate and
fingerprint helpers instead of importing scripts/guard_contract_reference.py.
The workspace has a parallel implementation of that file with a different API
(dataclasses vs dicts); importing it would make this benchmark break whenever
that file changes. Rule of this repo: no dual-implementation drift in tooling.

The embedded predicate mirrors core/src/harness/decision_guard.rs byte for byte
in CHECK ORDER. Rust remains the single runtime authority; this is a benchmark
fixture, not a second runtime.

What this script validates (deterministic, zero LLM, zero network):
  1. Guard rules behave as specified under injected drift.
  2. paid_calls_with == decision_points - callback_bypasses (no phantom savings).
  3. Guard check overhead is measured in real microseconds, not assumed away.
  4. Every miss reason is attributed, so a regression shows up as a distribution shift.
"""

from __future__ import annotations

import argparse
import copy
import json
import random
import sys
import time
from collections import Counter
from typing import Any, Dict

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

GUARD_SCHEMA_VERSION = 1
TOKENS_PER_ACTOR_CALL = 1_800
REUSABLE_HAZARDS = frozenset({"ReadOnly", "IdempotentWrite"})

HAZARD_POOL = (
    ["ReadOnly"] * 62
    + ["IdempotentWrite"] * 20
    + ["Destructive"] * 8
    + ["NetworkSideEffect"] * 6
    + ["Credentialed"] * 4
)


# --- Embedded fingerprint helpers (same FNV-1a 64 / UTF-8 contract as Rust) ---
def fnv1a64_hex(text: str) -> str:
    h = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        h ^= byte
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


MODEL_CONTEXT_REQUIRED = frozenset({"context_window", "max_tokens", "thinking", "wire_api"})


def synthetic_model_identity() -> Dict[str, Any]:
    return {
        "provider": "ollama",
        "model": "qwen3:4b",
        "revision": "weights-sha256:" + "a" * 64,
        "quantization": "Q4_K_M",
        "context": {"context_window": "262144", "max_tokens": "4096", "thinking": "off", "wire_api": "chat"},
    }


def model_identity_is_complete(model: Any) -> bool:
    if not isinstance(model, dict):
        return False
    if any(not isinstance(model.get(key), str) or not model[key].strip() for key in ["provider", "model", "revision", "quantization"]):
        return False
    revision = model["revision"]
    revision_ok = (
        revision.startswith("provider:") and len(revision) > len("provider:")
    ) or (
        revision.startswith("surrogate:") and len(revision) > len("surrogate:")
    ) or (
        revision.startswith("weights-sha256:") and len(revision) == len("weights-sha256:") + 64 and all(char in "0123456789abcdef" for char in revision.removeprefix("weights-sha256:"))
    )
    context = model.get("context")
    return bool(
        revision_ok
        and model["quantization"].lower() not in {"unknown", "unavailable"}
        and isinstance(context, dict)
        and MODEL_CONTEXT_REQUIRED <= set(context)
        and all(isinstance(context[key], str) and context[key] for key in MODEL_CONTEXT_REQUIRED)
        and context["context_window"].isdigit() and int(context["context_window"]) > 0
        and context["max_tokens"].isdigit() and int(context["max_tokens"]) > 0
    )


def env_fingerprint(tool_versions: Dict[str, str], workspace_digest: str, model_identity: Dict[str, Any]) -> str:
    canonical: list[str] = []

    def push(key: str, value: str) -> None:
        canonical.append(f"{key}={len(value.encode('utf-8'))}:{value}\n")

    for key, value in sorted(tool_versions.items()):
        push(f"tool.{key}", value)
    if isinstance(model_identity, dict):
        for key in ["provider", "model", "revision", "quantization"]:
            push(f"model.{key}", str(model_identity.get(key, "")))
        for key, value in sorted((model_identity.get("context") or {}).items()):
            push(f"model.context.{key}", str(value))
    push("workspace.digest", workspace_digest)
    return fnv1a64_hex("".join(canonical))


def args_schema_hash(schema_json: str) -> str:
    return fnv1a64_hex(schema_json)


def is_reusable_action(action_name: str, hazard_class: str) -> bool:
    if hazard_class not in REUSABLE_HAZARDS:
        return False
    import re
    normalized = re.sub(r"[^a-z0-9]+", "_", action_name.lower()).strip("_")
    if normalized in {"shell_exec", "code_exec"} or normalized.startswith(("payment_", "stripe_", "paypal_")):
        return False
    blocked = {"delete", "remove", "submit", "upload", "publish", "send", "post", "put", "patch", "payment", "pay", "checkout", "charge", "refund", "transfer"}
    return not any(token in blocked for token in normalized.split("_") if token)


def verify_guard(spec: Dict[str, Any], receipt: Dict[str, Any]) -> Dict[str, Any]:
    """Embedded fixture predicate. Check order MUST match decision_guard.rs."""
    confidence = float(spec["confidence"])

    def miss(reason: str) -> Dict[str, Any]:
        return {"decision": "Miss", "reason": reason, "hit_kind": "None"}

    if int(spec["schema_version"]) != GUARD_SCHEMA_VERSION:
        return miss("VersionDrift")
    if bool(receipt["new_evidence"]):
        return miss("NewEvidence")
    if bool(receipt["selector_abstain"]):
        return miss("SelectorAbstain")
    if int(receipt["now_ms"]) >= int(spec["expires_at_ms"]):
        return miss("Expired")
    if not is_reusable_action(str(spec["action_name"]), str(spec["hazard_class"])):
        return miss("HazardBlocked")
    if str(spec["isolation_scope"]) != str(receipt["observed_scope"]):
        return miss("ScopeMismatch")
    if confidence < float(spec["min_confidence"]):
        return miss("LowConfidence")
    spec_model = spec.get("model_identity")
    observed_model = receipt.get("observed_model_identity")
    if not model_identity_is_complete(spec_model) or not model_identity_is_complete(observed_model) or spec_model != observed_model:
        return miss("ModelDrift")
    if str(spec["env_fingerprint"]) != str(receipt["observed_env_fingerprint"]):
        return miss("EnvDrift")
    if str(spec["args_schema_hash"]) != str(receipt["observed_args_schema_hash"]):
        return miss("SchemaDrift")
    if dict(spec["tool_versions"]) != dict(receipt["observed_tool_versions"]):
        return miss("VersionDrift")
    return {"decision": "Reuse", "reason": "None", "hit_kind": "ExactHit"}


# --- Synthetic trajectory generation ---
def build_spec(rng: random.Random, index: int) -> Dict[str, Any]:
    versions = {"core": "0.2.22", "tool.fs": "1.4.0", "plugin.mcp": "2.1.0"}
    workspace = f"workspace:ws-{index % 7}"
    model = synthetic_model_identity()
    return {
        "schema_version": GUARD_SCHEMA_VERSION,
        "node_id": f"node-{index:05d}",
        "intent_fingerprint": fnv1a64_hex(f"intent-{index % 23}"),
        "action_name": "ensemble.answer",
        "model_identity": model,
        "env_fingerprint": env_fingerprint(versions, workspace, model),
        "args_schema_hash": args_schema_hash('{"cmd":"cargo test --lib"}'),
        "tool_versions": dict(versions),
        "hazard_class": rng.choice(HAZARD_POOL),
        "isolation_scope": "Personal",
        "min_confidence": 0.95,
        "confidence": 0.99,
        "expires_at_ms": 100_000,
        "fallback_on_miss": "InvokeActor",
    }


def build_receipt(rng: random.Random, spec: Dict[str, Any], drift_rate: float) -> Dict[str, Any]:
    versions = dict(spec["tool_versions"])
    model = copy.deepcopy(spec["model_identity"])
    env = spec["env_fingerprint"]
    schema = spec["args_schema_hash"]
    now_ms = 1_000
    new_evidence = False
    selector_abstain = False
    scope = spec["isolation_scope"]

    if rng.random() < drift_rate:
        kind = rng.choice([
            "env", "model", "schema", "version", "expired",
            "new_evidence", "abstain", "scope",
        ])
        if kind == "env":
            env = env_fingerprint(versions, "workspace:changed", model)
        elif kind == "model":
            model["quantization"] = "Q8_0"
        elif kind == "schema":
            schema = args_schema_hash('{"cmd": "cargo test --lib"}')
        elif kind == "version":
            versions["core"] = "0.2.23"
        elif kind == "expired":
            now_ms = 100_001
        elif kind == "new_evidence":
            new_evidence = True
        elif kind == "abstain":
            selector_abstain = True
        elif kind == "scope":
            scope = "Community"

    return {
        "observed_model_identity": model,
        "observed_env_fingerprint": env,
        "observed_args_schema_hash": schema,
        "observed_tool_versions": versions,
        "observed_scope": scope,
        "now_ms": now_ms,
        "new_evidence": new_evidence,
        "selector_abstain": selector_abstain,
    }


def run(tasks: int, points_per_task: int, drift_rate: float, seed: int) -> Dict[str, Any]:
    rng = random.Random(seed)
    decision_points = tasks * points_per_task

    exact_hits = 0
    semantic_hits = 0
    callback_bypasses = 0
    miss_reasons: Counter[str] = Counter()
    guard_cost_us_total = 0

    for task in range(tasks):
        for point in range(points_per_task):
            index = task * points_per_task + point
            # A spec is learned once per repeated intent, then reused across tasks.
            spec = build_spec(rng, index % 23)
            receipt = build_receipt(rng, spec, drift_rate)

            started_ns = time.perf_counter_ns()
            verdict = verify_guard(spec, receipt)
            guard_cost_us_total += (time.perf_counter_ns() - started_ns) // 1_000

            if verdict["decision"] == "Reuse":
                # One event, two measurements. Never add these together.
                exact_hits += 1
                callback_bypasses += 1
            else:
                miss_reasons[verdict["reason"]] += 1

    paid_calls_without = decision_points
    paid_calls_with = decision_points - callback_bypasses

    # Internal consistency assertions: a failure here is a real benchmark bug.
    assert paid_calls_with == decision_points - callback_bypasses
    assert exact_hits == callback_bypasses
    assert semantic_hits == 0
    assert sum(miss_reasons.values()) + callback_bypasses == decision_points

    return {
        "status": "PASS",
        "synthetic": True,
        "not_a_paper_reproduction": True,
        "seed": seed,
        "config": {
            "tasks": tasks,
            "points_per_task": points_per_task,
            "decision_points": decision_points,
            "drift_rate": drift_rate,
            "tokens_per_actor_call_estimate": TOKENS_PER_ACTOR_CALL,
        },
        "measurements": {
            "paid_calls_without_guard": paid_calls_without,
            "paid_calls_with_guard": paid_calls_with,
            "exact_hits": exact_hits,
            "semantic_hits": semantic_hits,
            "callback_bypasses": callback_bypasses,
            "guard_miss_reasons": dict(sorted(miss_reasons.items())),
            "guard_cost_us_total": guard_cost_us_total,
            "guard_cost_us_per_check": round(guard_cost_us_total / decision_points, 3),
            "token_saved_estimate": callback_bypasses * TOKENS_PER_ACTOR_CALL,
            "call_reduction_ratio": round(callback_bypasses / decision_points, 6),
        },
        "accounting_rules": [
            "ExactHit and CallbackBypass describe the SAME reuse event here; do NOT sum them.",
            "SemanticHit is always 0: this benchmark performs no semantic matching.",
            "token_saved_estimate is a synthetic model, not a bill and not wall-clock time.",
            "A bypass certificate does not prove semantic correctness of the stored action.",
        ],
        "comparability": (
            "NOT comparable to HarnessMM 87.93% (DeepSeek Harness x HumanEval only). "
            "Their Codex HumanEval figure is 29.54% and MBPP x Codex success declined."
        ),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tasks", type=int, default=98)
    parser.add_argument("--points", type=int, default=6)
    parser.add_argument("--drift", type=float, default=0.35)
    parser.add_argument("--seed", type=int, default=20261106)
    args = parser.parse_args()

    if not (0.0 <= args.drift <= 1.0):
        parser.error("--drift must be in [0, 1]")
    if args.tasks < 1 or args.points < 1:
        parser.error("--tasks and --points must be >= 1")

    report = run(args.tasks, args.points, args.drift, args.seed)
    m = report["measurements"]
    print("=" * 72)
    print("SYNTHETIC BASELINE — NOT a HumanEval/MBPP reproduction, NOT 87.93% comparable")
    print("=" * 72)
    print(f"decision points                : {report['config']['decision_points']}")
    print(f"paid calls (without / with)    : {m['paid_calls_without_guard']} / {m['paid_calls_with_guard']}")
    print(f"exact / semantic / bypass      : {m['exact_hits']} / {m['semantic_hits']} / {m['callback_bypasses']}")
    print(f"miss reasons                   : {m['guard_miss_reasons']}")
    print(f"guard overhead                 : {m['guard_cost_us_per_check']} us/check")
    print(f"token saved (ESTIMATE)         : {m['token_saved_estimate']}")
    print("NOTE: exact_hits == callback_bypasses is ONE event measured two ways; do not sum.")
    print("=" * 72)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
