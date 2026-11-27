"""PPTX 产物的可执行验收检查器。

用 `python-pptx` 读真实文本框几何与字号，按字符宽度估算是否溢出 —— 不需要
PowerPoint，也不依赖渲染截图。估算方法刻意保守（CJK 按 1.0em、ASCII 按 0.52em），
误报交给对抗式双评审用字体度量驳回。
"""

from __future__ import annotations

import re
import time
from pathlib import Path
from typing import Any

from ..report import (
    STATUS_FAIL,
    STATUS_PASS,
    CheckerResult,
    CheckRun,
    Finding,
    NotChecked,
)

KIND = "pptx"

PPTX_CHECKS: tuple[str, ...] = (
    "pptx.readable",
    "pptx.empty_slide",
    "pptx.text_overflow",
    "pptx.placeholder_copy",
    "pptx.empty_placeholder",
    "pptx.image_low_res",
    "pptx.offslide",
    "pptx.broken_image",
)

EMU_PER_POINT = 12_700
EMU_PER_INCH = 914_400
# 96 DPI 是屏幕基准：图片像素应按这个密度铺满形状，放大超过 25% 就会明显糊。
_SCREEN_DPI = 96
_MAX_UPSCALE = 1.25
_OVERFLOW_TOLERANCE_PT = 2.0

_PLACEHOLDER_PATTERNS: tuple[tuple[re.Pattern[str], str], ...] = (
    (re.compile(r"\{\{.*?\}\}", re.S), "未替换的模板占位符 {{...}}"),
    (re.compile(r"<%=?.*?%>", re.S), "未替换的模板占位符 <%...%>"),
    (re.compile(r"\bTODO\b"), "TODO 未完成标记"),
    (re.compile(r"\bFIXME\b"), "FIXME 未修复标记"),
    (re.compile(r"\bTBD\b"), "TBD 待定标记"),
    (re.compile(r"\bXXX\b"), "XXX 占位符"),
    (re.compile(r"lorem\s+ipsum", re.I), "Lorem ipsum 占位文案"),
    (re.compile(r"点击(?:此处)?添加|Click to add", re.I), "编辑器占位提示"),
    (re.compile(r"待补充|待填写|待完善|此处填写"), "中文占位文案"),
)


def _all_not_checked(reason: str) -> CheckerResult:
    return CheckerResult(
        not_checked=[NotChecked(check_id=check, reason=reason) for check in PPTX_CHECKS],
        meta={"kind": KIND, "degraded": reason},
    )


def _is_wide(ch: str) -> bool:
    code = ord(ch)
    return (
        0x1100 <= code <= 0x115F
        or 0x2E80 <= code <= 0xA4CF
        or 0xAC00 <= code <= 0xD7A3
        or 0xF900 <= code <= 0xFAFF
        or 0xFE30 <= code <= 0xFE4F
        or 0xFF00 <= code <= 0xFF60
        or 0xFFE0 <= code <= 0xFFE6
    )


def _tokenize(text: str) -> list[str]:
    """CJK 按单字断行，ASCII 按词断行 —— 与浏览器的换行行为近似。"""
    tokens: list[str] = []
    buf: list[str] = []
    for ch in text:
        if _is_wide(ch) or ch.isspace():
            if buf:
                tokens.append("".join(buf))
                buf = []
            tokens.append(ch)
        else:
            buf.append(ch)
    if buf:
        tokens.append("".join(buf))
    return tokens


def _token_width_pt(token: str, size_pt: float) -> float:
    if token.isspace():
        return size_pt * 0.28
    if all(_is_wide(ch) for ch in token):
        return size_pt * len(token)
    return size_pt * 0.52 * len(token)


def _text_width_pt(text: str, size_pt: float) -> float:
    return sum(_token_width_pt(token, size_pt) for token in _tokenize(text))


