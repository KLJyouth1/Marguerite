"""Offline tests for the outline deck builder and the manifest-free deck gate.

Every case here runs with ``render=False``: the render pass needs WPS/Office, and these
tests must stay green on a machine with neither. What they prove is the static half of
the contract — text that cannot fit its own box, leftover placeholders, upscaled images
and empty slides are all rejected without opening the file by hand.
"""

from __future__ import annotations

import sys
from pathlib import Path

import pytest
from PIL import Image
from pptx import Presentation
from pptx.util import Inches, Pt

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

from errors import OfficeError  # noqa: E402
from ppt_quality.deck_check import check_pptx  # noqa: E402
from ppt_quality.model import DeckSpec, Element, SlideSpec  # noqa: E402
from ppt_quality.outline_deck import OutlineError, assert_text_fits, normalize_outline  # noqa: E402
from ppt_quality.outline_provider import build_deck_from_outline  # noqa: E402

DENSE = (
    "这一页不遵循版式规则：一段远超文本框容量的文字被塞进一个很小的框里，"
    "用来验证检查器是否真的会度量行高与框高。"
)


def outline() -> dict:
    return {
        "title": "门禁用例",
        "theme": "retro",
        "footer": "Marguerite · 测试",
        "slides": [
            {
                "type": "cover",
                "title": "门禁用例",
                "subtitle": "离线验证生成与检查两段闭环",
                "meta": "2026-11-09",
            },
            {
                "type": "bullets",
                "title": "三项静态判定",
                "bullets": ["溢出按行高与框高计算", "占位符按文案模式扫描", "图片按像素上采样倍数判定"],
            },
            {"type": "closing", "title": "先检查，再交付", "subtitle": "检查不过就不返回成功"},
        ],
    }


def build(tmp_path: Path) -> Path:
    target = tmp_path / "deck.pptx"
    build_deck_from_outline(
        outline(),
        target,
        render=False,
        check=True,
        strict=True,
    )
    return target


def reopen(path: Path) -> Presentation:
    return Presentation(str(path))


def test_built_deck_passes_the_static_gate(tmp_path: Path) -> None:
    target = build(tmp_path)
    assert target.is_file() and target.stat().st_size > 0
    report = check_pptx(target, render=False, output_dir=tmp_path / "qa")
    assert report["summary"]["passed"] is True
    assert report["summary"]["issue_count"] == 0
    assert report["checked_file"]["bytes"] == target.stat().st_size
    assert (tmp_path / "qa" / "check.json").is_file()


def test_build_rejects_content_that_cannot_fit(tmp_path: Path) -> None:
    deck = DeckSpec(
        scene="unit",
        title="overflow",
        slides=[
            SlideSpec(
                name="slide-1",
                elements=[
                    Element(
                        id="dense",
                        kind="text",
                        box=(0, 0, 900_000, 400_000),
                        text=DENSE,
                        meta={"overflow_px": 42.0},
                    )
                ],
            )
        ],
    )
    with pytest.raises(OfficeError) as caught:
        assert_text_fits(deck)
    assert caught.value.code == "OUTLINE_TEXT_OVERFLOW"
    assert caught.value.details["problems"][0]["element_id"] == "dense"


def test_outline_schema_rejects_missing_cover(tmp_path: Path) -> None:
    broken = outline()
    broken["slides"][0]["type"] = "bullets"
    with pytest.raises(OutlineError):
        normalize_outline(broken)


def test_gate_blocks_text_overflow(tmp_path: Path) -> None:
    target = build(tmp_path)
    prs = reopen(target)
    box = prs.slides[1].shapes.add_textbox(Inches(0.8), Inches(4.2), Inches(5.4), Inches(1.15))
    box.name = "defect-overflow"
    box.text_frame.word_wrap = True
    for index in range(6):
        paragraph = box.text_frame.paragraphs[0] if index == 0 else box.text_frame.add_paragraph()
        run = paragraph.add_run()
        run.text = DENSE
        run.font.size = Pt(12)
    prs.save(str(target))
    report = check_pptx(target, render=False, output_dir=tmp_path / "qa")
    types = report["summary"]["by_type"]
    assert types.get("text_overflow") == 1
    assert report["summary"]["passed"] is False
    issue = next(item for item in report["issues"] if item["type"] == "text_overflow")
    assert issue["shape_name"] == "defect-overflow"
    assert issue["overflow_px"] > 2.0


def test_gate_blocks_placeholder_residue(tmp_path: Path) -> None:
    target = build(tmp_path)
    prs = reopen(target)
    box = prs.slides[1].shapes.add_textbox(Inches(0.8), Inches(6.0), Inches(4.0), Inches(0.4))
    box.name = "defect-placeholder"
    box.text_frame.paragraphs[0].add_run().text = "单击此处添加标题"
    prs.save(str(target))
    report = check_pptx(target, render=False, output_dir=tmp_path / "qa")
    assert report["summary"]["by_type"].get("placeholder_residue") == 1
    assert report["summary"]["passed"] is False


def test_gate_blocks_upscaled_image(tmp_path: Path) -> None:
    target = build(tmp_path)
    tiny = tmp_path / "tiny.png"
    Image.new("RGB", (48, 48), (180, 60, 30)).save(tiny)
    prs = reopen(target)
    prs.slides[2].shapes.add_picture(str(tiny), Inches(6.4), Inches(4.3), width=Inches(4.0))
    prs.save(str(target))
    report = check_pptx(target, render=False, output_dir=tmp_path / "qa")
    issue = next(item for item in report["issues"] if item["type"] == "low_resolution_image")
    assert issue["upscale_factor"] > 1.25
    assert report["summary"]["passed"] is False


def test_gate_blocks_blank_slide(tmp_path: Path) -> None:
    target = build(tmp_path)
    prs = reopen(target)
    prs.slides.add_slide(prs.slide_layouts[6])
    prs.save(str(target))
    report = check_pptx(target, render=False, output_dir=tmp_path / "qa")
    issue = next(item for item in report["issues"] if item["type"] == "blank_slide")
    assert issue["slide_index"] == len(report["static"]["slides"]) - 1
    assert report["summary"]["passed"] is False
