from __future__ import annotations

import json
import math
import re
import statistics
import zipfile
from pathlib import Path
from typing import Any

import cv2
import numpy as np
import pymupdf
from lxml import etree
from PIL import Image

EMU_PER_POINT = 12_700
EMU_PER_INCH = 914_400
MAX_IMAGE_UPSCALE = 1.25
VECTOR_MATCH_TOLERANCE_PX = 72.0


def _rounded(value: float) -> float:
    rounded = round(float(value), 4)
    return 0.0 if abs(rounded) < 0.00005 else rounded


def _element_box_pt(element: dict[str, Any]) -> list[float]:
    x, y, width, height = (float(value) for value in element["box"])
    return [
        x / EMU_PER_POINT,
        y / EMU_PER_POINT,
        (x + width) / EMU_PER_POINT,
        (y + height) / EMU_PER_POINT,
    ]


def _to_px(box: list[float], scale: float) -> list[float]:
    return [_rounded(value * scale) for value in box]


def _rect_distance(first: list[float], second: list[float]) -> float:
    dx = max(first[0] - second[2], second[0] - first[2], 0.0)
    dy = max(first[1] - second[3], second[1] - first[3], 0.0)
    return math.hypot(dx, dy)


def _rects_intersect(first: list[float], second: list[float]) -> bool:
    return (
        first[0] < second[2]
        and second[0] < first[2]
        and first[1] < second[3]
        and second[1] < first[3]
    )


def _intersection_area(first: list[float], second: list[float]) -> float:
    width = max(0.0, min(first[2], second[2]) - max(first[0], second[0]))
    height = max(0.0, min(first[3], second[3]) - max(first[1], second[1]))
    return width * height


def _text_key(value: str) -> str:
    return "".join(value.split()).casefold()


def _expected_text(element: dict[str, Any]) -> tuple[str, list[str]]:
    lines = element.get("meta", {}).get("lines")
    if isinstance(lines, list) and lines:
        expected_lines = [str(line) for line in lines]
        return "\n".join(expected_lines), expected_lines
    text = str(element.get("text") or "")
    return text, text.splitlines() or [text]


def _collect_spans(page: pymupdf.Page | None) -> list[dict[str, Any]]:
    if page is None:
        return []
    spans: list[dict[str, Any]] = []
    text_dict = page.get_text("dict", sort=True)
    for block_index, block in enumerate(text_dict.get("blocks", [])):
        if block.get("type") != 0:
            continue
        for line_index, line in enumerate(block.get("lines", [])):
            for span in line.get("spans", []):
                text = str(span.get("text") or "")
                if not text:
                    continue
                spans.append(
                    {
                        "order": len(spans),
                        "line_id": (block_index, line_index),
                        "text": text,
                        "key": _text_key(text),
                        "bbox": [float(value) for value in span["bbox"]],
                        "font": str(span.get("font") or ""),
                        "size": float(span.get("size") or 0.0),
                        "color": span.get("color", 0),
                        "used": False,
                    }
                )
    return spans


def _match_spans(
    element: dict[str, Any],
    element_box: list[float],
    spans: list[dict[str, Any]],
) -> list[dict[str, Any]]:
    expected_text, expected_lines = _expected_text(element)
    expected_key = _text_key(expected_text)
    line_keys = [_text_key(line) for line in expected_lines if _text_key(line)]
    if not expected_key:
        return []
    candidates: list[tuple[tuple[float, ...], dict[str, Any]]] = []
    for span in spans:
        span_key = span["key"]
        if span["used"] or not span_key:
            continue
        exact = span_key == expected_key or span_key in line_keys
        related = (
            exact
            or span_key in expected_key
            or expected_key in span_key
            or any(span_key in line or line in span_key for line in line_keys)
        )
        if not related:
            continue
        distance = _rect_distance(span["bbox"], element_box)
        if not exact and distance > 72.0:
            continue
        span_center = (
            (span["bbox"][0] + span["bbox"][2]) / 2,
            (span["bbox"][1] + span["bbox"][3]) / 2,
        )
        box_center = (
            (element_box[0] + element_box[2]) / 2,
            (element_box[1] + element_box[3]) / 2,
        )
        center_distance = math.dist(span_center, box_center)
        candidates.append(((0.0 if exact else 1.0, distance, center_distance), span))
    candidates.sort(key=lambda candidate: candidate[0])
    full_matches = [candidate for candidate in candidates if candidate[1]["key"] == expected_key]
    matched: list[dict[str, Any]] = []
    if full_matches:
        matched.append(full_matches[0][1])
    elif line_keys and all(
        any(candidate[1]["key"] == line_key for candidate in candidates) for line_key in line_keys
    ):
        selected_orders: set[int] = set()
        for line_key in line_keys:
            candidate = next(
                candidate
                for candidate in candidates
                if candidate[1]["key"] == line_key and candidate[1]["order"] not in selected_orders
            )
            selected_orders.add(candidate[1]["order"])
            matched.append(candidate[1])
    else:
        matched = [span for score, span in candidates if score[1] <= 72.0]
    for span in matched:
        span["used"] = True
    return sorted(matched, key=lambda span: span["order"])


