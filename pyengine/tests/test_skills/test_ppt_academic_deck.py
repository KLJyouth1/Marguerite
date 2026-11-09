from __future__ import annotations

import sys
import zipfile
from pathlib import Path

from lxml import etree

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

PAGE_TYPES = ["cover", "agenda", "section", "data", "comparison", "conclusion", "thanks"]


def test_academic_agenda_matches_actual_section_order(tmp_path: Path) -> None:
    from ppt_quality.academic_deck import build_academic_deck

    deck = build_academic_deck(assets_dir=tmp_path / "assets")
    agenda_text = "\n".join(element.text or "" for element in deck.slides[1].elements)
    positions = [
        agenda_text.index("研究缺口与方法"),
        agenda_text.index("实验验证"),
        agenda_text.index("部署决策"),
        agenda_text.index("创新与计划"),
    ]
    assert positions == sorted(positions)
    assert "02 / EXPERIMENT" in "\n".join(element.text or "" for element in deck.slides[3].elements)


def test_academic_deck_has_seven_distinct_pages_and_native_objects(tmp_path: Path) -> None:
    from ppt_quality.academic_deck import build_academic_deck
    from ppt_quality.corrections import correct_deck
    from ppt_quality.drawing import build_presentation
    from ppt_quality.text_layout import out_of_bounds_px

    before = build_academic_deck(defective=True, assets_dir=tmp_path / "assets")
    result = correct_deck(before)
    deck = result.deck
    assert [slide.name for slide in deck.slides] == PAGE_TYPES
    assert {action["type"] for action in result.actions} >= {
        "image_dpi",
        "contrast",
        "bounds",
        "shrink",
    }
    for slide in deck.slides:
        assert slide.elements
        for element in slide.elements:
            assert not any(out_of_bounds_px(element.box, deck.width, deck.height))
            if element.kind == "text":
                assert element.meta["overflow_px"] == 0
            if element.kind == "image":
                assert element.meta["upscale_factor"] <= 1.25
    output = tmp_path / "academic.pptx"
    build_presentation(deck, output, tmp_path / "processed")
    with zipfile.ZipFile(output) as archive:
        assert any(name.startswith("ppt/charts/chart") for name in archive.namelist())
        slide_xml = etree.fromstring(archive.read("ppt/slides/slide5.xml"))
        namespaces = {"a": "http://schemas.openxmlformats.org/drawingml/2006/main"}
        assert slide_xml.xpath("//a:tbl", namespaces=namespaces)
