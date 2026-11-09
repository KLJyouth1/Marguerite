#!/usr/bin/env python3
"""Turn the Playwright three-state reporter into a gate-readable verdict.

Why this exists
---------------
`webui/e2e/three-state-reporter.mjs` is the *default* reporter, so a Playwright
run prints `SUMMARY PASS=n FAILED=n UNVERIFIED=n` and never the stock
`  n passed` line. The gate used to parse `  n passed` out of the output, found
nothing, and failed the e2e item even when every spec passed — a permanently
red ratchet is worse than no ratchet, because it trains people to ignore red.

This script is the single place that decides the e2e verdict, and it keeps the
three states distinct instead of collapsing them:

  PASS        assertions ran and matched
  FAILED      assertions ran and did not match
  UNVERIFIED  the test ended without a single expect step (setup blew up,
              timeout before the first assertion) — neither pass nor failure

Exit codes
----------
0  Playwright succeeded, no UNVERIFIED, and pass count >= the baseline
1  verdict is red (Playwright failed / below baseline / UNVERIFIED present)
2  contract not met: no parseable SUMMARY line, so the run proves nothing

A missing SUMMARY line is exit 2, never exit 0. "Could not read the result" is
not a pass.

Usage
-----
  python scripts/webui_e2e_summary.py [--input FILE] [--min-pass N]
                                      [--playwright-rc R] [--json]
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

SUMMARY_RE = re.compile(
    r"^SUMMARY\s+PASS=(\d+)\s+FAILED=(\d+)\s+UNVERIFIED=(\d+)\s*$"
)
CASE_RE = re.compile(r"^(PASS|FAILED|UNVERIFIED)\s+(\S+):(\d+):\d+\s+(.*)$")

# Fixtures are real reporter output, copied from the format contract in
# webui/e2e/three-state-reporter.mjs (onTestEnd + onEnd), not invented prose.
FIXTURE_ALL_PASS = "\n".join([
    "PASS e2e/theme.spec.ts:12:1 theme tokens apply",
    "PASS e2e/theme.spec.ts:30:1 theme survives reload",
    "SUMMARY PASS=2 FAILED=0 UNVERIFIED=0",
    "PASS_RATE=2/(2+0)=100.00% (UNVERIFIED excluded)",
    "UNVERIFIED is neither failure nor pass.",
])
FIXTURE_ASSERTION_FAILED = "\n".join([
    "PASS e2e/theme.spec.ts:12:1 theme tokens apply",
    "FAILED e2e/theme.spec.ts:44:1 approval card survives late idle frame",
    "  Error: expect(received).toBeVisible()",
    "SUMMARY PASS=1 FAILED=1 UNVERIFIED=0",
    "PASS_RATE=1/(1+1)=50.00% (UNVERIFIED excluded)",
    "UNVERIFIED is neither failure nor pass.",
])
FIXTURE_SETUP_FAILED = "\n".join([
    "UNVERIFIED e2e/logs-detail.spec.ts:9:1 sidecar detail view renders",
    "  Error: browser.newContext: Test ended",
    "SUMMARY PASS=0 FAILED=0 UNVERIFIED=1",
    "PASS_RATE=0/(0+0)=N/A (UNVERIFIED excluded)",
    "UNVERIFIED is neither failure nor pass.",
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


def decide(parsed: dict, *, playwright_rc: int, min_pass: int) -> tuple[int, str, str]:
    """Map (reporter totals, playwright rc, baseline) to an exit code + reason."""
    if min_pass < 0:
        return 2, "INVALID_BASELINE", "min_pass must be non-negative"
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
            f"UNVERIFIED={summary['unverified']})"
        )
    if summary["failed"] > 0:
        return 1, "ASSERTION_FAILED", f"{summary['failed']} assertion(s) failed"
    if summary["unverified"] > 0:
        return 1, "UNVERIFIED_PRESENT", (
            f"{summary['unverified']} test(s) ended without an assertion; "
            "skip is not pass"
        )
    if summary["pass"] == 0:
        return 1, "NO_PASSING_TESTS", "zero passing assertions is no evidence, not a green run"
    if summary["pass"] < min_pass:
        return 1, "BELOW_BASELINE", (
            f"pass {summary['pass']} < baseline {min_pass} (ratchet only rises)"
        )
    return 0, "GREEN", (
        f"PASS={summary['pass']} ≥ baseline {min_pass}, "
        "FAILED=0, UNVERIFIED=0"
    )


def self_test() -> int:
    checks = [
        # (name, text, playwright_rc, min_pass, expected code, expected status)
        ("all green", FIXTURE_ALL_PASS, 0, 2, 0, "GREEN"),
        ("below baseline", FIXTURE_ALL_PASS, 0, 3, 1, "BELOW_BASELINE"),
        ("assertion failure", FIXTURE_ASSERTION_FAILED, 1, 1, 1, "PLAYWRIGHT_FAILED"),
        ("assertion failure, rc lost", FIXTURE_ASSERTION_FAILED, 0, 1, 1, "ASSERTION_FAILED"),
        ("setup failure is unverified", FIXTURE_SETUP_FAILED, 1, 0, 1, "PLAYWRIGHT_FAILED"),
        ("unverified blocks a green rc", FIXTURE_SETUP_FAILED, 0, 0, 1, "UNVERIFIED_PRESENT"),
        ("no summary is unverifiable", FIXTURE_NO_SUMMARY, 0, 0, 2, "NO_SUMMARY"),
        ("empty output is unverifiable", "", 0, 0, 2, "NO_SUMMARY"),
        ("negative baseline is rejected", FIXTURE_ALL_PASS, 0, -1, 2, "INVALID_BASELINE"),
        (
            "zero passing tests is not green",
            "SUMMARY PASS=0 FAILED=0 UNVERIFIED=0",
            0,
            0,
            1,
            "NO_PASSING_TESTS",
        ),
    ]
    failures = 0
    for name, text, prc, min_pass, want_code, want_status in checks:
        parsed = parse_reporter_output(text)
        code, status, detail = decide(parsed, playwright_rc=prc, min_pass=min_pass)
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
    code, status, detail = decide(parsed, playwright_rc=0, min_pass=5)
    if (
        parsed["summary"] == {"pass": 5, "failed": 0, "unverified": 0}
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
        parsed, playwright_rc=args.playwright_rc, min_pass=args.min_pass)
    summary = parsed["summary"] or {"pass": 0, "failed": 0, "unverified": 0}

    if args.json:
        print(json.dumps({
            "status": status,
            "exit_code": code,
            "detail": detail,
            "playwright_rc": args.playwright_rc,
            "min_pass": args.min_pass,
            "summary": parsed["summary"],
            "counted": parsed["counted"],
            "drift": parsed["drift"],
            "cases": parsed["cases"],
        }, ensure_ascii=False))
    else:
        print(
            f"E2E_SUMMARY status={status} pass={summary['pass']} "
            f"failed={summary['failed']} unverified={summary['unverified']} "
            f"min_pass={args.min_pass} playwright_rc={args.playwright_rc} "
            f"exit={code} detail={detail}"
        )
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