def _wrap_line_count(text: str, avail_pt: float, size_pt: float) -> int:
    if not text:
        return 0
    if avail_pt <= 0:
        return 1
    lines = 1
    current = 0.0
    for token in _tokenize(text):
        width = _token_width_pt(token, size_pt)
        if current + width > avail_pt and current > 0:
            lines += 1
            current = 0.0
            if token.isspace():
                continue
        # 单个超长 token（无空格长串）会被强制折断
        while width > avail_pt and avail_pt > 0:
            lines += 1
            width -= avail_pt
        current += width
    return lines


def _line_height_pt(paragraph: Any, size_pt: float) -> float:
    spacing = getattr(paragraph, "line_spacing", None)
    if spacing is None:
        return size_pt * 1.2
    if isinstance(spacing, float):
        return size_pt * 1.2 * spacing
    try:
        return float(spacing) / EMU_PER_POINT
    except (TypeError, ValueError):
        return size_pt * 1.2


def _space_pt(value: Any) -> float:
    if value is None:
        return 0.0
    try:
        return float(value) / EMU_PER_POINT
    except (TypeError, ValueError):
        return 0.0


def _paragraph_size(paragraph: Any, default_pt: float) -> float:
    for run in getattr(paragraph, "runs", []):
        size = getattr(run.font, "size", None)
        if size is not None:
            try:
                return float(size) / EMU_PER_POINT
            except (TypeError, ValueError):
                continue
    size = getattr(paragraph.font, "size", None)
    if size is not None:
        try:
            return float(size) / EMU_PER_POINT
        except (TypeError, ValueError):
            pass
    return default_pt


def _has_shrink_autofit(text_frame: Any) -> bool:
    """PowerPoint 的「溢出时缩小文字」会改变最终字号，溢出估算需要降级。"""
    try:
        from pptx.enum.text import MSO_AUTO_SIZE

        if text_frame.auto_size == MSO_AUTO_SIZE.TEXT_TO_FIT_SHAPE:
            return True
    except Exception:  # pragma: no cover - 枚举缺失时退回 XML 判断
        pass
    try:
        xml = text_frame._txBody.xml  # noqa: SLF001 - python-pptx 无公开等价接口
    except Exception:  # pragma: no cover
        return False
    return "<a:normAutofit" in xml and "fontScale=" in xml


def _shape_label(shape: Any, index: int) -> str:
    name = getattr(shape, "name", "") or ""
    shape_id = getattr(shape, "shape_id", None)
    return f"shape[{index}] id={shape_id} name={name!r}"


def _check_text_frame(
    shape: Any,
    label: str,
    slide_no: int,
) -> tuple[list[Finding], dict[str, Any]]:
    findings: list[Finding] = []
    tf = shape.text_frame
    text = tf.text or ""
    if not text.strip():
        return findings, {}

    for pattern, message in _PLACEHOLDER_PATTERNS:
        match = pattern.search(text)
        if match:
            findings.append(
                Finding(
                    code="pptx.placeholder_copy",
                    location=f"slide {slide_no} {label}",
                    message=f"{message}：「{match.group(0)[:40]}」",
                    evidence={
                        "slide": slide_no,
                        "shape": label,
                        "matched": match.group(0)[:80],
                        "text": text[:200],
                    },
                    remedy="替换为真实内容",
                )
            )
            break

    avail_width = (
        float(shape.width) - float(tf.margin_left or 0) - float(tf.margin_right or 0)
    ) / EMU_PER_POINT
    avail_height = (
        float(shape.height) - float(tf.margin_top or 0) - float(tf.margin_bottom or 0)
    ) / EMU_PER_POINT
    word_wrap = tf.word_wrap
    shrink = _has_shrink_autofit(tf)

    required_height = 0.0
    required_width = 0.0
    max_size = 0.0
    for paragraph in tf.paragraphs:
        ptext = "".join(run.text for run in paragraph.runs) or paragraph.text or ""
        if not ptext:
            required_height += _line_height_pt(paragraph, _paragraph_size(paragraph, 18.0))
            continue
        size = _paragraph_size(paragraph, 18.0)
        max_size = max(max_size, size)
        width = _text_width_pt(ptext, size)
        required_width = max(required_width, width)
        if word_wrap is False:
            line_count = 1
        else:
            line_count = _wrap_line_count(ptext, avail_width, size)
        required_height += (
            line_count * _line_height_pt(paragraph, size)
            + _space_pt(getattr(paragraph, "space_before", None))
            + _space_pt(getattr(paragraph, "space_after", None))
        )

    detail = {
        "slide": slide_no,
        "shape": label,
        "text": text[:200],
        "fontSizePt": round(max_size, 2),
        "wrap": word_wrap,
        "shrinkAutofit": shrink,
        "availWidthPt": round(avail_width, 2),
        "availHeightPt": round(avail_height, 2),
        "requiredWidthPt": round(required_width, 2),
        "requiredHeightPt": round(required_height, 2),
    }

    horizontal = word_wrap is False and required_width > avail_width + _OVERFLOW_TOLERANCE_PT
    vertical = required_height > avail_height + _OVERFLOW_TOLERANCE_PT
    if horizontal or vertical:
        findings.append(
            Finding(
                code="pptx.text_overflow",
                location=f"slide {slide_no} {label}",
                message=(
                    f"文本框可能溢出：需要 {round(required_height, 1)}pt 高 / "
                    f"{round(required_width, 1)}pt 宽，可用 {round(avail_height, 1)}pt / "
                    f"{round(avail_width, 1)}pt（字号 {round(max_size, 1)}pt）"
                ),
                severity="warning" if shrink else "error",
                evidence=detail,
                remedy="缩小字号、扩大文本框或删减文字；若确为自动缩放请显式开启「溢出时缩小」",
            )
        )
    return findings, detail


