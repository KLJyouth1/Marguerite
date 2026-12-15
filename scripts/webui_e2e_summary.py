#!/usr/bin/env python3
"""Turn the Playwright three-state reporter into a gate-readable verdict.

Why this exists
---------------
`webui/e2e/three-state-reporter.mjs` is the *default* reporter, so a Playwright
run prints `SUMMARY PASS=n FAILED=n UNVERIFIED=n` and never the stock
`  n passed` line. The gate used to parse `  n passed` out of the output, found
nothing, and failed the e2e item even when every spec passed — a permanently
red ratchet is worse than no ratchet, because it trains people to ignore red.

Three states are kept apart, plus a fourth for by-design skips:

  PASS        assertions ran and matched
  FAILED      the test did not pass (whether or not it got as far as an assertion)
  UNVERIFIED  the test finished (passed) without a single expect step — neither
              pass nor failure; a harness smell that always turns the gate red
  SKIPPED     explicit `test.skip()` (e.g. OPENSQUILLA_E2E_LIVE off) — never
              counted as PASS; how many are tolerated is pinned by --max-skip

Exit codes
----------
0  Playwright succeeded, no FAILED, no UNVERIFIED, skipped ≤ --max-skip,
   and pass count >= the baseline
1  verdict is red (Playwright failed / below baseline / UNVERIFIED present /
   more skips than allowed)
2  contract not met: no parseable SUMMARY line, so the run proves nothing

A missing SUMMARY line is exit 2, never exit 0. "Could not read the result" is
not a pass.

Usage
-----
  python scripts/webui_e2e_summary.py [--input FILE] [--min-pass N]
                                      [--max-skip N] [--playwright-rc R] [--json]
  python scripts/webui_e2e_summary.py --self-test
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

# stdin 同理：Windows 下管道默认按 locale（cp936/gbk）解码，读 Playwright 报告里的
# 中文会抛 UnicodeDecodeError（'gbk' codec can't decode byte 0xa6），把 111 pass / 0 fail
# 的 e2e 汇总成 [FAIL]。errors="replace" 保证坏字节不会掩盖真实结论行。
if hasattr(sys.stdin, "reconfigure"):
    sys.stdin.reconfigure(encoding="utf-8", errors="replace")

SUMMARY_RE = re.compile(
    r"^SUMMARY\s+PASS=(\d+)\s+FAILED=(\d+)\s+UNVERIFIED=(\d+)(?:\s+SKIPPED=(\d+))?\s*$"
)
CASE_RE = re.compile(r"^(PASS|FAILED|UNVERIFIED|SKIPPED)\s+(\S+):(\d+):\d+\s+(.*)$")

# Fixtures are real reporter output, copied from the format contract in
# webui/e2e/three-state-reporter.mjs (onTestEnd + onEnd), not invented prose.
FIXTURE_ALL_PASS = "\n".join([
    "PASS e2e/theme.spec.ts:12:1 theme tokens apply",
    "PASS e2e/theme.spec.ts:30:1 theme survives reload",
    "SUMMARY PASS=2 FAILED=0 UNVERIFIED=0 SKIPPED=0",
    "PASS_RATE=2/(2+0)=100.00% (UNVERIFIED/SKIPPED excluded)",
    "UNVERIFIED is neither failure nor pass. SKIPPED never counts as pass.",
])
FIXTURE_ASSERTION_FAILED = "\n".join([
    "PASS e2e/theme.spec.ts:12:1 theme tokens apply",
    "FAILED e2e/theme.spec.ts:44:1 approval card survives late idle frame",
    "  Error: expect(received).toBeVisible()",
    "SUMMARY PASS=1 FAILED=1 UNVERIFIED=0 SKIPPED=0",
    "PASS_RATE=1/(1+1)=50.00% (UNVERIFIED/SKIPPED excluded)",
    "UNVERIFIED is neither failure nor pass. SKIPPED never counts as pass.",
])
FIXTURE_NO_ASSERTION = "\n".join([
    "UNVERIFIED e2e/logs-detail.spec.ts:9:1 sidecar detail view renders",
    "SUMMARY PASS=0 FAILED=0 UNVERIFIED=1 SKIPPED=0",
    "PASS_RATE=0/(0+0)=N/A (UNVERIFIED/SKIPPED excluded)",
    "UNVERIFIED is neither failure nor pass. SKIPPED never counts as pass.",
])
FIXTURE_SKIPPED = "\n".join([
    "PASS e2e/approval-card.spec.ts:74:3 exec approval renders the command",
    "SKIPPED e2e/approval-card.spec.ts:284:3 live gateway approval resumes the run",
    "SUMMARY PASS=1 FAILED=0 UNVERIFIED=0 SKIPPED=1",
    "PASS_RATE=1/(1+0)=100.00% (UNVERIFIED/SKIPPED excluded)",
    "UNVERIFIED is neither failure nor pass. SKIPPED never counts as pass.",
])
FIXTURE_NO_SUMMARY = "Running 3 tests using 1 worker\n"


def parse_reporter_output(text: str) -> dict:
    """Return the last reporter segment's three-state totals and case evidence."""
    summary = None
    summary_cases = []
    pending_cases = []
    for raw in text.splitlines():
        line = raw.strip()
        match = SUMMARY_RE.match(line)
        if match:
            # Cases precede their SUMMARY. Snapshot that segment, then start a
            # fresh one so an aborted-then-retried run cannot mix both totals.
            summary = {
                "pass": int(match.group(1)),
                "failed": int(match.group(2)),
                "unverified": int(match.group(3)),
                "skipped": int(match.group(4) or 0),
            }
            summary_cases = pending_cases
            pending_cases = []
            continue
        case = CASE_RE.match(line)
        if case:
            pending_cases.append({
                "state": case.group(1),
                "file": case.group(2),
                "line": int(case.group(3)),
                "title": case.group(4).strip(),
            })
    counted = {
        "pass": sum(1 for c in summary_cases if c["state"] == "PASS"),
        "failed": sum(1 for c in summary_cases if c["state"] == "FAILED"),
        "unverified": sum(1 for c in summary_cases if c["state"] == "UNVERIFIED"),
        "skipped": sum(1 for c in summary_cases if c["state"] == "SKIPPED"),
    }
    drift = None
    if summary is not None and summary != counted:
        drift = {"summary": summary, "counted": counted}
    return {
        "summary": summary,
        "cases": summary_cases,
        "counted": counted,
        "drift": drift,
    }


