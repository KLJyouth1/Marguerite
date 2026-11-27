"""Markdown 产物的可执行验收检查器。

纯静态解析，不联网、不依赖外部工具；代码围栏内的内容一律不参与结构判定
（否则代码里的 `# 注释` 会被误当成标题跳级）。
"""

from __future__ import annotations

import re
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

from ..report import (
    STATUS_FAIL,
    STATUS_PASS,
    CheckerResult,
    CheckRun,
    Finding,
    NotChecked,
)

KIND = "markdown"

MD_CHECKS: tuple[str, ...] = (
    "md.heading_skip",
    "md.empty_section",
    "md.table_column_mismatch",
    "md.dead_link",
    "md.dead_anchor",
    "md.image_missing",
    "md.placeholder",
)

_HEADING = re.compile(r"^(#{1,6})\s+(.+?)\s*#*\s*$")
_FENCE = re.compile(r"^\s*(```+|~~~+)")
_LINK = re.compile(r"(?<!\!)\[([^\]]*)\]\(([^()\s]*(?:\([^()]*\))?[^()]*)\)")
# 图片单独一条通道：上面的 _LINK 用负向前瞻跳过了 `![...]`，
# 于是「产物里的图片指向不存在的文件」曾经是完全的盲区（连 notChecked 都没有）。
_IMAGE = re.compile(r"!\[([^\]]*)\]\(([^()\s]*(?:\([^()]*\))?[^()]*)\)")
_SEPARATOR = re.compile(r"^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$")
# 显式 HTML 锚点：真实文档大量用 `<a id="s01"></a>` 做脚注锚点，
# 只认标题 slug 会把这类合法锚点全判死（真实 docs 里 74 处死锚点有 72 处是这个原因）。
_HTML_ANCHOR = re.compile(r"""<a\s+[^>]*(?:id|name)\s*=\s*["']([^"']+)["']""", re.I)
_INLINE_CODE = re.compile(r"`[^`]*`")
_PLACEHOLDER_PATTERNS: tuple[tuple[re.Pattern[str], str], ...] = (
    (re.compile(r"\{\{.*?\}\}", re.S), "未替换的模板占位符 {{...}}"),
    (re.compile(r"\bTODO\b"), "TODO 未完成标记"),
    (re.compile(r"\bFIXME\b"), "FIXME 未修复标记"),
    (re.compile(r"\bTBD\b"), "TBD 待定标记"),
    (re.compile(r"\bXXX\b"), "XXX 占位符"),
    (re.compile(r"lorem\s+ipsum", re.I), "Lorem ipsum 占位文案"),
    (re.compile(r"待补充|待填写|待完善|此处填写"), "中文占位文案"),
)


def _all_not_checked(reason: str) -> CheckerResult:
    return CheckerResult(
        not_checked=[NotChecked(check_id=check, reason=reason) for check in MD_CHECKS],
        meta={"kind": KIND, "degraded": reason},
    )


def slugify(title: str) -> str:
    """GitHub 风格锚点：小写、去标点、空格转连字符。"""
    text = title.strip().lower()
    text = re.sub(r"[^\w\u4e00-\u9fff\s-]", "", text)
    text = re.sub(r"\s+", "-", text)
    return text.strip("-")


@dataclass
class _Heading:
    line_no: int
    level: int
    title: str
    slug: str


def _strip_fences(lines: list[str]) -> list[bool]:
    """返回每行是否属于代码围栏（含围栏行本身）。"""
    inside = False
    mask: list[bool] = []
    for line in lines:
        if _FENCE.match(line):
            mask.append(True)
            inside = not inside
            continue
        mask.append(inside)
    return mask


def _cell_count(row: str) -> int:
    stripped = row.strip()
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    # 行内代码里的 `|` 不是单元格分隔符。真实 docs 里 53 处「列数不一致」有 50 处
    # 是 `` `/cmd|arg` `` 这种写法被硬拆成两列 —— 那是量具错，不是产物错。
    stripped = _INLINE_CODE.sub("CODE", stripped)
    # 拆未转义的竖线
    parts = re.split(r"(?<!\\)\|", stripped)
    return len(parts)


def _split_target(raw: str) -> str:
    target = raw.strip()
    if target.startswith("<") and ">" in target:
        return target[1 : target.index(">")]
    # 去掉可选的 title：url "title"
    match = re.match(r"(\S+)\s+[\"'(].*$", target, re.S)
    if match:
        return match.group(1)
    return target


