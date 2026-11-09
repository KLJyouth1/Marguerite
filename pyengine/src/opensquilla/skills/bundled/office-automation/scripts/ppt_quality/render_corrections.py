from __future__ import annotations

import copy

from ppt_quality.corrections import CorrectionResult
from ppt_quality.model import DeckSpec

EMU_PER_PIXEL_AT_144 = 6_350


def compensate_from_audit(deck: DeckSpec, report: dict) -> CorrectionResult:
    corrected = copy.deepcopy(deck)
    actions: list[dict] = []
    for issue in report.get("issues", []):
        if issue["type"] not in {"vector_alignment", "text_overflow"}:
            continue
        slide = corrected.slides[issue["slide_index"]]
        element = next(item for item in slide.elements if item.id == issue["element_id"])
        previous = element.box
        element.meta.setdefault("target_box", previous)
        x, y, width, height = element.box
        if issue["type"] == "vector_alignment":
            left, top, right, bottom = issue["signed_px"]
            element.box = (
                x - round(left * EMU_PER_PIXEL_AT_144),
                y - round(top * EMU_PER_PIXEL_AT_144),
                max(12_700, width + round((left - right) * EMU_PER_PIXEL_AT_144)),
                max(12_700, height + round((top - bottom) * EMU_PER_PIXEL_AT_144)),
            )
        else:
            overflow = issue["overflow_px"]
            left, top = overflow["left"], overflow["top"]
            right, bottom = overflow["right"], overflow["bottom"]
            element.box = (
                x - round(left * EMU_PER_PIXEL_AT_144),
                y - round(top * EMU_PER_PIXEL_AT_144),
                max(12_700, width + round((left + right) * EMU_PER_PIXEL_AT_144)),
                max(12_700, height + round((top + bottom) * EMU_PER_PIXEL_AT_144)),
            )
        if element.box != previous:
            actions.append(
                {
                    "type": "render_compensation",
                    "slide": slide.name,
                    "element": element.id,
                    "issue": issue["type"],
                    "before": previous,
                    "after": element.box,
                }
            )
    return CorrectionResult(corrected, actions)
