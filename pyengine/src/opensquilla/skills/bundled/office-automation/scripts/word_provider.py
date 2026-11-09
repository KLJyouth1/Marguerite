from __future__ import annotations

from typing import Any

from docx import Document
from ooxml_common import patch_ooxml, validate_ooxml


def read(request: dict[str, Any]) -> dict[str, Any]:
    path = validate_ooxml(request["input_path"], "word")
    document = Document(str(path))
    paragraphs: list[dict[str, Any]] = []
    characters = 0
    truncated = False
    for index, paragraph in enumerate(document.paragraphs):
        text = paragraph.text
        if (
            len(paragraphs) >= request["max_paragraphs"]
            or characters + len(text) > request["max_characters"]
        ):
            truncated = True
            break
        paragraphs.append({"index": index, "text": text, "style": paragraph.style.name})
        characters += len(text)
    tables: list[dict[str, Any]] = []
    if request["include_tables"]:
        for index, table in enumerate(document.tables):
            rows = [[cell.text for cell in row.cells] for row in table.rows]
            tables.append({"index": index, "rows": rows})
    return {
        "paragraphs": paragraphs,
        "tables": tables,
        "sections": len(document.sections),
        "paragraph_count": len(document.paragraphs),
        "table_count": len(document.tables),
        "text_characters": characters,
        "truncated": truncated,
        "backend": "ooxml",
    }


def fill(request: dict[str, Any]) -> dict[str, Any]:
    replacements = [
        {"find": find, "replace": replacement, "expected_count": None}
        for find, replacement in request["values"].items()
    ]
    result = patch_ooxml(
        request,
        "word",
        replacements,
        require_all=request["require_all"],
        missing_code="PLACEHOLDER_NOT_FOUND",
    )
    result["backend"] = "ooxml"
    return result


def replace(request: dict[str, Any]) -> dict[str, Any]:
    result = patch_ooxml(
        request,
        "word",
        request["replacements"],
        require_all=True,
        missing_code="REPLACEMENT_NOT_FOUND",
    )
    result["backend"] = "ooxml"
    return result
