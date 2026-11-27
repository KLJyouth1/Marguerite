"""DOCX 生成器：块模型 → Word 文档。

版式约定：

* 页面 A4，版心由令牌的页边距决定；
* 标题 1–4 级绑定 Word 内置 Heading 样式（导航窗格、目录域都能识别），
  样式本身按令牌改写 —— 不是「假装标题的粗体段落」；
* 表格首行套用强调底色并在跨页时重复（``tblHeader``）；
* 图/图表一律嵌入原图，按版心缩放并配图注；图注与图同页（``keep_with_next``）；
* 页脚带「第 X 页 / 共 Y 页」真域（PAGE / NUMPAGES），不是手写数字。
"""

from __future__ import annotations

import datetime as _dt
from pathlib import Path
from typing import Any

from opensquilla.office.blocks import Block, parse_runs
from opensquilla.office.charts import render_chart
from opensquilla.office.errors import CODE_MISSING_DEPENDENCY, CODE_WRITE_FAILED, OfficeRenderError
from opensquilla.office.tokens import DesignTokens

_TONE_KEYS = {
    "info": ("primary", "primary_soft"),
    "success": ("positive", "accent_soft"),
    "warning": ("warning", "accent_soft"),
    "danger": ("negative", "accent_soft"),
}


def _require_docx() -> Any:
    try:
        import docx  # noqa: F401
    except ImportError as exc:  # pragma: no cover - 依赖缺失路径
        raise OfficeRenderError(
            CODE_MISSING_DEPENDENCY,
            "生成 Word 需要 python-docx，但当前解释器没有这个模块",
            remedy="在 pyengine 的虚拟环境里执行 pip install python-docx",
        ) from exc
    return docx


def _rgb(value: str) -> Any:
    from docx.shared import RGBColor

    return RGBColor.from_string(value.lstrip("#").upper())


def _apply_run_font(
    run: Any,
    tokens: DesignTokens,
    *,
    size: float,
    bold: bool = False,
    italic: bool = False,
    underline: bool = False,
    color: str | None = None,
    mono: bool = False,
) -> None:
    from docx.oxml.ns import qn
    from docx.shared import Pt

    font = run.font
    font.size = Pt(size)
    font.bold = bold
    font.italic = italic
    font.underline = underline
    family = tokens.type_scale.mono if mono else tokens.type_scale.latin
    font.name = family
    rpr = run._element.get_or_add_rPr()
    rfonts = rpr.find(qn("w:rFonts"))
    if rfonts is None:
        rfonts = rpr.makeelement(qn("w:rFonts"), {})
        rpr.append(rfonts)
    rfonts.set(qn("w:eastAsia"), tokens.type_scale.mono if mono else tokens.type_scale.cjk)
    rfonts.set(qn("w:ascii"), family)
    rfonts.set(qn("w:hAnsi"), family)
    if color:
        font.color.rgb = _rgb(color)


def _style_font(style: Any, tokens: DesignTokens, *, cjk: bool = True) -> None:
    from docx.oxml.ns import qn

    style.font.name = tokens.type_scale.latin
    rpr = style.element.get_or_add_rPr()
    rfonts = rpr.find(qn("w:rFonts"))
    if rfonts is None:
        rfonts = rpr.makeelement(qn("w:rFonts"), {})
        rpr.append(rfonts)
    rfonts.set(qn("w:ascii"), tokens.type_scale.latin)
    rfonts.set(qn("w:hAnsi"), tokens.type_scale.latin)
    if cjk:
        rfonts.set(qn("w:eastAsia"), tokens.type_scale.cjk)


def _paragraph_border(paragraph: Any, *, edge: str, color: str, size: int = 8, space: int = 4) -> None:
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    ppr = paragraph._p.get_or_add_pPr()
    borders = ppr.find(qn("w:pBdr"))
    if borders is None:
        borders = OxmlElement("w:pBdr")
        ppr.append(borders)
    element = OxmlElement(f"w:{edge}")
    element.set(qn("w:val"), "single")
    element.set(qn("w:sz"), str(size))
    element.set(qn("w:space"), str(space))
    element.set(qn("w:color"), color.lstrip("#"))
    borders.append(element)


