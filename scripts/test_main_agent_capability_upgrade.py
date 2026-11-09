# SPDX-License-Identifier: MIT
"""主智能体能力升级的前置红灯；只读取并执行现有 verify.sh 汇总段。"""

from __future__ import annotations

import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERIFY = ROOT / "scripts" / "verify.sh"
SUMMARY_MARKER = "# 汇总（铁证）"


def run_summary(
    *, passed: list[str], skipped: list[str], not_run: list[str] | None = None
) -> subprocess.CompletedProcess[str]:
    source = VERIFY.read_text(encoding="utf-8")
    summary = SUMMARY_MARKER + source.split(SUMMARY_MARKER, 1)[1]
    bash = shutil.which("bash")
    if bash is None:
        for candidate in (
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Program Files\Git\usr\bin\bash.exe",
        ):
            if Path(candidate).is_file():
                bash = candidate
                break
    if bash is None:
        raise AssertionError("未取得 bash，无法执行 verify.sh 汇总段")
    passed_literal = " ".join(passed)
    skipped_literal = " ".join(skipped)
    not_run_literal = " ".join(not_run or [])
    command = (
        f'PASSED=({passed_literal}); SKIPPED=({skipped_literal}); FAILED=(); NOT_RUN=({not_run_literal}); '
        'C_HEAD=""; C_PASS=""; C_FAIL=""; C_RST=""; '
        'eval "$(cat)"'
    )
    return subprocess.run(
        [bash, "-c", command],
        input=summary,
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        check=False,
        cwd=ROOT,
    )


class VerifyThreeStateTest(unittest.TestCase):
    def test_default_rejects_unverified_even_when_checks_passed(self) -> None:
        result = run_summary(passed=["core"], skipped=["optional"])

        self.assertNotEqual(
            result.returncode,
            0,
            f"默认模式下存在 UNVERIFIED 也必须非零退出；stdout={result.stdout!r} stderr={result.stderr!r}",
        )

    def test_default_rejects_zero_passed_checks(self) -> None:
        result = run_summary(passed=[], skipped=["all-unavailable"])

        self.assertNotEqual(
            result.returncode,
            0,
            f"零 PASS 且无有效证据不得 exit 0；stdout={result.stdout!r} stderr={result.stderr!r}",
        )

    def test_zero_skips_is_the_only_all_green_exit_zero(self) -> None:
        result = run_summary(passed=["core"], skipped=[])

        self.assertEqual(
            result.returncode,
            0,
            f"零 FAILED 且零 SKIPPED 才允许全绿；stdout={result.stdout!r} stderr={result.stderr!r}",
        )

    def test_not_run_is_visible_and_nonzero(self) -> None:
        result = run_summary(passed=["static"], skipped=[], not_run=["core-tests — 阶段A失败"])

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("NOT_RUN", result.stdout)
        self.assertIn("阶段A失败", result.stdout)

    def test_all_mode_uses_stages_and_does_not_abort_on_hardcoded_failure(self) -> None:
        source = VERIFY.read_text(encoding="utf-8")

        self.assertIn("run_precheck check_commit_consistency", source)
        self.assertIn('run_dependent "check_core_tests" check_core_tests', source)
        self.assertNotRegex(
            source,
            r'check_hardcoded_values\n\s+if \[ "\$\?" -ne 0 \]; then\n\s+echo .*停止后续构建与测试',
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
