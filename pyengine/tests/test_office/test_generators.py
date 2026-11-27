"""Office 生成器结构断言：块模型 → 文件里真的是那个结构。

这些用例全部离线、只读生成结果，断言的是「文件内部结构」而不是「函数返回值」：
pptx 的 slide 数与文本、docx 的段落样式、xlsx 的公式串 —— 因为用户能感知的是文件，
不是我们的返回值。
"""

from __future__ import annotations

import json
import re
import zipfile
from pathlib import Path

import pytest

FIXTURES = Path(__file__).parent / "fixtures"

from opensquilla.office.blocks import parse_blocks, parse_runs
from opensquilla.office.errors import OfficeRenderError
from opensquilla.office.renderer import preview, render
from opensquilla.office.templates import TEMPLATES, template_catalog


def _spec(fmt: str, **overrides):
    spec = dict(TEMPLATES["formal-report"]["content"][fmt])
    spec.update(format=fmt, template="formal-report")
    spec["title"] = spec.get("title") or "测试文档"
    spec.update(overrides)
    return spec


# --------------------------------------------------------------------------- #
# 行内 runs / 块校验
# --------------------------------------------------------------------------- #


def test_parse_runs_handles_bold_italic_code_link():
    runs = parse_runs("**重点** 与 *斜体* 与 `code` 与 [链接](https://example.com)")
    assert [(run.text, run.bold, run.italic, run.code, run.link) for run in runs] == [
        ("重点", True, False, False, ""),
        (" 与 ", False, False, False, ""),
        ("斜体", False, True, False, ""),
        (" 与 ", False, False, False, ""),
        ("code", False, False, True, ""),
        (" 与 ", False, False, False, ""),
        ("链接", False, False, False, "https://example.com"),
    ]


def test_unclosed_markup_stays_literal():
    assert [run.text for run in parse_runs("**没闭合")] == ["**没闭合"]


def test_unknown_block_kind_reports_index():
    with pytest.raises(OfficeRenderError) as err:
        parse_blocks([{"type": "paragraph", "text": "ok"}, {"type": "unknown"}])
    assert err.value.code == "INVALID_BLOCK"
    assert err.value.details["blockIndex"] == 1


def test_table_column_limit_is_enforced():
    with pytest.raises(OfficeRenderError) as err:
        parse_blocks([{"type": "table", "rows": [list("abcdefghijk")]}])
    assert err.value.code == "TOO_MANY_COLUMNS"


def test_missing_image_path_is_not_silent():
    with pytest.raises(OfficeRenderError) as err:
        parse_blocks([{"type": "image", "path": "definitely/not/here.png"}])
    assert err.value.code == "IMAGE_NOT_FOUND"
    assert err.value.remedy


def test_chart_series_length_mismatch_is_rejected():
    with pytest.raises(OfficeRenderError) as err:
        parse_blocks(
            [
                {
                    "type": "chart",
                    "chartType": "bar",
                    "categories": ["a", "b"],
                    "series": [{"name": "s", "values": [1]}],
                }
            ]
        )
    assert err.value.code == "CHART_INVALID"


# --------------------------------------------------------------------------- #
# PPTX
# --------------------------------------------------------------------------- #


def test_pptx_slide_count_and_text(tmp_path: Path):
    from pptx import Presentation

    deck = _spec("pptx", template="product-launch", outputDir=str(tmp_path), filename="deck.pptx")
    result = render(deck)

    presentation = Presentation(result.path)
    slides = list(presentation.slides)
    assert len(slides) == 12
    assert result.metrics["slides"] == 12
    assert result.metrics["layouts"] == {
        "cover": 1,
        "toc": 1,
        "section": 2,
        "bullets": 2,
        "quote": 1,
        "metrics": 1,
        "chart": 1,
        "table": 1,
        "two-column": 1,
        "end": 1,
    }
    # 尺寸必须是 16:9，不是默认 4:3
    assert round(presentation.slide_width / 914400, 3) == 13.333
    assert round(presentation.slide_height / 914400, 2) == 7.5

    cover_text = "\n".join(
        shape.text_frame.text for shape in slides[0].shapes if shape.has_text_frame
    )
    assert "玛格丽特工作台" in cover_text
    assert "PRODUCT LAUNCH" in cover_text

    # 每页都至少有一个非空文本形状（不能出现空白页）
    for index, slide in enumerate(slides, start=1):
        texts = [
            shape.text_frame.text.strip()
            for shape in slide.shapes
            if shape.has_text_frame and shape.text_frame.text.strip()
        ]
        assert texts, f"第 {index} 页没有任何文字"


