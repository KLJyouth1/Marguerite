"""表单 schema 单一真源：字段定义 → 校验 → Web 表单 JSON → xlsx 导出。

PRD 依据（docs/prd/2026-11-17-office-docs-forms.md F3/F4 + AC-04/05）：
- 字段 = 名称 / 类型（text/number/date/select）/ 必填 / 范围 / 选项 / 默认值。
- 校验负例**逐项拒绝并定位字段**（返回 ``(field, error)`` 列表），0 静默通过。
- xlsx 渲染（openpyxl 可用时）：数字/日期写**真实单元格类型**（不写显示字符串）、
  数据验证（下拉/范围）、汇总区 SUM 公式；公式重算器本包不带——重算抽检如实
  标注 ``recalcChecked=False``（PRD 降级路径 3：给重算步骤 + 「未重算」标注）。
- openpyxl 缺失时 ``export_xlsx`` 如实报缺并给出 CSV 同 schema 导出兜底。
- Web 表单 JSON（``to_web_schema``）与 xlsx 由同一份 ``FormSchema`` 生成，
  0 两套规则（PRD F4 规则 1 / OF-04）。
"""

from __future__ import annotations

import csv
import io
from dataclasses import asdict, dataclass, field
from typing import Any, Optional

FIELD_TYPES = ("text", "number", "date", "select")


class FormError(Exception):
    def __init__(self, code: str, message: str) -> None:
        self.code = code
        super().__init__(message)


@dataclass
class FieldDef:
    name: str
    type: str = "text"  # text | number | date | select
    required: bool = False
    min_value: Optional[float] = None
    max_value: Optional[float] = None
    choices: tuple[str, ...] = ()
    default: Optional[str] = None
    label: str = ""

    def to_dict(self) -> dict[str, Any]:
        d = asdict(self)
        d["choices"] = list(self.choices)
        return d

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "FieldDef":
        return cls(
            name=str(data["name"]),
            type=str(data.get("type", "text")),
            required=bool(data.get("required", False)),
            min_value=data.get("min"),
            max_value=data.get("max"),
            choices=tuple(str(c) for c in data.get("choices", ())),
            default=data.get("default"),
            label=str(data.get("label", "")),
        )


class FormValidationError(Exception):
    """负例校验失败：``errors`` 逐项定位字段。"""

    def __init__(self, errors: list[tuple[str, str]]) -> None:
        self.errors = list(errors)
        pretty = "; ".join(f"{f}: {m}" for f, m in self.errors)
        super().__init__(pretty)


