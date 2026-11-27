"""对抗式双评审：挑刺方出结论，驳回方必须拿证据驳回。

为什么需要它：抽查类工具最大的问题不是漏报，而是**误报**——误报一次，人就开始
无视报告，整个验收回路失效。所以这里让第二条独立测量通道专门尝试「用另一套方法
证明这条不是问题」，并且**驳回必须附带反证据数字**；没有反证据的驳回一律无效。

三态输出：
- confirmed：两条通道都指向同一缺陷 → 阻断
- refuted：驳回方用独立测量证明不成立 → 放行，但把反证据留在报告里
- unresolved：驳回方无法测量（缺字体等）→ **仍按缺陷计**（不能因为查不了就当没问题）
"""

from __future__ import annotations

import re
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from urllib.parse import unquote

from .report import Finding, Refutation

# ---- 字体度量（PPTX 驳回通道用）----

_FONT_CANDIDATES = (
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\msyh.ttf",
    r"C:\Windows\Fonts\simhei.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
)


def _load_font(size_px: int) -> Any | None:
    try:
        from PIL import ImageFont
    except ImportError:
        return None
    for candidate in _FONT_CANDIDATES:
        try:
            if Path(candidate).is_file():
                return ImageFont.truetype(candidate, size_px)
        except OSError:
            continue
    return None


def _measure_text_pt(text: str, size_pt: float) -> float | None:
    """用真实字形宽度测量；没有可用字体时返回 None（表示「测不了」）。"""
    size_px = max(1, int(round(size_pt * 96 / 72)))
    font = _load_font(size_px)
    if font is None:
        return None
    try:
        width_px = float(font.getlength(text))
    except (AttributeError, ValueError):
        return None
    return width_px * 72 / 96


def _wrap_count_measured(text: str, avail_pt: float, size_pt: float) -> int | None:
    if avail_pt <= 0:
        return 1
    tokens = re.findall(
        r"[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\uff00-\uff60]|[^\s\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\uff00-\uff60]+|\s+",
        text,
    )
    if not tokens:
        return 0
    lines = 1
    current = 0.0
    for token in tokens:
        width = _measure_text_pt(token, size_pt)
        if width is None:
            return None
        if current + width > avail_pt and current > 0:
            if token.isspace():
                continue
            lines += 1
            current = 0.0
        while width > avail_pt > 0:
            lines += 1
            width -= avail_pt
        current += width
    return lines


@dataclass
class ReviewResult:
    confirmed: list[Finding] = field(default_factory=list)
    refuted: list[Refutation] = field(default_factory=list)
    unresolved: list[Finding] = field(default_factory=list)

    @property
    def blocking(self) -> list[Finding]:
        """阻断项 = 确认的 + 驳回方测不了的（测不了不等于没问题）。"""
        return self.confirmed + self.unresolved


# ---- HTML 驳回通道 ----


def _review_html(finding: Finding) -> Refutation | None:
    evidence = dict(finding.evidence)
    if finding.code == "html.text_clipped":
        overflow_x = str(evidence.get("overflowX") or "")
        overflow_y = str(evidence.get("overflowY") or "")
        if overflow_x in ("auto", "scroll") or overflow_y in ("auto", "scroll"):
            return Refutation(
                finding=finding,
                counter_evidence={
                    "method": "computed-style",
                    "overflowX": overflow_x,
                    "overflowY": overflow_y,
                    "reason": "容器可滚动（overflow:auto/scroll），内容并未被裁剪",
                },
                reviewer="refuter:computed-style",
            )
        clamp = str(evidence.get("lineClamp") or "").strip()
        if (
            clamp
            and clamp not in ("none", "0", "normal")
            and str(evidence.get("display") or "").strip() in ("-webkit-box", "flow-root")
        ):
            return Refutation(
                finding=finding,
                counter_evidence={
                    "method": "intentional-truncation",
                    "lineClamp": clamp[:12],
                    "reason": "-webkit-line-clamp 是有意的多行省略，不是布局失误",
                },
                reviewer="refuter:intent-check",
            )
        if (
            str(evidence.get("textOverflow") or "") == "ellipsis"
            and str(evidence.get("title") or "").strip()
        ):
            return Refutation(
                finding=finding,
                counter_evidence={
                    "method": "intentional-truncation",
                    "textOverflow": "ellipsis",
                    "title": str(evidence.get("title"))[:120],
                    "reason": "有意省略且 title 提供了完整文本",
                },
                reviewer="refuter:intent-check",
            )
        range_rect = evidence.get("rangeRect")
        rect = evidence.get("rect")
        if isinstance(range_rect, dict) and isinstance(rect, dict):
            text_right = float(range_rect.get("right") or 0.0)
            box_right = float(rect.get("right") or 0.0)
            text_bottom = float(range_rect.get("bottom") or 0.0)
            box_bottom = float(rect.get("bottom") or 0.0)
            if text_right <= box_right + 1 and text_bottom <= box_bottom + 1:
                return Refutation(
                    finding=finding,
                    counter_evidence={
                        "method": "range-rect",
                        "textRight": round(text_right, 1),
                        "containerRight": round(box_right, 1),
                        "textBottom": round(text_bottom, 1),
                        "containerBottom": round(box_bottom, 1),
                        "reason": "独立 Range 度量显示文字边界未超出容器",
                    },
                    reviewer="refuter:range-rect",
                )
        return None

    if finding.code == "html.element_offscreen":
        rect = evidence.get("rect") or {}
        try:
            right = float(rect.get("right") or 0.0)
            left = float(rect.get("x") or 0.0)
            viewport = float(evidence.get("viewport") or 0.0)
        except (TypeError, ValueError):
            return None
        if 0.0 <= left and right <= viewport:
            return Refutation(
                finding=finding,
                counter_evidence={
                    "method": "recheck-rect",
                    "left": round(left, 1),
                    "right": round(right, 1),
                    "viewport": viewport,
                    "reason": "测量值自洽复核：元素实际在视口内",
                },
                reviewer="refuter:recheck-rect",
            )
        return None

    return None


