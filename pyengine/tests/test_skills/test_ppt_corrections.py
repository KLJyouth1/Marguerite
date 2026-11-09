from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def test_corrections_fix_contrast_bounds_text_and_record_actions() -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.model import DeckSpec, Element, SlideSpec

    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="slide",
                elements=[
                    Element(
                        id="title",
                        kind="text",
                        box=(-1000, 0, 900_000, 300_000),
                        text="这是一段需要缩字号且超出页面边界的长文本内容。",
                        font_size=20,
                        font_color="#777777",
                        background="#FFFFFF",
                        meta={"correction_box": (457_200, 457_200, 2_000_000, 1_000_000)},
                    )
                ],
            )
        ],
    )
    result = correct_deck(deck)
    element = result.deck.slides[0].elements[0]
    assert element.box == (457_200, 457_200, 1_993_900, 1_003_300)
    assert element.font_color == "#17233D"
    assert element.font_size < 20
    assert result.actions
    assert {action["type"] for action in result.actions} >= {"bounds", "contrast", "shrink"}


def test_corrections_snap_final_boxes_to_point_grid() -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.model import DeckSpec, Element, SlideSpec

    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="slide",
                elements=[
                    Element(id="shape", kind="shape", box=(100_003, 200_004, 500_005, 600_006))
                ],
            )
        ],
    )
    result = correct_deck(deck)
    assert result.deck.slides[0].elements[0].box == (101_600, 203_200, 495_300, 596_900)


def test_render_compensation_applies_signed_pixel_residuals() -> None:
    from ppt_quality.model import DeckSpec, Element, SlideSpec
    from ppt_quality.render_corrections import compensate_from_audit

    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="slide",
                elements=[
                    Element(
                        id="shape", kind="shape", box=(1_000_000, 2_000_000, 3_000_000, 4_000_000)
                    )
                ],
            )
        ],
    )
    report = {
        "issues": [
            {
                "type": "vector_alignment",
                "slide_index": 0,
                "element_id": "shape",
                "signed_px": [2, 4, -6, 2],
            }
        ]
    }
    result = compensate_from_audit(deck, report)
    assert result.deck.slides[0].elements[0].box == (987_300, 1_974_600, 3_050_800, 4_012_700)
    assert result.deck.slides[0].elements[0].meta["target_box"] == (
        1_000_000,
        2_000_000,
        3_000_000,
        4_000_000,
    )
    assert result.actions[0]["type"] == "render_compensation"


def test_overlap_correction_uses_deterministic_safe_box() -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.model import DeckSpec, Element, SlideSpec
    from ppt_quality.text_layout import intersects

    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="slide",
                elements=[
                    Element(id="a", kind="shape", box=(100, 100, 500, 500)),
                    Element(
                        id="b",
                        kind="shape",
                        box=(200, 200, 500, 500),
                        meta={"correction_box": (800_000, 800_000, 500, 500)},
                    ),
                ],
            )
        ],
    )
    result = correct_deck(deck)
    first, second = result.deck.slides[0].elements
    assert not intersects(first.box, second.box)
    assert any(action["type"] == "overlap" for action in result.actions)


def test_image_correction_replaces_low_dpi_asset(tmp_path: Path) -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.model import DeckSpec, Element, SlideSpec

    low = tmp_path / "low.png"
    high = tmp_path / "high.png"
    Image.new("RGB", (100, 100), "red").save(low)
    Image.new("RGB", (800, 800), "red").save(high)
    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="slide",
                elements=[
                    Element(
                        id="image",
                        kind="image",
                        box=(0, 0, 2_540_000, 2_540_000),
                        meta={"path": str(low), "high_dpi_path": str(high)},
                    )
                ],
            )
        ],
    )
    result = correct_deck(deck)
    element = result.deck.slides[0].elements[0]
    assert element.meta["path"] == str(high)
    assert element.meta["upscale_factor"] <= 1.25
    assert any(action["type"] == "image_dpi" for action in result.actions)