def _font_key(value: str) -> str:
    normalized = re.sub(r"^[A-Z]{6}\+", "", value.strip())
    compact = re.sub(r"[\s_\-]+", "", normalized).casefold()
    suffixes = (
        "bolditalic",
        "boldoblique",
        "semibold",
        "demibold",
        "regular",
        "italic",
        "oblique",
        "medium",
        "light",
        "black",
        "bold",
        "mt",
    )
    for _ in range(2):
        for suffix in suffixes:
            if compact.endswith(suffix) and len(compact) > len(suffix):
                compact = compact[: -len(suffix)]
                break
        else:
            break
    aliases = {
        "helv": "arial",
        "helvetica": "arial",
        "arialmt": "arial",
        "microsoftyaheiui": "microsoftyahei",
        "nsimsun": "simsun",
    }
    return aliases.get(compact, compact)


def _font_value_matches(value: Any, expected: str, actual: str) -> bool:
    if isinstance(value, str):
        return _font_key(value) in {expected, actual}
    if isinstance(value, (list, tuple, set)):
        return any(_font_value_matches(item, expected, actual) for item in value)
    if isinstance(value, dict):
        source = value.get("from", value.get("expected", value.get("source")))
        target = value.get("to", value.get("actual", value.get("replacement")))
        source_matches = source is None or _font_key(str(source)) == expected
        return source_matches and target is not None and _font_key(str(target)) == actual
    return False


def _fallback_is_declared(
    manifest: dict[str, Any],
    element: dict[str, Any],
    expected_font: str,
    actual_font: str,
) -> bool:
    expected = _font_key(expected_font)
    actual = _font_key(actual_font)
    meta = element.get("meta", {})
    if meta.get("allow_font_fallback") is True or meta.get("declared_fallback") is True:
        return True
    for key in (
        "fallback_font",
        "declared_fallback",
        "actual_font",
        "resolved_font",
        "font_substitute",
        "substitute_font",
        "fallback_fonts",
        "allowed_fonts",
        "declared_fallbacks",
    ):
        if _font_value_matches(meta.get(key), expected, actual):
            return True
    for key in ("font_fallbacks", "declared_font_fallbacks"):
        declarations = manifest.get(key)
        if isinstance(declarations, dict):
            for source, targets in declarations.items():
                if _font_key(str(source)) == expected and _font_value_matches(
                    targets, expected, actual
                ):
                    return True
        elif _font_value_matches(declarations, expected, actual):
            return True
    return False


def _color_hex(value: Any) -> str:
    if isinstance(value, str):
        return f"#{value.strip().lstrip('#').upper()}"
    if isinstance(value, int):
        return f"#{value & 0xFFFFFF:06X}"
    channels = list(value)
    if channels and max(channels) <= 1:
        channels = [round(channel * 255) for channel in channels]
    return "#" + "".join(f"{max(0, min(255, int(channel))):02X}" for channel in channels[:3])


def _rgb(value: str) -> tuple[int, int, int]:
    normalized = value.strip().lstrip("#")
    if len(normalized) == 3:
        normalized = "".join(channel * 2 for channel in normalized)
    return tuple(int(normalized[index : index + 2], 16) for index in (0, 2, 4))


def _contrast_ratio(foreground: str, background: str) -> float:
    def luminance(color: str) -> float:
        channels = []
        for channel in _rgb(color):
            linear = channel / 255
            channels.append(
                linear / 12.92 if linear <= 0.04045 else ((linear + 0.055) / 1.055) ** 2.4
            )
        return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]

    first, second = luminance(foreground), luminance(background)
    lighter, darker = max(first, second), min(first, second)
    return (lighter + 0.05) / (darker + 0.05)


def _add_issue(
    issues: list[dict[str, Any]],
    detail: dict[str, Any],
    slide_index: int,
    slide_name: str,
    issue_type: str,
    **payload: Any,
) -> None:
    issue = {
        "type": issue_type,
        "slide_index": slide_index,
        "slide_name": slide_name,
        "element_id": detail["element_id"],
        **payload,
    }
    issues.append(issue)
    detail["issues"].append(issue_type)


