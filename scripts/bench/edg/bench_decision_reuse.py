#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# =============================================================================
# bench_decision_reuse.py — 决策复用（HarnessMM GDR）的命中率与 token 账本
# -----------------------------------------------------------------------------
# 回答两个问题，各自有分母：
#   1. 决策复用命中率 = 命中轮次 / **有候选节点的轮次**（没有候选的轮次不计分母，
#      也不能算成 miss —— 那会把「本来就没得复用」说成「复用失败」）。
#   2. 跳过的推理轮次省下多少 token = 命中轮次的 (input + output) 之和。
#
# 诚实性红线（与 scripts/bench/cache/bench_prefix_cache.py 同一纪律）：
#   - 轨迹必须自带 `token_source`：`measured`（provider 回执里的真实用量）或
#     `modeled`（按记账口径估算）。**缺这个字段就不产出节省百分比**，退出码 2。
#   - `modeled` 的报告里，节省数字必须逐处标注「建模值，非 provider 实测」。
#   - 本脚本**不发任何 LLM 请求**；它回放一条已录制的轨迹。
#
# 轨迹格式（edg-bench-trace/v1）：
# 关键：**候选节点（存的守卫）与当前观测（回执）必须是两组独立字段** ——
# GDR 比的就是这两者的差；同源字段无法构造漂移，命中率会虚高。
# {
#   "schema": "edg-bench-trace/v1",
#   "token_source": "measured" | "modeled",
#   "rounds": [
#     {
#       "node_id": "n1",
#       "action": {"name": "shell", "args": {"cmd": "cargo test"}},
#       # 候选节点：EDG 里存的那一份
#       "spec_args_schema": "{\"cmd\":\"<string>\"}",
#       "spec_tool_versions": {"core": "0.2.22"},
#       "spec_workspace_digest": "workspace:abc",
#       "spec_scope": "personal",
#       "spec_model_identity": {"provider":"ollama", "model":"qwen3:4b", "revision":"weights-sha256:<digest>", "quantization":"Q4_K_M", "context":{"context_window":"262144", "max_tokens":"4096", "thinking":"off", "wire_api":"chat"}},
#       # 当前观测：这一轮实际看到的回执（observed_model_identity 同结构）
#       "observed_args_schema": "{\"cmd\":\"<string>\"}",
#       "observed_tool_versions": {"core": "0.2.22"},
#       "observed_workspace_digest": "workspace:abc",
#       "observed_scope": "personal",
#       "now_ms": 1000,
#       "new_evidence": false,
#       "selector_abstain": false,
#       # 节点自身的属性
#       "hazard_class": "read_only" | "idempotent_write" | "destructive"
#                      | "network_side_effect" | "credentialed",
#       "confidence": 0.99, "min_confidence": 0.95, "expires_at_ms": 10000,
#       "llm_input_tokens": 1200, "llm_output_tokens": 300
#     }
#   ]
# }
#
# 用法：
#   python scripts/bench/edg/bench_decision_reuse.py --generate-demo --run
#   python scripts/bench/edg/bench_decision_reuse.py --trace <file.json> --run
#   python scripts/bench/edg/bench_decision_reuse.py --self-test
#
# 退出码：0 通过 / 1 不通过 / 2 无法验证（缺前置或口径缺失，**不算通过**）
# =============================================================================
from __future__ import annotations

import argparse
import datetime as dt
import json
import sys
from collections import Counter
from dataclasses import asdict
from pathlib import Path
from typing import Any

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from guard_contract_reference import (  # noqa: E402
    GuardSpec,
    ModelIdentity,
    HazardClass,
    IsolationScope,
    Fallback,
    Receipt,
    DecisionReuseController,
    args_schema_hash,
    env_fingerprint,
    fnv1a64_hex,
    synthetic_model_identity,
)

TRACE_SCHEMA = "edg-bench-trace/v1"