def _shade(cell: Any, hex_color: str) -> None:
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    tc_pr = cell._tc.get_or_add_tcPr()
    shd = OxmlElement("w:shd")
    shd.set(qn("w:val"), "clear")
    shd.set(qn("w:color"), "auto")
    shd.set(qn("w:fill"), hex_color.lstrip("#"))
    tc_pr.append(shd)


def _cell_margins(cell: Any, *, top: int = 60, bottom: int = 60, left: int = 110, right: int = 110) -> None:
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    tc_pr = cell._tc.get_or_add_tcPr()
    mar = OxmlElement("w:tcMar")
    for name, value in (("top", top), ("bottom", bottom), ("start", left), ("end", right)):
        node = OxmlElement(f"w:{name}")
        node.set(qn("w:w"), str(value))
        node.set(qn("w:type"), "dxa")
        mar.append(node)
    tc_pr.append(mar)


def _table_borders(table: Any, tokens: DesignTokens) -> None:
    """手写边框：只保留横线，去掉竖线，表格才像「报表」而不是网格纸。"""

    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    tbl_pr = table._tbl.tblPr
    borders = OxmlElement("w:tblBorders")
    for edge in ("top", "left", "bottom", "right", "insideH", "insideV"):
        node = OxmlElement(f"w:{edge}")
        if edge in {"left", "right", "insideV"}:
            node.set(qn("w:val"), "nil")
        else:
            node.set(qn("w:val"), "single")
            node.set(qn("w:sz"), "4" if edge == "insideH" else "8")
            node.set(qn("w:space"), "0")
            node.set(qn("w:color"), tokens.palette.border.lstrip("#"))
        borders.append(node)
    tbl_pr.append(borders)


def _repeat_header(row: Any) -> None:
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    tr_pr = row._tr.get_or_add_trPr()
    header = OxmlElement("w:tblHeader")
    header.set(qn("w:val"), "true")
    tr_pr.append(header)


def _add_field(paragraph: Any, instruction: str, tokens: DesignTokens) -> None:
    """插入真域（PAGE / NUMPAGES），WPS 与 Word 打开会自己算。"""

    from docx.enum.text import WD_ALIGN_PARAGRAPH
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    paragraph.alignment = WD_ALIGN_PARAGRAPH.RIGHT
    run = paragraph.add_run()
    _apply_run_font(run, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)
    begin = OxmlElement("w:fldChar")
    begin.set(qn("w:fldCharType"), "begin")
    instr = OxmlElement("w:instrText")
    instr.set(qn("xml:space"), "preserve")
    instr.text = f" {instruction} "
    separate = OxmlElement("w:fldChar")
    separate.set(qn("w:fldCharType"), "separate")
    placeholder = OxmlElement("w:t")
    placeholder.text = "1"
    end = OxmlElement("w:fldChar")
    end.set(qn("w:fldCharType"), "end")
    run._r.append(begin)
    run._r.append(instr)
    run._r.append(separate)
    run._r.append(placeholder)
    run._r.append(end)


def _setup_styles(doc: Any, tokens: DesignTokens) -> None:
    from docx.shared import Pt

    scale = tokens.type_scale
    spacing = tokens.spacing
    styles = doc.styles

    normal = styles["Normal"]
    _style_font(normal, tokens)
    normal.font.size = Pt(scale.body)
    normal.font.color.rgb = _rgb(tokens.palette.ink)
    normal.paragraph_format.line_spacing = scale.line_spacing
    normal.paragraph_format.space_after = Pt(spacing.sm)

    # 标题按令牌改写内置样式：字号、颜色、段前段后、与下段同页。
    heading_sizes = {1: scale.h1 * 1.9, 2: scale.h1, 3: scale.h2, 4: scale.h3}
    for level, size in heading_sizes.items():
        style = styles[f"Heading {level}"]
        _style_font(style, tokens)
        style.font.size = Pt(size)
        style.font.bold = True
        style.font.color.rgb = _rgb(tokens.palette.primary if level <= 2 else tokens.palette.ink)
        style.paragraph_format.space_before = Pt(spacing.lg if level <= 2 else spacing.md)
        style.paragraph_format.space_after = Pt(spacing.sm)
        style.paragraph_format.keep_with_next = True
        style.paragraph_format.line_spacing = 1.18

    for name in ("List Bullet", "List Number"):
        style = styles[name]
        _style_font(style, tokens)
        style.font.size = Pt(scale.body)
        style.paragraph_format.space_after = Pt(spacing.xs)
        style.paragraph_format.line_spacing = scale.line_spacing


