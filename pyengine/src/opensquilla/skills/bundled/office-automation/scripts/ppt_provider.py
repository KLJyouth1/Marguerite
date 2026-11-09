from __future__ import annotations

import os
from typing import Any

from errors import OfficeError
from ooxml_common import (
    artifact,
    patch_ooxml,
    prepare_output,
    sha256,
    temporary_output,
    validate_ooxml,
)
from pptx import Presentation


def _shape_view(shape: Any) -> dict[str, Any]:
    text = shape.text if getattr(shape, "has_text_frame", False) else ""
    if getattr(shape, "has_table", False):
        text = "\n".join("\t".join(cell.text for cell in row.cells) for row in shape.table.rows)
    return {
        "name": shape.name,
        "type": str(shape.shape_type),
        "text": text,
        "has_table": bool(getattr(shape, "has_table", False)),
    }


def read(request: dict[str, Any]) -> dict[str, Any]:
    path = validate_ooxml(request["input_path"], "ppt")
    presentation = Presentation(str(path))
    slides: list[dict[str, Any]] = []
    for index, slide in enumerate(presentation.slides):
        if len(slides) >= request["max_slides"]:
            break
        title_shape = slide.shapes.title
        slides.append(
            {
                "index": index,
                "title": title_shape.text if title_shape is not None else "",
                "layout": slide.slide_layout.name,
                "shapes": [_shape_view(shape) for shape in slide.shapes],
            }
        )
    return {
        "slides": slides,
        "slide_count": len(presentation.slides),
        "slide_width": presentation.slide_width,
        "slide_height": presentation.slide_height,
        "truncated": len(slides) < len(presentation.slides),
        "backend": "ooxml",
    }


def create(request: dict[str, Any]) -> dict[str, Any]:
    template_value = request.get("template_path")
    template = validate_ooxml(template_value, "ppt") if template_value else None
    source_hash = sha256(template) if template else None
    output, mode = prepare_output(request, "ppt", template)
    presentation = Presentation(str(template)) if template else Presentation()
    temp = temporary_output(output)
    try:
        for spec in request["slides"]:
            layout_index = spec["layout"]
            if layout_index >= len(presentation.slide_layouts):
                raise OfficeError(
                    "TEMPLATE_LAYOUT_UNAVAILABLE",
                    f"模板没有版式索引 {layout_index}",
                    details={"available": len(presentation.slide_layouts)},
                )
            slide = presentation.slides.add_slide(presentation.slide_layouts[layout_index])
            if slide.shapes.title is None:
                raise OfficeError("TEMPLATE_LAYOUT_UNAVAILABLE", "所选版式没有标题占位符")
            slide.shapes.title.text = spec["title"]
            if spec["body"]:
                body_shape = next(
                    (
                        placeholder
                        for placeholder in slide.placeholders
                        if placeholder != slide.shapes.title
                        and getattr(placeholder, "has_text_frame", False)
                    ),
                    None,
                )
                if body_shape is None:
                    raise OfficeError("TEMPLATE_LAYOUT_UNAVAILABLE", "所选版式没有正文占位符")
                frame = body_shape.text_frame
                frame.clear()
                frame.paragraphs[0].text = spec["body"][0]
                for line in spec["body"][1:]:
                    frame.add_paragraph().text = line
        presentation.save(temp)
        os.replace(temp, output)
    except Exception:
        temp.unlink(missing_ok=True)
        raise
    return {
        "slide_count": len(presentation.slides),
        "mode": mode,
        "source_sha256": source_hash,
        "output": artifact(output),
        "backend": "ooxml",
    }


def replace(request: dict[str, Any]) -> dict[str, Any]:
    result = patch_ooxml(
        request,
        "ppt",
        request["replacements"],
        require_all=True,
        missing_code="REPLACEMENT_NOT_FOUND",
    )
    result["backend"] = "ooxml"
    return result
