"""办公文档工具：``office_artifact_create``（块模型 → docx / xlsx / pptx）。

与 ``create_pptx`` 那种「标题 + 一串正文」的兜底工具不同，这里接受一份**块模型**：
标题层级、列表、表格、图片、图表、提示块都能表达，并且由设计令牌控制版式，
所以同一模板出来的文档风格是一致的。

工具本身不做排版，排版在 :mod:`opensquilla.office`；这里只负责：
参数校验 → 调渲染器 → 把文件登记进产物台账 → 把结构读数如实回给模型。
"""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from typing import Any

from opensquilla.artifacts import (
    DEFAULT_ARTIFACT_DISK_BUDGET_BYTES,
    DEFAULT_ARTIFACT_MAX_BYTES,
    ArtifactError,
    ArtifactStore,
    artifact_payload,
)
from opensquilla.office import OfficeRenderError, preview, render
from opensquilla.sandbox.operation_runtime import SandboxToolDescriptor
from opensquilla.tools.registry import tool
from opensquilla.tools.types import RetryableToolInputError, current_tool_context

_MIME = {
    "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
}

_BLOCK_SCHEMA = {
    "type": "object",
    "description": (
        "块模型。type ∈ heading/paragraph/list/table/image/chart/callout/quote/metric/"
        "divider/pagebreak/toc。文本支持 **粗**、*斜*、__下划线__、`代码`、[文字](链接)。"
        "各类型的必填字段：heading{level(1-4),text}、paragraph{text}、list{items[],ordered?}、"
        "table{headers[],rows[][]}、image{path}、"
        "chart{chartType:bar|line|pie,categories[],series:[{name,values[]}]}（column/area/donut 会自动归类）、"
        "metric{label,value,delta?} 单卡 或 {items:[{label,value,delta?}]} 多卡、"
        "callout{text,tone?}、quote{text,cite?}。字段名写错会返回 INVALID_BLOCK 与 remedy，不是工具故障。"
    ),
}

_SLIDE_SCHEMA = {
    "type": "object",
    "description": (
        "幻灯片。layout ∈ cover/toc/section/bullets/metrics/chart/table/image/"
        "two-column/quote/end。字段：title、subtitle、eyebrow、blocks、notes。"
    ),
}

_SHEET_SCHEMA = {
    "type": "object",
    "description": (
        "工作表。字段：name、title、subtitle、columns[{key,title,width,format}]、"
        "rows（二维数组，单元格可写 {\"formula\":\"=...\",\"format\":\"#,##0\"}）、"
        "conditionalFormats、charts[{type:bar|line|pie,dataRange,categoriesRange,anchor,title}]。"
        "公式用声明式占位：{row} 表示当前行号，{col:列键} 表示该列的列字母，"
        "例如 ={col:revenue}{row}/{col:cost}{row}-1；生成器绑定真实行号，不要自己数第几行。"
        "图表的 dataRange/categoriesRange 支持跨表写法 \"明细!$B$2:$B$4\"；第一行是文本时自动当系列名，"
        "文本类目自动走 strRef（7月不会变成 7）。"
    ),
}