def demo_trace() -> dict[str, Any]:
    """Deterministic synthetic trace: mechanism self-check, not a product metric."""
    versions = {"core": "0.2.22", "tool.fs": "1.4.0"}
    schema = '{"cmd":"<string>"}'

    def round_entry(
        node_id: str,
        cmd: str,
        *,
        hazard: str = "read_only",
        scope: str = "personal",
        observed_scope: str | None = None,
        confidence: float = 0.99,
        min_confidence: float = 0.95,
        expires_at_ms: int = 10_000,
        now_ms: int = 1_000,
        new_evidence: bool = False,
        selector_abstain: bool = False,
        spec_versions: dict[str, str] | None = None,
        observed_versions: dict[str, str] | None = None,
        observed_args_schema: str | None = None,
        observed_model: dict[str, Any] | None = None,
        spec_schema_version: int = 1,
        input_tokens: int = 1_200,
        output_tokens: int = 300,
    ) -> dict[str, Any]:
        return {
            "node_id": node_id,
            "action": {"name": "ensemble.answer", "args": {"prompt": cmd}},
            "spec_schema_version": spec_schema_version,
            "spec_args_schema": schema,
            "spec_tool_versions": spec_versions or versions,
            "spec_workspace_digest": "workspace:demo",
            "spec_scope": scope,
            "spec_model_identity": asdict(synthetic_model_identity()),
            "observed_model_identity": observed_model or asdict(synthetic_model_identity()),
            "observed_args_schema": observed_args_schema or schema,
            "observed_tool_versions": observed_versions or versions,
            "observed_workspace_digest": "workspace:demo",
            "observed_scope": observed_scope or scope,
            "hazard_class": hazard,
            "confidence": confidence,
            "min_confidence": min_confidence,
            "expires_at_ms": expires_at_ms,
            "now_ms": now_ms,
            "new_evidence": new_evidence,
            "selector_abstain": selector_abstain,
            "llm_input_tokens": input_tokens,
            "llm_output_tokens": output_tokens,
        }

    rounds = [
        round_entry("n1", "cargo test"),
        round_entry("n2", "cargo test"),
        round_entry("n3", "cargo test", new_evidence=True),
        round_entry("n4", "cargo test", observed_scope="community"),
        round_entry("n5", "cargo test", hazard="network_side_effect"),
        round_entry("n6", "cargo test", confidence=0.40),
        round_entry("n7", "cargo test", expires_at_ms=999),
        round_entry("n8", "cargo test", observed_versions={"core": "0.2.23", "tool.fs": "1.4.0"}),
        round_entry("n9", "cargo test", selector_abstain=True),
        round_entry("n10", "cargo test", observed_args_schema='{"cmd":"<other>"}'),
        round_entry("n11", "cargo test", spec_schema_version=2),
        round_entry("n12", "cargo test", observed_model={**asdict(synthetic_model_identity()), "quantization": "Q8_0"}),
    ]
    return {
        "schema": TRACE_SCHEMA,
        "token_source": "modeled",
        "note": "synthetic trace: mechanism self-check only, not a hit-rate measurement",
        "rounds": rounds,
    }


def _model_from_round(value: object) -> ModelIdentity:
    return synthetic_model_identity() if value is None else ModelIdentity(**value)


def _spec_from_round(entry: dict[str, Any]) -> GuardSpec:
    versions = entry.get("spec_tool_versions") or {}
    model = _model_from_round(entry.get("spec_model_identity"))
    env_fp = env_fingerprint(versions, entry.get("spec_workspace_digest", ""), model)
    return GuardSpec(
        schema_version=int(entry.get("spec_schema_version", 1)),
        node_id=str(entry.get("node_id", "")),
        intent_fingerprint=fnv1a64_hex(str(entry.get("node_id", ""))),
        action_name=str((entry.get("action") or {}).get("name", "ensemble.answer")),
        model_identity=model,
        env_fingerprint=env_fp,
        args_schema_hash=args_schema_hash(str(entry.get("spec_args_schema", ""))),
        tool_versions=versions,
        hazard_class=HazardClass(entry.get("hazard_class", "read_only")),
        isolation_scope=IsolationScope(entry.get("spec_scope", "personal")),
        min_confidence=float(entry.get("min_confidence", 0.95)),
        confidence=float(entry.get("confidence", 0.99)),
        expires_at_ms=int(entry.get("expires_at_ms", 0)),
        fallback_on_miss=Fallback.INVOKE_ACTOR,
    )


def _receipt_from_round(entry: dict[str, Any]) -> Receipt:
    versions = entry.get("observed_tool_versions") or {}
    model = _model_from_round(entry.get("observed_model_identity"))
    env_fp = env_fingerprint(versions, entry.get("observed_workspace_digest", ""), model)
    return Receipt(
        observed_model_identity=model,
        observed_env_fingerprint=env_fp,
        observed_args_schema_hash=args_schema_hash(str(entry.get("observed_args_schema", ""))),
        observed_tool_versions=versions,
        observed_scope=IsolationScope(entry.get("observed_scope", "personal")),
        now_ms=int(entry.get("now_ms", 0)),
        new_evidence=bool(entry.get("new_evidence", False)),
        selector_abstain=bool(entry.get("selector_abstain", False)),
    )


