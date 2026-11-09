from __future__ import annotations

import hashlib
import os
import re
import tempfile
import zipfile
from pathlib import Path
from typing import Any

from errors import OfficeError
from lxml import etree

MAX_FILE_BYTES = 100 * 1024 * 1024
REQUIRED_PARTS = {
    "word": "word/document.xml",
    "excel": "xl/workbook.xml",
    "ppt": "ppt/presentation.xml",
}
EXTENSIONS = {"word": ".docx", "excel": ".xlsx", "ppt": ".pptx"}
PART_PATTERNS = {
    "word": re.compile(r"word/(?:document|header\d+|footer\d+|footnotes|endnotes|comments)\.xml$"),
    "ppt": re.compile(r"ppt/(?:slides/slide\d+|notesSlides/notesSlide\d+)\.xml$"),
}
TEXT_TAGS = {
    "word": "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}t",
    "ppt": "{http://schemas.openxmlformats.org/drawingml/2006/main}t",
}
PARAGRAPH_TAGS = {
    "word": "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}p",
    "ppt": "{http://schemas.openxmlformats.org/drawingml/2006/main}p",
}
XML_SPACE = "{http://www.w3.org/XML/1998/namespace}space"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def artifact(path: Path) -> dict[str, Any]:
    return {"path": str(path), "bytes": path.stat().st_size, "sha256": sha256(path)}


def validate_ooxml(path_value: str, family: str) -> Path:
    path = Path(path_value).expanduser()
    if path.suffix.lower() in {".docm", ".dotm", ".xlsm", ".xltm", ".pptm", ".potm", ".ppam"}:
        raise OfficeError("MACRO_CONTENT_BLOCKED", "宏启用文档不在本技能允许范围内")
    if path.suffix.lower() != EXTENSIONS[family]:
        raise OfficeError("UNSUPPORTED_FORMAT", f"仅支持 {EXTENSIONS[family]} 文件")
    if not path.is_file():
        raise OfficeError("INPUT_NOT_FOUND", f"输入文件不存在：{path}")
    if path.stat().st_size > MAX_FILE_BYTES:
        raise OfficeError("INPUT_TOO_LARGE", "输入文件超过 100 MiB 限制")
    path = path.resolve()
    try:
        with zipfile.ZipFile(path) as archive:
            names = archive.namelist()
            if REQUIRED_PARTS[family] not in names:
                raise OfficeError("INVALID_OOXML", "文件缺少必需的 OOXML 部件")
            lowered = [name.lower() for name in names]
            if any(
                name.endswith("vbaproject.bin") or "/activex/" in name or "macrosheet" in name
                for name in lowered
            ):
                raise OfficeError("MACRO_CONTENT_BLOCKED", "文档含 VBA、宏表或 ActiveX 内容")
            if sum(info.file_size for info in archive.infolist()) > 512 * 1024 * 1024:
                raise OfficeError("INPUT_TOO_LARGE", "OOXML 解压后超过 512 MiB 限制")
    except zipfile.BadZipFile as exc:
        raise OfficeError("INVALID_OOXML", "输入不是有效的 OOXML ZIP 容器") from exc
    return path


def prepare_output(
    request: dict[str, Any],
    family: str,
    input_path: Path | None,
) -> tuple[Path, str]:
    output = Path(request["output_path"]).expanduser().resolve()
    if output.suffix.lower() != EXTENSIONS[family]:
        raise OfficeError("UNSUPPORTED_FORMAT", f"输出必须使用 {EXTENSIONS[family]} 扩展名")
    same_path = input_path is not None and output == input_path
    if output.exists() and not request.get("allow_overwrite", False):
        code = "OVERWRITE_REQUIRED" if same_path else "OUTPUT_EXISTS"
        raise OfficeError(code, "输出已存在；覆盖须显式设置 allow_overwrite=true")
    output.parent.mkdir(parents=True, exist_ok=True)
    return output, "in_place" if same_path else ("copy" if input_path else "new")


