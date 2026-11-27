"""产物验收报告的数据模型。

设计约束（来自仓库铁律）：
- `not_checked` 是**一等公民**，不是日志。任何没真跑过的检查都必须带原因出现在交付里，
  否则「检查通过」就等于把「没检查」洗成「通过」（跳过 ≠ 通过）。
- `Finding.fingerprint()` 必须跨轮稳定：回炉闭环靠它判断「上一轮的哪个问题这一轮真的修好了」，
  而不是靠比较文案或数量。
"""

from __future__ import annotations

import hashlib
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from typing import Any

from .tiers import ADVISORY_NOTE, TIER_HEURISTIC, heuristic_reason, tier_of

SEVERITY_ERROR = "error"
SEVERITY_WARNING = "warning"

STATUS_PASS = "pass"
STATUS_FAIL = "fail"
STATUS_SKIP = "skip"
STATUS_ERROR = "error"


def _bounded(value: Any, limit: int = 400) -> str:
    text = str(value)
    return text if len(text) <= limit else text[:limit] + "…"


@dataclass(frozen=True)
class Finding:
    """一条可定位、可复核的产物缺陷。

    `evidence` 必须是**机器可复核的测量值**（坐标 / 像素 / 字符数 / 文件路径），
    不允许写「看起来不太好」这类主观判断 —— 那会让验收退化为 LLM 自评。
    """

    code: str
    location: str
    message: str
    severity: str = SEVERITY_ERROR
    evidence: Mapping[str, Any] = field(default_factory=dict)
    remedy: str = ""

    def tier(self) -> str:
        """档位由 checkId 决定：确定性项阻断，启发式项只告警。"""
        return tier_of(self.code)

    def is_blocking(self) -> bool:
        return self.tier() != TIER_HEURISTIC

    def fingerprint(self) -> str:
        """跨轮稳定指纹：同一位置同一类缺陷在两轮里必须算同一个问题。"""
        basis = f"{self.code}|{self.location}"
        return hashlib.sha1(basis.encode("utf-8")).hexdigest()[:16]

    def to_dict(self) -> dict[str, Any]:
        heuristic = self.tier() == TIER_HEURISTIC
        payload = {
            "code": self.code,
            "location": self.location,
            "message": self.message,
            "severity": self.severity,
            "tier": self.tier(),
            "blocking": self.is_blocking(),
            "evidence": dict(self.evidence),
            "remedy": self.remedy,
            "fingerprint": self.fingerprint(),
        }
        if heuristic:
            # 报告里必须写死「不阻断」，否则看不出来为什么 PASS 还带问题。
            payload["note"] = ADVISORY_NOTE
            payload["heuristicReason"] = heuristic_reason(self.code)
        return payload


@dataclass
class CheckRun:
    """单个检查项的真实执行记录。`status` 只允许 pass/fail/skip/error 四态。"""

    check_id: str
    status: str
    detail: str = ""
    duration_ms: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "checkId": self.check_id,
            "status": self.status,
            "detail": self.detail,
            "durationMs": self.duration_ms,
            "tier": tier_of(self.check_id),
        }


@dataclass
class NotChecked:
    """没覆盖到的检查项 + 为什么。必须原样进交付，不许藏。"""

    check_id: str
    reason: str

    def to_dict(self) -> dict[str, Any]:
        return {"checkId": self.check_id, "reason": self.reason}


@dataclass
class CheckerResult:
    """一次检查器运行的原始产出。"""

    checks: list[CheckRun] = field(default_factory=list)
    findings: list[Finding] = field(default_factory=list)
    not_checked: list[NotChecked] = field(default_factory=list)
    meta: dict[str, Any] = field(default_factory=dict)

    def merge(self, other: CheckerResult) -> None:
        self.checks.extend(other.checks)
        self.findings.extend(other.findings)
        self.not_checked.extend(other.not_checked)
        self.meta.update(other.meta)


@dataclass
class RoundRecord:
    """一轮回炉的账本：上一轮为什么没过、这一轮改了什么、修好了几个。"""

    round: int
    triggered_by: list[Finding] = field(default_factory=list)
    changes: str = ""
    findings_before: int = 0
    findings_after: int = 0
    resolved: list[str] = field(default_factory=list)
    persisted: list[str] = field(default_factory=list)
    introduced: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "round": self.round,
            "triggeredBy": [f.to_dict() for f in self.triggered_by],
            "changes": self.changes,
            "findingsBefore": self.findings_before,
            "findingsAfter": self.findings_after,
            "resolved": len(self.resolved),
            "persisted": len(self.persisted),
            "introduced": len(self.introduced),
            "resolvedFingerprints": list(self.resolved),
            "persistedFingerprints": list(self.persisted),
            "introducedFingerprints": list(self.introduced),
        }


