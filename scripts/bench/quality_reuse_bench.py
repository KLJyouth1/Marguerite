#!/usr/bin/env python3
"""质量守恒合成基准（self-contained，不 import 任何会被并行会话改写的模块）。

目的不是复现论文指标，而是把用户的硬条件变成可回归的数字：
    省 token，但部署真实执行、任务效果不降、产出质量 delta_q >= 0。

输出三组计数：
  - 命中口径（ExactHit / SemanticHit / CallbackBypass）—— 观测，禁止与判定相加
  - 判定结果（VerifiedReuse / RejectToActor / RecommendOnly）
  - 被硬约束拦下的「高节省但降质」案例数（本基准最重要的一列）

判定顺序与 core/src/harness/quality_gate.rs::evaluate_reuse 逐条对齐。
"""

from __future__ import annotations

import time
from dataclasses import dataclass, replace

RHO_BP = 3_000
MIN_CONF_BP = 9_000
REQUIRE_SMOKE = True


@dataclass(frozen=True)
class Evidence:
    side_effect_class: str  # Provisioning / Execution / ReadOnly
    deployment_executed: bool
    deployment_smoke_passed: bool
    reused_marker: bool
    guard_passed: bool
    version_drift: bool
    hazard_allowed: bool
    actor_q_bp: int
    reuse_q_bp: int
    saved_tokens: int
    verifier_kind: str  # DeterministicRule / IndependentModel / RegressionSuite
    verifier_conf_bp: int
    verification_spent: int
    hit_kind: str

    @staticmethod
    def healthy() -> "Evidence":
        return Evidence(
            side_effect_class="ReadOnly",
            deployment_executed=True,
            deployment_smoke_passed=True,
            reused_marker=False,
            guard_passed=True,
            version_drift=False,
            hazard_allowed=True,
            actor_q_bp=8_000,
            reuse_q_bp=8_250,
            saved_tokens=1_800,
            verifier_kind="IndependentModel",
            verifier_conf_bp=9_500,
            verification_spent=400,
            hit_kind="ExactHit",
        )


def verification_budget(saved_tokens: int, rho_bp: int = RHO_BP) -> int:
    return saved_tokens * min(rho_bp, 10_000) // 10_000


def evaluate(ev: Evidence) -> tuple[str, str]:
    """返回 (verdict, reason)。顺序即优先级，与 Rust 版一致。"""
    if ev.side_effect_class == "Provisioning" and ev.reused_marker:
        return "RejectToActor", "ProvisioningReuseAttempt"
    if not ev.deployment_executed:
        return "RejectToActor", "DeploymentNotExecuted"
    if REQUIRE_SMOKE and not ev.deployment_smoke_passed:
        return "RejectToActor", "SmokeFailed"
    if not ev.guard_passed:
        return "RejectToActor", "GuardNotPassed"
    if ev.version_drift:
        return "RejectToActor", "VersionDrift"
    if not ev.hazard_allowed:
        return "RejectToActor", "HazardForbidden"
    if ev.verifier_kind == "DeterministicRule":
        return "RecommendOnly", "OfflineVerifierCannotBypass"
    if ev.saved_tokens == 0:
        return "RejectToActor", "NoSavings"
    delta = ev.reuse_q_bp - ev.actor_q_bp
    if delta < 0:
        return "RejectToActor", "QualityRegression"
    if ev.verifier_conf_bp < MIN_CONF_BP:
        return "RejectToActor", "LowConfidence"
    budget = verification_budget(ev.saved_tokens)
    if ev.verification_spent > budget:
        return "RejectToActor", "VerificationOverBudget"
    return "VerifiedReuse", "OK"


