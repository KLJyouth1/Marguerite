"""Marguerite Harness — 任务层（Goal 层）五段式流程。

设计见 ``docs/design/harness-design-2026-11-30.md`` §2/§5/§6。

Harness = 模型之外负责执行的那一层。本模块只做**任务推进的记账与
关口校验**，不调模型、不执行代码、不跑测试：

- 五段式 Open → Design → Build → Verify → Archive，每段产出登记入库，
  每段设人工关，退出条件不满足不得进入下一段；
- 失败先归因（见 ``attribution.py``）再决定回传到哪；
- 每个需求配一张覆盖边界表（见 ``coverage.py``），否则不算交付完成；
- 压缩时交接工作状态而不是摘要（见 ``handover.py``）。

诚实边界：Qoder 自报的数字（-41% 等）一律不引用；本模块不承诺任何
效果数字，只记录 Marguerite 自己的任务集实测结果。

纯标准库，无网络、无模型调用，可直接 pytest。
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path

PHASES = ("open", "design", "build", "verify", "archive")

PHASE_LABELS = {
    "open": "开启",
    "design": "设计",
    "build": "实现",
    "verify": "验证",
    "archive": "归档",
}

# 每段的必备产出物（设计稿 §2 的“产出物”列）。缺一项不得过关。
PHASE_REQUIRED_ARTIFACTS = {
    "open": ("requirement.md",),
    "design": ("proposal.md", "design.md", "tasks.md"),
    "build": ("code", "mr-link"),
    "verify": ("test-report", "attribution-report"),
    "archive": ("tech-doc", "lessons"),
}

# 人工关口（设计稿 §7）：只在四个点上问人，其余时间 Agent 自己跑。
HUMAN_GATES = (
    "open-confirmed",      # Open 结束：范围与验收标准已确认
    "design-confirmed",    # Design 结束：架构与技术选型已确认
    "build-reviewed",      # Build 的 MR 已审阅
    "verify-attributed",   # Verify 的归因判断已确认
)


class HarnessError(ValueError):
    """流程违规（缺产出、缺人工确认、非法跳转）时抛出的错误。"""


@dataclass
class TaskRecord:
    """一个任务的五段式推进记录。只记事实，不推断状态。"""

    task_id: str
    title: str
    phase: str = "open"
    artifacts: dict[str, list[str]] = field(default_factory=dict)
    gates: dict[str, bool] = field(default_factory=dict)
    open_questions: list[str] = field(default_factory=list)
    history: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        if self.phase not in PHASES:
            raise HarnessError(f"unknown phase: {self.phase!r}")

    def register_artifact(self, phase: str, name: str) -> None:
        """登记一段产出物。只登记，不校验存在性（存在性由宿主核对）。"""
        if phase not in PHASES:
            raise HarnessError(f"unknown phase: {phase!r}")
        self.artifacts.setdefault(phase, [])
        if name not in self.artifacts[phase]:
            self.artifacts[phase].append(name)
        self.history.append(f"artifact:{phase}:{name}")

    def confirm_gate(self, gate: str) -> None:
        """人工确认一个关口。只能由人确认，代码不得代确认。"""
        if gate not in HUMAN_GATES:
            raise HarnessError(f"unknown gate: {gate!r}")
        self.gates[gate] = True
        self.history.append(f"gate:{gate}")

    def add_open_question(self, question: str) -> None:
        """业务含义不清列为待决问题交给人，不猜（设计稿 §2 流程规则）。"""
        if question and question not in self.open_questions:
            self.open_questions.append(question)
            self.history.append(f"open-question:{question}")

    def missing_artifacts(self, phase: str) -> list[str]:
        """该段缺哪些必备产出物。"""
        have = set(self.artifacts.get(phase, []))
        return [a for a in PHASE_REQUIRED_ARTIFACTS[phase] if a not in have]

    def gate_for_phase(self, phase: str) -> str | None:
        """该段结束时要过的人工关（archive 无关口，只查产出）。"""
        return {
            "open": "open-confirmed",
            "design": "design-confirmed",
            "build": "build-reviewed",
            "verify": "verify-attributed",
        }.get(phase)

    def can_advance(self) -> tuple[bool, str | None]:
        """能否进入下一段。返回 (能否, 原因)。"""
        if self.phase == "archive":
            return False, "already archived"
        missing = self.missing_artifacts(self.phase)
        if missing:
            return False, f"missing artifacts: {', '.join(missing)}"
        gate = self.gate_for_phase(self.phase)
        if gate and not self.gates.get(gate, False):
            return False, f"human gate not confirmed: {gate}"
        if self.open_questions:
            return False, f"open questions unresolved: {len(self.open_questions)}"
        return True, None

    def advance(self) -> str:
        """进入下一段。条件不满足抛 HarnessError，不静默跳段。"""
        ok, reason = self.can_advance()
        if not ok:
            raise HarnessError(f"cannot advance from {self.phase}: {reason}")
        idx = PHASES.index(self.phase)
        self.phase = PHASES[idx + 1]
        self.history.append(f"advance:{self.phase}")
        return self.phase

    def to_dict(self) -> dict:
        return {
            "task_id": self.task_id,
            "title": self.title,
            "phase": self.phase,
            "artifacts": self.artifacts,
            "gates": self.gates,
            "open_questions": self.open_questions,
            "history": self.history,
        }

    @classmethod
    def from_dict(cls, data: dict) -> "TaskRecord":
        rec = cls(task_id=data["task_id"], title=data["title"], phase=data.get("phase", "open"))
        rec.artifacts = dict(data.get("artifacts", {}))
        rec.gates = dict(data.get("gates", {}))
        rec.open_questions = list(data.get("open_questions", []))
        rec.history = list(data.get("history", []))
        return rec


def save_ledger(records: list[TaskRecord], path: str | Path) -> Path:
    """把任务台账写盘（只追加式全量快照；调用方负责先读后写）。"""
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        json.dumps([r.to_dict() for r in records], ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return target


def load_ledger(path: str | Path) -> list[TaskRecord]:
    """读任务台账。文件不存在返回空台账；损坏时抛错，不静默吞掉。"""
    target = Path(path)
    if not target.exists():
        return []
    data = json.loads(target.read_text(encoding="utf-8"))
    if not isinstance(data, list):
        raise HarnessError(f"ledger is not a list: {path}")
    return [TaskRecord.from_dict(item) for item in data]
