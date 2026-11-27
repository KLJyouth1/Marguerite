"""PPTX 生成器：块模型 → 演示文稿（16:9）。

三层结构落在这里：

* **母版/主题**：保存后回写 ``ppt/theme/theme1.xml``，把模板的配色与中西文字体写进
  真主题（PowerPoint/WPS 里「设计 → 主题颜色/字体」能看到），不是逐段刷颜色；
* **版式**：``LAYOUTS`` 里每个函数是一种版式（封面/目录/章节/要点/指标/图表/表格/
  图片/双栏/引言/结尾），几何全部来自令牌；
* **内容块**：版式内部只负责排块，块模型与 docx 完全共用。

反例说明：不用 python-pptx 的默认「Title and Content」占位符堆文字，因为那会得到
一份「每条都是 18pt 黑字」的默认模板感，且中文字体无法按主题强制。
"""

from __future__ import annotations

import datetime as _dt
import shutil
import tempfile
import zipfile
from pathlib import Path
from typing import Any
from xml.sax.saxutils import escape

from opensquilla.office.blocks import Block, parse_runs
from opensquilla.office.charts import render_chart
from opensquilla.office.errors import (
    CODE_MISSING_DEPENDENCY,
    CODE_WRITE_FAILED,
    OfficeRenderError,
)
from opensquilla.office.tokens import DesignTokens

_EMU_PER_INCH = 914400
_LAYOUTS = (
    "cover",
    "toc",
    "section",
    "bullets",
    "metrics",
    "chart",
    "table",
    "image",
    "two-column",
    "quote",
    "end",
)


def _require_pptx() -> Any:
    try:
        import pptx
    except ImportError as exc:  # pragma: no cover - 依赖缺失路径
        raise OfficeRenderError(
            CODE_MISSING_DEPENDENCY,
            "生成 PPT 需要 python-pptx，但当前解释器没有这个模块",
            remedy="在 pyengine 的虚拟环境里执行 pip install python-pptx",
        ) from exc
    return pptx


def _rgb(value: str) -> Any:
    from pptx.dml.color import RGBColor

    return RGBColor.from_string(value.lstrip("#").upper())


def _set_bg(slide: Any, hex_color: str) -> None:
    from pptx.dml.color import RGBColor

    fill = slide.background.fill
    fill.solid()
    fill.fore_color.rgb = RGBColor.from_string(hex_color.lstrip("#").upper())


def _no_line(shape: Any) -> None:
    shape.line.fill.background()


def _rect(
    slide: Any,
    left: float,
    top: float,
    width: float,
    height: float,
    color: str,
    *,
    rounded: bool = False,
    radius_in: float = 0.12,
) -> Any:
    from pptx.enum.shapes import MSO_SHAPE

    shape_type = MSO_SHAPE.ROUNDED_RECTANGLE if rounded else MSO_SHAPE.RECTANGLE
    shape = slide.shapes.add_shape(shape_type, _emu(left), _emu(top), _emu(width), _emu(height))
    shape.fill.solid()
    shape.fill.fore_color.rgb = _rgb(color)
    _no_line(shape)
    shape.shadow.inherit = False
    if rounded:
        try:
            shape.adjustments[0] = max(0.02, min(0.5, radius_in / max(0.1, height)))
        except (IndexError, ValueError):
            pass
    return shape


def _emu(inches: float) -> int:
    return int(round(inches * _EMU_PER_INCH))


def _textbox(
    slide: Any,
    left: float,
    top: float,
    width: float,
    height: float,
    *,
    anchor: str = "top",
    margins: tuple[float, float, float, float] = (0.0, 0.0, 0.0, 0.0),
) -> Any:
    from pptx.enum.text import MSO_ANCHOR

    box = slide.shapes.add_textbox(_emu(left), _emu(top), _emu(width), _emu(height))
    frame = box.text_frame
    frame.word_wrap = True
    frame.margin_left = _emu(margins[0])
    frame.margin_top = _emu(margins[1])
    frame.margin_right = _emu(margins[2])
    frame.margin_bottom = _emu(margins[3])
    frame.vertical_anchor = {
        "top": MSO_ANCHOR.TOP,
        "middle": MSO_ANCHOR.MIDDLE,
        "bottom": MSO_ANCHOR.BOTTOM,
    }[anchor]
    return box


def _write_runs(
    paragraph: Any,
    text: str,
    tokens: DesignTokens,
    *,
    size: float,
    color: str,
    bold: bool = False,
    italic: bool = False,
    mono: bool = False,
) -> None:
    from pptx.util import Pt

    runs = parse_runs(text) or []
    if not runs:
        runs = []
    for spec in runs:
        run = paragraph.add_run()
        run.text = spec.text
        run.font.size = Pt(size)
        run.font.bold = bold or spec.bold
        run.font.italic = italic or spec.italic
        run.font.underline = spec.underline
        run.font.name = tokens.type_scale.mono if (mono or spec.code) else tokens.type_scale.latin
        run.font.color.rgb = _rgb(tokens.palette.primary if spec.link else color)
        _set_east_asian(run, tokens.type_scale.mono if (mono or spec.code) else tokens.type_scale.cjk)


def _set_east_asian(run: Any, family: str) -> None:
    """python-pptx 没有 eastAsia 属性入口，直接补 XML。"""

    from pptx.oxml.ns import qn

    rpr = run._r.get_or_add_rPr()
    ea = rpr.find(qn("a:ea"))
    if ea is None:
        ea = rpr.makeelement(qn("a:ea"), {})
        rpr.append(ea)
    ea.set("typeface", family)