def _page_setup(doc: Any, tokens: DesignTokens) -> None:
    from docx.shared import Inches

    for section in doc.sections:
        section.page_width = Inches(8.27)
        section.page_height = Inches(11.69)
        section.top_margin = Inches(0.95)
        section.bottom_margin = Inches(0.85)
        section.left_margin = Inches(1.0)
        section.right_margin = Inches(1.0)
        section.header_distance = Inches(0.45)
        section.footer_distance = Inches(0.42)


def _content_width_inches(doc: Any) -> float:
    section = doc.sections[0]
    return float(section.page_width.inches - section.left_margin.inches - section.right_margin.inches)


def _add_header_footer(doc: Any, spec: dict[str, Any], tokens: DesignTokens) -> None:
    from docx.enum.text import WD_TAB_ALIGNMENT

    section = doc.sections[0]
    header = section.header
    header_para = header.paragraphs[0]
    header_para.text = ""
    header_para.paragraph_format.tab_stops.add_tab_stop(
        _emu_twips(
            section.page_width.inches - section.left_margin.inches - section.right_margin.inches
        ),
        WD_TAB_ALIGNMENT.RIGHT,
    )
    left = header_para.add_run(_header_left_text(spec, tokens))
    _apply_run_font(left, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)
    right = header_para.add_run("\t" + _header_right_text(spec))
    _apply_run_font(right, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)
    _paragraph_border(header_para, edge="bottom", color=tokens.palette.border, size=4, space=2)

    footer = section.footer
    footer_para = footer.paragraphs[0]
    footer_para.text = ""
    prefix = footer_para.add_run("第 ")
    _apply_run_font(prefix, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)
    _add_field(footer_para, "PAGE", tokens)
    middle = footer_para.add_run(" 页 / 共 ")
    _apply_run_font(middle, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)
    _add_field(footer_para, "NUMPAGES", tokens)
    suffix = footer_para.add_run(" 页")
    _apply_run_font(suffix, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)


def _emu_twips(inches: float) -> Any:
    """英寸 → Twips（Tab 位需要 twips，Length 需要数字）。"""

    from docx.shared import Twips

    return Twips(int(inches * 1440))


def _header_left_text(spec: dict[str, Any], tokens: DesignTokens) -> str:
    raw = spec.get("headerText") or spec.get("title") or tokens.label
    # 标题可能带手工换行（封面用），页眉里必须压成一行
    return " ".join(str(raw).split())


def _header_right_text(spec: dict[str, Any]) -> str:
    return str(spec.get("classification") or spec.get("author") or "")


def _fit_line_size(text: str, base: float, *, width_in: float, min_size: float = 22) -> float:
    """按版心宽度缩字号，保证一行放得下（中文按 1em/字 估）。"""

    if not text:
        return base
    capacity = width_in * 72
    size = base
    while size > min_size:
        if len(text) * size * 1.02 <= capacity:
            return size
        size -= 1
    return min_size


def _add_title_page(doc: Any, spec: dict[str, Any], tokens: DesignTokens) -> None:
    from docx.enum.text import WD_ALIGN_PARAGRAPH
    from docx.shared import Pt

    scale = tokens.type_scale
    spacing = tokens.spacing
    for _ in range(6):
        doc.add_paragraph()

    eyebrow = str(spec.get("eyebrow") or tokens.label)
    para = doc.add_paragraph()
    para.paragraph_format.space_after = Pt(spacing.md)
    run = para.add_run(eyebrow.upper() if eyebrow.isascii() else eyebrow)
    _apply_run_font(run, tokens, size=scale.eyebrow, color=tokens.palette.accent)
    run.font.all_caps = eyebrow.isascii()

    # 标题支持手工换行（"第一行\n第二行"）：长标题的断行位置由内容决定，
    # 而不是交给 Word 在「经营分/析报告」这种地方硬断。
    title_lines = [line.strip() for line in str(spec.get("title") or "未命名文档").split("\n") if line.strip()]
    width_in = _content_width_inches(doc)
    for line_index, line in enumerate(title_lines):
        title_para = doc.add_paragraph()
        title_para.paragraph_format.space_after = Pt(
            spacing.md if line_index == len(title_lines) - 1 else spacing.xs
        )
        title_para.paragraph_format.line_spacing = 1.12
        size = _fit_line_size(line, scale.title, width_in=width_in)
        title_run = title_para.add_run(line)
        _apply_run_font(title_run, tokens, size=size, bold=True, color=tokens.palette.ink)
        if line_index == len(title_lines) - 1:
            _paragraph_border(title_para, edge="bottom", color=tokens.palette.primary, size=12, space=12)

    subtitle = str(spec.get("subtitle") or "")
    if subtitle.strip():
        sub_para = doc.add_paragraph()
        sub_para.paragraph_format.space_before = Pt(spacing.md)
        sub_run = sub_para.add_run(subtitle)
        _apply_run_font(sub_run, tokens, size=scale.h3, color=tokens.palette.ink_muted)

    doc.add_paragraph()
    meta_bits = [
        str(spec.get("author") or "").strip(),
        str(spec.get("department") or "").strip(),
        _date_text(spec),
    ]
    meta = "　·　".join(bit for bit in meta_bits if bit)
    if meta:
        meta_para = doc.add_paragraph()
        meta_run = meta_para.add_run(meta)
        _apply_run_font(meta_run, tokens, size=scale.small, color=tokens.palette.ink_muted)
        meta_para.alignment = WD_ALIGN_PARAGRAPH.LEFT
    doc.add_page_break()