def test_pptx_theme_is_patched_with_template_colors(tmp_path: Path):
    deck = _spec("pptx", template="product-launch", outputDir=str(tmp_path), filename="theme.pptx")
    result = render(deck)
    with zipfile.ZipFile(result.path) as archive:
        theme_names = [n for n in archive.namelist() if n.startswith("ppt/theme/theme")]
        assert theme_names, "pptx 里没有主题部件"
        theme = archive.read(theme_names[0]).decode("utf-8")
    assert "3A5BFF" in theme.upper()  # product-launch 的 primary
    assert "Microsoft YaHei" in theme
    assert result.metrics.get("themePatched") is not False


def test_pptx_chart_page_uses_native_chart(tmp_path: Path):
    """图表页必须是 python-pptx 原生图表（WPS 里可改数据），不是 PIL 贴图。"""

    from pptx import Presentation

    deck = _spec("pptx", outputDir=str(tmp_path), filename="chart.pptx")
    result = render(deck)
    presentation = Presentation(result.path)
    chart_slides = [
        slide for slide in presentation.slides if any(shape.has_chart for shape in slide.shapes)
    ]
    assert chart_slides, "没有任何一页含原生图表对象"
    assert result.metrics["chartRendering"] == "native"
    assert result.metrics["charts"] >= 1
    # 图表页不应再出现位图
    assert not any(shape.shape_type == 13 for shape in chart_slides[0].shapes)
    with zipfile.ZipFile(result.path) as archive:
        assert any(name.startswith("ppt/charts/chart") for name in archive.namelist())


# --------------------------------------------------------------------------- #
# DOCX
# --------------------------------------------------------------------------- #


def test_docx_heading_styles_and_tables(tmp_path: Path):
    import docx

    spec = _spec("docx", outputDir=str(tmp_path), filename="report.docx")
    result = render(spec)
    document = docx.Document(result.path)

    styles = [(p.style.name, p.text) for p in document.paragraphs if p.text.strip()]
    h1 = [text for style, text in styles if style == "Heading 1"]
    h2 = [text for style, text in styles if style == "Heading 2"]
    assert "一、季度总览" in h1
    assert "1.1 关键结论" in h2
    assert len(h1) == 4
    # 列表走 Word 原生列表样式，而不是手动打「•」
    assert any(style == "List Bullet" for style, _ in styles)
    assert any(style == "List Number" for style, _ in styles)
    # 表格：正文 3 张 + 指标卡 1 张
    assert len(document.tables) >= 4
    assert len(document.inline_shapes) == 2  # 两张图表 PNG
    assert result.metrics["estimatedPages"] >= 3


def test_docx_footer_uses_real_page_fields(tmp_path: Path):
    spec = _spec("docx", outputDir=str(tmp_path), filename="fields.docx")
    result = render(spec)
    with zipfile.ZipFile(result.path) as archive:
        footers = [n for n in archive.namelist() if n.startswith("word/footer")]
        assert footers, "文档没有页脚部件"
        footer_xml = archive.read(footers[0]).decode("utf-8")
        assert "PAGE" in footer_xml
        assert "NUMPAGES" in footer_xml
        document_xml = archive.read("word/document.xml").decode("utf-8")
        assert "Heading1" in document_xml or "Heading 1" in document_xml


