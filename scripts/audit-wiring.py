#!/usr/bin/env python3
"""接线对账（wiring audit）：把「做了但没接通 / 没显示」变成可机械复跑的计数台账。

审计七轴十六项计数（全部只读文件扫描，不跑 cargo）：

  A 幽灵声明    声明在 `SUPPORTED_METHODS`，但 Rust 分派与侧车注册表都找不到实现。
  B 有实现无入口 两侧有实现，但**发运代码**（webui 非测试源）里没有任何字面量消费者。
  C 仅测试消费  有实现，但消费者只出现在测试文件里 —— 判"绿"最容易自欺的一类。
  D 零调用点模块 `core/src` 顶层 `pub mod`，除自身目录外没有任何生产引用（测试已剥离）。

  E1 适配器未注册  `channels/` 下有 `*Channel` 类，但 `gateway/config.py` 没有对应的
                 `type` 默认值，被发现流程静默丢弃。
  E2 有条目无实现  注册表里有 `type`，磁盘上却没有同名模块。
  E3 注册了没上序  已注册的渠道缺席 `channelPlatformOrder.ts`，即在渠道界面里不出现。
  E4 提示键无模块  Markdown 提示表里挂了渠道名，但该渠道适配器不存在。
  E5 零引用适配器  未注册的适配器，除自身文件与 `channels/__init__.py` 外无人引用。

  F1 右栏面板到不了 `region/rail.rs` 有 `RailTab::X => render_x` 渲染臂，但全仓没有任何
                 `rail_tab = RailTab::X` 写入 ⇒ 代码写好、键盘/命令都切不过去。
  F2 侧栏面板到不了 同上，作用于 `region/sidebar.rs` 的 `SlotId::X => render_x` 与
                 `active_sidebar = SlotId::X`。
  F3 子命令无帮助  在 `argv.rs::SUBCOMMANDS` 里登记、`print_subcommand_help` 却没有臂 ⇒
                 `marguerite <cmd> --help` 落进 `_ =>` 分支，报「未知子命令」并 exit 2。
  F4 命令是空壳   TUI `dispatch` 里 `"x" => vec![UiEffect::Render]`（不改任何状态），
                 而 `x` 同时出现在 `name()` 的帮助表里 ⇒ `?`/帮助浮层对用户宣称有此命令。
  F5 浮层打不开   `WorkbenchState` 里声明了 `pub *_open: bool`，全仓（测试已剥离）却没有任何
                 `= true` 写入 ⇒ 浮层字段活着、开关路径死了，用户永远进不去这个界面。

  G1 事件发不出   `EventType` 变体在 `as_str` 线名表里，但 Rust 侧（剥测试、剥注释、剥
                 match 臂模式位）**没有任何构造点** ⇒ 这个推送永远不存在；若 UI 侧还留着
                 读取臂，那就是一块永久空面板。
  G2 推送没人看   有构造点，但按 `gateway/events.rs` 现算的 WS 帧名在 `webui/src` 非测试源里
                 **零字面订阅** ⇒ 事件每轮都发、界面一条都不显示（成立前提：`handleRpcAny`
                 的字面比较链结尾没有 else，不认识的名字是被丢弃而不是被通用渲染）。

A 是硬闸：任何幽灵声明都是「前端 supportsMethod 判 true、打过去没实现」的用户可见缺陷，
基线为 0。锚点同为硬闸（E 轴 3 个 + F 轴 10 个 + G 轴 4 个：8 个字面锚点 + 2 个计算锚点 +
线名表/帧前缀/重命名表/兜底前提绊线）：锚点丢失
意味着闸门被看瞎，按 §8「跳过 ≠ 通过」必须红。其余各项用棘轮（ratchet）判定：只准减不准增，
新增项具名报错。

为什么字面量必须**带引号**才算消费者：`sessions.replay` 这类点分名同样出现在 i18n 键、
注释与文档里；裸子串匹配会把「文案里提过」冒充成「界面用上了」——正是本项目明令禁止的
装饰性接通（见 #75 零调用点控制族、#79/#80 能力宣称漂移）。

退出码不得经管道取；本脚本自带 UTF-8 stdout 重配置（Windows 控制台 cp936，
否则失败原因的中文会按 GBK 落盘变成乱码，见 AGENTS.md §8）。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if hasattr(sys.stderr, "reconfigure"):
        # 失败原因走 stderr；只配 stdout 时 Windows 按 cp936 落盘，读回来是乱码。
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE_REL = os.path.join("scripts", "wiring-baseline.json")

# 零生产调用点但**有意为之**的模块：必须写明理由与解锁条件，否则不豁免（豁免表不是垃圾桶）。
MODULE_ALLOWLIST = {
    "node": "N1 局域网节点闸门：先落凭据/配对，监听器待不变量 #1 局域网例外拍板"
            "（见 docs/plans/2026-11-02-remote-assistant-node.md §N2）",
}

PROTO = os.path.join(ROOT, "core", "src", "gateway", "protocol.rs")
METHODS = os.path.join(ROOT, "core", "src", "gateway", "methods.rs")
GW_DIR = os.path.join(ROOT, "core", "src", "gateway")
PY_GW_DIR = os.path.join(ROOT, "pyengine", "src", "opensquilla", "gateway")
LIB_RS = os.path.join(ROOT, "core", "src", "lib.rs")
CORE_SRC = os.path.join(ROOT, "core", "src")
WEBUI_SRC = os.path.join(ROOT, "webui", "src")
TUI_DIR = os.path.join(ROOT, "core", "src", "tui", "workbench")
CLI_DIR = os.path.join(ROOT, "core", "src", "cli")
ENVELOPE = os.path.join(ROOT, "core", "src", "events", "envelope.rs")
GW_EVENTS = os.path.join(ROOT, "core", "src", "gateway", "events.rs")
RPC_ANY = os.path.join(ROOT, "webui", "src", "composables", "chat",
                       "useChatRpcEventHandlers.ts")
TUI_RS_SRC = os.path.join(ROOT, "tui", "src")
GUI_RS_SRC = os.path.join(ROOT, "gui", "src-tauri", "src")
TEST_FILE = re.compile(r"(\.test\.|\.spec\.|__tests__|/tests/)")


def read(path: str) -> str:
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            return fh.read()
    except OSError:
        return ""


def rs_files(d: str) -> list[str]:
    out = []
    for _r, _dirs, names in os.walk(d):
        out += [os.path.join(_r, n) for n in names if n.endswith(".rs")]
    return sorted(out)


# ── 声明面 ────────────────────────────────────────────────────────────────


def declared_methods() -> list[str]:
    text = read(PROTO)
    marker = "pub const SUPPORTED_METHODS"
    i = text.find(marker)
    if i < 0:
        raise SystemExit("[FAIL] SUPPORTED_METHODS not found in protocol.rs")
    block = text[i:].split("];", 1)[0]
    # 行注释里也写着带引号的前缀（如 `"models.routing."`），不剥掉就是假幽灵声明。
    block = re.sub(r"//[^\n]*", "", block)
    return sorted(set(re.findall(r'"([a-z][a-zA-Z0-9_.]*)"', block)))


# ── 实现面 ────────────────────────────────────────────────────────────────


def rust_implemented() -> set[str]:
    """Rust 分派证据：match 臂、`if method == "x"`、`matches!`、以及四张路由表。"""
    found: set[str] = set()
    for f in rs_files(GW_DIR):
        t = read(f)
        found |= set(re.findall(r'"([a-z][a-zA-Z0-9_.]*)"\s*=>', t))
        found |= set(re.findall(r'method\s*==\s*"([a-z][a-zA-Z0-9_.]*)"', t))
        found |= set(re.findall(r'"([a-z][a-zA-Z0-9_.]*)"\s*\|', t))
        found |= set(re.findall(r'\|\s*"([a-z][a-zA-Z0-9_.]*)"', t))
    # 路由表成员（RUST_OWNED / RUST_FIRST / PY_FIRST / ASYNC_ONLY）本身即分派声明
    tables = read(METHODS)
    for name in ("RUST_OWNED_METHODS", "RUST_FIRST_METHODS", "PY_FIRST_METHODS",
                 "ASYNC_ONLY_METHODS"):
        i = tables.find("static " + name)
        if i < 0:
            continue
        found |= set(re.findall(r'"([a-z][a-zA-Z0-9_.]*)"', tables[i:].split("];", 1)[0]))
    return found


def py_implemented() -> set[str]:
    """侧车证据两面：`@x.method("m")` 注册器（权威）+ `scopes.py` 方法作用域表。

    只认这两处，不认任意 `"a.b":` 字典字面量——后者会把配置默认值表当成实现，
    让「幽灵声明」轴假绿（本项目禁止的正是这种方向的误差）。
    """
    found: set[str] = set()
    if not os.path.isdir(PY_GW_DIR):
        return found
    for f in sorted(os.listdir(PY_GW_DIR)):
        if not f.endswith(".py"):
            continue
        t = read(os.path.join(PY_GW_DIR, f))
        found |= set(re.findall(r'@\w+\.method\(\s*"([a-z][a-zA-Z0-9_.]*)"', t))
        if f == "scopes.py":
            found |= set(re.findall(r'^\s*"([a-z][a-zA-Z0-9_.]*)":', t, re.M))
    return found


# ── 消费面 ────────────────────────────────────────────────────────────────


def webui_corpus() -> tuple[list[tuple[str, str]], list[tuple[str, str]]]:
    ship, test = [], []
    for _r, _dirs, names in os.walk(WEBUI_SRC):
        for n in names:
            if not n.endswith((".vue", ".ts", ".js")):
                continue
            p = os.path.join(_r, n)
            rel = os.path.relpath(p, ROOT).replace("\\", "/")
            t = read(p)
            (test if TEST_FILE.search(rel) else ship).append((rel, t))
    return ship, test


def literal_present(text: str, method: str) -> bool:
    """方法名以**引号字面量**出现才算消费（含反引号模板串与双引号 JSON 键）。"""
    return (f'"{method}"' in text or f"'{method}'" in text or f"`{method}`" in text
            or f'`{method}$' in text)


# ── 轴 E：渠道层（适配器 ↔ 注册 ↔ 界面目录）────────────────────────────────

CH_DIR = os.path.join(ROOT, "pyengine", "src", "opensquilla", "channels")
CH_CONFIG = os.path.join(ROOT, "pyengine", "src", "opensquilla", "gateway", "config.py")
CH_ORDER_TS = os.path.join(ROOT, "webui", "src", "composables", "setup", "channelPlatformOrder.ts")


def channel_layer() -> dict:
    """静态复现 registry.py 的注册判据，找出「有适配器却永不注册」的渠道。

    `discover_channel_names()` 按文件名枚举（扣掉 `_INTERNAL`/`_HIDDEN`），
    `_discover_builtin()` 要求 `gateway/config.py` 里有 `type` 默认值等于模块名的
    `*ChannelEntry`；拿不到就 `return None`，而调用方**只在 ImportError 时打日志**，
    所以 None 是静默的——注册表少一个渠道，没有任何信号。这里把那个静默变成计数。
    """
    reg_src = read(os.path.join(CH_DIR, "registry.py"))

    def container_members(anchor: str, open_ch: str, close_ch: str, member_re: str) -> set[str]:
        """Read the members of the container introduced by `anchor`.

        锚点是**完整赋值前缀**（`_INTERNAL = frozenset(` / `_MARKDOWN_RENDER_HINTS = {`）
        而不是变量名：只按 `NAME = ` 找会在容器类型改名（frozenset → set）时静默读空，
        把「闸门看不见名单」伪装成「名单已清空」。找不到锚点返回空集，由调用方判定。

        先剥行注释再做括号配平：注释里出现括号时，按单个结束符一刀切会把名单截断在
        半句上（本脚本第一版就这么读错了 _INTERNAL，让候选渠道数虚高、E1 假清）。
        """
        i = reg_src.find(anchor)
        if i < 0:
            return set()
        tail = re.sub(r"#[^\n]*", "", reg_src[i:i + 6000])
        open_at = tail.find(open_ch)
        depth, end = 0, open_at
        for k in range(open_at, len(tail)):
            if tail[k] == open_ch:
                depth += 1
            elif tail[k] == close_ch:
                depth -= 1
                if depth == 0:
                    end = k
                    break
        return set(re.findall(member_re, tail[open_at:end], re.M))

    anchors = {
        "_INTERNAL": "_INTERNAL = frozenset(",
        "_HIDDEN": "_HIDDEN = frozenset(",
        "_MARKDOWN_RENDER_HINTS": "_MARKDOWN_RENDER_HINTS = {",
    }
    # 锚点丢失 == 闸门看不见容器内容。它必须红，不能被读成"空集 = 债务已清"。
    missing_anchors = sorted(n for n, a in anchors.items() if a not in reg_src)
    internal = container_members(anchors["_INTERNAL"], "(", ")", r'"([a-z_]+)"')
    hidden = container_members(anchors["_HIDDEN"], "(", ")", r'"([a-z_]+)"')

    modules = set()
    if os.path.isdir(CH_DIR):
        modules = {f[:-3] for f in os.listdir(CH_DIR)
                   if f.endswith(".py") and not f.startswith("_")}
    candidates = sorted(modules - internal - hidden)

    cfg = read(CH_CONFIG)
    registered_types = set(re.findall(r'type:\s*Literal\["([a-z_]+)"\]', cfg))

    unregistered, ghosts = [], []
    for m in candidates:
        has_adapter = bool(re.search(r"^class \w*Channel\b", read(os.path.join(CH_DIR, m + ".py")), re.M))
        if has_adapter and m not in registered_types:
            unregistered.append(m)
    for t in sorted(registered_types - modules):
        ghosts.append(t)

    order_src = read(CH_ORDER_TS)
    ordered = set(re.findall(r"'([a-z_]+)'", order_src))
    not_ordered = sorted((registered_types & set(candidates)) - ordered)

    # E4：提示表键必须是磁盘上真实存在的适配器模块。解析必须与**值**无关——早先按
    # `"x": _PLAIN_TEXT_MARKDOWN_HINT` 匹配，那么改个常量名或给某个渠道换一份不同
    # 措辞，这一轴就会悄悄读空，把"闸门被看瞎"伪装成"债务已清"。
    hint_types = container_members(
        anchors["_MARKDOWN_RENDER_HINTS"], "{", "}", r'^\s+"([a-z_]+)":')
    hint_ghosts = sorted(hint_types - modules)

    # E5：显式隐藏不等于接通。适配器有 `class *Channel` 却在本文件与
    # `channels/__init__.py` 的 re-export 之外没有任何引用 ⇒ 纯死代码，
    # 无论它在不在 `_HIDDEN` 里都必须留在台账上（否则改个名单就能"还清"债务）。
    py_corpus = {}
    for base in (os.path.join(ROOT, "pyengine", "src"), os.path.join(ROOT, "pyengine", "tests")):
        for _r, _dirs, names in os.walk(base):
            for n in names:
                if n.endswith(".py"):
                    p = os.path.join(_r, n)
                    py_corpus[p.replace("\\", "/")] = read(p)
    init_path = os.path.join(CH_DIR, "__init__.py").replace("\\", "/")
    dead_adapters = []
    for m in sorted(modules):
        if m.startswith("_"):
            continue
        src = read(os.path.join(CH_DIR, m + ".py"))
        classes = re.findall(r"^class (\w+Channel)\b", src, re.M)
        if not classes or m in registered_types:
            continue
        own = os.path.join(CH_DIR, m + ".py").replace("\\", "/")
        used = False
        for p, t in py_corpus.items():
            if p in (own, init_path):
                continue
            if any(c in t for c in classes) or f"channels.{m}" in t:
                used = True
                break
        if not used:
            dead_adapters.append(m)

    return {"channel_candidates": len(candidates),
            "channel_registered": sorted(registered_types & set(candidates)),
            "registry_anchors_missing": missing_anchors,
            "registry_anchors_total": len(anchors),
            "E1_adapter_never_registered": unregistered,
            "E2_entry_model_without_module": ghosts,
            "E3_registered_but_not_in_ui_order": not_ordered,
            "E4_markdown_hint_without_module": hint_ghosts,
            "E5_adapter_zero_references": dead_adapters}


# ── 轴 D：core 顶层模块的零生产调用点 ─────────────────────────────────────



def strip_test_blocks(text: str) -> str:
    parts, i = [], 0
    while True:
        m = re.search(r"#\[cfg\(test\)\]", text[i:])
        if not m:
            parts.append(text[i:])
            return "".join(parts)
        start = i + m.start()
        parts.append(text[i:start])
        b = text.find("{", start)
        if b < 0:
            return "".join(parts)
        depth, j = 0, b
        while j < len(text):
            if text[j] == "{":
                depth += 1
            elif text[j] == "}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        i = j + 1


def fn_body(text: str, anchor: str) -> str | None:
    """Return the brace-balanced body opened by the first `{` after `anchor`.

    `None`（锚点不在了 / 括号不配平）与空串（函数体真的没匹配项）是两回事：前者必须由
    调用方计入 anchor 丢失并判红，否则闸门被看瞎会伪装成「这一轴的债务已清零」。
    """
    i = text.find(anchor)
    if i < 0:
        return None
    b = text.find("{", i)
    if b < 0:
        return None
    depth, j = 0, b
    while j < len(text):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[b:j]
        j += 1
    return None


def terminal_surfaces() -> dict:
    """终端面可达性：面板渲染器存在、但没有任何路径能把状态切过去 = 用户永远看不见。

    这一轴的存在理由：A–E 轴都在对账 **RPC/渠道**（网关面），而 CLI 与 TUI 是本项目宣传的
    「终端优先」两张脸，它们完全没有同类闸门 —— 于是出现「help_text() 把 23 条命令都列出来、
    其中 7 条按下只重绘一次屏幕」「8 个右栏 Tab 全部写好渲染函数、键盘只到得了 4 个」这类
    **代码在、界面看不见**的债务。判据一律取「有渲染/有登记」∖「有写入路径」，两端都用字面量
    匹配，宁多报不漏报。
    """
    rail_src = read(os.path.join(TUI_DIR, "region", "rail.rs"))
    side_src = read(os.path.join(TUI_DIR, "region", "sidebar.rs"))
    cmd_src = strip_test_blocks(read(os.path.join(TUI_DIR, "command.rs")))
    prog_src = strip_test_blocks(read(os.path.join(CLI_DIR, "program.rs")))
    argv_src = read(os.path.join(CLI_DIR, "argv.rs"))
    # 写入路径可能落在 workbench 的任何文件（键位处理在 state.rs，命令在 command.rs），
    # 所以扫整个目录而不是猜文件名；测试模块剥掉，否则测试自己把面板切过去会算成"接通"。
    writers = "".join(strip_test_blocks(read(f)) for f in rs_files(TUI_DIR))

    # 锚点 → 所在文件。任一动失即该轴计数不可信。
    wanted = [
        ("render_rail", rail_src, "pub fn render_rail("),
        ("render_sidebar", side_src, "pub fn render_sidebar("),
        ("slash_dispatch", cmd_src, "pub fn dispatch(state: &mut WorkbenchState"),
        ("slash_help_names", cmd_src, "pub fn name(&self) -> &'static str {"),
        ("rail_tab_field", writers, "pub rail_tab:"),
        ("active_sidebar_field", writers, "pub active_sidebar:"),
        ("SUBCOMMANDS", argv_src, "pub const SUBCOMMANDS: &[&str] = &["),
        ("print_subcommand_help", prog_src, "pub fn print_subcommand_help("),
    ]
    missing = sorted(n for n, src, a in wanted if a not in src)

    def block(name: str, src: str, anchor: str) -> str:
        body = fn_body(src, anchor)
        if body is None:
            if name not in missing:
                missing.append(name)
            return ""
        return body

    rail_rendered = set(re.findall(
        r"RailTab::(\w+)\s*=>\s*render_\w+",
        block("render_rail", rail_src, "pub fn render_rail(")))
    rail_written = set(re.findall(
        r"(?:state|self)\.rail_tab\s*=\s*RailTab::(\w+)", writers))

    side_rendered = set(re.findall(
        r"SlotId::(\w+)\s*=>\s*render_\w+",
        block("render_sidebar", side_src, "pub fn render_sidebar(")))
    side_written = set(re.findall(
        r"(?:state|self)\.active_sidebar\s*=\s*SlotId::(\w+)", writers))

    subs_match = re.search(
        r'pub const SUBCOMMANDS: &\[\&str\] = &\[(.*?)\];', argv_src, re.S)
    if not subs_match:
        if "SUBCOMMANDS" not in missing:
            missing.append("SUBCOMMANDS")
    subs = set(re.findall(r'"([a-z_]+)"', subs_match.group(1))) if subs_match else set()
    help_arms = set(re.findall(
        r'"([a-z_]+)"\s*=>',
        block("print_subcommand_help", prog_src, "pub fn print_subcommand_help(")))

    # `/x` 只回 `vec![UiEffect::Render]` == 按下去只重绘一次，不改任何状态。
    # `_ =>` 兜底臂不算（没有具名命令）；"mode" 这类真做事的臂也不算（值不是裸 Render）。
    stubs = set(re.findall(
        r'"([a-z_]+)"\s*=>\s*vec!\[UiEffect::Render\]',
        block("slash_dispatch", cmd_src, "pub fn dispatch(state: &mut WorkbenchState")))
    advertised = set(re.findall(
        r'=>\s*"/([a-z_]+)"',
        block("slash_help_names", cmd_src, "pub fn name(&self) -> &'static str {")))

    # F5：浮层开关字段。`pub *_open: bool` 是「有没有这个界面」的声明面，
    # `x_open = true` / `x_open: true` 是「打得开吗」的接通面。
    # 判据**分面**（这一轴的立轴教训）：`/help` 走 command.rs 的 `state.help_open = true`
    # ⇒ mod.rs 的 render_help_overlay，链路通，所以"ShowHelp effect 在 mod.rs 被吞"**只**
    # 伤害 shortcut 面；不分面就会把这条真通路误报成债。
    # 收 true 的写法只认字面赋值与结构体字面量；若将来改成 `state.set_help_open(true)`
    # 这类 setter，本判据会**误报为打不开**（红，不是绿）——按「宁多报不漏报」处理，
    # 修法是把判据扩到 setter，而不是把字段从基线里抹掉。
    overlay_fields = set(re.findall(r"\bpub (\w+_open): bool", writers))
    overlay_written = set(
        re.findall(r"[\w.]+\.(\w+_open)\s*=\s*true", writers)
        + re.findall(r"\b(\w+_open):\s*true", writers))
    # 计算锚点：字段名约定若被改掉（`*_open` → 别的后缀），声明面会读空，而读空
    # 恰好伪装成「所有浮层都接通了」。同理，若全仓没有任何写 true 的路径，「打不开」
    # 与「判据看不见写入」也就无法区分 —— 两者都必须红。
    if not overlay_fields:
        missing.append("overlay_open_field")
    if overlay_fields and not overlay_written:
        missing.append("overlay_true_writer")

    return {
        "F1_tui_rail_rendered_unreachable": [f"rail.{t}" for t in sorted(rail_rendered - rail_written)],
        "F2_tui_sidebar_rendered_unreachable": [f"sidebar.{t}" for t in sorted(side_rendered - side_written)],
        "F3_cli_subcommand_without_help_arm": [f"cli.{s}" for s in sorted(subs - help_arms)],
        "F4_tui_slash_stub_advertised": [f"slash.{s}" for s in sorted(stubs & advertised)],
        "F5_tui_overlay_never_opened": [f"overlay.{f}" for f in sorted(overlay_fields - overlay_written)],
        "overlay_fields_total": len(overlay_fields),
        "terminal_anchors_missing": sorted(missing),
        "terminal_anchors_total": len(wanted) + 2,
    }


def event_layer() -> dict:
    """事件面可达性：引擎发得出、界面没人接 = 第三张「做了但看不见」的脸（G 轴）。

    立轴理由：A–D 对账 RPC（**请求/应答**面），E 对账渠道，F 对账终端面。而把能力送到用户
    眼前还有第三种机制 —— **推送**：`EventType` → `gateway/events.rs` 算出 WS 帧名 →
    webui 订阅。这条链历史上没有任何对账（工单 #65 记的「events 契约无对账」就是这个洞），
    于是「`desktop.action_done` 在 `SUPPORTED_EVENTS` 里声明、网关真发、TUI 空臂注释写着
    『仅 Web UI 渲染审计回执』，而 webui 零订阅」这种**三方各自声称对方负责**的债能长期存活。

    两条判据互斥（G1 先判，G2 只看有构造点的变体），同一个事件不会重复计进两轴：
      G1 幽灵事件   变体在 `as_str` 表里，但全仓（剥测试文件与 `#[cfg(test)]` 块，且剥掉
                    envelope.rs 自己的声明/往返表）**没有任何构造点** ⇒ 这个事件永远发不出去。
                    若同时存在 UI 侧读取臂，那它是一块永久空面板：实测 `memory_ref` 即此——
                    `region/rail.rs` 渲染 `state.memory_refs`，唯一写入点是
                    `EventType::MemoryRef =>` 臂，而该变体零构造。
      G2 发了没人看 有构造点，但按 `events.rs` 现算的帧名在 `webui/src` **非测试源**里
                    零字面消费者 ⇒ 事件每轮都发、界面一条都不显示。

    为什么「webui 零字面」可以等于「不显示」（这一轴的成立前提，本轮实测）：rpc.ts 把未注册
    名字的事件广播给 `'*'`，最终落进 `useChatRpcEventHandlers.ts` 的 `handleRpcAny`，那是一串
    字面 `event === '...'` / `endsWith('.error')` 比较链，**结尾没有 else**——没有兜底渲染器，
    所以不认识的名字是被丢弃的，不是被「通用地显示」的。锚点 `rpc_any_handler` 是这条前提的
    绊线：文件/函数改名即红，逼人来重新确认前提，而不是让判据静默失去意义。
    """
    env_src = read(ENVELOPE)
    ev_src = read(GW_EVENTS)
    any_src = read(RPC_ANY)
    missing: list[str] = []

    pairs = re.findall(r'EventType::(\w+)\s*=>\s*"([a-z_]+)"', env_src)
    if len(pairs) < 20:
        missing.append("event_as_str_table")
    variants = dict(pairs)  # 变体名 → 线名

    # 帧名映射**从 events.rs 现读**，绝不硬编码：改一条重命名 = 改线契约，判据必须跟着走。
    renames = dict(re.findall(r'"([a-z_]+)" => "([.\w]+)"\.to_string\(\)', ev_src))
    pfx = re.search(r'format!\("(session\.event\.)\{other\}"', ev_src)
    if pfx is None:
        missing.append("event_frame_prefix")
    if len(renames) < 4:
        missing.append("event_rename_table")
    if "handleRpcAny" not in any_src:
        missing.append("rpc_any_handler")
    base_pfx = pfx.group(1) if pfx else "session.event."

    # 构造面：整个 Rust 侧（core + tui bin + 桌面壳），剥测试文件、`#[cfg(test)]` 块与注释。
    # 读侧/写侧靠**相邻记号**区分，不按行首匹配，也不能只看前一个字符：
    #   后随 `=>` / `|`  ⇒ match 的**模式位**（读）；
    #   前随 `=>`        ⇒ match 的**臂体**（写！`events/product.rs` 的
    #                    `PLAN_CONFIRMED => EventType::Plan` 就是真构造点，把它当读侧会把
    #                    `plan` 误报成幽灵）；
    #   前随 `==`/`!=`/`<=`/`>=`/`|` ⇒ 比较或**模式交替的右侧**（读）。
    # 注意 `=>` 以 `>` 结尾、`==` 以 `=` 结尾 —— 判读侧的元组里绝不能出现 `>`，
    # 否则臂体被吞，方向是**假绿**（把真债读成没债），本仓禁止的正是这个方向。
    src_dirs = [CORE_SRC] + [d for d in (TUI_RS_SRC, GUI_RS_SRC) if os.path.isdir(d)]
    producers: dict[str, int] = {w: 0 for w in variants.values()}
    texts = []
    for d in src_dirs:
        for f in rs_files(d):
            if os.path.basename(f) == "envelope.rs" or TEST_FILE.search(f.replace("\\", "/")):
                continue
            texts.append(re.sub(r"//[^\n]*", "", strip_test_blocks(read(f))))
    for t in texts:
        for v, w in variants.items():
            for m in re.finditer(rf"EventType::{v}\b", t):
                tail = t[m.end():m.end() + 3].lstrip()
                head = t[max(0, m.start() - 3):m.start()].rstrip()
                if tail.startswith("=>") or tail.startswith("|"):
                    continue
                if head.endswith(("=", "!", "<", "|")):
                    continue
                producers[w] += 1
            if f"Envelope::{w}(" in t or f"Envelope::{v}(" in t:
                producers[w] += 1

    ship, _tests = webui_corpus()
    ghost, unseen = [], []
    for v, w in sorted(variants.items()):
        if producers[w] == 0:
            ghost.append(w)
            continue
        frame = renames.get(w, base_pfx + w)
        if not any(literal_present(t, frame) for _p, t in ship):
            unseen.append(w)

    return {
        "G1_event_never_published": [f"event.{w}" for w in ghost],
        "G2_event_published_unconsumed": [f"event.{w}" for w in unseen],
        "event_variants_total": len(variants),
        "event_frames_total": len(renames),
        "event_anchors_missing": missing,
        "event_anchors_total": 4,
    }


def orphan_modules(allow: dict[str, str]) -> tuple[list[str], list[str], int]:
    lib = read(LIB_RS)
    mods = set(re.findall(r"^pub mod ([a-z0-9_]+);", lib, re.M))
    mods |= set(re.findall(r"^pub mod ([a-z0-9_]+) \{", lib, re.M))
    files = [(f, strip_test_blocks(read(f))) for f in rs_files(CORE_SRC)]
    orphans, thin = [], []
    for m in sorted(mods):
        own_dir = os.path.join(CORE_SRC, m).replace("\\", "/")
        own_file = own_dir + ".rs"
        pat = re.compile(r"(?<!\w)" + re.escape(m) + r"::")
        n = 0
        for f, t in files:
            nf = f.replace("\\", "/")
            if nf == own_file or nf.startswith(own_dir + "/"):
                continue
            n += len(pat.findall(t))
        if n == 0:
            if m not in allow:
                orphans.append(m)
        elif n <= 2:
            thin.append(f"{m}({n})")
    return sorted(set(orphans)), thin, len(mods)


# ── 主流程 ────────────────────────────────────────────────────────────────


def classify_methods(declared: list[str], rust: set[str], py: set[str],
                     ship_hits: set[str], test_hits: set[str]) -> dict[str, list[str]]:
    """把声明按 A/B/C 三轴分类（纯函数，供审计与自检共用）。"""
    ghost = [m for m in declared if m not in rust and m not in py]
    implemented = [m for m in declared if m in rust or m in py]
    no_consumer = [m for m in implemented if m not in ship_hits and m not in test_hits]
    test_only = [m for m in implemented if m not in ship_hits and m in test_hits]
    return {
        "A_ghost_declared": ghost,
        "B_implemented_no_shipped_consumer": no_consumer,
        "C_implemented_test_only_consumer": test_only,
    }


def selftest() -> bool:
    """判据自检：分类判据与**生产棘轮**都必须按预期红/绿。

    这一组断言全部走生产用的 [`classify_methods`] 与 [`ratchet`]，不是另写一份判据 ——
    否则自检绿了而生产判据坏了，是比没有自检更糟的假绿。

    2026-12-07 修复的缺口：旧自检只测合成夹具的分类，棘轮部分用
    `bool(set(now) - set(base))` **另写了一份判据**（既没调用生产 `ratchet()`，
    也没有任何「基线被放宽 / added 非空」的会红夹具）。真实事故是有人绕过
    `--update-baseline` 手工把 `scripts/wiring-baseline.json` 的 B 轴从 7 条放宽到
    10 条 —— 那种改法让 `added` 变空、门禁转绿，而自检对此完全无感。现在棘轮夹具
    一律经生产 `ratchet()`，且**至少一条夹具必须判红**（added 非空 / 同条数但条目
    不同 / 空基线 + 非空现状），红读数由 `ratchet()` 自己打印。
    """
    res = classify_methods(
        ["selftest.orphan", "selftest.wired", "selftest.test_only"],
        {"selftest.orphan", "selftest.wired", "selftest.test_only"},
        set(),
        {"selftest.wired"},
        {"selftest.test_only"},
    )
    ok = True
    fixtures = 0
    want_green = 0
    want_red = 0

    def expect(cond: bool, msg: str) -> None:
        nonlocal ok
        if not cond:
            ok = False
            print(f"[FAIL] selftest: {msg}")

    expect("selftest.orphan" in res["B_implemented_no_shipped_consumer"],
           "UI 无引用的新声明必须进 B 轴")
    expect("selftest.orphan" not in res["A_ghost_declared"],
           "有实现的新声明不得误判为幽灵")
    expect("selftest.test_only" in res["C_implemented_test_only_consumer"],
           "仅测试引用必须进 C 轴")
    expect("selftest.wired" not in res["B_implemented_no_shipped_consumer"],
           "已接通的方法不得进 B 轴")

    def ratchet_fixture(name: str, now: list[str], base: list[str],
                        green: bool, why: str) -> None:
        """经生产 [`ratchet`] 判定；`green=False` 即「这条夹具必须判红」。"""
        nonlocal ok, fixtures, want_green, want_red
        fixtures += 1
        if green:
            want_green += 1
        else:
            want_red += 1
        got = bool(ratchet(name, now, base))
        if got != green:
            ok = False
            print(f"[FAIL] selftest: 棘轮夹具 {name} 期望{'绿' if green else '红'}，"
                  f"实测{'绿' if got else '红'}（{why}）")

    baseline_7 = [f"selftest.debt-{i}" for i in range(7)]
    # 正例：与基线一致 → 绿；债务减少 → 绿（棘轮只准减不准增）。
    ratchet_fixture("selftest.ratchet_same_as_baseline", list(baseline_7),
                    list(baseline_7), True, "与基线一致必须绿")
    ratchet_fixture("selftest.ratchet_debt_reduced", baseline_7[:5],
                    list(baseline_7), True, "债务减少必须绿")
    # 会红夹具：基线被放宽（现状多出 3 条，added 非空）→ 必须红。
    # 这正是「手工把 B 轴基线从 7 条放宽到 10 条」被掩盖时的形状。
    ratchet_fixture("selftest.ratchet_baseline_relaxed",
                    baseline_7 + ["selftest.new-1", "selftest.new-2", "selftest.new-3"],
                    list(baseline_7), False, "added 非空（基线被放宽）必须红")
    # 会红夹具：条数相同但条目不同 —— 只比条数的判据会假绿。
    ratchet_fixture("selftest.ratchet_same_count_swapped",
                    ["selftest.keep", "selftest.swapped"],
                    ["selftest.keep", "selftest.gone"], False,
                    "同条数但条目不同必须红")
    # 会红夹具：空基线 + 非空现状（整轴新增）→ 必须红。
    ratchet_fixture("selftest.ratchet_empty_baseline", ["selftest.orphan"], [],
                    False, "空基线 + 新增项必须红")

    print(f"SELFTEST_AXES={len(RATCHET_KEYS)}")
    print(f"SELFTEST_FIXTURES={fixtures}")
    print(f"SELFTEST_EXPECT_GREEN={want_green}")
    print(f"SELFTEST_EXPECT_RED={want_red}")
    print("WIRING_SELFTEST: " + ("PASS" if ok else "FAIL"))
    return ok


def audit(allow: dict[str, str] | None = None) -> dict:
    declared = declared_methods()
    rust, py = rust_implemented(), py_implemented()
    ship, tests = webui_corpus()
    ship_hits = {m for m in declared if any(literal_present(t, m) for _, t in ship)}
    test_hits = {m for m in declared if any(literal_present(t, m) for _, t in tests)}

    classified = classify_methods(declared, rust, py, ship_hits, test_hits)
    ghost = classified["A_ghost_declared"]
    no_consumer = classified["B_implemented_no_shipped_consumer"]
    test_only = classified["C_implemented_test_only_consumer"]

    orphans, thin, mod_total = orphan_modules(allow or {})
    ch = channel_layer()
    term = terminal_surfaces()
    ev = event_layer()

    return {
        "declared": len(declared),
        "impl_rust": len(rust),
        "impl_py": len(py),
        "webui_ship_files": len(ship),
        "webui_test_files": len(tests),
        "A_ghost_declared": ghost,
        "B_implemented_no_shipped_consumer": no_consumer,
        "C_implemented_test_only_consumer": test_only,
        "D_orphan_rust_modules": orphans,
        "thin_modules": thin,
        "modules_total": mod_total,
        **ch,
        **term,
        **ev,
    }


def group(items: list[str]) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for m in items:
        out.setdefault(m.split(".")[0], []).append(m)
    return dict(sorted(out.items(), key=lambda kv: (-len(kv[1]), kv[0])))


def ratchet(name: str, now: list[str], base: list[str]) -> bool:
    """只准减不准增：新增项具名报错。"""
    added = sorted(set(now) - set(base))
    if added:
        print(f"[FAIL] {name}: {len(base)} -> {len(now)} 新增 {len(added)} 项")
        for a in added[:40]:
            print(f"        + {a}")
        return False
    if len(now) < len(base):
        print(f"[PASS] {name}: {len(base)} -> {len(now)}（债务减少，请同步基线）")
        return True
    print(f"[PASS] {name}: {len(now)}（与基线一致）")
    return True


RATCHET_KEYS = (
    "A_ghost_declared",
    "B_implemented_no_shipped_consumer",
    "C_implemented_test_only_consumer",
    "D_orphan_rust_modules",
    "E1_adapter_never_registered",
    "E2_entry_model_without_module",
    "E3_registered_but_not_in_ui_order",
    "E4_markdown_hint_without_module",
    "E5_adapter_zero_references",
    "F1_tui_rail_rendered_unreachable",
    "F2_tui_sidebar_rendered_unreachable",
    "F3_cli_subcommand_without_help_arm",
    "F4_tui_slash_stub_advertised",
    "F5_tui_overlay_never_opened",
    "G1_event_never_published",
    "G2_event_published_unconsumed",
)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", action="store_true", help="输出完整清单 JSON 到 stdout")
    ap.add_argument("--update-baseline", action="store_true",
                    help="把本次实测写成 scripts/wiring-baseline.json（债务减少后使用）")
    ap.add_argument("--selftest", action="store_true", help="只跑判据自检（不读仓库）")
    args = ap.parse_args()

    if args.selftest:
        return 0 if selftest() else 1
    # 每次正式运行都先证明判据本身没坏：自检失败即红，不进入计数。
    if not selftest():
        return 1

    baseline_path = os.path.join(ROOT, BASELINE_REL)
    raw_baseline = read(baseline_path)
    if not raw_baseline.strip():
        print(f"[FAIL] baseline missing or unreadable: {BASELINE_REL}")
        return 2
    try:
        base = json.loads(raw_baseline)
    except json.JSONDecodeError as exc:
        print(f"[FAIL] baseline is not valid JSON: {exc}")
        return 2
    if not isinstance(base, dict):
        print("[FAIL] baseline must be a JSON object")
        return 2
    missing_keys = [
        key for key in RATCHET_KEYS
        if key not in base or not isinstance(base[key], list)
    ]
    if missing_keys:
        # Removing an axis from the baseline must not reset its ratchet to WARN.
        print("[FAIL] baseline lacks required ratchet axis/axes: " + ", ".join(missing_keys))
        return 2
    res = audit(base.get("module_allowlist", MODULE_ALLOWLIST))

    if res["declared"] == 0:
        print("SCANNED=0")
        print("[FAIL] 扫描面为 0：protocol.rs 的 SUPPORTED_METHODS 解析为空", file=sys.stderr)
        return 1

    if args.update_baseline:
        added = {
            key: sorted(set(res[key]) - set(base[key]))
            for key in RATCHET_KEYS
            if set(res[key]) - set(base[key])
        }
        anchors_missing = (
            res["registry_anchors_missing"]
            + res["terminal_anchors_missing"]
            + res["event_anchors_missing"]
        )
        if res["A_ghost_declared"] or anchors_missing or added:
            print("[FAIL] refusing to ratchet baseline upward or while the audit is blind/red")
            for key, items in sorted(added.items()):
                print(f"        {key}: +{len(items)}")
            return 1
        payload = {
            "_comment": "接线债务棘轮基线。只准减不准增；减少后用 --update-baseline 重生成。",
            "A_ghost_declared": sorted(res["A_ghost_declared"]),
            "B_implemented_no_shipped_consumer": sorted(res["B_implemented_no_shipped_consumer"]),
            "C_implemented_test_only_consumer": sorted(res["C_implemented_test_only_consumer"]),
            "D_orphan_rust_modules": sorted(res["D_orphan_rust_modules"]),
            "E1_adapter_never_registered": sorted(res["E1_adapter_never_registered"]),
            "E2_entry_model_without_module": sorted(res["E2_entry_model_without_module"]),
            "E3_registered_but_not_in_ui_order": sorted(res["E3_registered_but_not_in_ui_order"]),
            "E4_markdown_hint_without_module": sorted(res["E4_markdown_hint_without_module"]),
            "E5_adapter_zero_references": sorted(res["E5_adapter_zero_references"]),
            "F1_tui_rail_rendered_unreachable": sorted(res["F1_tui_rail_rendered_unreachable"]),
            "F2_tui_sidebar_rendered_unreachable": sorted(res["F2_tui_sidebar_rendered_unreachable"]),
            "F3_cli_subcommand_without_help_arm": sorted(res["F3_cli_subcommand_without_help_arm"]),
            "F4_tui_slash_stub_advertised": sorted(res["F4_tui_slash_stub_advertised"]),
            "F5_tui_overlay_never_opened": sorted(res["F5_tui_overlay_never_opened"]),
            "G1_event_never_published": sorted(res["G1_event_never_published"]),
            "G2_event_published_unconsumed": sorted(res["G2_event_published_unconsumed"]),
            "module_allowlist": MODULE_ALLOWLIST,
        }
        with open(os.path.join(ROOT, BASELINE_REL), "w", encoding="utf-8") as fh:
            json.dump(payload, fh, ensure_ascii=False, indent=1, sort_keys=True)
            fh.write("\n")
        print(f"[PASS] baseline written: {BASELINE_REL}")
        return 0

    if args.json:
        print(json.dumps(res, ensure_ascii=False, indent=1))
        return 0

    print(f"WIRING AUDIT  declared={res['declared']} "
          f"rust_impl={res['impl_rust']} py_impl={res['impl_py']} "
          f"modules={res['modules_total']} "
          f"webui_ship_files={res['webui_ship_files']} webui_test_files={res['webui_test_files']}")
    print(f"SCANNED={res['declared']}")
    ok = True

    if base:
        ok &= ratchet("A_ghost_declared", res["A_ghost_declared"],
                      base.get("A_ghost_declared", []))
    elif res["A_ghost_declared"]:
        print(f"[FAIL] A_ghost_declared: {len(res['A_ghost_declared'])} 项幽灵声明（无基线，非空即红）")
        for m in res["A_ghost_declared"]:
            print(f"        - {m}")
        ok = False
    else:
        print("[PASS] A_ghost_declared: 0")

    # 锚点闸门：「容器是空的」和「锚点不在了」是两回事。前者是债务真的还清，
    # 后者是闸门被看瞎。按 §8「跳过 ≠ 通过」，看瞎必须红，不能静默绿。
    anchors_missing = (res["registry_anchors_missing"] + res["terminal_anchors_missing"]
                       + res["event_anchors_missing"])
    anchors_total = (res["registry_anchors_total"] + res["terminal_anchors_total"]
                     + res["event_anchors_total"])
    if anchors_missing:
        print(f"[FAIL] anchors: 失去 {len(anchors_missing)}/{anchors_total} 个容器锚点"
              " —— 对应轴的计数不可信")
        for a in anchors_missing:
            print(f"        - {a}")
        ok = False
    else:
        print(f"[PASS] anchors: {anchors_total}")

    for key in ("B_implemented_no_shipped_consumer",
                "C_implemented_test_only_consumer",
                "D_orphan_rust_modules",
                "E1_adapter_never_registered",
                "E2_entry_model_without_module",
                "E3_registered_but_not_in_ui_order",
                "E4_markdown_hint_without_module",
                "E5_adapter_zero_references",
                "F1_tui_rail_rendered_unreachable",
                "F2_tui_sidebar_rendered_unreachable",
                "F3_cli_subcommand_without_help_arm",
                "F4_tui_slash_stub_advertised",
                "F5_tui_overlay_never_opened",
                "G1_event_never_published",
                "G2_event_published_unconsumed"):
        now = res[key]
        if key not in base:
            # 新轴首次测量：没有基线就没有「新增」可言。打 WARN 而不是拿空基线把整轴
            # 判成回归 —— 那会把"闸门刚长出来"误报成"债务变多"。
            print(f"[WARN] {key}: {len(now)}（不在基线内，首次测量，未判定）")
        elif base:
            ok &= ratchet(key, now, base.get(key, []))
        else:
            print(f"[WARN] {key}: {len(now)}（首次基线，未判定）")
        for prefix, items in list(group(now).items())[:24]:
            print(f"        [{len(items)}] {prefix or '—'}: {' '.join(sorted(items))}"
                  if len(items) <= 8 else
                  f"        [{len(items)}] {prefix or '—'}: {' '.join(sorted(items)[:8])} ...")

    if res["thin_modules"]:
        print(f"[INFO] 1-2 处引用（可疑装饰接通）: {' '.join(res['thin_modules'])}")
    print("AUDIT_NAME=" + "wiring" + (" OK" if ok else " FAIL"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
