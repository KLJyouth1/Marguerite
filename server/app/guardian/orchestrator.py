"""监督者核心（设计稿 §2、§7、§8）。

监督者只做拆分、派发、汇总、再派发，不直接做领域执行。
职责：分析任务、制定策略、拆分子任务、派发、汇总、再派发；
“结论对证据”核查；审批路由；失败隔离与升级；收据管理。

任务单四要素（缺一不可，缺一要素不得派发）：
① 目标 ② 输出格式 ③ 工具与来源 ④ 边界。
最终汇报必须含“结论 + 关键证据 + 置信 / 完整度自述”，缺证据视为未完成。

缩放规则（写进提示词，用规则代替临场判断）：
简单事实核查 1 个子智能体、工具调用上限 3 次；直接对比 2 个以内；
例行巡检每领域 1 个；复杂调查先报监督者。
硬预算：步数 / 积分 / 超时三选二以上，运行时强制停。
同一工件一次只派一个子智能体（锁机制）：后派发的任务单须等前一个
交回后再派；监督者是唯一的写协调人。
分级决策三条路（问 / 做 / 停）+ 升级三硬触发。
任务收据：每件工作先写收据再结束，重启后凭收据续做。
"""

from __future__ import annotations

import threading
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Optional


# -- 任务单 ----------------------------------------------------------------

@dataclass(frozen=True)
class TaskSheet:
    """任务单（分派契约，四要素缺一不可）。"""

    id: str
    goal: str  # ① 目标：要达成什么、可判定的完成标准
    output_format: str  # ② 输出格式：交回什么结构、含哪些字段
    tools_and_sources: str  # ③ 工具与来源：可用哪些、不得碰哪些
    boundary: str  # ④ 边界：谁不负责什么、做到哪一步停、何时升级
    assignee: str  # 派给哪个子智能体
    artifact: Optional[str] = None  # 涉及的工件（用于“同一工件一次只派一个”）
    budget: Optional["HardBudget"] = None


def validate_task_sheet(sheet: TaskSheet) -> list[str]:
    """任务单四要素校验：缺一要素不得派发。返回缺失要素名列表。"""
    missing: list[str] = []
    if not sheet.goal.strip():
        missing.append("goal（目标）")
    if not sheet.output_format.strip():
        missing.append("output_format（输出格式）")
    if not sheet.tools_and_sources.strip():
        missing.append("tools_and_sources（工具与来源）")
    if not sheet.boundary.strip():
        missing.append("boundary（边界）")
    if not sheet.assignee.strip():
        missing.append("assignee（派给谁）")
    return missing


@dataclass(frozen=True)
class HardBudget:
    """硬预算（步数 / 积分 / 超时三选二以上），由运行时强制停。"""

    max_steps: Optional[int] = None
    max_credits: Optional[int] = None  # 积分预算（兑换层单位，见计费模型）
    timeout_s: Optional[float] = None

    def __post_init__(self) -> None:
        set_count = sum(v is not None for v in
                        (self.max_steps, self.max_credits, self.timeout_s))
        if set_count < 2:
            raise ValueError("硬预算须三选二以上（步数 / 积分 / 超时）")


@dataclass(frozen=True)
class TaskResult:
    """子智能体的最终汇报：结论 + 关键证据 + 置信 / 完整度自述。"""

    task_sheet_id: str
    conclusion: str
    evidence: list[str]
    confidence_statement: str  # 置信 / 完整度自述
    unfinished: list[str] = field(default_factory=list)

    def is_complete(self) -> bool:
        """缺证据视为未完成。"""
        return bool(self.conclusion.strip()) and bool(self.evidence)


# -- 缩放规则 ---------------------------------------------------------------

class TaskComplexity(str, Enum):
    SIMPLE_FACT = "simple_fact"      # 简单事实核查
    DIRECT_COMPARE = "direct_compare"  # 直接对比
    ROUTINE_PATROL = "routine_patrol"  # 例行巡检
    COMPLEX_INVESTIGATION = "complex_investigation"  # 复杂调查
    EXPLORATION = "exploration"      # 探索任务


SCALING_RULES: dict[str, dict] = {
    # 任务复杂度 → 投入上限（设计稿 §2.2；调用次数阈值须上线后按 20 条
    # 真实任务样本实测标定，不可照抄研究场景的数字）。
    TaskComplexity.SIMPLE_FACT: {"max_agents": 1, "max_tool_calls": 3},
    TaskComplexity.DIRECT_COMPARE: {"max_agents": 2, "max_tool_calls": 10},
    TaskComplexity.ROUTINE_PATROL: {"max_agents": 1, "max_tool_calls": 10},
    TaskComplexity.COMPLEX_INVESTIGATION: {"max_agents": 3, "max_tool_calls": 20,
                                           "requires_supervisor_approval": True},
    TaskComplexity.EXPLORATION: {"max_agents": 2, "max_tool_calls": 20,
                                 "mode": "react"},
}


