from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def test_grid_snaps_to_integer_emu_baseline() -> None:
    from ppt_quality.grid import Grid

    grid = Grid(width=12_192_000, height=6_858_000, margin=457_200, baseline=127_000)
    assert grid.snap(457_201) == 457_200
    assert grid.snap(584_199) == 584_200
    assert grid.column(0) == 457_200
    assert grid.column(1) > grid.column(0)


def test_missing_font_falls_back_explicitly_without_silent_simsun() -> None:
    from ppt_quality.fonts import FontResolver

    resolver = FontResolver()
    choice = resolver.resolve("Definitely Missing Font")
    assert choice.family == "Microsoft YaHei"
    assert choice.fell_back is True
    assert choice.family != "SimSun"
    assert choice.path.endswith("msyh.ttc")


def test_wrap_obeys_chinese_line_break_prohibitions() -> None:
    from ppt_quality.fonts import FontResolver
    from ppt_quality.text_layout import wrap_text

    resolver = FontResolver()
    choice = resolver.resolve("Microsoft YaHei")
    lines = wrap_text(
        "这是一个用于验证标点避头尾的中文段落，换行以后，不应该出现禁则。", choice, 24, 150
    )
    assert len(lines) > 1
    assert all(not line.startswith(("，", "。", "！", "？", "；", "：", "、")) for line in lines)
    assert all(not line.endswith(("（", "【", "《")) for line in lines)


def test_fit_text_shrinks_and_records_actions() -> None:
    from ppt_quality.fonts import FontResolver
    from ppt_quality.text_layout import fit_text

    choice = FontResolver().resolve("Microsoft YaHei")
    result = fit_text(
        "这是一段明显超出文本框容量的内容，需要自动缩小字号并记录修正动作。",
        choice,
        font_size_pt=28,
        min_font_size_pt=16,
        box_width_px=220,
        box_height_px=320,
        strategy="shrink",
    )
    assert result["font_size_pt"] < 28
    assert result["overflow_px"] == 0
    assert result["actions"]
    assert result["actions"][0]["type"] == "shrink"


def test_fit_text_clip_is_explicit() -> None:
    from ppt_quality.fonts import FontResolver
    from ppt_quality.text_layout import fit_text

    choice = FontResolver().resolve("Microsoft YaHei")
    result = fit_text(
        "第一行内容\n第二行内容\n第三行内容",
        choice,
        font_size_pt=20,
        min_font_size_pt=20,
        box_width_px=500,
        box_height_px=45,
        strategy="clip",
    )
    assert result["clipped"] is True
    assert result["actions"][0]["type"] == "clip"


def test_contrast_ratio_uses_wcag_luminance() -> None:
    from ppt_quality.text_layout import contrast_ratio

    assert contrast_ratio("#000000", "#FFFFFF") == pytest.approx(21.0)
    assert contrast_ratio("#777777", "#FFFFFF") < 4.5


def test_cover_crop_uses_focus_and_reports_upscale() -> None:
    from ppt_quality.text_layout import image_cover_plan

    plan = image_cover_plan(
        source_width=400,
        source_height=300,
        target_width_px=800,
        target_height_px=400,
        focus_x=0.75,
        focus_y=0.25,
    )
    assert plan["crop_box"][2] - plan["crop_box"][0] == 400
    assert plan["crop_box"][3] - plan["crop_box"][1] == 200
    assert plan["crop_box"][1] == 25
    assert plan["upscale_factor"] == pytest.approx(2.0)


def test_contain_plan_letterboxes_without_cropping() -> None:
    from ppt_quality.text_layout import image_contain_plan

    plan = image_contain_plan(
        source_width=400,
        source_height=300,
        target_width_px=800,
        target_height_px=400,
    )
    assert plan["resize_px"] == [533, 400]
    assert plan["offset_px"] == [134, 0]
    assert plan["upscale_factor"] == pytest.approx(4 / 3)


def test_overlap_and_out_of_bounds_are_detected() -> None:
    from ppt_quality.text_layout import intersects, out_of_bounds_px

    assert intersects((0, 0, 100, 100), (50, 50, 150, 150)) is True
    assert intersects((0, 0, 100, 100), (100, 100, 150, 150)) is False
    assert out_of_bounds_px((-5, 10, 105, 120), 100, 100) == [5, 0, 0, 30]
