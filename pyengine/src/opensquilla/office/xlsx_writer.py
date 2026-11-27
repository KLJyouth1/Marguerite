"""XLSX 生成器：表模型 → Excel 工作簿。

支持：多表、原生公式（``"=SUM(B2:B13)"`` 这种字符串直接落成公式单元格）、
数字格式、冻结窗格、筛选、条件格式（色阶 / 数据条 / 单元格规则）、
原生图表（柱 / 折线 / 饼，openpyxl 的 chart 部件，不是贴图）。

刻意不做的事：不在服务端算公式结果。写进去的是公式本身，WPS/Excel 打开时自己算，
这样用户改输入，汇总会跟着变 —— 与「导出成静态数字」是两种东西。
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

from opensquilla.office.errors import (
    CODE_INVALID_BLOCK,
    CODE_MISSING_DEPENDENCY,
    CODE_WRITE_FAILED,
    OfficeRenderError,
)
from opensquilla.office.tokens import DesignTokens

_CELL_REF_RE = re.compile(r"^[A-Z]{1,3}[0-9]{1,7}$")
#: 公式里的行号占位：模型不猜数据从第几行开始，交给生成器绑定。
_ROW_PLACEHOLDER_RE = re.compile(r"\{(?:row|r)\}", re.IGNORECASE)
#: 公式里的列键占位：``{col:revenue}`` → 该列的真实列字母。
_COL_PLACEHOLDER_RE = re.compile(r"\{col(?::([^{}]+))?\}", re.IGNORECASE)
#: ``Sheet1!$B$2:$B$4`` / ``'我的 表'!B2:C4`` 这种带表名的区间。
_SHEET_RANGE_RE = re.compile(r"^(?:'([^']+)'|([^!]+))!(.+)$")


def _require_openpyxl() -> Any:
    try:
        import openpyxl  # noqa: F401
    except ImportError as exc:  # pragma: no cover - 依赖缺失路径
        raise OfficeRenderError(
            CODE_MISSING_DEPENDENCY,
            "生成 Excel 需要 openpyxl，但当前解释器没有这个模块",
            remedy="在 pyengine 的虚拟环境里执行 pip install openpyxl",
        ) from exc
    return openpyxl


def _sheet_name(raw: Any, fallback: str) -> str:
    name = str(raw or fallback).strip() or fallback
    for char in "[]:*?/\\":
        name = name.replace(char, "_")
    return name[:31]


def _cell_payload(value: Any, sheet_index: int, row_index: int, column_index: int) -> dict[str, Any]:
    """规范化单元格：值 / 公式 / 格式 / 加粗。"""

    if isinstance(value, dict):
        formula = value.get("formula")
        number_format = value.get("numberFormat") or value.get("format")
        payload: dict[str, Any] = {
            "value": None,
            "formula": None,
            "format": str(number_format) if number_format else None,
            "bold": bool(value.get("bold", False)),
        }
        if formula not in (None, ""):
            text = str(formula).strip()
            if not text.startswith("="):
                text = "=" + text
            payload["formula"] = text
        elif "value" in value:
            payload["value"] = value["value"]
        else:
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"第 {sheet_index + 1} 张表第 {row_index + 1} 行第 {column_index + 1} 列："
                "单元格对象既没有 formula 也没有 value",
                remedy="写成 {\"formula\": \"=SUM(B2:B4)\"} 或 {\"value\": 12}",
            )
        return payload
    return {"value": value, "formula": None, "format": None, "bold": False}


def _is_formula(value: Any) -> bool:
    return isinstance(value, str) and value.startswith("=")


def _column_specs(columns: list[Any], sheet_name: str) -> list[dict[str, Any]]:
    """列定义 → 内部统一模型（键、标题、列字母、宽度）。

    列键是公式里 ``{col:键}`` 的锚点；没显式给 key 时退回标题，避免模型被迫
    记住「第几列对应哪个字母」。
    """

    from openpyxl.utils import get_column_letter

    specs: list[dict[str, Any]] = []
    for index, column in enumerate(columns, start=1):
        if not isinstance(column, dict):
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"表「{sheet_name}」第 {index} 列不是对象",
                remedy='写成 {"key": "revenue", "title": "营收", "width": 14}',
            )
        title = str(column.get("title") or f"列{index}")
        key = str(
            column.get("key")
            or column.get("id")
            or column.get("name")
            or column.get("title")
            or f"col{index}"
        ).strip()
        width = column.get("width")
        try:
            parsed_width = float(width) if width else 16.0
        except (TypeError, ValueError):
            parsed_width = 16.0
        specs.append(
            {
                "index": index,
                "key": key,
                "title": title,
                "letter": get_column_letter(index),
                "width": parsed_width,
                "format": str(column.get("format")) if column.get("format") else None,
            }
        )
    return specs


def _sheet_layout(
    *,
    columns: list[Any],
    rows_count: int,
    title: str,
    subtitle: str,
    sheet_name: str = "?",
) -> dict[str, Any]:
    """表内布局：标题带占几行、表头在第几行、数据从第几行开始。

    生成器与 preview 共用这一份计算 —— 模型拿到的 ``dataStartRow`` 必须和实际
    落盘的行号是同一个来源，否则又变成「猜行号」。
    """

    cursor = 1
    title_row = 0
    subtitle_row = 0
    if title:
        title_row = cursor
        cursor += 1
    if subtitle:
        subtitle_row = cursor
        cursor += 1
    if title or subtitle:
        cursor += 1
    header_row = 0
    if columns:
        header_row = cursor
        cursor += 1
    data_start_row = cursor
    data_end_row = cursor + rows_count - 1 if rows_count else cursor - 1
    return {
        "titleRow": title_row,
        "subtitleRow": subtitle_row,
        "headerRow": header_row,
        "dataStartRow": data_start_row,
        "dataEndRow": data_end_row,
        "columns": _column_specs(columns, sheet_name),
    }


def describe_sheet_layout(sheet_spec: dict[str, Any], fallback_name: str = "Sheet") -> dict[str, Any]:
    """给 preview 用的布局视图（与落盘共用同一份行号计算）。

    模型据此知道表头在第几行、数据从第几行开始，从而写 ``{row}`` 而不是猜 ``B4``。
    """

    if not isinstance(sheet_spec, dict):
        raise OfficeRenderError(CODE_INVALID_BLOCK, "工作表必须是对象", remedy='写成 {"name": "汇总", ...}')
    name = _sheet_name(sheet_spec.get("name"), fallback_name)
    columns = sheet_spec.get("columns") or []
    rows = sheet_spec.get("rows") or []
    if not isinstance(columns, list):
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"表「{name}」的 columns 必须是数组",
            remedy='写成 columns: [{"key": "month", "title": "月份", "width": 14}]',
        )
    if not isinstance(rows, list):
        raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{name}」的 rows 必须是二维数组", remedy="每行一个数组")
    layout = _sheet_layout(
        columns=columns,
        rows_count=len(rows),
        title=str(sheet_spec.get("title") or "").strip(),
        subtitle=str(sheet_spec.get("subtitle") or "").strip(),
        sheet_name=name,
    )
    return {
        "name": name,
        "titleRow": layout["titleRow"],
        "subtitleRow": layout["subtitleRow"],
        "headerRow": layout["headerRow"],
        "dataStartRow": layout["dataStartRow"],
        "dataEndRow": layout["dataEndRow"],
        "rows": len(rows),
        "columns": [
            {"key": spec["key"], "title": spec["title"], "letter": spec["letter"], "format": spec["format"]}
            for spec in layout["columns"]
        ],
    }


def _fill_row_placeholders(formula: str, row: int, column_letters: dict[str, str]) -> str:
    """把公式里的 ``{row}`` / ``{col:键}`` 绑定成真实行号与列字母。

    模型写 ``=B{row}/C{row}-1`` 就够了，不需要知道标题带让数据从第 4 行开始。
    未知列键直接报错并列出可用键 —— 静默留成字面量会得到一个看似成功、
    打开全是 #NAME? 的文件。
    """

    text = _ROW_PLACEHOLDER_RE.sub(str(row), formula)

    def replace_column(match: re.Match[str]) -> str:
        key = (match.group(1) or "").strip()
        letter = column_letters.get(key) or column_letters.get(key.lower())
        if not letter:
            available = sorted(set(column_letters))
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"公式里的列键「{key}」在本表不存在",
                remedy=f"可用列键：{', '.join(available) or '(无)'}；写成 {{col:键}}，例如 ={{col:revenue}}{row}",
                details={"formula": formula, "row": row, "availableColumns": available},
            )
        return letter

    return _COL_PLACEHOLDER_RE.sub(replace_column, text)


def _fill(hex_color: str) -> Any:
    from openpyxl.styles import PatternFill

    return PatternFill(start_color=hex_color.lstrip("#").upper(), end_color=hex_color.lstrip("#").upper(), fill_type="solid")


def _font(tokens: DesignTokens, *, size: float, bold: bool = False, color: str | None = None) -> Any:
    from openpyxl.styles import Font

    return Font(
        name=tokens.type_scale.latin,
        size=size,
        bold=bold,
        color=(color or tokens.palette.ink).lstrip("#").upper(),
    )


def _thin_border(color: str) -> Any:
    from openpyxl.styles import Border, Side

    side = Side(style="thin", color=color.lstrip("#").upper())
    return Border(bottom=side)


def _write_sheet(workbook: Any, sheet_spec: dict[str, Any], tokens: DesignTokens, sheet_index: int) -> dict[str, Any]:
    from openpyxl.styles import Alignment
    from openpyxl.utils import get_column_letter

    palette = tokens.palette
    name = _sheet_name(sheet_spec.get("name"), f"Sheet{sheet_index + 1}")
    worksheet = workbook.create_sheet(title=name)

    columns = sheet_spec.get("columns") or []
    if not isinstance(columns, list):
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"表「{name}」的 columns 必须是数组",
            remedy='写成 columns: [{"title": "月份", "width": 14}]',
        )
    rows = sheet_spec.get("rows") or []
    if not isinstance(rows, list):
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"表「{name}」的 rows 必须是二维数组",
            remedy="每行一个数组",
        )

    column_count = max([len(columns)] + [len(row) for row in rows if isinstance(row, list)] + [1])
    layout = _sheet_layout(
        columns=columns,
        rows_count=len(rows),
        title=str(sheet_spec.get("title") or "").strip(),
        subtitle=str(sheet_spec.get("subtitle") or "").strip(),
        sheet_name=name,
    )
    header_row = int(layout["headerRow"])
    column_letters: dict[str, str] = {}
    for spec in layout["columns"]:
        column_letters[spec["key"]] = spec["letter"]
        column_letters[spec["key"].lower()] = spec["letter"]

    # 标题带（可选）：大标题 + 副标题，行号来自同一份布局契约。
    title = str(sheet_spec.get("title") or "").strip()
    subtitle = str(sheet_spec.get("subtitle") or "").strip()
    if title:
        cell = worksheet.cell(row=int(layout["titleRow"]), column=1, value=title)
        cell.font = _font(tokens, size=tokens.type_scale.h2, bold=True, color=palette.ink)
        worksheet.merge_cells(
            start_row=int(layout["titleRow"]),
            start_column=1,
            end_row=int(layout["titleRow"]),
            end_column=max(2, column_count),
        )
        worksheet.row_dimensions[int(layout["titleRow"])].height = 30
    if subtitle:
        cell = worksheet.cell(row=int(layout["subtitleRow"]), column=1, value=subtitle)
        cell.font = _font(tokens, size=tokens.type_scale.small, color=palette.ink_muted)
        worksheet.merge_cells(
            start_row=int(layout["subtitleRow"]),
            start_column=1,
            end_row=int(layout["subtitleRow"]),
            end_column=max(2, column_count),
        )

    cursor = int(layout["dataStartRow"])
    if header_row:
        for spec in layout["columns"]:
            index = int(spec["index"])
            header_cell = worksheet.cell(row=header_row, column=index, value=spec["title"])
            header_cell.font = _font(tokens, size=tokens.type_scale.small + 0.5, bold=True, color=palette.dark_ink)
            header_cell.fill = _fill(palette.primary)
            header_cell.alignment = Alignment(horizontal="left", vertical="center")
            worksheet.column_dimensions[spec["letter"]].width = spec["width"]
        worksheet.row_dimensions[header_row].height = 26

    formula_count = 0
    formats_by_column: dict[int, str] = {}
    for spec in layout["columns"]:
        if spec["format"]:
            formats_by_column[int(spec["index"])] = str(spec["format"])

    for row_offset, row in enumerate(rows):
        if not isinstance(row, (list, tuple)):
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"表「{name}」第 {row_offset + 1} 行不是数组",
                remedy="每行一个数组",
            )
        banded = row_offset % 2 == 1
        for column_index, raw_value in enumerate(row, start=1):
            payload = _cell_payload(raw_value, sheet_index, row_offset, column_index)
            cell = worksheet.cell(row=cursor, column=column_index)
            if payload["formula"]:
                # 公式里的 {row}/{r} 换成这一行的真实行号：模型不该靠猜数据从第几行开始
                # （有标题/副标题时数据从第 4 行起，写死 B2/C2 会整列 #DIV/0!）。
                cell.value = _fill_row_placeholders(payload["formula"], cursor, column_letters)
                formula_count += 1
            else:
                cell.value = payload["value"]
            number_format = payload["format"] or formats_by_column.get(column_index)
            if number_format:
                cell.number_format = number_format
            cell.font = _font(tokens, size=tokens.type_scale.body, bold=payload["bold"], color=palette.ink)
            cell.alignment = Alignment(vertical="center", wrap_text=False)
            if banded:
                cell.fill = _fill(palette.surface)
            cell.border = _thin_border(palette.border)
        worksheet.row_dimensions[cursor].height = 21
        cursor += 1

    last_data_row = cursor - 1
    table_range = None
    if columns and rows:
        table_range = f"A{header_row}:{get_column_letter(column_count)}{last_data_row}"

    freeze = sheet_spec.get("freeze")
    if freeze:
        try:
            worksheet.freeze_panes = str(freeze)
        except (ValueError, TypeError):
            worksheet.freeze_panes = f"A{header_row + 1}" if header_row else "A2"
    elif header_row:
        worksheet.freeze_panes = f"A{header_row + 1}"

    if table_range and sheet_spec.get("autoFilter", True):
        worksheet.auto_filter.ref = table_range

    rules_applied = _apply_conditional_formats(worksheet, sheet_spec.get("conditionalFormats"), name)
    charts = _apply_charts(worksheet, sheet_spec.get("charts"), tokens, name)

    worksheet.sheet_properties.tabColor = (palette.primary if sheet_index == 0 else palette.accent).lstrip("#").upper()

    # 打印设置：横向、按宽度缩放到一页，便于直接出 PDF。
    worksheet.page_setup.orientation = "landscape"
    worksheet.page_setup.fitToWidth = 1
    worksheet.page_setup.fitToHeight = 0
    worksheet.sheet_properties.pageSetUpPr.fitToPage = True

    return {
        "name": name,
        "rows": last_data_row - (header_row or 1),
        "columns": column_count,
        "headerRow": header_row,
        "dataStartRow": int(layout["dataStartRow"]),
        "columnSpecs": [
            {"key": spec["key"], "title": spec["title"], "letter": spec["letter"]}
            for spec in layout["columns"]
        ],
        "formulas": formula_count,
        "conditionalFormats": rules_applied,
        "charts": charts,
    }


def _apply_conditional_formats(worksheet: Any, specs: Any, sheet_name: str) -> int:
    if not specs:
        return 0
    if not isinstance(specs, list):
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"表「{sheet_name}」的 conditionalFormats 必须是数组",
            remedy='写成 [{"range": "C2:C13", "type": "dataBar"}]',
        )
    from openpyxl.formatting.rule import CellIsRule, ColorScaleRule, DataBarRule, FormulaRule

    applied = 0
    for index, spec in enumerate(specs):
        if not isinstance(spec, dict):
            raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{sheet_name}」第 {index + 1} 条条件格式不是对象")
        cell_range = str(spec.get("range") or "").strip()
        # 允许单格（"D8"）与区域（"C2:C13"）；其它形态一律报错，不做猜测。
        if not cell_range or not re.fullmatch(r"\$?[A-Z]{1,3}\$?\d{1,7}(:\$?[A-Z]{1,3}\$?\d{1,7})?", cell_range):
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"表「{sheet_name}」第 {index + 1} 条条件格式的 range 非法：{cell_range!r}",
                remedy='写成 "C2:C13" 这样的区域，或 "D8" 这样的单格',
            )
        kind = str(spec.get("type") or "colorScale").strip()
        if kind == "colorScale":
            colors = spec.get("colors") or ["E9F1FE", "9DC1F7", "1F6FEB"]
            if len(colors) < 2:
                raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{sheet_name}」色阶至少需要两种颜色")
            rule = ColorScaleRule(
                start_type="min",
                start_color=colors[0].lstrip("#").upper(),
                mid_type="percentile" if len(colors) >= 3 else None,
                mid_value=50 if len(colors) >= 3 else None,
                mid_color=colors[1].lstrip("#").upper() if len(colors) >= 3 else None,
                end_type="max",
                end_color=colors[-1].lstrip("#").upper(),
            )
        elif kind == "dataBar":
            rule = DataBarRule(
                start_type="min",
                end_type="max",
                color=str(spec.get("color") or "1F6FEB").lstrip("#").upper(),
                showValue=True,
            )
        elif kind == "cellIs":
            operator = str(spec.get("operator") or "lessThan")
            formulas = spec.get("formula") or spec.get("value") or ["0"]
            if not isinstance(formulas, list):
                formulas = [formulas]
            fill_hex = str(spec.get("fill") or "").strip()
            font_hex = str(spec.get("font") or "").strip()
            rule = CellIsRule(
                operator=operator,
                formula=[str(item) for item in formulas],
                fill=_fill(fill_hex) if fill_hex else None,
                font=_font_placeholder(font_hex) if font_hex else None,
            )
        elif kind == "formula":
            expression = str(spec.get("formula") or "").strip()
            if not expression:
                raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{sheet_name}」formula 型条件格式缺公式")
            fill_hex = str(spec.get("fill") or "").strip()
            rule = FormulaRule(formula=[expression], fill=_fill(fill_hex) if fill_hex else None)
        else:
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"表「{sheet_name}」第 {index + 1} 条条件格式类型「{kind}」不支持",
                remedy="可用：colorScale / dataBar / cellIs / formula",
            )
        worksheet.conditional_formatting.add(cell_range, rule)
        applied += 1
    return applied


def _font_placeholder(hex_color: str) -> Any:
    from openpyxl.styles import Font

    return Font(color=hex_color.lstrip("#").upper(), bold=True)


def _resolve_range(
    workbook: Any,
    default_sheet: Any,
    raw: Any,
    *,
    field: str,
    chart_label: str,
) -> tuple[Any, tuple[int, int, int, int]]:
    """解析图表区间，支持 ``Sheet!$B$2:$B$4`` 与裸的 ``B2:B4``。

    跨表引用在这里收口：表名不存在就报错并列出可用表名，不做「猜它指哪张表」。
    """

    from openpyxl.utils import range_boundaries

    text = str(raw or "").strip()
    match = _SHEET_RANGE_RE.match(text)
    target = default_sheet
    if match:
        sheet_name = (match.group(1) or match.group(2) or "").strip()
        text = (match.group(3) or "").strip()
        if sheet_name and sheet_name != default_sheet.title:
            if sheet_name in workbook.sheetnames:
                target = workbook[sheet_name]
            else:
                raise OfficeRenderError(
                    CODE_INVALID_BLOCK,
                    f"{chart_label} 的 {field} 引用了不存在的工作表「{sheet_name}」",
                    remedy=f"当前工作簿的表：{', '.join(workbook.sheetnames)}",
                    details={"range": str(raw), "availableSheets": list(workbook.sheetnames)},
                )
    text = text.replace("$", "")
    if ":" not in text:
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"{chart_label} 的 {field} 不是区间：{str(raw)!r}",
            remedy='写成 "B1:C13" 或 "明细!$B$2:$C$13"（区间第一行可以是系列名）',
            details={"field": field, "range": str(raw)},
        )
    try:
        boundaries = range_boundaries(text)
    except ValueError as exc:
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"{chart_label} 的 {field} 无法解析：{str(raw)!r}",
            remedy='写成 "B1:C13" 或 "明细!$B$2:$C$13"',
            details={"field": field, "range": str(raw)},
        ) from exc
    if None in boundaries:
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            f"{chart_label} 的 {field} 缺少行或列：{str(raw)!r}",
            remedy='区间两端都要写全，例如 "B2:B13"',
            details={"field": field, "range": str(raw)},
        )
    return target, boundaries  # type: ignore[return-value]


def _range_has_text(sheet: Any, boundaries: tuple[int, int, int, int]) -> bool:
    """类目区间里出现文本 → 必须走 ``strRef``，否则 WPS/Excel 会把它当数值轴。

    典型症状：``7月/8月/9月`` 只显示 ``7/8``。这不是显示问题，是引用类型错了。
    """

    min_col, min_row, max_col, max_row = boundaries
    for row in sheet.iter_rows(min_col=min_col, min_row=min_row, max_col=max_col, max_row=max_row):
        for cell in row:
            if isinstance(cell.value, str) and cell.value.strip():
                return True
    return False


def _range_first_row_is_header(sheet: Any, boundaries: tuple[int, int, int, int]) -> bool:
    """区间首行是否系列名行（全是文本才当表头）。

    首行是数字时若仍 ``titles_from_data=True``，会把第一条数据吃掉当系列名 ——
    图表少一根柱就是这么来的。
    """

    min_col, min_row, max_col, _max_row = boundaries
    values = [
        cell.value
        for row in sheet.iter_rows(min_col=min_col, min_row=min_row, max_col=max_col, max_row=min_row)
        for cell in row
    ]
    return bool(values) and all(isinstance(value, str) and value.strip() for value in values)


def _apply_charts(worksheet: Any, specs: Any, tokens: DesignTokens, sheet_name: str) -> int:
    if not specs:
        return 0
    if not isinstance(specs, list):
        raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{sheet_name}」的 charts 必须是数组")
    from openpyxl.chart import BarChart, LineChart, PieChart, Reference
    from openpyxl.chart.data_source import AxDataSource, NumRef, StrRef

    palette = tokens.palette
    workbook = worksheet.parent
    created = 0
    for index, spec in enumerate(specs):
        if not isinstance(spec, dict):
            raise OfficeRenderError(CODE_INVALID_BLOCK, f"表「{sheet_name}」第 {index + 1} 个图表不是对象")
        chart_label = f"表「{sheet_name}」第 {index + 1} 个图表"
        chart_type = str(spec.get("type") or "bar").strip().lower()
        data_range = str(spec.get("dataRange") or "").strip()
        if not data_range:
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"{chart_label} 缺 dataRange",
                remedy='写成 dataRange: "B1:C13"（第一行是系列名）',
            )
        data_sheet, data_bounds = _resolve_range(
            workbook, worksheet, data_range, field="dataRange", chart_label=chart_label
        )
        series_colors = [color.lstrip("#").upper() for color in palette.series]

        if chart_type == "bar":
            chart = BarChart()
            chart.type = spec.get("barType") or "col"
            chart.grouping = "stacked" if spec.get("stacked") else "clustered"
            chart.overlap = 100 if spec.get("stacked") else -10
            chart.gapWidth = 60
        elif chart_type == "line":
            chart = LineChart()
            chart.marker = True
            chart.smooth = False
        elif chart_type == "pie":
            chart = PieChart()
        else:
            raise OfficeRenderError(
                CODE_INVALID_BLOCK,
                f"{chart_label} 类型「{chart_type}」不支持",
                remedy="可用：bar / line / pie",
            )

        min_col, min_row, max_col, max_row = data_bounds
        # 首行是文本 → 当系列名；数值区间从下一行起，别把表头算成一个数据点。
        has_header = _range_first_row_is_header(data_sheet, data_bounds) and max_row > min_row
        value_min_row = min_row + 1 if has_header else min_row
        data = Reference(
            data_sheet,
            min_col=min_col,
            min_row=value_min_row,
            max_col=max_col,
            max_row=max_row,
        )
        chart.add_data(data, titles_from_data=False)
        if has_header:
            from openpyxl.chart.series import SeriesLabel

            for series, column in zip(chart.series, range(min_col, max_col + 1)):
                series.tx = SeriesLabel(
                    strRef=StrRef(
                        f=Reference(
                            data_sheet,
                            min_col=column,
                            min_row=min_row,
                            max_col=column,
                            max_row=min_row,
                        )
                    )
                )
        categories_range = str(spec.get("categoriesRange") or "").strip()
        if categories_range:
            cat_sheet, cat_bounds = _resolve_range(
                workbook, worksheet, categories_range, field="categoriesRange", chart_label=chart_label
            )
            cat_min_col, cat_min_row, cat_max_col, cat_max_row = cat_bounds
            cat_ref = Reference(
                cat_sheet,
                min_col=cat_min_col,
                min_row=cat_min_row,
                max_col=cat_max_col,
                max_row=cat_max_row,
            )
            # 文本类目必须 strRef，数值类目才 numRef —— 由数据本身决定，不让模型选。
            text_categories = _range_has_text(cat_sheet, cat_bounds)
            for series in chart.series:
                series.cat = AxDataSource(
                    strRef=StrRef(f=cat_ref) if text_categories else None,
                    numRef=None if text_categories else NumRef(f=cat_ref),
                )
        title = str(spec.get("title") or "")
        if title:
            chart.title = title
        chart.style = 10
        chart.height = float(spec.get("height") or 8.5)
        chart.width = float(spec.get("width") or 16)
        if chart_type == "pie":
            chart.legend.position = "r"
        else:
            chart.y_axis.majorGridlines = None
            chart.x_axis.delete = False
            chart.y_axis.delete = False

        for series_index, series in enumerate(chart.series):
            color = series_colors[series_index % len(series_colors)]
            series.graphicalProperties.solidFill = color
            if chart_type == "line":
                series.graphicalProperties.line.solidFill = color
                series.graphicalProperties.line.width = 22000

        anchor = str(spec.get("anchor") or f"H{4 + index * 18}")
        worksheet.add_chart(chart, anchor)
        created += 1
    return created


def write_xlsx(spec: dict[str, Any], tokens: DesignTokens, out_path: Path) -> dict[str, Any]:
    """生成 xlsx，返回表数 / 公式数 / 图表数。"""

    openpyxl = _require_openpyxl()
    sheets = spec.get("sheets")
    if not isinstance(sheets, list) or not sheets:
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            "xlsx 需要非空的 sheets 数组",
            remedy='写成 sheets: [{"name": "汇总", "columns": [...], "rows": [[...]]}]',
        )

    workbook = openpyxl.Workbook()
    workbook.remove(workbook.active)
    workbook.properties.title = str(spec.get("title") or "")
    workbook.properties.creator = str(spec.get("author") or "Marguerite")
    workbook.properties.description = str(spec.get("subtitle") or "")

    stats: list[dict[str, Any]] = []
    for index, sheet_spec in enumerate(sheets):
        if not isinstance(sheet_spec, dict):
            raise OfficeRenderError(CODE_INVALID_BLOCK, f"第 {index + 1} 张表不是对象")
        stats.append(_write_sheet(workbook, sheet_spec, tokens, index))

    if not workbook.worksheets:
        raise OfficeRenderError(CODE_INVALID_BLOCK, "没有任何工作表被创建")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    try:
        workbook.save(str(out_path))
    except OSError as exc:
        raise OfficeRenderError(
            CODE_WRITE_FAILED,
            f"写文件失败：{exc}",
            remedy="确认输出目录存在且文件没有被 WPS/Excel 占用",
            details={"path": str(out_path)},
        ) from exc

    return {
        "sheets": len(stats),
        "sheetDetails": stats,
        "formulas": sum(item["formulas"] for item in stats),
        "conditionalFormats": sum(item["conditionalFormats"] for item in stats),
        "charts": sum(item["charts"] for item in stats),
    }


__all__ = ["describe_sheet_layout", "write_xlsx"]


def _column_letter(index: int) -> str:
    from openpyxl.utils import get_column_letter

    return get_column_letter(index)


__all__ += ["_CELL_REF_RE"]