def _audit_text_element(
    manifest: dict[str, Any],
    element: dict[str, Any],
    slide: dict[str, Any],
    detail: dict[str, Any],
    spans: list[dict[str, Any]],
    scale: float,
    slide_index: int,
    issues: list[dict[str, Any]],
) -> None:
    matched = _match_spans(element, detail["box_pt"], spans)
    expected_text, _ = _expected_text(element)
    expected_key = _text_key(expected_text)
    actual_key = "".join(span["key"] for span in matched)
    text_detail: dict[str, Any] = {
        "expected_text": expected_text,
        "matched_span_count": len(matched),
        "matched_spans": [
            {
                "text": span["text"],
                "bbox_px": _to_px(span["bbox"], scale),
                "font": span["font"],
                "size_pt": _rounded(span["size"]),
                "color": _color_hex(span["color"]),
            }
            for span in matched
        ],
        "contrast_measurements": [],
    }
    detail["text"] = text_detail
    if expected_key and expected_key not in actual_key:
        _add_issue(
            issues,
            detail,
            slide_index,
            str(slide.get("name") or f"slide-{slide_index + 1}"),
            "missing_text",
            expected_text=expected_text,
            actual_text="".join(span["text"] for span in matched),
        )
    if not matched:
        return

    actual_box = [
        min(span["bbox"][0] for span in matched),
        min(span["bbox"][1] for span in matched),
        max(span["bbox"][2] for span in matched),
        max(span["bbox"][3] for span in matched),
    ]
    text_detail["actual_bbox_px"] = _to_px(actual_box, scale)
    expected_box = detail.get("target_box_pt", detail["box_pt"])
    overflow = {
        "left": max(0.0, (expected_box[0] - actual_box[0]) * scale),
        "top": max(0.0, (expected_box[1] - actual_box[1]) * scale),
        "right": max(0.0, (actual_box[2] - expected_box[2]) * scale),
        "bottom": max(0.0, (actual_box[3] - expected_box[3]) * scale),
    }
    overflow = {side: _rounded(value) for side, value in overflow.items()}
    max_overflow = max(overflow.values())
    if max_overflow > 0.01:
        _add_issue(
            issues,
            detail,
            slide_index,
            str(slide.get("name") or f"slide-{slide_index + 1}"),
            "text_overflow",
            overflow_px=overflow,
            max_overflow_px=max_overflow,
            actual_bbox_px=text_detail["actual_bbox_px"],
        )

    expected_font = str(element.get("font_family") or "")
    seen_fonts: set[tuple[str, str]] = set()
    font_measurements = []
    for span in matched:
        actual_font = span["font"]
        pair = (expected_font, actual_font)
        fallback = _font_key(expected_font) != _font_key(actual_font)
        silent = fallback and not _fallback_is_declared(
            manifest, element, expected_font, actual_font
        )
        if pair not in seen_fonts:
            seen_fonts.add(pair)
            font_measurements.append(
                {
                    "expected_font": expected_font,
                    "actual_font": actual_font,
                    "fallback": fallback,
                    "silent": silent,
                }
            )
            if fallback:
                _add_issue(
                    issues,
                    detail,
                    slide_index,
                    str(slide.get("name") or f"slide-{slide_index + 1}"),
                    "font_fallback",
                    expected_font=expected_font,
                    actual_font=actual_font,
                    silent=silent,
                )
    text_detail["fonts"] = font_measurements

    expected_size = float(element.get("font_size") or 0.0)
    actual_sizes = [float(span["size"]) for span in matched]
    text_detail["expected_font_size_pt"] = expected_size
    text_detail["actual_font_sizes_pt"] = [_rounded(size) for size in actual_sizes]
    if expected_size and actual_sizes:
        max_size_delta = max(abs(size - expected_size) for size in actual_sizes)
        text_detail["max_font_size_delta_pt"] = _rounded(max_size_delta)
        if max_size_delta > 0.5:
            _add_issue(
                issues,
                detail,
                slide_index,
                str(slide.get("name") or f"slide-{slide_index + 1}"),
                "font_size_mismatch",
                expected_font_size_pt=expected_size,
                actual_font_sizes_pt=text_detail["actual_font_sizes_pt"],
                max_delta_pt=_rounded(max_size_delta),
            )

    line_tops: dict[tuple[int, int], float] = {}
    for span in matched:
        line_id = span["line_id"]
        line_tops[line_id] = min(line_tops.get(line_id, math.inf), span["bbox"][1])
    pitches = [
        later - earlier
        for earlier, later in zip(sorted(line_tops.values()), sorted(line_tops.values())[1:])
    ]
    expected_line_height = element.get("meta", {}).get("line_height_px")
    if pitches:
        actual_line_height = statistics.median(pitches) * scale
        text_detail["actual_line_height_px"] = _rounded(actual_line_height)
        if expected_line_height is not None:
            delta = abs(actual_line_height - float(expected_line_height))
            text_detail["expected_line_height_px"] = float(expected_line_height)
            text_detail["line_height_delta_px"] = _rounded(delta)
            if delta > 1.0:
                _add_issue(
                    issues,
                    detail,
                    slide_index,
                    str(slide.get("name") or f"slide-{slide_index + 1}"),
                    "line_height_mismatch",
                    expected_line_height_px=float(expected_line_height),
                    actual_line_height_px=_rounded(actual_line_height),
                    delta_px=_rounded(delta),
                )

    background = str(element.get("background") or slide.get("background") or "#FFFFFF")
    for span in matched:
        actual_color = _color_hex(span["color"])
        ratio = _contrast_ratio(actual_color, background)
        required = 3.0 if span["size"] >= 24.0 else 4.5
        measurement = {
            "text": span["text"],
            "actual_color": actual_color,
            "background": background,
            "ratio": _rounded(ratio),
            "required_ratio": required,
            "passed": ratio + 1e-9 >= required,
        }
        text_detail["contrast_measurements"].append(measurement)
    failed_measurements = [
        measurement
        for measurement in text_detail["contrast_measurements"]
        if not measurement["passed"]
    ]
    if failed_measurements:
        lowest = min(failed_measurements, key=lambda measurement: measurement["ratio"])
        _add_issue(
            issues,
            detail,
            slide_index,
            str(slide.get("name") or f"slide-{slide_index + 1}"),
            "contrast",
            actual_color=lowest["actual_color"],
            background=background,
            contrast_ratio=lowest["ratio"],
            required_ratio=lowest["required_ratio"],
        )


