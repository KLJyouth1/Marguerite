from __future__ import annotations

import json
import sys
import zipfile
from pathlib import Path
from typing import Any

import numpy as np
import pymupdf as fitz
from com_provider import export_pdf
from lxml import etree
from PIL import Image
from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.enum.shapes import MSO_SHAPE
from pptx.oxml.ns import qn
from pptx.oxml.xmlchemy import OxmlElement
from pptx.util import Emu, Pt

from ppt_quality.metrics import (
    emu_box_to_pixel,
    measure_color_rect,
    measure_text_lines,
    summarize_bbox_error,
)

SLIDE_EMU = (12_192_000, 6_858_000)
DPI = 144
FONT = "Microsoft YaHei"
TEXT_BOX = (1_000_000, 5_000_000, 8_000_000, 1_200_000)
BENCHMARK_SHAPES = [
    {
        "name": "BENCH_CYAN",
        "box": (1_000_000, 800_000, 2_345_678, 1_234_567),
        "color": (0, 166, 214),
    },
    {
        "name": "BENCH_ORANGE",
        "box": (4_500_001, 1_800_001, 3_456_789, 2_345_679),
        "color": (242, 107, 58),
    },
    {
        "name": "BENCH_GREEN",
        "box": (9_000_003, 900_003, 1_987_653, 3_456_789),
        "color": (42, 168, 118),
    },
]


def _set_run_font(run: Any, size: int) -> None:
    run.font.name = FONT
    run.font.size = Pt(size)
    run.font.color.rgb = RGBColor(23, 35, 61)
    properties = run._r.get_or_add_rPr()
    east_asian = properties.find(qn("a:ea"))
    if east_asian is None:
        east_asian = OxmlElement("a:ea")
        properties.append(east_asian)
    east_asian.set("typeface", FONT)
    properties.set("lang", "zh-CN")


def _add_direct_text(slide: Any) -> None:
    shape = slide.shapes.add_textbox(*(Emu(value) for value in TEXT_BOX))
    shape.name = "BENCH_TEXT"
    frame = shape.text_frame
    frame.clear()
    frame.margin_left = frame.margin_right = frame.margin_top = frame.margin_bottom = 0
    first = frame.paragraphs[0]
    first.space_before = first.space_after = Pt(0)
    _set_run_font(first.add_run(), 28)
    first.runs[0].text = "评审级版式 / Layout 2026"
    second = frame.add_paragraph()
    second.space_before = second.space_after = Pt(0)
    _set_run_font(second.add_run(), 18)
    second.runs[0].text = "整数 EMU · 精确对齐"


def build_ooxml_benchmark(output: Path) -> None:
    presentation = Presentation()
    presentation.slide_width, presentation.slide_height = SLIDE_EMU
    slide = presentation.slides.add_slide(presentation.slide_layouts[6])
    for spec in BENCHMARK_SHAPES:
        shape = slide.shapes.add_shape(
            MSO_SHAPE.RECTANGLE,
            *(Emu(value) for value in spec["box"]),
        )
        shape.name = spec["name"]
        shape.fill.solid()
        shape.fill.fore_color.rgb = RGBColor(*spec["color"])
        shape.line.fill.background()
    _add_direct_text(slide)
    output.parent.mkdir(parents=True, exist_ok=True)
    presentation.save(output)


def inspect_text_box(source: Path) -> dict[str, Any]:
    namespaces = {
        "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
        "p": "http://schemas.openxmlformats.org/presentationml/2006/main",
    }
    with zipfile.ZipFile(source) as archive:
        root = etree.fromstring(archive.read("ppt/slides/slide1.xml"))
    shape = next(
        item
        for item in root.xpath("//p:sp", namespaces=namespaces)
        if item.xpath("./p:nvSpPr/p:cNvPr/@name", namespaces=namespaces) == ["BENCH_TEXT"]
    )
    transform = shape.find("p:spPr/a:xfrm", namespaces=namespaces)
    offset = transform.find("a:off", namespaces=namespaces)
    extent = transform.find("a:ext", namespaces=namespaces)
    body = shape.find("p:txBody/a:bodyPr", namespaces=namespaces)
    return {
        "box": [
            int(offset.get("x")),
            int(offset.get("y")),
            int(extent.get("cx")),
            int(extent.get("cy")),
        ],
        "paragraph_run_sizes": [
            [
                int(run_properties.get("sz")) if run_properties.get("sz") else None
                for run_properties in paragraph.findall("a:r/a:rPr", namespaces=namespaces)
            ]
            for paragraph in shape.findall("p:txBody/a:p", namespaces=namespaces)
        ],
        "wrap": body.get("wrap"),
    }


def _office_rgb(color: tuple[int, int, int]) -> int:
    red, green, blue = color
    return red | (green << 8) | (blue << 16)


