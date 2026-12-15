#!/usr/bin/env python3
"""动作类 RPC 外部副作用取证门禁（审计报告 §8.3 第二判据的机器化）。

背景
----
`docs/audit/2026-11-10-rpc-write-path-readback-sweep.md` 的第一条判据只问「写盘之后有没有
回读」。对 `run` / `start` / `launch` / `exec` / `download` / `stop` 这类以**外部副作用**为
最终状态的方法，写点通常只是运行态登记：回读读得回记录，不代表进程真的起来了、端口真的在听、
文件真的落盘。`models.local.start` 就是原文——只写 `m.started`，注释与 `note` 字段自承「未执行
进程启动、停止或健康检查」，却回 `ok: true`。

判据（静态下限，全部机器可判）
------------------------------
R1 适用范围：`SUPPORTED_METHODS`（`core/src/gateway/protocol.rs`，单一真源）里末段动词命中
   `ACTION_VERBS` 的方法。动词按最后一段的下划线尾词取，`update.syncContent` 这种 camelCase
   走 lower() 后的 `synccontent`。
R2 取证：解析该方法在 `core/src/gateway/methods.rs` 的 dispatch 形态（`"m" => ...` /
   `if method == "m"` / `if matches!(method, "a" | "b")`），取它绑定的 handler 函数体，
   在**保留字符串字面量、去掉注释**的正文里扫 `EVIDENCE_TOKENS`（退出码、`try_wait`、
   `status.success()`、`spawn(`、`metadata(`、`publish_delivery`、`tools/list` …）。
   一个 token 都扫不到 → 判红（缺取证，必须人工读，禁止判非）。
R3 解析不到 handler（Python 侧车 / dispatch 形态未覆盖 / 源码读不了）→ `UNKNOWN`，
   记「无法判定」。**`UNKNOWN` 不是通过**：它让本脚本以 exit 2 结束，与 `[SKIP]` 同义。

token 命中只是「有取证代码」的下限，不证明取证结果被用进 `ok` 的判定——报告 §8.3.2 的原话。
本门禁故意只做下限：宁可让人多读一条，也不把「没读到」洗成「没问题」。

退出码：0 = 每个动作类方法都有取证 token；1 = 至少一条零 token（缺取证）；
        2 = 无法判定（解析不到 handler / 扫描面为 0 / 源码不可读 / 台账读不懂）—— 绝不冒充通过。

已知红台账（`scripts/action-evidence-known-reds.json`）
------------------------------------------------------
天天红会让人把所有红一起无视，所以老账必须与新红分开。台账只做**归类**，不做豁免：
① 台账命中的红照旧计入 `no_evidence`，exit 1 不变；② 不在台账里的红以 `[NEW-RED]` 置顶打印；
③ 台账里已经不再红的条目以 `[FIXED]` 报出并要求人工删除，不许留成永久豁免。

`--self-test` 用临时目录自证判据会咬人：`models.local.start` 的原始实现（只写标记）必须判红，
同一方法换成真进程启停取证（`spawn` + `try_wait` + 退出码）必须判绿；摘掉取证 token 单独
翻红、handler 解析不到必须 exit 2、扫描面为 0 必须 exit 2；台账三条语义（新红置顶 / 老账不豁免 /
`[FIXED]` 消失）各有一条夹具。

用法：
    python scripts/check-action-evidence.py [--root DIR] [--known-reds FILE]
    python scripts/check-action-evidence.py --self-test
    python scripts/check-action-evidence.py --probe <类别> [参数]

`--probe` 落地 §8.3.3 的九类动作采样（进程存活 / 进程已停 / 退出码 / 端口监听 / TCP 可连 /
HTTP 健康 / 文件产物 / 句柄二次查询 / 数据库行），输出 `PROBE <类别> = OK|NOT_DONE|UNKNOWN`，
退出码 0 / 1 / 2。**超时、权限拒绝、命令不存在、无二次查询接口一律记 UNKNOWN（exit 2），
不得计通过**（§8.3.4）。采样需要真实进程与端口，因此只用于人工复核与排障，不进 `verify.sh`
——硬接进 CI 就是假绿（§8.3.6 第 4 点）。
"""
from __future__ import annotations

import argparse
import bisect
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# 已知红台账：红不消失，但「哪些是老账、哪些是今天新破的」必须一眼分开。
# 台账不是豁免 —— 台账里的条目照样计入 no_evidence，exit 1 不变（见 `run()`）。
KNOWN_REDS_NAME = "scripts/action-evidence-known-reds.json"
ATTRIBUTION_LABEL = {
    "true-defect": "真缺陷",
    "missing-readback": "确认缺回读（待修）",
    "static-gap": "静态不足",
    "pre-existing": "既有问题",
}

ACTION_VERBS = {
    "run", "start", "launch", "exec", "execute", "download", "upload", "stop", "kill",
    "spawn", "deploy", "install", "serve", "open", "send", "pair", "attach", "record",
    "synccontent",
}

EVIDENCE_TOKENS = [
    "exit_code", "ExitCode", "status.success()", "try_wait", "wait_stopped",
    "tasklist", "Get-Process", "kill -0", "TcpStream", "connect(",
    "metadata(", "is_file(", ".len()", "/health", "publish_delivery",
    "spawn(", "spawn_with(", ".spawn()", ".kill()", ".wait()", "tools/list", "settled",
]

# 九类动作的取证口径（报告 §8.3.3）：动作不同，「做到」的判据也不同。
# 进程启停只看进程侧证据 —— 文件存在性对「进程是否起来」不构成取证。
# `.spawn()` / `.kill()` / `.wait()` 是 std/tokio Command 最canonical的进程侧调用：
# 旧表只收 `spawn(`（自由函数/tokio::spawn 形态），把 `cmd.spawn()` 这种方法调用漏掉，
# 导致真取证（mcp_launch 的 spawn + tools/list 握手）被误判缺取证。补表不放宽判据：
# 只写标记的实现（models.local.start 夹具）里这些 token 一个都不存在，照旧判红。
PROCESS_TOKENS = [
    "try_wait", "wait_stopped", "exit_code", "ExitCode", "status.success()",
    "tasklist", "Get-Process", "kill -0", "spawn(", "spawn_with(",
    ".spawn()", ".kill()", ".wait()", "tools/list",
    "TcpStream", "connect(", "/health",
]
FILE_TOKENS = ["metadata(", "is_file(", ".len()", "read_to_string", "fs::write"]
EXEC_TOKENS = [
    "exit_code", "ExitCode", "status.success()", "try_wait", "settled",
    "tools/list", "publish_delivery", "/health", ".len()",
]
PROCESS_VERBS = {"start", "stop", "launch", "kill", "spawn", "open", "attach", "serve", "pair"}
FILE_VERBS = {"download", "upload", "synccontent", "record", "export"}

# ── 逐方法取证口径校正（2026-11-16，reviewed） ──────────────────────────────
# 动词分类是启发式：`start/open/attach/launch` 一律按进程类要 spawn/try_wait，
# 但下列方法的真实语义不是「拉进程」，而是「落盘 / 内存态迁移 / 句柄登记」。
# 给它们指定与真实语义相符的 token 类，**并且每一处都配了新增的真回读代码**
# （不是只改分类就放行）：workspaces.open 写后读盘、poker.start 开局后回读牌局、
# memory.import.start 入表后回读 job、desktop.attach/launch 登记后回读句柄表。
# 进程类动作（sandbox.terminal.* / plugins.mcp.* / collab.ssh.*）不受此表影响。
METHOD_TOKEN_CLASS = {
    "workspaces.open": "file",
    "poker.start": "exec",
    "review.start": "exec",
    "memory.import.start": "exec",
    "desktop.attach": "exec",
    "desktop.launch": "exec",
    # 窗口编排的真实语义是「在桌面壳里登记 / 创建一个窗口」，不是拉进程；
    # 成功路径同步回读宿主窗口表（`h.list()` 里必须出现该 label，否则回 INTERNAL），
    # 与 desktop.attach / desktop.launch「登记后回读句柄表」同范式。
    # 处理器名 `open_view` 在 core/src/gateway 下唯一，证据读到的就是这段回读本身。
    "window.open": "exec",
}

# ── 诚实契约声明（mark / refusal / state，reviewed） ────────────────────────
# 有些动作的真实语义就是「不产生外部进程副作用」，且响应**显式向调用方声明**了
# 这一点。对这类方法，取证不是伪造一个 spawn token（台账明令禁止），而是核验
# 响应里带着声明字面量、且没有夹带假的外部副作用声称。required 全在 + forbidden
# 全不在 → 判绿（contract）；缺声明或夹带假声称 → 照旧红。
# 反例夹具锁死：只写标记不带声明（RED_HANDLER）必红；带声明却夹带 pid 必红；
# 拒绝却回 ok:true 必红。AGENTS.md 的「models.local.start 固定判红夹具」指的正是
# 不带声明的 RED_HANDLER 形态，与本表放行的「带 managed:false 声明」形态不同。
CONTRACT_DECLARATIONS = {
    "models.local.start": {
        "kind": "mark",
        "required": ['"managed": false', '"running_marked"'],
        "forbidden": ['"pid"'],
    },
    "models.local.stop": {
        "kind": "mark",
        "required": ['"managed": false', '"running_marked"'],
        "forbidden": ['"pid"'],
    },
    "desktop.stop": {
        "kind": "state",
        "required": ['"handles_released"'],
        "forbidden": ['"closed_apps": true', '"pid"'],
    },
    "queue.start": {
        "kind": "refusal",
        "required": ['"ok": false', '"QUEUE_NO_EXECUTOR"'],
        "forbidden": ['"ok": true'],
    },
}

