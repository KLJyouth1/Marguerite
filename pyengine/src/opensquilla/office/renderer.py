"""渲染入口：一份 spec → 一个真实文件 + 结构读数。

分工：本模块只管「校验 spec、选模板、解析字体、分派写入器、统计读数」，
具体版式在 :mod:`opensquilla.office.docx_writer` / ``xlsx_writer`` / ``pptx_writer``。
"""

from __future__ import annotations

import datetime as _dt
import re
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from opensquilla.office.blocks import Block, parse_blocks, plain_text
from opensquilla.office.errors import (
    CODE_EMPTY_CONTENT,
    CODE_INVALID_SPEC,
    CODE_UNSUPPORTED_FORMAT,
    OfficeRenderError,
)
from opensquilla.office.templates import resolve_template
from opensquilla.office.tokens import DesignTokens, resolve_typography

#: 支持的输出格式。
FORMATS = ("docx", "pptx", "xlsx")
#: 扩展名 → 格式。
_EXT_FORMAT = {"docx": "docx", "pptx": "pptx", "xlsx": "xlsx"}
_SLUG_RE = re.compile(r"[^\w\u4e00-\u9fff-]+", re.UNICODE)


@dataclass
class RenderResult:
    """一次生成的结果。``path`` 是绝对路径，``metrics`` 是结构读数。"""

    ok: bool
    format: str
    template: str
    path: str
    bytes: int
    elapsed_ms: int
    metrics: dict[str, Any] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)
    title: str = ""

    def to_payload(self) -> dict[str, Any]:
        return {
            "ok": True,
            "format": self.format,
            "template": self.template,
            "path": self.path,
            "name": Path(self.path).name,
            "bytes": self.bytes,
            "elapsedMs": self.elapsed_ms,
            "title": self.title,
            "metrics": self.metrics,
            "warnings": self.warnings,
        }


def _normalise_format(spec: dict[str, Any]) -> str:
    raw = str(spec.get("format") or "").strip().lower().lstrip(".")
    if raw in _EXT_FORMAT:
        return _EXT_FORMAT[raw]
    filename = str(spec.get("filename") or "").strip()
    suffix = Path(filename).suffix.lower().lstrip(".") if filename else ""
    if suffix in _EXT_FORMAT:
        return _EXT_FORMAT[suffix]
    if raw:
        raise OfficeRenderError(
            CODE_UNSUPPORTED_FORMAT,
            f"不支持的格式「{raw}」",
            remedy=f"format 只能是 {' / '.join(FORMATS)}",
            details={"requested": raw},
        )
    raise OfficeRenderError(
        CODE_INVALID_SPEC,
        "缺少 format（docx / pptx / xlsx）",
        remedy='在请求里给 format: "pptx"',
    )


def _slug(title: str) -> str:
    cleaned = _SLUG_RE.sub("-", title).strip("-")
    return cleaned[:48] or "document"


def _default_filename(spec: dict[str, Any], fmt: str) -> str:
    title = str(spec.get("title") or "未命名").strip()
    stamp = _dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    return f"{_slug(title)}-{stamp}.{fmt}"


def _resolve_out_path(spec: dict[str, Any], fmt: str, out_dir: Path | None) -> Path:
    raw_dir = spec.get("outputDir")
    base = Path(str(raw_dir)).expanduser() if raw_dir else (out_dir or Path.cwd() / "outputs" / "office")
    if base.suffix.lower().lstrip(".") in _EXT_FORMAT:
        # outputDir 传成了一个文件路径：按它的父目录 + 文件名处理
        filename = spec.get("filename") or base.name
        base = base.parent
    else:
        filename = spec.get("filename")
    name = str(filename).strip() if filename else _default_filename(spec, fmt)
    if not name.lower().endswith(f".{fmt}"):
        name = f"{Path(name).stem or _slug(spec.get('title') or 'document')}.{fmt}"
    if Path(name).name != name:
        raise OfficeRenderError(
            CODE_INVALID_SPEC,
            f"filename 不能带目录：{name}",
            remedy="目录用 outputDir 指定，filename 只写文件名",
        )
    return base / name


def _validate_content(spec: dict[str, Any], fmt: str) -> None:
    if fmt == "docx":
        blocks = spec.get("blocks")
        if not isinstance(blocks, list) or not blocks:
            raise OfficeRenderError(
                CODE_EMPTY_CONTENT,
                "生成 Word 需要非空 blocks",
                remedy="给 blocks: [{type: 'heading', text: '...'}, ...]",
            )
    elif fmt == "pptx":
        slides = spec.get("slides")
        blocks = spec.get("blocks")
        if not (isinstance(slides, list) and slides) and not (isinstance(blocks, list) and blocks):
            raise OfficeRenderError(
                CODE_EMPTY_CONTENT,
                "生成 PPT 需要非空 slides 或 blocks",
                remedy="给 slides: [{layout: 'cover', title: '...'}, ...]",
            )
    elif fmt == "xlsx":
        sheets = spec.get("sheets")
        if not isinstance(sheets, list) or not sheets:
            raise OfficeRenderError(
                CODE_EMPTY_CONTENT,
                "生成 Excel 需要非空 sheets",
                remedy="给 sheets: [{name: '汇总', columns: [...], rows: [...]}]",
            )


