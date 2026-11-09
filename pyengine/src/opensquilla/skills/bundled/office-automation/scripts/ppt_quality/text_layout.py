from __future__ import annotations

import math
import re
from typing import Any

from ppt_quality.fonts import FontChoice, FontResolver

DPI = 144
PROHIBITED_START = "，。！？；：、）】》」』,.!?;:%"
PROHIBITED_END = "（【《「『("
TOKEN_RE = re.compile(r"[A-Za-z0-9]+(?:[._%+\-/][A-Za-z0-9]+)*|\s+|.", re.DOTALL)


def _token_width(resolver: FontResolver, choice: FontChoice, size_px: int, text: str) -> float:
    font = resolver.load(choice, size_px)
    return float(font.getlength(text))


def _move_line_end_for_kinsoku(line: str, next_token: str) -> tuple[str, str]:
    if line and line[-1] in PROHIBITED_END:
        return line[:-1].rstrip(), line[-1] + next_token
    if next_token and next_token[0] in PROHIBITED_START and line:
        match = re.search(r"([A-Za-z0-9]+|.)$", line)
        if match and match.group(1).isspace() is False:
            return line[: match.start()].rstrip(), match.group(1) + next_token
    return line.rstrip(), next_token.lstrip()


def wrap_text(
    text: str,
    choice: FontChoice,
    size_px: int,
    width_px: int,
    *,
    resolver: FontResolver | None = None,
) -> list[str]:
    resolver = resolver or FontResolver()
    lines: list[str] = []
    for paragraph in text.split("\n"):
        current = ""
        for token in TOKEN_RE.findall(paragraph):
            candidate = current + token
            if not current or _token_width(resolver, choice, size_px, candidate) <= width_px:
                current = candidate
                continue
            line, next_token = _move_line_end_for_kinsoku(current, token)
            if not line:
                line = current.rstrip()
                next_token = token.lstrip()
            if line:
                lines.append(line)
            current = next_token
        if current or not paragraph:
            lines.append(current.rstrip())
    return lines


def _measure_lines(
    lines: list[str],
    choice: FontChoice,
    size_px: int,
    *,
    resolver: FontResolver,
) -> tuple[int, int]:
    font = resolver.load(choice, size_px)
    ascent, descent = font.getmetrics()
    line_height = math.ceil((ascent + descent) * 1.2)
    return line_height, line_height * len(lines)


def fit_text(
    text: str,
    choice: FontChoice,
    *,
    font_size_pt: float,
    min_font_size_pt: float,
    box_width_px: int,
    box_height_px: int,
    strategy: str,
    resolver: FontResolver | None = None,
) -> dict[str, Any]:
    if strategy not in {"shrink", "wrap", "clip"}:
        raise ValueError(f"unknown text fit strategy {strategy}")
    resolver = resolver or FontResolver()
    original_pt = float(font_size_pt)
    current_pt = original_pt
    while True:
        size_px = max(1, round(current_pt * DPI / 72))
        lines = wrap_text(text, choice, size_px, box_width_px, resolver=resolver)
        line_height, content_height = _measure_lines(lines, choice, size_px, resolver=resolver)
        overflow = max(0, content_height - box_height_px)
        if strategy == "clip":
            max_lines = max(1, box_height_px // line_height)
            clipped = len(lines) > max_lines
            if clipped:
                lines = lines[:max_lines]
                lines[-1] = lines[-1].rstrip("…") + "…"
            actions = (
                [
                    {
                        "type": "clip",
                        "from_lines": len(
                            wrap_text(text, choice, size_px, box_width_px, resolver=resolver)
                        ),
                        "to_lines": len(lines),
                    }
                ]
                if clipped
                else []
            )
            return {
                "lines": lines,
                "font_size_pt": current_pt,
                "line_height_px": line_height,
                "overflow_px": 0,
                "clipped": clipped,
                "actions": actions,
            }
        if overflow == 0 or strategy == "wrap" or current_pt <= min_font_size_pt:
            actions = []
            if current_pt < original_pt:
                actions.append({"type": "shrink", "from_pt": original_pt, "to_pt": current_pt})
            if len(lines) > 1:
                actions.append({"type": "wrap", "line_count": len(lines)})
            return {
                "lines": lines,
                "font_size_pt": current_pt,
                "line_height_px": line_height,
                "overflow_px": overflow,
                "clipped": False,
                "actions": actions,
            }
        current_pt = max(min_font_size_pt, current_pt - 0.5)


def _rgb(value: str) -> tuple[int, int, int]:
    value = value.lstrip("#")
    return tuple(int(value[index : index + 2], 16) for index in (0, 2, 4))


def _luminance(value: str) -> float:
    channels = []
    for channel in _rgb(value):
        linear = channel / 255
        channels.append(linear / 12.92 if linear <= 0.04045 else ((linear + 0.055) / 1.055) ** 2.4)
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]


def contrast_ratio(foreground: str, background: str) -> float:
    first, second = _luminance(foreground), _luminance(background)
    lighter, darker = max(first, second), min(first, second)
    return (lighter + 0.05) / (darker + 0.05)


def image_cover_plan(
    *,
    source_width: int,
    source_height: int,
    target_width_px: int,
    target_height_px: int,
    focus_x: float = 0.5,
    focus_y: float = 0.5,
) -> dict[str, Any]:
    scale = max(target_width_px / source_width, target_height_px / source_height)
    crop_width = min(source_width, math.ceil(target_width_px / scale))
    crop_height = min(source_height, math.ceil(target_height_px / scale))
    left = round((source_width - crop_width) * min(1, max(0, focus_x)))
    top = round((source_height - crop_height) * min(1, max(0, focus_y)))
    return {
        "crop_box": [left, top, left + crop_width, top + crop_height],
        "scale": scale,
        "upscale_factor": max(target_width_px / crop_width, target_height_px / crop_height),
        "target_size_px": [target_width_px, target_height_px],
    }


def image_contain_plan(
    *,
    source_width: int,
    source_height: int,
    target_width_px: int,
    target_height_px: int,
) -> dict[str, Any]:
    scale = min(target_width_px / source_width, target_height_px / source_height)
    resize_width = max(1, math.floor(source_width * scale + 0.5))
    resize_height = max(1, math.floor(source_height * scale + 0.5))
    return {
        "resize_px": [resize_width, resize_height],
        "offset_px": [
            math.floor((target_width_px - resize_width) / 2 + 0.5),
            math.floor((target_height_px - resize_height) / 2 + 0.5),
        ],
        "scale": scale,
        "upscale_factor": scale,
        "target_size_px": [target_width_px, target_height_px],
    }


def intersects(first: tuple[int, int, int, int], second: tuple[int, int, int, int]) -> bool:
    ax, ay, aw, ah = first
    bx, by, bw, bh = second
    return ax < bx + bw and bx < ax + aw and ay < by + bh and by < ay + ah


def out_of_bounds_px(
    box: tuple[int, int, int, int],
    page_width: int,
    page_height: int,
) -> list[int]:
    x, y, width, height = box
    return [
        max(0, -x),
        max(0, -y),
        max(0, x + width - page_width),
        max(0, y + height - page_height),
    ]