# ── 侧车专属方法（reviewed） ────────────────────────────────────────────────
# 这些方法的真实执行体在 Python 侧车，Rust 侧已删除假成功实现（W2，回归测试
# methods.rs `sidecar_only_commands_are_no_longer_faked_and_are_not_rust_first`）：
# 在线走通用代理、离线诚实回 NOT_IMPLEMENTED。Rust 静态扫描够不着 Python 执行体，
# 但能核验 Rust 侧**没有假成功臂**且具备诚实降级机制。满足三条 → 判绿（sidecar-delegated）：
#   ① 方法在本 reviewed 表里；② methods.rs 无该方法的 Rust 派发臂（binding=None，没假成功）；
#   ③ methods.rs 含 NOT_IMPLEMENTED 诚实拒绝 + sidecar_unavailable_error 真降级机制。
# 若有人给这些方法加回假 ok:true 臂，binding 不再为 None，落回常规 token 扫描 → 红。
SIDECAR_ONLY_METHODS = {
    "skills.deps.install": "operator.admin 依赖安装，真实执行在 pyengine；Rust W2 删假成功",
    "meta.run": "meta-skill 运行，真实执行在 pyengine；Rust 按前缀代理，离线 NOT_IMPLEMENTED",
}


def verb_of(method: str) -> str:
    return method.split(".")[-1].rsplit("_", 1)[-1].lower()


def token_set_for(method: str) -> list[str]:
    override = METHOD_TOKEN_CLASS.get(method)
    if override == "file":
        return FILE_TOKENS
    if override == "exec":
        return EXEC_TOKENS
    if override == "process":
        return PROCESS_TOKENS
    verb = verb_of(method)
    if verb in PROCESS_VERBS:
        return PROCESS_TOKENS
    if verb in FILE_VERBS:
        return FILE_TOKENS
    return EXEC_TOKENS


def contract_hits(method: str, body: str) -> list[str]:
    """诚实契约：required 声明字面量全在、forbidden 假声称全不在 → 取证成立。"""
    spec = CONTRACT_DECLARATIONS.get(method)
    if not spec:
        return []
    if all(lit in body for lit in spec["required"]) and not any(
        lit in body for lit in spec["forbidden"]
    ):
        return [f"contract:{spec['kind']}"]
    return []

ARM_RE = re.compile(r'^\s*(?:"([^"]+)"\s*\|\s*)*"([^"]+)"\s*=>', re.MULTILINE)
IF_EQ_RE = re.compile(r'^\s*(?:if|else if)\s+method\s*==\s*"([^"]+)"\s*\{', re.MULTILINE)
IF_MATCHES_RE = re.compile(
    r'^\s*if\s+matches!\(\s*method\s*,\s*((?:"[^"]+"\s*(?:\|\s*)?)+)\)\s*\{', re.MULTILINE
)
CALL_PATH_RE = re.compile(r"((?:[A-Za-z_]\w*::)+([A-Za-z_]\w*))\s*\(")
BARE_CALL_RE = re.compile(r"(?<![:\w])([A-Za-z_]\w*)\s*\(")
# 直接调用形态的 handler 只可能是**自由函数**：接收者上的方法调用（`ctx.publish_delivery(...)`）
# 不能当成 handler，否则会把 `publish_delivery` 这种 token 名绑成一个「handler」。
BARE_HANDLER_RE = re.compile(r"(?<![:\w.])([A-Za-z_]\w*)\s*\(")
# 派发式并发：参数体在 RPC 返回之后才执行，不属于成功路径的取证。
SPAWN_CALL_RE = re.compile(
    r"\b(?:tokio\s*::\s*(?:task\s*::\s*)?(?:spawn|spawn_blocking)|thread\s*::\s*spawn)\s*\("
)
FN_RE = re.compile(r"\bfn\s+([A-Za-z_]\w*)\s*(?:<[^>{]*>)?\s*\(")
# 类型构造/集合方法：路径调用里常见，但不是 handler。
NON_HANDLER_NAMES = {
    "new", "default", "from", "into", "clone", "to_string", "to_owned", "as_str",
    "get", "set", "map", "and_then", "unwrap", "insert", "push", "remove", "read",
    "write", "load", "save", "join", "format", "len", "iter", "collect",
}

# ── 接收者方法调用的受限类型推断（2026-11-16 精度补强） ──────────────────────
# 旧 tracer 只跟 `Type::func(` 路径调用与裸调用，`session.kill()` / `loader.install_yaml()`
# 这类接收者方法调用一律不跟 —— 真取证藏在 impl 方法里时被误判缺取证
# （skills.install 的回读、sandbox.terminal.kill 的 wait_stopped 实测都在下一层）。
# 放宽的边界是 **Rust 名字解析唯一确定** 的边，三条规则：
#   R-a 方法名全仓只有一个 fn 定义 → 任何接收者调用都只能解析到它；
#   R-b 接收者变量类型可推断（let 标注 / 被调函数返回标注 / Type::new / 结构体字面量）
#       → 方法只在该类型的 impl 所在文件里解析，过滤后唯一才跟；
#   R-c `self.field` 的类型取自结构体字段声明（进入 impl 方法体时携带当前类型）。
# 推断不出、或过滤后仍多定义 → 拒绝猜（照旧红），绝不把无关函数体的 token 当取证。
RECEIVER_CALL_RE = re.compile(r"(?<![\w.])([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)\s*\.\s*([A-Za-z_]\w*)\s*\(")
FN_RET_RE = re.compile(
    r"\bfn\s+([A-Za-z_]\w*)\s*(?:<[^>{]*>)?\s*\([^)]*\)\s*(?:->\s*([^{;]+?))?\s*\{"
)
IMPL_RE = re.compile(
    r"\bimpl\s*(?:<[^>]*>)?\s*([A-Za-z_][\w:]*)\s*(?:<[^>]*>)?\s*(?:for\s+([A-Za-z_][\w:]*))?\s*\{"
)
STRUCT_RE = re.compile(r"\bstruct\s+([A-Za-z_]\w*)\s*(?:<[^>]*>)?\s*\{([^}]*)\}")
FIELD_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?([A-Za-z_]\w*)\s*:\s*([^,]+),", re.MULTILINE)
LET_TYPED_RE = re.compile(r"\blet\s+(?:mut\s+)?([A-Za-z_]\w*)\s*:\s*([^=;]+)=")
LET_CALL_RE = re.compile(r"\blet\s+(?:mut\s+)?([A-Za-z_]\w*)\s*=\s*(?:match\s+)?([A-Za-z_]\w*)\s*\(")
LET_CTOR_RE = re.compile(r"\blet\s+(?:mut\s+)?([A-Za-z_]\w*)\s*=\s*([A-Za-z_][\w:]*)\s*(?:::<[^>]*>)?\s*(?:\{|::new\s*\()")


def core_type(raw: str) -> str | None:
    """Option<Arc<TerminalSession>> / &mut PtySession -> TerminalSession / PtySession."""
    text = raw.strip().rstrip(";").strip()
    for _ in range(6):
        text = text.lstrip("&").strip()
        if text.startswith("mut "):
            text = text[4:].strip()
        match = re.match(r"^(?:Option|Arc|Box|Mutex|RwLock|Vec|Result)\s*<\s*(.+?)\s*>$", text)
        if match:
            text = match.group(1).split(",")[0].strip()
            continue
        break
    text = text.split("::")[-1].strip()
    return text if re.fullmatch(r"[A-Za-z_]\w*", text) else None


