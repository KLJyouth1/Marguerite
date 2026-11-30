"""脚本批处理（工具层）：见 ``docs/design/script-batch-design-2026-11-30.md``。纯标准库。"""

from .runner import BatchReport, BatchRunner, BatchStep, StepResult

__all__ = ["BatchReport", "BatchRunner", "BatchStep", "StepResult"]