def check(path: Path, *, base_dir: Path | None = None, **_unused: Any) -> CheckerResult:
    target = Path(path)
    if not target.is_file():
        return _all_not_checked(f"文件不存在：{target}")
    started = time.monotonic()
    try:
        # utf-8-sig：Windows 上大量 Markdown 带 BOM，带 BOM 时首行 `# 标题` 会匹配不上，
        # 导致「第一个标题」被吞掉、标题跳级检测整体偏移。这不是小概率。
        text = target.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError as exc:
        return CheckerResult(
            checks=[CheckRun("md.heading_skip", STATUS_FAIL, "文件不是 UTF-8")],
            findings=[
                Finding(
                    code="md.encoding",
                    location=target.name,
                    message=f"Markdown 不是合法 UTF-8：{exc}",
                    evidence={"error": str(exc)},
                    remedy="以 UTF-8 重新保存",
                )
            ],
            not_checked=[NotChecked(check_id=c, reason="编码不可读") for c in MD_CHECKS],
            meta={"kind": KIND},
        )

    lines = text.splitlines()
    masked = _strip_fences(lines)
    root = Path(base_dir) if base_dir else target.parent

    findings: list[Finding] = []
    headings: list[_Heading] = []

    for index, line in enumerate(lines):
        if masked[index]:
            continue
        match = _HEADING.match(line)
        if not match:
            continue
        level = len(match.group(1))
        title = match.group(2).strip()
        headings.append(_Heading(line_no=index + 1, level=level, title=title, slug=slugify(title)))

    # 1. 标题层级跳级
    for previous, current in zip(headings, headings[1:]):
        if current.level > previous.level + 1:
            findings.append(
                Finding(
                    code="md.heading_skip",
                    location=f"{target.name}:{current.line_no}",
                    message=(
                        f"标题层级跳级：第 {previous.line_no} 行是 "
                        f"h{previous.level}「{previous.title}」，"
                        f"第 {current.line_no} 行直接到 h{current.level}「{current.title}」"
                    ),
                    evidence={
                        "line": current.line_no,
                        "fromLevel": previous.level,
                        "toLevel": current.level,
                        "fromTitle": previous.title,
                        "title": current.title,
                    },
                    remedy="补一级中间标题，或把当前标题降到 h" + str(previous.level + 1),
                )
            )

    # 2. 空章节
    for position, heading in enumerate(headings):
        body_start = heading.line_no  # 0-based 的下一行
        body_end = len(lines)
        for later in headings[position + 1 :]:
            if later.level <= heading.level:
                body_end = later.line_no - 1
                break
        # 围栏里的内容也是内容：早期这里用 `not masked[i]` 把整段代码块当成「空」，
        # 真实 docs 里 422 处空章节有 400 处其实是「章节正文就是一个代码块」——量具错。
        body = [lines[i] for i in range(body_start, body_end) if lines[i].strip()]
        if not body:
            findings.append(
                Finding(
                    code="md.empty_section",
                    location=f"{target.name}:{heading.line_no}",
                    message=f"空章节：h{heading.level}「{heading.title}」下面没有任何内容",
                    evidence={
                        "line": heading.line_no,
                        "level": heading.level,
                        "title": heading.title,
                    },
                    severity="warning",
                    remedy="补内容或删标题",
                )
            )

    # 3. 表格列数不一致
    index = 0
    while index < len(lines) - 1:
        if masked[index] or masked[index + 1]:
            index += 1
            continue
        if lines[index].strip().startswith("|") and _SEPARATOR.match(lines[index + 1]):
            expected = _cell_count(lines[index])
            row = index + 2
            while row < len(lines) and not masked[row] and lines[row].strip().startswith("|"):
                actual = _cell_count(lines[row])
                if actual != expected:
                    findings.append(
                        Finding(
                            code="md.table_column_mismatch",
                            location=f"{target.name}:{row + 1}",
                            message=(
                                f"表格列数不一致：表头 {expected} 列，"
                                f"第 {row + 1} 行 {actual} 列"
                            ),
                            evidence={
                                "line": row + 1,
                                "expectedColumns": expected,
                                "actualColumns": actual,
                                "row": lines[row][:200],
                            },
                            remedy="补齐或删除多余的单元格",
                        )
                    )
                row += 1
            index = row
            continue
        index += 1

    # 4/5. 死链与死锚点
    slug_set = {heading.slug for heading in headings}
    # 显式 HTML 锚点（`<a id="s01"></a>`）是合法的链接目标，必须加入已知集合。
    for line in lines:
        for match in _HTML_ANCHOR.finditer(line):
            slug_set.add(match.group(1).strip().lower())
    for line_no, line in enumerate(lines, start=1):
        if masked[line_no - 1]:
            continue
        for match in _LINK.finditer(line):
            raw_target = _split_target(match.group(2))
            if not raw_target:
                continue
            parsed = urlparse(raw_target)
            if parsed.scheme in ("http", "https", "mailto", "tel", "data", "ftp"):
                continue
            if parsed.scheme == "file":
                # file:///d:/x 是**绝对**本地路径，不是相对文档的链接。
                # 早期把它当相对路径拼到文档目录下，拼出 `d:Downloads\...` 这种
                # 必然不存在的路径 —— 真实 docs 里 1252/1273 处死链都是这个量具错。
                local = Path(unquote(parsed.path).lstrip("/"))
                if not local.exists():
                    findings.append(
                        Finding(
                            code="md.dead_link",
                            location=f"{target.name}:{line_no}",
                            message=f"本地文件链接指向不存在的路径：{raw_target}",
                            evidence={
                                "line": line_no,
                                "target": raw_target,
                                "resolved": str(local),
                            },
                            remedy="修正路径或移除链接",
                        )
                    )
                continue
            if raw_target.startswith("#"):
                anchor = slugify(unquote(raw_target[1:]))
                if anchor and anchor not in slug_set:
                    findings.append(
                        Finding(
                            code="md.dead_anchor",
                            location=f"{target.name}:{line_no}",
                            message=f"锚点不存在：{raw_target}",
                            evidence={
                                "line": line_no,
                                "target": raw_target,
                                "knownAnchors": sorted(slug_set)[:40],
                            },
                            remedy="修正锚点或补对应标题",
                        )
                    )
                continue
            relative = unquote(parsed.path)
            if not relative:
                continue
            resolved = (root / relative).resolve()
            if not resolved.exists():
                findings.append(
                    Finding(
                        code="md.dead_link",
                        location=f"{target.name}:{line_no}",
                        message=f"链接目标不存在：{relative}",
                        evidence={"line": line_no, "target": relative, "resolved": str(resolved)},
                        remedy="修正路径或移除链接",
                    )
                )

    # 6. 图片指向不存在的文件（相对路径才检查；外链不联网）
    external_images = 0
    for line_no, line in enumerate(lines, start=1):
        if masked[line_no - 1]:
            continue
        for match in _IMAGE.finditer(line):
            raw_target = _split_target(match.group(2))
            if not raw_target:
                continue
            parsed = urlparse(raw_target)
            if parsed.scheme in ("http", "https", "data", "ftp"):
                external_images += 1
                continue
            relative = unquote(parsed.path)
            if not relative:
                continue
            resolved = (root / relative).resolve()
            if not resolved.exists():
                findings.append(
                    Finding(
                        code="md.image_missing",
                        location=f"{target.name}:{line_no}",
                        message=f"图片不存在：{relative}（读者会看到破图/空白）",
                        evidence={
                            "line": line_no,
                            "target": relative,
                            "resolved": str(resolved),
                            "alt": match.group(1)[:80],
                        },
                        remedy="补上图片文件或改成可用的相对路径",
                    )
                )

    # 7. 占位符
    for pattern, message in _PLACEHOLDER_PATTERNS:
        match = pattern.search(text)
        if match:
            line_no = text[: match.start()].count("\n") + 1
            findings.append(
                Finding(
                    code="md.placeholder",
                    location=f"{target.name}:{line_no}",
                    message=f"{message}：「{match.group(0)[:40]}」",
                    evidence={"line": line_no, "matched": match.group(0)[:80]},
                    remedy="替换为真实内容",
                )
            )

    elapsed_ms = int((time.monotonic() - started) * 1000)
    failed_codes = {finding.code for finding in findings}
    checks = [
        CheckRun(
            check_id=code,
            status=STATUS_FAIL if code in failed_codes else STATUS_PASS,
            detail=f"{sum(1 for f in findings if f.code == code)} 处"
            if code in failed_codes
            else "通过",
            duration_ms=elapsed_ms,
        )
        for code in MD_CHECKS
    ]

    return CheckerResult(
        checks=checks,
        findings=findings,
        not_checked=[
            NotChecked(
                check_id="md.external_links",
                reason="外部链接（http/https）未联网核验，只检查站内相对路径",
            )
        ]
        + (
            [
                NotChecked(
                    check_id="md.external_images",
                    reason=f"{external_images} 张外部图片未下载核验（只看相对路径是否存在）",
                )
            ]
            if external_images
            else []
        ),
        meta={
            "kind": KIND,
            "lineCount": len(lines),
            "headingCount": len(headings),
            "elapsedMs": elapsed_ms,
        },
    )
