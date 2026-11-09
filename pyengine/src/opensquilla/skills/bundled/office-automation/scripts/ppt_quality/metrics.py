from __future__ import annotations

import math
from typing import Any

import numpy as np

EMU_PER_INCH = 914_400


def emu_box_to_pixel(box: tuple[int, int, int, int], *, dpi: int) -> list[int]:
    x, y, width, height = box
    scale = dpi / EMU_PER_INCH
    return [math.floor(value * scale + 0.5) for value in (x, y, x + width, y + height)]


def measure_color_rect(
    image: np.ndarray,
    color: tuple[int, int, int],
    *,
    tolerance: int,
) -> list[int]:
    target = np.asarray(color, dtype=np.int16)
    distance = np.max(np.abs(image.astype(np.int16) - target), axis=2)
    ys, xs = np.nonzero(distance <= tolerance)
    if len(xs) == 0:
        raise ValueError(f"color {color} was not found within tolerance {tolerance}")
    return [int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1]


def summarize_bbox_error(expected: list[int], actual: list[int]) -> dict[str, Any]:
    signed = [a - e for a, e in zip(actual, expected, strict=True)]
    absolute = [abs(value) for value in signed]
    return {
        "expected_px": expected,
        "actual_px": actual,
        "signed_px": signed,
        "mean_absolute_px": sum(absolute) / len(absolute),
        "max_absolute_px": max(absolute),
    }


def measure_text_lines(image: np.ndarray, *, threshold: int = 200) -> dict[str, Any]:
    ink = np.min(image, axis=2) < threshold
    row_counts = np.count_nonzero(ink, axis=1)
    rows = np.nonzero(row_counts >= 5)[0]
    groups: list[list[int]] = []
    for row in rows:
        if not groups or row > groups[-1][-1] + 1:
            groups.append([int(row)])
        else:
            groups[-1].append(int(row))
    heights = [group[-1] - group[0] + 1 for group in groups]
    starts = [group[0] for group in groups]
    pitches = [later - earlier for earlier, later in zip(starts, starts[1:])]
    return {
        "line_count": len(groups),
        "line_heights_px": heights,
        "line_pitch_px": pitches[0]
        if len(pitches) == 1
        else (float(np.median(pitches)) if pitches else None),
        "line_starts_px": starts,
    }
