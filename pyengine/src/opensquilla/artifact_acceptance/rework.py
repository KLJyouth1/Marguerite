"""回炉闭环：findings 直接变成返工输入，返工后必须用同一套检查复检。

与市面工具的差别很具体：
- lint / 截图对比 / 视觉回归 **只出报告**，改没改好、是不是又改坏了，它们不管；
- 这里每一轮都留存「上一轮为什么没过」和「这一轮改了什么」，并用指纹差集
  算出「修好几个 / 仍然坏几个 / 新引入几个」。第二轮证明不了收敛，就等于没闭环。
"""

from __future__ import annotations

import time
from collections.abc import Callable
from pathlib import Path

from .checkers import CHECKERS, detect_kind
from .dual_review import ReviewResult, dual_review
from .report import (
    AcceptanceReport,
    CheckerResult,
    Finding,
    RoundRecord,
    fingerprints,
)
from .tiers import TIER_DETERMINISTIC, tier_of

ReworkFn = Callable[[Path, "AcceptanceReport", int], str]
"""返工回调：拿到路径 + 当前报告 + 轮次，返回「这一轮改了什么」的描述。"""

MAX_ROUNDS = 3


def check_once(
    path: Path,
    kind: str,
    *,
    evidence_dir: Path | None = None,
    allow_network: bool = False,
    review: bool = True,
) -> tuple[CheckerResult, ReviewResult]:
    checker = CHECKERS[kind]
    result = checker(path, evidence_dir=evidence_dir, allow_network=allow_network)
    if not review:
        return result, ReviewResult(confirmed=list(result.findings))
    review_result = dual_review(kind, result.findings, root=Path(path).parent)
    return result, review_result


def _snapshot(
    kind: str, path: Path, result: CheckerResult, blocking: list[Finding]
) -> AcceptanceReport:
    return AcceptanceReport(
        kind=kind,
        path=str(path),
        passed=False,
        checks=list(result.checks),
        findings=list(blocking),
        not_checked=list(result.not_checked),
        meta=dict(result.meta),
    )


def run_acceptance(
    path: str | Path,
    *,
    kind: str | None = None,
    rework: ReworkFn | None = None,
    max_rounds: int = MAX_ROUNDS,
    evidence_dir: str | Path | None = None,
    allow_network: bool = False,
    review: bool = True,
) -> AcceptanceReport:
    """跑验收回路。`rework` 为空时只检查一次（等价于报告模式）。"""
    target = Path(path)
    resolved_kind = kind or detect_kind(target)
    if resolved_kind not in CHECKERS:
        raise ValueError(f"未知产物类型：{resolved_kind}")
    evidence = Path(evidence_dir) if evidence_dir else None
    rounds_allowed = max(1, int(max_rounds))

    started = time.monotonic()
    rounds: list[RoundRecord] = []
    prev_blocking: list[Finding] | None = None
    pending_changes = ""
    round_no = 1
    final_result: CheckerResult | None = None
    final_review: ReviewResult | None = None
    final_blocking: list[Finding] = []
    final_advisory: list[Finding] = []

    while True:
        result, review_result = check_once(
            target,
            resolved_kind,
            evidence_dir=evidence,
            allow_network=allow_network,
            review=review,
        )
        final_result, final_review = result, review_result
        # 分档：确定性档才阻断并驱动回炉；启发式档（估算/阈值/语义猜测）只告警。
        # 依据是真实存量校准 —— 详见 tiers.py 与交付报告里的误杀率数据。
        blocking = [
            f for f in review_result.blocking if tier_of(f.code) == TIER_DETERMINISTIC
        ]
        advisory = [
            f for f in review_result.blocking if tier_of(f.code) != TIER_DETERMINISTIC
        ]

        if prev_blocking is not None:
            previous_fp = fingerprints(prev_blocking)
            current_fp = fingerprints(blocking)
            rounds.append(
                RoundRecord(
                    round=round_no,
                    triggered_by=list(prev_blocking),
                    changes=pending_changes,
                    findings_before=len(prev_blocking),
                    findings_after=len(blocking),
                    resolved=sorted(previous_fp - current_fp),
                    persisted=sorted(previous_fp & current_fp),
                    introduced=sorted(current_fp - previous_fp),
                )
            )

        if not blocking:
            final_blocking = []
            final_advisory = advisory
            break

        if rework is None or round_no >= rounds_allowed:
            final_blocking = blocking
            final_advisory = advisory
            break

        pending_changes = (
            rework(target, _snapshot(resolved_kind, target, result, blocking), round_no) or ""
        )
        prev_blocking = blocking
        round_no += 1

    assert final_result is not None and final_review is not None
    report = AcceptanceReport(
        kind=resolved_kind,
        path=str(target),
        # passed 只看确定性档：启发式档进 findings，但绝不改变这一位。
        passed=not final_blocking,
        checks=list(final_result.checks),
        findings=list(final_blocking) + list(final_advisory),
        not_checked=list(final_result.not_checked),
        rounds=rounds,
        refuted=list(final_review.refuted),
        meta={
            **final_result.meta,
            "roundsRun": round_no,
            "elapsedMs": int((time.monotonic() - started) * 1000),
            "reviewMode": "dual" if review else "single",
            "reviewConfirmed": len(final_review.confirmed),
            "reviewRefuted": len(final_review.refuted),
            "reviewUnresolved": len(final_review.unresolved),
            "blockingFindings": len(final_blocking),
            "advisoryFindings": len(final_advisory),
        },
    )
    # 跳过 ≠ 通过：一项都没真跑（例如没有浏览器）绝不允许被当成 PASS。
    if report.passed and report.checked_count() == 0:
        report.passed = False
        report.meta["degraded"] = True
        report.meta["degradedReason"] = (
            "没有任何检查项真实执行（多为环境缺依赖），按仓库铁律不得视为通过"
        )
    return report


__all__ = ["run_acceptance", "check_once", "ReworkFn", "MAX_ROUNDS"]