# ---- PPTX 驳回通道 ----


def _review_pptx(finding: Finding) -> Refutation | None:
    evidence = dict(finding.evidence)
    if finding.code != "pptx.text_overflow":
        if finding.code == "pptx.image_low_res":
            try:
                upscale = float(evidence.get("upscale") or 0.0)
                threshold = float(evidence.get("threshold") or 1.25)
            except (TypeError, ValueError):
                return None
            if upscale <= threshold:
                return Refutation(
                    finding=finding,
                    counter_evidence={
                        "method": "recheck-upscale",
                        "upscale": upscale,
                        "threshold": threshold,
                    },
                    reviewer="refuter:recheck-upscale",
                )
        return None

    if evidence.get("shrinkAutofit"):
        return Refutation(
            finding=finding,
            counter_evidence={
                "method": "ooxml-autofit",
                "reason": "文本框启用了 normAutofit「溢出时缩小文字」，实际渲染字号会缩小",
            },
            reviewer="refuter:ooxml-autofit",
        )

    text = str(evidence.get("text") or "")
    size = float(evidence.get("fontSizePt") or 18.0)
    avail_w = float(evidence.get("availWidthPt") or 0.0)
    avail_h = float(evidence.get("availHeightPt") or 0.0)
    wrap = evidence.get("wrap")
    if not text or avail_w <= 0 or avail_h <= 0:
        return None

    if wrap is False:
        measured = _measure_text_pt(text, size)
        if measured is None:
            return None
        if measured <= avail_w + 0.5:
            return Refutation(
                finding=finding,
                counter_evidence={
                    "method": "font-metrics",
                    "measuredWidthPt": round(measured, 2),
                    "availWidthPt": round(avail_w, 2),
                    "reason": "按真实字形宽度测量，单行未超出文本框",
                },
                reviewer="refuter:font-metrics",
            )
        return None

    measured_lines = _wrap_count_measured(text, avail_w, size)
    if measured_lines is None:
        return None
    required = measured_lines * size * 1.2
    if required <= avail_h + 0.5:
        return Refutation(
            finding=finding,
            counter_evidence={
                "method": "font-metrics",
                "measuredLines": measured_lines,
                "requiredHeightPt": round(required, 2),
                "availHeightPt": round(avail_h, 2),
                "reason": "按真实字形宽度重排后可以放下",
            },
            reviewer="refuter:font-metrics",
        )
    return None


# ---- Markdown 驳回通道 ----


def _review_markdown(finding: Finding, root: Path) -> Refutation | None:
    evidence = dict(finding.evidence)
    if finding.code == "md.dead_link":
        target = str(evidence.get("target") or "")
        if not target:
            return None
        candidates = [root / target]
        decoded = unquote(target)
        if decoded != target:
            candidates.append(root / decoded)
        for suffix in (".md", "/index.md", "/README.md"):
            candidates.append(root / (decoded + suffix))
        for candidate in candidates:
            if candidate.exists():
                return Refutation(
                    finding=finding,
                    counter_evidence={
                        "method": "path-resolution",
                        "resolved": str(candidate),
                        "reason": "换一种解析方式（URL 解码 / 补扩展名 / 补 index）可命中真实文件",
                    },
                    reviewer="refuter:path-resolution",
                )
        return None

    return None


def dual_review(
    kind: str,
    findings: list[Finding],
    *,
    root: Path | None = None,
) -> ReviewResult:
    """对一组原始 findings 跑对抗式复核。"""
    result = ReviewResult()
    reviewers: dict[str, Callable[[Finding], Refutation | None]] = {
        "html": _review_html,
        "pptx": _review_pptx,
    }
    markdown_root = root or Path.cwd()

    for finding in findings:
        if kind in reviewers:
            refutation = reviewers[kind](finding)
        elif kind == "markdown":
            refutation = _review_markdown(finding, markdown_root)
        else:
            refutation = None

        if refutation is not None:
            result.refuted.append(refutation)
            continue
        if _is_unmeasurable(kind, finding):
            result.unresolved.append(finding)
            continue
        result.confirmed.append(finding)
    return result


def _can_measure_fonts() -> bool:
    return _load_font(16) is not None


def _is_unmeasurable(kind: str, finding: Finding) -> bool:
    """驳回方没有独立测量通道时，明确记 unresolved（不能当成已确认，也不能放行）。"""
    if kind == "pptx" and finding.code == "pptx.text_overflow":
        return not _can_measure_fonts() and not finding.evidence.get("shrinkAutofit")
    return False