def _date_text(spec: dict[str, Any]) -> str:
    raw = spec.get("date")
    if isinstance(raw, str) and raw.strip():
        return raw.strip()
    return _dt.date.today().strftime("%Y 年 %m 月 %d 日")


def _heading_entries(blocks: list[Block]) -> list[tuple[int, str]]:
    return [(block.level, block.plain) for block in blocks if block.kind == "heading"]


def _add_toc(doc: Any, entries: list[tuple[int, str]], tokens: DesignTokens) -> None:
    from docx.enum.text import WD_TAB_ALIGNMENT, WD_TAB_LEADER
    from docx.shared import Inches, Pt

    if not entries:
        return
    heading = doc.add_paragraph()
    heading.paragraph_format.space_after = Pt(tokens.spacing.md)
    run = heading.add_run("目录" if _is_zh(tokens) else "Contents")
    _apply_run_font(run, tokens, size=tokens.type_scale.h2, bold=True, color=tokens.palette.primary)

    width = _content_width_inches(doc)

    for level, text in entries:
        para = doc.add_paragraph()
        para.paragraph_format.left_indent = Inches(0.24 * (level - 1))
        para.paragraph_format.space_after = Pt(tokens.spacing.xs)
        para.paragraph_format.tab_stops.add_tab_stop(
            Inches(width - 0.2), WD_TAB_ALIGNMENT.RIGHT, WD_TAB_LEADER.DOTS
        )
        label = f"{text}" if level <= 2 else f"{text}"
        run = para.add_run(label)
        _apply_run_font(
            run,
            tokens,
            size=tokens.type_scale.body if level <= 2 else tokens.type_scale.small,
            bold=level == 1,
            color=tokens.palette.ink if level <= 2 else tokens.palette.ink_muted,
        )
    doc.add_page_break()


def _is_zh(tokens: DesignTokens) -> bool:
    return not tokens.type_scale.cjk.isascii()


def _add_runs(paragraph: Any, text: str, tokens: DesignTokens, *, size: float, color: str) -> None:
    for run_spec in parse_runs(text):
        run = paragraph.add_run(run_spec.text)
        _apply_run_font(
            run,
            tokens,
            size=size,
            bold=run_spec.bold,
            italic=run_spec.italic,
            underline=run_spec.underline,
            color=tokens.palette.primary if run_spec.link else color,
            mono=run_spec.code,
        )
        if run_spec.link:
            _add_hyperlink(paragraph, run_spec.link, run_spec.text, tokens, size)


def _add_hyperlink(paragraph: Any, url: str, text: str, tokens: DesignTokens, size: float) -> None:
    """Word 超链接是关系节点，不是文本样式；这里补真链接。"""

    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn
    from docx.shared import Pt

    part = paragraph.part
    rel_id = part.relate_to(
        url,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink",
        is_external=True,
    )
    hyperlink = OxmlElement("w:hyperlink")
    hyperlink.set(qn("r:id"), rel_id)
    new_run = OxmlElement("w:r")
    rpr = OxmlElement("w:rPr")
    color = OxmlElement("w:color")
    color.set(qn("w:val"), tokens.palette.primary)
    underline = OxmlElement("w:u")
    underline.set(qn("w:val"), "single")
    size_node = OxmlElement("w:sz")
    size_node.set(qn("w:val"), str(int(size * 2)))
    rpr.append(color)
    rpr.append(underline)
    rpr.append(size_node)
    new_run.append(rpr)
    text_node = OxmlElement("w:t")
    text_node.text = text
    new_run.append(text_node)
    hyperlink.append(new_run)
    paragraph._p.append(hyperlink)
    del Pt