def _paragraph(
    slide: Any,
    left: float,
    top: float,
    width: float,
    height: float,
    text: str,
    tokens: DesignTokens,
    *,
    size: float,
    color: str,
    bold: bool = False,
    italic: bool = False,
    align: str = "left",
    anchor: str = "top",
    line_spacing: float = 1.2,
    space_after: float = 0.0,
) -> Any:
    from pptx.enum.text import PP_ALIGN
    from pptx.util import Pt

    box = _textbox(slide, left, top, width, height, anchor=anchor)
    frame = box.text_frame
    paragraph = frame.paragraphs[0]
    paragraph.alignment = {
        "left": PP_ALIGN.LEFT,
        "center": PP_ALIGN.CENTER,
        "right": PP_ALIGN.RIGHT,
    }[align]
    paragraph.line_spacing = line_spacing
    if space_after:
        paragraph.space_after = Pt(space_after)
    _write_runs(paragraph, text, tokens, size=size, color=color, bold=bold, italic=italic)
    return box


def _bullets(
    slide: Any,
    left: float,
    top: float,
    width: float,
    height: float,
    items: list[str],
    tokens: DesignTokens,
    *,
    size: float,
    color: str,
    marker_color: str,
    bullet_gap: float = 0.16,
) -> None:
    """手绘项目符号：先画圆点，再排文字，避免用默认「•」的字距问题。"""

    count = max(1, len(items))
    slot = height / count
    for index, item in enumerate(items):
        y = top + slot * index
        dot_size = 0.1
        dot = _rect(
            slide,
            left,
            y + min(0.09, slot * 0.28),
            dot_size,
            dot_size,
            marker_color,
            rounded=True,
            radius_in=0.05,
        )
        dot.adjustments  # noqa: B018 - 保留形状引用，避免被回收器提前释放
        _paragraph(
            slide,
            left + 0.26,
            y - 0.04,
            width - 0.26,
            min(slot + bullet_gap, slot),
            item,
            tokens,
            size=size,
            color=color,
            line_spacing=1.28,
        )


def _fit_size(text: str, base: float, *, width_in: float, height_in: float, min_size: float = 11) -> float:
    """按「可容纳字数」粗略缩字号，避免中文长句冲出文本框。"""

    size = base
    while size > min_size:
        chars_per_line = max(4, int(width_in * 72 / (size * 0.98)))
        lines = max(1, int(height_in * 72 / (size * 1.32)))
        if len(text) <= chars_per_line * lines:
            return size
        size -= 1
    return min_size


def _chrome(slide: Any, tokens: DesignTokens, *, title: str, eyebrow: str, page: int, total: int, doc_title: str) -> float:
    """浅色版式的统一页眉：眼标 + 标题 + 强调短线。返回正文起点 y。"""

    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    if eyebrow:
        _paragraph(
            slide,
            margin,
            margin * 0.62,
            width,
            0.3,
            eyebrow,
            tokens,
            size=tokens.type_scale.eyebrow,
            color=tokens.palette.accent,
            bold=True,
        )
    size = _fit_size(title, tokens.type_scale.h1, width_in=width, height_in=0.9, min_size=18)
    _paragraph(
        slide,
        margin,
        margin * 0.95,
        width,
        0.95,
        title,
        tokens,
        size=size,
        color=tokens.palette.ink,
        bold=True,
        line_spacing=1.12,
    )
    _rect(slide, margin, margin * 0.95 + 0.72, 0.72, 0.055, tokens.palette.primary)
    _footer(slide, tokens, page=page, total=total, doc_title=doc_title)
    return margin * 0.95 + 1.02


def _footer(slide: Any, tokens: DesignTokens, *, page: int, total: int, doc_title: str) -> None:
    margin = tokens.page.margin_in
    y = tokens.page.height_in - margin * 0.72
    width = tokens.page.width_in - margin * 2
    _rect(slide, margin, y - 0.12, width, 0.012, tokens.palette.border)
    _paragraph(
        slide,
        margin,
        y,
        width * 0.75,
        0.3,
        doc_title,
        tokens,
        size=tokens.type_scale.caption,
        color=tokens.palette.ink_muted,
    )
    _paragraph(
        slide,
        margin + width * 0.75,
        y,
        width * 0.25,
        0.3,
        f"{page:02d} / {total:02d}",
        tokens,
        size=tokens.type_scale.caption,
        color=tokens.palette.ink_muted,
        align="right",
    )


def _picture_fit(slide: Any, path: Path, left: float, top: float, width: float, height: float) -> None:
    """按比例放进给定框（不拉伸）。"""

    from PIL import Image

    try:
        with Image.open(path) as image:
            img_w, img_h = image.size
    except Exception as exc:  # noqa: BLE001
        raise OfficeRenderError(
            CODE_WRITE_FAILED,
            f"图片无法读取尺寸：{path}",
            remedy="确认图片是 PNG/JPEG 且没有损坏",
            details={"path": str(path), "error": str(exc)},
        ) from exc
    if img_w <= 0 or img_h <= 0:
        return
    ratio = img_w / img_h
    box_ratio = width / height
    if ratio >= box_ratio:
        draw_w = width
        draw_h = width / ratio
    else:
        draw_h = height
        draw_w = height * ratio
    x = left + (width - draw_w) / 2
    y = top + (height - draw_h) / 2
    slide.shapes.add_picture(str(path), _emu(x), _emu(y), _emu(draw_w), _emu(draw_h))