def temporary_output(output: Path) -> Path:
    descriptor, name = tempfile.mkstemp(
        prefix=".marguerite-",
        suffix=output.suffix,
        dir=output.parent,
    )
    os.close(descriptor)
    return Path(name)


def _set_space(node: etree._Element) -> None:
    text = node.text or ""
    if text[:1].isspace() or text[-1:].isspace():
        node.set(XML_SPACE, "preserve")
    elif XML_SPACE in node.attrib:
        del node.attrib[XML_SPACE]


def _replace_once(nodes: list[etree._Element], start: int, length: int, replacement: str) -> None:
    texts = [node.text or "" for node in nodes]
    starts: list[int] = []
    position = 0
    for text in texts:
        starts.append(position)
        position += len(text)
    end = start + length - 1
    first = next(
        i
        for i, (offset, text) in enumerate(zip(starts, texts))
        if offset <= start < offset + len(text)
    )
    last = next(
        i
        for i, (offset, text) in enumerate(zip(starts, texts))
        if offset <= end < offset + len(text)
    )
    first_offset = start - starts[first]
    last_offset = end - starts[last]
    if first == last:
        text = texts[first]
        nodes[first].text = text[:first_offset] + replacement + text[last_offset + 1 :]
        _set_space(nodes[first])
        return
    nodes[first].text = texts[first][:first_offset] + replacement
    _set_space(nodes[first])
    for index in range(first + 1, last):
        nodes[index].text = ""
    nodes[last].text = texts[last][last_offset + 1 :]
    _set_space(nodes[last])


def _replace_in_paragraph(
    paragraph: etree._Element,
    family: str,
    find: str,
    replacement: str,
) -> int:
    nodes = list(paragraph.iter(TEXT_TAGS[family]))
    count = 0
    while nodes:
        full = "".join(node.text or "" for node in nodes)
        start = full.find(find)
        if start < 0:
            break
        _replace_once(nodes, start, len(find), replacement)
        count += 1
    return count


def patch_ooxml(
    request: dict[str, Any],
    family: str,
    replacements: list[dict[str, Any]],
    *,
    require_all: bool,
    missing_code: str,
) -> dict[str, Any]:
    source = validate_ooxml(request["input_path"], family)
    source_hash = sha256(source)
    output, mode = prepare_output(request, family, source)
    temp = temporary_output(output)
    counts = [0 for _ in replacements]
    try:
        with zipfile.ZipFile(source) as src, zipfile.ZipFile(temp, "w") as dst:
            dst.comment = src.comment
            for info in src.infolist():
                data = src.read(info.filename)
                if PART_PATTERNS[family].fullmatch(info.filename):
                    parser = etree.XMLParser(resolve_entities=False, no_network=True, recover=False)
                    root = etree.fromstring(data, parser)
                    for paragraph in root.iter(PARAGRAPH_TAGS[family]):
                        for index, replacement in enumerate(replacements):
                            counts[index] += _replace_in_paragraph(
                                paragraph,
                                family,
                                replacement["find"],
                                replacement["replace"],
                            )
                    data = etree.tostring(
                        root,
                        encoding="UTF-8",
                        xml_declaration=True,
                        standalone=True,
                    )
                dst.writestr(info, data)
        for index, replacement in enumerate(replacements):
            expected = replacement.get("expected_count")
            if expected is not None and counts[index] != expected:
                raise OfficeError(
                    "REPLACEMENT_COUNT_MISMATCH",
                    "替换次数与 expected_count 不符",
                    details={
                        "find": replacement["find"],
                        "expected": expected,
                        "actual": counts[index],
                    },
                )
            if require_all and counts[index] == 0:
                raise OfficeError(
                    missing_code,
                    "至少一个待替换文本未找到",
                    details={"find": replacement["find"]},
                )
        os.replace(temp, output)
    except Exception:
        temp.unlink(missing_ok=True)
        raise
    return {
        "replacement_count": sum(counts),
        "replacements": [
            {"find": replacement["find"], "count": counts[index]}
            for index, replacement in enumerate(replacements)
        ],
        "mode": mode,
        "source_sha256": source_hash,
        "output": artifact(output),
    }
