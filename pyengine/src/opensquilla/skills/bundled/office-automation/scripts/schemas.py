from __future__ import annotations

import re
from typing import Any, Literal

from errors import OfficeError
from pydantic import BaseModel, ConfigDict, Field, ValidationError, field_validator


class RequestBase(BaseModel):
    model_config = ConfigDict(extra="forbid")
    timeout_seconds: float = Field(default=30.0, gt=0, le=120)


class WordReadRequest(RequestBase):
    operation: Literal["word_read"]
    input_path: str = Field(min_length=1, max_length=4096)
    include_tables: bool = True
    max_paragraphs: int = Field(default=5000, ge=1, le=50_000)
    max_characters: int = Field(default=1_000_000, ge=1, le=10_000_000)


class WordWriteRequest(RequestBase):
    input_path: str = Field(min_length=1, max_length=4096)
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False


class WordFillRequest(WordWriteRequest):
    operation: Literal["word_fill"]
    values: dict[str, str] = Field(min_length=1, max_length=1000)
    require_all: bool = True

    @field_validator("values")
    @classmethod
    def reject_empty_placeholder(cls, values: dict[str, str]) -> dict[str, str]:
        if any(not key.strip() for key in values):
            raise ValueError("placeholder names must not be empty")
        return values


class Replacement(BaseModel):
    model_config = ConfigDict(extra="forbid")
    find: str = Field(min_length=1, max_length=10_000)
    replace: str = Field(default="", max_length=100_000)
    expected_count: int | None = Field(default=None, ge=0, le=1_000_000)


class WordReplaceRequest(WordWriteRequest):
    operation: Literal["word_replace"]
    replacements: list[Replacement] = Field(min_length=1, max_length=1000)
    allow_batch_replace: bool = False


class ExcelReadRequest(RequestBase):
    operation: Literal["excel_read"]
    input_path: str = Field(min_length=1, max_length=4096)
    sheet: str | None = Field(default=None, min_length=1, max_length=255)
    cell_range: str | None = Field(default=None, min_length=1, max_length=64)
    data_only: bool = False
    max_cells: int = Field(default=10_000, ge=1, le=100_000)


class CellChange(BaseModel):
    model_config = ConfigDict(extra="forbid")
    sheet: str = Field(min_length=1, max_length=255)
    cell: str = Field(pattern=r"^[A-Z]{1,3}[1-9][0-9]{0,6}$")
    value: str | int | float | bool | None
    kind: Literal["auto", "text", "number", "boolean", "formula"] = "auto"


class ExcelWriteRequest(RequestBase):
    operation: Literal["excel_write"]
    input_path: str | None = Field(default=None, min_length=1, max_length=4096)
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False
    allow_formulas: bool = False
    changes: list[CellChange] = Field(min_length=1, max_length=10_000)


class PptReadRequest(RequestBase):
    operation: Literal["ppt_read"]
    input_path: str = Field(min_length=1, max_length=4096)
    max_slides: int = Field(default=500, ge=1, le=2000)


class SlideSpec(BaseModel):
    model_config = ConfigDict(extra="forbid")
    title: str = Field(default="", max_length=500)
    body: list[str] = Field(default_factory=list, max_length=100)
    layout: int = Field(default=1, ge=0, le=100)


class PptCreateRequest(RequestBase):
    operation: Literal["ppt_create"]
    template_path: str | None = Field(default=None, min_length=1, max_length=4096)
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False
    slides: list[SlideSpec] = Field(min_length=1, max_length=200)


class PptReplaceRequest(WordWriteRequest):
    operation: Literal["ppt_replace"]
    replacements: list[Replacement] = Field(min_length=1, max_length=1000)
    allow_batch_replace: bool = False


class CapabilitiesRequest(RequestBase):
    operation: Literal["capabilities"]


class ComExportRequest(RequestBase):
    operation: Literal["word_export_pdf", "excel_export_pdf", "ppt_export_pdf"]
    input_path: str = Field(min_length=1, max_length=4096)
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False
    application: Literal["auto", "wps", "ms_office"] = "auto"


class PptQualityCreateRequest(RequestBase):
    operation: Literal["ppt_quality_create"]
    scene: Literal["academic_competition", "product_launch", "project_retro"]
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False
    render: bool = True
    refine: bool = True
    defective: bool = False
    timeout_seconds: float = Field(default=120.0, gt=0, le=120)