def _slide_table(
    slide: Any,
    block: Block,
    tokens: DesignTokens,
    *,
    left: float,
    top: float,
    width: float,
    height: float,
) -> None:
    from pptx.util import Pt

    rows = block.rows
    columns = block.column_count
    table_shape = slide.shapes.add_table(
        len(rows), columns, _emu(left), _emu(top), _emu(width), _emu(height)
    )
    table = table_shape.table
    weights = block.widths or [1.0] * columns
    total = sum(weights) or 1.0
    for index, weight in enumerate(weights):
        table.columns[index].width = _emu(width * weight / total)

    for row_index, row in enumerate(rows):
        is_header = block.header and row_index == 0
        for column_index, value in enumerate(row):
            cell = table.cell(row_index, column_index)
            cell.margin_left = _emu(0.12)
            cell.margin_right = _emu(0.1)
            cell.margin_top = _emu(0.06)
            cell.margin_bottom = _emu(0.06)
            cell.vertical_anchor = 3  # middle
            cell.fill.solid()
            if is_header:
                cell.fill.fore_color.rgb = _rgb(tokens.palette.primary)
            else:
                cell.fill.fore_color.rgb = _rgb(
                    tokens.palette.surface if row_index % 2 == 0 else tokens.palette.bg
                )
            frame = cell.text_frame
            frame.word_wrap = True
            paragraph = frame.paragraphs[0]
            paragraph.line_spacing = 1.1
            color = tokens.palette.dark_ink if is_header else tokens.palette.ink
            size = tokens.type_scale.small if len(rows) > 6 else tokens.type_scale.body
            if not value:
                continue
            _write_runs(
                paragraph,
                value,
                tokens,
                size=size,
                color=color,
                bold=is_header,
            )
            for run in paragraph.runs:
                run.font.size = Pt(size)


def _layout_cover(slide: Any, spec: dict[str, Any], tokens: DesignTokens) -> None:
    _set_bg(slide, tokens.palette.dark_bg)
    margin = tokens.page.margin_in
    width = tokens.page.width_in
    _rect(slide, 0, 0, 0.34, tokens.page.height_in, tokens.palette.primary)
    _rect(slide, margin, tokens.page.height_in - 1.55, 1.5, 0.06, tokens.palette.accent)

    eyebrow = str(spec.get("eyebrow") or tokens.label)
    _paragraph(
        slide,
        margin,
        1.35,
        width - margin * 2,
        0.4,
        eyebrow,
        tokens,
        size=tokens.type_scale.eyebrow + 2,
        color=tokens.palette.accent,
        bold=True,
    )
    title = str(spec.get("title") or "未命名演示")
    _paragraph(
        slide,
        margin,
        1.85,
        width - margin * 2.4,
        2.3,
        title,
        tokens,
        size=_fit_size(title, tokens.type_scale.title, width_in=width - margin * 2.4, height_in=2.2, min_size=28),
        color=tokens.palette.dark_ink,
        bold=True,
        line_spacing=1.1,
    )
    subtitle = str(spec.get("subtitle") or "")
    if subtitle:
        _paragraph(
            slide,
            margin,
            4.35,
            width - margin * 2.6,
            1.1,
            subtitle,
            tokens,
            size=tokens.type_scale.h3 + 2,
            color=tokens.palette.dark_ink_muted,
            line_spacing=1.35,
        )
    meta = "　·　".join(
        bit
        for bit in (
            str(spec.get("author") or "").strip(),
            str(spec.get("department") or "").strip(),
            _date_text(spec),
        )
        if bit
    )
    if meta:
        _paragraph(
            slide,
            margin,
            tokens.page.height_in - 1.25,
            width - margin * 2,
            0.4,
            meta,
            tokens,
            size=tokens.type_scale.small,
            color=tokens.palette.dark_ink_muted,
        )


def _layout_toc(slide: Any, spec: dict[str, Any], tokens: DesignTokens, *, entries: list[str]) -> None:
    _set_bg(slide, tokens.palette.bg)
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    _paragraph(
        slide,
        margin,
        margin,
        width,
        0.5,
        str(spec.get("title") or "目录"),
        tokens,
        size=tokens.type_scale.h1,
        color=tokens.palette.ink,
        bold=True,
    )
    _rect(slide, margin, margin + 0.62, 0.72, 0.055, tokens.palette.primary)

    items = entries or ["（无小节）"]
    per_column = (len(items) + 1) // 2
    column_width = (width - tokens.page.gutter_in * 2) / 2
    for index, item in enumerate(items):
        column = 0 if index < per_column else 1
        row = index if column == 0 else index - per_column
        x = margin + column * (column_width + tokens.page.gutter_in * 2)
        y = margin + 1.15 + row * 0.72
        _paragraph(
            slide,
            x,
            y,
            column_width * 0.16,
            0.45,
            f"{index + 1:02d}",
            tokens,
            size=tokens.type_scale.h3 + 3,
            color=tokens.palette.accent,
            bold=True,
        )
        _paragraph(
            slide,
            x + column_width * 0.17,
            y + 0.03,
            column_width * 0.83,
            0.45,
            item,
            tokens,
            size=tokens.type_scale.h3 + 1,
            color=tokens.palette.ink,
            line_spacing=1.15,
        )
        _rect(slide, x, y + 0.48, column_width, 0.008, tokens.palette.border)
    _footer(slide, tokens, page=2, total=spec.get("_total", 2), doc_title=str(spec.get("title") or ""))