@tool(
    name="office_artifact_create",
    description=(
        "生成真实可打开的 Word / Excel / PowerPoint 文件（OOXML，不是 HTML 改名）。"
        "用块模型描述内容：段落、1-4 级标题、有序/无序列表、表格、图片、柱/折线/饼图表、"
        "提示块、引言、指标卡、分页。选一套模板（formal-report 正式汇报 / "
        "product-launch 产品发布 / data-report 数据报表）即可保证版式与配色统一。"
        "PPT 图表页使用原生图表对象（WPS/PowerPoint 里可改数据与样式）；"
        "若某种图型退回位图，返回的 metrics.chartRendering 会如实标为 bitmap，不要对外宣称可编辑。"
        "生成后会登记进产物台账，并返回文件路径、字节数、页数/表数、耗时与告警"
        "（Word 的页数是版心估算，字段 estimatedPagesBasis 会写明口径；PPT 页数与 Excel 表数是实际值）。"
    ),
    params={
        "format": {
            "type": "string",
            "enum": ["docx", "pptx", "xlsx"],
            "description": "输出格式。docx 用 blocks；pptx 用 slides（或用 blocks 自动分页）；xlsx 用 sheets。",
        },
        "template": {
            "type": "string",
            "enum": ["formal-report", "product-launch", "data-report"],
            "description": "设计模板，决定配色/字体/间距。默认 formal-report。",
        },
        "title": {"type": "string", "description": "文档标题（也用于封面与文件命名）。"},
        "subtitle": {"type": "string", "description": "副标题 / 一句话说明。"},
        "author": {"type": "string", "description": "作者或团队名。"},
        "department": {"type": "string", "description": "部门（Word 封面用）。"},
        "eyebrow": {"type": "string", "description": "文档眼标（封面顶部小字，如「季度经营分析」）。"},
        "blocks": {"type": "array", "items": _BLOCK_SCHEMA, "description": "内容块（docx 必填；pptx 可代替 slides 自动分页）。"},
        "slides": {"type": "array", "items": _SLIDE_SCHEMA, "description": "幻灯片数组（pptx 用，优先生效）。"},
        "sheets": {"type": "array", "items": _SHEET_SCHEMA, "description": "工作表数组（xlsx 必填）。"},
        "filename": {"type": "string", "description": "文件名（不含目录）。不给则按标题+时间戳生成。"},
        "outputDir": {"type": "string", "description": "输出目录。不给则用工作区 outputs/office。"},
        "previewOnly": {
            "type": "boolean",
            "description": "true 时只返回结构预览，不落盘（用于先和用户确认页数/结构）。",
        },
    },
    required=["format"],
    sandbox=SandboxToolDescriptor.artifact(kind="artifact.office_artifact_create"),
)
async def office_artifact_create(
    format: str,
    template: str = "formal-report",
    title: str | None = None,
    subtitle: str | None = None,
    author: str | None = None,
    department: str | None = None,
    eyebrow: str | None = None,
    blocks: list[dict[str, Any]] | None = None,
    slides: list[dict[str, Any]] | None = None,
    sheets: list[dict[str, Any]] | None = None,
    filename: str | None = None,
    outputDir: str | None = None,  # noqa: N803 - 参数名与对外 schema 保持一致
    previewOnly: bool = False,  # noqa: N803
) -> str:
    ctx = current_tool_context.get()
    spec: dict[str, Any] = {
        "format": format,
        "template": template,
        "title": title or "",
        "subtitle": subtitle or "",
        "author": author or "",
        "department": department or "",
        "eyebrow": eyebrow or "",
    }
    if blocks:
        spec["blocks"] = blocks
    if slides:
        spec["slides"] = slides
    if sheets:
        spec["sheets"] = sheets
    if filename:
        spec["filename"] = filename

    out_dir: Path | None = None
    if outputDir:
        out_dir = Path(outputDir).expanduser()
    elif ctx is not None and getattr(ctx, "workspace_dir", ""):
        out_dir = Path(str(ctx.workspace_dir)) / "outputs" / "office"

    try:
        if previewOnly:
            payload = preview(spec)
            payload["previewOnly"] = True
            return json.dumps(payload, ensure_ascii=False)
        result = await asyncio.to_thread(render, spec, out_dir=out_dir)
    except OfficeRenderError as exc:
        # 失败带 code + remedy，模型能据此改参数重试，而不是瞎猜。
        # 明确写「不是工具故障」：否则模型会把参数校验失败读成内部崩溃，转去手写 python-pptx。
        data = exc.to_payload()
        data["hint"] = "这是参数问题，不是工具故障。按 remedy 改好字段后重新调用同一个工具即可。"
        # 用 RetryableToolInputError：envelope 才会保留这段结构化说明并把 retry_allowed
        # 标成 True。裸 ToolError 会被上层降级成 "failed with an internal error"。
        raise RetryableToolInputError(json.dumps(data, ensure_ascii=False)) from exc

    payload = result.to_payload()
    mime = _MIME.get(result.format, "application/octet-stream")

    artifact: dict[str, Any] | None = None
    if ctx is not None and getattr(ctx, "artifact_media_root", "") and ctx.artifact_session_id:
        try:
            store = ArtifactStore(ctx.artifact_media_root)
            ref = await asyncio.to_thread(
                store.publish_file,
                result.path,
                session_id=ctx.artifact_session_id,
                session_key=ctx.session_key,
                name=Path(result.path).name,
                mime=mime,
                source="office_artifact_create",
                max_bytes=DEFAULT_ARTIFACT_MAX_BYTES,
                disk_budget_bytes=DEFAULT_ARTIFACT_DISK_BUDGET_BYTES,
            )
            artifact = artifact_payload(ref)
            ctx.published_artifacts.append(artifact)
        except ArtifactError as exc:
            payload["warnings"] = [
                *payload.get("warnings", []),
                f"文件已生成，但登记进产物台账失败：{exc}",
            ]

    response: dict[str, Any] = {
        "status": "generated",
        "file": {
            "path": result.path,
            "name": Path(result.path).name,
            "bytes": result.bytes,
            "mime": mime,
        },
        "readout": payload["metrics"],
        "elapsedMs": result.elapsed_ms,
        "template": result.template,
        "warnings": payload.get("warnings", []),
    }
    if artifact is not None:
        response["artifact"] = {k: v for k, v in artifact.items() if k != "download_url"}
    response["note"] = (
        "文件已落盘并登记。不要粘贴文件内容或下载链接；用一两句话说明生成了什么、"
        "页数/表数与需要注意的告警。"
    )
    return json.dumps(response, ensure_ascii=False)


__all__ = ["office_artifact_create"]
