from __future__ import annotations

import sys
import zipfile
from pathlib import Path

from lxml import etree
from PIL import Image
from pptx import Presentation

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def test_drawing_writes_native_chart_table_and_exact_emu(tmp_path: Path) -> None:
    from ppt_quality.drawing import build_presentation
    from ppt_quality.model import DeckSpec, Element, SlideSpec

    output = tmp_path / "deck.pptx"
    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="data",
                elements=[
                    Element(
                        id="card",
                        kind="shape",
                        box=(100_003, 200_004, 500_005, 600_006),
                        fill="#17365D",
                    ),
                    Element(
                        id="title",
                        kind="text",
                        box=(1_000_000, 200_000, 2_000_000, 400_000),
                        text="原生图表",
                        font_family="SimSun",
                        font_size=24,
                        meta={"lines": ["原生图表"], "line_height_px": 58},
                    ),
                    Element(
                        id="chart",
                        kind="chart",
                        box=(500_000, 1_000_000, 4_000_000, 2_500_000),
                        meta={
                            "chart_type": "column",
                            "categories": ["A", "B"],
                            "series": [{"name": "Score", "values": [80, 90], "color": "#2E75B6"}],
                        },
                    ),
                    Element(
                        id="table",
                        kind="table",
                        box=(5_000_000, 1_000_000, 3_000_000, 1_500_000),
                        meta={"rows": [["Route", "Score"], ["A", "90"]]},
                    ),
                ],
            )
        ],
    )
    build_presentation(deck, output, tmp_path / "assets")
    presentation = Presentation(output)
    card = next(shape for shape in presentation.slides[0].shapes if shape.name == "card")
    assert (card.left, card.top, card.width, card.height) == (100_003, 200_004, 500_005, 600_006)
    with zipfile.ZipFile(output) as archive:
        names = archive.namelist()
        assert any(name.startswith("ppt/charts/chart") and name.endswith(".xml") for name in names)
        assert any(name.startswith("ppt/embeddings/") and name.endswith(".xlsx") for name in names)
        slide_xml = etree.fromstring(archive.read("ppt/slides/slide1.xml"))
        namespaces = {"a": "http://schemas.openxmlformats.org/drawingml/2006/main"}
        assert len(slide_xml.xpath("//a:tbl", namespaces=namespaces)) == 1
        east_asian = slide_xml.xpath("//a:ea/@typeface", namespaces=namespaces)
        assert "SimSun" in east_asian


def test_svg_embedding_uses_native_extension_and_relationship(tmp_path: Path) -> None:
    from ppt_quality.drawing import build_presentation
    from ppt_quality.model import DeckSpec, Element, SlideSpec

    svg = tmp_path / "mark.svg"
    svg.write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">'
        '<rect x="0" y="0" width="100" height="100" fill="#2E75B6"/>'
        '<circle cx="50" cy="50" r="25" fill="#E67E22"/></svg>',
        encoding="utf-8",
    )
    fallback = tmp_path / "fallback_100x100.png"
    Image.new("RGB", (100, 100), "#2E75B6").save(fallback)
    output = tmp_path / "svg.pptx"
    deck = DeckSpec(
        scene="test",
        title="test",
        slides=[
            SlideSpec(
                name="svg",
                elements=[
                    Element(
                        id="vector_mark",
                        kind="svg",
                        box=(1_000_000, 1_000_000, 1_000_000, 1_000_000),
                        meta={"svg_path": str(svg), "fallback_path": str(fallback)},
                    )
                ],
            )
        ],
    )
    build_presentation(deck, output, tmp_path / "assets")
    with zipfile.ZipFile(output) as archive:
        names = archive.namelist()
        assert any(name.endswith(".svg") for name in names)
        slide = etree.fromstring(archive.read("ppt/slides/slide1.xml"))
        namespaces = {
            "asvg": "http://schemas.microsoft.com/office/drawing/2016/SVG/main",
            "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
        }
        assert slide.xpath("//asvg:svgBlip/@r:embed", namespaces=namespaces)
        content_types = archive.read("[Content_Types].xml").decode("utf-8")
        assert 'Extension="svg"' in content_types