def _add_table(doc: Any, block: Block, tokens: DesignTokens, *, caption_first: bool = True) -> int:
    from docx.enum.table import WD_TABLE_ALIGNMENT
    from docx.enum.text import WD_ALIGN_PARAGRAPH
    from docx.shared import Inches, Pt

    if caption_first and block.caption:
        cap = doc.add_paragraph()
        cap.paragraph_format.space_after = Pt(tokens.spacing.xs)
        cap.paragraph_format.keep_with_next = True
        run = cap.add_run(block.caption)
        _apply_run_font(run, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)

    rows = block.rows
    columns = block.column_count
    table = doc.add_table(rows=len(rows), cols=columns)
    table.alignment = WD_TABLE_ALIGNMENT.LEFT
    table.autofit = False
    _table_borders(table, tokens)

    width_in = _content_width_inches(doc)
    weights = block.widths or [1.0] * columns
    total = sum(weights) or 1.0
    col_widths = [Inches(width_in * weight / total) for weight in weights]
    for column_index, col_width in enumerate(col_widths):
        table.columns[column_index].width = col_width

    for row_index, row in enumerate(rows):
        is_header = block.header and row_index == 0
        if is_header:
            _repeat_header(table.rows[row_index])
        for column_index, value in enumerate(row):
            cell = table.cell(row_index, column_index)
            cell.width = col_widths[column_index]
            _cell_margins(cell)
            paragraph = cell.paragraphs[0]
            paragraph.paragraph_format.space_after = Pt(0)
            paragraph.paragraph_format.space_before = Pt(0)
            paragraph.alignment = WD_ALIGN_PARAGRAPH.LEFT
            text = value
            if not text:
                continue
            for run_spec in parse_runs(text):
                run = paragraph.add_run(run_spec.text)
                _apply_run_font(
                    run,
                    tokens,
                    size=tokens.type_scale.small if not is_header else tokens.type_scale.small,
                    bold=is_header or run_spec.bold,
                    color=tokens.palette.ink if not is_header else tokens.palette.ink,
                )
            if is_header:
                _shade(cell, tokens.palette.primary)
                for run in paragraph.runs:
                    run.font.color.rgb = _rgb("FFFFFF")
            elif row_index % 2 == 0:
                _shade(cell, tokens.palette.surface)
    doc.add_paragraph()
    return 1


def _add_image(doc: Any, block: Block, tokens: DesignTokens) -> None:
    from docx.shared import Inches

    width_in = _content_width_inches(doc)
    if block.width_pt > 0:
        width_in = min(width_in, block.width_pt / 72)
    try:
        doc.add_picture(block.path, width=Inches(width_in))
    except Exception as exc:  # noqa: BLE001 - 图片损坏要报具体原因
        raise OfficeRenderError(
            CODE_WRITE_FAILED,
            f"第 {block.index + 1} 块的图片无法嵌入：{exc}",
            remedy="确认文件是 PNG/JPEG 且没有损坏",
            details={"blockIndex": block.index, "path": block.path},
        ) from exc
    if block.caption or block.alt:
        caption = doc.add_paragraph()
        caption.paragraph_format.space_before = _pt(tokens.spacing.xs)
        run = caption.add_run(block.caption or block.alt)
        _apply_run_font(run, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)


def _pt(value: float) -> Any:
    from docx.shared import Pt

    return Pt(value)


def _add_chart(doc: Any, block: Block, tokens: DesignTokens, work_dir: Path) -> None:
    from docx.shared import Inches

    image_path = work_dir / f"chart_{block.index}.png"
    render_chart(block, tokens, image_path, width_px=1600, height_px=880)
    width_in = _content_width_inches(doc)
    doc.add_picture(str(image_path), width=Inches(width_in))
    if block.caption or block.chart_title:
        caption = doc.add_paragraph()
        caption.paragraph_format.space_before = _pt(tokens.spacing.xs)
        run = caption.add_run(block.caption or block.chart_title)
        _apply_run_font(run, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)


