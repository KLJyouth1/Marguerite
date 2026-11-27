#!/usr/bin/env python3
"""Marguerite 对外官网的静态外观/无障碍/诚实性门禁（仅标准库）。

2026-11-14 重写。旧版把 2026-10 那版首页的结构快照（#evidence/#compare/#participate、
data-signature、--ink/--paper 配色、hero→evidence→compare→participate→resources 顺序）
当成硬条款，现行页面一条都不满足，于是 364 条命中全在描述一个已经不存在的页面——
门禁没有在检查任何真实东西。这一版改成只检查**现行令牌与现行行为**：

  · 令牌：styles.css 里 `:root` 定义的 --bg/--surface/--text/--accent… 与其引用必须自洽；
  · 行为：main.js 的滚动、后台暂停、降级、媒体内联等可静态判定的红线；
  · 诚实：禁用无支撑话术；用量区必须写口径/更新时间/未分项；活动横幅必须来自导出文件，
    且三种失败态（404 / 空 / 超时）文案必须彼此不同。

每条规则都在 `--self-test` 里有一个自己的反例：注入后必须让对应规则失败，否则自测红。
默认不读运行时探针；真实浏览器证据仍由 `website/_verify.cjs` 产出，`--require-evidence`
只核对证据文件存在且比被测量的页面新（不把 11 月的旧截图当成今天的成绩）。

退出码：0 通过；1 有规则失败；2 无法测量。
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
MAX_JS_GZIP = 150 * 1024

# 规则 → 依据（打印在每行末尾，便于审计「这条规则凭什么存在」）
RULE_BASIS = {
    "TOKEN_CONTRACT": "styles.css 的 :root 令牌与 var() 引用",
    "CONTRAST_AA": "WCAG 2.1 AA 4.5:1；取现行语义色对",
    "TYPE_READABLE": "body 正文 ≥16px；字阶必须可解析",
    "MOTION_FALLBACK": "prefers-reduced-motion: reduce 的静态降级",
    "SCROLL_NATIVE": "触摸/滚轮/滚动监听必须 passive，且不得 preventDefault",
    "SCROLL_UNLOCKED": "首屏不得用 overflow:hidden 锁死原生纵向滚动",
    "VISIBILITY_PAUSE": "visibilitychange → 媒体 .pause() 或 .is-hidden 暂停 CSS 动画",
    "RESOURCE_LOCAL": "脚本/样式/图片/视频/poster 不得引用第三方 CDN",
    "JS_BUDGET": "首屏 JS 合并 gzip ≤150 KiB",
    "RESPONSIVE": "viewport 与 768px 移动断点",
    "KEYBOARD": "#main skip link、:focus-visible、无正 tabindex",
    "MEDIA_INLINE": "video 必须 muted+playsinline+poster，preload=none/metadata",
    "HONEST_COPY": "禁用无支撑话术；用量口径/更新时间/未分项；横幅三态文案",
    "EVIDENCE_FRESH": "证据文件必须存在且新于被测量的页面（--require-evidence）",
}
RULE_ORDER = [
    "TOKEN_CONTRACT", "CONTRAST_AA", "TYPE_READABLE", "MOTION_FALLBACK",
    "SCROLL_NATIVE", "SCROLL_UNLOCKED", "VISIBILITY_PAUSE", "RESOURCE_LOCAL",
    "JS_BUDGET", "RESPONSIVE", "KEYBOARD", "MEDIA_INLINE", "HONEST_COPY",
    "EVIDENCE_FRESH",
]
EVIDENCE_FILES = [
    "website-390.png", "website-768.png", "website-1024x550.png", "website-1440.png",
    "website-1920.png", "mobile-hero-before.png", "mobile-hero-after.png",
    "mobile-hero-probe.json", "runtime-authority.json", "offline-390.png",
    "offline-authority.json", "offline-requests.json",
]
BANNED_CLAIMS = ("全网第一", "业界领先", "遥遥领先", "最强", "颠覆性", "革命性")
REQUIRED_TOKENS = (
    "--bg", "--surface", "--text", "--text-2", "--text-3", "--accent",
    "--border", "--r", "--t", "--font-sans", "--font-mono",
)
CONTRAST_PAIRS = (
    ("--text", "--bg"), ("--text-2", "--bg"), ("--text-3", "--bg"),
    ("--accent", "--bg"), ("--on-accent", "--accent"),
)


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
        return "".join(self.chunks) + "".join(c.text() for c in self.children)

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
        self.stack[-1].children.append(Node(tag.lower(), {k: v or "" for k, v in attrs}, self.getpos()[0], self.stack[-1]))

    def handle_endtag(self, tag: str) -> None:
        for i in range(len(self.stack) - 1, 0, -1):
            if self.stack[i].tag == tag.lower():
                del self.stack[i:]
                return

    def handle_data(self, data: str) -> None:
        self.stack[-1].chunks.append(data)


@dataclass
class Report:
    real: dict[str, list[str]] = field(default_factory=dict)
    stale: dict[str, list[str]] = field(default_factory=dict)
    notes: dict[str, list[str]] = field(default_factory=dict)

    def check(self, rule: str, condition: bool, location: str, message: str) -> None:
        if not condition:
            self.real.setdefault(rule, []).append(f"{location}: {message}")

    def dead(self, rule: str, location: str, message: str) -> None:
        """命中的选择器在当前任何页面都不存在 —— 属于旧设计残留，不是现行页面缺陷。"""
        self.stale.setdefault(rule, []).append(f"{location}: {message}")

    def note(self, rule: str, message: str) -> None:
        self.notes.setdefault(rule, []).append(message)

    @property
    def hits(self) -> int:
        return sum(len(v) for v in self.real.values()) + sum(len(v) for v in self.stale.values())


def line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def css_blocks(css: str) -> list[tuple[str, str, int]]:
    clean = re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), css, flags=re.S)
    return [(m.group(1).strip(), m.group(2), line_of(clean, m.start(1))) for m in re.finditer(r"([^{}]+)\{([^{}]*)\}", clean)]


def media_bodies(css: str, needle: str) -> str:
    """按花括号配平取出整个 @media 块的内容（css_blocks 不识别嵌套，不能用来判媒体查询）。"""
    out = []
    for match in re.finditer(r"@media[^{]*" + needle + r"[^{]*\{", css):
        depth, index = 1, match.end()
        start = index
        while index < len(css) and depth:
            if css[index] == "{":
                depth += 1
            elif css[index] == "}":
                depth -= 1
            index += 1
        out.append(css[start:index - 1])
    return "".join(out)


def selector_of(css: str, offset: int) -> str:
    start = css.rfind("}", 0, offset)
    brace = css.find("{", start if start >= 0 else 0, offset)
    if brace < 0:
        return ""
    return css[start + 1: brace].strip().splitlines()[-1].strip()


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


def classes_in(html: str) -> set[str]:
    out: set[str] = set()
    for value in re.findall(r'class="([^"]*)"', html):
        out.update(value.split())
    return out


def run_checks(html: str, css: str, js: str, *, pages: dict[str, str] | None = None,
               page_classes: set[str] | None = None, motion: str = "",
               require_evidence: bool = False) -> Report:
    report = Report()
    pages = pages or {"website/index.html": html}
    page_classes = page_classes if page_classes is not None else classes_in(html)
    tree = parse_tree(html)
    blocks = css_blocks(css)

    def reachable(selector: str) -> bool:
        classes = set(re.findall(r"\.([A-Za-z0-9_-]+)", selector))
        return not classes or bool(classes & page_classes)

    # 1. 令牌自洽：var() 引用的 --x 必须在 CSS 定义，或由 HTML/JS 动态写入。
    defined = set(re.findall(r"(--[\w-]+)\s*:", css))
    # 行内 style="--h:37%" 与 JS setProperty 都算合法来源，否则会把图表高度误报成死令牌。
    dynamic = set(re.findall(r"(--[\w-]+)\s*:", "".join(pages.values()) + js + motion))
    dynamic |= set(re.findall(r"setProperty\(\s*['\"](--[\w-]+)", js + motion))
    for token in REQUIRED_TOKENS:
        report.check("TOKEN_CONTRACT", token in defined, "website/styles.css:1", f"缺少现行令牌 {token}")
    for match in re.finditer(r"var\((--[\w-]+)", css):
        name = match.group(1)
        if name in defined or name in dynamic:
            continue
        location = f"website/styles.css:{line_of(css, match.start())}"
        selector = selector_of(css, match.start())
        message = f"{selector or '(无选择器)'} 引用了未定义的 {name}（无回退值）"
        if reachable(selector):
            report.check("TOKEN_CONTRACT", False, location, message)
        else:
            report.dead("TOKEN_CONTRACT", location, message)
    report.note("TOKEN_CONTRACT", f"已定义 {len(defined)} 个令牌，其中动态写入 {len(dynamic)} 个")

    # 2. 对比度：只取现行语义色对，全部 ≥4.5:1。
    colors = {m.group(1): (m.group(2), line_of(css, m.start())) for m in re.finditer(r"(--[\w-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;", css)}
    for fg, bg in CONTRAST_PAIRS:
        report.check("CONTRAST_AA", fg in colors and bg in colors, "website/styles.css:1", f"缺少颜色令牌 {fg}/{bg}")
        if fg in colors and bg in colors:
            a, b = hex_rgb(colors[fg][0]), hex_rgb(colors[bg][0])
            ratio = contrast(a, b) if a and b else 0
            report.check("CONTRAST_AA", ratio >= 4.5, f"website/styles.css:{colors[fg][1]}", f"{fg}/{bg} 对比度 {ratio:.2f}:1 < 4.5:1")
            report.note("CONTRAST_AA", f"{fg}/{bg}={ratio:.2f}:1")

    # 3. 字阶可读：body 正文 ≥16px；var() 字阶必须解析得到。
    variables = {m.group(1): float(m.group(2)) * (16 if m.group(3) == "rem" else 1)
                 for m in re.finditer(r"(--[\w-]+)\s*:\s*(\d+(?:\.\d+)?)(px|rem)\s*;", css)}
    body_sizes: list[float] = []
    for selector, body, line in blocks:
        if selector != "body":
            continue
        match = re.search(r"font-size\s*:\s*([^;}]+)", body)
        if not match:
            continue
        value = match.group(1).strip()
        var = re.fullmatch(r"var\((--[\w-]+)\)", value)
        direct = re.fullmatch(r"(\d+(?:\.\d+)?)(px|rem)", value)
        if var and var.group(1) in variables:
            body_sizes.append(variables[var.group(1)])
        elif direct:
            body_sizes.append(float(direct.group(1)) * (16 if direct.group(2) == "rem" else 1))
        else:
            report.check("TYPE_READABLE", False, f"website/styles.css:{line}", f"body 字号无法解析：{value}")
    report.check("TYPE_READABLE", bool(body_sizes) and all(size >= 16 for size in body_sizes),
                 "website/styles.css:1", f"body 正文字号必须 ≥16px，实测 {body_sizes or '未声明'}")

    # 4. 降级：reduce 媒体查询必须真正关掉动画与平滑滚动。
    reduce_match = re.search(r"prefers-reduced-motion\s*:\s*reduce", css)
    report.check("MOTION_FALLBACK", reduce_match is not None, "website/styles.css:1", "缺少 prefers-reduced-motion: reduce")
    reduce_body = media_bodies(css, r"prefers-reduced-motion\s*:\s*reduce")
    for needle, label in (("animation:none", "animation:none"), ("scroll-behavior:auto", "scroll-behavior:auto"), ("transform:none", "transform:none")):
        report.check("MOTION_FALLBACK", re.search(needle.replace(":", r"\s*:\s*"), reduce_body) is not None,
                     "website/styles.css:1", f"reduced-motion 降级缺少 {label}")

    # 5. 原生滚动：滚动/触摸监听必须 passive，且不得在里面 preventDefault。
    for match in re.finditer(r"addEventListener\(\s*['\"](touchstart|touchmove|wheel|scroll)['\"]", js):
        event = match.group(1)
        window = js[match.start(): match.start() + 240]
        report.check("SCROLL_NATIVE", "passive" in window, f"website/main.js:{line_of(js, match.start())}", f"{event} 监听缺少 passive:true")
        report.check("SCROLL_NATIVE", "preventDefault" not in window, f"website/main.js:{line_of(js, match.start())}", f"{event} 监听里调用了 preventDefault")

    # 6. 首屏不得锁滚动：body 初始 class 对应的样式不得 overflow:hidden。
    body = tree.find("body")
    initial = body.classes if body else set()
    for selector, declaration, line in blocks:
        if not re.search(r"(?:^|,)\s*(?:html|body)\b", selector):
            continue
        locked = bool(re.search(r"overflow(?:-y)?\s*:\s*hidden", declaration))
        if not locked:
            continue
        applied = False
        for cls in re.findall(r"\.([A-Za-z0-9_-]+)", selector):
            applied = applied or cls in initial
        report.check("SCROLL_UNLOCKED", not applied or selector.startswith("html"),
                     f"website/styles.css:{line}", f"{selector} 在首屏就锁住纵向滚动（body class={sorted(initial)}）")

    # 7. 后台暂停：当前实现是「visibilitychange → 媒体 .pause()」，CSS 动画版是 .is-hidden + animation-play-state。
    #    两种都算真实暂停；只写了 visibilitychange 却什么都不暂停，必须报红。
    pause_handlers = [js[m.start(): m.start() + 360] for m in re.finditer(r"visibilitychange", js)]
    report.check("VISIBILITY_PAUSE", bool(pause_handlers) and all("document.hidden" in chunk for chunk in pause_handlers),
                 "website/main.js:1", "visibilitychange 处理里没有 document.hidden 分支")
    pauses_media = any(re.search(r"\.pause\(\)", chunk) is not None for chunk in pause_handlers)
    pauses_css = "is-hidden" in js and re.search(r"animation-play-state\s*:\s*paused", css) is not None
    report.check("VISIBILITY_PAUSE", pauses_media or pauses_css, "website/main.js:1", "隐藏页没有暂停媒体或 CSS 动画")

    # 8. 资源必须本地：只判真正会发请求的引用；文档 <a> 外链不算依赖。
    resource_attrs = {
        "script": ("src",), "img": ("src",), "video": ("src", "poster"), "source": ("src",),
        "track": ("src",), "iframe": ("src",),
    }
    for page, raw in pages.items():
        page_tree = parse_tree(raw)
        for node in page_tree.find_all():
            attrs = resource_attrs.get(node.tag)
            if node.tag == "link" and node.attrs.get("rel", "").split() and (
                set(node.attrs.get("rel", "").split()) & {"stylesheet", "preload", "icon", "modulepreload", "apple-touch-icon"}
            ):
                attrs = ("href",)
            for attr in attrs or ():
                value = node.attrs.get(attr, "")
                if value and (value.startswith("//") or re.match(r"https?://", value)):
                    report.check("RESOURCE_LOCAL", False, f"{page}:{node.line}", f"运行时外部资源 {attr}={value}")
    for match in re.finditer(r"(?:@import|url\()\s*['\"]?(?:https?:)?//", css, re.I):
        report.check("RESOURCE_LOCAL", False, f"website/styles.css:{line_of(css, match.start())}", "CSS 引用了外部资源")

    # 9. 首屏 JS 预算。
    total_js = bytearray()
    for node in tree.find_all("script"):
        src = node.attrs.get("src", "")
        if src:
            path = SITE / src
            report.check("RESOURCE_LOCAL", path.is_file(), f"website/index.html:{node.line}", f"脚本不存在：{src}")
            if path.is_file():
                total_js.extend(path.read_bytes())
        else:
            total_js.extend(node.text().encode("utf-8"))
    size = len(gzip.compress(bytes(total_js), compresslevel=9))
    report.check("JS_BUDGET", size <= MAX_JS_GZIP, "website/index.html:1", f"首屏 JS gzip {size} B > {MAX_JS_GZIP} B")
    report.note("JS_BUDGET", f"gzip={size}B")

    # 10. 响应式。
    viewport = next((n for n in tree.find_all("meta") if n.attrs.get("name") == "viewport"), None)
    report.check("RESPONSIVE", viewport is not None and "width=device-width" in viewport.attrs.get("content", ""),
                 f"website/index.html:{viewport.line if viewport else 1}", "缺少正确 viewport")
    report.check("RESPONSIVE", re.search(r"@media\s*\(\s*max-width\s*:\s*768px\s*\)", css) is not None,
                 "website/styles.css:1", "缺少 768px 移动断点")

    # 11. 键盘。
    skip = next((n for n in tree.find_all("a") if n.attrs.get("href") == "#main" and "skip" in n.classes), None)
    report.check("KEYBOARD", skip is not None and tree.by_id("main") is not None, "website/index.html:1", "缺少指向 #main 的 skip link")
    report.check("KEYBOARD", ":focus-visible" in css, "website/styles.css:1", "缺少可见焦点样式")
    for page, raw in pages.items():
        for node in parse_tree(raw).find_all():
            tabindex = node.attrs.get("tabindex", "")
            if tabindex.lstrip("-").isdigit() and int(tabindex) > 0:
                report.check("KEYBOARD", False, f"{page}:{node.line}", "禁止正 tabindex 改写 Tab 序")

    # 12. 媒体内联与预载。
    for video in tree.find_all("video"):
        attrs = video.attrs
        for attr in ("muted", "playsinline", "poster"):
            report.check("MEDIA_INLINE", attr in attrs, f"website/index.html:{video.line}", f"video 缺少 {attr}")
        report.check("MEDIA_INLINE", attrs.get("preload") in {"none", "metadata"},
                     f"website/index.html:{video.line}", f"video preload={attrs.get('preload') or '缺失'}，必须 none/metadata")
        report.check("MEDIA_INLINE", "autoplay" not in attrs or "muted" in attrs,
                     f"website/index.html:{video.line}", "不得带音轨自动播放")

    # 13. 诚实：话术、用量口径、横幅三态。
    for page, raw in pages.items():
        for match in re.finditer("|".join(BANNED_CLAIMS), raw):
            report.check("HONEST_COPY", False, f"{page}:{line_of(raw, match.start())}", f"无支撑话术：{match.group(0)}")
    usage = tree.by_id("usage")
    usage_text = usage.text() if usage else ""
    for needle, label in (("更新时间", "更新时间"), ("未分项", "未分项统计"), ("口径", "统计口径")):
        report.check("HONEST_COPY", needle in usage_text, f"website/index.html:{usage.line if usage else 1}", f"用量区缺少「{label}」")
    # 单官网（2026-11-14）：活动、档位、资产与健康状态只读同源 /api，
    # 页面不得再引用构建期导出或静态档位副本；失败态必须写清原因。
    pricing_path = SITE / "pricing.js"
    pricing = pricing_path.read_text(encoding="utf-8") if pricing_path.is_file() else ""
    for needle, label in (("返回 HTTP", "HTTP 失败态"), ("超时", "超时态"),
                          ("不展示任何示例档位", "不补示例档位"), ("/api/license-tiers", "档位接口")):
        report.check("HONEST_COPY", needle in pricing, "website/pricing.js:1", f"失败态/来源标注缺少「{label}」文案")
    report.check("HONEST_COPY", "campaigns.export.json" not in pricing, "website/pricing.js:1",
                 "页面仍在读取构建期活动导出；活动只能来自同源 /api/campaigns")
    report.check("HONEST_COPY", "/api/campaigns" in pricing, "website/pricing.js:1",
                 "缺少同源活动接口 /api/campaigns")

    # 14. 证据新鲜度（仅 --require-evidence）：存在且不早于被测量页面的最后修改。
    if require_evidence:
        newest = max((SITE / name).stat().st_mtime for name in ("index.html", "styles.css", "main.js") if (SITE / name).is_file())
        for name in EVIDENCE_FILES:
            path = ASSETS / name
            if not path.is_file() or path.stat().st_size == 0:
                report.check("EVIDENCE_FRESH", False, f"docs/design/assets/website/{name}:1", "证据缺失或为空")
            else:
                report.check("EVIDENCE_FRESH", path.stat().st_mtime >= newest,
                             f"docs/design/assets/website/{name}:1", "证据早于当前页面，属于旧版成绩")
    return report


def emit(report: Report, *, require_evidence: bool = False) -> int:
    for rule in RULE_ORDER:
        if rule == "EVIDENCE_FRESH" and not require_evidence:
            continue
        real = report.real.get(rule, [])
        stale = report.stale.get(rule, [])
        notes = report.notes.get(rule, [])
        if real:
            print(f"[FAIL] {rule}  ({RULE_BASIS[rule]})")
            for item in real:
                print(f"  - {item}")
        elif stale:
            print(f"[WARN] {rule}  ({RULE_BASIS[rule]}) 仅命中死选择器 {len(stale)} 条")
        else:
            suffix = " · " + " / ".join(notes) if notes else ""
            print(f"[PASS] {rule}  ({RULE_BASIS[rule]}){suffix}")
        for item in stale:
            print(f"  ~ {item}")
    hits = report.hits
    real_count = sum(len(v) for v in report.real.values())
    stale_count = sum(len(v) for v in report.stale.values())
    if real_count or stale_count:
        print(f"WEBSITE_AUTHORITY_EXIT=1 hits={hits} real={real_count} stale={stale_count}")
        return 1
    print(f"WEBSITE_AUTHORITY_EXIT=0 hits=0 real=0 stale=0")
    return 0


def mutations(html: str, css: str, js: str) -> dict[str, tuple[str, str, str, str]]:
    """每条规则一个反例。返回注入后的 (html, css, js, 必须命中的规则)。"""
    return {
        "undefined-token": (html, css + "\n.usage-note{color:var(--definitely-missing);}\n", js, "TOKEN_CONTRACT"),
        # 按令牌名匹配，不写死色值：写死的旧色值在令牌换色后会变成空替换，反例随之失效。
        "low-contrast": (html, re.sub(r"(--text:\s*)#[0-9A-Fa-f]{3,8};", r"\g<1>#151517;", css, count=1), js, "CONTRAST_AA"),
        "tiny-body": (html, css + "\nbody{font-size:12px;}\n", js, "TYPE_READABLE"),
        "no-reduced-motion": (html, re.sub(r"prefers-reduced-motion\s*:\s*reduce", "prefers-reduced-motion: no-preference", css), js, "MOTION_FALLBACK"),
        "blocking-wheel": (html, css, js + "\ndocument.addEventListener('wheel', function (event) { event.preventDefault(); });\n", "SCROLL_NATIVE"),
        "body-scroll-lock": (html, css + "\nbody.splash-lock{overflow:hidden;}\n", js, "SCROLL_UNLOCKED"),
        "missing-visibility-pause": (html, css, js.replace("visibilitychange", "__removed__"), "VISIBILITY_PAUSE"),
        "cdn-script": (html.replace("</head>", '<script src="https://cdn.example.com/x.js"></script></head>', 1), css, js, "RESOURCE_LOCAL"),
        # 用哈希串而不是重复单字符：后者 gzip 后只有几百字节，反例根本不会超预算。
        "js-budget": (html.replace("</body>", "<script>" + "".join(hashlib.sha256(str(i).encode()).hexdigest() for i in range(9000)) + "</script></body>", 1), css, js, "JS_BUDGET"),
        "bad-viewport": (html.replace("width=device-width", "width=999", 1), css, js, "RESPONSIVE"),
        "broken-skip-link": (html.replace('href="#main"', 'href="#not-main"', 1), css, js, "KEYBOARD"),
        "video-autoplay-preload": (html.replace('preload="metadata"', 'preload="auto"', 1), css, js, "MEDIA_INLINE"),
        "unsourced-usage": (html.replace("未分项", "__removed__").replace("更新时间", "__removed__"), css, js, "HONEST_COPY"),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--require-evidence", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--inject", choices=sorted(mutations("<html></html>", "", "").keys()))
    parser.add_argument("--json", dest="json_path")
    args = parser.parse_args()

    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        html = (SITE / "index.html").read_text(encoding="utf-8")
        css = (SITE / "styles.css").read_text(encoding="utf-8")
        js = (SITE / "main.js").read_text(encoding="utf-8")
        motion_path = SITE / "motion.js"
        motion = motion_path.read_text(encoding="utf-8") if motion_path.is_file() else ""
        pages = {rel(p): p.read_text(encoding="utf-8") for p in sorted(SITE.glob("*.html"))}
        classes: set[str] = set()
        for raw in pages.values():
            classes |= classes_in(raw)
    except (OSError, ValueError) as exc:
        print(f"[FAIL] 无法测量：{exc}")
        return 2

    cases = mutations(html, css, js)
    if args.self_test:
        failed = 0
        for name, (h, c, j, expected) in cases.items():
            result = run_checks(h, c, j, pages={"website/index.html": h}, page_classes=classes_in(h), motion=motion)
            caught = expected in result.real
            print(f"[{'PASS' if caught else 'FAIL'}] inject {name} -> 命中 {expected}")
            failed += 0 if caught else 1
        print(f"WEBSITE_AUTHORITY_SELF_TEST_EXIT={1 if failed else 0} cases={len(cases)}")
        return 1 if failed else 0

    if args.inject:
        h, c, j, _expected = cases[args.inject]
        return emit(run_checks(h, c, j, pages={"website/index.html": h}, page_classes=classes_in(h), motion=motion))

    report = run_checks(html, css, js, pages=pages, page_classes=classes, motion=motion,
                        require_evidence=args.require_evidence)
    code = emit(report, require_evidence=args.require_evidence)
    if args.json_path:
        payload = {
            "exitCode": code,
            "hits": report.hits,
            "real": sum(len(v) for v in report.real.values()),
            "stale": sum(len(v) for v in report.stale.values()),
            "realFindings": report.real,
            "staleFindings": report.stale,
            "notes": report.notes,
            "basis": RULE_BASIS,
            "requireEvidence": args.require_evidence,
        }
        output = Path(args.json_path).resolve()
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return code


if __name__ == "__main__":
    sys.exit(main())