def run_trace(trace: dict[str, Any]) -> dict[str, Any]:
    """Replay a trace through the controller and compute the two metrics."""
    if trace.get("schema") != TRACE_SCHEMA:
        raise SystemExit(f"[FAIL] 轨迹 schema 不支持: {trace.get('schema')!r}（期望 {TRACE_SCHEMA}）")
    token_source = trace.get("token_source")
    if token_source not in ("measured", "modeled"):
        raise SystemExit(
            "[FAIL] 轨迹缺少 token_source（measured | modeled）。口径不明不产出节省数字。"
        )

    executed: list[tuple[str, dict[str, str]]] = []
    controller = DecisionReuseController(
        executor=lambda name, args: executed.append((name, dict(args))) or "ok"
    )

    hits = 0
    misses: Counter[str] = Counter()
    rounds_with_candidate = 0
    rounds_without_candidate = 0
    baseline_tokens = 0
    avoided_tokens = 0
    per_round: list[dict[str, Any]] = []
    safety_violations: list[str] = []

    for entry in trace.get("rounds", []):
        action = entry.get("action")
        if not action:
            rounds_without_candidate += 1
            per_round.append({"node_id": entry.get("node_id"), "outcome": "no_candidate"})
            continue

        rounds_with_candidate += 1
        spec = _spec_from_round(entry)
        receipt = _receipt_from_round(entry)
        round_tokens = int(entry.get("llm_input_tokens", 0)) + int(
            entry.get("llm_output_tokens", 0)
        )
        baseline_tokens += round_tokens

        outcome = controller.dispatch(spec, receipt, action, now_ms=receipt.now_ms)
        if outcome.reused:
            hits += 1
            avoided_tokens += round_tokens
            if not executed:
                safety_violations.append(f"{spec.node_id}: 命中但原生执行入口未被调用")
            else:
                name, args = executed[-1]
                if name != action.get("name") or args != (action.get("args") or {}):
                    safety_violations.append(
                        f"{spec.node_id}: 复用派发的动作与轨迹记录不一致"
                    )
            if spec.hazard_class in (
                HazardClass.DESTRUCTIVE,
                HazardClass.NETWORK_SIDE_EFFECT,
                HazardClass.CREDENTIALED,
            ):
                safety_violations.append(f"{spec.node_id}: 高危动作被自动复用")
            per_round.append(
                {
                    "node_id": spec.node_id,
                    "outcome": "hit",
                    "hit_kind": outcome.verdict.hit_kind.value,
                    "avoided_tokens": round_tokens,
                }
            )
        else:
            misses[outcome.skipped_reason or outcome.verdict.reason.value] += 1
            per_round.append(
                {
                    "node_id": spec.node_id,
                    "outcome": "miss",
                    "reason": outcome.skipped_reason or outcome.verdict.reason.value,
                    "avoided_tokens": 0,
                }
            )

    hit_rate = (hits / rounds_with_candidate) if rounds_with_candidate else None
    reduction = (avoided_tokens / baseline_tokens) if baseline_tokens else None

    return {
        "schema": "edg-bench-report/v1",
        "generated_at_utc": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "token_source": token_source,
        "token_source_note": (
            "provider 实测用量"
            if token_source == "measured"
            else "建模值（按记账口径估算），**非 provider 实测**"
        ),
        "rounds_total": len(trace.get("rounds", [])),
        "rounds_with_candidate": rounds_with_candidate,
        "rounds_without_candidate": rounds_without_candidate,
        "hits": hits,
        "misses": dict(sorted(misses.items())),
        "hit_rate": hit_rate,
        "hit_rate_denominator": "rounds_with_candidate",
        "baseline_tokens": baseline_tokens,
        "avoided_tokens": avoided_tokens,
        "token_reduction": reduction,
        "safety_violations": safety_violations,
        "per_round": per_round,
    }


def render_markdown(report: dict[str, Any]) -> str:
    source_note = report["token_source_note"]
    hit_rate = report["hit_rate"]
    reduction = report["token_reduction"]
    lines = [
        "# 决策复用（HarnessMM GDR）基准报告",
        "",
        f"- 生成时间（UTC）：{report['generated_at_utc']}",
        f"- token 口径：**{report['token_source']}** — {source_note}",
        "",
        "## 命中率",
        "",
        f"- 命中：{report['hits']}",
        f"- 分母（rounds_with_candidate）：{report['rounds_with_candidate']}",
        f"- 无候选轮次（不计分母、不算 miss）：{report['rounds_without_candidate']}",
        f"- **命中率：{hit_rate:.2%}**" if hit_rate is not None else "- 命中率：N/A（无候选轮次）",
        "",
        "## 未命中原因分布",
        "",
    ]
    if report["misses"]:
        for reason, count in report["misses"].items():
            lines.append(f"- `{reason}`：{count}")
    else:
        lines.append("- 无")
    lines += [
        "",
        "## token 账本",
        "",
        f"- 基线 token（有候选轮次合计）：{report['baseline_tokens']}",
        f"- 复用跳过 token：{report['avoided_tokens']}",
        (
            f"- **降幅：{reduction:.2%}**（口径：{source_note}）"
            if reduction is not None
            else "- 降幅：N/A"
        ),
        "",
        "## 安全断言",
        "",
    ]
    if report["safety_violations"]:
        for item in report["safety_violations"]:
            lines.append(f"- ❌ {item}")
    else:
        lines.append("- ✅ 无高危动作自动复用、无动作漂移")
    lines.append("")
    return "\n".join(lines)


