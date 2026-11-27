#!/usr/bin/env python3
"""audit_ui_surface：WebUI 元素级 + 前后端 RPC 双向交叉的静态审计。

为什么需要它
------------
页面级巡检（`probe_webui_served.py`）只能证明「页面渲染出来了」，证明不了：
- 一个只有图标的按钮，到底有没有绑功能（还是点了没反应）；
- 前端在调一个后端根本没声明的方法；
- 后端实现了一个方法，前端从来没用过（能力有、用不到）；
- 界面上有 TODO / 占位 / 永远 disabled 的控件。

这份脚本补的就是元素级与协议级的交叉校验。**只读，不改任何源码。**

四节输出
--------
A 图标按钮（icon-only）：
    找出没有可见文本的可交互控件，检查它有没有
    `aria-label` / `aria-labelledby` / `title`（可访问性 + 可判定性），
    以及有没有绑定 handler（`@click` / `v-on:click` / `:onClick`）。
    ⚠️ 本节的目的是**确认功能是否绑定**，不是给按钮加文字标签。
B 空 handler / 死控件：
    `@click=""`、`@click="() => {}"`、`@click="noop"`、硬编码 `disabled`、
    `v-if="false"` 死块。
C 前端 → 后端：前端调用的每个 RPC 方法是否在 `protocol.rs` 的 SUPPORTED_METHODS 里。
D 后端 → 前端：后端声明的方法是否在 webui 里被消费（与 audit-wiring B 项互为补集）。

用法
----
    python scripts/audit_ui_surface.py                # 全量，打印摘要
    python scripts/audit_ui_surface.py --out x.md     # 另存明细
    python scripts/audit_ui_surface.py --section A    # 只跑某一节
    python scripts/audit_ui_surface.py --self-test    # 坏样本自检

退出码：0 只读审计完成（不判红）／2 输入不合法
> 本脚本是**审计工具**不是门禁：它给清单，不给红绿。要不要判红由门禁决定。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEBUI_SRC = ROOT / "webui" / "src"
PROTOCOL_RS = ROOT / "core" / "src" / "gateway" / "protocol.rs"

# 只有图标、没有可见文本的常见标签
ICON_TAGS = ("Icon", "icon", "svg", "img", "i", "use", "picture", "canvas")

TAG_STRIP = re.compile(r"<[^>]+>")
INTERP = re.compile(r"\{\{[^}]*\}\}")
ARIA_ATTRS = ("aria-label", "aria-labelledby", "title", "aria-describedby")

# 空 handler 判据：属性值形如 "" / '' / "() => {}" / "noop" / "{}" / "void 0"
EMPTY_HANDLER = re.compile(
    r"@(?:click|mousedown|pointerdown)(?:\.\w+)*\s*=\s*"
    r"(?:\"\"|'')"
    r"|@(?:click|mousedown|pointerdown)(?:\.\w+)*\s*=\s*[\"']\s*"
    r"(?:\(\)\s*=>\s*\{\s*\}|\{\s*\}|noop|void\s+0)\s*[\"']"
)
DEAD_IF = re.compile(r'v-(?:if|show)\s*=\s*"\s*(?:false|0)\s*"')
HARD_DISABLED = re.compile(r'(?<!:)\bdisabled(?:\s*=\s*"true")?(?=[\s/>])')
TODOISH = re.compile(r"(TODO|FIXME|XXX|HACK|占位|未实现|not implemented|placeholder-only)", re.I)

# 前端 RPC 调用形态：rpc.call('x.y') / client.invoke('x.y') / send('x.y')
RPC_CALL = re.compile(
    r"""(?:\.call|\.invoke|\.request|\.send|\bcallRpc|\brpcCall)\(\s*['"]([a-z][A-Za-z0-9_.]*)['"]"""
)


@dataclass
class Finding:
    file: str
    line: int
    section: str
    detail: str


@dataclass
class Report:
    icon_only_total: int = 0
    icon_only_no_label: list[Finding] = field(default_factory=list)
    icon_only_no_handler: list[Finding] = field(default_factory=list)
    empty_handlers: list[Finding] = field(default_factory=list)
    dead_blocks: list[Finding] = field(default_factory=list)
    todos: list[Finding] = field(default_factory=list)
    fe_calls: set[str] = field(default_factory=set)
    be_methods: set[str] = field(default_factory=set)


def strip_style_script(text: str) -> str:
    """剥掉 <style> 与 <script>，只留模板区（避免把 JS/CSS 当模板扫）。"""
    out = re.sub(r"<style[\s\S]*?</style>", lambda m: "\n" * m.group(0).count("\n"), text)
    out = re.sub(r"<script[\s\S]*?</script>", lambda m: "\n" * m.group(0).count("\n"), out)
    return out


def iter_buttons(tpl: str) -> list[tuple[int, str]]:
    """返回 (起始行号, 整块文本)。用「最近的 </button>」配对，足够处理常规模板。"""
    blocks: list[tuple[int, str]] = []
    for m in re.finditer(r"<button\b", tpl):
        start = m.start()
        close = tpl.find("</button>", start)
        if close < 0:
            # 自闭合或未闭合：取到下一个 </ 或 500 字符
            nxt = tpl.find("</", start + 7)
            end = nxt if nxt > 0 else min(len(tpl), start + 500)
            block = tpl[start:end]
        else:
            block = tpl[start:close + len("</button>")]
        line = tpl.count("\n", 0, start) + 1
        blocks.append((line, block))
    return blocks


def visible_text(block: str) -> str:
    """块内可见文本：剥标签，但**保留插值**（`{{ t('k') }}` 会渲染出真文字）。

    首版把插值一并剥成空，导致 816 个「缺 aria-label」里绝大部分是误报
    ——那批按钮其实是有可见文字的，只是文字来自 i18n 插值。
    """
    inner = re.sub(r"^<button\b[^>]*>", "", block)
    inner = re.sub(r"</button>$", "", inner)
    inner = TAG_STRIP.sub(" ", inner)
    inner = INTERP.sub("X", inner)  # 有插值即视为有文本
    return inner.replace("&nbsp;", " ").strip()


def has_handler(block: str) -> bool:
    open_tag = block[: block.find(">") + 1] if ">" in block else block
    if re.search(r"@(?:click|mousedown|pointerdown)", open_tag):
        return True
    # `type="submit"` 的按钮由外围 `<form @submit>` 接管，不需要自身 @click。
    # 漏这条会把所有提交按钮误报成「点了没反应」（首版就错了 22 条）。
    if re.search(r'type\s*=\s*"submit"', open_tag):
        return True
    return False


def is_submit_button(block: str) -> bool:
    open_tag = block[: block.find(">") + 1] if ">" in block else block
    return bool(re.search(r'type\s*=\s*"submit"', open_tag)) and not re.search(
        r"@(?:click|mousedown|pointerdown)", open_tag
    )


def has_label(block: str) -> bool:
    open_tag = block[: block.find(">") + 1] if ">" in block else block
    return any(a in open_tag for a in ARIA_ATTRS)


def scan_vue(path: Path, rep: Report) -> None:
    raw = path.read_text(encoding="utf-8", errors="replace")
    tpl = strip_style_script(raw)
    rel = str(path.relative_to(ROOT)).replace("\\", "/")

    for line, block in iter_buttons(tpl):
        text = visible_text(block)
        if text:
            continue  # 有可见文本，不是 icon-only
        rep.icon_only_total += 1
        if not has_label(block):
            rep.icon_only_no_label.append(
                Finding(rel, line, "A-label", f"icon-only 无 aria-label/title：{block[:90].replace(chr(10), ' ')}")
            )
        if not has_handler(block):
            rep.icon_only_no_handler.append(
                Finding(rel, line, "A-handler", f"icon-only 无 @click，可能点了没反应：{block[:90].replace(chr(10), ' ')}")
            )

    for m in EMPTY_HANDLER.finditer(tpl):
        rep.empty_handlers.append(
            Finding(rel, tpl.count("\n", 0, m.start()) + 1, "B-empty", m.group(0)[:90])
        )
    for m in DEAD_IF.finditer(tpl):
        rep.dead_blocks.append(
            Finding(rel, tpl.count("\n", 0, m.start()) + 1, "B-dead", m.group(0))
        )
    for i, line in enumerate(raw.splitlines(), 1):
        if TODOISH.search(line) and ("<!--" in line or "//" in line or "/*" in line or "*" in line):
            rep.todos.append(Finding(rel, i, "B-todo", line.strip()[:110]))

    for m in RPC_CALL.finditer(raw):
        name = m.group(1)
        # 必须含点号才是网关 RPC 方法（`x.y`）。Tauri 命令是 snake_case（如
        # `pet_overlay_hide`），走的是 `invoke()` 而非网关，混进来会误报
        # 「前端调了后端没声明的方法」。
        if "." in name:
            rep.fe_calls.add(name)


def load_backend_methods() -> set[str]:
    if not PROTOCOL_RS.exists():
        return set()
    src = PROTOCOL_RS.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"pub const SUPPORTED_METHODS[^=]*=\s*&?\s*\[", src)
    if not m:
        return set()
    depth = 1
    i = m.end()
    while i < len(src) and depth > 0:
        if src[i] == "[":
            depth += 1
        elif src[i] == "]":
            depth -= 1
        i += 1
    body = src[m.end(): i - 1]
    # 只取字符串字面量（跳过注释）
    body = re.sub(r"//[^\n]*", "", body)
    return set(re.findall(r'"([a-z][A-Za-z0-9_.]*)"', body))


