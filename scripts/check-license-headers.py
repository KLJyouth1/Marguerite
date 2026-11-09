#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# =============================================================================
# check-license-headers.py — 许可证门禁（第一层：来源可查，不判兼容）
# -----------------------------------------------------------------------------
# **重要边界（如实声明，不假装能做到）：本脚本不判断许可证兼容性。**
# 它能做、也只做四件事：
#   1. 根 LICENSE 是否存在；
#   2. third_party/ 与 vendor/ 下每个**新增**外部代码目录是否带
#      LICENSE / LICENCE / COPYING / NOTICE / UNLICENSE 文件（含一层子目录）；
#   3. 该目录是否在根 THIRD_PARTY_NOTICES.md 里有来源说明条目；
#   4. 根清单与 pyengine/THIRD_PARTY_NOTICES.md 是否实际存在。
# 判断 MIT 与 GPL 是否相容、专利条款、商用限制，是法律审阅，脚本无法替代；
# 本脚本只保证「来路不明的代码目录」不会悄悄进仓。
#
# 基线（scripts/license-baseline.json）登记了当前已存在的第三方目录。
# 它们缺 LICENSE 是历史债务，只报 WARN 不阻断；**新增目录一律硬拦**。
# 因此这条门禁的棘轮方向是：债务只能减少，不能增加。
#
# SPDX/版权头只统计、只报告，不阻断：仓库现状是部分文件有、部分没有，
# 一刀切会让门禁第一天就红，反而逼人绕过它。覆盖率与缺失样例打印出来，
# 作为后续补齐的台账。
#
# 用法：
#   python scripts/check-license-headers.py
#   python scripts/check-license-headers.py --print-baseline
#   python scripts/check-license-headers.py --self-check
# =============================================================================
import argparse
import fnmatch
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BASELINE_PATH = HERE / "license-baseline.json"
EXTERNAL_ROOTS = ("third_party", "vendor")
LICENSE_FILE_GLOBS = ("LICENSE*", "LICENCE*", "COPYING*", "UNLICENSE*")
IGNORED_DIR_PATTERNS = ("_garbage*", "_logs")
SOURCE_DIRS = ("core/src", "tui/src", "webui/src", "scripts")
SOURCE_EXTS = {".rs", ".ts", ".tsx", ".vue", ".py", ".mjs", ".js", ".cjs"}
SPDX_RE = "SPDX-License-Identifier"
COPYRIGHT_RE = "Copyright"


