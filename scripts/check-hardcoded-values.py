#!/usr/bin/env python3
"""Find hardcoded URLs, network locations, ports and contextual magic values.

Exemptions are path- or syntax-based, never a file-wide mock/fake/dummy regex.
像素值不在本门禁职责内，如需治理应由设计令牌那条线负责。
The baseline only shrinks. --bootstrap-baseline works once, only when absent.
"""
from __future__ import annotations

import argparse
import ast
import bisect
from collections import Counter
from dataclasses import dataclass
from datetime import date
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "scripts" / "hardcoded-baseline.json"
DEFAULT_BASELINE_CAP = 968
SCOPES = ("core/src", "webui/src", "server", "website")
SOURCE_SUFFIXES = {".rs", ".py", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".vue", ".css", ".html", ".htm"}
CONFIG_SUFFIXES = {".json", ".yaml", ".yml", ".toml", ".ini", ".cfg"}
# 虚拟环境与缓存目录不是源码：`server/requirements.txt` 的安装说明就让人在 `server/.venv`
# 建 venv，若不排除，扫 `server` 作用域会把 1785 条 site-packages 的端口/超时当成新债
# （2026-11-09 实测：排除前 hits 2973 / new 1785）。
EXCLUDED_PARTS = {
    "tests", "test", "__tests__", "fixtures", "fixture", "mocks", "mock",
    "node_modules", "dist", "target", "locales",
    ".venv", "venv", "site-packages", "dist-packages",
    "__pycache__", ".pytest_cache", ".mypy_cache", ".tox",
}
TEST_FILE = re.compile(r"(?:^test_.*\.py$|_tests\.rs$|\.(?:test|spec)\.[^.]+$)", re.IGNORECASE)
URL_RE = re.compile(r"https?://[^\s<>\"'`\\)]+", re.IGNORECASE)
IP_RE = re.compile(r"(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?![\w.])")
DOMAIN_RE = re.compile(
    r"(?<![\w-])(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+"
    r"(?:com|org|net|io|dev|ai|cn|app|cloud|xyz|gg|services|local|internal)(?![\w-])"
    r"(?::\d{1,5})?(?:/[\w./?%&=+#~*-]*)?",
    re.IGNORECASE,
)
NUMBER_RE = re.compile(r"(?<![\w.#])(?:\d+(?:\.\d+)?)(?![\w.])")
CSS_NUMBER_RE = re.compile(r"(?<![\w.#])(?:\d+(?:\.\d+)?)(?:ms|s)(?![\w.])", re.IGNORECASE)
MAX_RE = re.compile(r"\b(?:Integer\.MAX_VALUE|Number\.MAX_SAFE_INTEGER)\b")
# Whole-token match: "Report" / "routerReport" / "import" must not read as "port".
# `server_port` / `bind_addr` / `ports: [8080]` still count (underscore and dash are
# not letters; the plural suffix is allowed explicitly).
PORT_CONTEXT = re.compile(
    r"(?<![a-z])ports?(?![a-z])|\blisten\b|\bbind\b|\bsocket\b|localhost|127\.0\.0\.1|addr",
    re.IGNORECASE,
)
# Legacy substring signal. A literal that only looked like a port because a longer
# word contains "port" (report / viewport / support) must not vanish from the report:
# dropping it would invalidate its baseline entry and lose real findings such as a
# 365-day clamp. It is re-classified as `magic`, never as `port`.
PORT_SUBSTRING_CONTEXT = re.compile(
    r"port|listen|bind|socket|localhost|127\.0\.0\.1|addr", re.IGNORECASE
)
MAGIC_CONTEXT = re.compile(
    r"timeout|duration|interval|delay|sleep|\bttl\b|keep_alive|cooldown|backoff|"
    r"retry|retries|attempt|capacity|quota|batch|page_size|chunk_size|buffer_size|pool_size|"
    r"rate_limit|throttle|debounce|concurrency|parallelism|max_items|max_sessions|max_messages|"
    r"max_depth|max_bytes|max_size|max_count|limit",
    re.IGNORECASE,
)
STRONG_MAGIC_CONTEXT = re.compile(
    r"timeout|duration|interval|delay|sleep|\bttl\b|keep_alive|cooldown|backoff|"
    r"retry|retries|attempt|capacity|quota|batch|page_size|chunk_size|buffer_size|pool_size|"
    r"rate_limit|throttle|debounce|concurrency|parallelism|max_items|max_sessions|max_messages|"
    r"max_depth|max_bytes|max_size|max_count|limit|size|threshold|"
    r"from_secs|from_millis|setTimeout|Start-Sleep|Milliseconds",
    re.IGNORECASE,
)
ARITHMETIC_SMALL = re.compile(
    r"\.(?:max|min)\(\s*[012]\s*\)|len\(\)\s*-\s*[012]\b|(?:[<>=!]=?|\+\+|--|\+=|-=)\s*[012]\b"
)
# Capacity pre-reservation headroom: `Vec::with_capacity(items.len() + 1)`.
# Deliberately narrow: only +1/+2 added inside a capacity/reserve call. A literal
# capacity such as `with_capacity(1024)` is still reported.
CAPACITY_CALL = re.compile(r"(?:with_capacity|reserve(?:_exact)?)\s*\(")
CAPACITY_ADDEND = re.compile(r"\+\s*$")
STATUS_CONTEXT = re.compile(r"status|http|response|statuscode", re.IGNORECASE)
CONSTANT_CONTEXT = re.compile(
    r"\bconst\s+[a-zA-Z_$][\w$]*|\bstatic\s+(?:readonly\s+)?[A-Z][A-Z0-9_]*|"
    r"\bfinal\s+[a-zA-Z_$][\w$]*|\b[A-Z][A-Z0-9_]{2,}\s*(?::[^=;]+)?=|"
    r"(?i:config|settings|defaults|constants|tokens)\s*(?::[^=]+)?=",
)
CSS_TOKEN = re.compile(r"^\s*--[\w-]+\s*:")
# 词法器只修一次不够：下一次改词法/后缀过滤/跳过目录同样能静默砍掉覆盖面，而命中数看起来正常。
# 因此把「本次实测的扫描覆盖」写成基线，覆盖率跌破 floor 即红。
COVERAGE_BASELINE = ROOT / "scripts" / "hardcoded-coverage-baseline.json"
COVERAGE_FLOOR = 0.99
LANGUAGE_BY_SUFFIX = {
    ".rs": "rust", ".ts": "js", ".tsx": "js", ".js": "js", ".mjs": "js", ".cjs": "js",
    ".css": "css", ".html": "html", ".htm": "html",
}
# Rust `'` is overloaded: char literal vs lifetime/label. Measured before the fix:
# treating every `'` as a string opener swallowed 19.4% of all Rust characters
# (2.7M chars across 274 of 665 Rust files), because `'static` runs until the next
# `'` -- which is typically hundreds of lines away in the same file.
RUST_CHAR_ESCAPE = re.compile(
    r"'\\(?:[nrt0\\'\"abfv]|x[0-9A-Fa-f]{2}|u\{[0-9A-Fa-f_]{1,6}\})'"
)
# `r"..."` / `r#"..."#` / `br#"..."#` / `cr##"..."##`: Rust raw strings may contain
# unescaped quotes and newlines. Reading the first inner `"` as the closer leaked the
# payload (JSON bodies, prompts) into `code`, so numbers inside them were reported as
# magic/port -- 180,696 characters of false scan surface. `(?<![A-Za-z0-9_])` keeps
# `r#ident` raw identifiers (which have no `"`) and identifiers ending in `r` out.
RUST_RAW_STRING_START = re.compile(r'(?<![A-Za-z0-9_])(?:b|c)?r(#{0,255})"')


