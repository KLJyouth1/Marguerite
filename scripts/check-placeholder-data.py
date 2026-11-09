#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# =============================================================================
# check-placeholder-data.py — 假数据守卫
# -----------------------------------------------------------------------------
# 目的：把「产品路径不得出现假数据」变成可执行判据。
#
# 扫描范围与级别：
#   · FAIL（硬拦）  : webui/src/views、components、composables、utils 的生产文件
#   · FAIL（硬拦）  : docs/ 下的占位内容；规范讨论须逐行写明豁免理由
#   · INFO（仅报告）: 下方显式列出的测试夹具目录
#   · 行内豁免      : 仅豁免带 `// fake-data-ok: <非空理由>` 的那一行，
#                     不得因为文件里出现一个标记就豁免整份文件
#
# 可疑占位模式（首版从最明确的几种开始，命中清单打印出来供人工裁决）：
#   1. 中文姓名占位：张三 / 李四 / 王五 / 赵六
#   2. Agent A / Agent B / Agent C（以及 "Agent 1"、"Agent-1" 变体）
#   3. lorem / Lorem
#   4. TODO 数据 / TODO 假数据 / mock 成员 / 示例成员
#   5. 硬编码成员数组：const MEMBERS = [...] / const members = [...] 且内含
#      姓名类字符串（上面 1/2 的字符串字面量出现在同一数组字面量内）
#   6. 非 0 的固定假统计数字：usage: 12345 / usage: 42 这类字面量
#
# 已知边界（诚实声明，不假装能判断语义）：
#   · 只抓「名字像占位」的字符串；真实但写错的数字、真实姓名的硬编码、
#     语义上合理但结构可疑的常量，无法自动区分 —— 命中清单的用途是
#     **给人看**，不是自动定罪。
#   · 占位出现在 i18n 键的默认值（:placeholder="t(...)" 的兜底）时，
#     兜底文案会被当作产品路径命中；这是首版故意从严（宁可误报待人工裁决）。
#   · 不扫描 third_party（15 万文件、全是第三方内容，不归本仓门禁）。
#
# 用法：
#   python scripts/check-placeholder-data.py
#   python scripts/check-placeholder-data.py --self-check
# =============================================================================
import argparse
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent

HARD_PATTERNS = [
    # (name, 正则) — 命中后按名字去重展示
    ("张三", re.compile(r"['\"]张三['\"]")),
    ("李四", re.compile(r"['\"]李四['\"]")),
    ("王五", re.compile(r"['\"]王五['\"]")),
    ("赵六", re.compile(r"['\"]赵六['\"]")),
    ("Agent A/B/C", re.compile(r"\bAgent[ -]?[ABC]\b")),
    ("lorem", re.compile(r"\blorem\b", re.IGNORECASE)),
    ("TODO 数据", re.compile(r"TODO[：: ]*数据")),
    ("mock 成员", re.compile(r"mock[ -]?(成员|数据)")),
]
# 硬编码成员数组：members/agents/crew 数组字面量内出现姓名类字符串即命中
NAME_STRINGS = [p for _, p in HARD_PATTERNS if p.pattern in ("['\"]张三['\"]", "['\"]李四['\"]", "['\"]王五['\"]", "['\"]赵六['\"]", r"\bAgent[ -]?[ABC]\b")]
ARRAY_OPEN_RE = re.compile(r"\b(?:const\s+)?(?:MEMBERS|members|agents|crew)\s*(?::\s*[^\n=]+)?=\s*\[")
# 固定假统计数字：5 位以上非零整数（12345 / 99999 之类），避免误伤 3 位普通常量
FIXED_USAGE_RE = re.compile(r"\b(?:usage|tokens|members|agents|calls)\s*[:：]\s*[1-9]\d{4,}\b")