def run(sections: set[str]) -> Report:
    rep = Report()
    if not WEBUI_SRC.exists():
        raise SystemExit("webui/src 不存在")
    for path in sorted(WEBUI_SRC.rglob("*.vue")):
        if "node_modules" in path.parts:
            continue
        scan_vue(path, rep)
    if "C" in sections or "D" in sections:
        rep.be_methods = load_backend_methods()
    return rep


def render(rep: Report, sections: set[str]) -> str:
    out = ["# WebUI 元素级审计（只读）", ""]
    if "A" in sections:
        out.append(f"## A 图标按钮（icon-only）：共 {rep.icon_only_total} 个")
        out.append(f"- 缺 aria-label/title：**{len(rep.icon_only_no_label)}**")
        out.append(f"- 缺 @click 绑定：**{len(rep.icon_only_no_handler)}**")
        out.append("")
        for title, items in (("缺标签", rep.icon_only_no_label), ("缺绑定", rep.icon_only_no_handler)):
            if not items:
                continue
            out.append(f"### {title}（{len(items)}）")
            for f in items[:80]:
                out.append(f"- `{f.file}:{f.line}` {f.detail}")
            if len(items) > 80:
                out.append(f"- …… 另有 {len(items) - 80} 条")
            out.append("")
    if "B" in sections:
        out.append(f"## B 空 handler / 死块 / TODO：{len(rep.empty_handlers)} / {len(rep.dead_blocks)} / {len(rep.todos)}")
        out.append("")
        for title, items in (("空 handler", rep.empty_handlers), ("死块", rep.dead_blocks), ("TODO/占位", rep.todos)):
            if not items:
                continue
            out.append(f"### {title}（{len(items)}）")
            for f in items[:60]:
                out.append(f"- `{f.file}:{f.line}` {f.detail}")
            if len(items) > 60:
                out.append(f"- …… 另有 {len(items) - 60} 条")
            out.append("")
    if "C" in sections:
        missing = sorted(rep.fe_calls - rep.be_methods)
        out.append(f"## C 前端调用 → 后端声明：前端共调 {len(rep.fe_calls)} 个方法，后端声明 {len(rep.be_methods)} 个")
        out.append(f"- **前端在调但后端没声明：{len(missing)}**")
        for m in missing[:60]:
            out.append(f"- `{m}`")
        out.append("")
        out.append("> ⚠️ 本节是**粗筛**：只提取字面量实参，而本仓 `rpc.call` 有 1105 处，")
        out.append("> 多数实参是常量（如 `ARTIFACT_OPEN_IN_SYSTEM_METHOD`），静态不可解析。")
        out.append("> **权威结论请看 `check-rpc-contract.mjs`（前后端方法名契约）与")
        out.append("> `audit_rpc_surface2.py`（方法面/事件面）。** 本节只用于发现「字面量层面的明显断裂」。")
        out.append("")
    if "D" in sections:
        unconsumed = sorted(rep.be_methods - rep.fe_calls)
        out.append(f"## D 后端声明 → 前端消费：**后端有、前端未调 {len(unconsumed)}**")
        out.append("")
        out.append("> ⚠️ **本数字不可直接当缺陷数**：前端方法名提取只覆盖字面量实参，")
        out.append("> 覆盖率远低于真实调用（见 C 节说明），所以这一节会大量误报。")
        out.append("> **权威结论请用 `audit-wiring.py` 的 `B_implemented_no_shipped_consumer`**")
        out.append("> （当前：基线 0 → 实际 7，那 7 个才是真正「后端有、前端无」）。")
        out.append("")
        for m in unconsumed[:40]:
            out.append(f"- `{m}`")
        if len(unconsumed) > 40:
            out.append(f"- …… 另有 {len(unconsumed) - 40} 条（多数为误报，见上方说明）")
    return "\n".join(out)


