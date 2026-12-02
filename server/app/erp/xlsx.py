"""最小 xlsx 写出器（标准库 zipfile，真实数字单元格）。

PRD-⑥/AC-12 口径：数字列以数值类型（无 t 属性的 <c><v>）写入，打开后
公式重算/数值读取均按真实数字处理；字符串用 inlineStr，不落共享字符串表。
"""

from __future__ import annotations

from xml.sax.saxutils import escape
import zipfile
from io import BytesIO

_CT = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
{sheet_overrides}
</Types>
"""

_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>
"""

_WORKBOOK = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheets>
{sheet_entries}
</sheets>
</workbook>
"""

_WORKBOOK_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
{sheet_rels}
</Relationships>
"""

_SHEET_HEAD = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
    '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>'
)
_SHEET_TAIL = "</sheetData></worksheet>"


def _column_name(index: int) -> str:
    name = ""
    i = index
    while True:
        name = chr(ord("A") + i % 26) + name
        i = i // 26 - 1
        if i < 0:
            return name


def _cell_xml(ref: str, value: object) -> str:
    if isinstance(value, bool):
        return f'<c r="{ref}" t="inlineStr"><is><t>{"1" if value else "0"}</t></is></c>'
    if isinstance(value, (int, float)):
        return f'<c r="{ref}"><v>{value}</v></c>'
    text = escape(str(value if value is not None else ""))
    return f'<c r="{ref}" t="inlineStr"><is><t>{text}</t></is></c>'


def build_xlsx(sheets: list[tuple[str, list[list[object]]]]) -> bytes:
    """构建最小但合规的 xlsx；sheets = [(工作表名, 行矩阵)]。数字保持数值类型。"""
    if not sheets:
        raise ValueError("至少要有一个工作表")
    sheet_overrides = []
    sheet_entries = []
    sheet_rels = []
    parts: dict[str, str] = {}
    for index, (name, rows) in enumerate(sheets, start=1):
        part = f"/xl/worksheets/sheet{index}.xml"
        sheet_overrides.append(
            f'<Override PartName="{part}" '
            'ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        )
        rid = f"rId{index}"
        sheet_entries.append(f'<sheet name="{escape(name)}" sheetId="{index}" r:id="{rid}"/>')
        sheet_rels.append(
            f'<Relationship Id="{rid}" '
            'Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" '
            f'Target="worksheets/sheet{index}.xml"/>'
        )
        body = []
        for r_index, row in enumerate(rows, start=1):
            cells = "".join(
                _cell_xml(f"{_column_name(c_index)}{r_index}", value)
                for c_index, value in enumerate(row)
            )
            body.append(f"<row r=\"{r_index}\">{cells}</row>")
        parts[f"xl/worksheets/sheet{index}.xml"] = _SHEET_HEAD + "".join(body) + _SHEET_TAIL
    parts["[Content_Types].xml"] = _CT.format(sheet_overrides="".join(sheet_overrides))
    parts["_rels/.rels"] = _RELS
    parts["xl/workbook.xml"] = _WORKBOOK.format(sheet_entries="".join(sheet_entries))
    parts["xl/_rels/workbook.xml.rels"] = _WORKBOOK_RELS.format(sheet_rels="".join(sheet_rels))
    buffer = BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in parts.items():
            archive.writestr(name, content)
    return buffer.getvalue()
