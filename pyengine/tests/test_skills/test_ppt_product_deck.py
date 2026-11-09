from __future__ import annotations

import sys
import zipfile
from pathlib import Path
from xml.etree import ElementTree

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

SLIDE_NAMES = ["cover", "agenda", "section", "data", "comparison", "conclusion", "thanks"]
SAFE_MARGIN = 457_200


def _build(defective: bool = False):
    from ppt_quality.product_deck import build_product_deck

    return build_product_deck(defective=defective)


def _element(deck, slide_name: str, element_id: str):
    slide = next(slide for slide in deck.slides if slide.name == slide_name)
    return next(element for element in slide.elements if element.id == element_id)


def _assert_valid_layout(deck) -> None:
    from ppt_quality.text_layout import intersects, out_of_bounds_px

    for slide in deck.slides:
        for element in slide.elements:
            assert all(type(value) is int for value in element.box)
            assert element.box[2] > 0 and element.box[3] > 0
            assert not any(out_of_bounds_px(element.box, deck.width, deck.height))
            if element.kind == "text":
                assert element.meta["overflow_px"] == 0
            if element.kind == "image":
                assert element.meta["upscale_factor"] <= 1.25
        for index, first in enumerate(slide.elements):
            for second in slide.elements[index + 1 :]:
                if not intersects(first.box, second.box):
                    continue
                if first.role == "background" or second.role == "background":
                    continue
                first_group = first.meta.get("group")
                pair = (slide.name, first.id, second.id)
                assert first_group is not None, pair
                assert first_group == second.meta.get("group"), pair


def test_product_deck_has_seven_low_density_product_launch_slides() -> None:
    deck = _build()

    assert deck.scene == "产品发布"
    assert "Marguerite Canvas 1.0" in deck.title
    assert (deck.width, deck.height) == (12_192_000, 6_858_000)
    assert [slide.name for slide in deck.slides] == SLIDE_NAMES
    for number, slide in enumerate(deck.slides, start=1):
        assert slide.background == "#050505"
        assert any(element.kind != "text" or element.text for element in slide.elements)
        page_number = next(element for element in slide.elements if element.id == "page-number")
        assert page_number.text == f"{number:02d} / 07"
        title = next(element for element in slide.elements if element.role == "title")
        assert title.font_family == "SimSun"
        assert title.font_size >= 30
        assert all(
            element.font_family == "Microsoft YaHei"
            for element in slide.elements
            if element.kind == "text" and element.role != "title"
        )
        for element in slide.elements:
            x, y, width, height = element.box
            assert x >= SAFE_MARGIN and y >= SAFE_MARGIN
            assert x + width <= deck.width - SAFE_MARGIN
            assert y + height <= deck.height - SAFE_MARGIN

    chart = _element(deck, "data", "launch-chart")
    assert chart.kind == "chart"
    assert chart.meta["chart_type"] in {"column", "line"}
    assert chart.meta["categories"]
    assert chart.meta["series"]
    assert all(
        len(series["values"]) == len(chart.meta["categories"]) for series in chart.meta["series"]
    )
    assert "演示数据，仅用于版式验收" in _element(deck, "data", "data-footer").text

    table = _element(deck, "comparison", "comparison-table")
    assert table.kind == "table" and len(table.meta["rows"]) >= 3
    image = _element(deck, "cover", "canvas-artwork")
    assert image.kind == "image" and image.meta["mode"] in {"cover", "contain"}
    with Image.open(image.meta["path"]) as generated:
        assert generated.format == "PNG"
    device_shapes = [
        element
        for slide in deck.slides
        for element in slide.elements
        if element.kind == "shape" and element.meta.get("illustration") == "product-device"
    ]
    assert len(device_shapes) >= 4
    colors = {
        value
        for slide in deck.slides
        for element in slide.elements
        for value in (element.fill, element.font_color)
        if value
    }
    assert {"#0A84FF", "#B7FF2E", "#FFFFFF"} <= colors


def test_good_deck_needs_no_defect_correction() -> None:
    from ppt_quality.corrections import correct_deck

    result = correct_deck(_build())

    _assert_valid_layout(result.deck)
    unexpected = {
        "bounds",
        "contrast",
        "shrink",
        "overlap",
        "image_dpi",
    } & {action["type"] for action in result.actions}
    assert not unexpected, result.actions


def test_defective_deck_is_fully_auto_corrected() -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.text_layout import contrast_ratio, out_of_bounds_px

    before = _build(defective=True)
    text = _element(before, "agenda", "agenda-detail")
    beam = _element(before, "thanks", "thanks-beam")
    image = _element(before, "cover", "canvas-artwork")
    assert contrast_ratio(text.font_color, text.background) < 4.5
    assert any(out_of_bounds_px(beam.box, before.width, before.height))
    assert image.meta["path"] != image.meta["high_dpi_path"]

    result = correct_deck(before)
    corrected_text = _element(result.deck, "agenda", "agenda-detail")
    corrected_beam = _element(result.deck, "thanks", "thanks-beam")
    corrected_image = _element(result.deck, "cover", "canvas-artwork")

    _assert_valid_layout(result.deck)
    assert corrected_text.font_size < text.font_size
    assert corrected_beam.box == tuple(corrected_beam.meta["correction_box"])
    assert corrected_image.meta["path"] == corrected_image.meta["high_dpi_path"]
    assert {"bounds", "contrast", "shrink", "image_dpi"} <= {
        action["type"] for action in result.actions
    }
    assert any(
        action["type"] == "bounds" and action["element"] == "thanks-beam"
        for action in result.actions
    )


def test_built_pptx_contains_native_chart_table_and_generated_image(tmp_path: Path) -> None:
    from ppt_quality.corrections import correct_deck
    from ppt_quality.drawing import build_presentation

    output = tmp_path / "marguerite-canvas.pptx"
    deck = correct_deck(_build()).deck
    build_presentation(deck, output, tmp_path / "assets")

    assert output.stat().st_size > 0
    namespaces = {
        "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
        "c": "http://schemas.openxmlformats.org/drawingml/2006/chart",
        "p": "http://schemas.openxmlformats.org/presentationml/2006/main",
    }
    with zipfile.ZipFile(output) as archive:
        names = archive.namelist()
        chart_names = [
            name for name in names if name.startswith("ppt/charts/chart") and name.endswith(".xml")
        ]
        assert chart_names
        chart = ElementTree.fromstring(archive.read(chart_names[0]))
        assert chart.find(".//c:barChart", namespaces) is not None
        assert chart.findall(".//c:ser", namespaces)
        assert chart.findall(".//c:cat//c:v", namespaces)
        assert any(name.startswith("ppt/media/") and name.endswith(".png") for name in names)
        comparison = ElementTree.fromstring(archive.read("ppt/slides/slide5.xml"))
        assert len(comparison.findall(".//a:tbl", namespaces)) == 1
        cover = ElementTree.fromstring(archive.read("ppt/slides/slide1.xml"))
        assert cover.findall(".//p:pic", namespaces)
