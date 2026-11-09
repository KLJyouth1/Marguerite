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


def audit_document(
    name: str, text: str, measurements: dict[str, tuple[int, ...]]
) -> tuple[list[str], list[str]]:
    mismatches: list[str] = []
    missing: list[str] = []
    for kind, patterns in DOCUMENT_PATTERNS[name].items():
        expected = measurements.get(kind)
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
                if documented != expected:
                    line = text.count("\n", 0, match.start()) + 1
                    mismatches.append(
                        f"{name}:{line}: {kind} documents {documented}, measured {expected}"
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
        "| `cargo test -p marguerite-core --lib` | 4949 passed / 0 failed / 25 ignored |\n"
        "| `webui` unit tests (Vitest) | 4902 passed / 0 failed (496 files) |\n"
    )
    measurements = {"core": (4949, 0, 25), "webui": (4902, 0, 496)}
    mismatches, missing = audit_document("README.md", sample, measurements)
    checks["matching document accepted"] = mismatches == [] and missing == []
    mismatches, missing = audit_document(
        "README.md", sample.replace("4902 passed", "4898 passed"), measurements
    )
    checks["stale webui count rejected"] = any("4898" in item and "4902" in item for item in mismatches)
    _, missing = audit_document(
        "README.md", sample, {"core": None, "webui": (4902, 0, 496)}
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
            print("SCANNED=0")
            return 2
    else:
        print("[SKIP] provide both --core-log and --webui-log, or --from-environment", file=sys.stderr)
        print("SCANNED=0")
        return 2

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
        mismatches, missing = audit_document(name, text, measurements)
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
    core = measurements["core"]
    webui = measurements["webui"]
    print(
        f"[PASS] documented baselines match fresh measurements: "
        f"core={core[0]}/{core[1]}/{core[2]}; "
        f"webui={webui[0]}/{webui[1]} in {webui[2]} files "
        f"(dispatch-count axis lives in check-readme-claims.py)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