@dataclass
class Refutation:
    """对抗式双评审里「驳回」的一条：必须带反证据，否则驳回无效。"""

    finding: Finding
    counter_evidence: Mapping[str, Any]
    reviewer: str

    def to_dict(self) -> dict[str, Any]:
        return {
            "fingerprint": self.finding.fingerprint(),
            "code": self.finding.code,
            "location": self.finding.location,
            "counterEvidence": dict(self.counter_evidence),
            "reviewer": self.reviewer,
        }


@dataclass
class AcceptanceReport:
    kind: str
    path: str
    passed: bool = False
    checks: list[CheckRun] = field(default_factory=list)
    findings: list[Finding] = field(default_factory=list)
    not_checked: list[NotChecked] = field(default_factory=list)
    rounds: list[RoundRecord] = field(default_factory=list)
    refuted: list[Refutation] = field(default_factory=list)
    meta: dict[str, Any] = field(default_factory=dict)

    # ---- 计数口径（UI 与 CLI 共用，避免两处各算一套）----

    def checked_count(self) -> int:
        return sum(1 for c in self.checks if c.status in (STATUS_PASS, STATUS_FAIL))

    def not_checked_count(self) -> int:
        # 同一 checkId 只算一次；skip/error 的 check 也计入未覆盖。
        seen: set[str] = {n.check_id for n in self.not_checked}
        for check in self.checks:
            if check.status in (STATUS_SKIP, STATUS_ERROR):
                seen.add(check.check_id)
        return len(seen)

    def error_count(self) -> int:
        return sum(1 for f in self.findings if f.severity == SEVERITY_ERROR)

    def blocking_findings(self) -> list[Finding]:
        """确定性档：不通过即阻断。"""
        return [f for f in self.findings if f.is_blocking()]

    def advisory_findings(self) -> list[Finding]:
        """启发式档：只告警，不改变 passed。"""
        return [f for f in self.findings if not f.is_blocking()]

    def summary_line(self) -> str:
        """用户能感知到的一句话：检查了 N 项，M 项未覆盖，K 个问题。

        带启发式告警时补一句「其中 W 项不阻断」，否则 PASS + 有问题会被读成自相矛盾。
        """
        line = (
            f"检查了 {self.checked_count()} 项，"
            f"{self.not_checked_count()} 项未覆盖，"
            f"{len(self.findings)} 个问题"
        )
        advisory = len(self.advisory_findings())
        if advisory:
            line += f"（其中 {advisory} 项为启发式，不阻断）"
        return line

    def round_line(self) -> str:
        """回炉摘要：「第 2 轮，上轮 3 个问题已修 3 个」。"""
        if not self.rounds:
            return ""
        last = self.rounds[-1]
        return (
            f"第 {last.round} 轮，上轮 {len(last.triggered_by)} 个问题"
            f"已修 {len(last.resolved)} 个"
            + (f"，仍有 {len(last.persisted)} 个未修" if last.persisted else "")
            + (f"，新引入 {len(last.introduced)} 个" if last.introduced else "")
        )

    def findings_by_code(self) -> dict[str, int]:
        out: dict[str, int] = {}
        for finding in self.findings:
            out[finding.code] = out.get(finding.code, 0) + 1
        return out

    def to_dict(self) -> dict[str, Any]:
        blocking = self.blocking_findings()
        advisory = self.advisory_findings()
        return {
            "kind": self.kind,
            "path": self.path,
            "passed": self.passed,
            "summary": self.summary_line(),
            "roundSummary": self.round_line(),
            "counts": {
                "checked": self.checked_count(),
                "notChecked": self.not_checked_count(),
                "findings": len(self.findings),
                "blocking": len(blocking),
                "advisory": len(advisory),
                "errors": self.error_count(),
            },
            "advisoryCodes": sorted({f.code for f in advisory}),
            "checked": [c.to_dict() for c in self.checks if c.status in (STATUS_PASS, STATUS_FAIL)],
            "notChecked": [n.to_dict() for n in self.not_checked],
            "findings": [f.to_dict() for f in self.findings],
            "findingsByCode": self.findings_by_code(),
            "rounds": [r.to_dict() for r in self.rounds],
            "refuted": [r.to_dict() for r in self.refuted],
            "meta": dict(self.meta),
        }


def fingerprints(findings: Iterable[Finding]) -> set[str]:
    return {finding.fingerprint() for finding in findings}


def summarize_findings(findings: Iterable[Finding], limit: int = 6) -> str:
    """把 findings 变成返工输入的人可读摘要（保留每条的位置与关键测量值）。"""
    items = list(findings)
    lines: list[str] = []
    for finding in items[:limit]:
        evidence = ", ".join(
            f"{k}={_bounded(v, 80)}" for k, v in list(finding.evidence.items())[:4]
        )
        lines.append(
            f"- [{finding.code}] {finding.location}: {finding.message}"
            + (f" ({evidence})" if evidence else "")
        )
    if len(items) > limit:
        lines.append(f"- … 另有 {len(items) - limit} 条")
    return "\n".join(lines)
