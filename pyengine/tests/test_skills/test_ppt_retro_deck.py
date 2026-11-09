from __future__ import annotations

import re
import sys
import zipfile
from pathlib import Path

from lxml import etree
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

EXPECTED_SLIDES = ["cover", "agenda", "section", "data", "comparison", "conclusion", "thanks"]


def _visible_strings(deck: object) -> list[str]:
    values: list[str] = []
    for slide in deck.slides:
        for element in slide.elements:
            if element.text:
                values.append(element.text)
            values.extend(str(value) for row in element.meta.get("rows", []) for value in row)
            values.extend(str(value) for value in element.meta.get("categories", []))
            values.extend(series["name"] for series in element.meta.get("series", []))
    return values


def test_retro_deck_has_seven_chinese_slides_and_required_native_elements() -> None:
    from ppt_quality.retro_deck import build_retro_deck
    from ppt_quality.text_layout import intersects, out_of_bounds_px

    deck = build_retro_deck()

    assert deck.title == "统一网关稳定性专项复盘"
    assert (deck.width, deck.height) == (12_192_000, 6_858_000)
    assert [slide.name for slide in deck.slides] == EXPECTED_SLIDES
    assert all(slide.background == "#ECEFF1" for slide in deck.slides)
    assert not any(re.search(r"[A-Za-z]", value) for value in _visible_strings(deck))

    for number, slide in enumerate(deck.slides, start=1):
        assert slide.elements
        page_number = next(element for element in slide.elements if element.id == "page-number")
        assert page_number.text == f"{number} / 7"
        for element in slide.elements:
            assert all(isinstance(value, int) for value in element.box)
            assert out_of_bounds_px(element.box, deck.width, deck.height) == [0, 0, 0, 0]
            x, y, width, height = element.box
            assert x >= 457_200 and y >= 457_200
            assert x + width <= deck.width - 457_200
            assert y + height <= deck.height - 457_200

        cards = [element for element in slide.elements if element.role == "card"]
        for card in cards:
            assert card.meta.get("group")
            for text in slide.elements:
                if text.kind == "text" and intersects(card.box, text.box):
                    assert text.meta.get("group") == card.meta["group"]

    data = deck.slides[3]
    assert any(element.text == "演示数据，仅用于版式验收" for element in data.elements)
    assert any(element.kind == "chart" for element in data.elements)
    assert any(element.kind == "table" for element in deck.slides[4].elements)
    assert any(element.kind == "line" for element in deck.slides[2].elements)
    assert any(
        element.kind == "shape" and element.meta.get("shape") == "chevron"
        for element in deck.slides[2].elements
    )

    images = [
        element for slide in deck.slides for element in slide.elements if element.kind == "image"
    ]
    assert len(images) == 1
    assert images[0].meta["mode"] in {"cover", "contain"}
    with Image.open(images[0].meta["path"]) as image:
        assert image.format == "PNG"

    title_texts = [
        element for slide in deck.slides for element in slide.elements if element.role == "title"
    ]
    assert title_texts and all(element.font_family == "SimSun" for element in title_texts)
    body_texts = [
        element for slide in deck.slides for element in slide.elements if element.role == "body"
    ]
    assert body_texts and all(element.font_family == "Microsoft YaHei" for element in body_texts)


def test_defective_retro_deck_is_fully_corrected_with_auditable_actions() -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.retro_deck import build_retro_deck
    from ppt_quality.text_layout import out_of_bounds_px

    defective = build_retro_deck(defective=True)
    result = correct_deck(defective)

    assert {action["type"] for action in result.actions} >= {
        "bounds",
        "contrast",
        "shrink",
        "image_dpi",
    }
    for slide in result.deck.slides:
        for element in slide.elements:
            assert out_of_bounds_px(element.box, result.deck.width, result.deck.height) == [
                0,
                0,
                0,
                0,
            ]
            if element.kind == "text":
                assert element.meta["overflow_px"] == 0
            elif element.kind == "image":
                assert element.meta["upscale_factor"] <= 1.25


def test_corrected_retro_deck_builds_chart_xml_and_native_table(tmp_path: Path) -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.drawing import build_presentation
    from ppt_quality.retro_deck import build_retro_deck

    corrected = correct_deck(build_retro_deck(defective=True)).deck
    output = tmp_path / "retro.pptx"
    build_presentation(corrected, output, tmp_path / "assets")

    assert output.is_file() and output.stat().st_size > 0
    with zipfile.ZipFile(output) as archive:
        chart_names = [
            name
            for name in archive.namelist()
            if name.startswith("ppt/charts/chart") and name.endswith(".xml")
        ]
        assert chart_names
        chart = etree.fromstring(archive.read(chart_names[0]))
        chart_namespaces = {"c": "http://schemas.openxmlformats.org/drawingml/2006/chart"}
        assert chart.xpath("count(.//c:chart)", namespaces=chart_namespaces) == 1

        comparison = etree.fromstring(archive.read("ppt/slides/slide5.xml"))
        drawing_namespaces = {"a": "http://schemas.openxmlformats.org/drawingml/2006/main"}
        assert comparison.xpath("count(.//a:tbl)", namespaces=drawing_namespaces) == 1
