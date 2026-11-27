"""Office 文档块模型生成器（docx / xlsx / pptx）。

设计原则（2026-11-15）：

* **产出真文件**：直接写 OOXML 容器，不产出「HTML 改名」；生成结果必须能被
  Word/Excel/PowerPoint 或 WPS 打开。
* **一套块模型三种出口**：段落/标题/列表/表格/图片/图表/提示块是同一份抽象，
  docx、pptx 各自把它落到自己的版式上；xlsx 走表（sheet）模型。
* **令牌驱动**：颜色、字阶、间距、圆角都来自 :mod:`opensquilla.office.tokens`，
  同一模板生成的文档风格一致；换模板只换令牌，不改生成器。
* **不静默**：缺字体、图片路径不存在、列数超限都抛 :class:`OfficeRenderError`，
  带错误码、块序号与修复建议。

公开入口：
    - :func:`opensquilla.office.renderer.render` 生成文件；
    - :func:`opensquilla.office.renderer.preview` 只做结构预览，不落盘；
    - :data:`opensquilla.office.templates.TEMPLATES` 三套模板。
"""

from __future__ import annotations

from opensquilla.office.errors import OfficeRenderError
from opensquilla.office.renderer import RenderResult, preview, render
from opensquilla.office.templates import TEMPLATES, template_catalog

__all__ = [
    "TEMPLATES",
    "OfficeRenderError",
    "RenderResult",
    "preview",
    "render",
    "template_catalog",
]