def rust_char_literal_end(text: str, index: int) -> int:
    """Offset just past a Rust char literal starting at `index`, or -1 for a lifetime.

    `'x'` / `'\\n'` / `'\\''` / `'\\u{1F600}'` are literals; `'static`, `'_`, `'a`
    and label `'outer` are lifetime tokens that must never open a string. Decided by
    lookahead only -- never by "ignore `'`", which would unbalance real literals.
    """
    match = RUST_CHAR_ESCAPE.match(text, index)
    if match:
        return match.end()
    if (
        index + 2 < len(text)
        and text[index + 1] not in {"\\", "'", "\n"}
        and text[index + 2] == "'"
    ):
        return index + 3
    return -1


def rust_raw_string_end(text: str, index: int) -> int:
    """Offset just past a Rust raw string starting at `index`, or -1.

    The closing delimiter is `"` plus exactly as many `#` as the opener. An
    unterminated literal runs to EOF, mirroring compiler recovery: better to stop
    scanning a broken file than to treat its payload as code.
    """
    match = RUST_RAW_STRING_START.match(text, index)
    if not match:
        return -1
    closing = '"' + match.group(1)
    end = text.find(closing, match.end())
    if end < 0:
        return len(text)
    return end + len(closing)


def rust_raw_string_spans(text: str) -> list[tuple[int, int]]:
    """All raw-string spans in a Rust file, for scoping the dotted-identifier rule."""
    spans: list[tuple[int, int]] = []
    index = 0
    while True:
        match = RUST_RAW_STRING_START.search(text, index)
        if not match:
            break
        end = rust_raw_string_end(text, match.start())
        spans.append((match.start(), end))
        index = max(end, match.end())
    return spans


def coverage_of_code(code: str) -> int:
    """Non-whitespace characters the scan can still examine (the coverage unit).

    `code` is `lex()`'s number/port view: comments and literals are blanked. A `'`
    mis-read as a quote erases whole regions from it, so this metric drops exactly
    when the guard goes blind -- `visible` alone would not show the loss.
    """
    return sum(1 for char in code if not char.isspace())


def coverage_totals(coverage: dict[str, int]) -> dict[str, int]:
    rust = {name: value for name, value in coverage.items() if name.endswith(".rs")}
    return {
        "files": len(coverage),
        "chars": sum(coverage.values()),
        "rust_files": len(rust),
        "rust_chars": sum(rust.values()),
    }


def coverage_violations(coverage: dict[str, int], baseline: dict) -> list[str]:
    """Red when the measured scan surface shrinks below the recorded floor."""
    if not isinstance(baseline, dict) or "totals" not in baseline or "files" not in baseline:
        return ["覆盖率基线缺失或格式错误：无法证明扫描面没有被静默削减"]
    current = coverage_totals(coverage)
    previous = baseline["totals"]
    errors: list[str] = []
    labels = (
        ("字符总量", "chars"),
        ("Rust 字符量", "rust_chars"),
        ("文件数", "files"),
        ("Rust 文件数", "rust_files"),
    )
    for label, key in labels:
        allowed = previous[key] * COVERAGE_FLOOR
        if current[key] < allowed:
            errors.append(
                f"扫描覆盖率跌破 {COVERAGE_FLOOR:.0%}：{label} {current[key]} < {allowed:.0f}（基线 {previous[key]}）"
            )
    if errors:
        drops = []
        for name, value in baseline["files"].items():
            if name in coverage and coverage[name] < value:
                drops.append((value - coverage[name], name, value, coverage[name]))
        for loss, name, was, now in sorted(drops, reverse=True)[:10]:
            errors.append(f"覆盖率下降文件: {name} {was}→{now} (-{loss / was:.1%})")
    return errors


def multiline_span_violations(relative: str, text: str, spans: list[tuple[int, int]]) -> list[str]:
    """Flag string spans that crossed a newline after a mis-read quote.

    Independent of source edits, so it catches a swallowed block even in one file,
    long before the aggregate coverage floor notices. Legitimate multi-line spans are
    Rust normal strings (which may contain literal newlines), raw strings, JS template
    literals, and `\`-continued lines. Anything else crossing a newline is a misparse.
    """
    language = LANGUAGE_BY_SUFFIX.get(Path(relative).suffix.lower())
    if language != "rust":
        # 只在 Rust 上做逐 span 判红：这里「标记被认成引号」的形态可判定。TS 的同类误判
        # 来自正则字面量里的 `'`，与 QString 语义纠缠，交给聚合覆盖率与独立文档治理，
        # 不在此冒充红线。
        return []
    violations: list[str] = []
    for start, end in spans:
        body = text[start:end]
        if "\n" not in body:
            continue
        if rust_raw_string_end(text, start) == end:
            # 裸字符串（`r#"..."#`）本来就允许多行，且已由词法器整体识别。
            continue
        opener = text[start - 1] if start else ""
        if opener in {'"', "`"}:
            # Rust 普通字符串字面量可以跨行（换行原样保留）；JS 模板字符串同理。
            continue
        # Rust 的多行提示词还可以用行尾 `\` 续行。
        if all(
            position > 0 and text[position - 1] == "\\"
            for position in (start + offset for offset, char in enumerate(body) if char == "\n")
        ):
            continue
        line = text.count("\n", 0, start) + 1
        violations.append(f"字符串区间跨行（词法器把标记误认成引号）: {relative} 第 {line} 行附近，span {start}-{end}")
    return violations


def load_coverage_baseline() -> dict:
    if not COVERAGE_BASELINE.is_file():
        return {}
    try:
        return json.loads(COVERAGE_BASELINE.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError):
        return {}


def write_coverage_baseline(coverage: dict[str, int]) -> None:
    data = {
        "_policy": (
            "扫描覆盖基线：记录本次实测的每文件可扫描字符数。命中数正常不代表覆盖面正常，"
            "所以覆盖率跌破 floor 判红；扩容或降低 floor 必须单独论证，不得为了变绿而重写本文件。"
        ),
        "generated": date.today().isoformat(),
        "floor": COVERAGE_FLOOR,
        "totals": coverage_totals(coverage),
        "files": dict(sorted(coverage.items())),
    }
    COVERAGE_BASELINE.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    totals = data["totals"]
    print(
        f"COVERAGE_BASELINE_WRITTEN files={totals['files']} chars={totals['chars']} "
        f"rust_files={totals['rust_files']} rust_chars={totals['rust_chars']}"
    )



@dataclass(frozen=True)
class Hit:
    file: str
    line: int
    kind: str
    pattern: str

    @property
    def key(self) -> tuple[str, str]:
        return self.file, self.pattern

    @property
    def owner(self) -> str:
        return self.file.split("/", 1)[0]


