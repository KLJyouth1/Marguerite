#!/usr/bin/env python3
"""设计权威门禁（纯静态）：把「补丁痕迹」变成可重复、可锁基线的数值。

为什么存在
----------
本轮审计发现的问题不是单点 bug，而是同一条设计规则被多处各写一遍：字号有两套
token、断点有 20 个字面值、动效有 90 个超过 400ms 的字面时长、!important 有 90 处、
间距 token 覆盖率只有三成。这类问题不会触发编译错误，只会在下一次「顺手修一下」
时继续变差。所以把「变差」做成机械门禁：基线只许变好。

两种档位
--------
默认档：只把「比基线更差」判 FAIL（回归）。设计目标（cap）以 TARGET 标出，不阻断。
--strict：设计目标未达也判 FAIL，用于重写阶段收口。
--write-baseline：把当前值写入基线；已有基线时只接受更好的值，变差的值不会写进去。

统计口径（全部来自真实扫描，不估）
----------------------------------
* 样式范围：webui/src/**/*.css + webui/src/**/*.vue 的 <style> 块（注释先剥离，
  但保留换行，保证 file:line 与原文一致）。
* 间距覆盖率 = 只用 var(--sp-*) 的间距声明 / 所有带绝对长度的间距声明
  （padding/margin/gap 及其长写；0/auto/%/纯 calc 不计入分母；token+px 混合算未覆盖）。
* 字号层级 = 把 var(--fs-*) / var(--shell-font-*) / px / rem 解析成 px 后的不同取值数；
  em/clamp/inherit 无法静态解析，单独计入 unresolved。
* 动效超限 = transition/animation 里数值 > 400ms 的声明数（var(--dur-*) 不计）。
* 断点重复 = @media (min/max-width: Npx) 的不同字面值数、总出现数、单值最大重复数。
* 后端非测试路径：排除 tests/、*_tests.rs、*.test.ts、test_*.py，并排除文件内
  #[cfg(test)] / #[test] 的块；只统计代码行，不统计注释行。
* 静默 catch：except 块体只有 pass / continue / ...（无日志、无返回）的块数。
* 补丁考古注释：注释行里出现「此前/修复前/旧实现/历史遗留/临时方案/临时补丁/绕开/绕过」。
  严格 TODO/FIXME/HACK 另计，但本仓几乎为 0（多数是元文本/模板），不作为目标项。
* 玻璃阈值对账（硬失败，不参与棘轮）：`docs/design/liquid-glass.md` 与
  `docs/agents/03-invariants.md` 里的锚点 `text>=N meta>=N decorative>=N` 必须等于
  `webui/src/themes/liquid-glass/tokens.css` 的实测值（文字层 82% / 元信息 92%），
  且已删除的 `--glass-scrim` 不得被重新定义或以裸 `var()` 复活。
  `--self-check` 附带负控：只改文档数字、不改变量 → 必须红。

用法
----
  python scripts/check-design-authority.py
  python scripts/check-design-authority.py --write-baseline
  python scripts/check-design-authority.py --strict
  python scripts/check-design-authority.py --list
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "design-authority-baseline.json"

SPACE_PROPS = {
    "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
    "margin", "margin-top", "margin-right", "margin-bottom", "margin-left",
    "gap", "row-gap", "column-gap",
}
MOTION_PROPS = {"transition", "transition-duration", "animation", "animation-duration"}
TEXT_SUFFIXES = {".rs", ".vue", ".ts", ".css", ".py"}
COMMENT_PREFIXES = ("//", "/*", "*", "#", "<!--")

# 设计目标。cap=None 表示只做基线棘轮，不设绝对目标（因为语义口径无法静态证明）。
CHECKS = [
    {"id": "spacing_token_coverage_pct", "direction": "higher", "cap": 70.0,
     "unit": "%", "desc": "间距声明使用 --sp-* token 的比例"},
    {"id": "font_size_levels", "direction": "lower", "cap": 8,
     "unit": "levels", "desc": "7 级 UI(含 L0 32px KPI) + 13px 表格档 = 8；逐项断言实际字号集合（42px 启动页展示例外已随 wordmark 图像化退役，见 EXPECTED_FONT_SCALE 注释）"},
    {"id": "sub_11px_font_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "font-size < 11px 的声明数（次要文字下限）"},
    {"id": "font_unresolved_declarations", "direction": "lower", "cap": None,
     "unit": "decls", "desc": "无法静态解析的 font-size 声明数（em/clamp/inherit 等）"},
    {"id": "font_scale_families", "direction": "lower", "cap": 1,
     "unit": "families", "desc": "并行的字号 token 体系数（--fs-* / --shell-font-*）"},
    {"id": "undefined_font_token_usages", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "引用未定义字号 token 的声明数（靠 fallback 续命）"},
    {"id": "motion_over_limit", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "transition/animation 数值 > 400ms 的声明数"},
    {"id": "important_count", "direction": "lower", "cap": 0,
     "unit": "occurrences", "desc": "!important 出现次数"},
    {"id": "breakpoint_distinct", "direction": "lower", "cap": 4,
     "unit": "values", "desc": "硬编码 @media/@container 宽度断点的不同取值数"},
    # P1-2 后只有 4 个规范断点；「同一规范值被重复引用」是预期结果，不再是债务。
    # 旧的 occurrences / max_repeat 指标会惩罚收拢本身，已在 P1-2 退役。
    {"id": "modal_overlay_files", "direction": "lower", "cap": 1,
     "unit": "files", "desc": "各自定义 .modal-overlay 的文件数"},
    {"id": "patch_history_comments", "direction": "lower", "cap": None,
     "unit": "lines", "desc": "「此前/修复前/旧实现」式补丁考古注释行数"},
    {"id": "rust_non_test_let_discard", "direction": "lower", "cap": None,
     "unit": "occurrences", "desc": "非测试 Rust 路径的 let _ = 计数"},
    {"id": "rust_non_test_unwrap", "direction": "lower", "cap": None,
     "unit": "occurrences", "desc": "非测试 Rust 路径的 .unwrap() 计数"},
    {"id": "python_silent_catch", "direction": "lower", "cap": None,
     "unit": "blocks", "desc": "pyengine 生产路径静默 except 块数"},
    {"id": "gateway_hardcoded_timeout_consts", "direction": "lower", "cap": None,
     "unit": "consts", "desc": "gateway/team 内硬编码 TIMEOUT 常量数"},
    # ── 裸值棘轮（Task 0.3 · 视觉基线与品牌令牌对齐）──────────────────────
    # webui 的裸 hex 与裸圆角已由 check-webui-colors / check-webui-radius 硬判 0；
    # 裸字号、裸阴影此前没有任何判据，官网（website/）四类全无判据。这七条把它们
    # 做成只许变好的棘轮：新增为 0 = 计数不得超过基线。边界见 analyze_raw_values。
    {"id": "webui_raw_font_size_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "webui/src 里 font-size 用裸 px/rem/em（未走 var(--*) 令牌）的声明数"},
    {"id": "webui_raw_radius_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "webui/src 里 border*-radius 用裸长度的声明数（0/999px/9999px、calc(var()) 与 /* radius-allow */ 除外）"},
    {"id": "webui_raw_shadow_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "webui/src 里 box-shadow 用裸长度且不含 var(--*) 的声明数"},
    {"id": "website_raw_hex_declarations", "direction": "lower", "cap": 0,
     "unit": "literals", "desc": "website/**/*.css 里不在自定义属性声明内的 hex 字面量数"},
    {"id": "website_raw_font_size_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "website/**/*.css 里 font-size 用裸 px/rem/em 的声明数"},
    {"id": "website_raw_radius_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "website/**/*.css 里 border*-radius 用裸长度的声明数"},
    {"id": "website_raw_shadow_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "website/**/*.css 里 box-shadow 用裸长度且不含 var(--*) 的声明数"},
    # ── 动效裸值棘轮（Task 1.4 · 动效体系）──────────────────────────────────
    # 时长与缓动由 webui/scripts/check-webui-motion.mjs 硬判 0（不是棘轮）；位移幅度、
    # 缩放幅度与 delay 此前没有任何判据。存量不清零（会改像素），只许变好：新增为 0。
    {"id": "webui_raw_motion_displacement_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "webui/src 里 transform 的 translate*/scale* 用裸长度/裸倍数（未走 var(--motion-*) 令牌）的声明数"},
    {"id": "webui_raw_motion_delay_declarations", "direction": "lower", "cap": 0,
     "unit": "decls", "desc": "webui/src 里 transition-delay/animation-delay 用裸时间（0 除外）的声明数"},
]
CHECK_BY_ID = {c["id"]: c for c in CHECKS}
# 字阶契约对齐 Nov-10 设计规范（2026-11-13 复核）：§2.2 L0=32px(仅 KPI)、§4.1 表体=13px，
# 见 pixel-prompts/00-foundations.md §3.1 正式令牌。
# 旧 7 值停在 Nov-3 属契约漂移；游离值 11.2/20 已另修回字阶，非放宽债务。
# 2026-11-23 契约更新：Nov-3 的「42px 启动页 wordmark 展示例外」已随启动页重构
# （wordmark 由 font-size:42px 文本改为 300×70 位图 <img class="splash-wordmark">）
# 失去宿主，字阶收敛为 8 值；恢复文本展示档时需同步把 42.0 加回本契约。
EXPECTED_FONT_SCALE = frozenset({11.0, 12.0, 13.0, 14.0, 16.0, 19.0, 26.0, 32.0})

COMMENT_RE = re.compile(r"/\*.*?\*/", re.S)
DECL_RE = re.compile(r"([A-Za-z0-9-]+)\s*:\s*([^;{}]+)")
# 先覆盖 @media / @container 的完整 prelude，再枚举其中所有宽度条件。
# 换行、逗号列表、screen and、嵌套、注释夹在中间均由同一口径覆盖；
# 不能只认单行 @media (max-width: Npx)，也不能每条 at-rule 只取第一个宽度。
AT_RULE_RE = re.compile(r"@(media|container)\b([^{;]*)", re.S | re.I)
WIDTH_IN_PRELUDE_RE = re.compile(r"\(\s*(?:min|max)-width\s*:\s*(\d+(?:\.\d+)?)px", re.I)
VAR_RE = re.compile(r"var\((--[A-Za-z0-9-]+)(?:,\s*(.+))?\)")
PX_RE = re.compile(r"(-?\d*\.?\d+)px")
REM_RE = re.compile(r"(-?\d*\.?\d+)rem")
DUR_RE = re.compile(r"(\d*\.?\d+)(ms|s)\b")
ANNOTATION_RE = re.compile(r"\bTODO\b|\bFIXME\b|\bHACK\b|\bXXX\b|临时方案|临时补丁|特判")
ARCHAEOLOGY_RE = re.compile(r"此前|修复前|旧实现|历史遗留|临时方案|临时补丁|绕开|绕过")

# ── 玻璃阈值对账（2026-11-11）────────────────────────────────────────────
# 出现过「文档写 72%、代码是 52%、滑杆默认 58%」三处各不相同的漂移，所以把
# 「文档里的阈值」与「tokens.css 的真实值」做成硬对账：谁单独改一边都判红。
# 文档侧用一行机器可读锚点（勿改格式）：`text>=82 meta>=92 decorative>=52`。
GLASS_TOKENS_CSS = Path("webui/src/themes/liquid-glass/tokens.css")
GLASS_DOCS = ("docs/design/liquid-glass.md", "docs/agents/03-invariants.md")
GLASS_TEXT_TOKENS = ("--glass-scrim-content", "--glass-scrim-chrome", "--glass-text-veil")
GLASS_META_TOKENS = ("--glass-meta-veil", "--glass-scrim-surface")
# 装饰层下限：52% 已从令牌里删除，作为「不含文字的表面」的策略下限留在文档里。
GLASS_DECORATIVE_FLOOR = 52
GLASS_ANCHOR_RE = re.compile(r"text>=(\d+)\s+meta>=(\d+)\s+decorative>=(\d+)")
GLASS_PCT_TOKEN_RE = re.compile(r"(--glass-[a-z0-9-]+)\s*:\s*([\d.]+)%")



def mask_comments(text: str) -> str:
    """把注释替换成等量换行，保证后续行号与原文一致。"""
    return COMMENT_RE.sub(lambda m: "\n" * m.group(0).count("\n"), text)


def vue_style_only(raw: str) -> str:
    """只保留 <style> 块内容；其余字符变成空格，但保留换行与偏移。"""
    chars = ["\n" if ch == "\n" else " " for ch in raw]
    for m in re.finditer(r"<style[^>]*>(.*?)</style>", raw, re.S):
        for i in range(m.start(1), m.end(1)):
            chars[i] = raw[i]
    return "".join(chars)


def line_at(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def iter_masked_style_sources(root: Path):
    """产出 (路径, **掩码后**文本)。只可用于度量，**绝不可写回文件**。

    掩码的代价是不可逆的，两个形态都要记住：
    - `.css` → `mask_comments(raw)`：注释被替换成等量换行，正文保留
    - `.vue` → `mask_comments(vue_style_only(raw))`：`<style>` 之外全部变成空格

    2026-11-13 事故：有人（我）拿这个迭代器当「读原文」用来做批量替换，然后把掩码串
    `write_text` 回去，抹掉了 32 个 `.vue` 的 template/script 与 112 个文件的注释。
    所以函数名里显式写 `masked`：**要改文件就自己 `read_text()`，不要复用这里的结果。**
    """
    src = root / "webui" / "src"
    for p in sorted(src.rglob("*.css")):
        raw = p.read_text(encoding="utf-8", errors="replace")
        text = mask_comments(raw)
        yield p, text
    for p in sorted(src.rglob("*.vue")):
        raw = p.read_text(encoding="utf-8", errors="replace")
        if "<style" not in raw:
            continue
        text = mask_comments(vue_style_only(raw))
        yield p, text


def iter_code_sources(root: Path):
    for base in (root / "core" / "src", root / "webui" / "src", root / "pyengine" / "src"):
        for p in sorted(base.rglob("*")):
            if p.suffix in TEXT_SUFFIXES:
                yield p


def is_test_path(p: Path) -> bool:
    s = p.as_posix()
    name = p.name
    return (
        "/tests/" in s
        or name == "tests.rs"
        or name.endswith("_tests.rs")
        or name.endswith(".test.ts")
        or name.endswith(".test.tsx")
        or (p.suffix == ".py" and name.startswith("test_"))
    )


def brace_end(lines: list[str], start: int) -> int:
    depth = 0
    begun = False
    for i in range(start, len(lines)):
        for ch in lines[i]:
            if ch == "{":
                depth += 1
                begun = True
            elif ch == "}":
                depth -= 1
        if begun and depth <= 0:
            return i
    return len(lines) - 1


def rust_test_ranges(lines: list[str]) -> list[tuple[int, int]]:
    ranges: list[tuple[int, int]] = []
    i = 0
    while i < len(lines):
        s = lines[i].strip()
        if s.startswith("#[cfg(test)]") or s.startswith("#[test]") or s.startswith("#[tokio::test]"):
            j = i
            while j < min(i + 8, len(lines)) and "{" not in lines[j]:
                j += 1
            if j < len(lines):
                ranges.append((i, brace_end(lines, j)))
        i += 1
    return ranges


def in_ranges(idx: int, ranges: list[tuple[int, int]]) -> bool:
    return any(a <= idx <= b for a, b in ranges)


def absolute_lengths(value: str) -> list[str]:
    """去掉 var(...) 内部后，提取 px/rem/em 绝对长度。"""
    cleaned = re.sub(r"var\([^)]*\)", " ", value)
    return re.findall(r"(?<![A-Za-z0-9])-?\d*\.?\d+(?:px|rem|em)\b", cleaned)


def spacing_kind(value: str) -> str:
    v = re.sub(r"\s+", " ", value.strip())
    has_token = "var(--sp-" in v
    lengths = absolute_lengths(v)
    if has_token and lengths:
        return "mixed"
    if has_token:
        return "token"
    if lengths:
        return "raw"
    return "neutral"


def font_definitions(sources) -> tuple[dict[str, float], set[str]]:
    defs: dict[str, float] = {}
    families: set[str] = set()
    for _p, text in sources:
        for m in DECL_RE.finditer(text):
            name, value = m.group(1), m.group(2).strip()
            if not name.startswith("--"):
                continue
            if name.startswith("--fs-"):
                families.add("fs")
            elif name.startswith("--shell-font-"):
                families.add("shell-font")
            elif name.startswith("--font-size-"):
                families.add("font-size")
            px = parse_px(value, defs, set())
            if px is not None:
                defs.setdefault(name, px)
    return defs, families


def parse_px(value: str, defs: dict[str, float], seen: set[str]) -> float | None:
    v = value.strip()
    if "!important" in v:
        v = v.replace("!important", "").strip()
    m = VAR_RE.fullmatch(v)
    if m:
        name, fallback = m.group(1), m.group(2)
        if name in defs:
            return defs[name]
        if name in seen:
            return None
        if fallback:
            return parse_px(fallback, defs, seen | {name})
        return None
    m = PX_RE.fullmatch(v)
    if m:
        return float(m.group(1))
    m = REM_RE.fullmatch(v)
    if m:
        return float(m.group(1)) * 16.0
    return None


def analyze_styles(root: Path) -> tuple[dict[str, float], dict[str, list]]:
    sources = list(iter_masked_style_sources(root))
    details: dict[str, list] = {}
    values: dict[str, float] = {}

    sp_counts = {"token": 0, "raw": 0, "mixed": 0, "neutral": 0}
    raw_spacing: dict[str, list] = {}
    font_defs, font_families = font_definitions(sources)
    font_values: dict[float, int] = {}
    sub11: list = []
    unresolved_font: list = []
    undefined_tokens: list = []
    important = 0
    durations: list = []
    bps: dict[int, list] = {}
    modal_files: set[str] = set()

    for p, text in sources:
        rel = p.relative_to(root).as_posix()
        important += text.count("!important")
        if re.search(r"(?m)^\s*\.modal-overlay\s*\{", text):
            modal_files.add(rel)
        for m in DECL_RE.finditer(text):
            name, value = m.group(1), m.group(2)
            line = line_at(text, m.start())
            if name == "font-size":
                for vm in VAR_RE.finditer(value):
                    token = vm.group(1)
                    if token.startswith(("--fs-", "--shell-font-", "--font-size-")):
                        if token not in font_defs:
                            undefined_tokens.append((token, f"{rel}:{line}"))
                px = parse_px(value, font_defs, set())
                if px is None:
                    unresolved_font.append((re.sub(r"\s+", " ", value.strip()), f"{rel}:{line}"))
                    continue
                key = round(px, 2)
                font_values[key] = font_values.get(key, 0) + 1
                if key < 11:
                    sub11.append((key, f"{rel}:{line}", re.sub(r"\s+", " ", value.strip())))
            elif name in SPACE_PROPS:
                kind = spacing_kind(value)
                sp_counts[kind] += 1
                if kind == "raw":
                    norm = re.sub(r"\s+", " ", value.strip())
                    raw_spacing.setdefault(norm, []).append(f"{rel}:{line}")
            elif name in MOTION_PROPS:
                for dm in DUR_RE.finditer(value):
                    ms = round(float(dm.group(1)) * (1000 if dm.group(2) == "s" else 1))
                    if ms > 400:
                        durations.append((ms, f"{rel}:{line}", name,
                                          re.sub(r"\s+", " ", value.strip())))
        for at_rule in AT_RULE_RE.finditer(text):
            for width in WIDTH_IN_PRELUDE_RE.finditer(at_rule.group(2)):
                # 767.98 是「≤768 的移动端」半开边界，归一化到 768 这个 token。
                bps.setdefault(int(round(float(width.group(1)))), []).append(
                    f"{rel}:{line_at(text, at_rule.start())}"
                )

    bearing = sp_counts["token"] + sp_counts["raw"] + sp_counts["mixed"]
    values["spacing_token_coverage_pct"] = round(100.0 * sp_counts["token"] / bearing, 1) if bearing else 0.0
    values["font_size_levels"] = len(font_values)
    values["sub_11px_font_declarations"] = len(sub11)
    values["font_unresolved_declarations"] = len(unresolved_font)
    values["font_scale_families"] = len(font_families)
    values["undefined_font_token_usages"] = len(undefined_tokens)
    values["motion_over_limit"] = len(durations)
    values["important_count"] = important
    values["breakpoint_distinct"] = len(bps)
    values["breakpoint_occurrences"] = sum(len(v) for v in bps.values())
    values["breakpoint_max_repeat"] = max((len(v) for v in bps.values()), default=0)
    values["modal_overlay_files"] = len(modal_files)

    details["spacing"] = [
        {"value": k, "count": len(v), "examples": v[:6]}
        for k, v in sorted(raw_spacing.items(), key=lambda kv: (-len(kv[1]), kv[0]))[:12]
    ]
    details["font_sizes"] = [
        {"px": k, "count": v} for k, v in sorted(font_values.items(), key=lambda kv: (-kv[1], kv[0]))[:12]
    ]
    details["font_scale_values"] = sorted(font_values)
    details["sub_11px"] = sub11[:20]
    details["font_unresolved"] = unresolved_font[:20]
    details["undefined_tokens"] = undefined_tokens
    details["motion"] = sorted(durations, reverse=True)[:20]
    details["breakpoints"] = [
        {"px": k, "count": len(v), "files": v[:6]}
        for k, v in sorted(bps.items(), key=lambda kv: (-len(kv[1]), kv[0]))[:10]
    ]
    details["modal_overlay_files"] = sorted(modal_files)
    return values, details


def analyze_text(root: Path) -> tuple[dict[str, float], dict[str, list]]:
    details: dict[str, list] = {}
    values: dict[str, float] = {}
    patch_history = 0
    patch_history_files: dict[str, int] = {}
    annotations = 0
    annotation_hits: list = []
    let_discard = 0
    let_files: dict[str, int] = {}
    unwraps = 0
    unwrap_files: dict[str, int] = {}
    silent = 0
    silent_files: dict[str, int] = {}
    timeout_consts = 0
    timeout_items: list = []

    for p in iter_code_sources(root):
        if is_test_path(p):
            continue
        rel = p.relative_to(root).as_posix()
        raw = p.read_text(encoding="utf-8", errors="replace")
        lines = raw.splitlines()
        is_rust = p.suffix == ".rs"
        ranges = rust_test_ranges(lines) if is_rust else []

        # 注释类指标：只认注释行，避免把 todo_write / patch 工具名当成债。
        for i, line in enumerate(lines):
            if in_ranges(i, ranges):
                continue
            st = line.strip()
            if st.startswith(COMMENT_PREFIXES):
                if ARCHAEOLOGY_RE.search(st):
                    patch_history += 1
                    patch_history_files[rel] = patch_history_files.get(rel, 0) + 1
                if ANNOTATION_RE.search(st):
                    annotations += 1
                    annotation_hits.append((rel, i + 1, st[:110]))

        if is_rust:
            for i, line in enumerate(lines):
                if in_ranges(i, ranges):
                    continue
                st = line.strip()
                if st.startswith("//") or st.startswith("/*") or st.startswith("*"):
                    continue
                if "let _ =" in line:
                    let_discard += 1
                    let_files[rel] = let_files.get(rel, 0) + 1
                if re.search(r"\.unwrap\(\)", line):
                    unwraps += 1
                    unwrap_files[rel] = unwrap_files.get(rel, 0) + 1
            if "/gateway/" in rel or "/team/" in rel:
                for i, line in enumerate(lines):
                    if in_ranges(i, ranges):
                        continue
                    m = re.search(r"const\s+([A-Z0-9_]+)\s*:\s*(?:u64|usize|i64|Duration|f64|u32)\s*=", line)
                    if m and "TIMEOUT" in m.group(1):
                        timeout_consts += 1
                        timeout_items.append((rel, i + 1, m.group(1), line.strip()[:100]))

        if p.suffix == ".py":
            for i, line in enumerate(lines):
                m = re.match(r"(\s*)except\b", line)
                if not m:
                    continue
                base_indent = len(m.group(1))
                if re.search(r":\s*(pass|continue|\.\.\.)\s*(#.*)?$", line):
                    silent += 1
                    silent_files[rel] = silent_files.get(rel, 0) + 1
                    continue
                body = []
                for j in range(i + 1, len(lines)):
                    ln = lines[j]
                    if not ln.strip() or ln.strip().startswith("#"):
                        continue
                    indent = len(ln) - len(ln.lstrip())
                    if indent <= base_indent:
                        break
                    body.append(ln.strip())
                if body and all(re.fullmatch(r"(pass|continue|\.\.\.)\s*(#.*)?", b) for b in body):
                    silent += 1
                    silent_files[rel] = silent_files.get(rel, 0) + 1

    values["patch_history_comments"] = patch_history
    values["rust_non_test_let_discard"] = let_discard
    values["rust_non_test_unwrap"] = unwraps
    values["python_silent_catch"] = silent
    values["gateway_hardcoded_timeout_consts"] = timeout_consts
    details["patch_history_files"] = sorted(patch_history_files.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    details["annotation_markers"] = annotation_hits[:10]
    details["let_discard_files"] = sorted(let_files.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    details["unwrap_files"] = sorted(unwrap_files.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    details["silent_catch_files"] = sorted(silent_files.items(), key=lambda kv: (-kv[1], kv[0]))[:10]
    details["timeout_consts"] = timeout_items
    return values, details


# ── 裸值棘轮（Task 0.3）──────────────────────────────────────────────────
# 边界（写清楚，因为它决定这条判据能证明什么）：
#   · 只扫 webui/src 的 .css + .vue <style>（复用 iter_masked_style_sources）与
#     website/**/*.css。website 的 .html 内联 style=、SVG 属性与 platform/web 镜像
#     **不在**扫描面内 —— 这是一个已知缺口，不是「已全覆盖」。
#   · 「裸」= 声明值里没有 var(--* 却带绝对长度（font-size / box-shadow），或
#     border*-radius 里出现非 0/999px/9999px 的绝对长度（calc(var()) 内的字面量
#     先剥掉）。自定义属性定义行（--x: …）不算消费点，不计。
#   · 计数型棘轮：能拦住净增长，拦不住「删一处加一处」的等量替换。
CSS_DECL_SPAN_RE = re.compile(r"(--[\w-]+)\s*:\s*([^;{}]*)")
HEX_LITERAL_RE = re.compile(r"(?<![&\w])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b")
URL_REF_RE = re.compile(r"url\(\s*#[\w-]+\s*\)")
ABS_LENGTH_RE = re.compile(r"(?<![A-Za-z0-9])-?\d*\.?\d+(?:px|rem|em)\b")
ALLOWED_RADIUS_LITERALS = {"0px", "999px", "9999px"}

# ── 动效裸值（Task 1.4）──────────────────────────────────────────────────
# 位移幅度与缩放幅度的令牌是 --motion-shift-* / --motion-scale-*（登记在
# brand/spec/motion-tokens.json）。「裸」= translate*()/scale*() 的实参里出现
# 绝对长度或非 0/1 的倍数，且该声明没有 `/* motion-allow: why */` 同行豁免。
# 边界：百分比（translate(-50%,-50%) 这类居中）不是幅度，不计；scale(0)/scale(1)
# 是结构态不是幅度，不计；delay 的 0 不计（0 是「不等」而不是时长）。
DELAY_PROPS = {"transition-delay", "animation-delay"}
TRANSFORM_PROPS = {"transform", "translate", "scale"}
TIME_LITERAL_RE = re.compile(r"(?<![A-Za-z0-9])(\d*\.?\d+)(ms|s)\b")
MOTION_FN_RE = re.compile(
    r"\b(translate3d|translate|translateX|translateY|translateZ|scale3d|scale|scaleX|scaleY)"
    r"\s*\(([^()]*)\)",
    re.I,
)
NEUTRAL_SHIFT_LITERALS = {"0px", "0rem", "0em"}
NEUTRAL_SCALE_NUMBERS = {0.0, 1.0}


def _is_raw_motion_delay(value: str) -> bool:
    v = re.sub(r"var\([^()]*\)", " ", value)
    for num, unit in TIME_LITERAL_RE.findall(v):
        if float(num) * (1000 if unit == "s" else 1) != 0:
            return True
    return False


def _is_raw_displacement(value: str) -> bool:
    v = re.sub(r"var\([^()]*\)", " ", value)
    for fn, args in MOTION_FN_RE.findall(v):
        if fn.lower().startswith("translate"):
            if any(lit not in NEUTRAL_SHIFT_LITERALS for lit in ABS_LENGTH_RE.findall(args)):
                return True
        else:
            for num in re.findall(r"(?<![A-Za-z0-9.])-?\d*\.?\d+(?![A-Za-z0-9.%])", args):
                if float(num) not in NEUTRAL_SCALE_NUMBERS:
                    return True
    return False


def _is_raw_font_size(value: str) -> bool:
    v = value.strip()
    if "var(--" in v:
        return False
    return bool(ABS_LENGTH_RE.search(v))


def _is_raw_radius(value: str) -> bool:
    v = re.sub(r"calc\([^()]*\)", "", value)
    return any(m.group(0) not in ALLOWED_RADIUS_LITERALS for m in ABS_LENGTH_RE.finditer(v))


def _is_raw_shadow(value: str) -> bool:
    v = value.strip()
    if "var(--" in v:
        return False
    return bool(ABS_LENGTH_RE.search(v))


def _raw_hex_outside_declarations(text: str) -> list[tuple[int, str]]:
    out: list[tuple[int, str]] = []
    for lineno, line in enumerate(text.split("\n"), 1):
        blanked = URL_REF_RE.sub(lambda m: " " * len(m.group(0)), line)
        spans = [(m.start(), m.end()) for m in CSS_DECL_SPAN_RE.finditer(blanked)]
        for m in HEX_LITERAL_RE.finditer(blanked):
            if any(start <= m.start() < end for start, end in spans):
                continue
            out.append((lineno, m.group(0)))
    return out


def _collect_raw_declarations(text: str, rel: str, hits: dict[str, list],
                              radius_allow_lines: set[int] | None = None,
                              motion_allow_lines: set[int] | None = None,
                              collect_motion: bool = False) -> None:
    for m in DECL_RE.finditer(text):
        name, value = m.group(1), m.group(2)
        line = line_at(text, m.start())
        shown = re.sub(r"\s+", " ", value.strip())
        if name == "font-size":
            if _is_raw_font_size(value):
                hits["font"].append(f"{rel}:{line} {shown}")
        elif name.startswith("border") and name.endswith("radius"):
            # `/* radius-allow: why */` is the reviewed opt-out of
            # webui/scripts/check-webui-radius.mjs; honouring it keeps this
            # ratchet from contradicting that hard guard. website has no such
            # convention, so the marker is NOT honoured there (no loophole).
            allowed = radius_allow_lines is not None and line in radius_allow_lines
            if not allowed and _is_raw_radius(value):
                hits["radius"].append(f"{rel}:{line} {shown}")
        elif name == "box-shadow":
            if _is_raw_shadow(value):
                hits["shadow"].append(f"{rel}:{line} {shown}")
        elif collect_motion and name in DELAY_PROPS:
            # `/* motion-allow: why */` is the reviewed opt-out of
            # webui/scripts/check-webui-motion.mjs — same convention, so the
            # ratchet never contradicts the hard guard.
            allowed = motion_allow_lines is not None and line in motion_allow_lines
            if not allowed and _is_raw_motion_delay(value):
                hits["motion_delay"].append(f"{rel}:{line} {shown}")
        elif collect_motion and name in TRANSFORM_PROPS:
            allowed = motion_allow_lines is not None and line in motion_allow_lines
            if not allowed and _is_raw_displacement(value):
                hits["motion_shift"].append(f"{rel}:{line} {shown}")


def analyze_raw_values(root: Path) -> tuple[dict[str, float], dict[str, list]]:
    webui_hits: dict[str, list] = {"font": [], "radius": [], "shadow": [],
                                  "motion_shift": [], "motion_delay": []}
    for p, text in iter_masked_style_sources(root):
        raw_lines = p.read_text(encoding="utf-8", errors="replace").split("\n")
        allow = {i + 1 for i, ln in enumerate(raw_lines) if "radius-allow" in ln}
        motion_allow = {i + 1 for i, ln in enumerate(raw_lines) if "motion-allow" in ln}
        _collect_raw_declarations(text, p.relative_to(root).as_posix(), webui_hits,
                                  allow, motion_allow, collect_motion=True)

    site_hits: dict[str, list] = {"hex": [], "font": [], "radius": [], "shadow": []}
    website = root / "website"
    if website.is_dir():
        for p in sorted(website.rglob("*.css")):
            text = mask_comments(p.read_text(encoding="utf-8", errors="replace"))
            rel = p.relative_to(root).as_posix()
            for lineno, literal in _raw_hex_outside_declarations(text):
                site_hits["hex"].append(f"{rel}:{lineno} {literal}")
            _collect_raw_declarations(text, rel, site_hits, None)

    values = {
        "webui_raw_font_size_declarations": len(webui_hits["font"]),
        "webui_raw_radius_declarations": len(webui_hits["radius"]),
        "webui_raw_shadow_declarations": len(webui_hits["shadow"]),
        "webui_raw_motion_displacement_declarations": len(webui_hits["motion_shift"]),
        "webui_raw_motion_delay_declarations": len(webui_hits["motion_delay"]),
        "website_raw_hex_declarations": len(site_hits["hex"]),
        "website_raw_font_size_declarations": len(site_hits["font"]),
        "website_raw_radius_declarations": len(site_hits["radius"]),
        "website_raw_shadow_declarations": len(site_hits["shadow"]),
    }
    details = {
        "webui_raw_font_size": webui_hits["font"][:20],
        "webui_raw_radius": webui_hits["radius"][:20],
        "webui_raw_shadow": webui_hits["shadow"][:20],
        "webui_raw_motion_displacement": webui_hits["motion_shift"][:20],
        "webui_raw_motion_delay": webui_hits["motion_delay"][:20],
        "website_raw_hex": site_hits["hex"][:20],
        "website_raw_font_size": site_hits["font"][:20],
        "website_raw_radius": site_hits["radius"][:20],
        "website_raw_shadow": site_hits["shadow"][:20],
    }
    return values, details


def better(direction: str, current: float, reference: float) -> bool:
    return current >= reference if direction == "higher" else current <= reference


def improved(direction: str, current: float, reference: float) -> bool:
    """严格变好（相等不算棘轮），用于写基线。"""
    return current > reference if direction == "higher" else current < reference


def fmt(value: float, unit: str) -> str:
    if unit == "%":
        return f"{value:.1f}%"
    if isinstance(value, float) and value.is_integer():
        return f"{int(value)}"
    return f"{value}"


def load_baseline() -> dict[str, dict] | None:
    if not BASELINE_PATH.exists():
        return None
    data = json.loads(BASELINE_PATH.read_text(encoding="utf-8"))
    return {m["id"]: m for m in data.get("metrics", [])}


def write_baseline(values: dict[str, float], scope: dict[str, int]) -> int:
    existing = load_baseline() or {}
    metrics = []
    changed = 0
    for check in CHECKS:
        cid = check["id"]
        cur = values[cid]
        old = existing.get(cid)
        if old is None:
            first = base = cur
        else:
            first = old.get("first_measured", old["baseline"])
            base = old["baseline"]
            if improved(check["direction"], cur, base):
                base = cur
                changed += 1
            else:
                print(f"[KEEP] {cid}: current {fmt(cur, check['unit'])} is not better than baseline "
                      f"{fmt(old['baseline'], check['unit'])}; baseline unchanged")
        metrics.append({
            "id": cid,
            "description": check["desc"],
            "direction": check["direction"],
            "cap": check["cap"],
            "unit": check["unit"],
            "first_measured": first,
            "baseline": base,
        })
    payload = {
        "schema_version": 1,
        "scope": scope,
        "policy": "baseline only ratchets toward the target; worse measurements are never written",
        "metrics": metrics,
    }
    BASELINE_PATH.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[WRITE] {BASELINE_PATH.relative_to(ROOT).as_posix()} "
          f"({len(metrics)} metrics, {changed} ratcheted)")
    return 0


def read_glass_tokens(root: Path) -> dict[str, float]:
    """tokens.css 里所有百分比形态的 --glass-* 令牌（注释先剥离）。"""
    path = root / GLASS_TOKENS_CSS
    if not path.exists():
        return {}
    text = mask_comments(path.read_text(encoding="utf-8", errors="replace"))
    return {m.group(1): float(m.group(2)) for m in GLASS_PCT_TOKEN_RE.finditer(text)}


def check_glass_thresholds(root: Path) -> tuple[bool, list[str]]:
    """文档阈值必须等于 tokens.css 实测值；已下线的 --glass-scrim 不得复活。"""
    errors: list[str] = []
    tokens = read_glass_tokens(root)
    if not tokens:
        return False, [f"{GLASS_TOKENS_CSS.as_posix()}: 读不到任何 --glass-* 百分比令牌"]

    def need(name: str) -> float | None:
        if name not in tokens:
            errors.append(f"{GLASS_TOKENS_CSS.as_posix()}: 缺少 {name}")
            return None
        return tokens[name]

    text_values = [v for v in (need(n) for n in GLASS_TEXT_TOKENS) if v is not None]
    meta_values = [v for v in (need(n) for n in GLASS_META_TOKENS) if v is not None]
    text_floor = min(text_values) if len(text_values) == len(GLASS_TEXT_TOKENS) else None
    meta_floor = min(meta_values) if len(meta_values) == len(GLASS_META_TOKENS) else None

    if "--glass-scrim" in tokens:
        errors.append(
            f"{GLASS_TOKENS_CSS.as_posix()}: --glass-scrim 已下线（52% 档白底正文仅 3.38:1），"
            f"不得重新定义（实测 {tokens['--glass-scrim']:g}%）"
        )
    for name in sorted(set(GLASS_TEXT_TOKENS) | set(GLASS_META_TOKENS)):
        if name in tokens and tokens[name] < GLASS_DECORATIVE_FLOOR:
            errors.append(
                f"{name}={tokens[name]:g}% 低于装饰层下限 {GLASS_DECORATIVE_FLOOR}%"
            )

    # 零消费点守卫：已删除的令牌不得在样式/模板/脚本里以裸 var() 复活。
    src = root / "webui" / "src"
    for p in sorted(src.rglob("*")):
        if not p.is_file() or p.suffix not in {".css", ".vue", ".ts"}:
            continue
        raw = p.read_text(encoding="utf-8", errors="replace")
        if "var(--glass-scrim)" in raw:
            errors.append(f"{p.relative_to(root).as_posix()}: 仍在消费已删除的 var(--glass-scrim)")

    for rel in GLASS_DOCS:
        p = root / rel
        if not p.exists():
            errors.append(f"{rel}: 文档不存在，阈值锚点无处对账")
            continue
        anchors = GLASS_ANCHOR_RE.findall(p.read_text(encoding="utf-8", errors="replace"))
        if len(anchors) != 1:
            errors.append(
                f"{rel}: 阈值锚点 `text>=N meta>=N decorative>=N` 应恰好 1 处，实测 {len(anchors)}"
            )
            continue
        doc_text, doc_meta, doc_decor = (int(v) for v in anchors[0])
        if text_floor is not None and doc_text != text_floor:
            errors.append(
                f"{rel}: 文档 text>={doc_text} ≠ tokens.css 实测 {text_floor:g}"
                f"（{' / '.join(GLASS_TEXT_TOKENS)} 取最小）"
            )
        if meta_floor is not None and doc_meta != meta_floor:
            errors.append(f"{rel}: 文档 meta>={doc_meta} ≠ tokens.css 实测 {meta_floor:g}")
        if doc_decor != GLASS_DECORATIVE_FLOOR:
            errors.append(f"{rel}: 文档 decorative>={doc_decor} ≠ 策略下限 {GLASS_DECORATIVE_FLOOR}")
    return (not errors), errors


def glass_self_check() -> bool:
    """负控：只改文档阈值、不改变量 → 必须红；改回即恢复绿。"""
    with tempfile.TemporaryDirectory(prefix="marguerite-glass-threshold-") as tmp:
        fixture = Path(tmp)
        for rel in (GLASS_TOKENS_CSS, *GLASS_DOCS):
            src = ROOT / rel
            dst = fixture / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_text(src.read_text(encoding="utf-8"), encoding="utf-8")
        clean_ok, clean_errors = check_glass_thresholds(fixture)
        doc = fixture / GLASS_DOCS[0]
        original = doc.read_text(encoding="utf-8")
        doc.write_text(original.replace("text>=82", "text>=72", 1), encoding="utf-8")
        drifted_ok, drifted_errors = check_glass_thresholds(fixture)
        doc.write_text(original, encoding="utf-8")
        restored_ok, _ = check_glass_thresholds(fixture)

    doc_only_drift_caught = any("文档 text>=72" in e for e in drifted_errors)
    ok = clean_ok and not drifted_ok and restored_ok and doc_only_drift_caught
    print(
        f"[SELF-CHECK] {'PASS' if ok else 'FAIL'} glass_threshold_doc_drift: "
        f"clean={'PASS' if clean_ok else 'FAIL'} → doc_only_text72={'PASS' if drifted_ok else 'FAIL'} "
        f"→ restored={'PASS' if restored_ok else 'FAIL'}; "
        f"errors={len(clean_errors)}/{len(drifted_errors)}/0"
    )
    if clean_errors:
        for err in clean_errors:
            print(f"  clean-error: {err}")
    return ok


def self_check() -> int:
    """用真实扫描器跑五条反例；报告数值差，不用 simulated_exit 代替证据。"""
    outcomes = []

    base_css = (
        "@media (max-width: 480px) { .a { display: block; } }\n"
        "@media (max-width: 640px) { .b { display: block; } }\n"
        "@media (max-width: 767.98px) { .c { display: block; } }\n"
        "@media (max-width: 1100px) { .d { display: block; } }\n"
    )
    probe_css = base_css + "@container (max-width: 777px) { .probe { display: block; } }\n"
    with tempfile.TemporaryDirectory(prefix="marguerite-design-self-check-") as tmp:
        root = Path(tmp)
        styles = root / "webui" / "src" / "styles"
        styles.mkdir(parents=True)
        css = styles / "fixture.css"
        css.write_text(base_css, encoding="utf-8")
        before, _ = analyze_styles(root)
        css.write_text(probe_css, encoding="utf-8")
        injected, injected_details = analyze_styles(root)
        css.write_text(base_css, encoding="utf-8")
        removed, _ = analyze_styles(root)

    bp_values = (before["breakpoint_distinct"], injected["breakpoint_distinct"], removed["breakpoint_distinct"])
    container_777 = next((item for item in injected_details["breakpoints"] if item["px"] == 777), None)
    bp_ok = bp_values == (4, 5, 4) and container_777 is not None and container_777["count"] == 1
    outcomes.append(bp_ok)
    print(
        f"[SELF-CHECK] {'PASS' if bp_ok else 'FAIL'} breakpoint_container_777: "
        f"breakpoint_distinct {bp_values[0]} → {bp_values[1]} → {bp_values[2]}; "
        f"container_777_count={container_777['count'] if container_777 else 0}"
    )

    assertion_script = ROOT / "scripts" / "check-assertion-strength.mjs"
    try:
        proc = subprocess.run(
            ["node", str(assertion_script), "--self-check"],
            cwd=ROOT, text=True, encoding="utf-8", errors="replace",
            capture_output=True, timeout=60, check=False,
        )
        quote_lines = [line for line in (proc.stdout + proc.stderr).splitlines() if "双引号/模板串" in line]
        quote_evidence = next((line for line in quote_lines if "assertions 3 → 1" in line and "[SELF-CHECK] PASS" in line), "")
        assertion_ok = proc.returncode == 0 and bool(quote_evidence)
        assertion_detail = "assertions 3 → 1" if quote_evidence else (quote_lines[0] if quote_lines else "no numeric evidence")
    except (OSError, subprocess.TimeoutExpired) as exc:
        assertion_ok = False
        assertion_detail = str(exc)
    outcomes.append(assertion_ok)
    print(f"[SELF-CHECK] {'PASS' if assertion_ok else 'FAIL'} assertion_double_quote: {assertion_detail}")

    placeholder_path = ROOT / "scripts" / "check-placeholder-data.py"
    spec = importlib.util.spec_from_file_location("placeholder_self_check", placeholder_path)
    placeholder = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(placeholder)
    rel = "webui/src/composables/__design_self_check__.ts"
    clean = "export const probe = 1\n"
    injected_text = "// mock 数据\n" + clean
    before_hits, before_level, _ = placeholder.scan_file(rel, clean)
    injected_hits, injected_level, _ = placeholder.scan_file(rel, injected_text)
    removed_hits, removed_level, _ = placeholder.scan_file(rel, clean)
    hit_counts = tuple(
        sum(len(lines) for lines in hits.values())
        for hits in (before_hits, injected_hits, removed_hits)
    )
    fake_ok = hit_counts == (0, 1, 0) and injected_level == "fail" == before_level == removed_level
    outcomes.append(fake_ok)
    print(
        f"[SELF-CHECK] {'PASS' if fake_ok else 'FAIL'} production_comment_mock: "
        f"hard_hits {hit_counts[0]} → {hit_counts[1]} → {hit_counts[2]}; level={injected_level}"
    )

    # 裸值棘轮（Task 0.3）：同一份夹具里注入裸 font-size / 裸圆角 / 裸阴影 / 裸 hex，
    # 七个计数必须各上升 1（webui 三个 + website 四个），移除后必须回落到 0。
    raw_base = (
        ":root{--fs-xs:0.75rem;--radius-sm:8px;--shadow-sm:0 1px 2px rgba(0,0,0,.1);}\n"
        ".a{font-size:var(--fs-xs);border-radius:var(--radius-sm);box-shadow:var(--shadow-sm);}\n"
    )
    raw_probe = raw_base + (
        ".b{font-size:13px;border-radius:6px;box-shadow:0 1px 2px rgba(0,0,0,.4);}\n"
        ".c{color:#5C3A1A;}\n"
        ".d{transform:translateY(6px);animation-delay:40ms;}\n"
    )
    raw_keys = (
        "webui_raw_font_size_declarations",
        "webui_raw_radius_declarations",
        "webui_raw_shadow_declarations",
        "webui_raw_motion_displacement_declarations",
        "webui_raw_motion_delay_declarations",
        "website_raw_hex_declarations",
        "website_raw_font_size_declarations",
        "website_raw_radius_declarations",
        "website_raw_shadow_declarations",
    )
    with tempfile.TemporaryDirectory(prefix="marguerite-design-raw-self-check-") as tmp:
        raw_root = Path(tmp)
        (raw_root / "webui" / "src" / "styles").mkdir(parents=True)
        (raw_root / "website").mkdir(parents=True)
        raw_webui = raw_root / "webui" / "src" / "styles" / "fixture.css"
        raw_site = raw_root / "website" / "fixture.css"
        raw_webui.write_text(raw_base, encoding="utf-8")
        raw_site.write_text(raw_base, encoding="utf-8")
        raw_before, _ = analyze_raw_values(raw_root)
        raw_webui.write_text(raw_probe, encoding="utf-8")
        raw_site.write_text(raw_probe, encoding="utf-8")
        raw_injected, _ = analyze_raw_values(raw_root)
        raw_webui.write_text(raw_base, encoding="utf-8")
        raw_site.write_text(raw_base, encoding="utf-8")
        raw_after, _ = analyze_raw_values(raw_root)
    raw_deltas = {k: (raw_before[k], raw_injected[k], raw_after[k]) for k in raw_keys}
    raw_ok = all(b == 0 and i == 1 and a == 0 for b, i, a in raw_deltas.values())
    outcomes.append(raw_ok)
    print(
        f"[SELF-CHECK] {'PASS' if raw_ok else 'FAIL'} raw_value_ratchet: "
        + " ".join(f"{k}={raw_deltas[k][0]}→{raw_deltas[k][1]}→{raw_deltas[k][2]}"
                   for k in raw_keys)
    )

    outcomes.append(glass_self_check())

    passed = sum(outcomes)
    print(f"RESULT: {'PASS' if passed == len(outcomes) else 'FAIL'} — {passed}/{len(outcomes)} counterexamples")
    return 0 if passed == len(outcomes) else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="Marguerite design-authority gate (static, deterministic).")
    parser.add_argument("--write-baseline", action="store_true", help="write/ratchet the baseline")
    parser.add_argument("--strict", action="store_true", help="make unmet design targets fail")
    parser.add_argument("--list", action="store_true", help="print hotspots behind the numbers")
    parser.add_argument("--json", action="store_true", help="print machine-readable results")
    parser.add_argument("--self-check", action="store_true", help="run three numeric counterexamples")
    args = parser.parse_args()

    if args.self_check:
        return self_check()

    style_values, style_details = analyze_styles(ROOT)
    text_values, text_details = analyze_text(ROOT)
    raw_values, raw_details = analyze_raw_values(ROOT)
    values = {**style_values, **text_values, **raw_values}

    scope = {
        "css_files": len(list((ROOT / "webui" / "src").rglob("*.css"))),
        "vue_style_files": len([p for p in (ROOT / "webui" / "src").rglob("*.vue")
                                if "<style" in p.read_text(encoding="utf-8", errors="replace")]),
        "rust_files": len(list((ROOT / "core" / "src").rglob("*.rs"))),
        "pyengine_py_files": len(list((ROOT / "pyengine" / "src").rglob("*.py"))),
        "website_css_files": len(list((ROOT / "website").rglob("*.css")))
        if (ROOT / "website").is_dir() else 0,
    }

    scanned = sum(1 for _ in iter_masked_style_sources(ROOT)) + sum(
        1 for _ in iter_code_sources(ROOT)
    )
    print(f"SCANNED={scanned}")

    if args.write_baseline:
        return write_baseline(values, scope)

    baseline = load_baseline()
    if baseline is None:
        print("[FAIL] baseline missing: run `python scripts/check-design-authority.py --write-baseline` first")
        return 1

    results = []
    regressions = 0
    target_misses = 0
    for check in CHECKS:
        cid = check["id"]
        cur = values[cid]
        base = baseline[cid]["baseline"]
        cap = check["cap"]
        unit = check["unit"]
        failed = not better(check["direction"], cur, base)
        contract_note = ""
        if cid == "font_size_levels":
            actual_scale = tuple(style_details.get("font_scale_values", []))
            expected_scale = tuple(sorted(EXPECTED_FONT_SCALE))
            actual_text = "/".join(fmt(v, unit) for v in actual_scale)
            contract_note = f"contract 7 UI + 13 table = 8; actual {actual_text}"
            if actual_scale != expected_scale:
                failed = True
                contract_note = f"font scale contract failed; expected 11/12/13/14/16/19/26/32; actual {actual_text}"
        if failed:
            status = "FAIL"
            regressions += 1
            note = contract_note or "regressed"
        elif cap is not None and not better(check["direction"], cur, cap):
            status = "TARGET"
            target_misses += 1
            note = "target not met"
        else:
            status = "PASS"
            note = contract_note or "ok"
        op = ">=" if check["direction"] == "higher" else "<="
        cap_text = f"target {op} {fmt(cap, unit)}" if cap is not None else "baseline-only"
        line = (f"[{status}] {cid}: {fmt(cur, unit)} "
                f"(baseline {fmt(base, unit)}, {cap_text}) — {note}")
        results.append({"id": cid, "status": status, "value": cur, "baseline": base,
                        "cap": cap, "direction": check["direction"], "note": note})
        print(line)

    if args.list:
        print("\n=== HOTSPOTS ===")
        for title, key in (
            ("raw spacing values", "spacing"),
            ("font sizes (most frequent)", "font_sizes"),
            ("font-size < 11px", "sub_11px"),
            ("font-size unresolved", "font_unresolved"),
            ("undefined font tokens", "undefined_tokens"),
            ("motion > 400ms", "motion"),
            ("breakpoints", "breakpoints"),
            ("modal overlay files", "modal_overlay_files"),
            ("patch archaeology files", "patch_history_files"),
            ("let _ = hotspots", "let_discard_files"),
            ("unwrap hotspots", "unwrap_files"),
            ("silent catch hotspots", "silent_catch_files"),
            ("webui raw font-size", "webui_raw_font_size"),
            ("webui raw radius", "webui_raw_radius"),
            ("webui raw shadow", "webui_raw_shadow"),
            ("webui raw displacement", "webui_raw_motion_displacement"),
            ("webui raw delay", "webui_raw_motion_delay"),
            ("website raw hex", "website_raw_hex"),
            ("website raw font-size", "website_raw_font_size"),
            ("website raw radius", "website_raw_radius"),
            ("website raw shadow", "website_raw_shadow"),
        ):
            print(f"\n-- {title} --")
            items = style_details.get(key) or text_details.get(key) or raw_details.get(key) or []
            if not items:
                print("  (none)")
                continue
            for item in items[:10]:
                print(f"  {item}")

    glass_ok, glass_errors = check_glass_thresholds(ROOT)
    print(
        f"[{'PASS' if glass_ok else 'FAIL'}] glass_threshold_consistency: "
        f"docs ↔ tokens.css " + ("一致" if glass_ok else f"{len(glass_errors)} 处漂移")
    )
    for err in glass_errors:
        print(f"  - {err}")

    failed = regressions > 0 or (args.strict and target_misses > 0) or not glass_ok
    verb = "FAIL" if failed else "PASS"
    print(f"\nRESULT: {verb} — {len(CHECKS) - regressions - target_misses} pass, "
          f"{regressions} regression(s), {target_misses} target(s) unmet, "
          f"glass-thresholds {'ok' if glass_ok else 'drift'}"
          + ("" if not args.strict else " (strict mode)"))
    if target_misses and not args.strict:
        print("NOTE: target misses are not regressions; rerun with --strict to gate them.")

    if args.json:
        print(json.dumps({"scope": scope, "results": results,
                          "regressions": regressions, "target_misses": target_misses},
                         ensure_ascii=False, indent=2))
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