def _is_opaque(element: dict[str, Any]) -> bool:
    kind = element.get("kind")
    if kind == "text":
        return False
    meta = element.get("meta", {})
    if isinstance(meta.get("opaque"), bool):
        return meta["opaque"]
    if float(meta.get("opacity", 1.0)) <= 0:
        return False
    if kind != "shape":
        return True
    fill = element.get("fill", element.get("background"))
    if fill is None:
        return False
    normalized = str(fill).strip().casefold()
    return normalized not in {"none", "transparent"} and not (
        normalized.startswith("#") and len(normalized) == 9 and normalized.endswith("00")
    )


def _audit_overlaps(
    slide: dict[str, Any],
    element_details: list[tuple[dict[str, Any], dict[str, Any]]],
    scale: float,
    slide_index: int,
    issues: list[dict[str, Any]],
) -> None:
    slide_name = str(slide.get("name") or f"slide-{slide_index + 1}")
    for first_index, (first, first_detail) in enumerate(element_details):
        for second, second_detail in element_details[first_index + 1 :]:
            if "background" in {first.get("role"), second.get("role")}:
                continue
            if not _rects_intersect(first_detail["box_pt"], second_detail["box_pt"]):
                continue
            first_z = float(first.get("z", 0))
            second_z = float(second.get("z", 0))
            if first_z == second_z:
                higher, lower = None, None
                lower_detail = None
            elif first_z > second_z:
                higher, lower = first, second
                lower_detail = second_detail
            else:
                higher, lower = second, first
                lower_detail = first_detail
            area = _intersection_area(first_detail["box_pt"], second_detail["box_pt"]) * scale**2
            if area <= 0:
                continue
            if higher is not None and lower.get("kind") == "text" and _is_opaque(higher):
                _add_issue(
                    issues,
                    lower_detail,
                    slide_index,
                    slide_name,
                    "occlusion",
                    covered_by=higher.get("id"),
                    overlap_area_px=_rounded(area),
                )
                continue
            higher_kind = higher.get("kind") if higher is not None else None
            lower_kind = lower.get("kind") if lower is not None else None
            same_group = first.get("meta", {}).get("group") is not None and first.get(
                "meta", {}
            ).get("group") == second.get("meta", {}).get("group")
            kinds = {first.get("kind"), second.get("kind")}
            illustration_group = same_group and all(
                element.get("meta", {}).get("illustration") for element in (first, second)
            )
            if illustration_group:
                continue
            if same_group and "shape" in kinds and len(kinds) > 1:
                continue
            if higher_kind == "text" and lower_kind == "shape":
                continue
            _add_issue(
                issues,
                first_detail,
                slide_index,
                slide_name,
                "unintended_overlap",
                other_element_id=second.get("id"),
                overlap_area_px=_rounded(area),
            )