def render(
    spec: dict[str, Any],
    *,
    out_dir: Path | None = None,
    work_dir: Path | None = None,
) -> RenderResult:
    """把 spec 生成成文件。

    Args:
        spec: 内容与格式（见模块文档）。
        out_dir: 未在 spec 里给 ``outputDir`` 时的输出目录。
        work_dir: 临时目录（图表 PNG 落在这里）。

    Raises:
        OfficeRenderError: 任何可解释的失败（不静默）。
    """

    if not isinstance(spec, dict):
        raise OfficeRenderError(
            CODE_INVALID_SPEC,
            "spec 必须是对象",
            remedy='传 {format: "pptx", template: "product-launch", slides: [...]}',
        )
    fmt = _normalise_format(spec)
    _validate_content(spec, fmt)
    template = resolve_template(spec.get("template"))
    tokens: DesignTokens = resolve_typography(template["tokens"])
    out_path = _resolve_out_path(spec, fmt, out_dir)

    staged_dir = work_dir or (out_path.parent / ".office-work")
    staged_dir.mkdir(parents=True, exist_ok=True)

    started = time.perf_counter()
    if fmt == "docx":
        from opensquilla.office.docx_writer import write_docx

        blocks = parse_blocks(spec.get("blocks"))
        metrics = write_docx(spec, blocks, tokens, out_path, staged_dir)
    elif fmt == "pptx":
        from opensquilla.office.pptx_writer import write_pptx

        metrics = write_pptx(spec, tokens, out_path, staged_dir)
    else:
        from opensquilla.office.xlsx_writer import write_xlsx

        metrics = write_xlsx(spec, tokens, out_path)
    elapsed_ms = int((time.perf_counter() - started) * 1000)

    if not out_path.is_file():
        raise OfficeRenderError(
            CODE_INVALID_SPEC,
            "生成流程结束但文件不存在",
            remedy="这是一个内部错误：写入器没有落盘，请把这条报给维护者",
            details={"path": str(out_path)},
        )

    warnings = list(tokens.warnings)
    theme_warning = metrics.pop("themeWarning", None)
    if theme_warning:
        warnings.append(str(theme_warning))
    metrics.pop("themePatched", None)

    # 清理图表中间产物，避免输出目录里出现一堆 chart_*.png
    if work_dir is None:
        for leftover in staged_dir.glob("*.png"):
            try:
                leftover.unlink()
            except OSError:
                pass
        try:
            staged_dir.rmdir()
        except OSError:
            pass

    return RenderResult(
        ok=True,
        format=fmt,
        template=template["id"],
        path=str(out_path.resolve()),
        bytes=out_path.stat().st_size,
        elapsed_ms=elapsed_ms,
        metrics=metrics,
        warnings=warnings,
        title=str(spec.get("title") or ""),
    )


def preview(spec: dict[str, Any]) -> dict[str, Any]:
    """只出结构预览，不落盘。

    预览刻意**不是**「渲染成图片」：本机没有排版引擎，任何「像素级预览」都是假象。
    这里给的是「这一页有哪些块、标题是什么、表格几行几列」的结构视图，配合前端的
    模板配色近似呈现；真版式以生成后的文件为准。
    """

    if not isinstance(spec, dict):
        raise OfficeRenderError(CODE_INVALID_SPEC, "spec 必须是对象")
    fmt = _normalise_format(spec)
    template = resolve_template(spec.get("template"))
    tokens: DesignTokens = resolve_typography(template["tokens"])
    warnings = list(tokens.warnings)
    _validate_content(spec, fmt)

    if fmt == "pptx":
        slides = _preview_slides(spec)
        return {
            "ok": True,
            "format": fmt,
            "template": template["id"],
            "title": str(spec.get("title") or ""),
            "warnings": warnings,
            "outline": {"kind": "slides", "slides": slides, "count": len(slides)},
        }
    if fmt == "docx":
        blocks = parse_blocks(spec.get("blocks"))
        outline = _preview_blocks(blocks)
        headings = [item for item in outline if item["kind"] == "heading"]
        return {
            "ok": True,
            "format": fmt,
            "template": template["id"],
            "title": str(spec.get("title") or ""),
            "warnings": warnings,
            "outline": {
                "kind": "blocks",
                "blocks": outline,
                "count": len(outline),
                "headings": headings,
            },
        }
    sheets = []
    from opensquilla.office.xlsx_writer import describe_sheet_layout

    for index, sheet in enumerate(spec.get("sheets") or []):
        layout = describe_sheet_layout(sheet, f"Sheet{index + 1}")
        rows = sheet.get("rows") or []
        formulas = sum(
            1
            for row in rows
            if isinstance(row, list)
            for cell in row
            if isinstance(cell, dict) and cell.get("formula")
        )
        sheets.append(
            {
                "name": layout["name"],
                "title": str(sheet.get("title") or ""),
                "columns": [column["title"] for column in layout["columns"]],
                # 表头结构与数据起始行：模型据此决定公式怎么写，而不是猜 B2 还是 B4。
                "headerRow": layout["headerRow"],
                "dataStartRow": layout["dataStartRow"],
                "dataEndRow": layout["dataEndRow"],
                "columnKeys": layout["columns"],
                "rows": len(rows),
                "sample": [
                    [_cell_text(cell) for cell in row]
                    for row in rows[:5]
                    if isinstance(row, list)
                ],
                "formulas": formulas,
                "charts": len(sheet.get("charts") or []),
                "conditionalFormats": len(sheet.get("conditionalFormats") or []),
            }
        )
    return {
        "ok": True,
        "format": fmt,
        "template": template["id"],
        "title": str(spec.get("title") or ""),
        "warnings": warnings,
        "outline": {
            "kind": "sheets",
            "sheets": sheets,
            "count": len(sheets),
            "formulaConvention": (
                "公式用 {row} 表示当前行号、{col:列键} 表示列字母；"
                "例如 ={col:revenue}{row}/{col:cost}{row}-1，生成器会绑定真实行。"
            ),
        },
    }