def build_com_benchmark(output: Path) -> None:
    import pythoncom
    import win32com.client

    output.parent.mkdir(parents=True, exist_ok=True)
    pythoncom.CoInitialize()
    app = win32com.client.DispatchEx("KWPP.Application")
    previous_security = app.AutomationSecurity
    previous_alerts = app.DisplayAlerts
    presentation = None
    try:
        app.AutomationSecurity = 3
        app.DisplayAlerts = 0
        presentation = app.Presentations.Add()
        presentation.PageSetup.SlideWidth = 960.0
        presentation.PageSetup.SlideHeight = 540.0
        slide = presentation.Slides.Add(1, 12)
        for spec in BENCHMARK_SHAPES:
            left, top, width, height = (value / 12_700 for value in spec["box"])
            shape = slide.Shapes.AddShape(1, left, top, width, height)
            shape.Name = spec["name"]
            shape.Fill.Solid()
            shape.Fill.ForeColor.RGB = _office_rgb(spec["color"])
            shape.Line.Visible = 0
        left, top, width, height = (value / 12_700 for value in TEXT_BOX)
        text = slide.Shapes.AddTextbox(1, left, top, width, height)
        text.Name = "BENCH_TEXT"
        text.TextFrame.MarginLeft = text.TextFrame.MarginRight = 0
        text.TextFrame.MarginTop = text.TextFrame.MarginBottom = 0
        text.TextFrame.TextRange.Text = "评审级版式 / Layout 2026\r整数 EMU · 精确对齐"
        text.TextFrame.TextRange.Font.Name = FONT
        text.TextFrame.TextRange.Font.Size = 28
        text.TextFrame.TextRange.Font.Color.RGB = _office_rgb((23, 35, 61))
        text.TextFrame.TextRange.ParagraphFormat.SpaceBefore = 0
        text.TextFrame.TextRange.ParagraphFormat.SpaceAfter = 0
        text.TextFrame.TextRange.Paragraphs(2).Font.Size = 18
        presentation.SaveAs(str(output.resolve()), 24)
    finally:
        app.AutomationSecurity = previous_security
        app.DisplayAlerts = previous_alerts
        if presentation is not None:
            presentation.Close()
        pythoncom.CoUninitialize()


def render_with_wps(source: Path, pdf: Path, png: Path) -> None:
    export_pdf(
        {
            "input_path": str(source),
            "output_path": str(pdf),
            "allow_overwrite": True,
            "application": "wps",
            "timeout_seconds": 90,
        },
        "ppt",
    )
    with fitz.open(pdf) as document:
        pixmap = document[0].get_pixmap(matrix=fitz.Matrix(2, 2), alpha=False)
        pixmap.save(png)


def _measure_route(png: Path) -> dict[str, Any]:
    image = np.asarray(Image.open(png).convert("RGB"))
    shapes = []
    for spec in BENCHMARK_SHAPES:
        expected = emu_box_to_pixel(spec["box"], dpi=DPI)
        actual = measure_color_rect(image, spec["color"], tolerance=35)
        shapes.append({"name": spec["name"], **summarize_bbox_error(expected, actual)})
    errors = [abs(value) for shape in shapes for value in shape["signed_px"]]
    x, y, x2, y2 = emu_box_to_pixel(TEXT_BOX, dpi=DPI)
    text = measure_text_lines(image[y:y2, x:x2])
    return {
        "png": str(png),
        "shape_boundary": shapes,
        "shape_mean_absolute_px": sum(errors) / len(errors),
        "shape_max_absolute_px": max(errors),
        "text_ink": text,
    }


def run_benchmark(output_dir: Path) -> dict[str, Any]:
    output_dir.mkdir(parents=True, exist_ok=True)
    com_pptx = output_dir / "com.pptx"
    ooxml_pptx = output_dir / "ooxml.pptx"
    build_com_benchmark(com_pptx)
    build_ooxml_benchmark(ooxml_pptx)
    routes = {}
    for route, source in (("com", com_pptx), ("ooxml", ooxml_pptx)):
        pdf = output_dir / f"{route}.pdf"
        png = output_dir / f"{route}.png"
        render_with_wps(source, pdf, png)
        routes[route] = {
            "pptx": str(source),
            "pdf": str(pdf),
            **_measure_route(png),
            "text_box_xml": inspect_text_box(source),
        }
    com_pitch = routes["com"]["text_ink"]["line_pitch_px"]
    ooxml_pitch = routes["ooxml"]["text_ink"]["line_pitch_px"]
    report = {
        "render": {"backend": "WPS COM PDF + PyMuPDF", "width": 1920, "height": 1080, "dpi": DPI},
        "design_text_box_emu": TEXT_BOX,
        "routes": routes,
        "comparison": {
            "com_text_box_signed_delta_emu": [
                actual - design
                for actual, design in zip(routes["com"]["text_box_xml"]["box"], TEXT_BOX)
            ],
            "ooxml_text_box_signed_delta_emu": [
                actual - design
                for actual, design in zip(routes["ooxml"]["text_box_xml"]["box"], TEXT_BOX)
            ],
            "shape_mae_delta_com_minus_ooxml_px": (
                routes["com"]["shape_mean_absolute_px"] - routes["ooxml"]["shape_mean_absolute_px"]
            ),
            "text_pitch_absolute_delta_px": (
                abs(com_pitch - ooxml_pitch)
                if com_pitch is not None and ooxml_pitch is not None
                else None
            ),
            "text_line_height_delta_px": [
                abs(com - ooxml)
                for com, ooxml in zip(
                    routes["com"]["text_ink"]["line_heights_px"],
                    routes["ooxml"]["text_ink"]["line_heights_px"],
                )
            ],
        },
    }
    (output_dir / "route-report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return report


def main() -> int:
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("route-benchmark")
    report = run_benchmark(output.resolve())
    print(json.dumps(report["comparison"], ensure_ascii=False))
    for route, result in report["routes"].items():
        print(
            f"{route}: shape_MAE={result['shape_mean_absolute_px']:.4f}px "
            f"shape_MAX={result['shape_max_absolute_px']}px "
            f"text={result['text_ink']}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