def is_excluded(path: Path) -> bool:
    relative = path.relative_to(ROOT)
    parts = {part.lower() for part in relative.parts}
    if parts & EXCLUDED_PARTS or TEST_FILE.search(path.name) or path.name == "_verify.cjs":
        return True
    if path.suffix.lower() in CONFIG_SUFFIXES or ".config." in path.name.lower():
        return True
    if path.name in {"site-config.js", "constants.ts", "constants.js"} or path.stem.lower() in {"config", "settings", "defaults", "constants"}:
        return True
    return "config" in parts or "constants" in parts or "defaults" in parts


def source_files() -> list[Path]:
    files: list[Path] = []
    for scope in SCOPES:
        base = ROOT / scope
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if path.is_file() and path.suffix.lower() in SOURCE_SUFFIXES and not is_excluded(path):
                files.append(path)
    return sorted(set(files))


def constant_context(lines: list[str], line: int) -> bool:
    current = lines[line - 1] if 0 < line <= len(lines) else ""
    if CSS_TOKEN.search(current):
        return True
    window = "\n".join(lines[max(0, line - 3):line])
    return bool(CONSTANT_CONTEXT.search(window))


def clean_url(value: str) -> str:
    return value.rstrip(".,;:!?")


def is_xml_namespace_identifier(text: str, offset: int, value: str) -> bool:
    if value != "http://www.w3.org/2000/svg":
        return False
    prefix = text[max(0, offset - 256):offset]
    return bool(re.search(r"\bxmlns(?::[A-Za-z_][\w.-]*)?\s*=\s*['\"]$", prefix))


def scan_text(
    text: str,
    relative: str,
    lines: list[str],
    line_for_offset,
    domain_spans: list[tuple[int, int]] | None,
    magic_text: str,
    magic_lines: list[str],
    magic_line_for_offset,
    raw_spans: list[tuple[int, int]] | None = None,
) -> list[Hit]:
    hits: list[Hit] = []

    def add(kind: str, pattern: str, offset: int, line: int, magic: bool = False) -> None:
        source_lines = magic_lines if magic else lines
        if constant_context(source_lines, line):
            return
        value = clean_url(pattern) if kind == "url" else pattern
        if kind == "url" and is_xml_namespace_identifier(text, offset, value):
            return
        hits.append(Hit(relative, line, kind, value))

    covered: list[tuple[int, int]] = []
    for match in URL_RE.finditer(text):
        covered.append(match.span())
        add("url", match.group(), match.start(), line_for_offset(match.start()))
    for match in IP_RE.finditer(text):
        if all(int(part) <= 255 for part in match.group().split(".")):
            covered.append(match.span())
            add("ip", match.group(), match.start(), line_for_offset(match.start()))
    domain_regions = [(0, text)] if domain_spans is None else [(start, text[start:end]) for start, end in domain_spans]
    for region_start, domain_text in domain_regions:
        for match in DOMAIN_RE.finditer(domain_text):
            offset = region_start + match.start()
            if any(start <= offset < end for start, end in covered):
                continue
            # 裸字符串里常嵌外部语言（C#/PowerShell/i18n key）：`System.IO.File`
            # 这类点号标识符链不是网络域名。只在裸字符串区间内、且匹配后面紧跟
            # `.标识符` 时跳过，普通字符串里的真实域名照旧命中。
            if raw_spans and any(start <= offset < end for start, end in raw_spans):
                tail = text[offset + len(match.group()):offset + len(match.group()) + 2]
                if len(tail) == 2 and tail[0] == "." and (tail[1].isalnum() or tail[1] == "_"):
                    continue
            add("domain", match.group(), offset, line_for_offset(offset))

    masked_magic = list(magic_text)
    for start, end in covered:
        for index in range(start, min(end, len(masked_magic))):
            if masked_magic[index] != "\n":
                masked_magic[index] = " "
    magic_text = "".join(masked_magic)
    for match in MAX_RE.finditer(magic_text):
        add("magic", match.group(), match.start(), magic_line_for_offset(match.start()), True)
    number_re = CSS_NUMBER_RE if domain_spans is None else NUMBER_RE
    for match in number_re.finditer(magic_text):
        pattern = match.group()
        bare = re.match(r"\d+(?:\.\d+)?", pattern)
        if not bare:
            continue
        value = float(bare.group())
        offset = match.start()
        line = magic_line_for_offset(offset)
        current_line = magic_lines[line - 1] if 0 < line <= len(magic_lines) else ""
        if value in {0.0, 1.0, 2.0} and (
            ARITHMETIC_SMALL.search(current_line) or not STRONG_MAGIC_CONTEXT.search(current_line)
        ):
            continue
        context = "\n".join(magic_lines[max(0, line - 3):line])
        if STATUS_CONTEXT.search(context) and 100 <= value <= 599:
            continue
        if value in {1.0, 2.0} and CAPACITY_ADDEND.search(magic_text[max(0, offset - 4):offset]) and CAPACITY_CALL.search(context):
            continue
        if PORT_CONTEXT.search(context) and 1 <= value <= 65535:
            add("port", pattern, offset, line, True)
        elif (
            pattern != bare.group()
            or MAGIC_CONTEXT.search(context)
            or (1 <= value <= 65535 and PORT_SUBSTRING_CONTEXT.search(context))
        ):
            # Units are already restricted to ms/s/px; raw numbers need precise semantics.
            add("magic", pattern, offset, line, True)
    return hits


def line_mapper(text: str):
    newlines = [index for index, char in enumerate(text) if char == "\n"]
    return lambda offset: bisect.bisect_right(newlines, offset) + 1


def lex(text: str, language: str) -> tuple[str, str, list[tuple[int, int]]]:
    """Blank comments; blank strings only in code. Preserve offsets and newlines."""
    visible = list(text)
    code = list(text)
    strings: list[tuple[int, int]] = []
    slash_comments = language in {"rust", "js"}
    html_comments = language == "html"
    state = "normal"
    quote = ""
    escaped = False
    start = 0
    index = 0
    while index < len(text):
        char = text[index]
        pair = text[index:index + 2]
        if state == "line_comment":
            if char == "\n":
                state = "normal"
            else:
                visible[index] = code[index] = " "
        elif state == "block_comment":
            if pair == "*/":
                visible[index] = code[index] = " "
                visible[index + 1] = code[index + 1] = " "
                index += 1
                state = "normal"
            elif char != "\n":
                visible[index] = code[index] = " "
        elif state == "html_comment":
            if text.startswith("-->", index):
                for pos in range(index, index + 3):
                    visible[pos] = code[pos] = " "
                index += 2
                state = "normal"
            elif char != "\n":
                visible[index] = code[index] = " "
        elif state == "string":
            code[index] = "\n" if char == "\n" else " "
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                strings.append((start, index))
                state = "normal"
        else:
            if html_comments and text.startswith("<!--", index):
                for pos in range(index, index + 4):
                    visible[pos] = code[pos] = " "
                index += 3
                state = "html_comment"
            elif slash_comments and pair == "//":
                visible[index] = code[index] = " "
                visible[index + 1] = code[index + 1] = " "
                index += 1
                state = "line_comment"
            elif pair == "/*":
                visible[index] = code[index] = " "
                visible[index + 1] = code[index + 1] = " "
                index += 1
                state = "block_comment"
            elif language == "rust" and char in {"r", "b", "c"}:
                # Must precede the plain `"` opener: `r#"..."#` starts with `r`.
                end = rust_raw_string_end(text, index)
                if end > 0:
                    # Raw string: the whole token is a literal. Blank it from `code`
                    # (so payload numbers are not reported), keep `visible` intact for
                    # URL/IP matching, and record the span for domain/span checks.
                    for pos in range(index, end):
                        if text[pos] != "\n":
                            code[pos] = " "
                    strings.append((index, end))
                    index = end - 1
            elif language == "rust" and char == "'":
                end = rust_char_literal_end(text, index)
                if end > 0:
                    # A real char literal: invisible to the number/port scan, but keep
                    # `visible` intact (URL matching reads it) and record the span.
                    for pos in range(index, end):
                        code[pos] = " "
                    strings.append((index + 1, end - 1))
                    index = end - 1
                # end < 0: lifetime or loop label -- leave it as ordinary code.
            elif (
                (language == "rust" and char == '"')
                or (language == "js" and char in {'"', "'", "`"})
                or (language in {"html", "css"} and char in {'"', "'"})
            ):
                quote = char
                start = index + 1
                code[index] = " "
                state = "string"
        index += 1
    return "".join(visible), "".join(code), strings


