"""Manifest-free deck acceptance: open any .pptx and prove whether it is shippable.

The scene audit in ``audit.py`` measures a rendered PDF against the design manifest
that produced it. That only works for decks this repository generated. This module
tests the file itself, so an agent-written or human-edited deck goes through the same
gate:

* ``text_overflow``          text cannot fit its own shape at its own font size
* ``blank_slide``            slide carries no content (file level and rendered level)
* ``placeholder_residue``    "Click to add title" / ``{{...}}`` / TODO left in the file
* ``low_resolution_image``   picture is stretched more than 1.25x its native pixels
* ``out_of_bounds``          shape leaves the slide canvas
* ``missing_text``           text present in the file never reached the render

Static checks need no Office install. ``render=True`` adds WPS/LibreOffice PDF output
and compares rendered ink against the file, which is what catches "looks fine in XML,
broken on screen".
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import pymupdf
from PIL import Image
from pptx import Presentation
from pptx.enum.shapes import MSO_SHAPE_TYPE

from ooxml_common import artifact, validate_ooxml
from ppt_quality.fonts import FontResolver
from ppt_quality.text_layout import wrap_text

EMU_PER_POINT = 12_700
EMU_PER_INCH = 914_400
RENDER_DPI = 144
MAX_IMAGE_UPSCALE = 1.25
MIN_INK_RATIO = 0.005
OVERFLOW_TOLERANCE_PX = 2.0
RENDERED_OVERFLOW_TOLERANCE_PT = 1.0

PLACEHOLDER_PATTERNS = (
    "单击此处添加",
    "点击此处添加",
    "单击此处编辑",
    "在此处添加",
    "点击输入",
    "click to add",
    "click to edit",
    "type here",
    "lorem ipsum",
    "todo",
    "tbd",
    "待补充",
    "待填写",
    "此处输入",
    "{{",
    "}}",
)
BLOCKING_TYPES = {
    "text_overflow",
    "text_overflow_rendered",
    "missing_text",
    "blank_slide",
    "placeholder_residue",
    "low_resolution_image",
    "out_of_bounds",
    "render_page_mismatch",
}


def _px(value: int | float, dpi: int = RENDER_DPI) -> float:
    return float(value) / EMU_PER_INCH * dpi


def _pt(value: int | float) -> float:
    return float(value) / EMU_PER_POINT


def _text_key(value: str) -> str:
    return "".join(value.split()).casefold()


def _issue(
    issues: list[dict[str, Any]],
    issue_type: str,
    slide_index: int,
    slide_name: str,
    **detail: Any,
) -> None:
    issues.append(
        {
            "type": issue_type,
            "blocking": issue_type in BLOCKING_TYPES,
            "slide_index": slide_index,
            "slide_name": slide_name,
            **detail,
        }
    )


def _frame_metrics(shape: Any) -> tuple[float, float]:
    frame = shape.text_frame
    width = _px(shape.width - frame.margin_left - frame.margin_right)
    height = _px(shape.height - frame.margin_top - frame.margin_bottom)
    return max(1.0, width), max(1.0, height)


def _paragraph_size(paragraph: Any) -> float:
    sizes = [
        float(run.font.size.pt)
        for run in paragraph.runs
        if run.font.size is not None
    ]
    if sizes:
        return max(sizes)
    if paragraph.font.size is not None:
        return float(paragraph.font.size.pt)
    return 18.0


def _paragraph_font(paragraph: Any) -> str:
    for run in paragraph.runs:
        if run.font.name:
            return str(run.font.name)
    if paragraph.font.name:
        return str(paragraph.font.name)
    return "Microsoft YaHei"


def _required_height(
    frame: Any,
    width_px: float,
    resolver: FontResolver,
) -> tuple[float, list[str]]:
    required = 0.0
    rendered_lines: list[str] = []
    for paragraph in frame.paragraphs:
        text = paragraph.text
        if not text.strip():
            required += _paragraph_size(paragraph) * RENDER_DPI / 72 * 1.2
            continue
        size_pt = _paragraph_size(paragraph)
        size_px = max(1, round(size_pt * RENDER_DPI / 72))
        choice = resolver.resolve(_paragraph_font(paragraph))
        lines = wrap_text(text, choice, size_px, int(width_px), resolver=resolver)
        rendered_lines.extend(lines)
        font = resolver.load(choice, size_px)
        ascent, descent = font.getmetrics()
        line_height = math.ceil((ascent + descent) * 1.2)
        spacing = paragraph.line_spacing
        if isinstance(spacing, float) and spacing > 0:
            line_height = line_height * spacing
        elif spacing is not None and hasattr(spacing, "pt"):
            line_height = spacing.pt * RENDER_DPI / 72
        required += line_height * len(lines)
        for space in (paragraph.space_before, paragraph.space_after):
            if space is not None:
                required += space.pt * RENDER_DPI / 72
    return required, rendered_lines


def _shape_text(shape: Any) -> str:
    if getattr(shape, "has_text_frame", False):
        return shape.text_frame.text
    if getattr(shape, "has_table", False):
        return "\n".join(
            "\t".join(cell.text for cell in row.cells) for row in shape.table.rows
        )
    return ""


def _iter_shapes(shapes: Any):
    for shape in shapes:
        yield shape
        if shape.shape_type == MSO_SHAPE_TYPE.GROUP:
            yield from _iter_shapes(shape.shapes)


def _static_checks(document: Presentation) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    issues: list[dict[str, Any]] = []
    slides: list[dict[str, Any]] = []
    resolver = FontResolver()
    for slide_index, slide in enumerate(document.slides):
        slide_name = f"slide-{slide_index + 1:02d}"
        detail: dict[str, Any] = {
            "slide_index": slide_index,
            "slide_name": slide_name,
            "text_shapes": 0,
            "picture_count": 0,
            "max_overflow_px": 0.0,
        }
        slides.append(detail)
        content = False
        for shape in _iter_shapes(slide.shapes):
            text = _shape_text(shape)
            stripped = text.strip()
            if len(stripped) >= 6:
                content = True
            if getattr(shape, "has_table", False):
                content = True
            if shape.shape_type in (MSO_SHAPE_TYPE.PICTURE, MSO_SHAPE_TYPE.CHART):
                content = True
            if shape.shape_type == MSO_SHAPE_TYPE.PICTURE:
                detail["picture_count"] += 1
                native_width, native_height = shape.image.size
                factor = max(
                    _px(shape.width) / max(1, native_width),
                    _px(shape.height) / max(1, native_height),
                )
                if factor > MAX_IMAGE_UPSCALE:
                    _issue(
                        issues,
                        "low_resolution_image",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        native_px=[native_width, native_height],
                        displayed_px=[round(_px(shape.width), 1), round(_px(shape.height), 1)],
                        upscale_factor=round(factor, 3),
                        limit=MAX_IMAGE_UPSCALE,
                    )
            for pattern in PLACEHOLDER_PATTERNS:
                if pattern in stripped.casefold():
                    _issue(
                        issues,
                        "placeholder_residue",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        pattern=pattern,
                        text=stripped[:80],
                    )
                    break
            if shape.left is not None and shape.top is not None:
                outside = {
                    "left": max(0.0, -_pt(shape.left)),
                    "top": max(0.0, -_pt(shape.top)),
                    "right": max(0.0, _pt(shape.left + shape.width) - _pt(document.slide_width)),
                    "bottom": max(0.0, _pt(shape.top + shape.height) - _pt(document.slide_height)),
                }
                if max(outside.values()) > 1.0:
                    _issue(
                        issues,
                        "out_of_bounds",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        outside_pt={key: round(value, 2) for key, value in outside.items()},
                    )
            if not getattr(shape, "has_text_frame", False):
                continue
            frame = shape.text_frame
            if not frame.text.strip():
                continue
            detail["text_shapes"] += 1
            width_px, height_px = _frame_metrics(shape)
            if frame.word_wrap is False:
                size_pt = max((_paragraph_size(p) for p in frame.paragraphs), default=18.0)
                choice = resolver.resolve(_paragraph_font(frame.paragraphs[0]))
                font = resolver.load(choice, max(1, round(size_pt * RENDER_DPI / 72)))
                single_line = max(
                    float(font.getlength(paragraph.text)) for paragraph in frame.paragraphs
                )
                if single_line - width_px > OVERFLOW_TOLERANCE_PX:
                    _issue(
                        issues,
                        "text_overflow",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        axis="horizontal",
                        overflow_px=round(single_line - width_px, 2),
                        text=frame.text[:60],
                    )
                continue
            required, lines = _required_height(frame, width_px, resolver)
            overflow = required - height_px
            if overflow > OVERFLOW_TOLERANCE_PX:
                detail["max_overflow_px"] = max(detail["max_overflow_px"], round(overflow, 2))
                _issue(
                    issues,
                    "text_overflow",
                    slide_index,
                    slide_name,
                    shape_name=shape.name,
                    axis="vertical",
                    overflow_px=round(overflow, 2),
                    box_height_px=round(height_px, 1),
                    required_height_px=round(required, 1),
                    line_count=len(lines),
                    text=frame.text[:60],
                )
        if not content:
            _issue(issues, "blank_slide", slide_index, slide_name, reason="文件里没有可读内容")
    return issues, slides


def _spans(page: pymupdf.Page) -> list[dict[str, Any]]:
    spans: list[dict[str, Any]] = []
    for block in page.get_text("dict", sort=True).get("blocks", []):
        if block.get("type") != 0:
            continue
        for line in block.get("lines", []):
            for span in line.get("spans", []):
                text = str(span.get("text") or "")
                if not text:
                    continue
                spans.append(
                    {
                        "text": text,
                        "key": _text_key(text),
                        "bbox": [float(value) for value in span["bbox"]],
                    }
                )
    return spans


def _rect_distance(first: list[float], second: list[float]) -> float:
    dx = max(first[0] - second[2], second[0] - first[2], 0.0)
    dy = max(first[1] - second[3], second[1] - first[3], 0.0)
    return math.hypot(dx, dy)


def _overlaps(first: list[float], second: list[float]) -> bool:
    return not (
        first[2] < second[0]
        or second[2] < first[0]
        or first[3] < second[1]
        or second[3] < first[1]
    )


def _expand(bbox: list[float], pad: float) -> list[float]:
    return [bbox[0] - pad, bbox[1] - pad, bbox[2] + pad, bbox[3] + pad]


def _key_matches(span_key: str, targets: list[str]) -> bool:
    """A rendered line is usually a fragment of the paragraph it came from.

    So fragments are valid matches, but only once they are long enough to be
    distinctive: a 10-character date is a substring of half the page.
    """
    if not span_key:
        return False
    for target in targets:
        if not target:
            continue
        if span_key == target:
            return True
        if len(span_key) >= 8 and span_key in target:
            return True
        if len(target) >= 8 and target in span_key:
            return True
    return False


def _matched_spans(
    spans: list[dict[str, Any]],
    targets: list[str],
    box_pt: list[float],
) -> list[dict[str, Any]]:
    """Pick the text cluster that belongs to this shape.

    Two traps: a short span (a date, a number) is a substring of many unrelated
    paragraphs, and the same wording can legitimately appear twice on a page. So the
    seed must be a distinctive match, and the cluster anchored nearest the shape.

    Growth is deliberately looser: a wrapped line can be a 3-character tail
    ("件能不能打开。") that no distinctive-match rule would ever accept, yet it is
    the very line that proves the text spilled out. Once seeded, absorb any
    neighbouring span whose text is a fragment of this shape's own text.
    """
    candidates = [span for span in spans if _key_matches(span["key"], targets)]
    if not candidates:
        return []
    anchored = [span for span in candidates if _overlaps(_expand(span["bbox"], 10.0), box_pt)]
    if not anchored:
        nearest = min(candidates, key=lambda span: _rect_distance(span["bbox"], box_pt))
        if _rect_distance(nearest["bbox"], box_pt) > 120.0:
            return []
        anchored = [nearest]
    seed = min(anchored, key=lambda span: _rect_distance(span["bbox"], box_pt))
    related = [
        span
        for span in spans
        if len(span["key"]) >= 2 and any(span["key"] in target for target in targets)
    ]
    cluster = [seed]
    growing = True
    while growing:
        growing = False
        bounds = [
            min(span["bbox"][0] for span in cluster),
            min(span["bbox"][1] for span in cluster),
            max(span["bbox"][2] for span in cluster),
            max(span["bbox"][3] for span in cluster),
        ]
        for span in related:
            if span in cluster:
                continue
            if _overlaps(_expand(span["bbox"], 14.0), bounds):
                cluster.append(span)
                growing = True
    return cluster


def _ink_ratio(image_path: Path) -> float:
    with Image.open(image_path) as opened:
        image = opened.convert("RGB").resize((480, 270))
    data = image.tobytes()
    counts: dict[tuple[int, int, int], int] = {}
    pixels = [
        (data[index], data[index + 1], data[index + 2])
        for index in range(0, len(data), 3)
    ]
    for pixel in pixels:
        counts[pixel] = counts.get(pixel, 0) + 1
    background = max(counts, key=counts.get)
    ink = sum(
        1
        for pixel in pixels
        if max(abs(pixel[index] - background[index]) for index in range(3)) > 12
    )
    return ink / len(pixels)


def _rendered_checks(
    document: Presentation,
    pdf_path: Path,
    render_dir: Path,
    issues: list[dict[str, Any]],
) -> dict[str, Any]:
    from ppt_quality.render import render_pdf_pages

    images = render_pdf_pages(pdf_path, render_dir, dpi=RENDER_DPI)
    with pymupdf.open(pdf_path) as pdf:
        page_count = len(pdf)
        if page_count != len(document.slides):
            _issue(
                issues,
                "render_page_mismatch",
                0,
                "deck",
                pdf_pages=page_count,
                pptx_slides=len(document.slides),
            )
        for slide_index, slide in enumerate(document.slides):
            slide_name = f"slide-{slide_index + 1:02d}"
            if slide_index >= page_count:
                continue
            page = pdf[slide_index]
            spans = _spans(page)
            page_key = "".join(span["key"] for span in spans)
            for shape in _iter_shapes(slide.shapes):
                if not getattr(shape, "has_text_frame", False):
                    continue
                text = shape.text_frame.text.strip()
                key = _text_key(text)
                if len(key) < 2:
                    continue
                paragraph_keys = [
                    _text_key(paragraph.text)
                    for paragraph in shape.text_frame.paragraphs
                    if len(_text_key(paragraph.text)) >= 3
                ]
                resolved = key in page_key or bool(paragraph_keys)
                if resolved and key not in page_key and not all(
                    paragraph_key in page_key for paragraph_key in paragraph_keys
                ):
                    resolved = False
                if not resolved:
                    _issue(
                        issues,
                        "missing_text",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        text=text[:60],
                    )
                    continue
                box_pt = [
                    _pt(shape.left),
                    _pt(shape.top),
                    _pt(shape.left + shape.width),
                    _pt(shape.top + shape.height),
                ]
                paragraph_keys = [
                    _text_key(paragraph.text)
                    for paragraph in shape.text_frame.paragraphs
                    if len(_text_key(paragraph.text)) >= 4
                ]
                matched = _matched_spans(spans, [key, *paragraph_keys], box_pt)
                if not matched:
                    continue
                actual = [
                    min(span["bbox"][0] for span in matched),
                    min(span["bbox"][1] for span in matched),
                    max(span["bbox"][2] for span in matched),
                    max(span["bbox"][3] for span in matched),
                ]
                overflow = max(
                    box_pt[0] - actual[0],
                    box_pt[1] - actual[1],
                    actual[2] - box_pt[2],
                    actual[3] - box_pt[3],
                )
                if overflow > RENDERED_OVERFLOW_TOLERANCE_PT:
                    _issue(
                        issues,
                        "text_overflow_rendered",
                        slide_index,
                        slide_name,
                        shape_name=shape.name,
                        overflow_pt=round(overflow, 2),
                        shape_box_pt=[round(value, 1) for value in box_pt],
                        text_box_pt=[round(value, 1) for value in actual],
                        text=text[:60],
                    )
    for index, image_path in enumerate(images):
        ratio = _ink_ratio(image_path)
        if ratio < MIN_INK_RATIO:
            _issue(
                issues,
                "blank_slide",
                index,
                f"slide-{index + 1:02d}",
                reason="渲染后墨迹覆盖率过低",
                ink_ratio=round(ratio, 5),
                image=str(image_path),
            )
    return {"pages": len(images), "render_dir": str(render_dir)}


def _summarize(issues: list[dict[str, Any]], slide_count: int) -> dict[str, Any]:
    by_type: dict[str, int] = {}
    for issue in issues:
        by_type[issue["type"]] = by_type.get(issue["type"], 0) + 1
    blocking = [issue for issue in issues if issue["blocking"]]
    return {
        "slide_count": slide_count,
        "issue_count": len(issues),
        "blocking_issue_count": len(blocking),
        "by_type": by_type,
        "passed": not blocking,
    }


def check_pptx(
    pptx_path: Path | str,
    *,
    render: bool = True,
    output_dir: Path | str | None = None,
) -> dict[str, Any]:
    path = validate_ooxml(str(pptx_path), "ppt")
    document = Presentation(str(path))
    issues, slides = _static_checks(document)
    rendered: dict[str, Any] | None = None
    result_dir = Path(output_dir).resolve() if output_dir else None
    if render:
        from ppt_quality.render import render_presentation_with_wps

        render_dir = (result_dir or path.parent) / "render"
        pdf_path, _images = render_presentation_with_wps(path, render_dir)
        rendered = _rendered_checks(document, pdf_path, render_dir, issues)
        rendered["pdf"] = str(pdf_path)
    summary = _summarize(issues, len(document.slides))
    report = {
        "checked_file": artifact(path),
        "render": render,
        "static": {"slides": slides},
        "rendered": rendered,
        "issues": issues,
        "summary": summary,
        "thresholds": {
            "max_image_upscale": MAX_IMAGE_UPSCALE,
            "min_ink_ratio": MIN_INK_RATIO,
            "overflow_tolerance_px": OVERFLOW_TOLERANCE_PX,
            "rendered_overflow_tolerance_pt": RENDERED_OVERFLOW_TOLERANCE_PT,
        },
    }
    if result_dir is not None:
        result_dir.mkdir(parents=True, exist_ok=True)
        (result_dir / "check.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
        )
    return report
