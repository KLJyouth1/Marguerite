#!/usr/bin/env python3
"""Contract test for scripts/webui_e2e_summary.py.

What this proves
----------------
The e2e gate is only trustworthy if the three reporter states stay distinct all
the way down to an exit code. This file checks that, and it checks it twice:

  --self-test        judge fixed reporter transcripts (deterministic, no browser)
  --with-playwright  run four REAL Playwright scenarios and read what the
                     reporter actually printed:
                       all green        -> PASS       -> gate exit 0
                       failed assert     -> FAILED     -> gate exit 1
                       setup threw       -> FAILED     -> gate exit 1
                       no assertion      -> UNVERIFIED -> gate exit 1

Each scenario is additionally re-judged with `--playwright-rc 0`, i.e. as if the
runner's exit code had been lost on the way to the gate. A lost rc must never
turn a red run green.

Exit: 0 only when every check passed. Missing node/npx/@playwright/test is
reported as 未验证 and exits 1 — an unrunnable check is not a pass.
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
SUMMARY_SCRIPT = HERE / "webui_e2e_summary.py"
REPORTER = REPO / "webui" / "e2e" / "three-state-reporter.mjs"
SANDBOX = REPO / "webui" / ".qa-tmp" / "e2e-contract"

sys.path.insert(0, str(HERE))
import webui_e2e_summary as mod  # noqa: E402  (same directory, real fixtures)

STATUS_RE = re.compile(r"status=(\S+)")


def judge(text: str, *, playwright_rc: int, min_pass: int) -> tuple[int, str]:
    """Run the real CLI and return (exit code, status token)."""
    proc = subprocess.run(
        [sys.executable, "-B", str(SUMMARY_SCRIPT),
         "--min-pass", str(min_pass), "--playwright-rc", str(playwright_rc)],
        input=text, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    match = STATUS_RE.search(proc.stdout or "")
    return proc.returncode, (match.group(1) if match else f"<no status: {proc.stdout!r}>")


class Score:
    def __init__(self) -> None:
        self.checks = 0
        self.failures = 0

    def expect(self, name: str, ok: bool, detail: str = "") -> None:
        self.checks += 1
        if not ok:
            self.failures += 1
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}{'' if ok else f': {detail}'}")

    def report(self) -> int:
        print(f"E2E_CONTRACT checks={self.checks} failures={self.failures}")
        return 1 if self.failures else 0


def fixture_checks(score: Score) -> None:
    """Transcript-level: the three states must map to three distinguishable verdicts."""
    cases = [
        # (name, transcript, playwright_rc, min_pass, want exit, want status)
        ("all green reaches the gate as PASS",
         mod.FIXTURE_ALL_PASS, 0, 2, 0, "GREEN"),
        ("all green below baseline stays red",
         mod.FIXTURE_ALL_PASS, 0, 3, 1, "BELOW_BASELINE"),
        ("failed assertion reaches the gate as FAILED",
         mod.FIXTURE_ASSERTION_FAILED, 1, 1, 1, "PLAYWRIGHT_FAILED"),
        ("failed assertion stays red if the runner rc is lost",
         mod.FIXTURE_ASSERTION_FAILED, 0, 1, 1, "ASSERTION_FAILED"),
        ("passing without an assertion reaches the gate as UNVERIFIED",
         mod.FIXTURE_NO_ASSERTION, 1, 0, 1, "PLAYWRIGHT_FAILED"),
        ("missing assertions stay red if the runner rc is lost",
         mod.FIXTURE_NO_ASSERTION, 0, 0, 1, "UNVERIFIED_PRESENT"),
        ("no SUMMARY line is unreadable, not green",
         mod.FIXTURE_NO_SUMMARY, 0, 0, 2, "NO_SUMMARY"),
        ("stock `N passed` line is not the contract",
         "  98 passed\n", 0, 0, 2, "NO_SUMMARY"),
    ]
    for name, text, prc, min_pass, want_code, want_status in cases:
        code, status = judge(text, playwright_rc=prc, min_pass=min_pass)
        score.expect(name, code == want_code and status == want_status,
                     f"got exit={code} status={status}, want exit={want_code} status={want_status}")


def run_playwright(rel_spec: str) -> tuple[int, str]:
    """Run one spec in the sandbox with the production reporter; return (rc, output).

    shell=True on purpose: on Windows `npx` is `npx.cmd`, which CreateProcess
    cannot start from a list-style argv.
    """
    proc = subprocess.run(
        f"npx playwright test --config playwright.contract.config.ts {rel_spec}",
        cwd=str(SANDBOX), capture_output=True, text=True,
        encoding="utf-8", errors="replace", shell=True,
    )
    return proc.returncode, (proc.stdout or "") + (proc.stderr or "")


SPEC_PASS = """import { test, expect } from '@playwright/test'

test('contract: assertion ran and matched', async () => {
  expect(1).toBe(1)
})
"""

SPEC_ASSERTION = """import { test, expect } from '@playwright/test'