def mask_rust_tests(visible: str, code: str, strings: list[tuple[int, int]]) -> tuple[str, str, list[tuple[int, int]]]:
    visible_chars = list(visible)
    code_chars = list(code)
    attribute = re.compile(r"(?m)^[ \t]*#\[(?:tokio::)?test\]")
    for match in attribute.finditer(visible):
        opening = visible.find("{", match.end())
        if opening < 0:
            continue
        depth = 0
        end = len(code)
        for index in range(opening, len(visible)):
            if visible[index] == "{":
                depth += 1
            elif visible[index] == "}":
                depth -= 1
                if depth == 0:
                    end = index + 1
                    break
        for index in range(match.start(), end):
            if visible_chars[index] != "\n":
                visible_chars[index] = " "
            if code_chars[index] != "\n":
                code_chars[index] = " "
        strings = [span for span in strings if span[1] <= match.start() or span[0] >= end]
    return "".join(visible_chars), "".join(code_chars), strings


def rust_fixture_spans(visible: str) -> list[tuple[int, int]]:
    """Character spans of `#[cfg(test)]` items, usually a `mod tests { ... }` block.

    Their contents are reported as kind `test-fixture` so sample data in unit tests
    never inflates the product hardcoded-value count.
    """
    spans: list[tuple[int, int]] = []
    # `#[cfg(test)]` is the common form, but `#[cfg(all(test, not(windows)))]`
    # (platform-gated unit tests) is test code too and must not count as product.
    attribute = re.compile(r"(?m)^[ \t]*#\[cfg\(([^]]*)\)\]")
    for match in attribute.finditer(visible):
        if not re.search(r"(?<![\w-])test(?![\w-])", match.group(1)):
            continue
        opening = visible.find("{", match.end())
        semicolon = visible.find(";", match.end())
        if opening < 0 or 0 <= semicolon < opening:
            spans.append((match.start(), semicolon + 1 if semicolon >= 0 else match.end()))
            continue
        depth = 0
        end = len(visible)
        for index in range(opening, len(visible)):
            if visible[index] == "{":
                depth += 1
            elif visible[index] == "}":
                depth -= 1
                if depth == 0:
                    end = index + 1
                    break
        spans.append((match.start(), end))
    return spans


def scan_generic(
    path: Path,
    relative: str,
    text: str,
    language: str,
    prelexed: tuple[str, str, list[tuple[int, int]]] | None = None,
    raw_spans: list[tuple[int, int]] | None = None,
) -> list[Hit]:
    visible, code, strings = prelexed if prelexed is not None else lex(text, language)
    fixtures: list[tuple[int, int]] = []
    if language == "rust":
        fixtures = rust_fixture_spans(visible)
        visible, code, strings = mask_rust_tests(visible, code, strings)
    lines = text.splitlines()
    line_for_offset = line_mapper(text)
    hits = scan_text(
        visible,
        relative,
        lines,
        line_for_offset,
        strings if language in {"rust", "js"} else None,
        visible if language in {"html", "css"} else code,
        lines,
        line_for_offset,
        raw_spans,
    )
    if fixtures:
        ranges = [(line_for_offset(start), line_for_offset(end - 1)) for start, end in fixtures]
        hits = [
            Hit(hit.file, hit.line, "test-fixture" if any(start <= hit.line <= end for start, end in ranges) else hit.kind, hit.pattern)
            for hit in hits
        ]
    return hits


def python_constant_nodes(tree: ast.AST) -> set[int]:
    allowed: set[int] = set()

    def config_target(target: ast.AST) -> bool:
        if isinstance(target, ast.Name):
            return target.id.isupper() or bool(re.search(r"config|settings|defaults|constants", target.id, re.IGNORECASE))
        if isinstance(target, ast.Attribute):
            return target.attr.isupper() or bool(re.search(r"config|settings|defaults|constants", target.attr, re.IGNORECASE))
        return False

    for node in ast.walk(tree):
        if isinstance(node, ast.Assign) and any(config_target(target) for target in node.targets):
            allowed.update(id(child) for child in ast.walk(node.value))
        elif isinstance(node, ast.AnnAssign) and config_target(node.target) and node.value is not None:
            allowed.update(id(child) for child in ast.walk(node.value))
    return allowed


def python_semantic_exemptions(tree: ast.AST, lines: list[str]) -> set[int]:
    """Values with non-configuration semantics that regex context cannot infer."""
    allowed: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and node.args:
            function = node.func
            if (
                isinstance(function, ast.Name) and function.id == "ApiError"
                or isinstance(function, ast.Attribute) and function.attr == "ApiError"
            ):
                status = node.args[0]
                if (
                    isinstance(status, ast.Constant)
                    and type(status.value) is int
                    and 100 <= status.value <= 599
                ):
                    allowed.add(id(status))
        elif isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Div, ast.FloorDiv)):
            divisor = node.right
            context = "\n".join(lines[max(0, node.lineno - 3):node.lineno])
            if (
                isinstance(divisor, ast.Constant)
                and divisor.value == 1000
                and re.search(r"timeout|\bttl\b|_ms\b|millis|millisecond|seconds", context, re.IGNORECASE)
            ):
                allowed.add(id(divisor))
        elif isinstance(node, ast.Subscript) and isinstance(node.slice, ast.Constant):
            if node.slice.value == 0:
                allowed.add(id(node.slice))
    return allowed


