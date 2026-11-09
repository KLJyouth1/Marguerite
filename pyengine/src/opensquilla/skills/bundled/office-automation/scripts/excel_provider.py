from __future__ import annotations

import os
from typing import Any

from errors import OfficeError
from ooxml_common import artifact, prepare_output, sha256, temporary_output, validate_ooxml
from openpyxl import Workbook, load_workbook
from openpyxl.utils import get_column_letter, range_boundaries


def read(request: dict[str, Any]) -> dict[str, Any]:
    path = validate_ooxml(request["input_path"], "excel")
    workbook = load_workbook(
        path,
        read_only=True,
        data_only=request["data_only"],
        keep_links=False,
    )
    try:
        sheet_name = request.get("sheet") or workbook.active.title
        if sheet_name not in workbook.sheetnames:
            raise OfficeError(
                "SHEET_NOT_FOUND",
                f"工作表不存在：{sheet_name}",
                details={"available": workbook.sheetnames},
            )
        sheet = workbook[sheet_name]
        cell_range = request.get("cell_range") or sheet.calculate_dimension()
        try:
            min_col, min_row, max_col, max_row = range_boundaries(cell_range)
        except (TypeError, ValueError) as exc:
            raise OfficeError("INVALID_RANGE", f"无效区域：{cell_range}") from exc
        total_cells = (max_col - min_col + 1) * (max_row - min_row + 1)
        rows: list[list[dict[str, Any]]] = []
        emitted = 0
        formula_count = 0
        for row_index, row in enumerate(
            sheet.iter_rows(
                min_row=min_row,
                max_row=max_row,
                min_col=min_col,
                max_col=max_col,
            ),
            start=min_row,
        ):
            output_row: list[dict[str, Any]] = []
            for column_index, cell in enumerate(row, start=min_col):
                if emitted >= request["max_cells"]:
                    break
                value = cell.value
                if cell.data_type == "f":
                    formula_count += 1
                coordinate = getattr(
                    cell,
                    "coordinate",
                    f"{get_column_letter(column_index)}{row_index}",
                )
                output_row.append(
                    {"coordinate": coordinate, "value": value, "type": cell.data_type}
                )
                emitted += 1
            if output_row:
                rows.append(output_row)
            if emitted >= request["max_cells"]:
                break
        return {
            "sheet": sheet_name,
            "sheet_names": workbook.sheetnames,
            "range": cell_range,
            "rows": rows,
            "formula_count": formula_count,
            "data_only": request["data_only"],
            "recalculation": "not_performed",
            "truncated": emitted < total_cells,
            "backend": "ooxml",
        }
    finally:
        workbook.close()


def _assign(cell: Any, change: dict[str, Any]) -> None:
    kind = change["kind"]
    value = change["value"]
    if kind == "formula":
        cell.value = value
    elif kind == "text":
        cell.value = "" if value is None else str(value)
        cell.data_type = "s"
    elif kind == "number":
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise OfficeError("INVALID_PARAMS", f"{cell.coordinate} 的 number 值必须是数字")
        cell.value = value
    elif kind == "boolean":
        if not isinstance(value, bool):
            raise OfficeError("INVALID_PARAMS", f"{cell.coordinate} 的 boolean 值必须是布尔值")
        cell.value = value
    else:
        cell.value = value
        if isinstance(value, str) and value.startswith("="):
            cell.data_type = "s"


def write(request: dict[str, Any]) -> dict[str, Any]:
    input_value = request.get("input_path")
    source = validate_ooxml(input_value, "excel") if input_value else None
    source_hash = sha256(source) if source else None
    output, mode = prepare_output(request, "excel", source)
    workbook = load_workbook(source, data_only=False, keep_links=False) if source else Workbook()
    temp = temporary_output(output)
    try:
        formula_cells = 0
        sheets_changed: set[str] = set()
        for change in request["changes"]:
            sheet_name = change["sheet"]
            if sheet_name not in workbook.sheetnames:
                if source is not None:
                    raise OfficeError(
                        "SHEET_NOT_FOUND",
                        f"工作表不存在：{sheet_name}",
                        details={"available": workbook.sheetnames},
                    )
                sheet = workbook.create_sheet(sheet_name)
            else:
                sheet = workbook[sheet_name]
            _assign(sheet[change["cell"]], change)
            formula_cells += int(change["kind"] == "formula")
            sheets_changed.add(sheet_name)
        workbook.calculation.calcMode = "auto"
        workbook.calculation.fullCalcOnLoad = True
        workbook.calculation.forceFullCalc = True
        workbook.save(temp)
        workbook.close()
        os.replace(temp, output)
    except Exception:
        workbook.close()
        temp.unlink(missing_ok=True)
        raise
    return {
        "changed_cells": len(request["changes"]),
        "formula_cells": formula_cells,
        "sheets_changed": sorted(sheets_changed),
        "recalculation": "pending_application_open",
        "external_links": "not_preserved",
        "mode": mode,
        "source_sha256": source_hash,
        "output": artifact(output),
        "backend": "ooxml",
    }
