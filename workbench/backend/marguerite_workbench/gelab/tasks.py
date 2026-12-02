"""GELab-Zero 任务提交骨架（Workbench 后端）。

流程只有四步：收任务 → 校验 → 记入内存队列占位 → 诚实返回状态。
绝不假装已执行：

- 未配置 / 服务未就绪 → 返回 ``not_connected``，并写清缺什么。
- 已配置但无 ADB 设备 → 返回 ``not_connected``（没有被控手机，任务无处可去）。
- 其余 → 返回 ``queued`` 占位：任务只进了本进程内存队列，**没有**被执行，
  因为执行器（推理调用 + ADB 操作）尚未实现；队列不持久化，进程重启即丢，
  这是故意的——持久化一个“看起来已执行”的任务比丢任务更误导人。

任务单校验（与大管家 orchestrator.TaskSheet 同一思路：先校验再收）：
- instruction 必填、纯文本、≤ 2000 字符；
- device_id 可选；给了就必须在已探测到的设备列表里（没探测到设备时不接受）。
- 不接受任何“自动确认/自动授权”类字段：手机上的每一步操作将来都须
  用户在手机上亲自确认（USB 调试授权、屏幕操作授权），本骨架不设旁路。

状态机：draft → queued → （将来）running → done / failed / cancelled。
本次骨架只走到 queued；running 及之后的状态不存在，任何人声称任务
“已执行/已完成”都是假的——前端据此只显示“已排队（未执行）”。
"""

from __future__ import annotations

import itertools
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Optional

from .config import GelabConfig
from .service import GelabOverall, GelabStatus

MAX_INSTRUCTION_CHARS = 2000


class TaskState(str, Enum):
    DRAFT = "draft"
    QUEUED = "queued"          # 只进内存队列，未执行（骨架终点）
    RUNNING = "running"        # 尚未实现：执行器不存在
    DONE = "done"              # 尚未实现
    FAILED = "failed"          # 尚未实现
    CANCELLED = "cancelled"


@dataclass
class TaskSubmission:
    """一次提交的诚实回执。``status`` 只有两种可能：not_connected / queued。"""

    id: str
    status: str  # "not_connected" | "queued"
    state: TaskState
    instruction: str
    device_id: Optional[str] = None
    detail: str = ""
    created_at: str = ""


@dataclass
class QueuedTask:
    id: str
    instruction: str
    device_id: Optional[str]
    created_at: str
    state: TaskState = TaskState.QUEUED


def validate_instruction(instruction: str) -> list[str]:
    """任务单校验：返回问题清单，空 = 通过。"""
    problems: list[str] = []
    if not instruction or not instruction.strip():
        problems.append("任务描述为空")
    elif len(instruction.strip()) > MAX_INSTRUCTION_CHARS:
        problems.append(f"任务描述超过 {MAX_INSTRUCTION_CHARS} 字符")
    return problems


class TaskQueue:
    """内存任务队列（占位）。不持久化、不执行、只记“收到了什么”。"""

    def __init__(self) -> None:
        self._tasks: dict[str, QueuedTask] = {}
        self._counter = itertools.count(1)

    def submit(self, *, instruction: str, config: GelabConfig,
               status: GelabStatus,
               device_id: Optional[str] = None) -> TaskSubmission:
        """收任务 → 校验 → 诚实返回。绝不调用推理、绝不碰 ADB。"""
        now = datetime.now(timezone.utc).isoformat()
        problems = validate_instruction(instruction)
        if problems:
            raise ValueError("任务单校验不通过：" + "；".join(problems))
        if status.overall != GelabOverall.READY:
            return TaskSubmission(
                id="", status="not_connected", state=TaskState.DRAFT,
                instruction=instruction.strip(), device_id=device_id,
                detail=f"任务未提交：GELab-Zero 未就绪（{status.detail}）",
                created_at=now)
        if not status.devices:
            return TaskSubmission(
                id="", status="not_connected", state=TaskState.DRAFT,
                instruction=instruction.strip(), device_id=device_id,
                detail="任务未提交：未发现 ADB 设备；请确认手机已连 USB、"
                       "已开 USB 调试并在手机上点“允许 USB 调试”",
                created_at=now)
        if device_id is not None and device_id not in status.devices:
            raise ValueError(f"未知设备：{device_id}（已发现设备："
                             f"{', '.join(status.devices)}）")
        task_id = f"gelab-{next(self._counter):04d}"
        self._tasks[task_id] = QueuedTask(
            id=task_id, instruction=instruction.strip(),
            device_id=device_id or status.devices[0], created_at=now)
        return TaskSubmission(
            id=task_id, status="queued", state=TaskState.QUEUED,
            instruction=instruction.strip(),
            device_id=device_id or status.devices[0],
            detail="任务已排队（占位，未执行）：执行器尚未实现，"
                   "本次提交只证明任务单合法、服务就绪、设备在位；"
                   "手机上不会发生任何操作",
            created_at=now)

    def list(self) -> list[QueuedTask]:
        return list(self._tasks.values())

    def get(self, task_id: str) -> Optional[QueuedTask]:
        return self._tasks.get(task_id)