def _layout_section(slide: Any, spec: dict[str, Any], tokens: DesignTokens, *, index: int, total: int) -> None:
    _set_bg(slide, tokens.palette.dark_bg)
    margin = tokens.page.margin_in
    _rect(slide, 0, 0, 0.34, tokens.page.height_in, tokens.palette.accent)
    _paragraph(
        slide,
        margin,
        2.1,
        tokens.page.width_in - margin * 2,
        1.0,
        f"{index:02d}",
        tokens,
        size=64,
        color=tokens.palette.accent,
        bold=True,
    )
    title = str(spec.get("title") or "")
    _paragraph(
        slide,
        margin,
        3.05,
        tokens.page.width_in - margin * 2.4,
        1.2,
        title,
        tokens,
        size=_fit_size(title, tokens.type_scale.h1 * 1.25, width_in=tokens.page.width_in - margin * 2.4, height_in=1.2, min_size=20),
        color=tokens.palette.dark_ink,
        bold=True,
        line_spacing=1.15,
    )
    summary = str(spec.get("subtitle") or "")
    if summary:
        _paragraph(
            slide,
            margin,
            4.35,
            tokens.page.width_in - margin * 2.6,
            0.8,
            summary,
            tokens,
            size=tokens.type_scale.body + 2,
            color=tokens.palette.dark_ink_muted,
        )
    _paragraph(
        slide,
        margin,
        tokens.page.height_in - margin * 0.8,
        2.0,
        0.3,
        f"{index:02d} / {total:02d}",
        tokens,
        size=tokens.type_scale.caption,
        color=tokens.palette.dark_ink_muted,
    )