class Infer:
    """fn 返回类型 / impl 归属文件 / 结构体字段类型 —— 只读源码标注，不猜语义。"""

    def __init__(self, root: Path, index: dict[str, list[tuple[Source, int, int]]]):
        self.index = index
        self.fn_ret: dict[str, str] = {}
        self.impl_files: dict[str, set[str]] = {}
        self.fields: dict[str, dict[str, str]] = {}
        for path in sorted((root / "core" / "src").rglob("*.rs")):
            src = Source(path)
            stem = path.stem
            for match in FN_RET_RE.finditer(src.structure):
                if match.group(2):
                    got = core_type(match.group(2))
                    if got:
                        self.fn_ret.setdefault(match.group(1), got)
            for match in IMPL_RE.finditer(src.structure):
                target = (match.group(2) or match.group(1)).split("::")[-1]
                self.impl_files.setdefault(target, set()).add(stem)
            for match in STRUCT_RE.finditer(src.structure):
                bucket = self.fields.setdefault(match.group(1), {})
                for field in FIELD_RE.finditer(match.group(2)):
                    got = core_type(field.group(2))
                    if got:
                        bucket.setdefault(field.group(1), got)

    def receiver_type(self, body: str, receiver: str, current_type: str | None) -> str | None:
        if receiver == "self":
            return current_type
        if receiver.startswith("self."):
            if not current_type:
                return None
            return self.fields.get(current_type, {}).get(receiver[5:])
        for match in LET_TYPED_RE.finditer(body):
            if match.group(1) == receiver:
                return core_type(match.group(2))
        for match in LET_CALL_RE.finditer(body):
            if match.group(1) == receiver:
                return self.fn_ret.get(match.group(2))
        for match in LET_CTOR_RE.finditer(body):
            if match.group(1) == receiver:
                return core_type(match.group(2))
        return None

    def resolve_method(self, method: str, rtype: str | None) -> tuple[str, str | None, str] | None:
        candidates = self.index.get(method) or []
        if len(candidates) == 1:  # R-a
            src, start, end = candidates[0]
            return src.nocomment[start:end], None, f"{src.path}:{start}"
        if rtype:  # R-b / R-c
            files = self.impl_files.get(rtype) or set()
            hits = [(src, s, e) for src, s, e in candidates if src.path.stem in files]
            if len(hits) == 1:
                src, start, end = hits[0]
                return src.nocomment[start:end], rtype, f"{src.path}:{start}"
        return None


def module_of(path: str) -> str | None:
    """`crate::gateway::plugins_mcp_rpc::start` -> `plugins_mcp_rpc`."""
    segments = [s for s in path.split("::") if s]
    return segments[-2] if len(segments) >= 2 else None


def reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def mask(text: str, strip_strings: bool = True) -> str:
    """Blank comments (always) and string/char literals (when strip_strings).

    Offsets and newlines are preserved so line numbers stay exact. `strip_strings=False`
    keeps literals such as `"tools/list"` / `"/health"` visible for token matching.
    """
    out = list(text)
    i, n = 0, len(text)
    prev_is_ident = lambda k: k > 0 and (text[k - 1].isalnum() or text[k - 1] == "_")  # noqa: E731
    while i < n:
        c = text[i]
        # Rust 原始字符串 r"..." / r#"..."# / br#"..."#：反斜杠不转义，不能按普通字符串扫。
        if c == "r" and i + 1 < n and text[i + 1] in '"#' and (
            not prev_is_ident(i) or (text[i - 1] == "b" and not prev_is_ident(i - 1))
        ):
            j = i + 1
            hashes = 0
            while j < n and text[j] == "#":
                hashes += 1
                j += 1
            if j < n and text[j] == '"':
                close = '"' + "#" * hashes
                k = text.find(close, j + 1)
                k = n if k < 0 else k + len(close)
                if strip_strings:
                    for m in range(i, k):
                        if text[m] != "\n":
                            out[m] = " "
                i = k
                continue
            i += 1
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
        elif c == "/" and i + 1 < n and text[i + 1] == "*":
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            for k in range(i, min(j, n)):
                if text[k] != "\n":
                    out[k] = " "
            i = j
        elif c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            if strip_strings:
                for k in range(i, min(j, n)):
                    if text[k] != "\n":
                        out[k] = " "
            i = j
        elif c == "'":
            if i + 2 < n and (text[i + 2] == "'" or (text[i + 1] == "\\" and i + 3 < n and text[i + 3] == "'")):
                j = i + 3 if text[i + 2] == "'" else i + 4
                if strip_strings:
                    for k in range(i, min(j, n)):
                        out[k] = " "
                i = j
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


class Source:
    def __init__(self, path: Path):
        self.path = path
        self.text = path.read_text(encoding="utf-8", errors="replace")
        self.structure = mask(self.text, strip_strings=True)
        self.nocomment = mask(self.text, strip_strings=False)
        self.newlines = [i for i, ch in enumerate(self.text) if ch == "\n"]

    def line(self, offset: int) -> int:
        return bisect.bisect_right(self.newlines, offset) + 1

    def loc(self, offset: int, root: Path) -> str:
        try:
            rel = self.path.relative_to(root).as_posix()
        except ValueError:
            rel = self.path.as_posix()
        return f"{rel}:{self.line(offset)}"


def block_bounds(src: Source, pos: int) -> tuple[int, int]:
    """Return the bounds of the `{...}` (or one expression) starting at/after pos."""
    n = len(src.structure)
    b0 = pos
    while b0 < n and src.structure[b0] in " \t\r\n":
        b0 += 1
    if b0 < n and src.structure[b0] == "{":
        depth = 0
        for k in range(b0, n):
            ch = src.structure[k]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    return b0, k + 1
        return b0, n
    depth = 0
    k = b0
    while k < n:
        ch = src.structure[k]
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            if depth == 0:
                return b0, k
            depth -= 1
        elif ch == "," and depth == 0:
            return b0, k
        elif ch == "\n":
            nxt = src.structure[k + 1: k + 200].lstrip()
            if nxt.startswith('"') and "=>" in nxt.split("\n")[0]:
                return b0, k
        k += 1
    return b0, min(n, b0 + 1200)


def parse_supported_methods(proto: Source) -> list[str]:
    struct = proto.structure
    start = struct.find("SUPPORTED_METHODS")
    if start < 0:
        return []
    open_brace = struct.find("[", start)
    if open_brace < 0:
        return []
    close = struct.find("];", open_brace)
    if close < 0:
        return []
    # String literals survive in `nocomment`; take them from the same span.
    raw = proto.text[open_brace:close]
    seen: list[str] = []
    for match in re.findall(r'"([^"]+)"', raw):
        if match not in seen:
            seen.append(match)
    return seen


def action_class(method: str) -> bool:
    last = method.split(".")[-1].rsplit("_", 1)[-1].lower()
    return last in ACTION_VERBS


def display(path: Path, root: Path) -> str:
    try:
        return path.relative_to(root).as_posix()
    except ValueError:
        return path.as_posix()


def load_known_reds(path: Path) -> tuple[dict[str, dict], str | None]:
    """读已知红台账。

    文件不存在 = 空台账（不报错：自检夹具树里没有 `scripts/`，不该因此判红）；
    文件存在但读不懂 = 返回原因，由调用方 exit 2 —— 台账坏了就是判据坏了，不能静默当空。
    """
    if not path.is_file():
        return {}, None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, OSError) as error:
        return {}, f"{error.__class__.__name__}: {error}"
    entries = data.get("entries") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        return {}, "顶层缺少 entries 数组"
    ledger: dict[str, dict] = {}
    for entry in entries:
        method = entry.get("method") if isinstance(entry, dict) else None
        if not isinstance(method, str) or not method:
            return {}, "entries 里有条目缺少 method"
        ledger[method] = entry
    return ledger, None


def label_of(entry: dict) -> str:
    attribution = entry.get("attribution")
    return ATTRIBUTION_LABEL.get(attribution, attribution or "未分类")



def dispatch_bindings(methods: Source, wanted: set[str], known: set[str],
                      unique: set[str] | None = None,
                      same_file: set[str] | None = None) -> dict[str, dict]:
    """method -> {body_start, body_end, handler, module, where} from the dispatch file.

    `unique` 是「全仓只有一个定义」的函数名集合：直接调用形态（`skills_install(...)`）
    只在名字唯一时才认，否则同名 `start` / `stop` 会被随便绑到一个无关函数上。
    `same_file` 是「在 dispatch 文件里有定义」的函数名集合：Rust 的名字解析优先同模块定义，
    `skills.install => return skills_install(ctx, &params)` 命中的就是 methods.rs 里的薄封装
    （`skills_install` 另有一份在 `skills.rs`，因此不在 `unique` 里，但同文件命中是确定的）。
    """
    found: dict[str, dict] = {}
    # 三种 dispatch 形态的模式串里都带字符串字面量：只能在「去注释、留字面量」的副本上匹配。
    # 块边界仍走 structure（字面量抹空），两者偏移一致。
    names_text = methods.nocomment

    def names_of_arm(arrow: int) -> list[str]:
        line_start = names_text.rfind("\n", 0, arrow) + 1
        return re.findall(r'"([^"]+)"', names_text[line_start:arrow])

    def bind(names: list[str], anchor: int, where_at: int) -> None:
        body_start, body_end = block_bounds(methods, anchor)
        block = methods.structure[body_start:body_end]
        call = None
        fallback = None
        # 取「最后一个像 handler 的路径调用」：返回表达式通常在臂尾，
        # 而臂首更可能是 `BrowserBridge::new()` 这类构造。
        for candidate in CALL_PATH_RE.finditer(block):
            if candidate.group(2) in NON_HANDLER_NAMES:
                continue
            fallback = candidate
            if candidate.group(2) in known:
                call = candidate
        handler = None
        module = None
        if call is not None:
            handler = call.group(2)
            module = module_of(call.group(1))
        elif unique or same_file:
            # 直接调用形态：`skills.install => return skills_install(ctx, &params).await`。
            # 名字在全仓不唯一、且本文件也没有定义时拒绝猜（`start` / `stop` 同名几十处），
            # 宁可判红让人读。
            local = same_file or set()
            names_ok = (unique or set()) | local
            bare = None
            for candidate in BARE_HANDLER_RE.finditer(block):
                if candidate.group(1) in NON_HANDLER_NAMES:
                    continue
                if candidate.group(1) not in names_ok:
                    continue
                bare = candidate
            if bare is not None:
                handler = bare.group(1)
                # 同文件有定义时优先同文件（Rust 名字解析的同模块优先），给出模块提示。
                module = methods.path.stem if handler in local else None
        if handler is None and fallback is not None:
            # 兜底仍保留路径调用的名字：即使 index 里没有，也要把它报成「定位不到」
            # （UNKNOWN，exit 2），不能被降级成 `[FAIL]` 或静默按内联臂扫描。
            handler = fallback.group(2)
            module = module_of(fallback.group(1))
        for name in names:
            found.setdefault(
                name,
                {
                    "body_start": body_start,
                    "body_end": body_end,
                    "handler": handler,
                    "module": module,
                    "where": methods.loc(where_at, ROOT),
                },
            )

    for match in ARM_RE.finditer(names_text):
        arrow = names_text.find("=>", match.start())
        if arrow < 0:
            continue
        names = [n for n in names_of_arm(arrow) if n in wanted]
        if names:
            bind(names, arrow + 2, arrow)
    for match in IF_EQ_RE.finditer(names_text):
        names = [match.group(1)] if match.group(1) in wanted else []
        if names:
            bind(names, match.end() - 1, match.start(1))
    for match in IF_MATCHES_RE.finditer(names_text):
        names = [n for n in re.findall(r'"([^"]+)"', match.group(1)) if n in wanted]
        if names:
            bind(names, match.end() - 1, match.start(1))
    return found


