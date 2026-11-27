from __future__ import annotations

import json
import sys
from typing import Any

import com_provider
import excel_provider
import ppt_provider
import word_provider
from errors import OfficeError
from ppt_quality.outline_provider import build_deck_from_outline, check_deck
from ppt_quality.quality_provider import build_quality_deck
from schemas import validate_request

HANDLERS = {
    "capabilities": com_provider.capabilities,
    "word_read": word_provider.read,
    "word_fill": word_provider.fill,
    "word_replace": word_provider.replace,
    "excel_read": excel_provider.read,
    "excel_write": excel_provider.write,
    "ppt_read": ppt_provider.read,
    "ppt_create": ppt_provider.create,
    "ppt_replace": ppt_provider.replace,
    "word_export_pdf": lambda request: com_provider.export_pdf(request, "word"),
    "excel_export_pdf": lambda request: com_provider.export_pdf(request, "excel"),
    "ppt_export_pdf": lambda request: com_provider.export_pdf(request, "ppt"),
    "ppt_quality_create": lambda request: build_quality_deck(
        request["scene"],
        request["output_path"],
        allow_overwrite=request["allow_overwrite"],
        render=request["render"],
        refine=request["refine"],
        defective=request["defective"],
    ),
    "ppt_build": lambda request: build_deck_from_outline(
        request.get("outline"),
        request["output_path"],
        outline_path=request.get("outline_path"),
        allow_overwrite=request["allow_overwrite"],
        render=request["render"],
        check=request["check"],
        strict=request["strict"],
    ),
    "ppt_check": lambda request: check_deck(
        request["input_path"],
        output_dir=request.get("output_dir"),
        render=request["render"],
    ),
}


def execute(request: dict[str, Any]) -> dict[str, Any]:
    operation = request.get("operation") if isinstance(request, dict) else None
    try:
        normalized = validate_request(request)
        operation = normalized["operation"]
        result = HANDLERS[operation](normalized)
        return {"ok": True, "operation": operation, "result": result, "error": None}
    except OfficeError as exc:
        return exc.as_result(operation if isinstance(operation, str) else None)
    except Exception as exc:
        return OfficeError(
            "INTERNAL_ERROR",
            "办公操作执行失败",
            details={"error": f"{type(exc).__name__}: {str(exc)[:500]}"},
        ).as_result(operation if isinstance(operation, str) else None)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        request = json.loads(sys.stdin.buffer.read())
        result = execute(request)
    except (json.JSONDecodeError, UnicodeDecodeError):
        result = OfficeError("INVALID_JSON", "stdin 必须是 UTF-8 JSON 对象").as_result()
    sys.stdout.write(json.dumps(result, ensure_ascii=False, default=str))
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