class PptBuildRequest(RequestBase):
    operation: Literal["ppt_build"]
    outline: dict[str, Any] | None = None
    outline_path: str | None = Field(default=None, min_length=1, max_length=4096)
    output_path: str = Field(min_length=1, max_length=4096)
    allow_overwrite: bool = False
    render: bool = True
    check: bool = True
    strict: bool = True
    timeout_seconds: float = Field(default=120.0, gt=0, le=120)

    @field_validator("outline")
    @classmethod
    def outline_must_be_object(cls, outline: dict[str, Any] | None) -> dict[str, Any] | None:
        if outline is not None and not isinstance(outline.get("slides"), list):
            raise ValueError("outline.slides must be a list")
        return outline


class PptCheckRequest(RequestBase):
    operation: Literal["ppt_check"]
    input_path: str = Field(min_length=1, max_length=4096)
    output_dir: str | None = Field(default=None, min_length=1, max_length=4096)
    render: bool = True
    timeout_seconds: float = Field(default=120.0, gt=0, le=120)


REQUEST_MODELS: dict[str, type[BaseModel]] = {
    "word_read": WordReadRequest,
    "word_fill": WordFillRequest,
    "word_replace": WordReplaceRequest,
    "excel_read": ExcelReadRequest,
    "excel_write": ExcelWriteRequest,
    "ppt_read": PptReadRequest,
    "ppt_create": PptCreateRequest,
    "ppt_replace": PptReplaceRequest,
    "capabilities": CapabilitiesRequest,
    "word_export_pdf": ComExportRequest,
    "excel_export_pdf": ComExportRequest,
    "ppt_export_pdf": ComExportRequest,
    "ppt_quality_create": PptQualityCreateRequest,
    "ppt_build": PptBuildRequest,
    "ppt_check": PptCheckRequest,
}

DANGEROUS_FORMULA = re.compile(
    r"(?:https?://|\\\\|WEBSERVICE\s*\(|RTD\s*\(|HYPERLINK\s*\(|DDE\b|"
    r"\bCMD\s*\||\bPOWERSHELL\b|\[[0-9]+\])",
    re.IGNORECASE,
)


def validate_request(request: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(request, dict):
        raise OfficeError("INVALID_PARAMS", "请求必须是 JSON 对象")
    operation = request.get("operation")
    if not isinstance(operation, str) or operation not in REQUEST_MODELS:
        raise OfficeError(
            "UNKNOWN_OPERATION",
            "不支持的操作",
            details={"supported": sorted(REQUEST_MODELS)},
        )
    if (
        operation in {"word_replace", "ppt_replace"}
        and request.get("allow_batch_replace") is not True
    ):
        raise OfficeError(
            "APPROVAL_REQUIRED",
            "批量替换必须显式设置 allow_batch_replace=true",
        )
    try:
        model = REQUEST_MODELS[operation].model_validate(request)
    except ValidationError as exc:
        details = [
            {"path": list(error["loc"]), "message": error["msg"], "type": error["type"]}
            for error in exc.errors()[:20]
        ]
        raise OfficeError("INVALID_PARAMS", "入参校验失败", details={"errors": details}) from exc
    normalized = model.model_dump(exclude_none=True)
    if operation == "excel_write":
        for change in normalized["changes"]:
            if change["kind"] != "formula":
                continue
            if not normalized["allow_formulas"]:
                raise OfficeError(
                    "APPROVAL_REQUIRED",
                    "写入公式必须显式设置 allow_formulas=true",
                )
            formula = change["value"]
            if not isinstance(formula, str) or not formula.startswith("="):
                raise OfficeError("INVALID_PARAMS", "公式必须是以 = 开头的字符串")
            if len(formula) > 1024:
                raise OfficeError("INVALID_PARAMS", "公式超过 1024 字符限制")
            if DANGEROUS_FORMULA.search(formula):
                raise OfficeError(
                    "UNSAFE_FORMULA",
                    "公式含外链、DDE、Web 服务或命令执行风险",
                )
    return normalized


def request_json_schemas() -> dict[str, dict[str, Any]]:
    return {name: model.model_json_schema() for name, model in REQUEST_MODELS.items()}
