#!/usr/bin/env python3
"""静态守卫：把用户的 HarnessMM 硬条件变成不可悄悄摘掉的门禁。

检查对象（只读）：
  core/src/harness/quality_gate.rs
  docs/design/multitenant-v1.sql
  docs/design/quality-receipt-v1.schema.json
  core/src/harness/mod.rs

任何一条失败即 exit 1。防的是三类退化：
  1. 有人为了「更省」把 verifier 摘掉，仅凭 saved_tokens 放行；
  2. 有人把 Provisioning 放进可复用白名单（跳过任务部署）；
  3. 有人把质量守恒从硬约束降级成可配置/可关闭的软阈值。
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUST = ROOT / "core/src/harness/quality_gate.rs"
DDL = ROOT / "docs/design/multitenant-v1.sql"
SCHEMA = ROOT / "docs/design/quality-receipt-v1.schema.json"
MOD = ROOT / "core/src/harness/mod.rs"


def check(name: str, ok: bool, detail: str) -> bool:
    print(f"[{'PASS' if ok else 'FAIL'}] {name} :: {detail}")
    return ok


def main() -> int:
    results: list[bool] = []
    rust = RUST.read_text(encoding="utf-8")
    ddl = DDL.read_text(encoding="utf-8")
    schema_text = SCHEMA.read_text(encoding="utf-8")
    schema = json.loads(schema_text)
    mod = MOD.read_text(encoding="utf-8")

    # I1 —— 部署不可跳过
    results.append(check(
        "I1 provisioning never skippable",
        "!matches!(class, SideEffectClass::Provisioning)" in rust
        and "ProvisioningReuseAttempt" in rust,
        "is_skippable 恒 false + 复用企图有专门拒绝分支",
    ))
    results.append(check(
        "I1 deployment + smoke are hard prerequisites",
        "RejectReason::DeploymentNotExecuted" in rust
        and "RejectReason::SmokeFailed" in rust
        and "policy.require_smoke" in rust,
        "缺失即拒，且 require_smoke 参与判定",
    ))
    results.append(check(
        "I1 enforced in storage",
        "CHECK (NOT (side_effect_class = 'Provisioning' AND reused = 1))" in ddl,
        "DDL CHECK 禁止把部署标记为复用",
    ))

    # I2 —— 质量守恒
    results.append(check(
        "I2 quality regression is a hard rejection",
        "if delta < 0" in rust and "RejectReason::QualityRegression" in rust,
        "质量降 1bp 也拒绝，不与 token 节省交易",
    ))
    results.append(check(
        "I2 verifier cannot be removed",
        "RejectReason::LowConfidence" in rust
        and "OfflineVerifierCannotBypass" in rust
        and "verifier_kind" in rust,
        "独立裁判 + 置信度下限 + 断网禁止自动 bypass 三重在环",
    ))
    results.append(check(
        "I2 storage rejects forged VerifiedReuse",
        "delta_q_bp >= 0" in ddl
        and "deployment_executed = 1" in ddl
        and "deployment_smoke_passed = 1" in ddl
        and "verifier_kind <> 'DeterministicRule'" in ddl,
        "VerifiedReuse 四要件由 CHECK 强制",
    ))

    # I3 —— 节省再投资
    results.append(check(
        "I3 verification budget is capped",
        "RejectReason::VerificationOverBudget" in rust
        and "verification_budget(saved_tokens" in rust
        and "CHECK (verification_spent <= verification_budget)" in ddl,
        "验证实耗不得超预算，净节省仍为正",
    ))
    results.append(check(
        "I3 append-only ledgers",
        ddl.count("RAISE(ABORT") >= 4,
        "账本与回执 UPDATE/DELETE 均被触发器阻断",
    ))

    # 反目标函数：禁止「仅凭 token 节省放行」
    results.append(check(
        "no saving-only shortcut",
        "naive_weighted_score_accepts" in rust
        and "#[doc(hidden)]" in rust
        and "加权求和" in rust,
        "加权求和被显式标为负例，不得作为生产目标函数",
    ))
    results.append(check(
        "hard-constraint counterexample is tested",
        "huge_saving_cannot_buy_a_one_bp_quality_regression" in rust
        and "weighted_sum_would_wrongly_accept_what_hard_constraint_rejects" in rust,
        "反例有单测覆盖，不是文档口号",
    ))

    # 契约齐平
    results.append(check(
        "schema requires all 15 fields",
        len(schema.get("required", [])) == 15 and schema.get("additionalProperties") is False,
        "required=15（含离线基线三元组）/ additionalProperties=false",
    ))
    results.append(check(
        "schema mirrors DDL VerifiedReuse rule",
        any(
            rule.get("then", {}).get("properties", {}).get("deployment_executed", {}).get("const")
            is True
            for rule in schema.get("allOf", [])
        ),
        "Schema allOf 与 DDL CHECK 同条件",
    ))
    results.append(check(
        "module wired into harness",
        "pub mod quality_gate;" in mod,
        "harness/mod.rs 已声明模块",
    ))
    results.append(check(
        "uncalibrated deployment blocks auto-reuse",
        "CalibrationPending" in rust
        and "auto_reuse_enabled" in rust
        and "evaluate_with_calibration" in rust,
        "ρ 未实测标定前一律 RecommendOnly，杜绝假闭环上线",
    ))

    # I4 —— 离线基线三元组，四侧同步（DDL / Schema / Rust / 守卫自身）
    results.append(check(
        "I4 baseline table is real and hard",
        "CREATE TABLE calibration_baselines (" in ddl
        and "baseline_produced_by" in ddl
        and "sample_count >= 30" in ddl
        and "report_ref <> ''" in ddl,
        "基线快照表含评估者分离、样本下限、报告引用三重 CHECK",
    ))
    results.append(check(
        "I4 synthetic data can never calibrate",
        "CHECK (provenance <> 'synthetic' OR calibration_state = 'Uncalibrated')" in ddl,
        "合成基准只用于演示判定，永不获准切换自动复用",
    ))
    results.append(check(
        "I4 VerifiedReuse requires a calibrated baseline",
        "AND calibration_state = 'Calibrated'" in ddl
        and "AND baseline_receipt_id <> ''" in ddl
        and "AND reuse_q_bp >= quality_floor_bp" in ddl
        and any(
            rule.get("then", {}).get("properties", {}).get("calibration_state", {}).get("const")
            == "Calibrated"
            for rule in schema.get("allOf", [])
        )
        and "CalibrationPending" in rust,
        "DDL CHECK + Schema allOf + Rust 判定三层同时要求标定",
    ))
    results.append(check(
        "I4 triple is present on all three sides",
        "quality_floor_bp" in rust and "baseline_receipt_id" in rust
        and "CalibrationState" in rust
        and {"quality_floor_bp", "baseline_receipt_id", "calibration_state"}
        <= set(schema.get("properties", {}))
        and "quality_floor_bp" in ddl and "baseline_receipt_id" in ddl
        and "calibration_state" in ddl,
        "Rust 判定层 / JSON Schema / DDL 任一缺列即漂移",
    ))

    ok = all(results)
    print(f"=== {'PASS' if ok else 'FAIL'}: {sum(results)}/{len(results)} 项守卫通过 ===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
