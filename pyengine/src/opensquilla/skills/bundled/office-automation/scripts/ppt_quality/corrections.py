from __future__ import annotations

import copy
from dataclasses import dataclass
from typing import Any

from PIL import Image

from ppt_quality.fonts import FontResolver
from ppt_quality.grid import Grid
from ppt_quality.metrics import emu_box_to_pixel
from ppt_quality.model import DeckSpec, Element
from ppt_quality.text_layout import (
    contrast_ratio,
    fit_text,
    image_cover_plan,
    intersects,
    out_of_bounds_px,
)


@dataclass
class CorrectionResult:
    deck: DeckSpec
    actions: list[dict[str, Any]]


def _action(slide: str, element: str, kind: str, **details: Any) -> dict[str, Any]:
    return {"slide": slide, "element": element, "type": kind, **details}


def _correct_bounds(
    deck: DeckSpec, slide_name: str, element: Element, actions: list[dict[str, Any]]
) -> None:
    overflow = out_of_bounds_px(element.box, deck.width, deck.height)
    if not any(overflow):
        return
    previous = element.box
    if "correction_box" in element.meta:
        element.box = tuple(element.meta["correction_box"])
    else:
        x, y, width, height = element.box
        x = min(max(0, x), deck.width - 1)
        y = min(max(0, y), deck.height - 1)
        element.box = (
            x,
            y,
            max(1, min(width, deck.width - x)),
            max(1, min(height, deck.height - y)),
        )
    actions.append(
        _action(
            slide_name, element.id, "bounds", before=previous, after=element.box, overflow=overflow
        )
    )


def _correct_text(
    slide_name: str, element: Element, resolver: FontResolver, actions: list[dict[str, Any]]
) -> None:
    required = 3.0 if element.font_size >= 24 else 4.5
    ratio = contrast_ratio(element.font_color, element.background)
    if ratio < required:
        choices = ("#17233D", "#FFFFFF")
        replacement = max(choices, key=lambda color: contrast_ratio(color, element.background))
        previous = element.font_color
        element.font_color = replacement
        actions.append(
            _action(
                slide_name, element.id, "contrast", before=previous, after=replacement, ratio=ratio
            )
        )
    x, y, x2, y2 = emu_box_to_pixel(element.box, dpi=144)
    result = fit_text(
        element.text or "",
        resolver.resolve(element.font_family),
        font_size_pt=element.font_size,
        min_font_size_pt=element.meta.get("min_font_size", 12),
        box_width_px=max(1, x2 - x),
        box_height_px=max(1, y2 - y),
        strategy=element.meta.get("fit_strategy", "shrink"),
        resolver=resolver,
    )
    previous_size = element.font_size
    element.font_size = result["font_size_pt"]
    element.meta["lines"] = result["lines"]
    element.meta["line_height_px"] = result["line_height_px"]
    element.meta["overflow_px"] = result["overflow_px"]
    element.meta["clipped"] = result["clipped"]
    for action in result["actions"]:
        actions.append(_action(slide_name, element.id, action.pop("type"), **action))
    if previous_size != element.font_size and not any(
        action["type"] == "shrink" and action["element"] == element.id for action in actions
    ):
        actions.append(
            _action(
                slide_name, element.id, "shrink", from_pt=previous_size, to_pt=element.font_size
            )
        )


def _correct_image(slide_name: str, element: Element, actions: list[dict[str, Any]]) -> None:
    path = element.meta.get("path")
    if not path:
        return
    with Image.open(path) as image:
        width, height = image.size
    x, y, x2, y2 = emu_box_to_pixel(element.box, dpi=144)
    plan = image_cover_plan(
        source_width=width,
        source_height=height,
        target_width_px=max(1, x2 - x),
        target_height_px=max(1, y2 - y),
        focus_x=element.meta.get("focus_x", 0.5),
        focus_y=element.meta.get("focus_y", 0.5),
    )
    if plan["upscale_factor"] > 1.25 and element.meta.get("high_dpi_path"):
        previous = path
        path = element.meta["high_dpi_path"]
        element.meta["path"] = path
        with Image.open(path) as image:
            width, height = image.size
        plan = image_cover_plan(
            source_width=width,
            source_height=height,
            target_width_px=max(1, x2 - x),
            target_height_px=max(1, y2 - y),
            focus_x=element.meta.get("focus_x", 0.5),
            focus_y=element.meta.get("focus_y", 0.5),
        )
        actions.append(_action(slide_name, element.id, "image_dpi", before=previous, after=path))
    element.meta["image_plan"] = plan
    element.meta["upscale_factor"] = plan["upscale_factor"]


def _allowed_overlap(first: Element, second: Element) -> bool:
    if first.role == "background" or second.role == "background":
        return True
    first_group = first.meta.get("group")
    return first_group is not None and first_group == second.meta.get("group")


def _correct_overlaps(deck: DeckSpec, actions: list[dict[str, Any]]) -> None:
    for slide in deck.slides:
        elements = slide.elements
        for index, first in enumerate(elements):
            for second in elements[index + 1 :]:
                if _allowed_overlap(first, second) or not intersects(first.box, second.box):
                    continue
                moving = second if "correction_box" in second.meta else first
                if "correction_box" not in moving.meta:
                    continue
                previous = moving.box
                moving.box = tuple(moving.meta["correction_box"])
                actions.append(
                    _action(slide.name, moving.id, "overlap", before=previous, after=moving.box)
                )


def _snap_deck_to_grid(deck: DeckSpec, actions: list[dict[str, Any]]) -> None:
    grid = Grid()
    for slide in deck.slides:
        changed = 0
        for element in slide.elements:
            if not element.meta.get("snap_to_grid", True):
                continue
            x, y, width, height = element.box
            snapped = (
                grid.snap(x),
                grid.snap(y),
                grid.snap(width) if element.kind == "line" else max(12_700, grid.snap(width)),
                grid.snap(height) if element.kind == "line" else max(12_700, grid.snap(height)),
            )
            if "correction_box" in element.meta:
                cx, cy, cw, ch = element.meta["correction_box"]
                element.meta["correction_box"] = (
                    grid.snap(cx),
                    grid.snap(cy),
                    grid.snap(cw) if element.kind == "line" else max(12_700, grid.snap(cw)),
                    grid.snap(ch) if element.kind == "line" else max(12_700, grid.snap(ch)),
                )
            if snapped != element.box:
                element.box = snapped
                changed += 1
        if changed:
            actions.append({"slide": slide.name, "type": "grid_snap", "changed_elements": changed})


def correct_deck(deck: DeckSpec) -> CorrectionResult:
    corrected = copy.deepcopy(deck)
    actions: list[dict[str, Any]] = []
    resolver = FontResolver()
    for slide in corrected.slides:
        for element in slide.elements:
            _correct_bounds(corrected, slide.name, element, actions)
        for element in slide.elements:
            if element.kind == "text":
                _correct_text(slide.name, element, resolver, actions)
            elif element.kind == "image":
                _correct_image(slide.name, element, actions)
    _snap_deck_to_grid(corrected, actions)
    _correct_overlaps(corrected, actions)
    return CorrectionResult(corrected, actions)