# -- 分级决策 ---------------------------------------------------------------

class Decision(str, Enum):
    ASK = "ask"    # 问：缺关键信息或缺权限，且答案会改变决策
    DO = "do"      # 做：任务明确、在授权范围内、错了的后果可承受
    STOP = "stop"  # 停：无法负责任地继续，停下交人


# 升级三硬触发（设计稿 §7.2）：用户明确要求找人；政策无规定或有歧义；
# 无实质进展。模型自报置信度与用户情绪不可作为升级依据。
ESCALATION_TRIGGERS = (
    "user_requested_human",
    "policy_missing_or_ambiguous",
    "no_substantive_progress",
)


def graded_decision(*, missing_info: bool, in_scope: bool,
                    can_continue: bool) -> Decision:
    """分级决策三条路（纯函数）。"""
    if not can_continue:
        return Decision.STOP
    if missing_info or not in_scope:
        return Decision.ASK
    return Decision.DO


# -- 工件锁：同一工件一次只派一个子智能体 ----------------------------------

class ArtifactLock:
    """写协调锁：监督者是唯一的写协调人。"""

    def __init__(self) -> None:
        self._held: dict[str, str] = {}  # 工件 → 任务单 id
        self._guard = threading.Lock()

    def acquire(self, artifact: str, task_sheet_id: str) -> bool:
        """取锁：已被占则返回 False（后派发的任务单须等前一个交回后再派）。"""
        with self._guard:
            if artifact in self._held:
                return False
            self._held[artifact] = task_sheet_id
            return True

    def release(self, artifact: str, task_sheet_id: str) -> None:
        with self._guard:
            if self._held.get(artifact) == task_sheet_id:
                del self._held[artifact]

    def holder(self, artifact: str) -> Optional[str]:
        return self._held.get(artifact)


# -- 任务收据 ---------------------------------------------------------------

@dataclass(frozen=True)
class Receipt:
    """任务收据：每件工作先写收据再结束（做了什么、结果、证据、积分花费）。
    API 出错也不丢活，重启后凭收据续做；没有收据的工作视为未完成。"""

    id: str
    task_sheet_id: str
    run_id: str
    what_was_done: str
    result: str
    evidence: list[str]
    credits_spent: int
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())


# -- 监督者 -----------------------------------------------------------------

class Supervisor:
    """监督者（大管家主智能体）：拆分 → 派发 → 汇总 → 核查 → 升级 / 归档。"""

    def __init__(self, *, lock: Optional[ArtifactLock] = None) -> None:
        self.lock = lock or ArtifactLock()
        self.receipts: dict[str, Receipt] = {}

    def create_task_sheet(self, *, goal: str, output_format: str,
                          tools_and_sources: str, boundary: str,
                          assignee: str, artifact: Optional[str] = None,
                          budget: Optional[HardBudget] = None) -> TaskSheet:
        sheet = TaskSheet(id=f"ts-{uuid.uuid4().hex[:12]}", goal=goal,
                          output_format=output_format,
                          tools_and_sources=tools_and_sources,
                          boundary=boundary, assignee=assignee,
                          artifact=artifact, budget=budget)
        missing = validate_task_sheet(sheet)
        if missing:
            raise ValueError(f"任务单缺要素，不得派发：{', '.join(missing)}")
        return sheet

    def dispatch(self, sheet: TaskSheet) -> bool:
        """派发：涉工件时先取锁；取不到锁返回 False（等前一个交回后再派）。"""
        if sheet.artifact:
            return self.lock.acquire(sheet.artifact, sheet.id)
        return True

    def verify_against_evidence(self, result: TaskResult) -> tuple[bool, str]:
        """“结论对证据”核查：每条结论对回来源；缺证据视为未完成。"""
        if not result.is_complete():
            return False, "缺证据，视为未完成：须补证据或标“未完成”并升级"
        return True, "核查通过"

    def summarize(self, results: list[TaskResult]) -> dict:
        """汇总：单领域失败不拖垮全局，缺失项标“未完成”并升级，不静默补数。"""
        done = [r for r in results if r.is_complete()]
        missing = [r.task_sheet_id for r in results if not r.is_complete()]
        return {
            "completed": len(done),
            "missing": missing,  # 缺失项标“未完成”，指挥台总览上显示为失败
            "conclusions": [r.conclusion for r in done],
            "unfinished": [u for r in results for u in r.unfinished],
        }

    def write_receipt(self, receipt: Receipt) -> None:
        self.receipts[receipt.id] = receipt

    def resume_from_receipts(self) -> list[str]:
        """重启后凭收据续做：返回已有收据的任务单 id。"""
        return [r.task_sheet_id for r in self.receipts.values()]