test('contract: assertion ran and mismatched', async () => {
  expect(1).toBe(2)
})
"""

SPEC_SETUP = """import { test, expect } from '@playwright/test'

test.beforeEach(async () => {
  throw new Error('contract: fixture setup blew up')
})

test('contract: never reached an assertion', async () => {
  expect(1).toBe(1)
})
"""

CONFIG = """import { defineConfig } from '@playwright/test'

// Mirrors nothing from webui/playwright.config.ts except the reporter, which is
// loaded by absolute path from the real file on purpose: this test must exercise
// the reporter that ships, not a copy of it.
export default defineConfig({
  testDir: '.',
  fullyParallel: false,
  retries: 0,
  workers: 1,
  timeout: 30_000,
  reporter: [['{REPORTER_PATH}']],
})
"""


def state_of(output: str, state: str) -> bool:
    parsed = mod.parse_reporter_output(output)
    return any(c["state"] == state for c in parsed["cases"])


def totals(output: str) -> dict | None:
    return mod.parse_reporter_output(output)["summary"]


def playwright_checks(score: Score) -> bool:
    if shutil.which("npx") is None:
        print("  [FAIL] npx 不可用 — 真实三态场景未验证（未验证≠通过）")
        score.checks += 1
        score.failures += 1
        return False
    if not REPORTER.is_file():
        print(f"  [FAIL] 生产 reporter 缺失: {REPORTER}")
        score.checks += 1
        score.failures += 1
        return False
    if not (REPO / "webui" / "node_modules" / "@playwright" / "test").exists():
        print("  [FAIL] webui/node_modules/@playwright/test 缺失 — 真实三态场景未验证")
        score.checks += 1
        score.failures += 1
        return False

    SANDBOX.mkdir(parents=True, exist_ok=True)
    (SANDBOX / "playwright.contract.config.ts").write_text(
        CONFIG.replace("{REPORTER_PATH}", REPORTER.as_posix()), encoding="utf-8")
    for name, body in (("contract-pass.spec.ts", SPEC_PASS),
                       ("contract-assert.spec.ts", SPEC_ASSERTION),
                       ("contract-setup.spec.ts", SPEC_SETUP),
                       ("contract-no-expect.spec.ts", "import { test } from '@playwright/test'\ntest('no assertion', () => {})\n")):
        (SANDBOX / name).write_text(body, encoding="utf-8")

    scenarios = [
        ("contract-pass.spec.ts", "PASS", "GREEN", 0, None, None),
        ("contract-assert.spec.ts", "FAILED", "PLAYWRIGHT_FAILED", 1,
         "ASSERTION_FAILED", 1),
        ("contract-setup.spec.ts", "FAILED", "PLAYWRIGHT_FAILED", 1,
         "ASSERTION_FAILED", 1),
        ("contract-no-expect.spec.ts", "UNVERIFIED", "PLAYWRIGHT_FAILED", 1,
         "UNVERIFIED_PRESENT", 1),
    ]
    for spec, want_state, want_status, want_code, alt_status, alt_code in scenarios:
        try:
            rc, output = run_playwright(spec)
        except Exception as exc:  # never leave the sandbox behind on a crash
            score.expect(f"{spec}: playwright ran", False, str(exc))
            shutil.rmtree(SANDBOX, ignore_errors=True)
            return True
        if "SUMMARY" not in output:
            score.expect(f"{spec}: reporter emitted a SUMMARY", False,
                         output.strip().splitlines()[-1] if output.strip() else "<no output>")
            continue
        summary = totals(output)
        score.expect(f"{spec}: reporter line is {want_state}",
                     state_of(output, want_state),
                     f"parsed cases={[c['state'] for c in mod.parse_reporter_output(output)['cases']]}")
        code, status = judge(output, playwright_rc=rc, min_pass=1)
        score.expect(f"{spec}: gate reads it as {want_status} (playwright rc={rc})",
                     code == want_code and status == want_status,
                     f"got exit={code} status={status} totals={summary}")
        if alt_status is not None:
            code2, status2 = judge(output, playwright_rc=0, min_pass=1)
            score.expect(f"{spec}: still red when the runner rc is lost",
                         code2 == alt_code and status2 == alt_status,
                         f"got exit={code2} status={status2}")
    shutil.rmtree(SANDBOX, ignore_errors=True)
    return True


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--self-test", action="store_true",
                        help="transcript fixtures only (no browser)")
    parser.add_argument("--with-playwright", action="store_true",
                        help="also run four real Playwright scenarios")
    args = parser.parse_args(argv)

    score = Score()
    fixture_checks(score)
    if args.with_playwright:
        playwright_checks(score)
    else:
        print("  [SKIP] --with-playwright 未给出：真实三态场景未运行（不计入通过）")
    if args.self_test:
        print("  [note] --self-test 等价于仅 transcript 检查")
    return score.report()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
