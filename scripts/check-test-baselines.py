#!/usr/bin/env python3
"""Compare documented core/webui test counts with fresh test measurements.

Scope: test counts only. The "how many checks does --all dispatch" axis moved to
`check-readme-claims.py` (2026-11-09) because it is a static fact about verify.sh,
not a measurement — keeping it here made it depend on test logs, so it silently
disappeared whenever this script ran without `--core-log/--webui-log`.

Standalone usage:
  python scripts/check-test-baselines.py --core-log core.log --webui-log webui.log

Inside verify.sh, the same test processes pass their summary lines through
environment variables, so this check does not run the suites a second time:
  python scripts/check-test-baselines.py --from-environment --axis core

`--axis` splits the judgement per measurement axis, so `--core` judges only the
core numbers and `--webui` only the webui numbers; `--all` judges both. Without
the split this check needed both measurements at once and could only be
scheduled at the end of `--all`, i.e. never in the pre-commit path.

判定口径（2026-11-10 改判据）：
文档里的三个数是 **`2101092` 这次实测的下界/上界**，不是精确定值；树与树之间（索引树 / 工作树 /
临时克隆）测试数本来就会差几个，等值判据在任何 worktree 里都必然红，而且会把「测试变多」「failed 变少」
这两种**变好**判成红。所以按方向判：

  * 第一个数（core=passed，webui=passed）：**下界** —— 实测不得低于文档值；
  * 第二个数（failed）：**上界** —— 实测不得高于文档值；
  * 第三个数（core=ignored，webui=files）：core 取**上界**（忽略数只许减），
    webui 取**下界**（测试文件数只许不减，防止整文件被删还判绿）。

Exit codes: 0 = documents match, 1 = drift, 2 = measurement/document not verifiable.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
CORE_RESULT = re.compile(
    r"test result:\s+\w+\.\s+(\d+) passed;\s*(\d+) failed;\s*(\d+) ignored;"
)
DOCUMENT_PATTERNS = {
    "README.md": {
        "core": [re.compile(r"`cargo test -p marguerite-core --lib` \| (\d+) passed / (\d+) failed / (\d+) ignored")],
        "webui": [re.compile(r"`webui` unit tests \(Vitest\) \| (\d+) passed / (\d+) failed \((\d+) files\)")],
    },
    "README.zh-Hans.md": {
        "core": [re.compile(r"`cargo test -p marguerite-core --lib` \| (\d+) passed / (\d+) failed / (\d+) ignored")],
        "webui": [re.compile(r"`webui` 单测（Vitest） \| (\d+) passed / (\d+) failed（(\d+) 个文件）")],
    },
    "docs/agents/02-build-and-test.md": {
        "core": [re.compile(r"marguerite-core` lib \*\*(\d+) passed \+ (\d+) failed \+ (\d+) ignored\*\*")],
        "webui": [
            re.compile(r"npm run test:unit\s+# Vitest 单测（当前 (\d+) passed / (\d+) failed / (\d+) files"),
            re.compile(r"`webui` \*\*(\d+) passed \+ (\d+) failed（(\d+) files）\*\*"),
        ],
    },
}


AXES = ("core", "webui")

# 每个数字的位置语义见模块 docstring。lower_bound = 实测不得低于文档值；
# upper_bound = 实测不得高于文档值。
AXIS_DIRECTIONS = {
    "core": ("lower_bound", "upper_bound", "upper_bound"),
    "webui": ("lower_bound", "upper_bound", "lower_bound"),
}
AXIS_SLOT_LABELS = {
    "core": ("tests", "failed", "ignored"),
    "webui": ("passed", "failed", "files"),
}


def parse_core(text: str) -> tuple[int, int, int] | None:
    matches = CORE_RESULT.findall(ANSI.sub("", text))
    if not matches:
        return None
    return tuple(int(value) for value in matches[-1])


def status_count(segment: str, status: str) -> int:
    match = re.search(rf"(\d+)\s+{status}\b", segment)
    return int(match.group(1)) if match else 0


def parse_webui(text: str) -> tuple[int, int, int] | None:
    """取**最后一段** vitest 汇总，而不是第一段。

    日志常是多次运行拼接起来的（`tee -a`、`cat a.log b.log`、CI 重跑、手抄到同一份文件），
    取第一段会把「后一次运行的红」判成「前一次运行的绿」—— 门禁在红树上判绿，是最坏的一类假绿。
    口径必须与另外两处一致：`parse_core` 取 `matches[-1]`（最后一次），verify.sh:121-122
    用 `tail -n 1` 把汇总行塞进环境变量。
    """
    clean = ANSI.sub("", text)
    files_hits = list(re.finditer(r"^\s*Test Files\s+(.+)$", clean, re.MULTILINE))
    tests_hits = list(re.finditer(r"^\s*Tests\s+(.+)$", clean, re.MULTILINE))
    if not files_hits or not tests_hits:
        return None
    last_files = files_hits[-1]
    # 与最后一处 `Test Files` 配对的是它之后的第一条 `Tests`；找不到就退回最后一条。
    tests_match = next(
        (match for match in tests_hits if match.start() > last_files.start()), tests_hits[-1]
    )
    files_segment = last_files.group(1)
    tests_segment = tests_match.group(1)
    totals = re.findall(r"\((\d+)\)", files_segment)
    files = int(totals[-1]) if totals else (
        status_count(files_segment, "passed") + status_count(files_segment, "failed")
        + status_count(files_segment, "skipped")
    )
    return (
        status_count(tests_segment, "passed"),
        status_count(tests_segment, "failed"),
        files,
    )


def direction_violations(
    kind: str, documented: tuple[int, ...], measured: tuple[int, ...]
) -> list[str]:
    """按方向判三元组；返回违反项的可读描述（空列表 = 通过）。

    等值判据会把「测试数变多」「failed 变少」判成红，且测试数本身随树浮动，
    所以这里只拦真正变坏的越界，见模块 docstring 的口径。
    """
    directions = AXIS_DIRECTIONS.get(kind, ("lower_bound", "upper_bound", "upper_bound"))
    labels = AXIS_SLOT_LABELS.get(kind, ("#1", "#2", "#3"))
    problems: list[str] = []
    for direction, label, doc_value, actual in zip(directions, labels, documented, measured):
        if direction == "lower_bound" and actual < doc_value:
            problems.append(
                f"{kind} {label} {actual} below documented lower bound {doc_value}"
            )
        elif direction == "upper_bound" and actual > doc_value:
            problems.append(
                f"{kind} {label} {actual} above documented upper bound {doc_value}"
            )
    return problems


def audit_document(
    name: str,
    text: str,
    measurements: dict[str, tuple[int, ...]],
    axes: tuple[str, ...] = AXES,
) -> tuple[list[str], list[str]]:
    """Audit only the requested axes.

    Splitting by axis is what makes this check schedulable in `--core` / `--webui`:
    the old all-or-nothing signature required both measurements at once, so the
    only mode that could run it was the end of `--all` — i.e. a mode nobody runs
    before a commit, which is why a stale README count could stay invisible.
    """
    mismatches: list[str] = []
    missing: list[str] = []
    for kind in AXES:
        if kind not in axes:
            continue
        patterns = DOCUMENT_PATTERNS[name].get(kind, [])
        if not patterns:
            # 空 pattern 列表 = 这条轴对该文档根本没有判据。旧实现直接 `continue`，
            # 于是「登记漏了一条轴」和「这条轴全绿」在读数上无法区分 —— 静默假绿。
            # 判据缺失必须显式登记为不可验证（exit 2），不能算通过。
            missing.append(f"{name}: no {kind} baseline pattern registered")
            continue
        expected = measurements.get(kind)
        if expected is None:
            missing.append(f"{name}: no actual {kind} measurement this run")
            continue
        for pattern in patterns:
            matches = list(pattern.finditer(text))
            if not matches:
                missing.append(f"{name}: no {kind} baseline matched /{pattern.pattern}/")
                continue
            for match in matches:
                documented = tuple(int(value) for value in match.groups())
                problems = direction_violations(kind, documented, expected)
                if problems:
                    line = text.count("\n", 0, match.start()) + 1
                    for problem in problems:
                        mismatches.append(f"{name}:{line}: {problem}")
    return mismatches, missing


def measurements_from_environment() -> dict[str, tuple[int, ...]]:
    core_text = os.environ.get("MARGUERITE_CORE_TEST_RESULT", "")
    webui_text = "\n".join((
        os.environ.get("MARGUERITE_WEBUI_TEST_FILES", ""),
        os.environ.get("MARGUERITE_WEBUI_TEST_TESTS", ""),
    ))
    return {"core": parse_core(core_text), "webui": parse_webui(webui_text)}


def self_test() -> int:
    core_log = "test result: ok. 4949 passed; 0 failed; 25 ignored; 0 measured; 0 filtered out"
    webui_log = (
        "\x1b[31m Test Files  1 failed | 495 passed | 1 skipped (497)\x1b[0m\n"
        "     Tests  2 failed | 4900 passed | 3 skipped (4905)\n"
    )
    checks = {
        "cargo summary parsed": parse_core(core_log) == (4949, 0, 25),
        "vitest mixed summary parsed": parse_webui(webui_log) == (4900, 2, 497),
        "vitest passing summary parsed": parse_webui(
            " Test Files  496 passed (496)\n Tests  4902 passed (4902)\n"
        ) == (4902, 0, 496),
        "agents webui baseline shape matched": DOCUMENT_PATTERNS[
            "docs/agents/02-build-and-test.md"
        ]["webui"][1].search("`webui` **4902 passed + 0 failed（496 files）**") is not None,
    }
    sample = (
        "| `cargo test -p marguerite-core --lib` | 4949 passed / 0 failed / 25 ignored |\n"
        "| `webui` unit tests (Vitest) | 4902 passed / 0 failed (496 files) |\n"
    )
    measurements = {"core": (4949, 0, 25), "webui": (4902, 0, 496)}
    mismatches, missing = audit_document("README.md", sample, measurements)
    checks["matching document accepted"] = mismatches == [] and missing == []
    # 方向判据：变好不算漂移。文档 4898 < 实测 4902，属于测试变多，必须接受。
    mismatches, missing = audit_document(
        "README.md", sample.replace("4902 passed", "4898 passed"), measurements
    )
    checks["higher test count accepted (lower bound)"] = mismatches == [] and missing == []
    # 反向：文档比实测还大，说明实测退步，必须红。
    mismatches, _ = audit_document(
        "README.md", sample.replace("4902 passed", "4903 passed"), measurements
    )
    checks["documented count above measurement rejected"] = any(
        "below documented lower bound" in item for item in mismatches
    )
    # failed 是上界：实测 2 > 文档 0，必须红。
    mismatches, _ = audit_document(
        "README.md", sample, {"core": (4949, 0, 25), "webui": (4902, 2, 496)}
    )
    checks["failed above documented upper bound rejected"] = any(
        "failed 2 above documented upper bound 0" in item for item in mismatches
    )
    # ignored 是上界：实测 30 > 文档 25，必须红。
    mismatches, _ = audit_document(
        "README.md", sample, {"core": (4949, 0, 30), "webui": (4902, 0, 496)}
    )
    checks["ignored above documented upper bound rejected"] = any(
        "ignored 30 above documented upper bound 25" in item for item in mismatches
    )
    # webui 的第三个数是 files，取下界：少一个测试文件必须红（防止整文件被删还判绿）。
    mismatches, _ = audit_document(
        "README.md", sample, {"core": (4949, 0, 25), "webui": (4902, 0, 495)}
    )
    checks["webui file count below lower bound rejected"] = any(
        "files 495 below documented lower bound 496" in item for item in mismatches
    )
    _, missing = audit_document(
        "README.md", sample, {"core": None, "webui": (4902, 0, 496)}
    )
    checks["missing measurement rejected"] = any("core" in item for item in missing)
    # 2026-11-10 拆轴：各档只判自己的轴，缺另一轴的测量值不得让本档整体跳过；
    # 但被请求的轴仍然必须严判（低于下界照旧红）。
    core_only = {"core": (4949, 0, 25), "webui": None}
    mismatches, missing = audit_document("README.md", sample, core_only, ("core",))
    checks["core axis ignores absent webui measurement"] = mismatches == [] and missing == []
    mismatches, missing = audit_document(
        "README.md", sample.replace("4949 passed", "4950 passed"), core_only, ("core",)
    )
    checks["core axis still rejects count below documented"] = (
        any("below documented lower bound" in item for item in mismatches) and missing == []
    )
    mismatches, missing = audit_document(
        "README.md", sample, {"core": None, "webui": (4902, 0, 496)}, ("webui",)
    )
    checks["webui axis ignores absent core measurement"] = mismatches == [] and missing == []
    _, missing = audit_document("README.md", sample, core_only, ("core", "webui"))
    checks["all axis reports absent webui measurement"] = any("webui" in item for item in missing)
    # 2026-11-10 修（拼接日志假绿）：一段拼接日志里「首段干净、次段红」时，旧实现取首段汇总，
    # 于是后一次运行的 2 个失败被前一次的 4902 passed 盖掉，门禁在红树上判绿。
    # 口径统一为**最后一段**，与 parse_core 的 matches[-1] 和 verify.sh:121-122 的 tail -n 1 一致。
    clean_run = " Test Files  496 passed (496)\n      Tests  4902 passed (4902)\n"
    red_run = (
        " Test Files  1 failed | 495 passed (496)\n"
        "      Tests  2 failed | 4900 passed (4902)\n"
    )
    checks["aggregated webui log judged by last run"] = (
        parse_webui(clean_run + red_run) == (4900, 2, 496)
    )
    checks["aggregated webui log: later clean rerun wins"] = (
        parse_webui(red_run + clean_run) == (4902, 0, 496)
    )
    checks["aggregated core log judged by last run"] = parse_core(
        "test result: ok. 4949 passed; 0 failed; 25 ignored; 0 measured; 0 filtered out\n"
        "test result: FAILED. 4945 passed; 4 failed; 25 ignored; 0 measured; 0 filtered out"
    ) == (4945, 4, 25)
    mismatches, missing = audit_document(
        "README.md", sample, {"core": None, "webui": parse_webui(clean_run + red_run)}, ("webui",)
    )
    checks["failing run in an aggregated log is not masked"] = (
        any("failed 2 above documented upper bound 0" in item for item in mismatches)
        and any("passed 4900 below documented lower bound 4902" in item for item in mismatches)
        and missing == []
    )
    # 登记漏轴（DOCUMENT_PATTERNS 里该文档没有该轴的 pattern）不得静默判绿。
    DOCUMENT_PATTERNS["__self_test__.md"] = {"core": [re.compile(r"never-matches")]}
    try:
        _, missing = audit_document(
            "__self_test__.md",
            "no baseline line here",
            {"core": (1, 0, 0), "webui": (1, 0, 1)},
            ("core", "webui"),
        )
    finally:
        del DOCUMENT_PATTERNS["__self_test__.md"]
    checks["unregistered axis pattern is not silently green"] = any(
        "no webui baseline pattern registered" in item for item in missing
    )
    failed = [name for name, ok in checks.items() if not ok]
    for name, ok in checks.items():
        print(f"[{'PASS' if ok else 'FAIL'}] {name}")
    if failed:
        print(f"[FAIL] test-baseline self-test: {len(failed)} failed", file=sys.stderr)
        return 1
    print(f"[PASS] test-baseline self-test: {len(checks)} checks")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--core-log", type=Path)
    parser.add_argument("--webui-log", type=Path)
    parser.add_argument("--from-environment", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument(
        "--axis",
        choices=(*AXES, "all"),
        default="all",
        help="只判这一条测量轴；verify.sh 按所跑档位传 core / webui，--all 传 all",
    )
    args = parser.parse_args()
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    if args.self_test:
        return self_test()

    axes = AXES if args.axis == "all" else (args.axis,)
    if args.axis != "all":
        other = "webui" if args.axis == "core" else "core"
        print(f"[INFO] 本档只判 {args.axis} 轴（{other} 轴由 --{other} 档 / --all 判定）")

    if args.from_environment:
        measurements = measurements_from_environment()
    elif args.core_log or args.webui_log:
        measurements: dict[str, tuple[int, ...] | None] = {"core": None, "webui": None}
        try:
            if args.core_log:
                measurements["core"] = parse_core(
                    args.core_log.read_text(encoding="utf-8", errors="replace")
                )
            if args.webui_log:
                measurements["webui"] = parse_webui(
                    args.webui_log.read_text(encoding="utf-8", errors="replace")
                )
        except OSError as exc:
            print(f"[SKIP] cannot read measurement logs: {exc}", file=sys.stderr)
            print("SCANNED=0")
            return 2
    else:
        print(
            "[SKIP] provide --core-log/--webui-log (至少给出要判的那条轴), or --from-environment",
            file=sys.stderr,
        )
        print("SCANNED=0")
        return 2

    # 请求了但本轮没测到的轴：只跳过那一半，仍判其余轴，不许整体跳过。
    unmeasured = [kind for kind in axes if measurements.get(kind) is None]
    judged = [kind for kind in axes if kind not in unmeasured]
    if unmeasured and judged:
        print(
            f"[WARN] 缺 {'/'.join(unmeasured)} 轴测量值；本档只判 {'/'.join(judged)} 轴"
            f"（缺测量值的轴不计入通过）"
        )

    all_mismatches: list[str] = []
    all_missing: list[str] = []
    scanned = 0
    for name in DOCUMENT_PATTERNS:
        path = REPO_ROOT / name
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as exc:
            print(f"[SKIP] cannot read {name}: {exc}", file=sys.stderr)
            print(f"SCANNED={scanned}")
            return 2
        scanned += 1
        mismatches, missing = audit_document(name, text, measurements, axes)
        all_mismatches.extend(mismatches)
        all_missing.extend(missing)

    print(f"SCANNED={scanned}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：没有任何文档被读取比对", file=sys.stderr)
        return 1
    for item in all_mismatches:
        print(f"[DRIFT] {item}")
    if all_missing:
        for item in all_missing:
            print(f"[SKIP] {item}", file=sys.stderr)
        return 2
    if all_mismatches:
        print(f"[FAIL] {len(all_mismatches)} documented test baseline(s) drifted", file=sys.stderr)
        return 1
    parts: list[str] = []
    if "core" in judged:
        core = measurements["core"]
        parts.append(f"core={core[0]}/{core[1]}/{core[2]}")
    if "webui" in judged:
        webui = measurements["webui"]
        parts.append(f"webui={webui[0]}/{webui[1]} in {webui[2]} files")
    print(
        f"[PASS] documented baselines match fresh measurements (axis={args.axis}): "
        f"{'; '.join(parts)} in {scanned} files "
        f"(dispatch-count axis lives in check-readme-claims.py)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
