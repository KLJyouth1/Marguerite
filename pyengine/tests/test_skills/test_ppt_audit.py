from __future__ import annotations

import json
import sys
from pathlib import Path

import pymupdf
import pytest
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

EMU_PER_POINT = 12_700
PAGE_WIDTH = 960
PAGE_HEIGHT = 540


def box(x: float, y: float, width: float, height: float) -> list[int]:
    return [round(value * EMU_PER_POINT) for value in (x, y, width, height)]


def manifest(elements: list[dict]) -> dict:
    return {
        "scene": "unit-test",
        "title": "render audit",
        "dpi": 144,
        "page": {"width": 12_192_000, "height": 6_858_000},
        "slides": [{"name": "slide-1", "background": "#FFFFFF", "elements": elements}],
    }


def text_element(
    element_id: str,
    text: str,
    element_box: list[int],
    **overrides: object,
) -> dict:
    element = {
        "id": element_id,
        "kind": "text",
        "box": element_box,
        "z": 1,
        "text": text,
        "font_family": "Arial",
        "font_size": 18,
        "font_color": "#000000",
        "background": "#FFFFFF",
        "meta": {},
    }
    element.update(overrides)
    return element


def shape_element(element_id: str, element_box: list[int], **overrides: object) -> dict:
    element = {
        "id": element_id,
        "kind": "shape",
        "box": element_box,
        "z": 0,
        "fill": "#FFFFFF",
        "meta": {},
    }
    element.update(overrides)
    return element


def blank_pdf(path: Path):
    document = pymupdf.open()
    page = document.new_page(width=PAGE_WIDTH, height=PAGE_HEIGHT)
    return document, page


def run_audit(deck_manifest: dict, pdf_path: Path, output_path: Path) -> dict:
    from ppt_quality.audit import audit_manifest

    result = audit_manifest(deck_manifest, pdf_path, output_path)
    assert json.loads(output_path.read_text(encoding="utf-8")) == result
    return result


def test_font_fallback_flags_undeclared_replacement(tmp_path: Path) -> None:
    pdf_path = tmp_path / "fallback.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text((92, 100), "Fallback", fontname="helv", fontsize=18)
    document.save(pdf_path)
    document.close()
    deck_manifest = manifest(
        [text_element("copy", "Fallback", box(90, 70, 250, 50), font_family="Georgia")]
    )

    result = run_audit(deck_manifest, pdf_path, tmp_path / "audit.json")

    assert result["summary"]["font_fallback_count"] == 1
    assert result["summary"]["silent_font_fallback_count"] == 1
    issue = next(issue for issue in result["issues"] if issue["type"] == "font_fallback")
    assert issue["element_id"] == "copy"
    assert issue["expected_font"] == "Georgia"
    assert issue["actual_font"] == "Helvetica"
    assert result["summary"]["passed"] is False


def test_arial_and_pdf_helvetica_alias_do_not_count_as_fallback(tmp_path: Path) -> None:
    pdf_path = tmp_path / "alias.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text((92, 100), "Alias", fontname="helv", fontsize=18)
    document.save(pdf_path)
    document.close()

    result = run_audit(
        manifest([text_element("copy", "Alias", box(90, 70, 250, 50))]),
        pdf_path,
        tmp_path / "audit.json",
    )

    assert result["summary"]["font_fallback_count"] == 0
    assert result["summary"]["silent_font_fallback_count"] == 0


