"""ComfyUI API-format workflow validation and output-node selection (Task 14).

The UI graph exported by ComfyUI (``nodes``/``links`` arrays) is not the prompt
API format (a mapping of node id -> ``class_type``/``inputs``).  This module
validates the latter, applies an explicit parameter mapping, and refuses to
guess which output node owns the files to download.
"""

from __future__ import annotations

import hashlib
import json
import logging
import math
import re
from collections.abc import Mapping
from typing import Any

logger = logging.getLogger(__name__)

_NODE_ID_RE = re.compile(r"^[A-Za-z0-9_.:-]{1,64}$")
_MEDIA_EXTENSIONS = {
    ".png",
    ".jpg",
    ".jpeg",
    ".webp",
    ".gif",
    ".mp4",
    ".webm",
    ".mov",
    ".wav",
    ".mp3",
    ".flac",
    ".ogg",
}
_FILE_OUTPUT_CLASSES = {
    "SaveImage",
    "PreviewImage",
    "SaveAnimatedWEBP",
    "SaveAnimatedPNG",
    "SaveVideo",
    "PreviewVideo",
    "VideoCombine",
    "VHS_VideoCombine",
    "SaveAudio",
    "PreviewAudio",
}
_LINK_TYPES = {"IMAGE", "LATENT", "MODEL", "CLIP", "VAE", "CONDITIONING", "MASK", "AUDIO"}