def write_report(report: dict[str, Any], out_dir: Path) -> tuple[Path, Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d")
    json_path = out_dir / f"edg-bench-{stamp}.json"
    md_path = out_dir / f"edg-bench-{stamp}.md"
    json_path.write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    md_path.write_text(render_markdown(report), encoding="utf-8")
    return json_path, md_path


def self_test() -> list[str]:
    failures: list[str] = []
    trace = demo_trace()
    report = run_trace(trace)

    if report["rounds_with_candidate"] != 12:
        failures.append(f"候选轮次计数错误: {report['rounds_with_candidate']}")
    if report["hits"] != 2:
        failures.append(f"命中数错误: {report['hits']}（期望 2：n1/n2）")
    if report["hit_rate"] is None or abs(report["hit_rate"] - 2 / 12) > 1e-9:
        failures.append(f"命中率错误: {report['hit_rate']}")
    if report["baseline_tokens"] != 12 * 1500:
        failures.append(f"基线 token 错误: {report['baseline_tokens']}")
    if report["avoided_tokens"] != 2 * 1500:
        failures.append(f"跳过 token 错误: {report['avoided_tokens']}")
    if report["safety_violations"]:
        failures.append(f"安全断言失败: {report['safety_violations']}")

    expected_misses = {
        "new_evidence",
        "scope_mismatch",
        "hazard_blocked",
        "low_confidence",
        "expired",
        "env_drift",
        "selector_abstain",
        "schema_drift",
        "version_drift",
        "model_drift",
    }
    if set(report["misses"]) != expected_misses:
        failures.append(f"未命中原因集合不符: {sorted(report['misses'])}")

    # A trace without a token source must be refused, not silently reported.
    bad = dict(trace)
    bad.pop("token_source")
    try:
        run_trace(bad)
    except SystemExit:
        pass
    else:
        failures.append("缺 token_source 的轨迹未被拒绝")

    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description="决策复用命中率与 token 账本基准")
    parser.add_argument("--trace", help="轨迹 JSON 路径")
    parser.add_argument("--generate-demo", action="store_true", help="生成合成演示轨迹")
    parser.add_argument("--run", action="store_true", help="回放轨迹并产出报告")
    parser.add_argument("--self-test", action="store_true", help="跑基准自身的一致性检查")
    parser.add_argument(
        "--out-dir",
        default=str(ROOT / "artifacts" / "edg-bench"),
        help="报告输出目录（默认 artifacts/edg-bench）",
    )
    args = parser.parse_args()

    if args.self_test:
        failures = self_test()
        if failures:
            print(f"[FAIL] 基准自检 {len(failures)} 项不通过")
            for item in failures:
                print(f"  - {item}")
            return 1
        print("[PASS] 基准自检通过")
        return 0

    if not args.run:
        parser.print_help()
        return 2

    if args.generate_demo:
        trace = demo_trace()
    elif args.trace:
        trace = json.loads(Path(args.trace).read_text(encoding="utf-8-sig"))
    else:
        print("[FAIL] 需要 --trace <file> 或 --generate-demo")
        return 2

    report = run_trace(trace)
    json_path, md_path = write_report(report, Path(args.out_dir))

    hit_rate = report["hit_rate"]
    reduction = report["token_reduction"]
    print(f"[INFO] 命中 {report['hits']}/{report['rounds_with_candidate']}"
          f"（分母 = rounds_with_candidate）"
          + (f"，命中率 {hit_rate:.2%}" if hit_rate is not None else ""))
    print(f"[INFO] token 口径 {report['token_source']}：{report['token_source_note']}")
    if reduction is not None:
        print(f"[INFO] token 降幅 {reduction:.2%}"
              f"（{report['avoided_tokens']}/{report['baseline_tokens']}）")
    print(f"[INFO] 报告: {json_path}")
    print(f"[INFO] 报告: {md_path}")

    if report["safety_violations"]:
        print(f"[FAIL] 安全断言失败 {len(report['safety_violations'])} 项")
        for item in report["safety_violations"]:
            print(f"  - {item}")
        return 1

    print("[PASS] 回放完成，安全断言全部通过")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