def decide(parsed: dict, *, playwright_rc: int, min_pass: int,
           max_skip: int = 0) -> tuple[int, str, str]:
    """Map (reporter totals, playwright rc, baseline) to an exit code + reason."""
    if min_pass < 0 or max_skip < 0:
        return 2, "INVALID_BASELINE", "min_pass / max_skip must be non-negative"
    summary = parsed["summary"]
    if summary is None:
        return 2, "NO_SUMMARY", (
            "reporter printed no SUMMARY PASS=.. FAILED=.. UNVERIFIED=.. line; "
            "the run cannot be read, so it is not a pass"
        )
    if parsed["drift"]:
        return 2, "SUMMARY_DRIFT", (
            "SUMMARY totals disagree with the per-case lines: "
            f"{parsed['drift']}"
        )
    if playwright_rc != 0:
        return 1, "PLAYWRIGHT_FAILED", (
            f"playwright exit {playwright_rc} "
            f"(PASS={summary['pass']} FAILED={summary['failed']} "
            f"UNVERIFIED={summary['unverified']} SKIPPED={summary['skipped']})"
        )
    if summary["failed"] > 0:
        return 1, "ASSERTION_FAILED", f"{summary['failed']} assertion(s) failed"
    if summary["unverified"] > 0:
        return 1, "UNVERIFIED_PRESENT", (
            f"{summary['unverified']} test(s) ended without an assertion; "
            "skip is not pass"
        )
    # 显式 skip 不进 PASS（不计入 baseline），但「按设计跳过」与「跑到一半没断言」
    # 必须分开记：前者是 OPENSQUILLA_E2E_LIVE 这类开关性用例，后者是 harness 故障。
    # 允许的跳过条数由 --max-skip 钉死，多跳一条即判红（棘轮只许收紧）。
    if summary["skipped"] > max_skip:
        return 1, "UNEXPECTED_SKIPS", (
            f"{summary['skipped']} test(s) skipped > allowed {max_skip}; "
            "skipped tests are excluded from PASS, so this is not a green run"
        )
    if summary["pass"] == 0:
        return 1, "NO_PASSING_TESTS", "zero passing assertions is no evidence, not a green run"
    if summary["pass"] < min_pass:
        return 1, "BELOW_BASELINE", (
            f"pass {summary['pass']} < baseline {min_pass} (ratchet only rises)"
        )
    return 0, "GREEN", (
        f"PASS={summary['pass']} ≥ baseline {min_pass}, "
        f"FAILED=0, UNVERIFIED=0, SKIPPED={summary['skipped']} ≤ {max_skip}"
    )


