"""Marguerite Harness（任务层）：五段式流程、失败归因、覆盖边界表、压缩交接。

设计见 ``docs/design/harness-design-2026-11-30.md``。纯标准库。
"""

from .phases import (
    HUMAN_GATES,
    PHASE_LABELS,
    PHASE_REQUIRED_ARTIFACTS,
    PHASES,
    HarnessError,
    TaskRecord,
    load_ledger,
    save_ledger,
)
from .attribution import (
    ATTRIBUTION_LABELS,
    ATTRIBUTION_ROUTES,
    ATTRIBUTIONS,
    FailureRecord,
    open_failures,
    unattributed,
)
from .coverage import CoverageBoundaryTable
from .handover import HANDOVER_SECTIONS, Handover

__all__ = [
    "PHASES",
    "PHASE_LABELS",
    "PHASE_REQUIRED_ARTIFACTS",
    "HUMAN_GATES",
    "HarnessError",
    "TaskRecord",
    "load_ledger",
    "save_ledger",
    "ATTRIBUTIONS",
    "ATTRIBUTION_LABELS",
    "ATTRIBUTION_ROUTES",
    "FailureRecord",
    "open_failures",
    "unattributed",
    "CoverageBoundaryTable",
    "HANDOVER_SECTIONS",
    "Handover",
]