def test_repeated_text_is_matched_to_the_nearest_element(tmp_path: Path) -> None:
    pdf_path = tmp_path / "repeated.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text((92, 100), "Same", fontname="helv", fontsize=18)
    page.insert_text((392, 100), "Same", fontname="helv", fontsize=18)
    document.save(pdf_path)
    document.close()
    first = text_element("first", "Same", box(90, 70, 100, 50))
    second = text_element("second", "Same", box(390, 70, 100, 50))

    result = run_audit(manifest([first, second]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["missing_text_count"] == 0
    assert result["summary"]["text_overflow_count"] == 0


def test_text_overflow_uses_actual_pdf_span_bbox(tmp_path: Path) -> None:
    pdf_path = tmp_path / "overflow.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text((92, 100), "This text overflows its box", fontname="helv", fontsize=18)
    document.save(pdf_path)
    document.close()

    result = run_audit(
        manifest([text_element("copy", "This text overflows its box", box(90, 70, 55, 50))]),
        pdf_path,
        tmp_path / "audit.json",
    )

    assert result["summary"]["text_overflow_count"] == 1
    assert result["summary"]["max_text_overflow_px"] > 20
    issue = next(issue for issue in result["issues"] if issue["type"] == "text_overflow")
    assert issue["element_id"] == "copy"
    assert issue["overflow_px"]["right"] > 20
    assert result["summary"]["passed"] is False


def test_contrast_uses_actual_span_color_and_wcag_threshold(tmp_path: Path) -> None:
    pdf_path = tmp_path / "contrast.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text(
        (92, 100),
        "Low contrast",
        fontname="helv",
        fontsize=18,
        color=(0.7, 0.7, 0.7),
    )
    document.save(pdf_path)
    document.close()

    result = run_audit(
        manifest([text_element("copy", "Low contrast", box(90, 70, 250, 50))]),
        pdf_path,
        tmp_path / "audit.json",
    )

    assert result["summary"]["min_contrast_ratio"] < 4.5
    issue = next(issue for issue in result["issues"] if issue["type"] == "contrast")
    assert issue["required_ratio"] == 4.5
    assert issue["actual_color"] == "#B3B3B3"
    assert result["summary"]["passed"] is False


def test_opaque_high_z_shape_occludes_text(tmp_path: Path) -> None:
    pdf_path = tmp_path / "occlusion.pdf"
    document, page = blank_pdf(pdf_path)
    page.insert_text((112, 140), "Covered", fontname="helv", fontsize=18)
    page.draw_rect(pymupdf.Rect(100, 100, 300, 170), color=None, fill=(0, 0, 0))
    document.save(pdf_path)
    document.close()
    card = shape_element("card", box(100, 100, 200, 70), z=2, fill="#000000")
    copy = text_element("copy", "Covered", box(100, 100, 200, 70), z=1)

    result = run_audit(manifest([copy, card]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["occlusion_count"] == 1
    assert result["summary"]["element_overlap_count"] == 0
    issue = next(issue for issue in result["issues"] if issue["type"] == "occlusion")
    assert issue["element_id"] == "copy"
    assert issue["covered_by"] == "card"
    assert result["summary"]["passed"] is False


def test_unintended_shape_overlap_is_counted(tmp_path: Path) -> None:
    pdf_path = tmp_path / "overlap.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(100, 100, 220, 170), color=None, fill=(1, 1, 1))
    page.draw_rect(pymupdf.Rect(180, 130, 300, 210), color=None, fill=(1, 1, 1))
    document.save(pdf_path)
    document.close()
    first = shape_element("first", box(100, 100, 120, 70))
    second = shape_element("second", box(180, 130, 120, 80), z=1)

    result = run_audit(manifest([first, second]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 1
    assert result["summary"]["occlusion_count"] == 0
    assert result["summary"]["passed"] is False


def test_grouped_card_below_text_is_allowed(tmp_path: Path) -> None:
    pdf_path = tmp_path / "group.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(100, 100, 300, 170), color=None, fill=(1, 1, 1))
    page.insert_text((112, 140), "Allowed", fontname="helv", fontsize=18)
    document.save(pdf_path)
    document.close()
    card = shape_element("card", box(100, 100, 200, 70), z=0, meta={"group": "hero"})
    copy = text_element(
        "copy",
        "Allowed",
        box(100, 100, 200, 70),
        z=1,
        meta={"group": "hero"},
    )

    result = run_audit(manifest([card, copy]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 0
    assert result["summary"]["occlusion_count"] == 0
    assert result["summary"]["vector_shape_unmatched_count"] == 0
    assert result["summary"]["passed"] is True


def test_native_chart_and_table_counts_come_from_pptx_xml(tmp_path: Path) -> None:
    from pptx import Presentation
    from pptx.chart.data import ChartData
    from pptx.enum.chart import XL_CHART_TYPE
    from pptx.util import Emu

    pptx_path = tmp_path / "native.pptx"
    presentation = Presentation()
    presentation.slide_width = 12_192_000
    presentation.slide_height = 6_858_000
    slide = presentation.slides.add_slide(presentation.slide_layouts[6])
    chart_data = ChartData()
    chart_data.categories = ["A"]
    chart_data.add_series("Series", (1,))
    slide.shapes.add_chart(
        XL_CHART_TYPE.COLUMN_CLUSTERED,
        Emu(100_000),
        Emu(100_000),
        Emu(2_000_000),
        Emu(1_000_000),
        chart_data,
    )
    slide.shapes.add_table(
        1,
        1,
        Emu(100_000),
        Emu(1_300_000),
        Emu(1_000_000),
        Emu(500_000),
    )
    bitmap_path = tmp_path / "bitmap.png"
    Image.new("RGB", (8, 8), "red").save(bitmap_path)
    slide.shapes.add_picture(str(bitmap_path), Emu(100_000), Emu(2_000_000))
    presentation.save(pptx_path)
    pdf_path = tmp_path / "native.pdf"
    document, _ = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()

    result = run_audit(manifest([]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["native_chart_count"] == 1
    assert result["summary"]["native_table_count"] == 1
    assert result["details"]["native_objects"]["chart_files"] == ["ppt/charts/chart1.xml"]


def test_image_upscale_is_computed_from_source_and_144dpi_box(tmp_path: Path) -> None:
    image_path = tmp_path / "small.png"
    Image.new("RGB", (10, 10), "red").save(image_path)
    pdf_path = tmp_path / "image.pdf"
    document, _ = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()
    image = {
        "id": "photo",
        "kind": "image",
        "box": box(50, 50, 100, 100),
        "z": 0,
        "meta": {"path": str(image_path)},
    }

    result = run_audit(manifest([image]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["image_upscale_max"] == pytest.approx(20.0)
    issue = next(issue for issue in result["issues"] if issue["type"] == "image_upscale")
    assert issue["element_id"] == "photo"
    assert issue["upscale_factor"] == pytest.approx(20.0)
    assert result["summary"]["passed"] is False


def test_vector_matching_uses_fill_and_curve_bounds(tmp_path: Path) -> None:
    pdf_path = tmp_path / "curve-color.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(page.rect, color=None, fill=(1, 1, 1))
    page.draw_circle(pymupdf.Point(150, 150), 50, color=None, fill=(46 / 255, 117 / 255, 182 / 255))
    document.save(pdf_path)
    document.close()
    expected = shape_element("blue-circle", box(100, 100, 100, 100), fill="#2E75B6")

    result = run_audit(manifest([expected]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["vector_shape_unmatched_count"] == 0
    assert result["summary"]["alignment_max_px"] <= 2


def test_grouped_image_inside_frame_is_not_an_overlap(tmp_path: Path) -> None:
    pdf_path = tmp_path / "image-frame.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(100, 100, 300, 240), color=None, fill=(1, 1, 1))
    document.save(pdf_path)
    document.close()
    frame = shape_element("frame", box(100, 100, 200, 140), meta={"group": "hero"})
    image = {
        "id": "image",
        "kind": "image",
        "box": box(110, 110, 180, 120),
        "z": 1,
        "meta": {"group": "hero"},
    }

    result = run_audit(manifest([frame, image]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 0


def test_zero_area_connector_is_not_an_overlap(tmp_path: Path) -> None:
    pdf_path = tmp_path / "zero-area.pdf"
    document, page = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()
    connector = {
        "id": "connector",
        "kind": "line",
        "box": box(100, 100, 100, 0),
        "z": 0,
        "meta": {},
    }
    card = shape_element("card", box(100, 90, 200, 140))

    result = run_audit(manifest([connector, card]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 0


def test_illustration_group_shapes_are_not_unintended_overlap(tmp_path: Path) -> None:
    pdf_path = tmp_path / "illustration.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(100, 100, 300, 240), color=None, fill=(1, 1, 1))
    document.save(pdf_path)
    document.close()
    first = shape_element(
        "shell",
        box(100, 100, 200, 140),
        meta={"group": "device", "illustration": "device"},
    )
    second = shape_element(
        "node",
        box(110, 110, 180, 120),
        z=1,
        meta={"group": "device", "illustration": "device"},
    )

    result = run_audit(manifest([first, second]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 0


def test_background_role_overlap_is_intentional(tmp_path: Path) -> None:
    pdf_path = tmp_path / "background-role.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(100, 100, 300, 240), color=None, fill=(1, 1, 1))
    document.save(pdf_path)
    document.close()
    background = shape_element("background", box(100, 100, 200, 140), role="background")
    foreground = shape_element("foreground", box(110, 110, 180, 120))

    result = run_audit(manifest([background, foreground]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["element_overlap_count"] == 0
    assert result["summary"]["alignment_excluded_count"] == 1


def test_raster_connected_components_measure_shape_alignment(tmp_path: Path) -> None:
    pdf_path = tmp_path / "render" / "raster.pdf"
    pdf_path.parent.mkdir(parents=True)
    document, page = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()
    slide_dir = tmp_path / "render" / "slides"
    slide_dir.mkdir(parents=True)
    image = Image.new("RGB", (1920, 1080), "white")
    from PIL import ImageDraw

    ImageDraw.Draw(image).rounded_rectangle((100, 100, 299, 199), radius=20, fill="#2E75B6")
    image.save(slide_dir / "slide-01.png")
    expected = shape_element("rounded", box(50, 50, 100, 50), fill="#2E75B6")

    result = run_audit(manifest([expected]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["vector_shape_unmatched_count"] == 0
    assert result["summary"]["alignment_max_px"] == 0


def test_raster_regions_of_one_frame_are_measured_as_a_union(tmp_path: Path) -> None:
    pdf_path = tmp_path / "render" / "split.pdf"
    pdf_path.parent.mkdir(parents=True)
    document, page = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()
    slide_dir = tmp_path / "render" / "slides"
    slide_dir.mkdir(parents=True)
    image = Image.new("RGB", (1920, 1080), "white")
    from PIL import ImageDraw

    draw = ImageDraw.Draw(image)
    draw.rectangle((100, 100, 299, 139), fill="#2E75B6")
    draw.rectangle((100, 250, 299, 299), fill="#2E75B6")
    image.save(slide_dir / "slide-01.png")
    expected = shape_element("split-frame", box(50, 50, 100, 100), fill="#2E75B6")

    result = run_audit(manifest([expected]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["vector_shape_unmatched_count"] == 0
    assert result["summary"]["alignment_max_px"] == 0


def test_audit_uses_immutable_target_box_during_compensation(tmp_path: Path) -> None:
    pdf_path = tmp_path / "render" / "target.pdf"
    pdf_path.parent.mkdir(parents=True)
    document, page = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()
    slide_dir = tmp_path / "render" / "slides"
    slide_dir.mkdir(parents=True)
    image = Image.new("RGB", (1920, 1080), "white")
    from PIL import ImageDraw

    ImageDraw.Draw(image).rectangle((100, 100, 299, 199), fill="#2E75B6")
    image.save(slide_dir / "slide-01.png")
    expected = shape_element(
        "compensated",
        box(60, 60, 100, 50),
        fill="#2E75B6",
        meta={"target_box": box(50, 50, 100, 50)},
    )

    result = run_audit(manifest([expected]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["alignment_max_px"] == 0
    assert result["summary"]["vector_shape_unmatched_count"] == 0


def test_vector_alignment_and_unmatched_shape_are_machine_readable(tmp_path: Path) -> None:
    pdf_path = tmp_path / "vectors.pdf"
    document, page = blank_pdf(pdf_path)
    page.draw_rect(pymupdf.Rect(101, 100, 201, 150), color=None, fill=(1, 1, 1))
    document.save(pdf_path)
    document.close()
    aligned = shape_element("aligned", box(100, 100, 100, 50))
    missing = shape_element("missing", box(400, 100, 100, 50))

    result = run_audit(manifest([aligned, missing]), pdf_path, tmp_path / "audit.json")

    assert result["summary"]["alignment_mean_px"] == pytest.approx(1.0)
    assert result["summary"]["alignment_max_px"] == 2.0
    assert result["summary"]["vector_shape_unmatched_count"] == 1
    assert result["summary"]["passed"] is False


def test_missing_manifest_text_is_an_issue(tmp_path: Path) -> None:
    pdf_path = tmp_path / "missing.pdf"
    document, _ = blank_pdf(pdf_path)
    document.save(pdf_path)
    document.close()

    result = run_audit(
        manifest([text_element("missing-copy", "Not rendered", box(90, 70, 250, 50))]),
        pdf_path,
        tmp_path / "audit.json",
    )

    assert result["summary"]["missing_text_count"] == 1
    issue = next(issue for issue in result["issues"] if issue["type"] == "missing_text")
    assert issue["element_id"] == "missing-copy"
    assert result["summary"]["passed"] is False