def index_functions(root: Path) -> dict[str, list[tuple[Source, int, int]]]:
    index: dict[str, list[tuple[Source, int, int]]] = {}
    for path in sorted((root / "core" / "src").rglob("*.rs")):
        src = Source(path)
        for match in FN_RE.finditer(src.structure):
            brace = src.structure.find("{", match.end())
            if brace < 0:
                continue
            depth = 0
            end = -1
            for k in range(brace, len(src.structure)):
                ch = src.structure[k]
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    depth -= 1
                    if depth == 0:
                        end = k + 1
                        break
            if end > 0:
                index.setdefault(match.group(1), []).append((src, match.start(), end))
    return index


def lookup(
    handler: str | None,
    module: str | None,
    index: dict[str, list[tuple[Source, int, int]]],
    root: Path,
) -> tuple[str, str] | None:
    """Locate one function body; refuse to guess when the same name is ambiguous."""
    if not handler:
        return None
    candidates = index.get(handler) or []
    if not candidates:
        return None
    if module:
        for src, start, end in candidates:
            if src.path.stem == module or src.path.parent.name == module:
                return src.nocomment[start:end], src.loc(start, root)
    if len(candidates) == 1:
        src, start, end = candidates[0]
        return src.nocomment[start:end], src.loc(start, root)
    return None


def strip_detached(text: str) -> str:
    """把 `tokio::spawn(...)` / `thread::spawn(...)` / `spawn_blocking(...)` 的参数体抹空。

    **规矩**：回读必须是**本次调用路径上同步发生**的。异步派发体里的证据不算本次调用的证据 ——
    调用方拿到 `ok` / `accepted` 时，那段代码可能还没开始跑、可能失败、可能永远不会跑。
    不抹掉它，「派发出去就立刻返回」的架构天然合规，而这是本门禁要抓的那一类。

    实际代价（这条规矩咬掉的绿）：`plans.parallel.run` 会退回红 —— 它臂里只有
    `tokio::spawn(run_plan_steps_parallel(...))`，`:2087` 的 `steps.len()` 在派发体里，
    不能算它「回读过」；成功路径上只剩 `plans_checklist` 读回 run 快照，而计划存储读不在
    token 表里（§8.4 B-5），所以照旧判红、记 `pre-existing`。

    不影响真取证：`spawn` 这个 token 本身保留（`tokio::spawn(` 的标识符不抹），所以在成功路径上
    真去拉进程的方法（`sandbox.terminal.*`、`collab.ssh.*`）不受影响。

    覆盖不到：`futures::future::lazy` 一类惰性包装，以及「存进结构体、别处再跑」的任务 ——
    那需要 AST / 类型信息，超出本门禁的正则下限（§8.4 B-2 / B-4）。宁可留着这些盲区，
    也不把「另起一个任务」当成「这次调用验证过」。
    """
    out = list(text)
    pos = 0
    while True:
        match = SPAWN_CALL_RE.search(text, pos)
        if match is None:
            break
        depth = 0
        k = match.end() - 1
        while k < len(text):
            ch = text[k]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    break
            k += 1
        for i in range(match.end(), min(k, len(text))):
            if out[i] != "\n":
                out[i] = " "
        pos = k + 1
    return "".join(out)


def tokens_in(
    text: str,
    index: dict[str, list[tuple[Source, int, int]]],
    root: Path,
    depth: int = 3,
    seen: set[str] | None = None,
    tokens: list[str] | None = None,
    infer: Infer | None = None,
    current_type: str | None = None,
) -> list[str]:
    """Tokens in this body, following wrapper calls (e.g. `exec_ssh_entry`) up to depth.

    `tokens` 由 `judge()` 按动词注入（见 `token_set_for`）：进程类动作只认进程侧证据，
    文件存在性不能当作「进程起来了」的取证，否则 `models.local.start` 会被 `is_file(` 洗绿。
    接收者方法调用（`session.kill()`）只在 `Infer` 能唯一确定解析目标时才跟（R-a/R-b/R-c）。
    """
    wanted = EVIDENCE_TOKENS if tokens is None else tokens
    # spawn 出去的背景体不算成功路径（见 `strip_detached`），先抹掉再扫。
    text = strip_detached(text)
    hits = [token for token in wanted if token in text]
    if hits or depth == 0:
        return hits
    seen = set() if seen is None else seen
    calls = [(m.group(2), module_of(m.group(1))) for m in CALL_PATH_RE.finditer(text)]
    # 同模块内的裸调用（`exec_ssh_entry(...)`）也要跟，否则薄封装会把取证藏在下一层。
    bare = [
        (m.group(1), None)
        for m in BARE_CALL_RE.finditer(text)
        if m.group(1) not in NON_HANDLER_NAMES
    ]
    # seen 按**定义点**（文件:偏移）去重，不按函数名：`plugins_mcp_rpc::start` 与
    # `mcp_launch::start` 同名却是两个函数，按名去重会把后者整条取证链掐断
    # （plugins.mcp.start/stop 的 spawn/kill/wait 实测就藏在下一层同名函数里）。
    # 环路由定义点去重 + depth 上限双重兜住。
    for name, hint in calls + bare:
        got = lookup(name, hint, index, root)
        if got is None or got[1] in seen:
            continue
        seen.add(got[1])
        hits = tokens_in(got[0], index, root, depth - 1, seen, wanted, infer, None)
        if hits:
            return hits
    if infer is not None:
        for match in RECEIVER_CALL_RE.finditer(text):
            receiver, method = match.group(1), match.group(2)
            if method in NON_HANDLER_NAMES:
                continue
            rtype = infer.receiver_type(text, receiver, current_type)
            got = infer.resolve_method(method, rtype)
            if got is None or got[2] in seen:
                continue
            seen.add(got[2])
            hits = tokens_in(got[0], index, root, depth - 1, seen, wanted, infer, got[1])
            if hits:
                return hits
    return []