def _cell_text(cell: Any) -> str:
    if isinstance(cell, dict):
        if cell.get("formula"):
            return str(cell["formula"])
        return "" if cell.get("value") is None else str(cell["value"])
    return "" if cell is None else str(cell)


def _preview_blocks(blocks: list[Block]) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = []
    for block in blocks:
        if block.kind == "heading":
            items.append({"kind": "heading", "level": block.level, "text": block.plain})
        elif block.kind == "paragraph":
            items.append({"kind": "paragraph", "text": block.plain[:120], "chars": len(block.plain)})
        elif block.kind == "list":
            items.append({"kind": "list", "ordered": block.ordered, "count": len(block.items), "items": [plain_text(i) for i in block.items[:8]]})
        elif block.kind == "table":
            items.append(
                {
                    "kind": "table",
                    "rows": len(block.rows),
                    "columns": block.column_count,
                    "head": block.rows[0] if block.rows else [],
                }
            )
        elif block.kind == "image":
            items.append({"kind": "image", "path": block.path, "caption": block.caption or block.alt})
        elif block.kind == "chart":
            items.append(
                {
                    "kind": "chart",
                    "chartType": block.chart_type,
                    "title": block.chart_title,
                    "categories": block.categories,
                    "series": [{"name": s["name"], "values": s["values"]} for s in block.series],
                }
            )
        elif block.kind == "metric":
            items.append({"kind": "metric", "items": block.metrics})
        elif block.kind == "callout":
            items.append({"kind": "callout", "tone": block.tone, "text": block.plain[:160]})
        elif block.kind == "quote":
            items.append({"kind": "quote", "text": block.plain[:200]})
        elif block.kind == "toc":
            items.append({"kind": "toc"})
        elif block.kind == "divider":
            items.append({"kind": "divider"})
        elif block.kind == "pagebreak":
            items.append({"kind": "pagebreak"})
    return items


def _preview_slides(spec: dict[str, Any]) -> list[dict[str, Any]]:
    raw_slides = spec.get("slides")
    if isinstance(raw_slides, list) and raw_slides:
        plan: list[dict[str, Any]] = []
        for index, raw in enumerate(raw_slides):
            if not isinstance(raw, dict):
                raise OfficeRenderError(CODE_INVALID_SPEC, f"第 {index + 1} 页不是对象")
            blocks = parse_blocks(raw.get("blocks")) if raw.get("blocks") else []
            plan.append(
                {
                    "index": index + 1,
                    "layout": str(raw.get("layout") or "bullets"),
                    "title": str(raw.get("title") or ""),
                    "subtitle": str(raw.get("subtitle") or ""),
                    "eyebrow": str(raw.get("eyebrow") or ""),
                    "blocks": _preview_blocks(blocks),
                    "notes": str(raw.get("notes") or ""),
                }
            )
        return plan

    blocks = parse_blocks(spec.get("blocks"))
    slides: list[dict[str, Any]] = [
        {"index": 1, "layout": "cover", "title": str(spec.get("title") or ""), "subtitle": str(spec.get("subtitle") or ""), "blocks": [], "notes": "", "eyebrow": str(spec.get("eyebrow") or "")}
    ]
    current: dict[str, Any] | None = None
    for block in blocks:
        if block.kind == "heading" and block.level == 1:
            current = {"index": len(slides) + 1, "layout": "bullets", "title": block.plain, "subtitle": "", "eyebrow": "", "blocks": [], "notes": ""}
            slides.append(current)
            continue
        if current is None:
            current = {"index": len(slides) + 1, "layout": "bullets", "title": str(spec.get("title") or ""), "subtitle": "", "eyebrow": "", "blocks": [], "notes": ""}
            slides.append(current)
        current["blocks"].append(_preview_blocks([block])[0])
    slides.append({"index": len(slides) + 1, "layout": "end", "title": "谢谢", "subtitle": "", "eyebrow": "", "blocks": [], "notes": ""})
    return slides


__all__ = ["FORMATS", "RenderResult", "preview", "render"]
