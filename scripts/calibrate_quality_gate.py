#!/usr/bin/env python3
"""质量闸门标定协议：只校验与判定，**不产生测量数据**。

本脚本是 U2「省 token 且产出质量提高」在线闭环的启用开关。它把上一轮独立评审
抓到的两个漏洞变成不可绕过的输入约束：

  1. VeriCache 的「绝对 verifier」建立在确定性 golden（全量 KV）上，本仓没有 golden；
     独立模型 verifier 是另一次完整 LLM 推理，并不比被跳过的 Actor 便宜。
     => 因此必须提供 verifier_cost_tokens 与 saved_tokens_median 的**实测量级对照**，
        且 verifier_cost_tokens <= saved_tokens_median * rho_bp / 10000。
        付不起验收就拒绝标定，不许「机制空转」上线。
  2. actor_q_bp 在复用当次是反事实不可观测；执行者自评违背评估者分离。
     => 因此 baseline_produced_by 只能是独立裁判，actor_q_bp_samples 必须来自
        离线双轨对照轨迹，且样本数达到下限。

严厉边界：
  - 真实测量必须由**外部带 LLM 的运行**产生并写入 JSON 文件；本脚本不联网、
    不调模型、不生成任何「看起来像实测」的数字。
  - provenance != "measured" 一律拒绝标定；synthetic 数据只用于 --dry-run-synthetic
    演示判据流程，输出永不带 Calibrated，也绝不落盘为标定结果。
  - 无测量输入时的默认不是「失败」，而是 Uncalibrated（exit 2）——与 Rust
    quality_gate.rs::CalibrationState::Uncalibrated => RecommendOnly 对齐。
  - provenance 标签由上游报告**声明**，本脚本只能做结构与量级校验，**无法防止上游
    数据造假**（这与 HarnessMM 的 certificate「不证明语义正确」是同构边界）。
    特别是「离线合成轨迹 + provenance=measured」能通过全部结构校验：合成轨迹产出
    的一律是 E1，必须标 synthetic、不得进 Calibrated（见台账 §2 E2 硬规则）。
    因此人工审核**须核对真实 LLM 运行日志与 report_ref 可追溯性，而非只核报告格式**；
    切换到 CalibrationState::Calibrated 无自动路径。
  - --selftest 里用的同样是内存构造数据，只验证判据，不代表真实测量。

退出码：0 = Calibrated（可人工切换上线闸门）；2 = Uncalibrated（保守默认，自动复用关闭）；
        1 = 输入错误或非法写入企图。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

MIN_SAMPLE_COUNT = 30  # 工程下限占位；统计功效未实测，已登记测量缺口台账
MIN_REGRESSION_PASS_BP = 9500
ALLOWED_PRODUCERS = ("IndependentVerifier", "OfflineRegressionJudge")
ALLOWED_VERIFIERS = ("IndependentModel", "RegressionSuite")

REQUIRED = (
    "provenance", "report_ref", "measured_at_ms", "tenant_id",
    "guard_version", "tool_versions_hash", "model_version",
    "verifier_kind", "baseline_produced_by", "sample_count",
    "actor_q_bp_samples", "verifier_cost_tokens", "saved_tokens_median",
    "rho_bp", "regression_pass_rate_bp", "baseline_receipt_id",
)


def uncalibrated(reason: str, **extra) -> dict:
    out = {"calibration_state": "Uncalibrated", "reason": reason}
    out.update(extra)
    return out


def evaluate(p: dict) -> dict:
    """纯函数：把一份测量报告判成 Calibrated 或 Uncalibrated。"""
    missing = [k for k in REQUIRED if k not in p]
    if missing:
        return uncalibrated("measurement report lacks required fields",
                            missing=missing)

    if p["provenance"] != "measured":
        return uncalibrated(
            "provenance must be 'measured'; synthetic data can never calibrate",
            provenance=p["provenance"])

    if not isinstance(p["actor_q_bp_samples"], list) or not p["actor_q_bp_samples"]:
        return uncalibrated("actor_q_bp_samples must be a non-empty list of offline scores")

    samples = p["actor_q_bp_samples"]
    if not all(isinstance(x, int) and 0 <= x <= 10000 for x in samples):
        return uncalibrated("actor_q_bp_samples must be integers in [0,10000] basis points")

    n = p["sample_count"]
    if not isinstance(n, int) or n < MIN_SAMPLE_COUNT:
        return uncalibrated("sample count below the engineering floor",
                            sample_count=n, required_min=MIN_SAMPLE_COUNT)
    if n != len(samples):
        return uncalibrated("sample_count does not match actor_q_bp_samples length",
                            sample_count=n, actual=len(samples))

    if p["baseline_produced_by"] not in ALLOWED_PRODUCERS:
        return uncalibrated("baseline produced by the executor or an unrecognised judge",
                            baseline_produced_by=p["baseline_produced_by"])
    if p["verifier_kind"] not in ALLOWED_VERIFIERS:
        return uncalibrated("deterministic-rule verifier cannot certify a baseline",
                            verifier_kind=p["verifier_kind"])
    if not str(p["report_ref"]).strip():
        return uncalibrated("calibration report reference is empty")
    if p["regression_pass_rate_bp"] < MIN_REGRESSION_PASS_BP:
        return uncalibrated("regression suite pass rate below threshold",
                            observed_bp=p["regression_pass_rate_bp"],
                            required_bp=MIN_REGRESSION_PASS_BP)

    saved = p["saved_tokens_median"]
    rho = p["rho_bp"]
    cost = p["verifier_cost_tokens"]
    if not all(isinstance(v, int) and v >= 0 for v in (saved, rho, cost)):
        return uncalibrated("token figures must be non-negative integers")
    if not 0 <= rho <= 10000:
        return uncalibrated("rho_bp out of [0,10000]")
    budget = saved * rho // 10000
    if cost > budget:
        # 独立评审抓到的量级反例：验收付不起，抬 rho 到 100% 又令净节省趋零。
        return uncalibrated(
            "verifier costs more than the reinvestment budget; refusing to "
            "switch on a mechanism that would either stall or erase net savings",
            verifier_cost_tokens=cost, verification_budget=budget,
            saved_tokens_median=saved, rho_bp=rho)

    floor = min(samples)  # 保守下界；不做统计功效声明，见模块 docstring
    return {
        "calibration_state": "Calibrated",
        "quality_floor_bp": floor,
        "baseline_receipt_id": p["baseline_receipt_id"],
        "tenant_id": p["tenant_id"],
        "guard_version": p["guard_version"],
        "tool_versions_hash": p["tool_versions_hash"],
        "model_version": p["model_version"],
        "verifier_kind": p["verifier_kind"],
        "baseline_produced_by": p["baseline_produced_by"],
        "sample_count": n,
        "verification_budget": budget,
        "verifier_cost_tokens": cost,
        "rho_bp": rho,
        "provenance": "measured",
        "report_ref": p["report_ref"],
        "note": "Conservative floor = min(offline actor scores). Statistical power "
                "is NOT claimed; MIN_SAMPLE_COUNT is an engineering placeholder.",
    }


def demo_payload(provenance: str = "measured") -> dict:
    """仅用于 --selftest / --dry-run-synthetic 的构造数据，绝不代表真实测量。"""
    return {
        "provenance": provenance,
        "report_ref": "artifacts/calibration/SELFTEST-ONLY.json",
        "measured_at_ms": 0,
        "tenant_id": "t1",
        "guard_version": "g1",
        "tool_versions_hash": "t4",
        "model_version": "m7",
        "verifier_kind": "IndependentModel",
        "baseline_produced_by": "IndependentVerifier",
        "sample_count": 40,
        "actor_q_bp_samples": [7900 + (i % 5) * 50 for i in range(40)],
        "verifier_cost_tokens": 350,
        "saved_tokens_median": 1800,
        "rho_bp": 3000,
        "regression_pass_rate_bp": 9800,
        "baseline_receipt_id": "b-selftest",
    }


def selftest() -> bool:
    ok = True

    def expect(cond: bool, msg: str) -> None:
        nonlocal ok
        if not cond:
            ok = False
            print(f"[FAIL] selftest: {msg}")

    base = demo_payload()
    r = evaluate(base)
    expect(r["calibration_state"] == "Calibrated", "合法 measured 报告须可标定")
    expect(r["quality_floor_bp"] == min(base["actor_q_bp_samples"]), "floor 取保守下界")
    expect(r["verification_budget"] == 540, "预算 = saved * rho / 10000")

    expect(evaluate(demo_payload("synthetic"))["calibration_state"] == "Uncalibrated",
           "synthetic 冒充实测必须拒绝")
    short = dict(base, sample_count=5, actor_q_bp_samples=[8000] * 5)
    expect(evaluate(short)["calibration_state"] == "Uncalibrated", "样本不足必须拒绝")
    expensive = dict(base, verifier_cost_tokens=900)
    expect(evaluate(expensive)["calibration_state"] == "Uncalibrated",
           "verifier 贵于预算必须拒绝（量级反例）")
    selfjudge = dict(base, baseline_produced_by="ActorSelf")
    expect(evaluate(selfjudge)["calibration_state"] == "Uncalibrated",
           "执行者自评基线必须拒绝")
    rule = dict(base, verifier_kind="DeterministicRule")
    expect(evaluate(rule)["calibration_state"] == "Uncalibrated",
           "确定性规则裁判不得签发基线")
    expect(evaluate({"provenance": "measured"})["calibration_state"] == "Uncalibrated",
           "缺字段必须拒绝而不是崩溃")
    print("CALIBRATION_SELFTEST: " + ("PASS" if ok else "FAIL")
          + "  (构造数据仅验证判据，不代表真实测量)")
    return ok


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--measurements", type=Path,
                    help="外部真实测量 JSON；不传则输出保守默认 Uncalibrated")
    ap.add_argument("--write", type=Path,
                    help="仅 Calibrated 且 provenance=measured 时允许写结果文件")
    ap.add_argument("--selftest", action="store_true", help="只跑判据自检")
    ap.add_argument("--dry-run-synthetic", action="store_true",
                    help="用构造数据演示判定流程；输出永不含 Calibrated，且不落盘")
    args = ap.parse_args()

    if args.selftest:
        return 0 if selftest() else 1
    if not selftest():
        return 1

    if args.dry_run_synthetic:
        demo = demo_payload("synthetic")
        result = evaluate(demo)
        print(json.dumps({
            "SYNTHETIC_DEMO": True,
            "NOT_A_CALIBRATION": True,
            "judgement": result,
            "note": "演示只展示判据如何拒绝合成数据；此输出不得用作标定结果。"
        }, ensure_ascii=False, indent=1))
        if args.write:
            print("[FAIL] 拒绝把合成演示写成标定结果", file=sys.stderr)
            return 1
        return 0 if result["calibration_state"] == "Uncalibrated" else 1

    if args.measurements is None:
        result = uncalibrated(
            "no external measurement report supplied; auto-reuse stays OFF",
            hint="真实测量须由外部带 LLM 的双轨对照运行产生，见 measurement-gap-register.md")
        print(json.dumps(result, ensure_ascii=False, indent=1))
        if args.write:
            print("[FAIL] 未标定不得写标定结果", file=sys.stderr)
            return 1
        return 2

    if not args.measurements.is_file():
        print(f"[FAIL] measurement file not found: {args.measurements}", file=sys.stderr)
        return 1
    try:
        payload = json.loads(args.measurements.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"[FAIL] unreadable measurement report: {exc}", file=sys.stderr)
        return 1
    if not isinstance(payload, dict):
        print("[FAIL] measurement report must be a JSON object", file=sys.stderr)
        return 1

    result = evaluate(payload)
    print(json.dumps(result, ensure_ascii=False, indent=1))

    if args.write:
        if result["calibration_state"] != "Calibrated" or payload.get("provenance") != "measured":
            print("[FAIL] 拒绝写入非实测的标定结果", file=sys.stderr)
            return 1
        args.write.parent.mkdir(parents=True, exist_ok=True)
        args.write.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n",
                              encoding="utf-8")
        print(f"[PASS] calibration result written: {args.write}")

    return 0 if result["calibration_state"] == "Calibrated" else 2


if __name__ == "__main__":
    sys.exit(main())
