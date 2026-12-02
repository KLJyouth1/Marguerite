"""docx {{field}} 模板填充：OOXML 结构级替换 + 残留扫描必须为 0。

PRD 依据（docs/prd/2026-11-17-office-docs-forms.md F2 + AC-03）：
- 只动 ``word/*.xml`` 的文本节点（结构优先，不截屏复制）；数据来源显式传入。
- Word 会把 ``{{field}}`` 拆进多个 ``<w:t>`` run，本模块在段落级**合并连续
  ``<w:t>`` 后再替换**，替换文本写回第一个 run（保留其样式），其余 run 清空。
- 表格行复制继承既有行 XML（样式引用随行走），本函数处理纯占位符替换已覆盖
  AC-03 的「残留 = 0」主路径；表格样式行复制留给 UIA/模板库阶段的真实 docx 样例。
- ``residual_scan`` 是独立量具：``{{...}}`` / TODO / 待补充 残留必须为 0 才可交付。
"""

from __future__ import annotations

import re
import shutil
import zipfile
from pathlib import Path
from typing import Any

PLACEHOLDER_RE = re.compile(r"\{\{[^{}]*\}\}")
RESIDUAL_PATTERNS = (r"\{\{[^{}]*\}\}", r"\bTODO\b", r"待补充", r"待填写")

W_NS = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\""
_T_RE = re.compile(r"(<w:t(?:\s[^>]*)?>)(.*?)(</w:t>)", re.DOTALL)
_P_RE = re.compile(r"<w:p(?:\s[^>]*)?>.*?</w:p>", re.DOTALL)


class DocxFillError(Exception):
    def __init__(self, code: str, message: str) -> None:
        self.code = code
        super().__init__(message)


def _merge_and_replace(paragraph_xml: str, mapping: dict[str, str]) -> tuple[str, int]:
    """段落级：合并全部 ``<w:t>`` 文本 → 逐占位符替换 → 写回第一个 run。"""
    texts = _T_RE.findall(paragraph_xml)
    if not texts:
        return paragraph_xml, 0
    joined = "".join(t[1] for t in texts)
    replaced = joined
    hits = 0
    for key, value in mapping.items():
        token = "{{" + key + "}}"
        if token in replaced:
            replaced = replaced.replace(token, value)
            hits += 1
    if hits == 0:
        return paragraph_xml, 0
    first_open, _, _ = texts[0]
    rebuilt: list[str] = []
    consumed = False
    last_end = 0
    for m in _T_RE.finditer(paragraph_xml):
        rebuilt.append(paragraph_xml[last_end:m.start()])
        if not consumed:
            rebuilt.append(m.group(1) + _escape_xml(replaced) + m.group(3))
            consumed = True
        else:
            rebuilt.append(m.group(1) + m.group(3))  # 其余 run 清空文本
        last_end = m.end()
    rebuilt.append(paragraph_xml[last_end:])
    return "".join(rebuilt), hits


def _escape_xml(text: str) -> str:
    return (
        text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    )


def fill_template(template_path: Path | str, mapping: dict[str, str], out_path: Path | str) -> dict[str, Any]:
    """{{field}} → 真实值。返回 ``filled`` / ``unmatchedKeys`` / ``outPath``。

    残留必须为 0 的最终判定交给 ``residual_scan``（调用方在保存后必须跑一次）。
    """
    src = Path(template_path)
    if not src.is_file():
        raise DocxFillError("NO_TEMPLATE", f"模板不存在：{src}")
    dst = Path(out_path)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists():
        raise DocxFillError("OUT_EXISTS", f"输出已存在，不覆盖（版本线纪律）：{dst}")
    filled_keys: set[str] = set()
    shutil.copyfile(src, dst)
    # 重写 zip：逐条目复制，document 相关 XML 做段落级替换。
    tmp = dst.with_suffix(".tmp.docx")
    with zipfile.ZipFile(src) as zin, zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename.startswith("word/") and item.filename.endswith(".xml"):
                text = data.decode("utf-8")
                total_hits = 0
                out_parts: list[str] = []
                last = 0
                for pm in _P_RE.finditer(text):
                    out_parts.append(text[last:pm.start()])
                    new_p, hits = _merge_and_replace(pm.group(0), mapping)
                    out_parts.append(new_p)
                    total_hits += hits
                    last = pm.end()
                out_parts.append(text[last:])
                if total_hits:
                    data = "".join(out_parts).encode("utf-8")
                    filled_keys.add(item.filename)
            zout.writestr(item, data)
    tmp.replace(dst)
    unmatched = sorted(k for k in mapping if k not in _keys_seen(src, mapping))
    return {"outPath": str(dst), "filledInParts": sorted(filled_keys), "unmatchedKeys": unmatched}


def _keys_seen(src: Path, mapping: dict[str, str]) -> set[str]:
    """扫模板全文（合并跨 run 后）找出确实出现过的键。"""
    seen: set[str] = set()
    with zipfile.ZipFile(src) as zin:
        for item in zin.infolist():
            if item.filename.startswith("word/") and item.filename.endswith(".xml"):
                text = zin.read(item.filename).decode("utf-8")
                joined_per_p = ["".join(t[1] for t in _T_RE.findall(p)) for p in _P_RE.findall(text)]
                blob = "\n".join(joined_per_p) + text  # 兜底：非段落位置的裸占位符也算
                for key in mapping:
                    if "{{" + key + "}}" in blob:
                        seen.add(key)
    return seen


def residual_scan(docx_path: Path | str) -> dict[str, Any]:
    """残留扫描量具：占位符 / TODO / 待补充 计数。交付前必须全 0（AC-03）。"""
    path = Path(docx_path)
    if not path.is_file():
        raise DocxFillError("NO_FILE", f"文件不存在：{path}")
    counts: dict[str, int] = {p: 0 for p in RESIDUAL_PATTERNS}
    samples: list[str] = []
    with zipfile.ZipFile(path) as zin:
        for item in zin.infolist():
            if item.filename.startswith("word/") and item.filename.endswith(".xml"):
                text = zin.read(item.filename).decode("utf-8")
                merged = "".join(t[1] for t in _T_RE.findall(text))
                for pat in RESIDUAL_PATTERNS:
                    found = re.findall(pat, merged)
                    counts[pat] += len(found)
                    samples.extend(found[:3])
    residual_total = sum(counts.values())
    return {"residual": residual_total, "byPattern": counts, "samples": samples[:10], "pass": residual_total == 0}