def _add_callout(doc: Any, block: Block, tokens: DesignTokens) -> None:
    from docx.shared import Inches

    accent_key, soft_key = _TONE_KEYS.get(block.tone, _TONE_KEYS["info"])
    accent = getattr(tokens.palette, accent_key)
    soft = getattr(tokens.palette, soft_key)
    table = doc.add_table(rows=1, cols=1)
    table.autofit = False
    table.columns[0].width = Inches(_content_width_inches(doc))
    cell = table.cell(0, 0)
    cell.width = Inches(_content_width_inches(doc))
    _shade(cell, soft)
    _cell_margins(cell, top=140, bottom=140, left=200, right=180)
    paragraph = cell.paragraphs[0]
    paragraph.paragraph_format.space_after = _pt(0)
    for run_spec in parse_runs(block.text):
        run = paragraph.add_run(run_spec.text)
        _apply_run_font(
            run,
            tokens,
            size=tokens.type_scale.body,
            bold=run_spec.bold,
            color=tokens.palette.ink,
        )
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    tc_pr = cell._tc.get_or_add_tcPr()
    borders = OxmlElement("w:tcBorders")
    left = OxmlElement("w:left")
    left.set(qn("w:val"), "single")
    left.set(qn("w:sz"), "24")
    left.set(qn("w:color"), accent.lstrip("#"))
    borders.append(left)
    tc_pr.append(borders)
    doc.add_paragraph()


def _add_quote(doc: Any, block: Block, tokens: DesignTokens) -> None:
    from docx.shared import Inches

    para = doc.add_paragraph()
    para.paragraph_format.left_indent = Inches(0.22)
    para.paragraph_format.space_before = _pt(tokens.spacing.md)
    para.paragraph_format.space_after = _pt(tokens.spacing.md)
    for run_spec in parse_runs(block.text):
        run = para.add_run(run_spec.text)
        _apply_run_font(
            run,
            tokens,
            size=tokens.type_scale.body + 1,
            italic=True,
            color=tokens.palette.ink_muted,
        )
    _paragraph_border(para, edge="left", color=tokens.palette.accent, size=18, space=10)


def _add_metric(doc: Any, block: Block, tokens: DesignTokens) -> None:
    from docx.enum.text import WD_ALIGN_PARAGRAPH
    from docx.shared import Inches

    count = len(block.metrics)
    table = doc.add_table(rows=1, cols=count)
    table.autofit = False
    width_in = _content_width_inches(doc)
    for index, metric in enumerate(block.metrics):
        cell = table.cell(0, index)
        cell.width = Inches(width_in / count)
        _shade(cell, tokens.palette.surface)
        _cell_margins(cell, top=180, bottom=180, left=180, right=140)
        label_para = cell.paragraphs[0]
        label_para.paragraph_format.space_after = _pt(2)
        label_run = label_para.add_run(metric["label"])
        _apply_run_font(label_run, tokens, size=tokens.type_scale.caption, color=tokens.palette.ink_muted)

        value_para = cell.add_paragraph()
        value_para.paragraph_format.space_after = _pt(0)
        value_para.alignment = WD_ALIGN_PARAGRAPH.LEFT
        value_run = value_para.add_run(metric["value"])
        _apply_run_font(value_run, tokens, size=tokens.type_scale.h2, bold=True, color=tokens.palette.primary)

        if metric["delta"]:
            delta_para = cell.add_paragraph()
            delta_para.paragraph_format.space_after = _pt(0)
            tone_color = {
                "positive": tokens.palette.positive,
                "negative": tokens.palette.negative,
                "warning": tokens.palette.warning,
            }.get(metric["tone"], tokens.palette.ink_muted)
            delta_run = delta_para.add_run(metric["delta"])
            _apply_run_font(delta_run, tokens, size=tokens.type_scale.caption, color=tone_color)
    doc.add_paragraph()


def _add_divider(doc: Any, tokens: DesignTokens) -> None:
    para = doc.add_paragraph()
    para.paragraph_format.space_before = _pt(tokens.spacing.sm)
    para.paragraph_format.space_after = _pt(tokens.spacing.sm)
    _paragraph_border(para, edge="bottom", color=tokens.palette.border, size=6, space=1)