def build_corpus() -> list[Evidence]:
    """合成轨迹：覆盖质量增减、部署真/假、冒烟、置信度、危险档、断网、版本漂移。"""
    base = Evidence.healthy()
    corpus: list[Evidence] = []
    for delta in (-200, -1, 0, 1, 250, 600):
        for saved in (0, 900, 1_800, 12_000, 100_000):
            for executed in (True, False):
                for smoke in (True, False):
                    corpus.append(
                        replace(
                            base,
                            reuse_q_bp=base.actor_q_bp + delta,
                            saved_tokens=saved,
                            verification_spent=min(400, verification_budget(saved)),
                            deployment_executed=executed,
                            deployment_smoke_passed=smoke,
                        )
                    )
    # 定向反例：高节省 + 质量下降（最容易被加权求和误放行）
    for saved in (50_000, 100_000, 500_000):
        corpus.append(replace(base, saved_tokens=saved, reuse_q_bp=base.actor_q_bp - 1,
                              verification_spent=min(400, verification_budget(saved))))
    # 部署类动作企图复用
    for delta in (0, 500):
        corpus.append(replace(base, side_effect_class="Provisioning", reused_marker=True,
                              reuse_q_bp=base.actor_q_bp + delta, saved_tokens=1_000_000,
                              verification_spent=400))
    # 断网降级 / 版本漂移 / 低置信 / 守卫未过 / 危险档 / 验证超预算
    corpus += [
        replace(base, verifier_kind="DeterministicRule"),
        replace(base, version_drift=True),
        replace(base, verifier_conf_bp=8_000),
        replace(base, guard_passed=False),
        replace(base, hazard_allowed=False),
        replace(base, verification_spent=541),
    ]
    # 命中口径三态分布（不改变判定）
    for i, kind in enumerate(("ExactHit", "SemanticHit", "CallbackBypass")):
        corpus.append(replace(base, hit_kind=kind, saved_tokens=1_800 + i))
    return corpus


def main() -> int:
    corpus = build_corpus()
    counts: dict[str, int] = {}
    verdicts: dict[str, int] = {}
    hits: dict[str, int] = {}
    saved_total = 0
    verif_total = 0
    delta_sum = 0
    rejected_high_saving_low_quality = 0

    t0 = time.perf_counter()
    for ev in corpus:
        verdict, reason = evaluate(ev)
        verdicts[verdict] = verdicts.get(verdict, 0) + 1
        counts[reason] = counts.get(reason, 0) + 1
        hits[ev.hit_kind] = hits.get(ev.hit_kind, 0) + 1
        if verdict == "VerifiedReuse":
            delta = ev.reuse_q_bp - ev.actor_q_bp
            budget = verification_budget(ev.saved_tokens)
            assert delta >= 0, "I2 violated"
            assert ev.deployment_executed and ev.deployment_smoke_passed, "I1 violated"
            assert ev.verification_spent <= budget, "I3 violated"
            assert ev.saved_tokens > 0
            saved_total += ev.saved_tokens
            verif_total += ev.verification_spent
            delta_sum += delta
        if reason == "QualityRegression" and ev.saved_tokens >= 50_000:
            rejected_high_saving_low_quality += 1
    elapsed_us = (time.perf_counter() - t0) * 1_000_000

    n = len(corpus)
    v = verdicts.get("VerifiedReuse", 0)
    print("=== Marguerite 质量守恒合成基准 ===")
    print(f"决策点总数            : {n}")
    print(f"命中口径(观测,不相加) : {hits}")
    print(f"判定结果              : {verdicts}")
    print(f"Verifier 拒绝原因分布 : {counts}")
    print(f"高节省但降质被拦下    : {rejected_high_saving_low_quality}  <-- 关键：未拿质量换 token")
    print(f"VerifiedReuse 的 ΔQ   : 合计 {delta_sum} bp / 均值 "
          f"{(delta_sum / v if v else 0):.1f} bp (必须 >= 0)")
    print(f"节省 token            : {saved_total}")
    print(f"验证再投资实耗        : {verif_total}")
    print(f"净节省                : {saved_total - verif_total} (必须 > 0)")
    print(f"判定总耗时            : {elapsed_us:.1f} us / {elapsed_us / n:.3f} us 每决策点")

    # 不变量断言：不达标即 exit 1，作为回归门禁
    assert rejected_high_saving_low_quality > 0, "必须存在被拦下的降质复用"
    assert v > 0, "必须存在合法复用，否则基准无意义"
    assert saved_total - verif_total > 0, "净节省必须为正"
    assert delta_sum >= 0, "整体质量不得下降"
    assert any(k == "ExactHit" for k in hits)
    print("=== PASS: I1 / I2 / I3 三条不变量在合成轨迹上全部成立 ===")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