def test_docx_each_ordered_list_restarts_numbering(tmp_path: Path):
    """两段有序列表必须各数各的：第二段从 1 开始，而不是接着 4/5/6。"""

    spec = {
        "format": "docx",
        "outputDir": str(tmp_path),
        "filename": "lists.docx",
        "title": "编号测试",
        "titlePage": False,
        "blocks": [
            {"type": "heading", "level": 1, "text": "第一步"},
            {"type": "list", "ordered": True, "items": ["甲", "乙"]},
            {"type": "heading", "level": 1, "text": "第二步"},
            {"type": "list", "ordered": True, "items": ["丙", "丁"]},
        ],
    }
    result = render(spec)
    with zipfile.ZipFile(result.path) as archive:
        document_xml = archive.read("word/document.xml").decode("utf-8")
        numbering_xml = archive.read("word/numbering.xml").decode("utf-8")
    num_ids = re.findall(r"<w:numPr>.*?<w:numId w:val=\"(\d+)\"", document_xml, re.S)
    assert len(num_ids) == 4
    assert len(set(num_ids)) == 2, f"两段列表共用了 numId：{num_ids}"
    for num_id in set(num_ids):
        node = re.search(rf"<w:num w:numId=\"{num_id}\">(.*?)</w:num>", numbering_xml, re.S)
        assert node and "startOverride" in node.group(1)


# --------------------------------------------------------------------------- #
# XLSX
# --------------------------------------------------------------------------- #


def test_xlsx_formulas_are_stored_as_formulas(tmp_path: Path):
    import openpyxl

    spec = _spec("xlsx", outputDir=str(tmp_path), filename="book.xlsx")
    result = render(spec)
    workbook = openpyxl.load_workbook(result.path, data_only=False)

    assert result.metrics["sheets"] == 3
    assert workbook.sheetnames == ["分产品线", "月度明细", "假设与口径"]

    summary = workbook["分产品线"]
    assert summary["C8"].value == "=SUM(C5:C7)"
    assert summary["D5"].value == "=C5/B5-1"
    assert summary["D5"].number_format == "0.0%"

    detail = workbook["月度明细"]
    assert detail["E5"].value == "=SUM($D$4:D5)"
    assert detail["G7"].value == "=D7/F7"
    assert detail["C7"].value == "=SUM(C4:C6)"


def test_xlsx_conditionals_and_native_chart(tmp_path: Path):
    import openpyxl

    spec = _spec("xlsx", outputDir=str(tmp_path), filename="cf.xlsx")
    result = render(spec)
    workbook = openpyxl.load_workbook(result.path)
    summary = workbook["分产品线"]

    ranges = [str(item.sqref) for item in summary.conditional_formatting]
    assert "D5:D7" in ranges
    assert "E5:E7" in ranges
    assert len(summary._charts) == 1
    assert summary.freeze_panes == "A5"
    assert result.metrics["charts"] == 2
    assert result.metrics["formulas"] == 22


def test_xlsx_row_placeholders_bind_real_rows_and_preview_exposes_layout(tmp_path: Path):
    """公式写 ``{row}`` / ``{col:键}``，行号由生成器绑定 —— 模型不该猜数据从第几行开始。"""

    import openpyxl

    spec = {
        "format": "xlsx",
        "outputDir": str(tmp_path),
        "filename": "placeholders.xlsx",
        "sheets": [
            {
                "name": "明细",
                "title": "季度明细",
                "subtitle": "单位：万元",
                "columns": [
                    {"key": "month", "title": "月份"},
                    {"key": "revenue", "title": "营收"},
                    {"key": "cost", "title": "成本"},
                    {"key": "margin", "title": "毛利率", "format": "0.0%"},
                ],
                "rows": [
                    ["1月", 100, 60, {"formula": "={col:revenue}{row}/{col:cost}{row}-1"}],
                    ["2月", 120, 70, {"formula": "={col:revenue}{row}/{col:cost}{row}-1"}],
                ],
            }
        ],
    }
    payload = preview(spec)
    sheet = payload["outline"]["sheets"][0]
    assert sheet["dataStartRow"] == 5  # 标题 1、副标题 2、空行 3、表头 4、数据 5
    assert sheet["headerRow"] == 4
    assert [(item["key"], item["letter"]) for item in sheet["columnKeys"]] == [
        ("month", "A"),
        ("revenue", "B"),
        ("cost", "C"),
        ("margin", "D"),
    ]
    assert "{row}" in payload["outline"]["formulaConvention"]

    result = render(spec)
    workbook = openpyxl.load_workbook(result.path, data_only=False)
    detail = workbook["明细"]
    assert detail["D5"].value == "=B5/C5-1"
    assert detail["D6"].value == "=B6/C6-1"
    assert detail["D5"].number_format == "0.0%"
    assert result.metrics["sheetDetails"][0]["dataStartRow"] == 5