def judge(root: Path) -> tuple[list[dict], list[dict], list[dict], int]:
    proto_path = root / "core" / "src" / "gateway" / "protocol.rs"
    methods_path = root / "core" / "src" / "gateway" / "methods.rs"
    if not proto_path.is_file() or not methods_path.is_file():
        return [], [], [], 0
    proto = Source(proto_path)
    methods = Source(methods_path)
    declared = parse_supported_methods(proto)
    targets = [m for m in declared if action_class(m)]
    if not targets:
        return [], [], [], len(declared)
    index = index_functions(root)
    infer = Infer(root, index)
    # 直接调用形态只认「全仓唯一函数名」或「dispatch 文件内有定义」：`skills_install(...)` 可以，
    # `start(...)` 不行（同名几十处，随便绑一个就会把无关函数体的 token 当成取证 —— 那是假绿）。
    unique = {name for name, defs in index.items() if len(defs) == 1}
    same_file = {
        name for name, defs in index.items() if any(src.path == methods.path for src, _, _ in defs)
    }
    bindings = dispatch_bindings(methods, set(targets), set(index), unique, same_file)
    ok: list[dict] = []
    missing: list[dict] = []
    unknown: list[dict] = []
    # 侧车诚实降级机制必须在**代码**里真实存在（nocomment 已剥注释，只剩真代码）：
    # sidecar_unavailable_error 是真降级函数、SIDECAR_UNAVAILABLE 是真错误码常量。
    sidecar_honest = (
        "sidecar_unavailable_error" in methods.nocomment
        and "SIDECAR_UNAVAILABLE" in methods.nocomment
    )
    for method in targets:
        binding = bindings.get(method)
        if binding is None:
            # 侧车专属方法：Rust 无假成功臂（binding=None）+ 诚实降级机制在场 →
            # sidecar-delegated 契约绿。真实执行取证在 Python 侧车（Rust 静态范围外），
            # 本门禁只核验 Rust 侧不假成功；加回假臂会让 binding 不再为 None → 落回常规扫描判红。
            if method in SIDECAR_ONLY_METHODS and sidecar_honest:
                ok.append({
                    "method": method, "handler": "<sidecar>",
                    "where": "core/src/gateway/methods.rs（侧车代理，离线诚实降级）",
                    "tokens": ["sidecar-delegated"], "verbset": verb_of(method),
                })
                continue
            unknown.append({"method": method, "why": "dispatch 形态未覆盖（methods.rs 找不到绑定）", "where": "-"})
            continue
        handler = binding.get("handler")
        arm_text = methods.nocomment[binding["body_start"]: binding["body_end"]]
        arm_where = methods.loc(binding["body_start"], root)
        if handler:
            resolved = lookup(handler, binding.get("module"), index, root)
            if resolved is None:
                unknown.append(
                    {
                        "method": method,
                        "why": f"handler `{handler}` 的源码定位不到（同名多定义或不在 core/src）",
                        "where": binding["where"],
                    }
                )
                continue
            # 臂内联代码（如 `cron.run` 直接 `publish_delivery(...)`）与 handler 函数体都算成功路径。
            body = arm_text + "\n" + resolved[0]
            where = resolved[1]
            contract_body = resolved[0]
        else:
            body = arm_text
            where = arm_where
            contract_body = arm_text
        # 诚实契约（mark/refusal/state）优先：核验响应声明字面量，不要求外部进程 token。
        # 契约只扫 handler 本体（不含派发臂），避免臂里无关 ok:true 误伤 refusal 契约。
        hits = contract_hits(method, contract_body)
        if not hits:
            hits = tokens_in(body, index, root, tokens=token_set_for(method), infer=infer)
        record = {"method": method, "handler": handler or "<inline>", "where": where, "tokens": hits,
                  "verbset": verb_of(method)}
        (ok if hits else missing).append(record)
    return ok, missing, unknown, len(declared)


def run(root: Path, known_reds_path: Path | None = None) -> int:
    ok, missing, unknown, declared = judge(root)
    total = len(ok) + len(missing) + len(unknown)
    print(f"protocol SUPPORTED_METHODS = {declared}; action-class = {total}")
    if declared == 0 or total == 0:
        print("[FAIL] 扫描面为 0：protocol.rs 读不到 SUPPORTED_METHODS，或动作类方法一条都没解析出来")
        print("RESULT FAIL reason=unmeasurable")
        return 2

    ledger_path = known_reds_path or (root / KNOWN_REDS_NAME)
    ledger, ledger_error = load_known_reds(ledger_path)
    ledger_name = display(ledger_path, root)
    if ledger_error:
        print(f"[FAIL] 已知红台账不可用（{ledger_name}）：{ledger_error}")
        print("RESULT FAIL reason=known_reds_unreadable")
        return 2

    missing_methods = {record["method"] for record in missing}
    ok_methods = {record["method"] for record in ok}
    new_reds = [record for record in missing if record["method"] not in ledger]
    known_reds = [record for record in missing if record["method"] in ledger]
    fixed = [method for method in ledger if method not in missing_methods]

    # 新破的红置顶：天天红会让所有红一起被无视，新红必须第一眼可见。
    if new_reds:
        print(f"[PINNED] 本次新破的红 {len(new_reds)} 条（不在 {ledger_name} 里）")
        for record in new_reds:
            print(
                f"  [NEW-RED] {record['method']} / verb={record['verbset']} / "
                f"handler={record['handler']} / TOKENS=NONE / {record['where']}"
            )
    else:
        print(f"[PINNED] 本次没有新破的红（{ledger_name} 覆盖全部 {len(missing)} 条）")

    print(f"[KNOWN-RED] 已在台账、本次仍红 {len(known_reds)} 条（不算 PASS，exit 1 不变）")
    for record in known_reds:
        entry = ledger[record["method"]]
        print(
            f"  [KNOWN-RED] {record['method']} {label_of(entry)}，"
            f"待 {entry.get('owner') or '未指认'} — {entry.get('why') or '台账未写原因'}"
        )

    # 修好的必须自己消失并显式报出来，否则台账会退化成永久豁免。
    print(f"[FIXED] 台账里已不再红的条目 {len(fixed)} 条（必须从 {ledger_name} 删除）")
    for method in fixed:
        entry = ledger[method]
        reason = "已拿到取证" if method in ok_methods else "已不在动作类扫描面"
        print(f"  [FIXED] {method} {label_of(entry)} — {reason}，请从 {ledger_name} 删除")

    for record in ok:
        print(f"  [PASS] {record['method']} / verb={record['verbset']} / handler={record['handler']} / tokens={','.join(record['tokens'])} / {record['where']}")
    for record in missing:
        print(f"  [FAIL] {record['method']} / verb={record['verbset']} / handler={record['handler']} / TOKENS=NONE / {record['where']}")
    for record in unknown:
        print(f"  [UNKNOWN] {record['method']} / {record['why']} / {record['where']}")
    print(
        f"SUMMARY evidence={len(ok)} no_evidence={len(missing)} unknown={len(unknown)} total={total} "
        f"known_red={len(known_reds)} new_red={len(new_reds)} fixed={len(fixed)}"
    )
    if missing:
        print("RESULT FAIL reason=no_evidence (known_red 只是老账，不是豁免)")
        return 1
    if unknown:
        print("RESULT FAIL reason=unmeasurable (UNKNOWN 不计通过，与 [SKIP] 同义)")
        return 2
    print("RESULT PASS every action-class method carries at least one evidence token")
    return 0


# ─────────────── 运行时取证：§8.3.3 九类动作采样（人工/排障用，不进闸门） ───────────────
#
# 为什么不接进 verify.sh：这些采样需要真实进程、端口与被控应用，CI 上没有这些条件，
# 硬接只会变成假绿（§8.3.6 第 4 点）。§8.3.3 给的是 PowerShell 单行形态，这里用等价实现，
# 好处是「超时 / 权限拒绝 / 命令不存在 / 无二次查询接口」能被稳定分类，而不是靠人眼辨认报错文案。
#
# 判定口径（§8.3.4）：
#   OK       = 做到
#   NOT_DONE = 没做到 —— RPC 已回 ok:true 时即为确认假成功
#   UNKNOWN  = 无法判定 —— 一律不得计通过（与 [SKIP] 同义）
PROBE_TIMEOUT = 15