def _drawing_rectangles(page: pymupdf.Page | None) -> list[dict[str, Any]]:
    if page is None:
        return []
    rectangles: list[dict[str, Any]] = []
    seen: set[tuple[Any, ...]] = set()
    for drawing in page.get_drawings():
        rect = drawing.get("rect")
        fill = drawing.get("fill")
        if rect is None or fill is None or rect.width <= 0 or rect.height <= 0:
            continue
        coordinates = [float(rect.x0), float(rect.y0), float(rect.x1), float(rect.y1)]
        key = (*[round(value, 3) for value in coordinates], _color_hex(fill))
        if key not in seen:
            seen.add(key)
            rectangles.append({"box": coordinates, "fill": _color_hex(fill)})
    return rectangles


def _raster_rectangles(image_path: Path, fills: set[str]) -> list[dict[str, Any]]:
    image = np.asarray(Image.open(image_path).convert("RGB"), dtype=np.int16)
    rectangles: list[dict[str, Any]] = []
    for fill in sorted(fills):
        target = np.asarray(_rgb(fill), dtype=np.int16)
        distance = np.max(np.abs(image - target), axis=2)
        mask = (distance <= 4).astype(np.uint8)
        _, _, stats, _ = cv2.connectedComponentsWithStats(mask, connectivity=8)
        for left, top, width, height, area in stats[1:]:
            if area < 16 or width < 2 or height < 2:
                continue
            rectangles.append(
                {
                    "box": [int(left), int(top), int(left + width), int(top + height)],
                    "fill": fill,
                }
            )
    return rectangles


def _audit_vector_shapes(
    slide: dict[str, Any],
    element_details: list[tuple[dict[str, Any], dict[str, Any]]],
    rectangles: list[dict[str, Any]],
    scale: float,
    slide_index: int,
    issues: list[dict[str, Any]],
    raster_path: Path | None = None,
) -> None:
    slide_name = str(slide.get("name") or f"slide-{slide_index + 1}")
    if raster_path is not None:
        fills = {
            _color_hex(element["fill"])
            for element, _ in element_details
            if element.get("kind") == "shape" and element.get("fill")
        }
        rectangles = _raster_rectangles(raster_path, fills)

    def score_box(
        actual: list[float], expected: list[float]
    ) -> tuple[tuple[float, float], list[float]]:
        signed = [actual - expected for actual, expected in zip(actual, expected)]
        absolute = [abs(value) for value in signed]
        return (sum(absolute) / 4, max(absolute)), signed

    candidates = []
    for element, detail in element_details:
        if element.get("kind") != "shape" or not element.get("fill"):
            continue
        if element.get("role") in {"background", "decoration"}:
            detail["alignment_excluded"] = element["role"]
            continue
        target_box_pt = detail.get("target_box_pt", detail["box_pt"])
        expected_px = _to_px(target_box_pt, scale)
        expected_fill = _color_hex(element["fill"])
        matching = [
            (index, rect) for index, rect in enumerate(rectangles) if rect["fill"] == expected_fill
        ]
        for rect_index, rect in matching:
            if raster_path is not None:
                expanded = [
                    expected_px[0] - 24,
                    expected_px[1] - 24,
                    expected_px[2] + 24,
                    expected_px[3] + 24,
                ]
                candidate_box = [float(value) for value in rect["box"]]
                if not _rects_intersect(expanded, candidate_box):
                    continue
                expected_area = max(
                    1.0,
                    (expected_px[2] - expected_px[0]) * (expected_px[3] - expected_px[1]),
                )
                rect_area = max(
                    1.0,
                    (candidate_box[2] - candidate_box[0]) * (candidate_box[3] - candidate_box[1]),
                )
                if rect_area > expected_area * 12 and expected_area < 1920 * 1080 / 4:
                    continue
            actual_px = (
                [float(value) for value in rect["box"]]
                if raster_path is not None
                else [value * scale for value in rect["box"]]
            )
            score, signed = score_box(actual_px, expected_px)
            candidates.append(
                (score, detail, element, (rect_index,), expected_px, actual_px, signed)
            )
        if raster_path is None or not matching:
            continue
        expanded = [
            expected_px[0] - 24,
            expected_px[1] - 24,
            expected_px[2] + 24,
            expected_px[3] + 24,
        ]
        expected_area = max(
            1.0, (expected_px[2] - expected_px[0]) * (expected_px[3] - expected_px[1])
        )
        related = []
        for rect_index, rect in matching:
            box = [float(value) for value in rect["box"]]
            if not _rects_intersect(expanded, box):
                continue
            rect_area = max(1.0, (box[2] - box[0]) * (box[3] - box[1]))
            if rect_area > expected_area * 12 and expected_area < 1920 * 1080 / 4:
                continue
            related.append((rect_index, box))
        if related:
            actual_px = [
                min(box[0] for _, box in related),
                min(box[1] for _, box in related),
                max(box[2] for _, box in related),
                max(box[3] for _, box in related),
            ]
            score, signed = score_box(actual_px, expected_px)
            candidates.append(
                (
                    score,
                    detail,
                    element,
                    tuple(index for index, _ in related),
                    expected_px,
                    actual_px,
                    signed,
                )
            )
    candidates.sort(key=lambda candidate: candidate[0])
    used_elements: set[int] = set()
    used_rectangles: set[int] = set()
    for score, detail, element, rect_indices, expected_px, actual_px, signed in candidates:
        element_key = id(detail)
        if element_key in used_elements or used_rectangles.intersection(rect_indices):
            continue
        actual_box_pt = (
            [value / scale for value in actual_px] if raster_path is not None else actual_px
        )
        intersects = _rects_intersect(
            detail.get("target_box_pt", detail["box_pt"]),
            actual_box_pt,
        )
        if score[1] > VECTOR_MATCH_TOLERANCE_PX and not intersects:
            continue
        used_elements.add(element_key)
        used_rectangles.update(rect_indices)
        alignment = {
            "expected_px": [_rounded(value) for value in expected_px],
            "actual_px": [_rounded(value) for value in actual_px],
            "signed_px": [_rounded(value) for value in signed],
            "mean_absolute_px": _rounded(sum(abs(value) for value in signed) / 4),
            "max_absolute_px": _rounded(max(abs(value) for value in signed)),
        }
        detail["vector_alignment"] = alignment
        if alignment["mean_absolute_px"] > 1.0 or alignment["max_absolute_px"] > 2.0:
            _add_issue(
                issues,
                detail,
                slide_index,
                slide_name,
                "vector_alignment",
                **alignment,
            )
    for element, detail in element_details:
        if (
            element.get("kind") == "shape"
            and element.get("fill")
            and "vector_alignment" not in detail
            and "alignment_excluded" not in detail
        ):
            _add_issue(
                issues,
                detail,
                slide_index,
                slide_name,
                "vector_shape_unmatched",
                expected_box_px=detail["box_px"],
            )