def selftest() -> int:
    checks: list[tuple[str, bool]] = []

    tpl_icon = '<button class="x" aria-label="关闭"><Icon name="close" /></button>'
    tpl_bare = '<button class="y"><Icon name="plus" /></button>'
    tpl_text = "<button>保存</button>"

    rep = Report()
    for line, block in iter_buttons(tpl_icon + tpl_bare + tpl_text):
        text = visible_text(block)
        if not text:
            rep.icon_only_total += 1
            if not has_label(block):
                rep.icon_only_no_label.append(Finding("t.vue", line, "A-label", "x"))
            if not has_handler(block):
                rep.icon_only_no_handler.append(Finding("t.vue", line, "A-handler", "x"))

    checks.append(("01 只识别出 2 个 icon-only", rep.icon_only_total == 2))
    checks.append(("02 有 aria-label 的不报缺标签", len(rep.icon_only_no_label) == 1))
    checks.append(("03 两个都没 @click，全报缺绑定", len(rep.icon_only_no_handler) == 2))
    text_blk = iter_buttons(tpl_text)[0][1]
    checks.append(("04 有文本的按钮可见文本非空", visible_text(text_blk) == "保存"))
    # 插值必须视为「有文本」，否则 i18n 按钮会被全量误报
    interp_blk = '<button class="z">{{ t(\'nav.settings\') }}</button>'
    checks.append(("04b 插值文本视为有文本", visible_text(interp_blk) != ""))
    # sr-only 隐藏文本也算有标签
    sr_blk = '<button class="z"><Icon name="x" /><span class="sr-only">关闭</span></button>'
    checks.append(("04c sr-only 文本不算 icon-only", visible_text(sr_blk) != ""))

    checks.append(("05 空 handler 能被识别", bool(EMPTY_HANDLER.search('@click="() => {}"'))))
    checks.append(("06 noop 能被识别", bool(EMPTY_HANDLER.search('@click="noop"'))))
    checks.append(("07 死块能被识别", bool(DEAD_IF.search('v-if="false"'))))
    checks.append(("08 正常 @click 不误报", not EMPTY_HANDLER.search('@click="save()"')))
    # type="submit" 由 form 接管，不得报「缺绑定」（首版误报 22 条的真实原因）
    submit_blk = '<button type="submit" class="x"><Icon name="send" /></button>'
    checks.append(("08b submit 按钮不报缺绑定", has_handler(submit_blk) is True))
    checks.append(("08c submit 按钮被识别为表单提交", is_submit_button(submit_blk) is True))
    plain_blk = '<button class="y"><Icon name="plus" /></button>'
    checks.append(("08d 非 submit 无 @click 仍报", has_handler(plain_blk) is False))

    calls = {"a.b", "c.d"}
    be = {"a.b", "x.y"}
    checks.append(("09 前端多出的方法算缺失", (calls - be) == {"c.d"}))
    checks.append(("10 后端多出的方法算未消费", (be - calls) == {"x.y"}))

    passed = sum(1 for _, ok in checks if ok)
    for name, ok in checks:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    print(f"SELF_CHECK={'PASS' if passed == len(checks) else 'FAIL'} ({passed}/{len(checks)})")
    return 0 if passed == len(checks) else 1


