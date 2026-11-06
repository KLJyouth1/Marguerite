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


def run_summary(*, passed: list[str], skipped: list[str]) -> subprocess.CompletedProcess[str]:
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
    command = (
        f'PASSED=({passed_literal}); SKIPPED=({skipped_literal}); FAILED=(); '
        'C_HEAD=""; C_PASS=""; C_FAIL=""; C_RST=""; VERIFY_STRICT=1; '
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
    def test_strict_mode_rejects_unverified_even_when_checks_passed(self) -> None:
        result = run_summary(passed=["core"], skipped=["optional"])

        self.assertNotEqual(
            result.returncode,
            0,
            f"strict 下存在 UNVERIFIED 必须非零退出；stdout={result.stdout!r} stderr={result.stderr!r}",
        )

    def test_strict_mode_rejects_zero_passed_checks(self) -> None:
        result = run_summary(passed=[], skipped=["all-unavailable"])

        self.assertNotEqual(
            result.returncode,
            0,
            f"零 PASS 且无有效证据不得 exit 0；stdout={result.stdout!r} stderr={result.stderr!r}",
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