def _resolve_asset_path(value: str, pdf_path: Path) -> Path:
    path = Path(value)
    if path.is_absolute():
        return path
    beside_pdf = pdf_path.parent / path
    return beside_pdf if beside_pdf.exists() else path


def _audit_image(
    element: dict[str, Any],
    detail: dict[str, Any],
    slide: dict[str, Any],
    slide_index: int,
    dpi: float,
    pdf_path: Path,
    issues: list[dict[str, Any]],
) -> None:
    meta = element.get("meta", {})
    declared = meta.get("upscale_factor")
    measurement: dict[str, Any] = {"upscale_factor": None}
    factor: float | None = None
    if declared is not None:
        factor = float(declared)
        measurement["source"] = "manifest"
    elif meta.get("path"):
        source_path = _resolve_asset_path(str(meta["path"]), pdf_path)
        measurement["path"] = str(source_path)
        try:
            with Image.open(source_path) as image:
                source_size = image.size
            _, _, width, height = (float(value) for value in element["box"])
            target_size = (width / EMU_PER_INCH * dpi, height / EMU_PER_INCH * dpi)
            factor = max(target_size[0] / source_size[0], target_size[1] / source_size[1])
            measurement.update(
                {
                    "source": "pillow",
                    "source_size_px": list(source_size),
                    "target_size_px": [_rounded(value) for value in target_size],
                }
            )
        except (OSError, ValueError) as exc:
            measurement["error"] = f"{type(exc).__name__}: {exc}"
            _add_issue(
                issues,
                detail,
                slide_index,
                str(slide.get("name") or f"slide-{slide_index + 1}"),
                "image_unreadable",
                path=str(source_path),
                error=measurement["error"],
            )
    if factor is not None:
        measurement["upscale_factor"] = _rounded(factor)
        if factor > MAX_IMAGE_UPSCALE:
            _add_issue(
                issues,
                detail,
                slide_index,
                str(slide.get("name") or f"slide-{slide_index + 1}"),
                "image_upscale",
                upscale_factor=_rounded(factor),
                threshold=MAX_IMAGE_UPSCALE,
            )
    detail["image"] = measurement