TEST_FIXTURE_DIRS = (
    "webui/tests/",
    "pyengine/tests/",
    "core/tests/",
    "workbench/backend/tests/",
)
HARD_DOCS = ("docs/",)
SCAN_DIRS = (
    "webui/src",
    "docs",
    "pyengine/tests",
    "core/tests",
    "workbench/frontend/src",
    "workbench/backend",
)
SCAN_FILES = ("README.md", "README.zh-Hans.md")
# 生产代码目录（命中即 FAIL）；不得把 composables/utils 当夹具豁免。
PRODUCTION_DIRS = (
    "webui/src/views",
    "webui/src/components",
    "webui/src/composables",
    "webui/src/utils",
)
# 行内精确豁免必须写非空理由：`// fake-data-ok: <reason>`。
INLINE_ALLOW_RE = re.compile(r"//\s*fake-data-ok:\s*(\S.*)")
EXCLUDE_DIRS = {
    "node_modules", "third_party", "dist", "target", ".git",
    "__pycache__", ".venv", "venv", "assets",
}
SOURCE_EXTS = {".vue", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".py", ".rs", ".md"}


def walk_files(root: Path):
    import os

    for rel_root in SCAN_DIRS:
        base = root / rel_root
        if not base.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = [d for d in dirnames if d not in EXCLUDE_DIRS]
            for fn in filenames:
                p = Path(dirpath) / fn
                if p.suffix in SOURCE_EXTS:
                    yield p.relative_to(root).as_posix(), p
    for rel in SCAN_FILES:
        p = root / rel
        if p.is_file():
            yield rel, p


def classify(rel: str):
    """返回 (level, reason)：'fail' | 'info' | 'skip'"""
    is_test = rel.startswith(TEST_FIXTURE_DIRS)
    if rel.startswith(PRODUCTION_DIRS) and not is_test:
        return "fail", "产品路径（views/components/composables/utils）"
    if rel.startswith(HARD_DOCS):
        # 文档不再按路径宽泛豁免；规范讨论须在该行写 fake-data-ok 非空理由。
        return "fail", "文档（未逐行豁免的占位内容）"
    if is_test:
        return "info", "测试夹具（只报不拦）"
    return "skip", "范围外"


def scan_file(rel: str, text: str):
    """返回 {pattern: [(line_no, line)]}，按 pattern 去重行"""
    level, reason = classify(rel)
    if level == "skip":
        return None, level, reason
    hits = {}
    source_lines = text.splitlines()
    for name, re_ in HARD_PATTERNS:
        for m in re_.finditer(text):
            line_no = text.count("\n", 0, m.start()) + 1
            line = source_lines[line_no - 1].strip()
            if INLINE_ALLOW_RE.search(line):
                continue
            hits.setdefault(name, []).append((line_no, line[:180]))

    # 跨行追踪 members/agents/crew 数组字面量；只在数组内部、且该行含姓名类
    # 字符串时记「硬编码成员名数组」（单行数组也能命中）。
    in_array = False
    depth = 0
    for i, line in enumerate(source_lines, 1):
        allowed = bool(INLINE_ALLOW_RE.search(line))
        if not in_array and ARRAY_OPEN_RE.search(line):
            in_array = True
            depth = 1
        if in_array:
            if not allowed and any(p.search(line) for p in NAME_STRINGS):
                hits.setdefault("硬编码成员名数组", []).append((i, line.strip()[:180]))
            depth += line.count("[") - line.count("]")
            if depth <= 0:
                in_array = False
        if not allowed and FIXED_USAGE_RE.search(line):
            hits.setdefault("固定假统计数字", []).append((i, line.strip()[:180]))
    return hits, level, reason


def run_check(root: Path):
    hard_found = []
    info_found = []
    total_files = 0
    scanned = 0
    for rel, path in walk_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        scanned += 1
        hits, level, reason = scan_file(rel, text)
        if hits is None:
            continue
        total_files += 1
        for name, lines in hits.items():
            entry = (rel, name, lines)
            if level == "fail":
                hard_found.append(entry)
            else:
                info_found.append(entry)

    print(f"SCANNED={scanned}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：扫描目录下没有枚举到任何源文件", file=sys.stderr)
        return 1
    print(f"[scan] 扫描 {total_files} 个源文件；硬拦 {len(hard_found)} 处，仅报告 {len(info_found)} 处")

    for rel, name, lines in info_found:
        first = lines[0]
        print(f"[INFO] {rel} [{name}] L{first[0]}: {first[1]}")
        for ln in lines[1:3]:
            print(f"[INFO]     L{ln[0]}: {ln[1]}")
    for rel, name, lines in hard_found:
        first = lines[0]
        print(f"[FAIL] {rel} [{name}] L{first[0]}: {first[1]}")
        for ln in lines[1:3]:
            print(f"[FAIL]     L{ln[0]}: {ln[1]}")

    if hard_found:
        print(
            f"[FAIL] 假数据守卫在 {len(hard_found)} 处产品路径/文档命中可疑占位。"
            "命中清单是给人工裁决的证据：先判断是否真占位，是则换成真实数据；"
            "误报则在清单里排除或收紧模式。"
        )
        return 1
    print("[PASS] 产品路径与文档未命中占位模式（测试夹具命中仅报告不拦）")
    return 0


