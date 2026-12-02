"""慢层：在线增量学习（成功经验 -> 小步 LoRA -> 可回滚新版本目录）。

互补学习系统的慢层：把反复出现的成功经验内化进权重。两条硬纪律
（设计稿明确要求，违反即退化）：

1. **强制混入回放样本**防灾难性遗忘——回放不足时拒绝更新，绝不静默全量新样本；
2. 每次更新产出**独立版本目录**，旧版本永不覆盖，支持一键回滚。
"""

from __future__ import annotations

import random
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional, Sequence

#: 单次在线更新的最小新样本数：低于该值不值得动权重。
MIN_NEW_SAMPLES: int = 8
#: 回放样本占每次更新 batch 的比例下限。
REPLAY_RATIO: float = 0.3
#: 质量阈值：只有达标经验才配内化（失败经验进不了权重）。
MIN_LESSON_QUALITY: float = 0.8


@dataclass(frozen=True)
class Lesson:
    """一条经验记录：prompt/response 与质量分（0~1）。"""

    prompt: str
    response: str
    quality: float
    task: str = "generic"


@dataclass(frozen=True)
class TrainJob:
    """一次可执行的训练任务描述（runner 可注入，测试无需 GPU）。"""

    new_samples: tuple[Lesson, ...]
    replay_samples: tuple[Lesson, ...]
    base_version: str
    output_version: str
    max_steps: int = 32
    learning_rate: float = 1e-4


@dataclass(frozen=True)
class OnlineUpdate:
    """一次在线学习的产物与审计信息。"""

    version: str
    new_count: int
    replay_count: int
    adapter_dir: Path
    rolled_back_from: Optional[str] = None


class ReplayBuffer:
    """回放缓冲：保留历史经验，供每次更新强制混入。"""

    def __init__(self, capacity: int = 512) -> None:
        self._capacity = capacity
        self._items: list[Lesson] = []

    def extend(self, lessons: Sequence[Lesson]) -> None:
        for lesson in lessons:
            self._items.append(lesson)
        if len(self._items) > self._capacity:
            self._items = self._items[-self._capacity:]

    def __len__(self) -> int:
        return len(self._items)

    def sample(self, n: int, seed: int = 0) -> tuple[Lesson, ...]:
        if n <= 0 or not self._items:
            return ()
        rng = random.Random(seed)
        pool = list(self._items)
        rng.shuffle(pool)
        return tuple(pool[:n])


class OnlineTrainer:
    """在线增量训练编排：筛选 -> 配回放 -> 出新版本 -> 可回滚。

    ``runner`` 可注入：真实环境接 QLoRA 训练脚本；测试传假 runner，
    不需要 GPU / torch。
    """

    def __init__(
        self,
        adapter_root: Path,
        runner: Callable[[TrainJob], Path],
        replay_ratio: float = REPLAY_RATIO,
        min_new_samples: int = MIN_NEW_SAMPLES,
        min_replay_samples: int = MIN_NEW_SAMPLES,
    ) -> None:
        self._adapter_root = adapter_root
        self._runner = runner
        self._replay_ratio = replay_ratio
        self._min_new = min_new_samples
        self._min_replay = min_replay_samples
        self._buffer = ReplayBuffer()
        self._pointer_file = adapter_root / "ACTIVE"

    # ------------------------------------------------------------------ 输入
    def observe(self, lessons: Sequence[Lesson]) -> None:
        """把经验写进回放缓冲（无论本次是否触发训练）。"""
        self._buffer.extend(lessons)

    @property
    def replay_size(self) -> int:
        return len(self._buffer)

    # ------------------------------------------------------------------ 学习
    def learn(self, lessons: Sequence[Lesson], seed: int = 0) -> Optional[OnlineUpdate]:
        """把达标新经验内化成新版本适配器；条件不足时返回 None（诚实不动权重）。"""
        successes = tuple(
            lesson for lesson in lessons if lesson.quality >= MIN_LESSON_QUALITY
        )
        if len(successes) < self._min_new:
            return None
        replay_n = max(
            self._min_replay, int(len(successes) * self._replay_ratio / (1 - self._replay_ratio))
        )
        replay = self._buffer.sample(replay_n, seed=seed)
        if len(replay) < self._min_replay:
            # 回放不足 -> 拒绝更新（防灾难性遗忘的硬闸门）。
            return None
        base = self.active_version()
        version = self._next_version()
        job = TrainJob(
            new_samples=successes,
            replay_samples=replay,
            base_version=base or "",
            output_version=version,
        )
        adapter_dir = self._runner(job)
        self.observe(successes)
        self._write_pointer(version)
        return OnlineUpdate(
            version=version,
            new_count=len(successes),
            replay_count=len(replay),
            adapter_dir=adapter_dir,
        )

    # ------------------------------------------------------------------ 版本
    def active_version(self) -> Optional[str]:
        if not self._pointer_file.exists():
            return None
        return self._pointer_file.read_text(encoding="utf-8").strip() or None

    def rollback(self, version: str) -> OnlineUpdate:
        target = self._adapter_root / version
        if not target.exists():
            raise FileNotFoundError(f"版本不存在，无法回滚：{version}")
        previous = self.active_version()
        self._write_pointer(version)
        return OnlineUpdate(
            version=version,
            new_count=0,
            replay_count=0,
            adapter_dir=target,
            rolled_back_from=previous,
        )

    # ------------------------------------------------------------------ 内部
    def _next_version(self) -> str:
        existing = [
            p.name for p in self._adapter_root.glob("v*") if p.is_dir()
        ]
        numbers = []
        for name in existing:
            digits = name[1:]
            if digits.isdigit():
                numbers.append(int(digits))
        return f"v{max(numbers, default=0) + 1}"

    def _write_pointer(self, version: str) -> None:
        self._adapter_root.mkdir(parents=True, exist_ok=True)
        self._pointer_file.write_text(version, encoding="utf-8")