def _pptx_candidates(manifest: dict[str, Any], pdf_path: Path) -> list[Path]:
    values = []
    for key in ("pptx_path", "source_pptx", "source_path", "input_path"):
        if manifest.get(key):
            values.append(str(manifest[key]))
    meta = manifest.get("meta", {})
    for key in ("pptx_path", "source_pptx", "source_path"):
        if meta.get(key):
            values.append(str(meta[key]))
    candidates = [_resolve_asset_path(value, pdf_path) for value in values]
    candidates.append(pdf_path.with_suffix(".pptx"))
    unique = []
    for candidate in candidates:
        if candidate not in unique:
            unique.append(candidate)
    return unique


def _inspect_native_objects(manifest: dict[str, Any], pdf_path: Path) -> dict[str, Any]:
    source = next(
        (
            candidate
            for candidate in _pptx_candidates(manifest, pdf_path)
            if candidate.suffix.casefold() == ".pptx" and candidate.is_file()
        ),
        None,
    )
    result: dict[str, Any] = {
        "pptx_path": str(source) if source else None,
        "chart_files": [],
        "tables_by_slide": [],
    }
    if source is None:
        return result
    try:
        with zipfile.ZipFile(source) as archive:
            names = archive.namelist()
            result["chart_files"] = sorted(
                name for name in names if re.fullmatch(r"ppt/charts/chart[^/]*\.xml", name)
            )
            parser = etree.XMLParser(resolve_entities=False, no_network=True)
            for name in sorted(names):
                if not re.fullmatch(r"ppt/slides/slide[^/]*\.xml", name):
                    continue
                root = etree.fromstring(archive.read(name), parser=parser)
                table_count = len(
                    root.findall(".//{http://schemas.openxmlformats.org/drawingml/2006/main}tbl")
                )
                if table_count:
                    result["tables_by_slide"].append({"path": name, "count": table_count})
    except (OSError, zipfile.BadZipFile, etree.XMLSyntaxError) as exc:
        result["error"] = f"{type(exc).__name__}: {exc}"
    return result


def _build_summary(
    issues: list[dict[str, Any]],
    slide_details: list[dict[str, Any]],
    native_objects: dict[str, Any],
) -> dict[str, Any]:
    def count(issue_type: str) -> int:
        return sum(issue["type"] == issue_type for issue in issues)

    overflow_values = [
        float(issue["max_overflow_px"]) for issue in issues if issue["type"] == "text_overflow"
    ]
    alignments = [
        element["vector_alignment"]
        for slide in slide_details
        for element in slide["elements"]
        if "vector_alignment" in element
    ]
    alignment_deviations = [
        abs(value) for alignment in alignments for value in alignment["signed_px"]
    ]
    contrast_measurements = [
        measurement
        for slide in slide_details
        for element in slide["elements"]
        for measurement in element.get("text", {}).get("contrast_measurements", [])
    ]
    upscale_values = [
        float(element["image"]["upscale_factor"])
        for slide in slide_details
        for element in slide["elements"]
        if element.get("image", {}).get("upscale_factor") is not None
    ]
    summary = {
        "text_overflow_count": count("text_overflow"),
        "max_text_overflow_px": _rounded(max(overflow_values, default=0.0)),
        "element_overlap_count": count("unintended_overlap"),
        "alignment_mean_px": _rounded(
            sum(alignment_deviations) / len(alignment_deviations) if alignment_deviations else 0.0
        ),
        "alignment_max_px": _rounded(max(alignment_deviations, default=0.0)),
        "alignment_excluded_count": sum(
            "alignment_excluded" in element
            for slide in slide_details
            for element in slide["elements"]
        ),
        "min_contrast_ratio": _rounded(
            min((float(item["ratio"]) for item in contrast_measurements), default=21.0)
        ),
        "font_fallback_count": count("font_fallback"),
        "silent_font_fallback_count": sum(
            issue["type"] == "font_fallback" and issue["silent"] for issue in issues
        ),
        "image_upscale_max": _rounded(max(upscale_values, default=1.0)),
        "element_out_of_bounds_count": count("out_of_bounds"),
        "occlusion_count": count("occlusion"),
        "missing_text_count": count("missing_text"),
        "vector_shape_unmatched_count": count("vector_shape_unmatched"),
        "native_chart_count": len(native_objects["chart_files"]),
        "native_table_count": sum(item["count"] for item in native_objects["tables_by_slide"]),
    }
    summary["passed"] = bool(
        summary["text_overflow_count"] == 0
        and summary["element_out_of_bounds_count"] == 0
        and summary["element_overlap_count"] == 0
        and summary["occlusion_count"] == 0
        and summary["missing_text_count"] == 0
        and summary["silent_font_fallback_count"] == 0
        and summary["vector_shape_unmatched_count"] == 0
        and summary["alignment_mean_px"] <= 1.0
        and summary["alignment_max_px"] <= 2.0
        and count("contrast") == 0
        and summary["image_upscale_max"] <= MAX_IMAGE_UPSCALE
    )
    return summary