def _check_image(shape: Any, label: str, slide_no: int) -> list[Finding]:
    findings: list[Finding] = []
    try:
        image = shape.image
        native_width, native_height = image.size
    except Exception as exc:  # noqa: BLE001 - 损坏图片必须报出来
        return [
            Finding(
                code="pptx.broken_image",
                location=f"slide {slide_no} {label}",
                message=f"图片无法解析：{exc}",
                evidence={"slide": slide_no, "shape": label, "error": str(exc)},
                remedy="重新嵌入图片",
            )
        ]

    display_width_px = float(shape.width) / EMU_PER_INCH * _SCREEN_DPI
    display_height_px = float(shape.height) / EMU_PER_INCH * _SCREEN_DPI
    upscale = max(
        display_width_px / max(native_width, 1),
        display_height_px / max(native_height, 1),
    )
    if upscale > _MAX_UPSCALE:
        findings.append(
            Finding(
                code="pptx.image_low_res",
                location=f"slide {slide_no} {label}",
                message=(
                    f"图片分辨率不足：原图 {native_width}x{native_height}px，"
                    f"显示需求 {round(display_width_px)}x{round(display_height_px)}px，"
                    f"放大 {round(upscale, 2)}x"
                ),
                severity="warning",
                evidence={
                    "slide": slide_no,
                    "shape": label,
                    "nativeWidth": native_width,
                    "nativeHeight": native_height,
                    "displayWidthPx": round(display_width_px),
                    "displayHeightPx": round(display_height_px),
                    "upscale": round(upscale, 3),
                    "threshold": _MAX_UPSCALE,
                },
                remedy="换更高分辨率原图，或缩小图片显示尺寸",
            )
        )
    return findings


