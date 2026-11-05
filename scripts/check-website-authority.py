#!/usr/bin/env python3
"""Marguerite 对外官网的静态外观/移动开屏门禁（仅标准库）。

默认检查 website/{index.html,styles.css,main.js}；--require-evidence 额外核对
三档截图与真实浏览器探针。--self-test 注入六类移动端反例并确认每一类都会失败。
退出码：0 通过；1 有规则失败；2 无法测量。所有失败都带 file:line。
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
import sys
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path
from typing import Iterable

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
ASSETS = ROOT / "docs" / "design" / "assets" / "website"
MAX_LCP_MS = 2500
MAX_CLS = 0.1
RULE_ORDER = [
    "STRUCTURE_ORIGINAL", "HERO_NO_TEMPLATE", "TYPE_SCALE", "CONTRAST_AA",
    "MOTION_BUDGET", "LOCAL_ONLY", "JS_BUDGET", "RESPONSIVE_STATIC",
    "KEYBOARD", "REAL_ASSETS", "IA_ORDER", "CLAIMS", "VIDEO_INLINE",
    "NO_SCROLL_LOCK", "NATIVE_SCROLL", "MOTION_FALLBACK", "VISIBILITY_PAUSE",
    "INTRO_EXIT", "MOBILE_PROBE", "OFFLINE_PROBE", "EVIDENCE_FILES",
]


@dataclass
class Node:
    tag: str
    attrs: dict[str, str]
    line: int
    parent: "Node | None" = None
    children: list["Node"] = field(default_factory=list)
    chunks: list[str] = field(default_factory=list)

    def walk(self) -> Iterable["Node"]:
        yield self
        for child in self.children:
            yield from child.walk()

    def find_all(self, tag: str | None = None) -> list["Node"]:
        return [n for n in self.walk() if tag is None or n.tag == tag]

    def find(self, tag: str) -> "Node | None":
        return next((n for n in self.walk() if n.tag == tag), None)

    def by_id(self, value: str) -> "Node | None":
        return next((n for n in self.walk() if n.attrs.get("id") == value), None)

    def text(self) -> str:
        own = "".join(self.chunks)
        return own + "".join(c.text() for c in self.children)

    @property
    def classes(self) -> set[str]:
        return set(self.attrs.get("class", "").split())


class TreeParser(HTMLParser):
    VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.root = Node("document", {}, 1)
        self.stack = [self.root]

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        node = Node(tag.lower(), {k: v or "" for k, v in attrs}, self.getpos()[0], self.stack[-1])
        self.stack[-1].children.append(node)
        if tag.lower() not in self.VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        node = Node(tag.lower(), {k: v or "" for k, v in attrs}, self.getpos()[0], self.stack[-1])
        self.stack[-1].children.append(node)

    def handle_endtag(self, tag: str) -> None:
        for i in range(len(self.stack) - 1, 0, -1):
            if self.stack[i].tag == tag.lower():
                del self.stack[i:]
                return

    def handle_data(self, data: str) -> None:
        self.stack[-1].chunks.append(data)


@dataclass
class Report:
    failures: dict[str, list[str]] = field(default_factory=dict)
    notes: dict[str, list[str]] = field(default_factory=dict)

    def check(self, rule: str, condition: bool, location: str, message: str) -> None:
        if not condition:
            self.failures.setdefault(rule, []).append(f"{location}: {message}")

    def note(self, rule: str, message: str) -> None:
        self.notes.setdefault(rule, []).append(message)


def line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def css_blocks(css: str) -> list[tuple[str, str, int]]:
    clean = re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), css, flags=re.S)
    return [(m.group(1).strip(), m.group(2), line_of(clean, m.start(1)))
            for m in re.finditer(r"([^{}]+)\{([^{}]*)\}", clean)]


def parse_tree(html: str) -> Node:
    parser = TreeParser()
    parser.feed(html)
    return parser.root


def hex_rgb(value: str) -> tuple[int, int, int] | None:
    if not re.fullmatch(r"#[0-9a-fA-F]{6}", value):
        return None
    return tuple(int(value[i:i + 2], 16) for i in (1, 3, 5))  # type: ignore[return-value]


def luminance(rgb: tuple[int, int, int]) -> float:
    vals = []
    for channel in rgb:
        v = channel / 255
        vals.append(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4)
    return vals[0] * 0.2126 + vals[1] * 0.7152 + vals[2] * 0.0722


def contrast(a: tuple[int, int, int], b: tuple[int, int, int]) -> float:
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def evaluate_mobile_probe(data: dict, report: Report) -> None:
    viewports = {str(v.get("name")): v for v in data.get("viewports", []) if isinstance(v, dict)}
    for name in ("390", "768", "1024x550", "1440", "1920"):
        item = viewports.get(name)
        report.check("MOBILE_PROBE", item is not None, "docs/design/assets/website/runtime-authority.json:1", f"缺少 {name}px 实测")
        if not item:
            continue
        report.check("MOBILE_PROBE", not item.get("overflowX"), f"docs/design/assets/website/runtime-authority.json:1", f"{name}px 有横向滚动")
        report.check("MOBILE_PROBE", float(item.get("lcpMs", 99999)) <= MAX_LCP_MS, f"docs/design/assets/website/runtime-authority.json:1", f"{name}px LCP > {MAX_LCP_MS}ms")
        report.check("MOBILE_PROBE", float(item.get("cls", 9)) <= MAX_CLS, f"docs/design/assets/website/runtime-authority.json:1", f"{name}px CLS > {MAX_CLS}")
        report.check("MOBILE_PROBE", not item.get("consoleErrors"), f"docs/design/assets/website/runtime-authority.json:1", f"{name}px 有控制台错误")
    mobile = data.get("mobileHero", {})
    loc = "docs/design/assets/website/mobile-hero-probe.json:1"
    report.check("MOBILE_PROBE", float(mobile.get("interactiveMs", 99999)) <= MAX_LCP_MS, loc, f"390×844 / 4x CPU 首屏可交互 > {MAX_LCP_MS}ms")
    report.check("MOBILE_PROBE", int(mobile.get("scrollDelta", 0)) > 100, loc, "真实滚动手势未让 scrollTop 变化超过 100px")
    report.check("MOBILE_PROBE", mobile.get("introExited") is True, loc, "首次手势后开屏未退出")
    report.check("MOBILE_PROBE", mobile.get("touchAction") != "none", loc, "开屏 touch-action:none")
    report.check("MOBILE_PROBE", not mobile.get("consoleErrors"), loc, "移动端有控制台错误")


def evaluate_offline_probe(data: dict, report: Report) -> None:
    loc = "docs/design/assets/website/offline-authority.json:1"
    requests = data.get("requests", [])
    report.check("OFFLINE_PROBE", data.get("offline") is True, loc, "探针未处于浏览器 offline 模式")
    report.check("OFFLINE_PROBE", bool(requests), loc, "离线请求清单为空，无法证明页面真实加载")
    report.check("OFFLINE_PROBE", all(str(item.get("url", "")).startswith("file:") for item in requests), loc, "请求清单含非本地文件")
    report.check("OFFLINE_PROBE", not data.get("externalRequests"), loc, "离线模式出现外部请求")
    assets = data.get("localAssets", {})
    report.check("OFFLINE_PROBE", assets.get("logoLoaded") is True, loc, "本地 logo 未成功加载")
    report.check("OFFLINE_PROBE", assets.get("localFontFallback") is True, loc, "本地字体兜底未生效")
    report.check("OFFLINE_PROBE", int(assets.get("fontRequests", -1)) == 0, loc, "存在外部字体请求")
    report.check("OFFLINE_PROBE", data.get("introInitiallyPresent") is True and data.get("introExited") is True, loc, "离线开屏未正常出现并退出")
    report.check("OFFLINE_PROBE", float(data.get("interactiveMs", 99999)) <= MAX_LCP_MS, loc, "离线首屏可交互超过预算")
    report.check("OFFLINE_PROBE", float(data.get("lcpMs", 99999)) <= MAX_LCP_MS, loc, "离线 LCP 超过预算")
    report.check("OFFLINE_PROBE", float(data.get("cls", 9)) <= MAX_CLS, loc, "离线 CLS 超过预算")
    report.check("OFFLINE_PROBE", not data.get("overflowX") and not data.get("consoleErrors"), loc, "离线页面溢出或控制台报错")


def run_checks(html: str, css: str, js: str, *, require_evidence: bool = False,
               runtime_data: dict | None = None, offline_data: dict | None = None) -> Report:
    report = Report()
    tree = parse_tree(html)
    html_node = tree.find("html")
    main = tree.by_id("main")
    hero = next((n for n in tree.find_all("section") if "hero" in n.classes), None)

    # 1. 三个签名必须同时有语义和结构，单纯写 data-signature 不算通过。
    signatures = [n for n in tree.find_all() if n.attrs.get("data-signature")]
    report.check("STRUCTURE_ORIGINAL", len(signatures) >= 3, "website/index.html:1", "原创结构签名少于 3 处")
    report.check("STRUCTURE_ORIGINAL", hero is not None and hero.attrs.get("data-signature") == "rebuttal-receipt",
                 f"website/index.html:{hero.line if hero else 1}", "首屏缺少可反驳收据结构")
    evidence = tree.by_id("evidence")
    compare = tree.by_id("compare")
    evidence_rows = [] if evidence is None else [n for n in evidence.find_all("article") if "evidence-row" in n.classes]
    report.check("STRUCTURE_ORIGINAL", evidence is not None and evidence.attrs.get("data-signature") == "evidence-ledger" and len(evidence_rows) >= 3,
                 f"website/index.html:{evidence.line if evidence else 1}", "证据墙不是至少三行的审计台账")
    missing_rows = [] if compare is None else [n for n in compare.find_all("tr") if n.attrs.get("data-status") == "missing"]
    report.check("STRUCTURE_ORIGINAL", compare is not None and compare.attrs.get("data-signature") == "honest-matrix" and len(missing_rows) >= 1,
                 f"website/index.html:{compare.line if compare else 1}", "诚实对照缺少‘未做到’行")

    if hero is None:
        report.check("HERO_NO_TEMPLATE", False, "website/index.html:1", "缺少 hero")
    else:
        hero_cards = [n for n in hero.find_all() if any("card" in c for c in n.classes)]
        report.check("HERO_NO_TEMPLATE", len(hero_cards) <= 1, f"website/index.html:{hero.line}", f"hero 卡片数为 {len(hero_cards)} (>1)")
        report.check("HERO_NO_TEMPLATE", len(hero.find_all("h1")) == 1, f"website/index.html:{hero.line}", "hero 必须有且只有一个 h1")
    for match in re.finditer(r"(?:linear|radial)-gradient\s*\(", css, re.I):
        report.check("HERO_NO_TEMPLATE", False, f"website/styles.css:{line_of(css, match.start())}", "禁止使用模板化渐变/AI 光斑")
    for match in re.finditer(r"全网第一|业界领先|遥遥领先|最强|颠覆性|革命性", html):
        report.check("CLAIMS", False, f"website/index.html:{line_of(html, match.start())}", f"无支撑话术：{match.group(0)}")

    # 2. 六级字阶；body 正文实际解析值必须 >=16px。
    variables: dict[str, tuple[float, int]] = {}
    for match in re.finditer(r"(--[\w-]+)\s*:\s*(\d+(?:\.\d+)?)(px|rem)\s*;", css):
        variables[match.group(1)] = (float(match.group(2)) * (16 if match.group(3) == "rem" else 1), line_of(css, match.start()))
    font_values: set[float] = set()
    for match in re.finditer(r"font-size\s*:\s*([^;}]+)", css):
        value = match.group(1).strip()
        resolved: float | None = None
        var = re.fullmatch(r"var\((--[\w-]+)\)", value)
        direct = re.fullmatch(r"(\d+(?:\.\d+)?)(px|rem)", value)
        if var and var.group(1) in variables:
            resolved = variables[var.group(1)][0]
        elif direct:
            resolved = float(direct.group(1)) * (16 if direct.group(2) == "rem" else 1)
        if resolved is None:
            report.check("TYPE_SCALE", False, f"website/styles.css:{line_of(css, match.start())}", f"无法归一字阶：{value}")
        else:
            font_values.add(resolved)
    report.check("TYPE_SCALE", 0 < len(font_values) <= 6, "website/styles.css:1", f"全站字阶为 {len(font_values)} 级：{sorted(font_values)}")
    body_blocks = [(sel, body, line) for sel, body, line in css_blocks(css) if sel == "body"]
    body_size_ok = False
    for _sel, body, _line in body_blocks:
        match = re.search(r"font-size\s*:\s*([^;}]+)", body)
        if not match:
            continue
        value = match.group(1).strip()
        var = re.fullmatch(r"var\((--[\w-]+)\)", value)
        direct = re.fullmatch(r"(\d+(?:\.\d+)?)(px|rem)", value)
        size = variables.get(var.group(1), (0, 0))[0] if var else (float(direct.group(1)) * (16 if direct.group(2) == "rem" else 1) if direct else 0)
        body_size_ok = body_size_ok or size >= 16
    report.check("TYPE_SCALE", body_size_ok, "website/styles.css:1", "body 正文字号小于 16px 或无法解析")
    report.note("TYPE_SCALE", f"字阶 {sorted(font_values)}")

    # 3. 颜色只检查真实使用的前景/背景组合，全部需 WCAG AA 正文对比度。
    colors = {m.group(1): (m.group(2), line_of(css, m.start())) for m in re.finditer(r"(--[\w-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;", css)}
    for fg, bg in (("--ink", "--paper"), ("--muted", "--paper"), ("--accent", "--paper"), ("--paper", "--ink"), ("--paper", "--accent"), ("--dark-muted", "--ink")):
        report.check("CONTRAST_AA", fg in colors and bg in colors, "website/styles.css:1", f"缺少颜色 token {fg}/{bg}")
        if fg in colors and bg in colors:
            a, b = hex_rgb(colors[fg][0]), hex_rgb(colors[bg][0])
            ratio = contrast(a, b) if a and b else 0
            report.check("CONTRAST_AA", ratio >= 4.5, f"website/styles.css:{colors[fg][1]}", f"{fg}/{bg} 对比度 {ratio:.2f}:1 < 4.5:1")
            report.note("CONTRAST_AA", f"{fg}/{bg}={ratio:.2f}:1")

    # 4. 动效分段预算与 reduced-motion。
    for match in re.finditer(r"(?:transition|animation)(?:-duration)?\s*:[^;}]+", css):
        for duration in re.finditer(r"(\d*\.?\d+)(ms|s)\b", match.group(0)):
            ms = float(duration.group(1)) * (1000 if duration.group(2) == "s" else 1)
            report.check("MOTION_BUDGET", ms <= 400, f"website/styles.css:{line_of(css, match.start() + duration.start())}", f"单段动效 {ms:g}ms > 400ms")
    report.check("MOTION_FALLBACK", "prefers-reduced-motion: reduce" in css, "website/styles.css:1", "缺少 reduced-motion 媒体查询")
    for needle in ("animation: none", "transition: none", "scroll-behavior: auto"):
        report.check("MOTION_FALLBACK", needle in css, "website/styles.css:1", f"reduced-motion 降级缺少 `{needle}`")
    for needle in ("hardwareConcurrency", "deviceMemory", "saveData", "intro--static", "max-width: 760px"):
        report.check("MOTION_FALLBACK", needle in js or needle in css, "website/main.js:1", f"低端机/移动端静态首帧降级缺少 {needle}")

    # 5. 本地资源与首屏 JS gzip 预算。
    total_js = bytearray()
    for node in tree.find_all("script"):
        src = node.attrs.get("src", "")
        if src:
            path = SITE / src
            report.check("LOCAL_ONLY", path.is_file(), f"website/index.html:{node.line}", f"脚本不存在：{src}")
            if path.is_file():
                total_js.extend(path.read_bytes())
        else:
            total_js.extend(node.text().encode("utf-8"))
    report.check("JS_BUDGET", len(gzip.compress(bytes(total_js), compresslevel=9)) <= 150 * 1024,
                 "website/index.html:1", f"首屏 JS gzip {len(gzip.compress(bytes(total_js), compresslevel=9))} B > 153600 B")
    report.note("JS_BUDGET", f"gzip={len(gzip.compress(bytes(total_js), compresslevel=9))}B")
    for node in tree.find_all():
        if node.tag not in {"script", "img", "link", "source", "video"}:
            continue
        for attr in ("src", "href", "poster"):
            value = node.attrs.get(attr, "")
            metadata_link = node.tag == "link" and node.attrs.get("rel") in {"canonical", "alternate"}
            if value and not metadata_link and (value.startswith("//") or re.match(r"https?://", value)):
                report.check("LOCAL_ONLY", False, f"website/index.html:{node.line}", f"运行时外部资源 {attr}={value}")
    for match in re.finditer(r"(?:@import|url\()\s*['\"]?(?:https?:)?//", css, re.I):
        report.check("LOCAL_ONLY", False, f"website/styles.css:{line_of(css, match.start())}", "CSS 引用了外部资源")

    # 6. 响应式、键盘和真实素材。
    viewport = next((n for n in tree.find_all("meta") if n.attrs.get("name") == "viewport"), None)
    report.check("RESPONSIVE_STATIC", viewport is not None and "width=device-width" in viewport.attrs.get("content", ""),
                 f"website/index.html:{viewport.line if viewport else 1}", "缺少正确 viewport")
    report.check("RESPONSIVE_STATIC", "@media (max-width: 760px)" in css, "website/styles.css:1", "缺少移动端布局断点")
    skip = next((n for n in tree.find_all("a") if n.attrs.get("href") == "#main" and "skip-link" in n.classes), None)
    report.check("KEYBOARD", skip is not None and main is not None, "website/index.html:1", "缺少指向 #main 的 skip link")
    report.check("KEYBOARD", ":focus-visible" in css, "website/styles.css:1", "缺少可见焦点样式")
    for node in tree.find_all():
        tabindex = node.attrs.get("tabindex", "")
        if tabindex and tabindex.lstrip("-").isdigit():
            report.check("KEYBOARD", int(tabindex) <= 0, f"website/index.html:{node.line}", "禁止正 tabindex 改写 Tab 序")
    for image in tree.find_all("img"):
        if image.attrs.get("data-decorative") == "true":
            continue
        source = image.attrs.get("data-source", "")
        src = image.attrs.get("src", "")
        report.check("REAL_ASSETS", bool(source.startswith("artifacts/")), f"website/index.html:{image.line}", "产品截图必须声明 artifacts/ 原始来源")
        report.check("REAL_ASSETS", bool(image.attrs.get("alt", "").strip()), f"website/index.html:{image.line}", "产品截图缺少替代文本")
        report.check("REAL_ASSETS", bool(image.attrs.get("width")) and bool(image.attrs.get("height")), f"website/index.html:{image.line}", "截图必须固定宽高避免 CLS")
        original, copied = ROOT / source, SITE / src
        expected_hash = image.attrs.get("data-source-sha256", "").lower()
        report.check("REAL_ASSETS", re.fullmatch(r"[0-9a-f]{64}", expected_hash) is not None,
                     f"website/index.html:{image.line}", "截图必须钉住 data-source-sha256，供无 artifacts 的 CI 核对")
        if copied.is_file() and expected_hash:
            copied_hash = hashlib.sha256(copied.read_bytes()).hexdigest()
            report.check("REAL_ASSETS", copied_hash == expected_hash,
                         f"website/index.html:{image.line}", f"展示图哈希与固定来源哈希不一致：{src}")
        else:
            report.check("REAL_ASSETS", False, f"website/index.html:{image.line}", f"展示素材缺失：{src}")
        # 本机有 artifacts 时同时核对真原件；CI 不发布 artifacts，使用上面的固定哈希。
        if source and original.is_file() and copied.is_file():
            same = hashlib.sha256(original.read_bytes()).digest() == hashlib.sha256(copied.read_bytes()).digest()
            report.check("REAL_ASSETS", same, f"website/index.html:{image.line}", f"展示图与 {source} 哈希不一致")

    # 7. 信息架构顺序和参与留位。
    section_ids = [n.attrs.get("id", "") for n in (main.children if main else []) if n.tag == "section"]
    expected = ["hero", "evidence", "compare", "participate", "resources"]
    report.check("IA_ORDER", section_ids == expected, f"website/index.html:{main.line if main else 1}", f"主叙事顺序必须为 {expected}，实际 {section_ids}")
    participate = tree.by_id("participate")
    report.check("IA_ORDER", participate is not None and "尚未定稿" in participate.text() and not participate.find("form"),
                 f"website/index.html:{participate.line if participate else 1}", "参与机制必须留位且不得放假表单")
    for row in evidence_rows:
        has_command = bool(row.find("code")) and bool(row.find("a"))
        report.check("CLAIMS", has_command, f"website/index.html:{row.line}", "证据行必须同时给复跑命令/口径与来源链接")

    # 8. 视频如果不存在则主动采用 CSS 开屏；存在则必须具备全部移动安全属性。
    intro = next((n for n in tree.find_all() if "intro" in n.classes), None)
    report.check("VIDEO_INLINE", intro is not None, "website/index.html:1", "缺少开屏静态首帧容器")
    for video in tree.find_all("video"):
        attrs = video.attrs
        for attr in ("muted", "playsinline", "poster"):
            report.check("VIDEO_INLINE", attr in attrs, f"website/index.html:{video.line}", f"video 缺少 {attr}")
        report.check("VIDEO_INLINE", attrs.get("preload") in {"none", "metadata"}, f"website/index.html:{video.line}", "video preload 必须为 none/metadata")
        report.check("VIDEO_INLINE", "autoplay" not in attrs or "muted" in attrs, f"website/index.html:{video.line}", "不得带音轨自动播放")

    # 9. 开屏永不锁滚动，永不接管滚动手势。
    for selector, body, line in css_blocks(css):
        if selector in {"body", "html"} or ".intro" in selector:
            report.check("NO_SCROLL_LOCK", not re.search(r"(?:overflow|overflow-y)\s*:\s*hidden", body), f"website/styles.css:{line}", f"{selector} 锁定纵向滚动")
            report.check("NO_SCROLL_LOCK", not re.search(r"touch-action\s*:\s*none", body), f"website/styles.css:{line}", f"{selector} 禁止触摸手势")
    if intro is not None:
        intro_css = [(sel, body, line) for sel, body, line in css_blocks(css) if sel == ".intro"]
        pointer_ok = any("pointer-events:none" in body.replace(" ", "") for _sel, body, _line in intro_css)
        report.check("NO_SCROLL_LOCK", pointer_ok, f"website/index.html:{intro.line}", "全屏开屏必须 pointer-events:none，让首次手势直达正文")
        report.check("NO_SCROLL_LOCK", "aria-modal" not in intro.attrs and intro.attrs.get("role") != "dialog", f"website/index.html:{intro.line}", "开屏不得伪装模态对话框")
    report.check("NATIVE_SCROLL", "preventDefault(" not in js, "website/main.js:1", "禁止 preventDefault 拦截原生输入/滚动")
    for needle in ("scrollIntoView(", "scrollTo(", "scrollBy("):
        report.check("NATIVE_SCROLL", needle not in js, "website/main.js:1", f"禁止脚本驱动滚动：{needle}")
    for event in ("touchstart", "wheel"):
        pattern = rf"addEventListener\(\s*['\"]{event}['\"][\s\S]{{0,180}}?passive:\s*true"
        report.check("NATIVE_SCROLL", re.search(pattern, js) is not None, "website/main.js:1", f"{event} 监听必须 passive:true")

    # 10. 页面隐藏暂停；自动退出与首次交互退出都必须真实存在。
    report.check("VISIBILITY_PAUSE", "visibilitychange" in js and "document.hidden" in js, "website/main.js:1", "缺少 visibilitychange 后台暂停")
    report.check("VISIBILITY_PAUSE", "is-hidden" in js and "animation-play-state: paused" in css, "website/main.js:1", "隐藏页未暂停 CSS 动画")
    for event in ("pointerdown", "touchstart", "wheel", "keydown", "scroll"):
        report.check("INTRO_EXIT", f"'{event}'" in js and "dismiss" in js, "website/main.js:1", f"开屏缺少首次 {event} 退出")
    auto = re.search(r"AUTO_EXIT_MS\s*=\s*(\d+)", js)
    report.check("INTRO_EXIT", auto is not None and int(auto.group(1)) <= 2000, "website/main.js:1", "开屏自动退出必须 <=2000ms")
    report.check("INTRO_EXIT", "requestAnimationFrame" in js and "firstFrame" in js and "interactive" in js, "website/main.js:1", "缺少首帧/可交互实测时间点")

    if runtime_data is not None:
        evaluate_mobile_probe(runtime_data, report)
        report.note("MOBILE_PROBE", "五档运行时与移动触摸探针已核对")
    if offline_data is not None:
        evaluate_offline_probe(offline_data, report)
        report.note("OFFLINE_PROBE", "离线请求、开屏与本地资源已核对")
    if require_evidence:
        for name in ("website-390.png", "website-768.png", "website-1024x550.png", "website-1440.png", "website-1920.png", "mobile-hero-before.png", "mobile-hero-after.png", "mobile-hero-probe.json", "runtime-authority.json", "offline-390.png", "offline-authority.json", "offline-requests.json"):
            path = ASSETS / name
            report.check("EVIDENCE_FILES", path.is_file() and path.stat().st_size > 0, f"docs/design/assets/website/{name}:1", "证据缺失或为空")
        if runtime_data is None:
            report.check("MOBILE_PROBE", False, "docs/design/assets/website/runtime-authority.json:1", "最终门禁必须读取真实浏览器探针")
        if offline_data is None:
            report.check("OFFLINE_PROBE", False, "docs/design/assets/website/offline-authority.json:1", "最终门禁必须读取离线探针")
        report.note("EVIDENCE_FILES", "五档截图、开屏前后图、离线请求与原始 JSON 已核对")
    return report


def emit(report: Report) -> int:
    failed = 0
    for rule in RULE_ORDER:
        problems = report.failures.get(rule, [])
        notes = report.notes.get(rule, [])
        if problems:
            failed += len(problems)
            print(f"[FAIL] {rule}")
            for problem in problems:
                print(f"  - {problem}")
        elif notes or rule in report.failures or rule in {
            "STRUCTURE_ORIGINAL", "HERO_NO_TEMPLATE", "TYPE_SCALE", "CONTRAST_AA", "MOTION_BUDGET",
            "LOCAL_ONLY", "JS_BUDGET", "RESPONSIVE_STATIC", "KEYBOARD", "REAL_ASSETS", "IA_ORDER",
            "CLAIMS", "VIDEO_INLINE", "NO_SCROLL_LOCK", "NATIVE_SCROLL", "MOTION_FALLBACK",
            "VISIBILITY_PAUSE", "INTRO_EXIT",
        }:
            suffix = " · " + " / ".join(notes) if notes else ""
            print(f"[PASS] {rule}{suffix}")
    if failed:
        print(f"WEBSITE_AUTHORITY_EXIT=1 failures={failed}")
        return 1
    print("WEBSITE_AUTHORITY_EXIT=0")
    return 0


def mutations(html: str, css: str, js: str, runtime: dict | None) -> dict[str, tuple[str, str, str, dict | None, str]]:
    bad_video = html.replace("</section>", '<video src="assets/video/hero.mp4" autoplay muted preload="auto"></video></section>', 1)
    bad_runtime = {
        "viewports": [{"name": n, "overflowX": False, "lcpMs": 100, "cls": 0, "consoleErrors": []} for n in ("390", "768", "1024x550", "1440", "1920")],
        "mobileHero": {"interactiveMs": 4000, "scrollDelta": 0, "introExited": False, "touchAction": "none", "consoleErrors": []},
    }
    return {
        "video-without-inline": (bad_video, css, js, runtime, "VIDEO_INLINE"),
        "body-scroll-lock": (html, css + "\nbody{overflow:hidden;}\n", js, runtime, "NO_SCROLL_LOCK"),
        "touchmove-prevent-default": (html, css, js + "\ndocument.addEventListener('touchmove',function(e){e.preventDefault();});\n", runtime, "NATIVE_SCROLL"),
        "missing-low-end-fallback": (html, css, js.replace("hardwareConcurrency", "__removed__"), runtime, "MOTION_FALLBACK"),
        "mobile-probe-over-budget": (html, css, js, bad_runtime, "MOBILE_PROBE"),
        "missing-visibility-pause": (html, css, js.replace("visibilitychange", "__removed__"), runtime, "VISIBILITY_PAUSE"),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--require-evidence", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--inject", choices=["video-without-inline", "body-scroll-lock", "touchmove-prevent-default", "missing-low-end-fallback", "mobile-probe-over-budget", "missing-visibility-pause"])
    parser.add_argument("--json", dest="json_path")
    args = parser.parse_args()
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        html = (SITE / "index.html").read_text(encoding="utf-8")
        css = (SITE / "styles.css").read_text(encoding="utf-8")
        js = (SITE / "main.js").read_text(encoding="utf-8")
        runtime_path = ASSETS / "runtime-authority.json"
        runtime = json.loads(runtime_path.read_text(encoding="utf-8")) if runtime_path.is_file() else None
        offline_path = ASSETS / "offline-authority.json"
        offline = json.loads(offline_path.read_text(encoding="utf-8")) if offline_path.is_file() else None
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"[FAIL] 无法测量：{exc}")
        return 2

    cases = mutations(html, css, js, runtime)
    if args.self_test:
        failed = 0
        for name, (h, c, j, r, expected) in cases.items():
            result = run_checks(h, c, j, runtime_data=r)
            caught = expected in result.failures
            print(f"[{'PASS' if caught else 'FAIL'}] inject {name} -> exit 1 ({expected})")
            failed += 0 if caught else 1
        print(f"WEBSITE_AUTHORITY_SELF_TEST_EXIT={1 if failed else 0}")
        return 1 if failed else 0
    if args.inject:
        h, c, j, r, _expected = cases[args.inject]
        return emit(run_checks(h, c, j, runtime_data=r))

    report = run_checks(
        html, css, js,
        require_evidence=args.require_evidence,
        runtime_data=runtime if args.require_evidence else None,
        offline_data=offline if args.require_evidence else None,
    )
    code = emit(report)
    if args.json_path:
        output = Path(args.json_path).resolve()
        payload = {
            "exitCode": code,
            "failures": report.failures,
            "notes": report.notes,
            "requireEvidence": args.require_evidence,
        }
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return code


if __name__ == "__main__":
    sys.exit(main())