def _powershell(script: str) -> tuple[int, str, str]:
    import subprocess

    try:
        done = subprocess.run(
            ["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
            timeout=PROBE_TIMEOUT,
        )
    except FileNotFoundError:
        return 2, "", "powershell 不存在"
    except subprocess.TimeoutExpired:
        return 2, "", "timeout"
    return done.returncode, done.stdout or "", done.stderr or ""


def _ps_failure(stderr: str) -> str | None:
    """把 PowerShell 的错误文案归成「无法判定」的两种原因。"""
    low = stderr.lower()
    if any(hint in low for hint in ("access is denied", "拒绝访问", "unauthorizedaccess", "权限")):
        return "permission_denied"
    if any(hint in low for hint in ("is not recognized", "commandnotfound", "找不到命令", "not found")):
        return "command_missing"
    return None


def _probe_process_alive(pid: int) -> tuple[str, str]:
    if not pid:
        return "UNKNOWN", "missing_pid"
    script = (
        f"$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue; "
        'if ($null -eq $p) { "NOT_DONE" } else { "OK $($p.ProcessName)" }'
    )
    rc, out, err = _powershell(script)
    if rc == 2:
        return "UNKNOWN", "timeout" if err == "timeout" else "powershell_unavailable"
    why = _ps_failure(err)
    if why:
        return "UNKNOWN", why
    return ("OK", out.strip()) if "OK" in out else ("NOT_DONE", "process_absent")


def _probe_process_gone(pid: int) -> tuple[str, str]:
    if not pid:
        return "UNKNOWN", "missing_pid"
    # §8.3.3：连续两次采样（间隔 1s）均为空才算停。
    script = (
        f"$a = Get-Process -Id {pid} -ErrorAction SilentlyContinue; Start-Sleep -Seconds 1; "
        f"$b = Get-Process -Id {pid} -ErrorAction SilentlyContinue; "
        'if ($a -or $b) { "NOT_DONE" } else { "OK" }'
    )
    rc, out, err = _powershell(script)
    if rc == 2:
        return "UNKNOWN", "timeout" if err == "timeout" else "powershell_unavailable"
    why = _ps_failure(err)
    if why:
        return "UNKNOWN", why
    return ("OK", out.strip()) if "OK" in out else ("NOT_DONE", "process_still_alive")


def _probe_exit_code(exe: str, args: str, expect: int) -> tuple[str, str]:
    import shlex
    import subprocess

    if not exe:
        return "UNKNOWN", "missing_exe"
    try:
        done = subprocess.run(
            [exe] + shlex.split(args or ""), capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=PROBE_TIMEOUT,
        )
    except FileNotFoundError:
        return "UNKNOWN", "command_missing"
    except PermissionError:
        return "UNKNOWN", "permission_denied"
    except subprocess.TimeoutExpired:
        return "UNKNOWN", "timeout"
    return ("OK", f"exit={done.returncode}") if done.returncode == expect else (
        "NOT_DONE", f"exit={done.returncode} expect={expect}"
    )


def _probe_port_listen(port: int) -> tuple[str, str]:
    if not port:
        return "UNKNOWN", "missing_port"
    script = (
        f"$c = @(Get-NetTCPConnection -LocalPort {port} -State Listen -ErrorAction SilentlyContinue); "
        'if ($c.Count -gt 0) { "OK $($c.Count)" } else { "NOT_DONE" }'
    )
    rc, out, err = _powershell(script)
    if rc == 2:
        return "UNKNOWN", "timeout" if err == "timeout" else "powershell_unavailable"
    why = _ps_failure(err)
    if why:
        return "UNKNOWN", why
    return ("OK", out.strip()) if "OK" in out else ("NOT_DONE", "no_listener")


def _probe_tcp_connect(port: int) -> tuple[str, str]:
    import socket

    if not port:
        return "UNKNOWN", "missing_port"
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=PROBE_TIMEOUT):
            return "OK", "connected"
    except ConnectionRefusedError:
        # §8.3.4：连接被拒（目标明确不提供服务）算「没做到」。
        return "NOT_DONE", "connection_refused"
    except (socket.timeout, TimeoutError):
        return "UNKNOWN", "timeout"
    except OSError as error:
        return "UNKNOWN", f"socket_error:{error.__class__.__name__}"


def _probe_http_health(url: str, port: int) -> tuple[str, str]:
    import socket
    import urllib.error
    import urllib.request

    target = url or (f"http://127.0.0.1:{port}/health" if port else "")
    if not target:
        return "UNKNOWN", "missing_url"
    try:
        with urllib.request.urlopen(target, timeout=PROBE_TIMEOUT) as response:
            return ("OK", f"status={response.status}") if response.status == 200 else (
                "NOT_DONE", f"status={response.status}"
            )
    except urllib.error.HTTPError as error:
        return "NOT_DONE", f"status={error.code}"
    except urllib.error.URLError as error:
        return ("NOT_DONE", "connection_refused") if isinstance(
            error.reason, ConnectionRefusedError
        ) else ("UNKNOWN", f"url_error:{error.reason}")
    except (socket.timeout, TimeoutError):
        return "UNKNOWN", "timeout"


def _probe_file_nonempty(path: str) -> tuple[str, str]:
    from pathlib import Path as _Path

    if not path:
        return "UNKNOWN", "missing_path"
    target = _Path(path)
    try:
        info = target.stat()
    except FileNotFoundError:
        return "NOT_DONE", "file_absent"
    except PermissionError:
        return "UNKNOWN", "permission_denied"
    if not target.is_file():
        return "NOT_DONE", "not_a_file"
    return ("OK", f"bytes={info.st_size}") if info.st_size > 0 else ("NOT_DONE", "empty_file")


def _probe_handle(query_command: str) -> tuple[str, str]:
    # 句柄/会话的最终状态只能靠第二个 RPC 反查（desktop.windows / terminal.list）。
    # 没有二次查询接口时按 §8.3.4 记「无法判定」，不是通过。
    import shlex
    import subprocess

    if not query_command:
        return "UNKNOWN", "no_second_query_interface"
    try:
        done = subprocess.run(
            shlex.split(query_command), capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=PROBE_TIMEOUT,
        )
    except FileNotFoundError:
        return "UNKNOWN", "command_missing"
    except PermissionError:
        return "UNKNOWN", "permission_denied"
    except subprocess.TimeoutExpired:
        return "UNKNOWN", "timeout"
    if done.returncode == 0 and done.stdout.strip():
        return "OK", f"hit={done.stdout.strip()[:200]}"
    return "NOT_DONE", "handle_not_found"


def _probe_db_row(db: str, sql: str) -> tuple[str, str]:
    import sqlite3

    if not db or not sql:
        return "UNKNOWN", "missing_db_or_sql"
    try:
        connection = sqlite3.connect(db)
        try:
            row = connection.execute(sql).fetchone()
        finally:
            connection.close()
    except PermissionError:
        return "UNKNOWN", "permission_denied"
    except sqlite3.OperationalError as error:
        text = str(error).lower()
        if "no such table" in text or "no such column" in text:
            return "NOT_DONE", f"absent:{error}"
        return "UNKNOWN", f"sqlite_error:{error}"
    present = bool(row) and bool(row[0])
    return ("OK", f"row={row}") if present else ("NOT_DONE", "row_absent")


PROBES = {
    "process-alive": lambda a: _probe_process_alive(a.pid),
    "process-gone": lambda a: _probe_process_gone(a.pid),
    "exit-code": lambda a: _probe_exit_code(a.exe, a.args, a.expect),
    "port-listen": lambda a: _probe_port_listen(a.port),
    "tcp-connect": lambda a: _probe_tcp_connect(a.port),
    "http-health": lambda a: _probe_http_health(a.url, a.port),
    "file-nonempty": lambda a: _probe_file_nonempty(a.path),
    "handle": lambda a: _probe_handle(a.query_command),
    "db-row": lambda a: _probe_db_row(a.db, a.sql),
}
PROBE_EXIT = {"OK": 0, "NOT_DONE": 1, "UNKNOWN": 2}


def probe(args) -> int:
    verdict, detail = PROBES[args.probe](args)
    print(f"PROBE {args.probe} = {verdict} reason={detail}")
    if verdict == "UNKNOWN":
        print("NOTE UNKNOWN 不得计通过（§8.3.4：与 [SKIP] 同义）")
    return PROBE_EXIT[verdict]


# ───────────────────────── self-test（正反 fixture） ─────────────────────────

PROTO_FIXTURE = """\
pub const SUPPORTED_METHODS: &[&str] = &[
    "models.local.start",
    "models.local.stop",
];
"""

METHODS_FIXTURE = """\
pub fn dispatch_rust(method: &str, params: &Value) -> Value {
    match method {
        "models.local.start" => {
            local_models::local_set_started(&params, true)
        }
        "models.local.stop" => {
            local_models::local_set_started(&params, false)
        }
        other => json!({ "ok": false, "error": other }),
    }
}
"""

# 反例：审计报告 §7.3 认定的原始实现——只写内存标记 + 落盘，不启动/停止任何进程。
RED_HANDLER = """\
pub fn local_set_started(params: &Value, started: bool) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    let mut store = LocalModelStore::load();
    let Some(m) = store.managed.get_mut(id) else {
        return json!({ "ok": false, "error": "未管理该模型" });
    };
    m.started = started;
    if let Err(error) = store.save() {
        return json!({ "ok": false, "error": error });
    }
    json!({ "ok": true, "started": started })
}
"""

# 正例：同一个方法，成功路径上有真进程启停取证（spawn / try_wait / 退出码）。
GREEN_HANDLER = """\
pub fn local_set_started(params: &Value, started: bool) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    let mut store = LocalModelStore::load();
    let mut child = match Command::new("ollama").arg("serve").spawn() {
        Ok(child) => child,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }),
    };
    let exited = match child.try_wait() {
        Ok(Some(status)) => !status.success(),
        Ok(None) => false,
        Err(_) => true,
    };
    if exited {
        return json!({ "ok": false, "error": "进程启动后立即退出" });
    }
    let _ = &mut store;
    let _ = id;
    json!({ "ok": true, "pid": child.id() })
}
"""


# 直接调用形态：臂里只有一个裸调用（没有 `::` 路径）。修前只认路径调用，这条会被判 <inline>。
DIRECT_PROTO = """\
pub const SUPPORTED_METHODS: &[&str] = &[
    "models.local.start",
];
"""

DIRECT_METHODS = """\
pub fn dispatch_rust(method: &str, ctx: &Ctx, params: &Value) -> Value {
    match method {
        "models.local.start" => return local_set_started(ctx, &params),
        other => json!({ "ok": false, "error": other }),
    }
}
"""

# 只有 tokio::spawn 的参数体里有取证：派发出去的工作在 RPC 返回之后才跑，不算成功路径。
SPAWN_PROTO = """\
pub const SUPPORTED_METHODS: &[&str] = &[
    "plans.parallel.run",
];
"""