def _layout_bullets(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> None:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    items = [item for block in spec.get("_blocks", []) for item in block.items] if spec.get("_blocks") else []
    if not items:
        items = [block.plain for block in spec.get("_blocks", []) if block.kind == "paragraph"] or [""]
    body_h = tokens.page.height_in - content_top - 0.85
    size = tokens.type_scale.h3 + 2
    while size > 13:
        if len("".join(items)) <= int(width * 72 / (size * 0.95)) * int(body_h * 72 / (size * 1.5)):
            break
        size -= 1
    _bullets(
        slide,
        margin,
        content_top + 0.18,
        width,
        body_h,
        items,
        tokens,
        size=size,
        color=tokens.palette.ink,
        marker_color=tokens.palette.accent,
    )


def _layout_metrics(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> None:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    metrics = [metric for block in spec.get("_blocks", []) for metric in block.metrics]
    if not metrics:
        return
    count = min(4, len(metrics))
    gap = 0.22
    card_width = (width - gap * (count - 1)) / count
    card_height = 2.05
    for index, metric in enumerate(metrics[:count]):
        x = margin + index * (card_width + gap)
        _rect(
            slide,
            x,
            content_top + 0.25,
            card_width,
            card_height,
            tokens.palette.surface,
            rounded=tokens.rounded,
            radius_in=0.16,
        )
        _rect(slide, x, content_top + 0.25, card_width, 0.05, tokens.palette.primary)
        _paragraph(
            slide,
            x + 0.24,
            content_top + 0.5,
            card_width - 0.4,
            0.35,
            metric["label"],
            tokens,
            size=tokens.type_scale.small,
            color=tokens.palette.ink_muted,
        )
        _paragraph(
            slide,
            x + 0.24,
            content_top + 0.92,
            card_width - 0.4,
            0.8,
            metric["value"],
            tokens,
            size=_fit_size(metric["value"], tokens.type_scale.h1, width_in=card_width - 0.4, height_in=0.8, min_size=18),
            color=tokens.palette.primary,
            bold=True,
        )
        if metric["delta"]:
            tone = {
                "positive": tokens.palette.positive,
                "negative": tokens.palette.negative,
                "warning": tokens.palette.warning,
            }.get(metric["tone"], tokens.palette.ink_muted)
            _paragraph(
                slide,
                x + 0.24,
                content_top + card_height - 0.35,
                card_width - 0.4,
                0.3,
                metric["delta"],
                tokens,
                size=tokens.type_scale.caption + 1,
                color=tone,
            )

    notes = [
        block.plain
        for block in spec.get("_blocks", [])
        if block.kind in {"paragraph", "quote", "callout"} and block.plain.strip()
    ]
    if notes:
        _rect(
            slide,
            margin,
            content_top + 2.6,
            width,
            0.012,
            tokens.palette.border,
        )
        _paragraph(
            slide,
            margin,
            content_top + 2.75,
            width,
            1.3,
            notes[0],
            tokens,
            size=tokens.type_scale.body + 1,
            color=tokens.palette.ink_muted,
            line_spacing=1.4,
        )


def _native_chart(
    slide: Any,
    chart: Block,
    tokens: DesignTokens,
    *,
    left: float,
    top: float,
    width: float,
    height: float,
) -> bool:
    """用 python-pptx 原生图表对象画图（WPS/PPT 里能改数据与样式）。

    返回 ``False`` 表示当前图型无法原生渲染，调用方退回位图并在结果里如实标记
    ``chartRendering: "bitmap"`` —— 不允许「贴了张图就说有图表」。
    """

    try:
        from pptx.chart.data import CategoryChartData
        from pptx.enum.chart import XL_CHART_TYPE, XL_LEGEND_POSITION
        from pptx.util import Pt
    except ImportError:  # pragma: no cover - 依赖缺失时由调用方回退位图
        return False
    if not chart.categories or not chart.series:
        return False
    chart_type = {
        "bar": XL_CHART_TYPE.COLUMN_CLUSTERED,
        "line": XL_CHART_TYPE.LINE_MARKERS,
        "pie": XL_CHART_TYPE.PIE,
    }.get(chart.chart_type)
    if chart_type is None:
        return False

    data = CategoryChartData()
    data.categories = chart.categories
    for series in chart.series:
        data.add_series(series["name"], series["values"])

    frame = slide.shapes.add_chart(chart_type, _emu(left), _emu(top), _emu(width), _emu(height), data)
    graphic = frame.chart
    graphic.has_title = bool(chart.chart_title)
    if chart.chart_title:
        graphic.chart_title.text_frame.text = chart.chart_title
        for paragraph in graphic.chart_title.text_frame.paragraphs:
            for run in paragraph.runs:
                run.font.size = Pt(tokens.type_scale.h3)
                run.font.bold = True
                run.font.name = tokens.type_scale.latin
                run.font.color.rgb = _rgb(tokens.palette.ink)

    graphic.has_legend = True
    graphic.legend.position = (
        XL_LEGEND_POSITION.RIGHT if chart.chart_type == "pie" else XL_LEGEND_POSITION.BOTTOM
    )
    graphic.legend.include_in_layout = False
    graphic.legend.font.size = Pt(tokens.type_scale.caption)
    graphic.legend.font.name = tokens.type_scale.latin
    graphic.legend.font.color.rgb = _rgb(tokens.palette.ink_muted)
    graphic.font.size = Pt(tokens.type_scale.caption)
    graphic.font.name = tokens.type_scale.latin
    graphic.font.color.rgb = _rgb(tokens.palette.ink_muted)

    colors = [color.lstrip("#").upper() for color in tokens.palette.series]
    plot = graphic.plots[0]
    if chart.chart_type == "bar":
        plot.gap_width = 60
        plot.vary_by_categories = False
        graphic.value_axis.has_major_gridlines = False
    elif chart.chart_type == "line":
        graphic.value_axis.has_major_gridlines = False
    if chart.chart_type == "pie":
        plot.vary_by_categories = True
        plot.has_data_labels = True
        plot.data_labels.show_value = True
        plot.data_labels.number_format = "0.0"
        plot.data_labels.number_format_is_linked = False
        plot.data_labels.font.size = Pt(tokens.type_scale.caption)
        for point_index, point in enumerate(plot.series[0].points):
            color = colors[point_index % len(colors)]
            point.format.fill.solid()
            point.format.fill.fore_color.rgb = _rgb(color)
            point.format.line.color.rgb = _rgb(tokens.palette.bg)
    else:
        for series_index, series in enumerate(plot.series):
            color = colors[series_index % len(colors)]
            if chart.chart_type == "line":
                series.format.line.color.rgb = _rgb(color)
                series.format.line.width = Pt(2.25)
                series.smooth = False
            else:
                series.format.fill.solid()
                series.format.fill.fore_color.rgb = _rgb(color)
    return True


def _layout_chart(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    work_dir: Path,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> str:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    chart_blocks = [block for block in spec.get("_blocks", []) if block.kind == "chart"]
    if not chart_blocks:
        return "empty"
    chart = chart_blocks[0]
    body_h = tokens.page.height_in - content_top - 0.9
    # 出图比例跟着版心走：位图是等比缩放的，比例不对就只会占中间一条。
    box_h = body_h * 0.74
    top = content_top + 0.1
    rendering = "native"
    if not _native_chart(slide, chart, tokens, left=margin, top=top, width=width, height=box_h):
        image_path = render_chart(
            chart,
            tokens,
            work_dir / f"slide_{page}_chart.png",
            width_px=2000,
            height_px=max(420, int(2000 / (width / box_h))),
        )
        _picture_fit(slide, image_path, margin, top, width, box_h)
        rendering = "bitmap"

    insights = [block.plain for block in spec.get("_blocks", []) if block.kind in {"callout", "quote", "paragraph"}]
    if insights:
        y = content_top + 0.1 + box_h + 0.16
        _rect(slide, margin, y, 0.05, 0.62, tokens.palette.accent)
        _paragraph(
            slide,
            margin + 0.18,
            y,
            width - 0.2,
            0.75,
            insights[0],
            tokens,
            size=tokens.type_scale.body,
            color=tokens.palette.ink_muted,
            line_spacing=1.3,
        )
    return rendering


def _layout_table(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> None:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    tables = [block for block in spec.get("_blocks", []) if block.kind == "table"]
    if not tables:
        return
    table = tables[0]
    body_h = min(tokens.page.height_in - content_top - 0.95, 0.42 * len(table.rows) + 0.2)
    _slide_table(slide, table, tokens, left=margin, top=content_top + 0.2, width=width, height=body_h)


def _layout_image(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> None:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    images = [block for block in spec.get("_blocks", []) if block.kind == "image"]
    if not images:
        return
    image = images[0]
    body_h = tokens.page.height_in - content_top - 1.1
    _picture_fit(slide, Path(image.path), margin, content_top + 0.15, width, body_h)
    if image.caption or image.alt:
        _paragraph(
            slide,
            margin,
            tokens.page.height_in - 0.95,
            width,
            0.35,
            image.caption or image.alt,
            tokens,
            size=tokens.type_scale.caption,
            color=tokens.palette.ink_muted,
            align="center",
        )


def _layout_two_column(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> str | None:
    _set_bg(slide, tokens.palette.bg)
    content_top = _chrome(
        slide,
        tokens,
        title=str(spec.get("title") or ""),
        eyebrow=str(spec.get("eyebrow") or ""),
        page=page,
        total=total,
        doc_title=doc_title,
    )
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    gutter = 0.45
    column_width = (width - gutter) / 2
    body_h = tokens.page.height_in - content_top - 0.95
    rendering: str | None = None
    left_blocks = [block for block in spec.get("_blocks", []) if block.kind in {"list", "paragraph", "callout"}]
    right_blocks = [block for block in spec.get("_blocks", []) if block.kind in {"table", "chart", "image", "metric"}]

    y = content_top + 0.15
    for block in left_blocks[:2]:
        if block.kind == "list":
            _bullets(
                slide,
                margin,
                y,
                column_width,
                min(body_h - 0.2, 0.55 * len(block.items)),
                block.items,
                tokens,
                size=tokens.type_scale.body + 2,
                color=tokens.palette.ink,
                marker_color=tokens.palette.accent,
            )
            y += min(body_h - 0.2, 0.55 * len(block.items)) + 0.2
        else:
            _paragraph(
                slide,
                margin,
                y,
                column_width,
                1.4,
                block.text,
                tokens,
                size=tokens.type_scale.body + 1,
                color=tokens.palette.ink_muted,
                line_spacing=1.4,
            )
            y += 1.5

    right_x = margin + column_width + gutter
    for block in right_blocks[:1]:
        if block.kind == "table":
            _slide_table(
                slide,
                block,
                tokens,
                left=right_x,
                top=content_top + 0.15,
                width=column_width,
                height=min(body_h, 0.4 * len(block.rows) + 0.2),
            )
        elif block.kind == "chart":
            if _native_chart(
                slide,
                block,
                tokens,
                left=right_x,
                top=content_top + 0.15,
                width=column_width,
                height=body_h,
            ):
                rendering = "native"
            else:
                _picture_fit(
                    slide,
                    render_chart(block, tokens, Path(tempfile.gettempdir()) / f"slide_{page}_two.png"),
                    right_x,
                    content_top + 0.15,
                    column_width,
                    body_h,
                )
                rendering = "bitmap"
        elif block.kind == "image":
            _picture_fit(slide, Path(block.path), right_x, content_top + 0.15, column_width, body_h)
        elif block.kind == "metric":
            for index, metric in enumerate(block.metrics[:3]):
                _paragraph(
                    slide,
                    right_x,
                    content_top + 0.2 + index * 0.9,
                    column_width * 0.5,
                    0.4,
                    metric["label"],
                    tokens,
                    size=tokens.type_scale.small,
                    color=tokens.palette.ink_muted,
                )
                _paragraph(
                    slide,
                    right_x + column_width * 0.5,
                    content_top + 0.16 + index * 0.9,
                    column_width * 0.5,
                    0.5,
                    metric["value"],
                    tokens,
                    size=tokens.type_scale.h2,
                    color=tokens.palette.primary,
                    bold=True,
                    align="right",
                )
    return rendering


def _layout_quote(
    slide: Any,
    spec: dict[str, Any],
    tokens: DesignTokens,
    *,
    page: int,
    total: int,
    doc_title: str,
) -> None:
    _set_bg(slide, tokens.palette.dark_bg)
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    quotes = [block.plain for block in spec.get("_blocks", []) if block.kind == "quote"]
    text = quotes[0] if quotes else str(spec.get("title") or "")
    _rect(slide, margin, 2.35, 0.06, 1.5, tokens.palette.accent)
    _paragraph(
        slide,
        margin + 0.35,
        2.2,
        width - 0.5,
        2.0,
        text,
        tokens,
        size=_fit_size(text, tokens.type_scale.h1, width_in=width - 0.5, height_in=1.9, min_size=16),
        color=tokens.palette.dark_ink,
        italic=True,
        line_spacing=1.35,
    )
    source = str(spec.get("subtitle") or "")
    if source:
        _paragraph(
            slide,
            margin + 0.35,
            4.45,
            width - 0.5,
            0.4,
            source,
            tokens,
            size=tokens.type_scale.small,
            color=tokens.palette.dark_ink_muted,
        )
    _paragraph(
        slide,
        margin,
        tokens.page.height_in - margin * 0.8,
        width,
        0.3,
        f"{page:02d} / {total:02d}",
        tokens,
        size=tokens.type_scale.caption,
        color=tokens.palette.dark_ink_muted,
        align="right",
    )


def _layout_end(slide: Any, spec: dict[str, Any], tokens: DesignTokens) -> None:
    _set_bg(slide, tokens.palette.dark_bg)
    margin = tokens.page.margin_in
    width = tokens.page.width_in - margin * 2
    _rect(slide, 0, 0, 0.34, tokens.page.height_in, tokens.palette.accent)
    _paragraph(
        slide,
        margin,
        2.7,
        width,
        0.9,
        str(spec.get("title") or "谢谢"),
        tokens,
        size=tokens.type_scale.title * 0.62,
        color=tokens.palette.dark_ink,
        bold=True,
    )
    subtitle = str(spec.get("subtitle") or "")
    if subtitle:
        _paragraph(
            slide,
            margin,
            3.75,
            width - 1.0,
            1.0,
            subtitle,
            tokens,
            size=tokens.type_scale.h3 + 2,
            color=tokens.palette.dark_ink_muted,
            line_spacing=1.4,
        )
    meta = "　·　".join(
        bit for bit in (str(spec.get("author") or "").strip(), str(spec.get("contact") or "").strip()) if bit
    )
    if meta:
        _paragraph(
            slide,
            margin,
            tokens.page.height_in - 1.35,
            width,
            0.4,
            meta,
            tokens,
            size=tokens.type_scale.small,
            color=tokens.palette.dark_ink_muted,
        )


def _date_text(spec: dict[str, Any]) -> str:
    raw = spec.get("date")
    if isinstance(raw, str) and raw.strip():
        return raw.strip()
    return _dt.date.today().strftime("%Y 年 %m 月")


def _normalise_slides(spec: dict[str, Any]) -> list[dict[str, Any]]:
    """把一份 spec 变成长度确定的幻灯片计划。

    - 给了 ``slides`` 就按给的来；
    - 只给 ``blocks``（Word 式内容）时自动分组成页：每个 h1 起新页、封面/目录/结尾自动补。
    """

    raw_slides = spec.get("slides")
    if isinstance(raw_slides, list) and raw_slides:
        slides: list[dict[str, Any]] = []
        for index, raw in enumerate(raw_slides):
            if not isinstance(raw, dict):
                raise OfficeRenderError(
                    "INVALID_SPEC",
                    f"第 {index + 1} 页不是对象",
                    remedy="每页写成 {layout: 'bullets', title: '...', blocks: [...]}",
                )
            layout = str(raw.get("layout") or "bullets").strip().lower()
            if layout not in _LAYOUTS:
                raise OfficeRenderError(
                    "INVALID_SPEC",
                    f"第 {index + 1} 页版式「{layout}」不存在",
                    remedy=f"可用版式：{', '.join(_LAYOUTS)}",
                )
            slides.append({**raw, "layout": layout})
        return slides

    from opensquilla.office.blocks import parse_blocks

    blocks = parse_blocks(spec.get("blocks"))
    generated: list[dict[str, Any]] = [{"layout": "cover"}]
    current: dict[str, Any] | None = None
    for block in blocks:
        if block.kind == "heading" and block.level == 1:
            current = {"layout": "bullets", "title": block.plain, "blocks": []}
            generated.append(current)
            continue
        if current is None:
            current = {"layout": "bullets", "title": str(spec.get("title") or ""), "blocks": []}
            generated.insert(1, current)
        current.setdefault("blocks", []).append(block)
    generated.append({"layout": "end"})
    # 把块对象转回 dict 交给下游解析
    for slide in generated:
        if "blocks" in slide and slide["blocks"] and isinstance(slide["blocks"][0], Block):
            slide["blocks"] = [_block_to_dict(block) for block in slide["blocks"]]
    return generated


def _block_to_dict(block: Block) -> dict[str, Any]:
    payload: dict[str, Any] = {"type": block.kind}
    if block.text:
        payload["text"] = block.text
    if block.kind == "heading":
        payload["level"] = block.level
    if block.items:
        payload["items"] = block.items
        payload["ordered"] = block.ordered
    if block.rows:
        payload["rows"] = block.rows
        payload["widths"] = block.widths
        payload["header"] = block.header
    if block.path:
        payload["path"] = block.path
    if block.caption:
        payload["caption"] = block.caption
    if block.alt:
        payload["alt"] = block.alt
    if block.chart_type:
        payload.update(
            {
                "chartType": block.chart_type,
                "title": block.chart_title,
                "categories": block.categories,
                "series": block.series,
            }
        )
    if block.metrics:
        payload["items"] = block.metrics
    if block.tone:
        payload["tone"] = block.tone
    return payload


def _prepare_slide(slide: dict[str, Any], spec: dict[str, Any]) -> dict[str, Any]:
    from opensquilla.office.blocks import parse_blocks

    merged = {
        **{key: spec.get(key) for key in ("title", "subtitle", "author", "department", "eyebrow", "date", "contact")},
        **{k: v for k, v in slide.items() if k != "blocks"},
        "_total": spec.get("_total", 0),
    }
    merged["_blocks"] = parse_blocks(slide.get("blocks")) if slide.get("blocks") else []
    return merged


def write_pptx(
    spec: dict[str, Any],
    tokens: DesignTokens,
    out_path: Path,
    work_dir: Path,
) -> dict[str, Any]:
    """生成 pptx，返回页数与版式清单。"""

    pptx = _require_pptx()
    from pptx.util import Emu

    slides_plan = _normalise_slides(spec)
    total = len(slides_plan)
    spec = {**spec, "_total": total}

    presentation = pptx.Presentation()
    presentation.slide_width = Emu(_emu(tokens.page.width_in))
    presentation.slide_height = Emu(_emu(tokens.page.height_in))
    blank_layout = presentation.slide_layouts[6]

    layout_counts: dict[str, int] = {}
    chart_rendering: list[str] = []
    toc_entries = [
        str(item.get("title") or "")
        for item in slides_plan
        if item.get("layout") in {"section", "bullets", "metrics", "chart", "table", "image", "two-column"}
    ]
    doc_title = str(spec.get("title") or tokens.label)

    for index, raw_slide in enumerate(slides_plan):
        page = index + 1
        slide = presentation.slides.add_slide(blank_layout)
        layout = raw_slide["layout"]
        layout_counts[layout] = layout_counts.get(layout, 0) + 1
        context = _prepare_slide(raw_slide, spec)
        if layout == "cover":
            _layout_cover(slide, context, tokens)
        elif layout == "toc":
            _layout_toc(slide, context, tokens, entries=toc_entries)
        elif layout == "section":
            _layout_section(slide, context, tokens, index=sum(c for k, c in layout_counts.items() if k == "section"), total=total)
        elif layout == "bullets":
            _layout_bullets(slide, context, tokens, page=page, total=total, doc_title=doc_title)
        elif layout == "metrics":
            _layout_metrics(slide, context, tokens, page=page, total=total, doc_title=doc_title)
        elif layout == "chart":
            mode = _layout_chart(slide, context, tokens, work_dir, page=page, total=total, doc_title=doc_title)
            if mode != "empty":
                chart_rendering.append(mode)
        elif layout == "table":
            _layout_table(slide, context, tokens, page=page, total=total, doc_title=doc_title)
        elif layout == "image":
            _layout_image(slide, context, tokens, page=page, total=total, doc_title=doc_title)
        elif layout == "two-column":
            mode = _layout_two_column(slide, context, tokens, page=page, total=total, doc_title=doc_title)
            if mode:
                chart_rendering.append(mode)
        elif layout == "quote":
            _layout_quote(slide, context, tokens, page=page, total=total, doc_title=doc_title)
        elif layout == "end":
            _layout_end(slide, context, tokens)
        # 幻灯片名进大纲（WPS/PPT 的「选择窗格」能看到版式名）
        csld = slide._element.find(
            "{http://schemas.openxmlformats.org/presentationml/2006/main}cSld"
        )
        if csld is not None:
            csld.set("name", f"{index + 1:02d} {layout}")
        notes = raw_slide.get("notes")
        if isinstance(notes, str) and notes.strip():
            slide.notes_slide.notes_text_frame.text = notes

    out_path.parent.mkdir(parents=True, exist_ok=True)
    try:
        presentation.save(str(out_path))
    except OSError as exc:
        raise OfficeRenderError(
            CODE_WRITE_FAILED,
            f"写文件失败：{exc}",
            remedy="确认输出目录存在且文件没有被 WPS/PowerPoint 占用",
            details={"path": str(out_path)},
        ) from exc

    theme_warning = _patch_theme(out_path, tokens)
    metrics: dict[str, Any] = {
        "slides": total,
        "layouts": layout_counts,
        "themePatched": theme_warning is None,
        "themeWarning": theme_warning,
        "speakerNotes": sum(1 for item in slides_plan if str(item.get("notes") or "").strip()),
    }
    if chart_rendering:
        metrics["charts"] = len(chart_rendering)
        # 如实标记图表能力：native 可在 WPS/PPT 里改数据与样式，bitmap 不可编辑。
        metrics["chartRendering"] = (
            "native"
            if all(mode == "native" for mode in chart_rendering)
            else "bitmap"
            if all(mode == "bitmap" for mode in chart_rendering)
            else "mixed"
        )
        metrics["chartRenderingDetails"] = chart_rendering
    return metrics


# ---------------------------------------------------------------------------
# 主题回写（母版级）
# ---------------------------------------------------------------------------


def _patch_theme(path: Path, tokens: DesignTokens) -> str | None:
    """把模板配色/字体写进 ``ppt/theme/theme1.xml``。

    这是「母版」层的真实改动：PowerPoint / WPS 的「设计 → 颜色/字体」里会显示这套
    主题，让用户在演示里新增的形状也自动继承同一套视觉。

    返回 ``None`` 表示成功，否则返回一句人话原因（例如主题部件缺失）。
    """

    import re

    try:
        with zipfile.ZipFile(path) as archive:
            names = archive.namelist()
            theme_name = next(
                (name for name in names if re.fullmatch(r"ppt/theme/theme\d+\.xml", name)),
                None,
            )
            if theme_name is None:
                return "没找到主题部件（ppt/theme/theme1.xml），未回写主题色"
            raw = archive.read(theme_name).decode("utf-8")
            patched = _patch_theme_xml(raw, tokens)
            if patched == raw:
                return "主题 XML 结构不符合预期，未回写主题色"
            buffer = tempfile.NamedTemporaryFile(delete=False, suffix=".pptx")
            buffer.close()
            temp_path = Path(buffer.name)
            with zipfile.ZipFile(temp_path, "w", zipfile.ZIP_DEFLATED) as target:
                for name in names:
                    data = archive.read(name)
                    if name == theme_name:
                        data = patched.encode("utf-8")
                    target.writestr(name, data)
        shutil.move(str(temp_path), str(path))
        return None
    except (zipfile.BadZipFile, OSError) as exc:
        return f"主题回写失败：{exc}"


_THEME_SLOT_MAP = {
    "dk1": "ink",
    "lt1": "bg",
    "dk2": "primary",
    "lt2": "surface",
    "accent1": "primary",
    "accent2": "accent",
    "accent3": "positive",
    "accent4": "warning",
    "accent5": "negative",
    "accent6": "ink_muted",
    "hlink": "primary",
    "folHlink": "accent",
}


def _patch_theme_xml(xml: str, tokens: DesignTokens) -> str:
    """替换 ``<a:clrScheme>`` 的槽位与 ``<a:fontScheme>`` 的字体。"""

    import re

    for slot, attr in _THEME_SLOT_MAP.items():
        color = getattr(tokens.palette, attr).lstrip("#").upper()
        pattern = (
            rf'(<a:{slot}>\s*)<a:(srgbClr|sysClr)\b[^>]*/?>(?:</a:\2>)?'
        )
        replacement = rf'\1<a:srgbClr val="{color}"/>'
        xml, count = re.subn(pattern, replacement, xml, count=1)
        if count == 0:
            # 槽位内是 <a:sysClr val="windowText" lastClr="000000"/> 的另一种写法
            xml = re.sub(
                rf"(<a:{slot}>\s*)<a:sysClr[^>]*/>",
                rf'\1<a:srgbClr val="{color}"/>',
                xml,
                count=1,
            )

    latin = escape(tokens.type_scale.latin)
    cjk = escape(tokens.type_scale.cjk)

    def _patch_font_block(xml_text: str, tag: str) -> str:
        pattern = rf"<a:{tag}>.*?</a:{tag}>"
        block = (
            f'<a:{tag}>'
            f'<a:latin typeface="{latin}"/>'
            f'<a:ea typeface="{cjk}"/>'
            f"</a:{tag}>"
        )
        new_text, count = re.subn(pattern, block, xml_text, count=1, flags=re.DOTALL)
        return new_text if count else xml_text

    xml = _patch_font_block(xml, "majorFont")
    xml = _patch_font_block(xml, "minorFont")
    return xml
