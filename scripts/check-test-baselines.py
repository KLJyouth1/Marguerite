#!/usr/bin/env python3
"""Compare documented core/webui test counts with fresh test measurements.

Standalone usage:
  python scripts/check-test-baselines.py --core-log core.log --webui-log webui.log

Inside verify.sh, the same test processes pass their summary lines through
environment variables, so this check does not run the suites a second time:
  python scripts/check-test-baselines.py --from-environment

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
DISPATCH = re.compile(r"^\s{2}(check_\w+)\s*$")

DOCUMENT_PATTERNS = {
    "README.md": {
        "core": [re.compile(r"`cargo test -p marguerite-core --lib` \| (\d+) passed / (\d+) failed / (\d+) ignored")],
        "webui": [re.compile(r"`webui` unit tests \(Vitest\) \| (\d+) passed / (\d+) failed \((\d+) files\)")],
        "gate": [re.compile(r"full gate dispatches \*\*(\d+) checks\*\*")],
    },
    "README.zh-Hans.md": {
        "core": [re.compile(r"`cargo test -p marguerite-core --lib` \| (\d+) passed / (\d+) failed / (\d+) ignored")],
        "webui": [re.compile(r"`webui` 单测（Vitest） \| (\d+) passed / (\d+) failed（(\d+) 个文件）")],
        "gate": [re.compile(r"整道闸门调度 \*\*(\d+) 项\*\*检查")],
    },
    "docs/agents/02-build-and-test.md": {
        "core": [re.compile(r"marguerite-core` lib \*\*(\d+) passed \+ (\d+) failed \+ (\d+) ignored\*\*")],
        "webui": [
            re.compile(r"npm run test:unit\s+# Vitest 单测（当前 (\d+) passed / (\d+) failed / (\d+) files"),
            re.compile(r"`webui` \*\*(\d+) passed \+ (\d+) failed（(\d+) files）\*\*"),
        ],
        "gate": [],
    },
    "AGENTS.md": {
        "core": [],
        "webui": [],
        "gate": [re.compile(r"\| `--all`（默认） .*?= \*\*(\d+) 项检查\*\*")],
    },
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
    clean = ANSI.sub("", text)
    files_match = re.search(r"^\s*Test Files\s+(.+)$", clean, re.MULTILINE)
    tests_match = re.search(r"^\s*Tests\s+(.+)$", clean, re.MULTILINE)
    if not files_match or not tests_match:
        return None
    files_segment = files_match.group(1)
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


def dispatched_gate_count() -> int | None:
    lines = (REPO_ROOT / "scripts" / "verify.sh").read_text(encoding="utf-8").splitlines()
    start = next(
        (index for index, line in enumerate(lines) if line.startswith('if [ "$MODE_ALL" -eq 1 ]')),
        None,
    )
    if start is None:
        return None
    count = 0
    for line in lines[start + 1:]:
        if line.startswith("fi"):
            break
        if DISPATCH.match(line):
            count += 1
    return count or None


def audit_document(
    name: str, text: str, measurements: dict[str, tuple[int, ...]], gate_count: int
) -> tuple[list[str], list[str]]:
    mismatches: list[str] = []
    missing: list[str] = []
    for kind, patterns in DOCUMENT_PATTERNS[name].items():
        expected = gate_count if kind == "gate" else measurements.get(kind)
        for pattern in patterns:
            matches = list(pattern.finditer(text))
            if not matches:
                missing.append(f"{name}: no {kind} baseline matched /{pattern.pattern}/")
                continue
            if expected is None:
                missing.append(f"{name}: no actual {kind} measurement")
                continue
            for match in matches:
                documented = tuple(int(value) for value in match.groups())
                actual = (expected,) if kind == "gate" else expected
                if documented != actual:
                    line = text.count("\n", 0, match.start()) + 1
                    mismatches.append(
                        f"{name}:{line}: {kind} documents {documented}, measured {actual}"
                    )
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
        "Current baseline — the full gate dispatches **34 checks**.\n"
        "| `cargo test -p marguerite-core --lib` | 4949 passed / 0 failed / 25 ignored |\n"
        "| `webui` unit tests (Vitest) | 4902 passed / 0 failed (496 files) |\n"
    )
    measurements = {"core": (4949, 0, 25), "webui": (4902, 0, 496)}
    mismatches, missing = audit_document("README.md", sample, measurements, 34)
    checks["matching document accepted"] = mismatches == [] and missing == []
    mismatches, missing = audit_document(
        "README.md", sample.replace("4902 passed", "4898 passed"), measurements, 34
    )
    checks["stale webui count rejected"] = any("4898" in item and "4902" in item for item in mismatches)
    _, missing = audit_document(
        "README.md", sample, {"core": None, "webui": (4902, 0, 496)}, 34
    )
    checks["missing measurement rejected"] = any("core" in item for item in missing)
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
    args = parser.parse_args()
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    if args.self_test:
        return self_test()

    if args.from_environment:
        measurements = measurements_from_environment()
    elif args.core_log and args.webui_log:
        try:
            measurements = {
                "core": parse_core(args.core_log.read_text(encoding="utf-8", errors="replace")),
                "webui": parse_webui(args.webui_log.read_text(encoding="utf-8", errors="replace")),
            }
        except OSError as exc:
            print(f"[SKIP] cannot read measurement logs: {exc}", file=sys.stderr)
            return 2
    else:
        print("[SKIP] provide both --core-log and --webui-log, or --from-environment", file=sys.stderr)
        return 2

    gate_count = dispatched_gate_count()
    if gate_count is None:
        print("[SKIP] cannot count verify.sh --all dispatches", file=sys.stderr)
        return 2
    all_mismatches: list[str] = []
    all_missing: list[str] = []
    for name in DOCUMENT_PATTERNS:
        path = REPO_ROOT / name
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as exc:
            print(f"[SKIP] cannot read {name}: {exc}", file=sys.stderr)
            return 2
        mismatches, missing = audit_document(name, text, measurements, gate_count)
        all_mismatches.extend(mismatches)
        all_missing.extend(missing)

    for item in all_mismatches:
        print(f"[DRIFT] {item}")
    if all_missing:
        for item in all_missing:
            print(f"[SKIP] {item}", file=sys.stderr)
        return 2
    if all_mismatches:
        print(f"[FAIL] {len(all_mismatches)} documented test/gate baseline(s) drifted", file=sys.stderr)
        return 1
    core = measurements["core"]
    webui = measurements["webui"]
    print(
        f"[PASS] documented baselines match fresh measurements: "
        f"core={core[0]}/{core[1]}/{core[2]}; "
        f"webui={webui[0]}/{webui[1]} in {webui[2]} files; gate={gate_count}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