def self_check():
    tmp = Path(tempfile.mkdtemp(prefix="marguerite-placeholder-"))
    try:
        cases = []

        def scenario(name: str, files: dict, expect_fail: bool):
            root = tmp / name
            root.mkdir()
            for rel, body in files.items():
                p = root / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(body, encoding="utf-8")
            rc = run_check(root)
            cases.append((name, rc, expect_fail))
            return rc

        scenario(
            "product-view-张三李四",
            {"webui/src/views/FakeView.vue": "<script setup>\nconst members = ['张三', '李四']\n</script>\n"},
            True,
        )
        scenario(
            "product-component-AgentA",
            {"webui/src/components/chat/FakeCard.vue": "<script setup>\nconst agent = 'Agent A'\n</script>\n"},
            True,
        )
        scenario(
            "docs-fixed-usage",
            {"docs/fake.md": "示例：usage: 12345 字符。\n"},
            True,
        )
        scenario(
            "docs-inline-reason",
            {"docs/fake.md": "示例：usage: 12345 字符。<!-- // fake-data-ok: 守卫反例，非产品数据 -->\n"},
            False,
        )
        scenario(
            "test-fixture-dirs-only",
            {
                "webui/tests/Fixture.ts": "export const member = '李四'\n",
                "pyengine/tests/test_fixture.py": "member = '张三'\n",
            },
            False,
        )
        scenario(
            "production-mock-comment",
            {"webui/src/composables/Example.ts": "// mock 数据\nexport const probe = 1\n"},
            True,
        )
        scenario(
            "colocated-test-is-not-dir-allowlisted",
            {"webui/src/views/FakeView.test.ts": "const members = ['张三']\n"},
            True,
        )
        scenario(
            "inline-reason",
            {"webui/src/composables/Example.ts": "const agent = 'Agent A' // fake-data-ok: 协议文档样例，不进入运行数据\n"},
            False,
        )
        scenario(
            "inline-reason-is-line-scoped",
            {
                "webui/src/composables/Example.ts":
                    "const allowed = 'Agent A' // fake-data-ok: 协议文档样例\n"
                    "const blocked = 'Agent B'\n"
            },
            True,
        )
        scenario(
            "inline-empty-reason",
            {"webui/src/composables/Example.ts": "const agent = 'Agent A' // fake-data-ok:   \n"},
            True,
        )
        scenario("clean", {"webui/src/views/ChatView.vue": "<template><div /></template>\n"}, False)

        bad = 0
        for name, rc, expect_fail in cases:
            ok = (rc != 0) == expect_fail
            bad += 0 if ok else 1
            print(
                f"[SELF-CHECK] {'PASS' if ok else 'FAIL'} {name}: "
                f"simulated_exit={rc} (expected {1 if expect_fail else 0})"
            )
        if bad:
            print(f"[FAIL] 假数据守卫自检失败：{bad}/{len(cases)} 个样例不符合预期")
            return 1
        print(f"[PASS] 假数据守卫自检 {len(cases)}/{len(cases)}：产品路径/文档占位被拦，测试夹具降级为报告")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser(description="假数据守卫")
    ap.add_argument("--self-check", action="store_true", help="用临时样例证明守卫会 FAIL")
    args = ap.parse_args()
    if args.self_check:
        return self_check()
    return run_check(ROOT)


if __name__ == "__main__":
    raise SystemExit(main())
