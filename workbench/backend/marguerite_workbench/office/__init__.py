"""Office 文档与表单生产线（PRD docs/prd/2026-11-17-office-docs-forms.md 的代码载体）。

三个子模块各承载一条 PRD 承诺：

- ``form_schema`` — F3/F4：字段定义单一真源；同一 schema 驱动校验（负例逐项拒绝
  并定位字段）、Web 表单 JSON、xlsx 导出（真实类型 + 数据验证，openpyxl 可用时）。
- ``docx_fill``   — F2：OOXML 结构级 {{field}} 模板填充（跨 run 合并后替换），
  填充后残留扫描必须为 0。
- ``deck_gate``   — F1/F8：大纲→页计划；deck_check 委托 ``scripts/ppt_deck.py``
  （pyengine ppt_quality 真量具）；依赖缺失降级为自带结构扫描并如实标注；
  打开验收门禁（实机打开 vs 结构校验 + 人工清单，绝不冒充实机）。

诚实边界（PRD §7）：实机打开验收需本机 Office/WPS；无则只做结构校验并标注
「结构校验，未实机打开」。UIA 自动填写（F5）复用 core/src/desktop_automation
的 Rust 面，本包不重复实现（见 PRD 附录），只提供字段映射 schema。
"""

from __future__ import annotations

from .deck_gate import OpenAcceptance, open_acceptance, outline_to_plan
from .docx_fill import DocxFillError, fill_template, residual_scan
from .form_schema import FieldDef, FormError, FormSchema, FormValidationError

__all__ = [
    "DocxFillError",
    "FieldDef",
    "FormError",
    "FormSchema",
    "FormValidationError",
    "OpenAcceptance",
    "fill_template",
    "open_acceptance",
    "outline_to_plan",
    "residual_scan",
]
