from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
import pytest

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def test_emu_box_to_pixel_uses_render_resolution() -> None:
    from ppt_quality.metrics import emu_box_to_pixel

    assert emu_box_to_pixel((0, 6350, 12_700, 19_050), dpi=144) == [0, 1, 2, 4]
    assert emu_box_to_pixel((1_000_000, 800_000, 3_345_678, 2_034_567), dpi=144) == [
        157,
        126,
        684,
        446,
    ]


def test_ooxml_benchmark_preserves_odd_emu_coordinates(tmp_path: Path) -> None:
    from ppt_quality.route_benchmark import BENCHMARK_SHAPES, SLIDE_EMU, build_ooxml_benchmark
    from pptx import Presentation

    output = tmp_path / "ooxml.pptx"
    build_ooxml_benchmark(output)
    presentation = Presentation(output)
    assert (presentation.slide_width, presentation.slide_height) == SLIDE_EMU
    shapes = {shape.name: shape for shape in presentation.slides[0].shapes}
    for spec in BENCHMARK_SHAPES:
        shape = shapes[spec["name"]]
        assert (shape.left, shape.top, shape.width, shape.height) == spec["box"]


def test_ooxml_benchmark_text_box_xml_round_trip(tmp_path: Path) -> None:
    from ppt_quality.route_benchmark import TEXT_BOX, build_ooxml_benchmark, inspect_text_box

    output = tmp_path / "ooxml.pptx"
    build_ooxml_benchmark(output)
    result = inspect_text_box(output)
    assert result["box"] == list(TEXT_BOX)
    assert result["paragraph_run_sizes"] == [[2800], [1800]]
    assert result["wrap"] == "none"


def test_measure_color_rect_recovers_exact_pixel_bounds() -> None:
    from ppt_quality.metrics import measure_color_rect

    image = np.full((1080, 1920, 3), 255, dtype=np.uint8)
    color = (10, 20, 30)
    image[201:401, 101:501] = color
    assert measure_color_rect(image, color, tolerance=0) == [101, 201, 501, 401]


def test_bbox_error_reports_signed_and_absolute_deviation() -> None:
    from ppt_quality.metrics import summarize_bbox_error

    result = summarize_bbox_error([100, 200, 500, 400], [101, 198, 499, 402])
    assert result["signed_px"] == [1, -2, -1, 2]
    assert result["mean_absolute_px"] == pytest.approx(1.5)
    assert result["max_absolute_px"] == 2


def test_render_pdf_pages_writes_full_resolution_images(tmp_path: Path) -> None:
    import pymupdf
    from PIL import Image
    from ppt_quality.render import render_pdf_pages

    source = tmp_path / "source.pdf"
    document = pymupdf.open()
    for _ in range(2):
        document.new_page(width=960, height=540)
    document.save(source)
    document.close()
    paths = render_pdf_pages(source, tmp_path / "rendered", dpi=144)
    assert len(paths) == 2
    assert all(path.name.startswith("slide-") for path in paths)
    assert Image.open(paths[0]).size == (1920, 1080)


def test_measure_text_lines_recovers_ink_height_and_pitch() -> None:
    from ppt_quality.metrics import measure_text_lines

    image = np.full((200, 600, 3), 255, dtype=np.uint8)
    image[20:40, 30:180] = 0
    image[80:105, 30:180] = 0
    result = measure_text_lines(image)
    assert result["line_count"] == 2
    assert result["line_heights_px"] == [20, 25]
    assert result["line_pitch_px"] == 60