def audit_manifest(manifest: dict, pdf_path: Path, output_path: Path) -> dict:
    """Audit a rendered PDF against its manifest and write machine-readable JSON."""
    pdf_path = Path(pdf_path)
    output_path = Path(output_path)
    dpi = float(manifest.get("dpi", 144))
    scale = dpi / 72.0
    page_width = float(manifest["page"]["width"]) / EMU_PER_POINT
    page_height = float(manifest["page"]["height"]) / EMU_PER_POINT
    issues: list[dict[str, Any]] = []
    slide_details: list[dict[str, Any]] = []

    with pymupdf.open(pdf_path) as document:
        pdf_page_count = len(document)
        for slide_index, slide in enumerate(manifest.get("slides", [])):
            page = document[slide_index] if slide_index < pdf_page_count else None
            slide_name = str(slide.get("name") or f"slide-{slide_index + 1}")
            slide_detail: dict[str, Any] = {
                "slide_index": slide_index,
                "name": slide_name,
                "pdf_page_size_pt": (
                    [float(page.rect.width), float(page.rect.height)] if page else None
                ),
                "elements": [],
            }
            slide_details.append(slide_detail)
            spans = _collect_spans(page)
            element_details: list[tuple[dict[str, Any], dict[str, Any]]] = []
            for element in slide.get("elements", []):
                box_pt = _element_box_pt(element)
                target_box = element.get("meta", {}).get("target_box", element["box"])
                target_box_pt = _element_box_pt({"box": target_box})
                detail: dict[str, Any] = {
                    "element_id": str(element.get("id") or ""),
                    "kind": str(element.get("kind") or ""),
                    "z": element.get("z", 0),
                    "box_emu": list(element["box"]),
                    "box_pt": [_rounded(value) for value in box_pt],
                    "target_box_pt": [_rounded(value) for value in target_box_pt],
                    "box_px": _to_px(box_pt, scale),
                    "issues": [],
                }
                slide_detail["elements"].append(detail)
                element_details.append((element, detail))
                out_of_bounds = [
                    max(0.0, -box_pt[0]) * scale,
                    max(0.0, -box_pt[1]) * scale,
                    max(0.0, box_pt[2] - page_width) * scale,
                    max(0.0, box_pt[3] - page_height) * scale,
                ]
                if max(out_of_bounds) > 0.01:
                    sides = ("left", "top", "right", "bottom")
                    _add_issue(
                        issues,
                        detail,
                        slide_index,
                        slide_name,
                        "out_of_bounds",
                        out_of_bounds_px={
                            side: _rounded(value) for side, value in zip(sides, out_of_bounds)
                        },
                    )
                if element.get("kind") == "text":
                    _audit_text_element(
                        manifest,
                        element,
                        slide,
                        detail,
                        spans,
                        scale,
                        slide_index,
                        issues,
                    )
                elif element.get("kind") == "image":
                    _audit_image(
                        element,
                        detail,
                        slide,
                        slide_index,
                        dpi,
                        pdf_path,
                        issues,
                    )
            _audit_overlaps(slide, element_details, scale, slide_index, issues)
            slide_image = pdf_path.parent / "slides" / f"slide-{slide_index + 1:02d}.png"
            _audit_vector_shapes(
                slide,
                element_details,
                _drawing_rectangles(page),
                scale,
                slide_index,
                issues,
                slide_image if slide_image.is_file() else None,
            )

    native_objects = _inspect_native_objects(manifest, pdf_path)
    details = {
        "pdf_page_count": pdf_page_count,
        "manifest_slide_count": len(manifest.get("slides", [])),
        "slides": slide_details,
        "native_objects": native_objects,
    }
    result = {
        "scene": manifest.get("scene"),
        "title": manifest.get("title"),
        "dpi": dpi,
        "summary": _build_summary(issues, slide_details, native_objects),
        "details": details,
        "issues": issues,
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(
        json.dumps(result, ensure_ascii=False, indent=2, allow_nan=False) + "\n",
        encoding="utf-8",
    )
    return result