def scan_python(path: Path, relative: str, text: str) -> list[Hit]:
    tree = ast.parse(text, filename=str(path))
    lines = text.splitlines()
    allowed = python_constant_nodes(tree) | python_semantic_exemptions(tree, lines)
    docstrings: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant) and isinstance(node.value.value, str):
            docstrings.add(id(node.value))
    test_nodes: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name.startswith("test_"):
            test_nodes.update(id(child) for child in ast.walk(node))
    hits: list[Hit] = []
    for node in ast.walk(tree):
        if not isinstance(node, ast.Constant) or id(node) in allowed or id(node) in docstrings or id(node) in test_nodes:
            continue
        line = getattr(node, "lineno", 1)
        if isinstance(node.value, str):
            value = node.value
            covered: list[tuple[int, int]] = []
            for match in URL_RE.finditer(value):
                covered.append(match.span())
                url = clean_url(match.group())
                if not is_xml_namespace_identifier(value, match.start(), url):
                    hits.append(Hit(relative, line, "url", url))
            for match in IP_RE.finditer(value):
                if all(int(part) <= 255 for part in match.group().split(".")):
                    covered.append(match.span())
                    hits.append(Hit(relative, line, "ip", match.group()))
            for match in DOMAIN_RE.finditer(value):
                if not any(start <= match.start() < end for start, end in covered):
                    hits.append(Hit(relative, line, "domain", match.group()))
        elif isinstance(node.value, (int, float)) and not isinstance(node.value, bool):
            current_line = lines[line - 1] if 0 < line <= len(lines) else ""
            value = float(node.value)
            if value in {0.0, 1.0, 2.0} and (
                ARITHMETIC_SMALL.search(current_line) or not STRONG_MAGIC_CONTEXT.search(current_line)
            ):
                continue
            context = "\n".join(lines[max(0, line - 3):line])
            if STATUS_CONTEXT.search(context) and 100 <= value <= 599:
                continue
            if PORT_CONTEXT.search(context) and 1 <= value <= 65535:
                kind = "port"
            elif MAGIC_CONTEXT.search(context) or (
                1 <= value <= 65535 and PORT_SUBSTRING_CONTEXT.search(context)
            ):
                kind = "magic"
            else:
                continue
            hits.append(Hit(relative, line, kind, str(node.value)))
    return hits


def scan_vue(path: Path, relative: str, text: str) -> list[Hit]:
    blocks: list[tuple[int, int, str]] = []
    for match in re.finditer(r"<script\b[^>]*>(.*?)</script>", text, re.DOTALL | re.IGNORECASE):
        blocks.append((match.start(1), match.end(1), "js"))
    for match in re.finditer(r"<style\b[^>]*>(.*?)</style>", text, re.DOTALL | re.IGNORECASE):
        blocks.append((match.start(1), match.end(1), "css"))
    masked = list(text)
    for start, end, _ in blocks:
        for index in range(start, end):
            if masked[index] != "\n":
                masked[index] = " "
    blocks.append((0, len(text), "html"))
    hits: list[Hit] = []
    for start, end, language in blocks:
        segment = "".join(masked[start:end]) if language == "html" else text[start:end]
        # scan_generic 只看到片段，行号是片段内的相对行号，必须加回片段起点所在行。
        # 片段从 `<script>`/`<style>` 的闭合 `>` 之后开始，首个字符通常正是行尾换行，
        # 所以片段第 1 行就是标签所在那一行 —— 用「start 之前」的换行数 +1，
        # 不能用 bisect_right（它会把 start 位置上的那个换行算进去，整体偏一行）。
        base_line = text.count("\n", 0, start) + 1
        for hit in scan_generic(path, relative, segment, language):
            hits.append(Hit(hit.file, hit.line + base_line - 1, hit.kind, hit.pattern))
    return hits


def scan_file(path: Path) -> tuple[list[Hit], list[str], int]:
    relative = path.relative_to(ROOT).as_posix()
    text = path.read_text(encoding="utf-8-sig", errors="replace")
    suffix = path.suffix.lower()
    try:
        if suffix == ".py":
            return scan_python(path, relative, text), [], coverage_of_code(text)
        if suffix == ".vue":
            return scan_vue(path, relative, text), [], coverage_of_code(text)
        language = LANGUAGE_BY_SUFFIX[suffix]
        prelexed = lex(text, language)
        problems = multiline_span_violations(relative, text, prelexed[2])
        raw_spans = rust_raw_string_spans(text) if language == "rust" else None
        return scan_generic(path, relative, text, language, prelexed, raw_spans), problems, coverage_of_code(prelexed[1])
    except (SyntaxError, ValueError) as exc:
        return [], [f"无法扫描 {relative}: {exc}"], coverage_of_code(text)


def load_baseline(path: Path) -> tuple[dict[tuple[str, str], dict[str, str]], dict, list[str]]:
    if not path.is_file():
        return {}, {"baseline_cap": 0}, []
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        return {}, {"baseline_cap": 0}, [f"基线不是合法 JSON: {exc}"]
    if not isinstance(data, dict) or not isinstance(data.get("_policy"), str) or not isinstance(data.get("entries"), list):
        return {}, {"baseline_cap": 0}, ["基线必须为含 _policy 与 entries 数组的对象"]
    cap = data.get("baseline_cap")
    errors: list[str] = []
    if type(cap) is not int or cap < 0:
        errors.append("baseline_cap 必须是非负整数")
        cap = 0
    meta = {
        "baseline_cap": cap,
        "raised_by": data.get("raised_by"),
        "raised_reason": data.get("raised_reason"),
        "change_log": data.get("change_log", []),
    }
    entries: dict[tuple[str, str], dict[str, str]] = {}
    required = {"file", "line_pattern", "reason", "owner", "since", "expires", "renew_count"}
    optional = {"renewed_reason"}
    for index, entry in enumerate(data["entries"]):
        if not isinstance(entry, dict) or not required.issubset(entry) or set(entry) - required - optional:
            errors.append(f"基线条目 #{index + 1} 必须含 file/line_pattern/reason/owner/since/expires/renew_count，可选 renewed_reason")
            continue
        string_fields = required - {"renew_count"}
        if not all(isinstance(entry.get(key), str) and entry[key].strip() for key in string_fields):
            errors.append(f"基线条目 #{index + 1} 的文本字段必须非空")
            continue
        key = (entry["file"], entry["line_pattern"])
        if key in entries:
            errors.append(f"基线重复条目: {key[0]} / {key[1]}")
        try:
            date.fromisoformat(entry["since"])
            expires = date.fromisoformat(entry["expires"])
        except ValueError:
            errors.append(f"基线日期必须为 YYYY-MM-DD: {key[0]}")
            continue
        renew_count = entry["renew_count"]
        if type(renew_count) is not int or renew_count < 0:
            errors.append(f"renew_count 必须是非负整数: {key[0]}")
            continue
        if renew_count > 1:
            errors.append(f"同一文件同一字面量最多续期一次，renew_count>1: {key[0]} / {key[1]}")
        renewed_reason = entry.get("renewed_reason")
        if renew_count == 1 and (not isinstance(renewed_reason, str) or not renewed_reason.strip()):
            errors.append(f"续期必须填写 renewed_reason: {key[0]} / {key[1]}")
        if renew_count == 0 and renewed_reason is not None:
            errors.append(f"未续期条目不得携带 renewed_reason: {key[0]} / {key[1]}")
        if expires < date.today():
            errors.append(f"到期未处理: {key[0]} / {key[1]} / expires={entry['expires']}")
        entries[key] = entry

    changes = meta["change_log"]
    if not isinstance(changes, list):
        errors.append("change_log 必须是数组")
        changes = []
        meta["change_log"] = changes
    change_required = {
        "action", "file", "line_pattern", "reason", "source_check",
        "evidence", "reviewer", "date",
    }
    seen_changes: set[tuple[str, str, str, str]] = set()
    for index, record in enumerate(changes):
        if not isinstance(record, dict) or set(record) != change_required:
            errors.append(f"change_log #{index + 1} 字段必须且只能为 {sorted(change_required)}")
            continue
        if not all(isinstance(record.get(key), str) and record[key].strip() for key in change_required):
            errors.append(f"change_log #{index + 1} 所有字段必须是非空字符串")
            continue
        if record["action"] not in {"add", "prune", "update", "renew"}:
            errors.append(f"change_log #{index + 1} action 无效: {record['action']}")
        if "初始全量基线" in record["reason"] or record["reason"].strip() == "现存":
            errors.append(f"change_log #{index + 1} 理由不含语义审查: {record['reason']}")
        source_path = record["source_check"].split(":", 1)[0]
        if not (ROOT / source_path).is_file():
            errors.append(f"change_log #{index + 1} source_check 文件不存在: {source_path}")
        evidence_path = record["evidence"].split("#", 1)[0]
        if not evidence_path.startswith("docs/") or not (ROOT / evidence_path).is_file():
            errors.append(f"change_log #{index + 1} evidence 必须是存在的 docs 文件: {evidence_path}")
        try:
            date.fromisoformat(record["date"])
        except ValueError:
            errors.append(f"change_log #{index + 1} date 必须为 YYYY-MM-DD")
        identity = (record["action"], record["file"], record["line_pattern"], record["date"])
        if identity in seen_changes:
            errors.append(f"change_log 重复记录: {identity}")
        seen_changes.add(identity)
    return entries, meta, errors