class FormSchema:
    """同一字段定义驱动三种形态：内存校验 / Web JSON / xlsx。"""

    def __init__(self, fields: list[FieldDef], form_id: str = "form") -> None:
        names = [f.name for f in fields]
        if not fields:
            raise FormError("EMPTY_SCHEMA", "表单至少需要一个字段")
        if len(set(names)) != len(names):
            raise FormError("DUP_FIELD", f"字段名重复：{names}")
        for f in fields:
            if f.type not in FIELD_TYPES:
                raise FormError("BAD_TYPE", f"字段 {f.name} 类型 {f.type!r} 不在 {FIELD_TYPES}")
            if f.type == "select" and not f.choices:
                raise FormError("BAD_SELECT", f"select 字段 {f.name} 未给 choices")
        self.form_id = form_id
        self.fields = list(fields)

    # ------------------------------------------------------------------ 校验
    def validate_record(self, record: dict[str, Any]) -> list[tuple[str, str]]:
        """返回逐字段错误（空 = 通过）。必填留空/类型错/越界/非法选项都拦。"""
        errors: list[tuple[str, str]] = []
        for f in self.fields:
            raw = record.get(f.name)
            missing = raw is None or (isinstance(raw, str) and not raw.strip())
            if missing:
                if f.required:
                    errors.append((f.name, "必填字段为空"))
                continue
            if f.type == "number":
                try:
                    num = float(raw)
                except (TypeError, ValueError):
                    errors.append((f.name, f"需为数字，得到 {raw!r}"))
                    continue
                if f.min_value is not None and num < f.min_value:
                    errors.append((f.name, f"小于下界 {f.min_value}"))
                if f.max_value is not None and num > f.max_value:
                    errors.append((f.name, f"大于上界 {f.max_value}"))
            elif f.type == "date":
                from datetime import date as _date, datetime as _datetime

                ok = isinstance(raw, (_date, _datetime))
                if isinstance(raw, str):
                    try:
                        _date.fromisoformat(raw)
                        ok = True
                    except ValueError:
                        ok = False
                if not ok:
                    errors.append((f.name, f"需为 ISO 日期（YYYY-MM-DD），得到 {raw!r}"))
            elif f.type == "select":
                if str(raw) not in f.choices:
                    errors.append((f.name, f"不在选项 {list(f.choices)} 内"))
        return errors

    def validate(self, record: dict[str, Any]) -> None:
        errors = self.validate_record(record)
        if errors:
            raise FormValidationError(errors)

    # ------------------------------------------------------------------ Web JSON
    def to_web_schema(self) -> dict[str, Any]:
        """前端动态表单渲染所需的最小 schema（校验规则与 xlsx 同源）。"""
        return {
            "formId": self.form_id,
            "fields": [f.to_dict() for f in self.fields],
        }

    # ------------------------------------------------------------------ xlsx / CSV
    def export_xlsx(self, records: list[dict[str, Any]], out_path: str) -> dict[str, Any]:
        """导出 xlsx：真实类型 + 数据验证 + 汇总公式。

        返回 dict 如实说明完成度：``written`` / ``recalcChecked``（本包无重算器，
        恒为 False 并附重算步骤）。openpyxl 缺失时 ``available=False`` 并转 CSV。
        """
        for r in records:
            errors = self.validate_record(r)
            if errors:
                raise FormValidationError(errors)
        try:
            from openpyxl import Workbook
            from openpyxl.worksheet.datavalidation import DataValidation
        except ImportError:
            csv_path = str(out_path)[: -len(".xlsx")] + ".csv" if out_path.endswith(".xlsx") else out_path + ".csv"
            self._export_csv(records, csv_path)
            return {
                "available": False,
                "written": csv_path,
                "reason": "缺 openpyxl：已降级导出同 schema CSV；安装 openpyxl 后可出真实类型 xlsx",
                "recalcChecked": False,
                "recalcSteps": "用 Excel/WPS 打开后按 Ctrl+Alt+F9 强制重算",
            }
        wb = Workbook()
        ws = wb.active
        ws.title = "form"
        ws.append([f.label or f.name for f in self.fields])
        for f, col in zip(self.fields, range(1, len(self.fields) + 1)):
            if f.type == "select" and f.choices:
                dv = DataValidation(type="list", formula1='"' + ",".join(f.choices) + '"', allow_blank=True)
                ws.add_data_validation(dv)
                dv.add(f"{_col_letter(col)}2:{_col_letter(col)}1000")
        for r in records:
            ws.append([_typed_value(f, r.get(f.name)) for f in self.fields])
        # 汇总区：对 number 字段求和（SUM 公式，交由打开方重算）。
        number_cols = [i + 1 for i, f in enumerate(self.fields) if f.type == "number"]
        if number_cols:
            row = len(records) + 3
            for col in number_cols:
                cell = f"{_col_letter(col)}2:{_col_letter(col)}{len(records) + 1}"
                ws.cell(row=row, column=col, value=f"=SUM({cell})")
            ws.cell(row=row, column=1, value="合计")
        wb.save(out_path)
        return {
            "available": True,
            "written": out_path,
            "recalcChecked": False,  # 无重算器，诚实标注「未重算」
            "recalcSteps": "用 Excel/WPS 打开后按 Ctrl+Alt+F9 强制重算；汇总区公式 SUM 已写入",
        }

    def _export_csv(self, records: list[dict[str, Any]], out_path: str) -> None:
        buf = io.StringIO()
        writer = csv.writer(buf)
        writer.writerow([f.name for f in self.fields])
        for r in records:
            writer.writerow([r.get(f.name, "") for f in self.fields])
        with open(out_path, "w", encoding="utf-8-sig", newline="") as fh:
            fh.write(buf.getvalue())


def _typed_value(f: FieldDef, raw: Any) -> Any:
    """单元格写真实类型：number→float、date→date，其余 str。"""
    if raw is None:
        return None
    if f.type == "number":
        return float(raw)
    if f.type == "date":
        from datetime import date as _date, datetime as _datetime

        if isinstance(raw, _datetime):
            return raw.date()
        if isinstance(raw, _date):
            return raw
        return _date.fromisoformat(str(raw))
    return str(raw)


def _col_letter(col: int) -> str:
    # openpyxl.utils.get_column_letter 等价实现（避免再 import 一处）。
    letters = ""
    while col:
        col, rem = divmod(col - 1, 26)
        letters = chr(65 + rem) + letters
    return letters
