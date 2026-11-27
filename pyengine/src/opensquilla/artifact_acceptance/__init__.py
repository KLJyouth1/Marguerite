"""产物验收与回炉（artifact acceptance loop）。

对外只有三个入口：

- [`run_acceptance`]：检查 → （可选）带着 findings 返工 → 复检，最多 3 轮；
- [`acceptance_cli`]：命令行入口，退出码 0/1/2 可直接进门禁；
- [`AcceptanceReport`]：结论结构，`not_checked` 与 `findings` 都带证据。

覆盖三类产物：HTML / PPTX / Markdown。检查全部是**可执行测量**，没有任何
「LLM 自评看起来没问题」的环节。
"""

from __future__ import annotations

from .report import (
    AcceptanceReport,
    CheckerResult,
    CheckRun,
    Finding,
    NotChecked,
    Refutation,
    RoundRecord,
)
from .rework import MAX_ROUNDS, ReworkFn, check_once, run_acceptance

__all__ = [
    "AcceptanceReport",
    "CheckRun",
    "CheckerResult",
    "Finding",
    "NotChecked",
    "Refutation",
    "RoundRecord",
    "ReworkFn",
    "MAX_ROUNDS",
    "run_acceptance",
    "check_once",
]