def head_baseline() -> tuple[int, dict[tuple[str, str], dict], list[dict]] | None:
    if not (ROOT / ".git").exists():
        return None
    process = subprocess.run(
        ["git", "show", "HEAD:scripts/hardcoded-baseline.json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if process.returncode != 0:
        return None
    try:
        data = json.loads(process.stdout)
        entries = {(entry["file"], entry["line_pattern"]): entry for entry in data["entries"]}
        return data.get("baseline_cap", len(entries)), entries, data.get("change_log", [])
    except (KeyError, TypeError, json.JSONDecodeError):
        return None


def write_baseline(entries: dict[tuple[str, str], dict[str, str]], cap: int) -> None:
    existing = {}
    if BASELINE.is_file():
        existing = json.loads(BASELINE.read_text(encoding="utf-8-sig"))
    data = {
        **existing,
        "_policy": "每个 add/prune/update/renew 必须有 change_log 审计；条目数不得超过 baseline_cap。到期未处理或 renew_count>1 判红。",
        "baseline_cap": cap,
        "entries": [entries[key] for key in sorted(entries)],
    }
    BASELINE.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def bootstrap(hits: list[Hit]) -> None:
    entries: dict[tuple[str, str], dict[str, str]] = {}
    for hit in hits:
        entries.setdefault(hit.key, {
            "file": hit.file,
            "line_pattern": hit.pattern,
            "reason": f"现存 {hit.kind} 字面量；初始全量基线，后续迁移到常量或配置。",
            "owner": hit.owner,
            "since": "2026-11-04",
            "expires": "2026-12-04",
            "renew_count": 0,
        })
    write_baseline(entries, len(entries))
    print(f"BOOTSTRAP entries={len(entries)}")


def audit_baseline_changes(
    current: dict[tuple[str, str], dict],
    previous: dict[tuple[str, str], dict],
    changes: list[dict],
    previous_changes: list[dict],
) -> list[str]:
    expected: set[tuple[str, str, str]] = set()
    for key in sorted(set(current) - set(previous)):
        expected.add(("add", *key))
    for key in sorted(set(previous) - set(current)):
        expected.add(("prune", *key))
    for key in sorted(set(current) & set(previous)):
        if current[key] != previous[key]:
            expected.add(("update", *key))

    errors: list[str] = []
    for historical in previous_changes:
        if historical not in changes:
            errors.append(
                "历史 change_log 被删除或篡改: "
                f"{historical.get('action')} {historical.get('file')} / {historical.get('line_pattern')}"
            )
    covered: set[tuple[str, str, str]] = set()
    for record in changes:
        if record in previous_changes:
            continue
        action = record["action"]
        normalized = "update" if action == "renew" else action
        key = (normalized, record["file"], record["line_pattern"])
        if key not in expected:
            errors.append(f"change_log 与实际基线 diff 不匹配: {key}")
            continue
        if key in covered:
            errors.append(f"change_log 同一 diff 被重复登记: {key}")
            continue
        covered.add(key)
    for key in sorted(expected - covered):
        errors.append(f"基线变更缺少 change_log 审计: {key}")
    return errors


def self_test() -> int:
    cases = {
        "api_conflict": ('raise ApiError(409, "QUOTA_EXCEEDED", "配额不足")', []),
        "api_validation": ('raise ApiError(422, "QUOTA_USAGE_INVALID", "用量无效")', []),
        "ordinary_index": ('period = entitlements[0]["quota_period"]', []),
        "seconds_conversion": ("seconds = self.busy_timeout_ms / 1000", []),
        "floor_seconds_conversion": ("expires_in = TTL_MS // 1000; interval = 5", ["magic:5"]),
        "real_timeout_remains_red": ("timeout = 15", ["magic:15"]),
        "non_unit_divisor_remains_red": ("token_limit = budget / 1000", ["magic:1000"]),
        "report_substring_is_magic_not_port": ("usage_report = 365", ["magic:365"]),
        "real_port_stays_port": ("server_port = 18790", ["port:18790"]),
        "plural_ports_stays_port": ("ports = [8080]", ["port:8080"]),
    }
    failed = []
    for name, (source, expected) in cases.items():
        hits = scan_python(Path("sample.py"), "server/app/multitenant/sample.py", source)
        observed = sorted(f"{hit.kind}:{hit.pattern}" for hit in hits)
        print(f"SELFTEST {name} observed={observed} expected={expected}")
        if observed != expected:
            failed.append(name)

    generic_cases = {
        "capacity_headroom_exempt": ("let mut out = Vec::with_capacity(xs.len() + 1);", []),
        "literal_capacity_remains_red": ("let mut buf = Vec::with_capacity(1024);", ["magic:1024"]),
        "capacity_addend_is_narrow": ("let mut buf = Vec::with_capacity(n + 3);", ["magic:3"]),
        "test_fixture_is_separate_kind": (
            '#[cfg(test)]\nmod tests {\n    fn f() {\n'
            '        let endpoint = "https://example.com/api";\n    }\n}\n',
            ["test-fixture:https://example.com/api"],
        ),
        # The scanner must not blind itself. Before the lexer fix, `'static` opened a
        # string that ran to the next `'`; with an odd number of lifetime tokens the
        # rest of the file was skipped silently. A green result from an empty net is
        # worse than a few missing hits, so this case exists to fail when that returns.
        "lifetime_does_not_swallow_the_rest": (
            "fn f<'a>(xs: &'a [u8]) -> &'static str {\n"
            "    let timeout = 15;\n"
            "    \"ok\"\n"
            "}\n",
            ["magic:15"],
        ),
        "lifetime_in_signature_then_body_is_scanned": (
            "impl<'a> Parser<'a> {\n"
            "    fn parse(mut self) -> Result<&'static str, Error> {\n"
            "        let max_retries = 9;\n"
            "        Ok(\"x\")\n"
            "    }\n"
            "}\n",
            ["magic:9"],
        ),
        # The same lookahead must not blank real literals either: a char literal is
        # still a literal (its digit is not a magic number), and `'\''` / `'\n'` must
        # not leave the lexer in a half-open string. `ttl` is deliberately a strong
        # magic context: "just stop treating `'` as a quote" would report magic:5 here.
        "char_literal_digit_is_not_magic": ("let ttl = '5';", []),
        "escaped_quote_literal_closes_cleanly": (
            "let quote = '\\'';\nlet timeout = 15;\n",
            ["magic:15"],
        ),
        "string_after_lifetime_is_still_string": (
            'fn f<\'a>(x: &\'a str) -> &\'static str { let s = "port 8080"; s }',
            [],
        ),
        # A loop label is a lifetime-shaped token too: `break 'outer` must not eat the
        # block, and the literal that follows must still be found.
        "loop_label_does_not_swallow": (
            "'outer: loop { if true { break 'outer; } }\nlet retries = 7;\n",
            ["magic:7"],
        ),
        # Raw strings: the payload is a literal, not code. Numbers inside must not be
        # reported, and the code after the closing delimiter must still be scanned --
        # that second half is what catches a lexer that swallows the rest of the file.
        "raw_string_payload_is_not_code": (
            'let body = r#"{"quota": 18790, "ttl": 3600}"#;\nlet retries = 7;\n',
            ["magic:7"],
        ),
        "raw_string_hash_count_is_respected": (
            'let body = r##"a "# b"##;\nlet limit = 42;\n',
            ["magic:42"],
        ),
        "byte_raw_string_is_recognised": (
            'let body = br#"{"quota": 9999}"#;\nlet limit = 42;\n',
            ["magic:42"],
        ),
        # Dotted identifiers in embedded payloads (C# `System.IO.File`) are not network
        # domains; a genuine domain inside a raw string is still reported.
        "raw_string_namespace_is_not_domain": (
            'let cs = r#"System.IO.File.WriteAllText(p, s);"#;\n',
            [],
        ),
        "raw_string_real_domain_is_kept": (
            'let url = r#"https://api.example.com/v1"#;\n',
            ["url:https://api.example.com/v1"],
        ),
        "svg_namespace_identifier_is_not_network_url": (
            '<svg xmlns="http://www.w3.org/2000/svg"><path/></svg>',
            [],
        ),
        "namespace_shaped_image_source_remains_red": (
            '<img src="http://www.w3.org/2000/svg">',
            ["url:http://www.w3.org/2000/svg"],
        ),
        "nonstandard_namespace_remains_red": (
            '<svg xmlns="https://example.com/svg">',
            ["url:https://example.com/svg"],
        ),
    }
    for name, (source, expected) in generic_cases.items():
        hits = scan_generic(
            Path("sample.rs"),
            "core/src/sample.rs",
            source,
            "rust",
            None,
            rust_raw_string_spans(source),
        )
        observed = sorted(f"{hit.kind}:{hit.pattern}" for hit in hits)
        print(f"SELFTEST {name} observed={observed} expected={expected}")
        if observed != expected:
            failed.append(name)

    # 覆盖率护栏自己不能是空网：同一个 `'static` 样例，旧规则（每个 `'` 都开字符串）
    # 必须同时触发「跨行 span」与「覆盖量下降」两条告警，新词法必须一路安静。
    lifetime_sample = (
        "fn f<'a>(xs: &'a [u8]) -> &'static str {\n"
        "    let timeout = 15;\n"
        "    \"ok\"\n"
        "}\n"
    )

    def legacy_lifetime_spans(text: str) -> list[tuple[int, int]]:
        spans: list[tuple[int, int]] = []
        start = -1
        for index, char in enumerate(text):
            if char != "'":
                continue
            if start < 0:
                start = index + 1
            else:
                spans.append((start, index))
                start = -1
        if start >= 0:
            # 奇数次引号：旧规则会一路吞到文件尾，这正是「之后的大段代码被静默跳过」。
            spans.append((start, len(text)))
        return spans

    legacy_spans = legacy_lifetime_spans(lifetime_sample)
    legacy_code = list(lifetime_sample)
    for start, end in legacy_spans:
        for position in range(start, end):
            legacy_code[position] = " "
    multiline_raw = 'let body = r#"line one\nline two 8080\n"#;\nlet retries = 7;\n'
    misread_quote = "let r = 'abc\ndef';"
    coverage_checks = {
        "lifetime_span_stays_on_one_line": multiline_span_violations(
            "core/src/sample.rs", lifetime_sample, lex(lifetime_sample, "rust")[2]
        ) == [],
        # A multi-line raw string is legal and must stay quiet; a span opened by a
        # mis-read `'` that crosses a line is the lifetime bug and must stay red.
        "multiline_raw_string_is_not_flagged": multiline_span_violations(
            "core/src/sample.rs", multiline_raw, lex(multiline_raw, "rust")[2]
        ) == [],
        "lifetime_opened_span_crossing_lines_is_red": any(
            "sample.rs" in item
            for item in multiline_span_violations("core/src/sample.rs", misread_quote, [(9, 16)])
        ),
        "buggy_lifetime_lexer_trips_span_guard": any(
            "sample.rs" in item for item in multiline_span_violations(
                "core/src/sample.rs", lifetime_sample, legacy_spans
            )
        ),
        "buggy_lifetime_lexer_loses_measured_coverage": coverage_of_code(
            "".join(legacy_code)
        ) < coverage_of_code(lex(lifetime_sample, "rust")[1]),
        "coverage_drop_is_red": any(
            "core/src/a.rs" in item
            for item in coverage_violations(
                {"core/src/a.rs": 400, "webui/src/b.ts": 400},
                {
                    "totals": {"files": 2, "chars": 1000, "rust_files": 1, "rust_chars": 600},
                    "files": {"core/src/a.rs": 600, "webui/src/b.ts": 400},
                },
            )
        ),
        "coverage_within_floor_is_ok": coverage_violations(
            {"core/src/a.rs": 597, "webui/src/b.ts": 400},
            {
                "totals": {"files": 2, "chars": 1000, "rust_files": 1, "rust_chars": 600},
                "files": {"core/src/a.rs": 600, "webui/src/b.ts": 400},
            },
        ) == [],
        "coverage_missing_baseline_is_red": bool(coverage_violations({"core/src/a.rs": 600}, {})),
    }
    for name, ok in coverage_checks.items():
        print(f"SELFTEST {name}={'PASS' if ok else 'FAIL'}")
        if not ok:
            failed.append(name)

    added = {("a.py", "15"): {"value": 1}}
    add_record = {"action": "add", "file": "a.py", "line_pattern": "15"}
    prune_record = {"action": "prune", "file": "a.py", "line_pattern": "15"}
    update_record = {"action": "update", "file": "a.py", "line_pattern": "15"}
    baseline_checks = {
        "valid_add_has_change_log": audit_baseline_changes(added, {}, [add_record], []) == [],
        "add_without_change_log_is_red": bool(audit_baseline_changes(added, {}, [], [])),
        "prune_without_change_log_is_red": bool(audit_baseline_changes({}, added, [], [])),
        "valid_prune_has_change_log": audit_baseline_changes({}, added, [prune_record], []) == [],
        "extra_change_log_is_red": bool(audit_baseline_changes(added, {}, [add_record, prune_record], [])),
        "valid_update_has_change_log": audit_baseline_changes(
            added, {("a.py", "15"): {"value": 0}}, [update_record], []
        ) == [],
        "history_is_preserved": audit_baseline_changes({}, {}, [add_record], [add_record]) == [],
        "deleted_history_is_red": bool(audit_baseline_changes({}, {}, [], [add_record])),
    }
    for name, ok in baseline_checks.items():
        print(f"SELFTEST {name}={'PASS' if ok else 'FAIL'}")
        if not ok:
            failed.append(name)
    if failed:
        print(f"[SELFTEST FAIL] {failed}")
        return 1
    print("[SELFTEST OK] semantic exemptions preserve real hardcoded detection")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--bootstrap-baseline", action="store_true", help="only when the baseline is absent")
    parser.add_argument("--prune-stale", action="store_true", help="only remove entries no longer matching real hits")
    parser.add_argument(
        "--write-coverage-baseline",
        action="store_true",
        help="记录本次实测的扫描覆盖面；只在覆盖面刻意变化并单独论证后使用",
    )
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.bootstrap_baseline and BASELINE.exists():
        print("[FAIL] 基线已存在；只允许减少，禁止再次 bootstrap")
        print("SCANNED=0")
        return 2

    files = source_files()
    scanned = len(files)
    print(f"SCANNED={scanned}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：参与硬编码扫描的源文件为 0", file=sys.stderr)
        return 1
    hits: list[Hit] = []
    errors: list[str] = []
    coverage: dict[str, int] = {}
    for path in files:
        found, scan_errors, characters = scan_file(path)
        hits.extend(found)
        errors.extend(scan_errors)
        coverage[path.relative_to(ROOT).as_posix()] = characters
    hits = sorted(set(hits), key=lambda hit: (hit.file, hit.line, hit.kind, hit.pattern))

    if args.write_coverage_baseline:
        write_coverage_baseline(coverage)
    else:
        errors.extend(coverage_violations(coverage, load_coverage_baseline()))

    if args.bootstrap_baseline:
        bootstrap(hits)

    baseline, meta, baseline_errors = load_baseline(BASELINE)
    errors.extend(baseline_errors)
    actual_keys = {hit.key for hit in hits}
    if args.prune_stale and not baseline_errors:
        released = set(baseline) - actual_keys
        if released:
            baseline = {key: entry for key, entry in baseline.items() if key in actual_keys}
            meta["baseline_cap"] = len(baseline)
            write_baseline(baseline, meta["baseline_cap"])
        print(f"PRUNED released={len(released)} remaining={len(baseline)} cap={meta['baseline_cap']}")
    else:
        for key in sorted(set(baseline) - actual_keys):
            errors.append(f"基线失效: {key[0]} / {key[1]}")

    head = head_baseline()
    reference_cap = DEFAULT_BASELINE_CAP
    if head is not None:
        head_cap, head_entries, head_changes = head
        reference_cap = head_cap
        errors.extend(audit_baseline_changes(baseline, head_entries, meta["change_log"], head_changes))
        for key in sorted(set(baseline) & set(head_entries)):
            current = baseline[key]
            previous = head_entries[key]
            previous_count = previous.get("renew_count", 0)
            current_count = current["renew_count"]
            if current_count < previous_count:
                errors.append(f"续期计数不得回退: {key[0]} / {key[1]}")
            if current["expires"] > previous["expires"]:
                if current_count != previous_count + 1:
                    errors.append(f"续期必须恰好增加一次 renew_count: {key[0]} / {key[1]}")
                if not current.get("renewed_reason", "").strip():
                    errors.append(f"续期必须填写 renewed_reason: {key[0]} / {key[1]}")
            elif current_count > previous_count:
                errors.append(f"续期必须同时向后调整 expires: {key[0]} / {key[1]}")

    cap = meta["baseline_cap"]
    if cap > reference_cap:
        if not isinstance(meta.get("raised_by"), str) or not meta["raised_by"].strip():
            errors.append("CAP 扩容必须填写 raised_by")
        if not isinstance(meta.get("raised_reason"), str) or not meta["raised_reason"].strip():
            errors.append("CAP 扩容必须填写 raised_reason")
    cap_failure = len(baseline) > cap
    if cap_failure:
        errors.append(f"BASELINE_CAP exceeded: entries={len(baseline)} cap={cap}")

    new_count = 0
    baseline_count = 0
    fixture_count = 0
    for hit in hits:
        if hit.kind == "test-fixture":
            # Unit-test sample data is reported, but never counted against product code.
            fixture_count += 1
            print(f"{hit.file}:{hit.line} / {hit.kind} / {hit.pattern} / fixture")
            continue
        status = "baseline" if hit.key in baseline else "new"
        if status == "new":
            new_count += 1
        else:
            baseline_count += 1
        print(f"{hit.file}:{hit.line} / {hit.kind} / {hit.pattern} / {status}")
    for error in errors:
        print(f"[FAIL] {error}")
    product = [hit for hit in hits if hit.kind != "test-fixture"]
    kind_counts = Counter(hit.kind for hit in product)
    directory_counts = Counter(hit.file.split("/", 1)[0] for hit in product)
    print(f"BASELINE_CAP entries={len(baseline)} cap={cap}")
    totals = coverage_totals(coverage)
    print(
        f"COVERAGE files={totals['files']} chars={totals['chars']} "
        f"rust_files={totals['rust_files']} rust_chars={totals['rust_chars']} "
        f"floor={COVERAGE_FLOOR:.0%}"
    )
    print("KIND " + " ".join(f"{kind}={kind_counts[kind]}" for kind in ("url", "domain", "ip", "port", "magic")))
    print("DIRECTORY " + " ".join(f"{name}={directory_counts[name]}" for name in sorted(directory_counts)))
    print(f"SUMMARY hits={len(product)} baseline={baseline_count} new={new_count} fixture={fixture_count}")
    if new_count or cap_failure:
        return 1
    if errors:
        return 2
    return 0


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        # stderr 也要配：失败原因走 stderr，只配 stdout 时 Windows 按 cp936 落盘，
        # 父进程用 utf-8 读回来是乱码，靠消息子串断言的自测会永久失配（判据坏死）。
        if hasattr(sys.stderr, "reconfigure"):
            sys.stderr.reconfigure(encoding="utf-8")
    raise SystemExit(main())