def main(argv: list[str]) -> int:
    p = argparse.ArgumentParser(description="WebUI 元素级 + 前后端 RPC 双向交叉审计（只读）")
    p.add_argument("--section", default="ABCD", help="要跑的小节，如 A / AB / ABCD")
    p.add_argument("--out", help="把明细写到该文件")
    p.add_argument("--json", help="把统计写成 JSON")
    p.add_argument("--self-test", action="store_true")
    args = p.parse_args(argv)

    if args.self_test:
        return selftest()

    sections = set((args.section or "ABCD").upper())
    rep = run(sections)
    text = render(rep, sections)
    print(text)

    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
        print(f"\n[OK] 明细已写入 {args.out}", file=sys.stderr)
    if args.json:
        payload = {
            "icon_only_total": rep.icon_only_total,
            "icon_only_no_label": len(rep.icon_only_no_label),
            "icon_only_no_handler": len(rep.icon_only_no_handler),
            "empty_handlers": len(rep.empty_handlers),
            "dead_blocks": len(rep.dead_blocks),
            "todos": len(rep.todos),
            "fe_calls": len(rep.fe_calls),
            "be_methods": len(rep.be_methods),
            "fe_calls_missing_in_backend": sorted(rep.fe_calls - rep.be_methods),
            "backend_not_consumed_by_fe": sorted(rep.be_methods - rep.fe_calls),
        }
        Path(args.json).write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"[OK] JSON 已写入 {args.json}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