def test_xlsx_unknown_column_key_fails_with_available_keys(tmp_path: Path):
    spec = {
        "format": "xlsx",
        "outputDir": str(tmp_path),
        "filename": "bad.xlsx",
        "sheets": [
            {
                "name": "表",
                "columns": [{"key": "revenue", "title": "营收"}],
                "rows": [[{"formula": "={col:profit}{row}*2"}]],
            }
        ],
    }
    with pytest.raises(OfficeRenderError) as err:
        render(spec)
    assert err.value.code == "INVALID_BLOCK"
    assert "profit" in err.value.message
    assert "revenue" in (err.value.remedy or "")


def test_xlsx_chart_cross_sheet_range_and_text_categories(tmp_path: Path):
    """``Sheet!$B$2:$B$4`` 必须能用；文本类目走 strRef（否则 7月→7）。"""

    import openpyxl

    spec = {
        "format": "xlsx",
        "outputDir": str(tmp_path),
        "filename": "cross.xlsx",
        "sheets": [
            {
                "name": "明细",
                "columns": [{"key": "month", "title": "月份"}, {"key": "revenue", "title": "营收"}],
                "rows": [["7月", 10], ["8月", 12], ["9月", 11]],
            },
            {
                "name": "看板",
                "columns": [{"key": "note", "title": "说明"}],
                "rows": [["趋势见图"]],
                "charts": [
                    {
                        "type": "bar",
                        "title": "月度营收",
                        "dataRange": "明细!$B$1:$B$4",
                        "categoriesRange": "明细!$A$2:$A$4",
                        "anchor": "F8",
                    }
                ],
            },
        ],
    }
    result = render(spec)
    assert result.metrics["charts"] == 1
    workbook = openpyxl.load_workbook(result.path)
    board = workbook["看板"]
    assert len(board._charts) == 1
    series = board._charts[0].ser[0]
    assert series.cat.strRef is not None
    assert series.cat.numRef is None
    assert "明细" in str(series.cat.strRef.f)
    assert "明细" in str(series.val.numRef.f)


def test_xlsx_chart_rejects_missing_sheet_with_sheet_list(tmp_path: Path):
    spec = {
        "format": "xlsx",
        "outputDir": str(tmp_path),
        "filename": "missing-sheet.xlsx",
        "sheets": [
            {
                "name": "看板",
                "columns": [{"key": "note", "title": "说明"}],
                "rows": [["x"]],
                "charts": [{"type": "bar", "dataRange": "不存在!$A$1:$A$4"}],
            }
        ],
    }
    with pytest.raises(OfficeRenderError) as err:
        render(spec)
    assert err.value.code == "INVALID_BLOCK"
    assert "看板" in (err.value.remedy or "")


# --------------------------------------------------------------------------- #
# 模板目录 / 预览
# --------------------------------------------------------------------------- #


def test_template_catalog_exposes_three_styles():
    catalog = template_catalog()
    assert [item["id"] for item in catalog] == ["formal-report", "product-launch", "data-report"]
    for item in catalog:
        assert item["palette"]["primary"]
        assert item["typeScale"]["cjk"]
        assert set(item["formats"]) == {"docx", "pptx", "xlsx"}


def test_unknown_template_fails_loudly(tmp_path: Path):
    spec = _spec("docx", template="does-not-exist", outputDir=str(tmp_path), filename="x.docx")
    with pytest.raises(OfficeRenderError) as err:
        render(spec)
    assert err.value.code == "INVALID_SPEC"
    assert "does-not-exist" in err.value.message