def _new_list_numbering(document: Any, style_name: str = "List Number") -> int | None:
    """为一段有序列表新建独立 ``w:num``（编号从 1 重新开始）。

    Word 的「List Number」样式默认共用一个 numId，于是第二段列表会接着上一段
    继续数（4/5/6）。这里复制 abstractNum 引用并加 ``startOverride``，
    让每段列表自己数自己的 —— 这件事不该由模型手工绕过。
    """

    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    try:
        numbering = document.part.numbering_part.element
    except (AttributeError, KeyError, NotImplementedError):
        return None
    style = document.styles[style_name]
    ppr = style.element.pPr
    numpr = ppr.find(qn("w:numPr")) if ppr is not None else None
    if numpr is None:
        return None
    num_id_el = numpr.find(qn("w:numId"))
    if num_id_el is None:
        return None
    try:
        base_id = int(num_id_el.get(qn("w:val")))
    except (TypeError, ValueError):
        return None
    nums = numbering.findall(qn("w:num"))
    base = next((node for node in nums if node.get(qn("w:numId")) == str(base_id)), None)
    if base is None:
        return None
    abstract = base.find(qn("w:abstractNumId"))
    if abstract is None:
        return None
    abstract_id = abstract.get(qn("w:val"))

    existing = []
    for node in nums:
        try:
            existing.append(int(node.get(qn("w:numId"))))
        except (TypeError, ValueError):
            continue
    new_id = (max(existing) + 1) if existing else 1

    num = OxmlElement("w:num")
    num.set(qn("w:numId"), str(new_id))
    abstract_el = OxmlElement("w:abstractNumId")
    abstract_el.set(qn("w:val"), str(abstract_id))
    num.append(abstract_el)
    override = OxmlElement("w:lvlOverride")
    override.set(qn("w:ilvl"), "0")
    start = OxmlElement("w:startOverride")
    start.set(qn("w:val"), "1")
    override.append(start)
    num.append(override)
    numbering.append(num)
    return new_id


def _set_paragraph_numbering(paragraph: Any, num_id: int | None) -> None:
    """把段落绑定到指定 numId（``numPr`` 按 OOXML 顺序插在 pStyle 之后）。"""

    if not num_id:
        return
    from docx.oxml import OxmlElement
    from docx.oxml.ns import qn

    ppr = paragraph._p.get_or_add_pPr()
    numpr = ppr.find(qn("w:numPr"))
    if numpr is None:
        numpr = OxmlElement("w:numPr")
        ppr.insert(1 if ppr.find(qn("w:pStyle")) is not None else 0, numpr)
    ilvl = numpr.find(qn("w:ilvl"))
    if ilvl is None:
        ilvl = OxmlElement("w:ilvl")
        numpr.insert(0, ilvl)
    ilvl.set(qn("w:val"), "0")
    num_id_el = numpr.find(qn("w:numId"))
    if num_id_el is None:
        num_id_el = OxmlElement("w:numId")
        numpr.append(num_id_el)
    num_id_el.set(qn("w:val"), str(num_id))