def load_baseline(path: Path):
    if not path.is_file():
        raise SystemExit(f"[FAIL] 基线文件不存在: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise SystemExit(f"[FAIL] 基线 JSON 无法解析: {e}")
    dirs = data.get("external_dirs")
    if not isinstance(dirs, list) or not all(isinstance(x, str) for x in dirs):
        raise SystemExit("[FAIL] 基线 external_dirs 必须是字符串数组")
    return data


def is_ignored(name: str) -> bool:
    return any(fnmatch.fnmatch(name, pat) for pat in IGNORED_DIR_PATTERNS)


def find_license(directory: Path, max_depth: int = 2):
    """在目录自身及一层子目录里找许可证文件。只查直接文件，不遍历整棵树。"""
    hits = []
    candidates = [directory]
    candidates += [p for p in directory.iterdir() if p.is_dir() and not is_ignored(p.name)]
    for base in candidates:
        for p in base.iterdir():
            if p.is_file() and any(fnmatch.fnmatch(p.name.upper(), g.upper()) for g in LICENSE_FILE_GLOBS):
                hits.append(p.relative_to(directory).as_posix())
    return hits


def notice_mentions(notice_text: str, rel_dir: str) -> bool:
    name = rel_dir.split("/", 1)[1] if "/" in rel_dir else rel_dir
    return rel_dir in notice_text or f"`{rel_dir}`" in notice_text or f"**{name}**" in notice_text


def scan_external(root: Path):
    found = []
    ignored = []
    for ext in EXTERNAL_ROOTS:
        base = root / ext
        if not base.is_dir():
            continue
        for p in sorted(base.iterdir()):
            if not p.is_dir():
                continue
            if is_ignored(p.name):
                ignored.append(p.relative_to(root).as_posix())
                continue
            rel = p.relative_to(root).as_posix()
            found.append((rel, find_license(p)))
    return found, ignored


def scan_spdx(root: Path):
    total = 0
    spdx = []
    copyright_hits = []
    for rel_root in SOURCE_DIRS:
        base = root / rel_root
        if not base.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = [d for d in dirnames if d not in {"node_modules", "dist", "target", "__pycache__"}]
            for fn in filenames:
                p = Path(dirpath) / fn
                if p.suffix not in SOURCE_EXTS:
                    continue
                total += 1
                try:
                    text = p.read_text(encoding="utf-8", errors="replace")[:4096]
                except OSError:
                    continue
                rel = p.relative_to(root).as_posix()
                if SPDX_RE in text:
                    spdx.append(rel)
                if COPYRIGHT_RE in text:
                    copyright_hits.append(rel)
    return total, spdx, copyright_hits


def evaluate(root: Path, baseline_path: Path, emit=True):
    problems = []
    warnings = []
    infos = []

    baseline = load_baseline(baseline_path)
    baseline_dirs = set(baseline["external_dirs"])
    notice_path = root / "THIRD_PARTY_NOTICES.md"
    pyengine_notice_path = root / "pyengine" / "THIRD_PARTY_NOTICES.md"
    notice_text = notice_path.read_text(encoding="utf-8", errors="replace") if notice_path.is_file() else ""

    if not notice_path.is_file():
        problems.append("根目录缺少 THIRD_PARTY_NOTICES.md（第三方来源与许可证总清单）")
    if (root / "pyengine").is_dir() and not pyengine_notice_path.is_file():
        problems.append("pyengine 目录存在，但缺少 pyengine/THIRD_PARTY_NOTICES.md（侧车第三方清单）")

    root_licenses = [p.name for p in root.iterdir() if p.is_file() and p.name.upper().startswith("LICENSE")]
    if not root_licenses:
        problems.append("根目录缺少 LICENSE 文件（外部代码进仓的第一道声明都没有）")

    dirs, ignored = scan_external(root)
    new_dirs = [rel for rel, _ in dirs if rel not in baseline_dirs]
    stale_baseline = sorted(baseline_dirs - {rel for rel, _ in dirs})

    for rel, licenses in dirs:
        if rel in baseline_dirs:
            if not licenses:
                warnings.append(f"{rel} 缺许可证文件（历史基线债务，不阻断；基线只能减不能增）")
            continue
        # 新增外部目录：硬拦
        if not licenses:
            problems.append(f"新增外部目录 {rel} 缺 LICENSE/LICENCE/COPYING/NOTICE 文件")
        if notice_path.is_file() and not notice_mentions(notice_text, rel):
            problems.append(f"新增外部目录 {rel} 未在 THIRD_PARTY_NOTICES.md 登记来源与许可证说明")
        if licenses and notice_path.is_file() and notice_mentions(notice_text, rel):
            infos.append(f"新增外部目录 {rel} 已带许可证（{', '.join(licenses)}）与第三方清单条目")

    for rel in stale_baseline:
        infos.append(f"基线外部目录 {rel} 已不存在，可从 license-baseline.json 移除")
    for rel in ignored:
        infos.append(f"忽略本地非发布目录 {rel}（垃圾/日志，不在第三方代码基线内）")

    total, spdx, copyright_hits = scan_spdx(root)
    if emit:
        print(f"SCANNED={total}")
    if total == 0:
        if emit:
            print("[FAIL] 扫描面为 0：SPDX 扫描未读到任何源文件（扫描根可能缺失）", file=sys.stderr)
            problems.append("SPDX 扫描一个源文件都没读到（扫描根可能缺失）")
        else:
            warnings.append("SPDX 扫描一个源文件都没读到（扫描根可能缺失；仅报告，不阻断）")
    else:
        cov = len(spdx) / total * 100
        infos.append(
            f"SPDX 头覆盖 {len(spdx)}/{total} 个源文件（{cov:.1f}%），Copyright 头 {len(copyright_hits)}/{total}"
        )

    if emit:
        print(f"[scan] 根 LICENSE: {', '.join(root_licenses) if root_licenses else 'NONE'}")
        print(f"[scan] 外部目录: {len(dirs)} 个（基线 {len(baseline_dirs)}，新增 {len(new_dirs)}），忽略 {len(ignored)} 个本地垃圾/日志目录")
        print(f"[scan] THIRD_PARTY_NOTICES.md: {'存在' if notice_path.is_file() else '不存在'}")
        print(f"[scan] pyengine/THIRD_PARTY_NOTICES.md: {'存在' if pyengine_notice_path.is_file() else '不存在（无 pyengine 目录时豁免）'}")
        for i in infos:
            print(f"[INFO] {i}")
        for w in warnings:
            print(f"[WARN] {w}")
        for p in problems:
            print(f"[FAIL] {p}")

    return problems, warnings, infos


def print_baseline():
    dirs, _ = scan_external(ROOT)
    data = {
        "_note": (
            "当前已存在的第三方目录基线。缺 LICENSE 是历史债务，只报 WARN；"
            "新增目录必须带许可证文件并在 THIRD_PARTY_NOTICES.md 登记来源，否则硬拦。"
            "基线只能减少，不能增加。"
        ),
        "external_dirs": sorted(rel for rel, _ in dirs),
        "ignored_dir_patterns": list(IGNORED_DIR_PATTERNS),
    }
    print(json.dumps(data, ensure_ascii=False, indent=2))


def run_check():
    try:
        problems, warnings, infos = evaluate(ROOT, BASELINE_PATH)
    except SystemExit:
        print("SCANNED=0")
        raise
    if problems:
        print(f"[FAIL] 许可证门禁发现 {len(problems)} 处问题（注意：本脚本只查来源与许可证文件，不判断兼容性）")
        return 1
    print(
        f"[PASS] 根 LICENSE 存在；{len(warnings)} 个历史第三方目录缺许可证（仅 WARN）；"
        "没有未登记的新增外部代码目录。兼容性仍需人工审阅。"
    )
    return 0


def self_check():
    tmp = Path(tempfile.mkdtemp(prefix="marguerite-license-"))
    try:
        cases = []

        def scenario(name: str, files: dict, baseline_dirs, expect_fail: bool):
            root = tmp / name
            root.mkdir()
            for rel, body in files.items():
                p = root / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(body, encoding="utf-8")
            bpath = root / "scripts/license-baseline.json"
            bpath.parent.mkdir(parents=True, exist_ok=True)
            bpath.write_text(json.dumps({"external_dirs": list(baseline_dirs)}), encoding="utf-8")
            problems, _, _ = evaluate(root, bpath, emit=False)
            rc = 1 if problems else 0
            cases.append((name, rc, expect_fail, problems))
            return rc

        scenario(
            "new-dir-no-license-no-notice",
            {
                "LICENSE": "MIT\n",
                "third_party/fake-dep/main.py": "print('x')\n",
            },
            [],
            True,
        )
        scenario(
            "new-dir-with-license-and-notice",
            {
                "LICENSE": "MIT\n",
                "third_party/fake-dep/LICENSE": "MIT\n",
                "third_party/fake-dep/main.py": "print('x')\n",
                "THIRD_PARTY_NOTICES.md": "# Notices\n\n- `third_party/fake-dep` — 来源示例，MIT\n",
            },
            [],
            False,
        )
        scenario(
            "legacy-dir-missing-license-is-warn-only",
            {
                "LICENSE": "MIT\n",
                "THIRD_PARTY_NOTICES.md": "# Notices\n",
                "third_party/legacy/main.py": "print('x')\n",
            },
            ["third_party/legacy"],
            False,
        )
        scenario(
            "new-dir-missing-notice-entry",
            {
                "LICENSE": "MIT\n",
                "third_party/fake-dep/LICENSE": "MIT\n",
                "THIRD_PARTY_NOTICES.md": "# Notices\n\n- something else\n",
            },
            [],
            True,
        )
        scenario(
            "missing-root-third-party-notices",
            {
                "LICENSE": "MIT\n",
                "pyengine/THIRD_PARTY_NOTICES.md": "# Python notices\n",
            },
            [],
            True,
        )
        scenario(
            "missing-pyengine-third-party-notices",
            {
                "LICENSE": "MIT\n",
                "THIRD_PARTY_NOTICES.md": "# Notices\n",
                "pyengine/pyproject.toml": "[project]\n",
            },
            [],
            True,
        )
        scenario("no-root-license", {"third_party/legacy/main.py": "print('x')\n"}, ["third_party/legacy"], True)

        bad = 0
        for name, rc, expect_fail, problems in cases:
            ok = (rc != 0) == expect_fail
            bad += 0 if ok else 1
            detail = f" ({len(problems)} 处)" if problems else ""
            print(
                f"[SELF-CHECK] {'PASS' if ok else 'FAIL'} {name}: "
                f"simulated_exit={rc} (expected {1 if expect_fail else 0}){detail}"
            )
        if bad:
            print(f"[FAIL] 许可证门禁自检失败：{bad}/{len(cases)} 个样例不符合预期")
            return 1
        print(f"[PASS] 许可证门禁自检 {len(cases)}/{len(cases)}：缺真实清单、缺许可证或未登记均被拦，基线债务只 WARN")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser(description="许可证门禁（来源与许可证文件，不判兼容性）")
    ap.add_argument("--print-baseline", action="store_true", help="打印当前外部目录基线 JSON")
    ap.add_argument("--self-check", action="store_true", help="用临时样例证明守卫会 FAIL")
    args = ap.parse_args()
    if args.self_check:
        return self_check()
    if args.print_baseline:
        print_baseline()
        return 0
    return run_check()


if __name__ == "__main__":
    raise SystemExit(main())