def check(path: Path, *, evidence_dir: Path | None = None, **_unused: Any) -> CheckerResult:
    target = Path(path)
    if not target.is_file():
        return _all_not_checked(f"文件不存在：{target}")
    try:
        from pptx import Presentation
        from pptx.enum.shapes import MSO_SHAPE_TYPE
    except ImportError as exc:
        return _all_not_checked(f"未安装 python-pptx：{exc}")

    started = time.monotonic()
    try:
        presentation = Presentation(str(target))
    except Exception as exc:  # noqa: BLE001 - 打不开就是不可交付
        return CheckerResult(
            checks=[CheckRun("pptx.readable", STATUS_FAIL, f"无法打开：{exc}")],
            findings=[
                Finding(
                    code="pptx.readable",
                    location=target.name,
                    message=f"PPTX 无法打开：{exc}",
                    evidence={"error": str(exc)},
                    remedy="用 python-pptx 能重新保存该文件",
                )
            ],
            not_checked=[
                NotChecked(check_id=c, reason="文件不可读，后续检查未执行")
                for c in PPTX_CHECKS
                if c != "pptx.readable"
            ],
            meta={"kind": KIND},
        )

    findings: list[Finding] = []
    text_details: list[dict[str, Any]] = []
    slide_width = float(presentation.slide_width)
    slide_height = float(presentation.slide_height)
    empty_slides: list[int] = []
    empty_placeholders: list[str] = []

    for slide_no, slide in enumerate(presentation.slides, start=1):
        has_content = False
        for index, shape in enumerate(slide.shapes):
            label = _shape_label(shape, index)
            if getattr(shape, "has_text_frame", False) and (shape.text_frame.text or "").strip():
                has_content = True
            if getattr(shape, "has_table", False) or getattr(shape, "has_chart", False):
                has_content = True
            if shape.shape_type == MSO_SHAPE_TYPE.PICTURE:
                has_content = True

            # 越幻灯片边界
            try:
                left, top = float(shape.left), float(shape.top)
                width, height = float(shape.width), float(shape.height)
            except (TypeError, ValueError):
                left = top = width = height = 0.0
            overflow = {
                "left": max(0.0, -left),
                "top": max(0.0, -top),
                "right": max(0.0, left + width - slide_width),
                "bottom": max(0.0, top + height - slide_height),
            }
            if max(overflow.values()) > EMU_PER_POINT:  # 超过 1pt 才算越界
                findings.append(
                    Finding(
                        code="pptx.offslide",
                        location=f"slide {slide_no} {label}",
                        message=(
                            "元素超出幻灯片边界："
                            + ", ".join(
                                f"{side}={round(value / EMU_PER_POINT, 1)}pt"
                                for side, value in overflow.items()
                                if value > 0
                            )
                        ),
                        evidence={
                            "slide": slide_no,
                            "shape": label,
                            **{k: round(v / EMU_PER_POINT, 2) for k, v in overflow.items()},
                        },
                        remedy="把元素移回版心内",
                    )
                )

            if getattr(shape, "has_text_frame", False):
                if not (shape.text_frame.text or "").strip() and getattr(
                    shape, "is_placeholder", False
                ):
                    empty_placeholders.append(f"slide {slide_no} {label}")
                frame_findings, detail = _check_text_frame(shape, label, slide_no)
                findings.extend(frame_findings)
                if detail:
                    text_details.append(detail)

            if shape.shape_type == MSO_SHAPE_TYPE.PICTURE:
                findings.extend(_check_image(shape, label, slide_no))

        if not has_content:
            empty_slides.append(slide_no)
            findings.append(
                Finding(
                    code="pptx.empty_slide",
                    location=f"slide {slide_no}",
                    message="空白幻灯片：没有任何文字、表格、图表或图片",
                    evidence={"slide": slide_no, "shapeCount": len(slide.shapes)},
                    remedy="删除该页或补齐内容",
                )
            )

    for location in empty_placeholders[:20]:
        findings.append(
            Finding(
                code="pptx.empty_placeholder",
                location=location,
                message="占位符未填写内容",
                evidence={"location": location},
                severity="warning",
                remedy="填写或删除该占位符",
            )
        )

    elapsed_ms = int((time.monotonic() - started) * 1000)
    failed_codes = {finding.code for finding in findings}
    checks = [
        CheckRun(
            check_id=code,
            status=STATUS_FAIL if code in failed_codes else STATUS_PASS,
            detail=f"{sum(1 for f in findings if f.code == code)} 处"
            if code in failed_codes
            else "通过",
            duration_ms=elapsed_ms,
        )
        for code in PPTX_CHECKS
    ]

    return CheckerResult(
        checks=checks,
        findings=findings,
        not_checked=[],
        meta={
            "kind": KIND,
            "slideCount": len(presentation.slides),
            "elapsedMs": elapsed_ms,
            "textFrames": text_details[:200],
            "emptySlides": empty_slides,
        },
    )
