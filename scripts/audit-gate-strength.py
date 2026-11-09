#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""audit-gate-strength.py — 门禁强度自审：不问「检查过了吗」，问「它能不能失败」。

为什么需要这一层
----------------
本仓在 2026-11 亲历过两次「结构上无法失败的检查」，都不是代码 bug，而是
**闸门自己坏了**：

  ① scripts/check-doc-cli-drift.py 的 handler_bodies() 用 `\\nfn\\s+` 找处理器，
     而 program.rs 里的处理器全是 `async fn` —— dispatcher 集合恒为空，
     Tier 2 从未触发。它一直是绿的，因为它在检查一个空集合。
  ② scripts/verify.sh 的 run_py_doc_check 把「脚本不存在」记进 SKIPPED，
     于是删掉或改名一道门禁脚本，--all 只多一条「跳过」，汇总照样全绿。

单条门禁再严也挡不住这两种。这一层只做四条可机械判定的检查：

  F1 调度表登记的脚本必须存在（verify.sh 里出现过的 scripts/<name>.<py|mjs|sh>）
  F2 调度调用点上不得 `|| true` / `|| :` / `|| echo` 吞掉退出码
  F3 脚本不得 `except ...: pass|...` 吞掉异常
  F4 脚本必须有「失败词汇」：sys.exit( / SystemExit / raise / 打印 [FAIL]
     —— 一个从不 exit、从不 raise、也不打印 [FAIL] 的检查只可能永远绿

  W1（只报不拦，棘轮）没有 --self-check：无法自证「故意违规时会红」。

判据刻意保守：宁可漏报也不误报 —— 会被放宽的门禁等于没有门禁，噪声大的
检查最后都是被注释掉而不是被修好。

用法：
    python scripts/audit-gate-strength.py                 # 审本仓
    python scripts/audit-gate-strength.py --self-check    # 先用故意违规的样例自证
    python scripts/audit-gate-strength.py --root DIR      # 审别的树（调试用）

退出码：0 无硬性发现；1 有硬性发现；2 自检失败（本脚本自己不可信）。
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import tempfile

# --- 输出编码：Windows cp936 下不重设会在打印中文/符号时抛 UnicodeEncodeError ---
def _utf8(stream):
    if hasattr(stream, "reconfigure"):
        stream.reconfigure(encoding="utf-8", errors="replace")


_utf8(sys.stdout)
_utf8(sys.stderr)

# verify.sh 里出现的脚本路径即「被调度的门禁」。
SCHEDULED_RE = re.compile(r"scripts/[A-Za-z0-9_.\-]+\.(?:py|mjs|sh)")

# 调度调用点：吞退出码的写法（`|| return 1` 是合法的，不在其中）。
DISPATCH_RE = re.compile(r"\b(?:run_check|run_tests|run_py_doc_check)\b")
SWALLOW_CALL_RE = re.compile(r"\|\|\s*(?:true|:)\b|\|\|\s*echo\b")

# `except ...:` 紧跟 `pass` / `...`（允许中间有空行与缩进）。
SWALLOW_EXC_RE = re.compile(
    r"^[ \t]*except[^\n]*:[ \t]*\n(?:[ \t]*\n)*[ \t]*(?:pass|\.\.\.)[ \t]*$",
    re.MULTILINE,
)

# 失败词汇：任一条存在即认为该脚本「有能力变红」。
FAILURE_VOCAB = ("sys.exit(", "SystemExit", "process.exit(", "raise ", "[FAIL]")

SELF_CHECK_RE = re.compile(r"--self-check|--selftest|\bself_check\b|\bselftest\b")


def read_text(path):
    """按 UTF-8 读，失败返回 None（不抛，交由调用方判定）。"""
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


def code_lines(text):
    """丢掉整行注释，只留可执行行。

    为什么要剥：verify.sh 的注释里大量引用门禁脚本名（讲历史、讲为什么这么写），
    其中可能提到后来被删或还没写的脚本。若把注释也当调度表，F1 会因一句注释误红
    —— 而被误报的红闸门，最后都是被人注释掉而不是被修好。
    """
    kept = []
    for line in text.splitlines():
        if line.lstrip().startswith("#"):
            continue
        kept.append(line)
    return "\n".join(kept)


def scheduled_scripts(root):
    """从 verify.sh 抽出被调度的脚本集合（相对路径，posix 分隔）。"""
    verify = os.path.join(root, "scripts", "verify.sh")
    text = read_text(verify)
    if text is None:
        return None
    return sorted(set(SCHEDULED_RE.findall(code_lines(text).replace("\\", "/"))))


def dispatch_swallows(verify_text):
    """返回 [(lineno, line)]：调度调用点上的吞退出码写法。"""
    hits = []
    for i, line in enumerate(verify_text.splitlines(), 1):
        if line.lstrip().startswith("#"):
            continue
        if not DISPATCH_RE.search(line):
            continue
        if SWALLOW_CALL_RE.search(line):
            hits.append((i, line.strip()))
    return hits


def audit_script(rel_path, text):
    """审一个门禁脚本，返回 (hard, warn) 两个 [(code, detail)] 列表。"""
    hard, warn = [], []

    if SWALLOW_EXC_RE.search(text):
        hard.append(("F3", "存在 `except ...: pass` —— 异常被吞，失败路径断在这里"))

    if not any(v in text for v in FAILURE_VOCAB):
        hard.append(
            (
                "F4",
                "没有任何失败词汇（sys.exit / SystemExit / raise / [FAIL]）"
                " —— 这种脚本只可能永远绿",
            )
        )

    if not SELF_CHECK_RE.search(text):
        warn.append(("W1", "没有 --self-check，无法自证「故意违规时会红」"))

    return hard, warn


def run(root):
    """返回 (hard_total, warn_total)。"""
    hard_total = 0
    warn_total = 0

    scripts = scheduled_scripts(root)
    if scripts is None:
        print("[FAIL] 找不到 scripts/verify.sh —— 无调度表可审")
        return 1, 0

    print("[INFO] 调度表登记的门禁脚本 %d 个（来源：scripts/verify.sh）" % len(scripts))
    print("SCANNED=%d" % len(scripts))
    if not scripts:
        print(
            "[FAIL] 扫描面为 0：scripts/verify.sh 里没有抽到任何 scripts/*.py|mjs|sh"
            "（调度表为空或判据失效）",
            file=sys.stderr,
        )
        return 1, 0

    for rel in scripts:
        abs_path = os.path.join(root, rel.replace("/", os.sep))
        if not os.path.isfile(abs_path):
            print("[FAIL] F1 %s —— 调度表登记但文件不存在（等于静默取消一道闸）" % rel)
            hard_total += 1
            continue

        if not rel.endswith(".py"):
            print("[OK]   %s（非 Python，F3/F4 不适用）" % rel)
            continue

        text = read_text(abs_path)
        if text is None:
            print("[FAIL] F1 %s —— 存在但读不出来（权限/编码）" % rel)
            hard_total += 1
            continue

        hard, warn = audit_script(rel, text)
        for code, detail in hard:
            print("[FAIL] %s %s —— %s" % (code, rel, detail))
        for code, detail in warn:
            print("[WARN] %s %s —— %s" % (code, rel, detail))
        if not hard:
            print("[OK]   %s" % rel)

        hard_total += len(hard)
        warn_total += len(warn)

    # verify.sh 自身的吞错点
    verify_text = read_text(os.path.join(root, "scripts", "verify.sh")) or ""
    for lineno, line in dispatch_swallows(verify_text):
        print("[FAIL] F2 scripts/verify.sh:%d —— 调度调用吞掉退出码：%s" % (lineno, line))
        hard_total += 1

    print()
    print("[INFO] 硬性发现 %d 条；警告 %d 条" % (hard_total, warn_total))
    if hard_total:
        print("[FAIL] 门禁强度不足：存在「结构上无法失败」或被静默取消的检查")
    else:
        print("[OK] 所有被调度的门禁都具备可失败的路径")
    return hard_total, warn_total


def self_check():
    """用故意违规的样例证明本脚本会红，再证明正常样例不会误报。"""
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        cases = {
            # 该红：完全没有任何失败词汇
            "vacuous.py": "def main():\n    print('[OK] all good')\n    return 0\n",
            # 该红：吞异常
            "swallow.py": (
                "import sys\n"
                "def main():\n"
                "    try:\n"
                "        pass\n"
                "    except Exception:\n"
                "        pass\n"
                "    sys.exit(0)\n"
            ),
            # 不该红：有失败词汇
            "honest.py": (
                "import sys\n"
                "def main():\n"
                "    print('[FAIL] boom')\n"
                "    sys.exit(1)\n"
            ),
        }
        for name, body in cases.items():
            with open(os.path.join(tmp, name), "w", encoding="utf-8") as f:
                f.write(body)

        def hard_codes(fname):
            text = read_text(os.path.join(tmp, fname)) or ""
            hard, _ = audit_script(fname, text)
            return sorted(code for code, _ in hard)

        vacuous = hard_codes("vacuous.py")
        swallow = hard_codes("swallow.py")
        honest = hard_codes("honest.py")

        if "F4" not in vacuous:
            print("[FAIL] self-check: 无失败词汇的样例未被 F4 判红（实际 %s）" % vacuous)
            ok = False
        if "F3" not in swallow:
            print("[FAIL] self-check: 吞异常的样例未被 F3 判红（实际 %s）" % swallow)
            ok = False
        if honest:
            print("[FAIL] self-check: 正常样例被误报 %s（判据太吵，会被人关掉）" % honest)
            ok = False

    if ok:
        print("[OK] self-check: 空转样例命中 F4，吞异常样例命中 F3，正常样例零误报")
    return 0 if ok else 2


def main(argv=None):
    parser = argparse.ArgumentParser(add_help=True, description="门禁强度自审")
    parser.add_argument("--root", default=None, help="仓库根（默认本脚本上级目录）")
    parser.add_argument(
        "--self-check",
        action="store_true",
        help="先用故意违规的样例证明本脚本会红（退出码 2 = 自检失败）",
    )
    args = parser.parse_args(argv)

    if args.self_check:
        return self_check()

    root = args.root
    if root is None:
        root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    if not os.path.isdir(os.path.join(root, "scripts")):
        print("[FAIL] %s 下没有 scripts/ 目录 —— 不是本仓根？" % root)
        return 1

    hard_total, _ = run(root)
    return 1 if hard_total else 0


if __name__ == "__main__":
    sys.exit(main())