def test_preview_does_not_write_files(tmp_path: Path):
    spec = _spec("pptx", outputDir=str(tmp_path), filename="never.pptx")
    payload = preview(spec)
    assert payload["outline"]["kind"] == "slides"
    assert payload["outline"]["count"] == 12
    assert not (tmp_path / "never.pptx").exists()
    assert list(tmp_path.iterdir()) == []


def test_empty_content_is_rejected(tmp_path: Path):
    with pytest.raises(OfficeRenderError) as err:
        render({"format": "docx", "outputDir": str(tmp_path), "blocks": []})
    assert err.value.code == "EMPTY_CONTENT"


def test_accepts_the_shapes_a_model_actually_writes(tmp_path: Path):
    """真实 agent 回合踩过的两种写法必须直接可用（否则模型会判定工具坏了）。

    · metric 单卡扁平写法 {label, value, delta}（不是 items）
    · chart 用 column 表达柱状图、series 用 data 而不是 values
    """

    spec = {
        "format": "pptx",
        "template": "product-launch",
        "title": "形状兼容",
        "outputDir": str(tmp_path),
        "filename": "shapes.pptx",
        "slides": [
            {
                "layout": "metrics",
                "title": "关键指标",
                "blocks": [
                    {"type": "metric", "label": "月活跃工作台实例", "value": "18,400", "delta": "+34% YoY"},
                    {"type": "metric", "label": "完成率", "value": "91.6%"},
                ],
            },
            {
                "layout": "chart",
                "title": "季度活跃",
                "blocks": [
                    {
                        "type": "chart",
                        "chartType": "column",
                        "categories": ["2026 Q3", "2026 Q4"],
                        "series": [{"name": "活跃实例", "data": [16200, 18400]}],
                    }
                ],
            },
        ],
    }
    result = render(spec)
    assert result.ok
    assert result.metrics["slides"] == 2
    assert result.metrics["layouts"]["metrics"] == 1
    assert result.metrics["layouts"]["chart"] == 1
    assert result.warnings == []
    assert Path(result.path).stat().st_size == result.bytes



async def test_office_tool_parameter_error_is_model_actionable(tmp_path: Path):
    """参数错必须原样到达模型（带 remedy、retry_allowed=True），不能被 envelope 吞成内部错误。"""

    from opensquilla.tools.builtin.office import office_artifact_create
    from opensquilla.tools.envelope import build_tool_failure_envelope
    from opensquilla.tools.types import RetryableToolInputError

    handler = getattr(office_artifact_create, "__wrapped__", office_artifact_create)
    with pytest.raises(RetryableToolInputError) as err:
        await handler(
            format="pptx",
            outputDir=str(tmp_path),
            slides=[
                {
                    "layout": "bullets",
                    "title": "要点",
                    "blocks": [{"type": "bullets", "items": ["a"]}],
                }
            ],
        )
    envelope = build_tool_failure_envelope(err.value, "office_artifact_create")
    assert envelope["retry_allowed"] is True
    assert "INVALID_BLOCK" in envelope["user_message"]
    assert "不是工具故障" in envelope["user_message"]


def test_agent_natural_pptx_fixture_renders(tmp_path: Path):
    """回归夹具：真实 agent 回合的原始入参（11 页，含单卡 metric 与 column 图表）。

    这份输入曾经 100% 失败（metric 缺 items、chartType=column 不在枚举），把 agent
    逼到放弃工具、手写 python-pptx 兜底。谁再把 schema 收窄，这条会直接红。
    """

    spec = json.loads((FIXTURES / "agent-pptx-toolcall.json").read_text(encoding="utf-8"))
    result = render(spec, out_dir=tmp_path)

    assert result.ok
    assert result.metrics["slides"] == 11
    assert result.metrics["layouts"]["metrics"] == 1
    assert result.metrics["layouts"]["chart"] == 1
    assert result.warnings == []
    assert Path(result.path).name.endswith(".pptx")