def self_test() -> int:
    checks = [
        # (name, text, playwright_rc, min_pass, max_skip, expected code, expected status)
        ("all green", FIXTURE_ALL_PASS, 0, 2, 0, 0, "GREEN"),
        ("below baseline", FIXTURE_ALL_PASS, 0, 3, 0, 1, "BELOW_BASELINE"),
        ("assertion failure", FIXTURE_ASSERTION_FAILED, 1, 1, 0, 1, "PLAYWRIGHT_FAILED"),
        ("assertion failure, rc lost", FIXTURE_ASSERTION_FAILED, 0, 1, 0, 1, "ASSERTION_FAILED"),
        ("no-assertion test is unverified", FIXTURE_NO_ASSERTION, 1, 0, 0, 1, "PLAYWRIGHT_FAILED"),
        ("unverified blocks a green rc", FIXTURE_NO_ASSERTION, 0, 0, 0, 1, "UNVERIFIED_PRESENT"),
        # 显式 skip 单列一档：不计入 PASS（pass 仍须达到 baseline），但不再
        # 把「按设计跳过」当成 harness 故障；允许多少条由 max_skip 钉死。
        ("by-design skip within allowance", FIXTURE_SKIPPED, 0, 1, 1, 0, "GREEN"),
        ("by-design skip beyond allowance", FIXTURE_SKIPPED, 0, 1, 0, 1, "UNEXPECTED_SKIPS"),
        ("no summary is unverifiable", FIXTURE_NO_SUMMARY, 0, 0, 0, 2, "NO_SUMMARY"),
        ("empty output is unverifiable", "", 0, 0, 0, 2, "NO_SUMMARY"),
        ("negative baseline is rejected", FIXTURE_ALL_PASS, 0, -1, 0, 2, "INVALID_BASELINE"),
        (
            "zero passing tests is not green",
            "SUMMARY PASS=0 FAILED=0 UNVERIFIED=0 SKIPPED=0",
            0,
            0,
            0,
            1,
            "NO_PASSING_TESTS",
        ),
    ]
    failures = 0
    for name, text, prc, min_pass, max_skip, want_code, want_status in checks:
        parsed = parse_reporter_output(text)
        code, status, detail = decide(
            parsed, playwright_rc=prc, min_pass=min_pass, max_skip=max_skip)
        ok = code == want_code and status == want_status
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}: "
              f"code={code} status={status}"
              + ("" if ok else f" (want code={want_code} status={want_status})"))
        if not ok:
            failures += 1
            print(f"      detail: {detail}")

    # Counterexamples must actually be blocked: a green verdict needs the exact
    # three-state contract, not just a non-zero exit from playwright.
    if parse_reporter_output("  98 passed\n").get("summary") is not None:
        print("  [FAIL] counterexample: the stock `N passed` line was accepted")
        failures += 1
    else:
        print("  [PASS] counterexample blocked: stock `N passed` line is not a summary")

    later = (
        "FAILED e2e/old.spec.ts:1:1 stale failure\n"
        "SUMMARY PASS=0 FAILED=1 UNVERIFIED=0\n"
        + "\n".join(
            f"PASS e2e/retry.spec.ts:{index}:1 retry {index}" for index in range(5)
        )
        + "\nSUMMARY PASS=5 FAILED=0 UNVERIFIED=0\n"
    )
    parsed = parse_reporter_output(later)
    code, status, detail = decide(parsed, playwright_rc=0, min_pass=5, max_skip=0)
    if (
        parsed["summary"] == {"pass": 5, "failed": 0, "unverified": 0, "skipped": 0}
        and (code, status) == (0, "GREEN")
    ):
        print("  [PASS] counterexample blocked: last complete reporter segment wins")
    else:
        print(
            f"  [FAIL] later SUMMARY not preferred: {parsed['summary']} "
            f"code={code} status={status} detail={detail}"
        )
        failures += 1

    print(f"E2E_SUMMARY_SELFTEST checks={len(checks) + 2} failures={failures}")
    return 1 if failures else 0


def non_negative_int(value: str) -> int:
    parsed = int(value)
    if parsed < 0:
        raise argparse.ArgumentTypeError("must be non-negative")
    return parsed


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--input", help="reporter output file (default: stdin)")
    parser.add_argument("--min-pass", type=non_negative_int, default=0,
                        help="baseline the PASS total must reach")
    parser.add_argument("--max-skip", type=non_negative_int, default=0,
                        help="how many by-design SKIPPED tests the run may contain "
                             "(they never count towards --min-pass)")
    parser.add_argument("--playwright-rc", type=int, default=0,
                        help="exit code of the playwright run being judged")
    parser.add_argument("--json", action="store_true", help="machine readable output")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.input:
        path = Path(args.input)
        if not path.is_file():
            print(f"E2E_SUMMARY status=UNVERIFIABLE reason=input missing: {path}")
            return 2
        text = path.read_text(encoding="utf-8", errors="replace")
    else:
        text = sys.stdin.read()

    parsed = parse_reporter_output(text)
    code, status, detail = decide(
        parsed, playwright_rc=args.playwright_rc, min_pass=args.min_pass,
        max_skip=args.max_skip)
    summary = parsed["summary"] or {
        "pass": 0, "failed": 0, "unverified": 0, "skipped": 0}

    if args.json:
        print(json.dumps({
            "status": status,
            "exit_code": code,
            "detail": detail,
            "playwright_rc": args.playwright_rc,
            "min_pass": args.min_pass,
            "max_skip": args.max_skip,
            "summary": parsed["summary"],
            "counted": parsed["counted"],
            "drift": parsed["drift"],
            "cases": parsed["cases"],
        }, ensure_ascii=False))
    else:
        print(
            f"E2E_SUMMARY status={status} pass={summary['pass']} "
            f"failed={summary['failed']} unverified={summary['unverified']} "
            f"skipped={summary['skipped']} "
            f"min_pass={args.min_pass} max_skip={args.max_skip} "
            f"playwright_rc={args.playwright_rc} "
            f"exit={code} detail={detail}"
        )
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