def write_docx(
    spec: dict[str, Any],
    blocks: list[Block],
    tokens: DesignTokens,
    out_path: Path,
    work_dir: Path,
) -> dict[str, Any]:
    """生成 docx，返回结构读数（段落/表格/图片/字符数）。"""

    docx = _require_docx()
    from docx.shared import Pt

    document = docx.Document()
    _page_setup(document, tokens)
    _setup_styles(document, tokens)
    _add_header_footer(document, spec, tokens)

    if spec.get("titlePage", True):
        _add_title_page(document, spec, tokens)

    entries = _heading_entries(blocks)
    stats: dict[str, Any] = {
        "paragraphs": 0,
        "tables": 0,
        "tableRows": 0,
        "images": 0,
        "charts": 0,
        "callouts": 0,
        "words": 0,
    }

    for block in blocks:
        if block.kind == "heading":
            paragraph = document.add_heading(level=block.level)
            _add_runs(
                paragraph,
                block.text,
                tokens,
                size={1: tokens.type_scale.h1 * 1.9, 2: tokens.type_scale.h1, 3: tokens.type_scale.h2, 4: tokens.type_scale.h3}[block.level],
                color=tokens.palette.primary if block.level <= 2 else tokens.palette.ink,
            )
            for run in paragraph.runs:
                run.font.bold = True
            stats["words"] += len(block.plain)
        elif block.kind == "paragraph":
            paragraph = document.add_paragraph()
            paragraph.paragraph_format.space_after = Pt(tokens.spacing.sm)
            _add_runs(
                paragraph,
                block.text,
                tokens,
                size=tokens.type_scale.body,
                color=tokens.palette.ink,
            )
            stats["paragraphs"] += 1
            stats["words"] += len(block.plain)
        elif block.kind == "list":
            style_name = "List Number" if block.ordered else "List Bullet"
            # 每段有序列表一个独立 numId：编号不接着上一段往下数。
            num_id = _new_list_numbering(document) if block.ordered else None
            for item in block.items:
                paragraph = document.add_paragraph(style=style_name)
                if num_id:
                    _set_paragraph_numbering(paragraph, num_id)
                _add_runs(
                    paragraph,
                    item,
                    tokens,
                    size=tokens.type_scale.body,
                    color=tokens.palette.ink,
                )
                stats["words"] += len(item)
            stats["paragraphs"] += len(block.items)
        elif block.kind == "table":
            stats["tables"] += _add_table(document, block, tokens)
            stats["tableRows"] += len(block.rows)
            for row in block.rows:
                stats["words"] += sum(len(cell) for cell in row)
        elif block.kind == "image":
            _add_image(document, block, tokens)
            stats["images"] += 1
        elif block.kind == "chart":
            _add_chart(document, block, tokens, work_dir)
            stats["charts"] += 1
        elif block.kind == "callout":
            _add_callout(document, block, tokens)
            stats["callouts"] += 1
            stats["words"] += len(block.plain)
        elif block.kind == "quote":
            _add_quote(document, block, tokens)
            stats["words"] += len(block.plain)
        elif block.kind == "metric":
            _add_metric(document, block, tokens)
            stats["tables"] += 1
        elif block.kind == "divider":
            _add_divider(document, tokens)
        elif block.kind == "pagebreak":
            document.add_page_break()
        elif block.kind == "toc":
            _add_toc(document, entries, tokens)

    started = _dt.datetime.now()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    try:
        document.save(str(out_path))
    except OSError as exc:
        raise OfficeRenderError(
            CODE_WRITE_FAILED,
            f"写文件失败：{exc}",
            remedy="确认输出目录存在且没有被 WPS/Word 占用",
            details={"path": str(out_path)},
        ) from exc
    del started
    metrics = dict(stats)
    # 文件里真实存在的 w:tbl 数（含指标卡、提示框这类版式表格），
    # 与「正文表格数 tables」分开报，避免读数和用户在 Word 里数到的对不上。
    metrics["tablesInFile"] = len(document.tables)
    metrics["estimatedPages"] = _estimate_pages(
        stats, tokens, has_title_page=bool(spec.get("titlePage", True))
    )
    metrics["estimatedPagesBasis"] = "按版心容量估算（不含 Word 实际分页）"
    metrics["styles"] = ["Heading 1", "Heading 2", "Heading 3", "Heading 4", "List Bullet", "List Number"]
    return metrics


def _estimate_pages(stats: dict[str, Any], tokens: DesignTokens, *, has_title_page: bool) -> int:
    """按版心容量估页数（含表格、图表占位）。

    这是**估算**，不是排版结果 —— 真实页数只能由 Word/WPS 排版后得出。
    估算只用于「这是 3 页的备忘还是 20 页的方案」这种量级判断，
    口径写在返回值旁边的 ``estimatedPagesBasis`` 里，不假装是实测。
    """

    body = tokens.type_scale.body
    content_width_pt = 6.27 * 72
    content_height_pt = 9.94 * 72
    chars_per_line = max(12, int(content_width_pt / (body * 1.02)))
    lines_per_page = max(10, int(content_height_pt / (body * tokens.type_scale.line_spacing)))

    text_lines = stats.get("words", 0) / chars_per_line
    table_lines = stats.get("tableRows", 0) * 1.6 + stats.get("tables", 0) * 1.2
    chart_lines = stats.get("charts", 0) * 22
    image_lines = stats.get("images", 0) * 20
    quote_lines = stats.get("callouts", 0) * 2.4

    body_lines = text_lines + table_lines + chart_lines + image_lines + quote_lines
    pages = body_lines / lines_per_page
    return max(1, int(round(pages + (2 if has_title_page else 0) + 0.45)))