SPAWN_METHODS = """\
pub fn dispatch_rust(method: &str, ctx: &Ctx, params: &Value) -> Value {
    match method {
        "plans.parallel.run" => return plans_parallel_run(ctx, &params),
        other => json!({ "ok": false, "error": other }),
    }
}
"""

SPAWN_HANDLER = """\
pub fn plans_parallel_run(_ctx: &Ctx, params: &Value) -> Value {
    let rid = params.get("runId");
    tokio::spawn(async move {
        let mut child = Command::new("worker").spawn().unwrap();
        let _code = child.try_wait();
        let _ = rid;
    });
    json!({ "ok": true, "accepted": true })
}
"""


def build_fixture(tmp: Path, handler: str, methods_text: str = METHODS_FIXTURE, proto_text: str = PROTO_FIXTURE) -> Path:
    gateway = tmp / "core" / "src" / "gateway"
    gateway.mkdir(parents=True, exist_ok=True)
    (gateway / "protocol.rs").write_text(proto_text, encoding="utf-8")
    (gateway / "methods.rs").write_text(methods_text, encoding="utf-8")
    (gateway / "local_models.rs").write_text(handler, encoding="utf-8")
    return tmp


def capture_run(root: Path, known_reds_path: Path | None = None) -> tuple[int, str]:
    """夹具扫描的逐行输出不落进闸门日志 —— 否则真实红与被喂红的 fixture 混在一起。"""
    import contextlib
    import io

    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        rc = run(root, known_reds_path)
    return rc, buffer.getvalue()


def quiet_run(root: Path) -> int:
    return capture_run(root)[0]


def write_ledger(path: Path, methods: list[str]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "version": 1,
        "entries": [
            {
                "method": method,
                "attribution": "true-defect",
                "owner": "self-test 夹具",
                "why": "自检用台账条目",
            }
            for method in methods
        ],
    }
    path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    return path


