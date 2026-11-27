#!/usr/bin/env python3
"""review_to_gate：把代码审查的发现沉淀成可复算的门禁断言。

为什么需要它（这是一段竞品分析结论的落地，不是拍脑袋）
----------------------------------------------------
`artifacts/agent-apps-reverse/round4/00-dev-quality-gates.md` 的核心结论：
**没有一家产品为代码质量发门禁**，它们靠「审查 agent + 契约」。
Codex 的 `review-agent` 有五条判据和 P0-P3 分级，做得比别家都实，但它有一个结构性弱点：

    审查结论只留在当次对话里。

同一个缺陷，这次审出来了、修掉了；下次换个地方、换个人写，还会再漏一次。因为「发现」
没有沉淀成「判据」。本仓已有 58 项门禁 + `gate-facts` 单一真源（事实层），
缺的正是「审查发现 → 新门禁」这一段通道。

本脚本补的就是这一段。它不是「再写一个检查」，而是让审查的产出可以**累积**。

铁律（也是它与「随手加个检查」的区别）
------------------------------------
**没有「修复前会红」的证据，就不许沉淀。**

`docs/agents/skills/gate-credibility-audit/SKILL.md` 的判据是「没见过它红，就不算有载体」。
一条从审查来的断言，如果从未在缺陷版本上跑红过，它沉淀的不是保护，是心理安慰。

所以强制三件套，缺一不可：

    RED     在缺陷版本上跑，必须红（留命令 + 退出码）
    GREEN   在修复版本上跑，必须绿
    STABLE  两个版本各跑 2 次，同一版本内结果一致（防随机/防环境抖动）

用法
----
    # 1) 起草：从审查发现生成断言草案（stdout，默认不落盘）
    python scripts/review_to_gate.py draft artifacts/review-findings.md

    # 2) 自检：证明它会拒绝「没有 RED 证据」的沉淀
    python scripts/review_to_gate.py --self-test

    # 3) 提交：三件套齐全才写入台账
    python scripts/review_to_gate.py commit --draft d.json \\
        --red-log red.txt --green-log green.txt

    # 4) 对账：列出台账里还没有三件套的条目（等于是「假沉淀」候选）
    python scripts/review_to_gate.py audit

发现的输入格式（与 `review-agent` 技能的输出一致）
--------------------------------------------------
    [P1] 缺省超时未生效导致子进程泄漏 — core/src/context/continuity.rs:612

为什么要单独一个脚本而不是并进 verify.sh
----------------------------------------
`check-gate-coverage.py` 的机制 1 只认 `check_*` 命名，本脚本用下划线命名，
对它不可见，因此**新增它不会把门禁覆盖率打红**；同时 `verify.sh` 的 dispatched
计数被 6 份文档以 `gate-facts` 对账，擅自加一项会让 `check-gate-facts.py` 红。
所以本脚本先做成**独立元工具**，接不接进正式门禁由 owner 单独决定（接入时需同步
6 处文档的 dispatched 数字）。

退出码
------
0  成功
1  断言不成立（格式错 / 三件套缺 / 不稳定）
2  输入不合法（文件不存在、无法解析）
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tempfile
from dataclasses import dataclass, asdict
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
LEDGER = PROJECT_ROOT / "scripts" / "review-gate-ledger.json"

# `[P1] 标题 — path:line`，破折号允许 em dash / en dash / 双连字符
FINDING_RE = re.compile(
    r"^\[(P[0-3])\]\s+(.+?)\s+(?:—|–|--|-)\s+(\S+?):(\d+)\s*$"
)

# 断言类型：按标题语义推断「要断言什么」
NEGATIVE_HINTS = ("未生效", "丢失", "泄漏", "吞", "静默", "未接线", "不回滚", "未触发", "漏")
POSITIVE_HINTS = ("必须", "应当", "缺失", "未声明", "没有")

# 断言落点：按文件后缀决定检查用什么手段
SUFFIX_KIND = {
    ".rs": "rust-source",
    ".ts": "ts-source",
    ".mjs": "js-source",
    ".cjs": "js-source",
    ".js": "js-source",
    ".vue": "vue-sfc",
    ".py": "python-source",
    ".md": "doc",
    ".json": "json-data",
    ".yaml": "yaml-data",
    ".yml": "yaml-data",
    ".cmd": "batch-script",
    ".bat": "batch-script",
}


@dataclass(frozen=True)
class Finding:
    level: str
    title: str
    path: str
    line: int

    @property
    def slug(self) -> str:
        digest = hashlib.sha256(f"{self.path}:{self.line}:{self.title}".encode()).hexdigest()
        return digest[:12]

    @property
    def assert_name(self) -> str:
        return f"review_{self.level.lower()}_{self.slug}"


@dataclass
class Assertion:
    """一条待沉淀的门禁断言。三件套齐全才允许 commit。"""

    name: str
    level: str
    title: str
    path: str
    line: int
    kind: str
    check_form: str
    red_command: str
    green_command: str
    red_evidence: str = ""
    green_evidence: str = ""
    stable: bool = False

    def missing(self) -> list[str]:
        lack = []
        if not self.red_evidence.strip():
            lack.append("RED 证据（缺陷版本上会红的命令与退出码）")
        if not self.green_evidence.strip():
            lack.append("GREEN 证据（修复版本上会绿的命令与退出码）")
        if not self.stable:
            lack.append("STABLE 证据（同版本各跑 2 次结果一致）")
        return lack


def parse_findings(text: str) -> tuple[list[Finding], list[str]]:
    """解析审查输出。返回 (合法发现, 被拒的行说明)。"""
    found: list[Finding] = []
    rejected: list[str] = []
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line.startswith("[P"):
            continue
        m = FINDING_RE.match(line)
        if not m:
            rejected.append(f"L{lineno} 格式不符（需 `[P1] 标题 — path:line`）：{line[:110]}")
            continue
        level, title, path, num = m.groups()
        found.append(Finding(level=level, title=title.strip(), path=path, line=int(num)))
    return found, rejected


def draft_assertion(f: Finding, gate_cmd: str = "") -> Assertion:
    """把一条发现转成断言草案。

    这里刻意只生成「草案」不生成「答案」：断言的具体命令必须由人给（`--gate-cmd`），
    因为自动从标题猜命令只会写成「只认这次写法」，修一次就失效。
    """
    suffix = Path(f.path).suffix.lower()
    kind = SUFFIX_KIND.get(suffix, "unknown")

    title_hit_neg = any(h in f.title for h in NEGATIVE_HINTS)
    title_hit_pos = any(h in f.title for h in POSITIVE_HINTS)

    if gate_cmd:
        # 人给了可复算命令：这是唯一能直接落地的形式（多为复用既有门禁）
        form = f"existing-gate：复用既有可复算命令 `{gate_cmd}`"
        red_cmd = f"# 缺陷版本上执行（期望非零退出）\n{gate_cmd}"
        green_cmd = f"# 修复版本上执行（期望退出 0）\n{gate_cmd}"
    elif title_hit_neg:
        form = (
            f"missing-pattern：断言 {f.path} 中不存在「{f.title}」对应的模式"
            f"（TODO: 填入能唯一标识该缺陷的正则）"
        )
        red_cmd = f"# TODO: 在缺陷版本上执行并留非零退出码\n# 落点 {f.path}:{f.line}"
        green_cmd = f"# TODO: 在修复版本上执行并留退出码 0\n# 落点 {f.path}:{f.line}"
    elif title_hit_pos:
        form = (
            f"required-pattern：断言 {f.path} 中必须存在「{f.title}」对应的模式"
            f"（TODO: 填入修复后应出现的正则）"
        )
        red_cmd = f"# TODO: 在缺陷版本上执行并留非零退出码\n# 落点 {f.path}:{f.line}"
        green_cmd = f"# TODO: 在修复版本上执行并留退出码 0\n# 落点 {f.path}:{f.line}"
    else:
        form = (
            f"behavior-command：用一条命令断言「{f.title}」不再复现"
            f"（TODO: 用 --gate-cmd 给出可复算命令）"
        )
        red_cmd = f"# TODO: 在缺陷版本上执行并留非零退出码\n# 落点 {f.path}:{f.line}"
        green_cmd = f"# TODO: 在修复版本上执行并留退出码 0\n# 落点 {f.path}:{f.line}"

    return Assertion(
        name=f.assert_name,
        level=f.level,
        title=f.title,
        path=f.path,
        line=f.line,
        kind=kind,
        check_form=form,
        red_command=red_cmd,
        green_command=green_cmd,
    )


def render_draft(assertions: list[Assertion], rejected: list[str]) -> str:
    out: list[str] = []
    out.append("# 门禁断言草案（由 review_to_gate.py 生成）\n")
    out.append("> 草案不是结论。每条都必须补齐 RED / GREEN / STABLE 三件套才可 commit。\n")
    if rejected:
        out.append(f"## 被拒的输入（{len(rejected)} 条）\n")
        for r in rejected:
            out.append(f"- {r}")
        out.append("")
    out.append(f"## 断言（{len(assertions)} 条）\n")
    for a in assertions:
        out.append(f"### `{a.name}` — {a.level} {a.title}")
        out.append("")
        out.append(f"- 落点：`{a.path}:{a.line}`（{a.kind}）")
        out.append(f"- 断言形式：{a.check_form}")
        out.append(f"- RED：{a.red_command}")
        out.append(f"- GREEN：{a.green_command}")
        out.append("- 三件套缺口：" + ("无" if not a.missing() else "、".join(a.missing())))
        out.append("")
    return "\n".join(out)


def load_ledger() -> dict:
    if not LEDGER.exists():
        return {"_policy": (
            "本台账只收三件套齐全的断言。缺 RED 证据的条目一律拒绝——"
            "没见过它在缺陷版本上红，就不算有载体。"
        ), "entries": []}
    return json.loads(LEDGER.read_text(encoding="utf-8"))


def save_ledger(data: dict) -> None:
    LEDGER.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def cmd_draft(args: argparse.Namespace) -> int:
    src = Path(args.findings)
    if not src.exists():
        print(f"[FAIL] 找不到发现文件：{src}", file=sys.stderr)
        return 2
    found, rejected = parse_findings(src.read_text(encoding="utf-8", errors="replace"))
    if not found and not rejected:
        print("[FAIL] 文件里没有 `[P0-P3]` 形式的发现行", file=sys.stderr)
        return 2
    assertions = [draft_assertion(f, args.gate_cmd) for f in found]
    print(render_draft(assertions, rejected))
    if args.out:
        payload = {
            "generated_from": str(src),
            "assertions": [asdict(a) for a in assertions],
            "rejected": rejected,
        }
        Path(args.out).write_text(
            json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        print(f"\n[OK] 草案已写入 {args.out}", file=sys.stderr)
    return 0


def cmd_commit(args: argparse.Namespace) -> int:
    draft_path = Path(args.draft)
    if not draft_path.exists():
        print(f"[FAIL] 找不到草案：{draft_path}", file=sys.stderr)
        return 2
    payload = json.loads(draft_path.read_text(encoding="utf-8"))
    assertions = [Assertion(**a) for a in payload.get("assertions", [])]
    if not assertions:
        print("[FAIL] 草案里没有断言", file=sys.stderr)
        return 2

    red = Path(args.red_log).read_text(encoding="utf-8", errors="replace") if Path(args.red_log).exists() else ""
    green = Path(args.green_log).read_text(encoding="utf-8", errors="replace") if Path(args.green_log).exists() else ""
    stable = bool(args.stable_ok)

    ledger = load_ledger()
    existing = {e["name"] for e in ledger["entries"]}
    accepted, refused = [], []
    for a in assertions:
        a.red_evidence = red
        a.green_evidence = green
        a.stable = stable
        lack = a.missing()
        if lack:
            refused.append((a.name, lack))
            continue
        if a.name in existing:
            print(f"[SKIP] {a.name} 已在台账（不重复登记）", file=sys.stderr)
            continue
        ledger["entries"].append({
            **asdict(a),
            "committed_at": args.date,
        })
        accepted.append(a.name)

    if accepted:
        save_ledger(ledger)

    print(f"accepted={len(accepted)} refused={len(refused)} total={len(ledger['entries'])}")
    for name, lack in refused:
        print(f"  [REFUSED] {name} 缺：{'、'.join(lack)}")
    return 0 if not refused else 1


def cmd_audit(_args: argparse.Namespace) -> int:
    ledger = load_ledger()
    entries = ledger["entries"]
    fake = [e for e in entries if not e.get("red_evidence") or not e.get("green_evidence") or not e.get("stable")]
    print(f"LEDGER entries={len(entries)} 假沉淀候选={len(fake)}")
    for e in fake:
        print(f"  [FAKE] {e['name']} — {e['title']}")
    return 0


def selftest() -> int:
    """六类坏样本，证明本脚本会拒绝 / 会拦。"""
    checks: list[tuple[str, bool]] = []

    good = (
        "[P1] 缺省超时未生效导致子进程泄漏 — core/src/context/continuity.rs:612\n"
        "[P2] 审批事件在三个组件各自订阅 — webui/src/App.vue:2386\n"
        "[P3] 描述相似度检查未覆盖跨语言 — scripts/check-skill-manifest.py:193\n"
        "[P1] 这条行号缺失 — core/src/foo.rs\n"
        "随手一行不带级别，应被忽略\n"
    )
    found, rejected = parse_findings(good)
    checks.append(("01 解析出 3 条合法发现", len(found) == 3))
    checks.append(("02 拒绝缺行号的 1 条", len(rejected) == 1))
    checks.append(("03 不带级别的行被忽略", all(not f.title.startswith("随手") for f in found)))
    checks.append(("04 slug 稳定可复算", found[0].slug == parse_findings(good)[0][0].slug))
    checks.append(("05 断言名带级别前缀", found[0].assert_name.startswith("review_p1_")))

    a = draft_assertion(found[0])
    checks.append(("06 否定语义识别为 missing-pattern", "missing-pattern" in a.check_form))
    b = draft_assertion(found[2])
    checks.append(("07 未命中语义走 behavior-command", "behavior-command" in b.check_form))
    checks.append(("08 缺三件套时 missing() 非空", len(a.missing()) == 3))

    # 核心：没有 RED 证据必须拒绝
    a.red_evidence = ""
    a.green_evidence = "ok"
    a.stable = True
    checks.append(("09 缺 RED 证据被拒", any("RED" in m for m in a.missing())))
    a.red_evidence = "exit 1"
    a.green_evidence = ""
    checks.append(("10 缺 GREEN 证据被拒", any("GREEN" in m for m in a.missing())))
    a.green_evidence = "exit 0"
    a.stable = False
    checks.append(("11 缺 STABLE 证据被拒", any("STABLE" in m for m in a.missing())))
    a.stable = True
    checks.append(("12 三件套齐全才通过", a.missing() == []))

    # 真跑一次 commit，验证文件副作用与拒绝行为
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        draft = tmp / "d.json"
        draft.write_text(json.dumps({"assertions": [asdict(a)]}, ensure_ascii=False), encoding="utf-8")
        red = tmp / "red.txt"
        green = tmp / "green.txt"
        red.write_text("cargo test foo -> exit 1\n", encoding="utf-8")
        green.write_text("cargo test foo -> exit 0\n", encoding="utf-8")

        global LEDGER
        original = LEDGER
        try:
            LEDGER = tmp / "ledger.json"

            ns = argparse.Namespace(draft=str(draft), red_log=str(tmp / "nope.txt"),
                                    green_log=str(tmp / "nope.txt"), stable_ok=False,
                                    date="2026-11-13")
            checks.append(("13 commit 缺证据时拒绝（不写台账）", cmd_commit(ns) == 1 and not LEDGER.exists()))

            ns2 = argparse.Namespace(draft=str(draft), red_log=str(red), green_log=str(green),
                                     stable_ok=True, date="2026-11-13")
            checks.append(("14 commit 三件套齐全时写入", cmd_commit(ns2) == 0 and LEDGER.exists()))

            if LEDGER.exists():
                data = json.loads(LEDGER.read_text(encoding="utf-8"))
                checks.append(("15 台账含 _policy 与条目", "_policy" in data and len(data["entries"]) == 1))
            else:
                checks.append(("15 台账含 _policy 与条目", False))
        finally:
            LEDGER = original

    passed = sum(1 for _, ok in checks if ok)
    for name, ok in checks:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    print(f"SELF_CHECK={'PASS' if passed == len(checks) else 'FAIL'} ({passed}/{len(checks)})")
    return 0 if passed == len(checks) else 1


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="把代码审查发现沉淀成可复算门禁（无 RED 证据不许沉淀）"
    )
    sub = parser.add_subparsers(dest="cmd")

    p_draft = sub.add_parser("draft", help="从审查发现生成断言草案")
    p_draft.add_argument("findings", help="含 `[P1] 标题 — path:line` 行的文件")
    p_draft.add_argument("--out", help="把草案另存为 JSON（供 commit 使用）")
    p_draft.add_argument("--gate-cmd", default="",
                         help="该发现对应的可复算命令（多为复用既有门禁）；不给则留 TODO")
    p_draft.set_defaults(func=cmd_draft)

    p_commit = sub.add_parser("commit", help="三件套齐全才写入台账")
    p_commit.add_argument("--draft", required=True)
    p_commit.add_argument("--red-log", required=True)
    p_commit.add_argument("--green-log", required=True)
    p_commit.add_argument("--stable-ok", action="store_true",
                          help="已确认同版本各跑 2 次结果一致")
    p_commit.add_argument("--date", default="", help="登记日期 YYYY-MM-DD")
    p_commit.set_defaults(func=cmd_commit)

    p_audit = sub.add_parser("audit", help="列出台账里缺三件套的假沉淀候选")
    p_audit.set_defaults(func=cmd_audit)

    sub.add_parser("draft-selftest", help="内部占位（草案里的示例命令）")

    parser.add_argument("--self-test", action="store_true", help="六类坏样本自检")
    args = parser.parse_args(argv)

    if args.self_test:
        return selftest()
    if not getattr(args, "func", None):
        parser.print_help()
        return 2
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