class WorkflowError(ValueError):
    """Actionable workflow validation error."""

    def __init__(self, code: str, message: str, *, details: dict[str, Any] | None = None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.details = details or {}


def canonical_workflow_hash(workflow: Mapping[str, Any]) -> str:
    raw = json.dumps(workflow, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def _object_info_inputs(node_info: Mapping[str, Any]) -> dict[str, Any]:
    input_block = node_info.get("input")
    if not isinstance(input_block, Mapping):
        return {}
    result: dict[str, Any] = {}
    for section in ("required", "optional"):
        values = input_block.get(section)
        if isinstance(values, Mapping):
            result.update(values)
    return result


def _spec_type(spec: Any) -> str:
    if not isinstance(spec, (list, tuple)) or not spec:
        return ""
    first = spec[0]
    if isinstance(first, str):
        return first
    if isinstance(first, list):
        return "COMBO"
    return ""


def _spec_options(spec: Any) -> dict[str, Any]:
    if not isinstance(spec, (list, tuple)) or len(spec) < 2:
        return {}
    options = spec[1]
    return dict(options) if isinstance(options, Mapping) else {}


def _validate_literal(name: str, value: Any, spec: Any) -> None:
    kind = _spec_type(spec)
    options = _spec_options(spec)
    if kind in {"INT", "FLOAT"}:
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise WorkflowError(
                "COMFY_PARAM_INVALID", f"参数 {name} 必须是 {kind}", details={"input": name}
            )
        if not math.isfinite(float(value)):
            raise WorkflowError("COMFY_PARAM_INVALID", f"参数 {name} 必须是有限数字")
        minimum = options.get("min")
        maximum = options.get("max")
        if isinstance(minimum, (int, float)) and value < minimum:
            raise WorkflowError(
                "COMFY_PARAM_INVALID", f"参数 {name}={value} 小于下限 {minimum}"
            )
        if isinstance(maximum, (int, float)) and value > maximum:
            raise WorkflowError(
                "COMFY_PARAM_INVALID", f"参数 {name}={value} 大于上限 {maximum}"
            )
        if kind == "INT" and not isinstance(value, int):
            raise WorkflowError("COMFY_PARAM_INVALID", f"参数 {name} 必须是整数")
        return
    if kind == "STRING":
        if not isinstance(value, str):
            raise WorkflowError("COMFY_PARAM_INVALID", f"参数 {name} 必须是字符串")
        return
    if kind == "BOOLEAN":
        if not isinstance(value, bool):
            raise WorkflowError("COMFY_PARAM_INVALID", f"参数 {name} 必须是布尔值")
        return
    if kind == "COMBO":
        first = spec[0] if isinstance(spec, (list, tuple)) else None
        choices: Any = None
        if isinstance(first, list):
            choices = first  # real /object_info: [["a", "b"], {...}]
        elif first == "COMBO":
            choices = options.get("choices") or options.get("values")
        if isinstance(choices, list) and value not in choices:
            raise WorkflowError(
                "COMFY_PARAM_INVALID",
                f"参数 {name}={value!r} 不在可选值中",
                details={"allowed": choices[:50]},
            )
        return
    if kind == "IMAGEUPLOAD":
        if not isinstance(value, str) or not value:
            raise WorkflowError("COMFY_PARAM_INVALID", f"参数 {name} 必须是已上传文件名")
        return
    if kind and kind.upper() in _LINK_TYPES:
        raise WorkflowError(
            "COMFY_PARAM_REQUIRES_LINK",
            f"参数 {name} 类型为 {kind}，必须连接上游节点，不能用字面值替代",
        )


def _parse_mapping(raw: Any, prompt_text: str) -> list[dict[str, Any]]:
    if raw is None:
        return []
    entries: list[dict[str, Any]] = []
    if isinstance(raw, Mapping):
        for key, item in raw.items():
            if isinstance(item, Mapping) and "nodeId" in item and "input" in item:
                entry = dict(item)
            else:
                text = str(key)
                if "." not in text:
                    raise WorkflowError(
                        "COMFY_PARAM_MAPPING_INVALID",
                        f"参数映射键 {text!r} 必须是 '节点ID.输入名'",
                    )
                node_id, input_name = text.split(".", 1)
                if isinstance(item, Mapping) and item.get("from") == "prompt":
                    entry = {"nodeId": node_id, "input": input_name, "from": "prompt"}
                else:
                    entry = {"nodeId": node_id, "input": input_name, "value": item}
            entries.append(entry)
        return entries
    if not isinstance(raw, list):
        raise WorkflowError(
            "COMFY_PARAM_MAPPING_INVALID", "parameterMapping 必须是数组或点号键对象"
        )
    for item in raw:
        if not isinstance(item, Mapping):
            raise WorkflowError("COMFY_PARAM_MAPPING_INVALID", "参数映射项必须是对象")
        entries.append(dict(item))
    return entries


def apply_parameter_mapping(
    workflow: dict[str, Any], raw_mapping: Any, *, prompt_text: str = ""
) -> list[dict[str, Any]]:
    entries = _parse_mapping(raw_mapping, prompt_text)
    normalized: list[dict[str, Any]] = []
    for entry in entries:
        node_id = str(entry.get("nodeId") or "").strip()
        input_name = str(entry.get("input") or "").strip()
        if node_id not in workflow:
            raise WorkflowError(
                "COMFY_PARAM_NODE_UNKNOWN", f"参数映射引用了不存在的节点 {node_id!r}"
            )
        node = workflow[node_id]
        if not isinstance(node, dict) or not isinstance(node.get("inputs"), dict):
            raise WorkflowError("COMFY_WORKFLOW_INVALID", f"节点 {node_id} 缺少 inputs 对象")
        if not input_name:
            raise WorkflowError("COMFY_PARAM_MAPPING_INVALID", "参数映射缺少 input")
        source = str(entry.get("from") or "literal")
        if source == "prompt":
            value: Any = prompt_text
        elif "value" in entry:
            value = entry.get("value")
            source = "literal"
        else:
            raise WorkflowError(
                "COMFY_PARAM_MAPPING_INVALID",
                f"映射 {node_id}.{input_name} 缺少 value 或 from='prompt'",
            )
        node["inputs"][input_name] = value
        normalized.append(
            {"nodeId": node_id, "input": input_name, "source": source, "value": value}
        )
    return normalized


def validate_api_workflow(workflow: Any) -> dict[str, Any]:
    if not isinstance(workflow, Mapping) or not workflow:
        raise WorkflowError("COMFY_WORKFLOW_INVALID", "工作流必须是非空 JSON 对象")
    if isinstance(workflow.get("nodes"), list) and (
        "links" in workflow or "last_node_id" in workflow or "groups" in workflow
    ):
        raise WorkflowError(
            "COMFY_UI_WORKFLOW_REJECTED",
            "检测到 ComfyUI UI 工作流（nodes/links），不是 API 格式；"
            "请使用 Save (API Format) 导出的 prompt JSON",
        )
    for node_id, node in workflow.items():
        key = str(node_id)
        if not _NODE_ID_RE.fullmatch(key):
            raise WorkflowError("COMFY_WORKFLOW_INVALID", f"非法节点 id：{key!r}")
        if not isinstance(node, Mapping):
            raise WorkflowError("COMFY_WORKFLOW_INVALID", f"节点 {key} 必须是对象")
        class_type = node.get("class_type")
        if not isinstance(class_type, str) or not class_type.strip():
            raise WorkflowError(
                "COMFY_WORKFLOW_INVALID",
                f"节点 {key} 缺少 class_type；UI 工作流不能直接作为 /prompt 提交",
            )
        if not isinstance(node.get("inputs"), Mapping):
            raise WorkflowError("COMFY_WORKFLOW_INVALID", f"节点 {key}.inputs 必须是对象")
    for node_id, node in workflow.items():
        inputs = node["inputs"]
        for input_name, value in inputs.items():
            if (
                isinstance(value, list)
                and len(value) == 2
                and isinstance(value[1], int)
                and not isinstance(value[1], bool)
            ):
                source_id, slot = value
                if str(source_id) not in workflow:
                    raise WorkflowError(
                        "COMFY_WORKFLOW_LINK_INVALID",
                        f"节点 {node_id}.{input_name} 引用了不存在的上游节点 {source_id!r}",
                    )
                if slot < 0:
                    raise WorkflowError(
                        "COMFY_WORKFLOW_LINK_INVALID",
                        f"节点 {node_id}.{input_name} 的输出槽必须是非负整数",
                    )
    return dict(workflow)


def select_output_nodes(
    workflow: Mapping[str, Any],
    object_info: Mapping[str, Any] | None = None,
    requested: Any = None,
) -> tuple[list[str], list[dict[str, Any]]]:
    candidates: list[dict[str, Any]] = []
    for node_id, node in workflow.items():
        class_type = str(node.get("class_type") or "")
        info = object_info.get(class_type) if isinstance(object_info, Mapping) else None
        info = info if isinstance(info, Mapping) else {}
        is_output = info.get("output_node") is True or class_type in _FILE_OUTPUT_CLASSES
        if is_output:
            candidates.append({"nodeId": str(node_id), "classType": class_type})
    by_id = {item["nodeId"]: item for item in candidates}

    if requested is None or requested == "" or requested == []:
        selected = list(by_id)
        if not selected:
            raise WorkflowError(
                "COMFY_OUTPUT_NODE_REQUIRED",
                "未识别到文件输出节点；请在 object_info 可用时确认工作流包含 SaveImage/"
                "SaveVideo 等输出节点，并显式选择",
            )
        if len(selected) > 1:
            raise WorkflowError(
                "COMFY_OUTPUT_NODE_AMBIGUOUS",
                "工作流有多个输出节点，拒绝猜测要下载哪一个；请指定 outputNodeId(s)",
                details={"candidates": candidates},
            )
        return selected, candidates

    requested_ids = requested if isinstance(requested, list) else [requested]
    selected: list[str] = []
    for raw_id in requested_ids:
        node_id = str(raw_id or "").strip()
        if node_id not in workflow:
            raise WorkflowError(
                "COMFY_OUTPUT_NODE_INVALID", f"输出节点 {node_id!r} 不在工作流中"
            )
        # Explicit selection may name a custom output node that object_info
        # does not mark ``output_node``.  This is not a guess: only this node's
        # history descriptors are considered, and non-media bytes are rejected.
        if node_id not in selected:
            selected.append(node_id)
    if not selected:
        raise WorkflowError("COMFY_OUTPUT_NODE_REQUIRED", "至少选择一个输出节点")
    return selected, candidates


def validate_workflow(
    raw_workflow: Any,
    *,
    object_info: Mapping[str, Any] | None = None,
    parameter_mapping: Any = None,
    prompt_text: str = "",
    output_node_ids: Any = None,
) -> dict[str, Any]:
    workflow = validate_api_workflow(raw_workflow)
    original_hash = canonical_workflow_hash(workflow)
    mapping = apply_parameter_mapping(workflow, parameter_mapping, prompt_text=prompt_text)

    if object_info:
        for node_id, node in workflow.items():
            class_type = str(node["class_type"])
            info = object_info.get(class_type)
            if not isinstance(info, Mapping):
                raise WorkflowError(
                    "COMFY_CLASS_UNKNOWN",
                    f"节点 {node_id} 的 class_type {class_type!r} 不在当前 ComfyUI object_info 中",
                )
            input_block = info.get("input")
            required = (
                input_block.get("required")
                if isinstance(input_block, Mapping)
                and isinstance(input_block.get("required"), Mapping)
                else {}
            )
            for required_name in required:
                if required_name not in node["inputs"]:
                    raise WorkflowError(
                        "COMFY_PARAM_REQUIRED",
                        f"节点 {node_id}（{class_type}）缺少必填输入 {required_name!r}",
                        details={"nodeId": node_id, "input": required_name},
                    )
            specs = _object_info_inputs(info)
            for entry in mapping:
                if entry["nodeId"] != node_id:
                    continue
                input_name = entry["input"]
                if input_name not in specs:
                    raise WorkflowError(
                        "COMFY_PARAM_UNKNOWN",
                        f"节点 {node_id}（{class_type}）没有输入 {input_name!r}",
                        details={"allowed": sorted(specs)},
                    )
            for input_name, value in node["inputs"].items():
                if input_name not in specs:
                    # Some custom nodes accept dynamic/hidden inputs not listed
                    # in object_info; only explicitly mapped unknown names are
                    # rejected.  Known specs below still validate their values.
                    continue
                if (
                    isinstance(value, list)
                    and len(value) == 2
                    and isinstance(value[1], int)
                    and not isinstance(value[1], bool)
                ):
                    continue  # upstream link, already checked structurally
                _validate_literal(f"{node_id}.{input_name}", value, specs[input_name])

    selected, candidates = select_output_nodes(workflow, object_info, output_node_ids)
    return {
        "workflow": workflow,
        "workflowHash": original_hash,
        "effectiveWorkflowHash": canonical_workflow_hash(workflow),
        "parameterMapping": mapping,
        "outputNodeIds": selected,
        "outputCandidates": candidates,
        "outputSelectionSource": "explicit" if output_node_ids else "auto:single",
    }


def _safe_relative_path(value: Any, field: str) -> str:
    text = str(value or "")
    if not text or "\x00" in text or "\\" in text:
        raise WorkflowError("COMFY_OUTPUT_PATH_INVALID", f"输出 {field} 非法")
    if text.startswith("/") or re.match(r"^[A-Za-z]:", text):
        raise WorkflowError("COMFY_OUTPUT_PATH_INVALID", f"输出 {field} 不允许绝对路径")
    parts = text.split("/")
    if any(part in {"", ".", ".."} for part in parts):
        raise WorkflowError("COMFY_OUTPUT_PATH_INVALID", f"输出 {field} 含路径穿越")
    return text


def extract_output_files(
    history_entry: Mapping[str, Any], output_node_ids: list[str]
) -> list[dict[str, Any]]:
    outputs = history_entry.get("outputs")
    if not isinstance(outputs, Mapping):
        outputs = {}
    files: list[dict[str, Any]] = []
    seen: set[tuple[str, str, str, str]] = set()
    for node_id in output_node_ids:
        node_output = outputs.get(node_id)
        if not isinstance(node_output, Mapping):
            continue
        for key in ("images", "gifs", "videos", "audio", "files"):
            descriptors = node_output.get(key)
            if not isinstance(descriptors, list):
                continue
            for descriptor in descriptors:
                if not isinstance(descriptor, Mapping):
                    continue
                filename = str(descriptor.get("filename") or "")
                extension = "." + filename.rsplit(".", 1)[-1].lower() if "." in filename else ""
                if extension not in _MEDIA_EXTENSIONS:
                    continue
                try:
                    filename = _safe_relative_path(filename, "filename")
                    subfolder = _safe_relative_path(
                        str(descriptor.get("subfolder") or ""), "subfolder"
                    ) if descriptor.get("subfolder") else ""
                except WorkflowError as exc:
                    logger.warning("comfyui workflow output descriptor skipped: %s", exc)
                    continue
                file_type = str(descriptor.get("type") or "output")
                if file_type not in {"output", "temp"}:
                    # Never turn a history response into an arbitrary /input read.
                    continue
                identity = (node_id, filename, subfolder, file_type)
                if identity in seen:
                    continue
                seen.add(identity)
                files.append(
                    {
                        "nodeId": node_id,
                        "field": key,
                        "filename": filename,
                        "subfolder": subfolder,
                        "type": file_type,
                        "viewQuery": {
                            "filename": filename,
                            "subfolder": subfolder,
                            "type": file_type,
                        },
                    }
                )
    return files