def self_test() -> int:
    """喂夹具自证判据会咬人（25 条），名字写清期望的退出码。

    其中三条专打「绑定/可达性放宽」，规矩是：**回读必须是本次调用路径上同步发生的**。
    `"detached"` 那条夹具把唯一的取证（`try_wait` / `spawn` 的返回值）放进 `tokio::spawn`
    的参数体里，RPC 臂本身只 `return plans_parallel_run(...)` —— 期望 **exit 1（判红）**。
    它守的就是 `plans.parallel.run` 那次假绿：派发体跑不跑、跑成什么样都不在本次调用里验证，
    所以「另起一个任务」不能算取证。改名或删掉这条夹具，等于把那条规矩悄悄撤回。
    """
    checks: list[tuple[str, bool]] = []
    tmp = Path(tempfile.mkdtemp(prefix="action-evidence-selftest-"))
    try:
        red = build_fixture(tmp / "red", RED_HANDLER)
        rc = quiet_run(red)
        checks.append(("原始实现（只写标记）判红", rc == 1))

        green = build_fixture(tmp / "green", GREEN_HANDLER)
        rc = quiet_run(green)
        checks.append(("真进程启停取证（spawn+try_wait+exit）判绿", rc == 0))

        # 单独摘掉取证：把正例里的三个 token 换掉，必须重新翻红。
        stripped = (
            GREEN_HANDLER.replace("spawn()", "start_nothing()")
            .replace("try_wait()", "no_wait()")
            .replace(".success()", ".is_ok()")
        )
        rc = quiet_run(build_fixture(tmp / "stripped", stripped))
        checks.append(("摘掉取证 token 后由绿翻红", rc == 1))

        # handler 定位不到 -> 无法判定（exit 2），不得算通过。
        orphan = METHODS_FIXTURE.replace(
            "local_models::local_set_started(&params, true)",
            "local_models::nowhere_to_be_found(&params, true)",
        )
        rc = quiet_run(build_fixture(tmp / "orphan", GREEN_HANDLER, methods_text=orphan))
        checks.append(("handler 定位不到 -> exit 2（无法判定）", rc == 2))

        # 直接调用形态（`return local_set_started(ctx, &params)`）：名字全仓唯一时必须能绑上并判绿。
        rc = quiet_run(
            build_fixture(tmp / "direct", GREEN_HANDLER, methods_text=DIRECT_METHODS,
                          proto_text=DIRECT_PROTO)
        )
        checks.append(("直接调用形态（裸调用、名字唯一）可绑定并判绿", rc == 0))

        # 同名多定义且不在 dispatch 文件里：拒绝猜，退回扫臂本身 -> 臂里无 token，判红。
        ambiguous = build_fixture(tmp / "ambiguous", GREEN_HANDLER, methods_text=DIRECT_METHODS,
                                  proto_text=DIRECT_PROTO)
        (ambiguous / "core" / "src" / "gateway" / "skills.rs").write_text(
            "pub fn local_set_started(_ctx: &Ctx, _params: &Value) -> Value {\n"
            '    json!({ "ok": true })\n'
            "}\n",
            encoding="utf-8",
        )
        rc = quiet_run(ambiguous)
        checks.append(("同名多定义、dispatch 文件外也有定义 -> 拒绝猜并判红", rc == 1))

        # 取证只出现在 tokio::spawn 的参数体里：派发出去的工作不算成功路径，必须判红。
        rc = quiet_run(
            build_fixture(tmp / "detached", SPAWN_HANDLER, methods_text=SPAWN_METHODS,
                          proto_text=SPAWN_PROTO)
        )
        checks.append(("取证只在 tokio::spawn 参数体里 -> 判红（不算成功路径）", rc == 1))

        # 扫描面为 0 -> exit 2，绝不冒充通过。
        empty_proto = "pub const SUPPORTED_METHODS: &[&str] = &[];\n"
        rc = quiet_run(build_fixture(tmp / "empty", GREEN_HANDLER, proto_text=empty_proto))
        checks.append(("扫描面为 0 -> exit 2", rc == 2))

        # 非动作类方法不进扫描面：只剩只读方法时 total=0，仍必须 exit 2 而不是绿。
        readonly_proto = 'pub const SUPPORTED_METHODS: &[&str] = &["models.local.list"];\n'
        rc = quiet_run(build_fixture(tmp / "readonly", GREEN_HANDLER, proto_text=readonly_proto))
        checks.append(("无动作类方法 -> exit 2", rc == 2))

        # 运行时取证的分类：UNKNOWN 必须是 exit 2，不能被当成通过。
        probe_dir = tmp / "probe"
        probe_dir.mkdir(parents=True, exist_ok=True)
        good = probe_dir / "artifact.bin"
        good.write_bytes(b"x")
        empty = probe_dir / "empty.bin"
        empty.write_bytes(b"")
        checks.append(("产物取证：非空 -> OK", PROBE_EXIT[_probe_file_nonempty(str(good))[0]] == 0))
        checks.append(
            ("产物取证：0 字节 -> NOT_DONE",
             PROBE_EXIT[_probe_file_nonempty(str(empty))[0]] == 1)
        )
        checks.append(
            ("产物取证：不存在 -> NOT_DONE",
             PROBE_EXIT[_probe_file_nonempty(str(probe_dir / "absent"))[0]] == 1)
        )
        checks.append(
            ("句柄取证：无二次查询接口 -> UNKNOWN(exit 2)",
             PROBE_EXIT[_probe_handle("")[0]] == 2)
        )

        # 已知红台账三条语义：新红置顶可见、老账不算豁免、修好必须 [FIXED] 消失。
        rc, out = capture_run(red, write_ledger(tmp / "ledger-empty.json", []))
        checks.append((
            "空台账：红判 [NEW-RED] 且 exit 1",
            rc == 1 and "[NEW-RED] models.local.start" in out,
        ))

        hit = write_ledger(tmp / "ledger-hit.json", ["models.local.start", "models.local.stop"])
        rc, out = capture_run(red, hit)
        checks.append((
            "台账命中：判 [KNOWN-RED]、无 [NEW-RED]、exit 1 不变",
            rc == 1 and "[KNOWN-RED] models.local.start" in out and "[NEW-RED]" not in out,
        ))

        rc, out = capture_run(green, hit)
        checks.append((
            "台账条目已修好：判 [FIXED] 且 exit 0",
            rc == 0 and "[FIXED] models.local.start" in out,
        ))

        broken = tmp / "ledger-broken.json"
        broken.write_text("{ not json", encoding="utf-8")
        checks.append(("台账读不懂 -> exit 2（无法判定）", capture_run(red, broken)[0] == 2))

        # ── 2026-11-16 精度补强的咬人夹具 ──────────────────────────────────
        def write_rs(root: Path, rel: str, text: str) -> None:
            target = root / "core" / "src" / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(text, encoding="utf-8")

        # 同名不同模块：plugins_mcp_rpc::start → mcp_launch::start（真 spawn 在下一层）。
        # seen 按函数名去重会掐断这条链（修前红）；按定义点去重后必须绿。
        mod_root = tmp / "module-chain"
        write_rs(mod_root, "gateway/protocol.rs",
                 'pub const SUPPORTED_METHODS: &[&str] = &["plugins.mcp.start"];\n')
        write_rs(mod_root, "gateway/methods.rs",
                 'pub fn dispatch_rust(method: &str, params: &Value) -> Value {\n'
                 '    match method {\n'
                 '        "plugins.mcp.start" => plugins_mcp_rpc::start(&params),\n'
                 '        other => json!({ "ok": false, "error": other }),\n'
                 '    }\n}\n')
        write_rs(mod_root, "gateway/plugins_mcp_rpc.rs",
                 'pub fn start(params: &Value) -> Value {\n    mcp_launch::start(params)\n}\n')
        write_rs(mod_root, "plugins/mcp_launch.rs",
                 'pub fn start(params: &Value) -> Value {\n'
                 '    let mut child = Command::new("x").spawn().unwrap();\n'
                 '    let _ = params;\n'
                 '    json!({ "ok": true, "pid": child.id() })\n}\n')
        checks.append(("同名不同模块的取证链（定义点去重）判绿", quiet_run(mod_root) == 0))

        # 诚实标记契约：带 managed:false / running_marked 声明 -> 绿。
        green_mark = (
            'pub fn local_set_started(params: &Value, started: bool) -> Value {\n'
            '    let id = params.get("id").and_then(Value::as_str).unwrap_or("");\n'
            '    let mut store = LocalModelStore::load();\n'
            '    let Some(m) = store.managed.get_mut(id) else {\n'
            '        return json!({ "ok": false, "error": "未管理该模型" });\n'
            '    };\n'
            '    m.started = started;\n'
            '    if let Err(error) = store.save() {\n'
            '        return json!({ "ok": false, "error": error });\n'
            '    }\n'
            '    json!({ "ok": true, "started": started, "running_marked": started,\n'
            '            "managed": false, "note": "仅记录运行标记" })\n}\n'
        )
        checks.append(("诚实标记契约（带 managed:false 声明）判绿",
                       quiet_run(build_fixture(tmp / "mark-green", green_mark)) == 0))
        # 带声明却夹带假 pid -> 契约 forbidden 命中 -> 红。
        fake_pid = green_mark.replace('"note": "仅记录运行标记"',
                                      '"pid": 123, "note": "仅记录运行标记"')
        checks.append(("标记契约夹带假 pid -> 判红",
                       quiet_run(build_fixture(tmp / "mark-pid", fake_pid)) == 1))

        # 诚实拒绝契约：ok:false + QUEUE_NO_EXECUTOR、无 ok:true -> 绿。
        refusal_proto = 'pub const SUPPORTED_METHODS: &[&str] = &["queue.start"];\n'
        refusal_methods = (
            'pub fn dispatch_rust(method: &str, params: &Value) -> Value {\n'
            '    match method {\n'
            '        "queue.start" => queue_rpc::queue_start(&params),\n'
            '        other => json!({ "ok": false, "error": other }),\n'
            '    }\n}\n'
        )
        refusal_handler = (
            'pub fn queue_start(params: &Value) -> Value {\n'
            '    let id = params.get("id").and_then(Value::as_str).unwrap_or("");\n'
            '    let _ = id;\n'
            '    json!({ "ok": false, "code": "QUEUE_NO_EXECUTOR", "error": "队列没有执行器" })\n}\n'
        )
        ref_root = build_fixture(tmp / "refusal-green", refusal_handler,
                                 methods_text=refusal_methods, proto_text=refusal_proto)
        write_rs(ref_root, "gateway/queue_rpc.rs", refusal_handler)
        checks.append(("诚实拒绝契约（ok:false + 稳定码）判绿", quiet_run(ref_root) == 0))
        refusal_fake = refusal_handler.replace('"error": "队列没有执行器"',
                                               '"error": "队列没有执行器", "ok": true')
        ref_fake = build_fixture(tmp / "refusal-fake", refusal_fake,
                                 methods_text=refusal_methods, proto_text=refusal_proto)
        write_rs(ref_fake, "gateway/queue_rpc.rs", refusal_fake)
        checks.append(("拒绝契约夹带 ok:true -> 判红", quiet_run(ref_fake) == 1))

        # 侧车专属：无假成功臂 + 诚实降级机制在场 -> 绿。
        sidecar_proto = 'pub const SUPPORTED_METHODS: &[&str] = &["skills.deps.install"];\n'
        sidecar_methods = (
            'pub const SIDECAR_UNAVAILABLE: &str = "SIDECAR_UNAVAILABLE";\n'
            'fn sidecar_unavailable_error(method: &str) -> Value {\n'
            '    json!({ "ok": false, "code": SIDECAR_UNAVAILABLE, "error": method })\n}\n'
            'pub fn dispatch_rust(method: &str, params: &Value) -> Value {\n'
            '    match method {\n'
            '        other => sidecar_unavailable_error(other),\n'
            '    }\n}\n'
        )
        sc_root = build_fixture(tmp / "sidecar-green", GREEN_HANDLER,
                                methods_text=sidecar_methods, proto_text=sidecar_proto)
        checks.append(("侧车专属（无假臂 + 诚实降级）判绿", quiet_run(sc_root) == 0))
        # 侧车专属却加回假 ok:true 臂 -> binding 不再 None -> 常规扫描判红。
        sidecar_fake_methods = (
            'pub const SIDECAR_UNAVAILABLE: &str = "SIDECAR_UNAVAILABLE";\n'
            'fn sidecar_unavailable_error(method: &str) -> Value {\n'
            '    json!({ "ok": false, "code": SIDECAR_UNAVAILABLE, "error": method })\n}\n'
            'pub fn dispatch_rust(method: &str, params: &Value) -> Value {\n'
            '    match method {\n'
            '        "skills.deps.install" => local_models::local_set_started(&params, true),\n'
            '        other => sidecar_unavailable_error(other),\n'
            '    }\n}\n'
        )
        sc_fake = build_fixture(tmp / "sidecar-fake", RED_HANDLER,
                                methods_text=sidecar_fake_methods, proto_text=sidecar_proto)
        checks.append(("侧车专属加回假成功臂 -> 判红", quiet_run(sc_fake) == 1))

        # 接收者/路径下一层的真回读（install_yaml 唯一名 + .len() 回读）-> 绿。
        install_proto = 'pub const SUPPORTED_METHODS: &[&str] = &["skills.install"];\n'
        install_methods = (
            'pub fn dispatch_rust(method: &str, params: &Value) -> Value {\n'
            '    match method {\n'
            '        "skills.install" => skills::skills_install(&params),\n'
            '        other => json!({ "ok": false, "error": other }),\n'
            '    }\n}\n'
        )
        ins_root = build_fixture(tmp / "install-readback", GREEN_HANDLER,
                                 methods_text=install_methods, proto_text=install_proto)
        write_rs(ins_root, "gateway/skills.rs",
                 'pub fn skills_install(params: &Value) -> Value {\n'
                 '    let content = params.get("content").and_then(Value::as_str).unwrap_or("");\n'
                 '    loader::install_yaml(content)\n}\n')
        write_rs(ins_root, "skills/loader.rs",
                 'pub fn install_yaml(content: &str) -> Value {\n'
                 '    let dest = std::path::Path::new("x.yaml");\n'
                 '    std::fs::write(dest, content).unwrap();\n'
                 '    let landed = std::fs::read(dest).unwrap();\n'
                 '    if landed.len() != content.len() {\n'
                 '        return json!({ "ok": false, "error": "回读不符" });\n'
                 '    }\n'
                 '    json!({ "ok": true })\n}\n')
        checks.append(("下一层真回读（install_yaml + .len()）判绿", quiet_run(ins_root) == 0))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    bad = [name for name, passed in checks if not passed]
    for name, passed in checks:
        print(f"  [{'PASS' if passed else 'FAIL'}] {name}")
    print(f"SELFTEST {'PASS' if not bad else 'FAIL'} cases={len(checks)} mismatched={len(bad)}")
    return 0 if not bad else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="动作类 RPC 外部副作用取证门禁")
    parser.add_argument("--root", default=None, help="扫描根（默认仓库根，自检/夹具用）")
    parser.add_argument("--known-reds", default=None,
                        help=f"已知红台账（默认 <root>/{KNOWN_REDS_NAME}）")
    parser.add_argument("--self-test", action="store_true", help="用正反 fixture 自证判据会咬人")
    parser.add_argument("--probe", choices=sorted(PROBES),
                        help="运行时取证（§8.3.3 九类采样；人工排障用，不进 verify.sh）")
    parser.add_argument("--pid", type=int, default=0)
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--exe", default="")
    parser.add_argument("--args", default="")
    parser.add_argument("--expect", type=int, default=0)
    parser.add_argument("--path", default="")
    parser.add_argument("--url", default="")
    parser.add_argument("--db", default="")
    parser.add_argument("--sql", default="")
    parser.add_argument("--query-command", default="")
    args = parser.parse_args()
    if args.probe:
        return probe(args)
    if args.self_test:
        return self_test()
    root = Path(args.root).resolve() if args.root else ROOT
    ledger = Path(args.known_reds).resolve() if args.known_reds else None
    return run(root, ledger)


if __name__ == "__main__":
    reconfigure()
    raise SystemExit(main())
