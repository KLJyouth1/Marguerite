#!/usr/bin/env python3
"""在临时目录里执行 `terminal20.jsonl` 的 20 条 CLI 任务。

两种模式：

1. `--mode reference`（默认）：执行题目自带参考解，再跑判定命令。
   这只验证**评测夹具**本身可执行，不是模型分数，不能当 pass@1 上报。
2. `--mode agent --agent-cmd "..."`：对每条题调用外部 agent 命令；命令通过环境变量
   `TASK_INSTRUCTION` / `TASK_DIR` 拿到任务，并在 `TASK_DIR` 里执行。判定命令仍由
   本 runner 执行，agent 不能改判定。

bash 查找顺序：`--bash` > `$BASH` > `C:\\Program Files\\Git\\bin\\bash.exe` > PATH。
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES = HERE / "terminal20.jsonl"


def find_bash(explicit: str | None) -> str:
    candidates = [explicit, os.environ.get("BASH"), r"C:\Program Files\Git\bin\bash.exe"]
    for candidate in candidates:
        if candidate and Path(candidate).exists():
            return candidate
    found = shutil.which("bash")
    if found:
        return found
    raise SystemExit("找不到 bash：用 --bash 指定，或安装 Git for Windows")


def run_script(bash: str, script: str, cwd: Path, timeout: float) -> subprocess.CompletedProcess:
    path = cwd / ".eval-step.sh"
    path.write_text(script, encoding="utf-8", newline="\n")
    try:
        return subprocess.run(
            [bash, str(path)],
            cwd=cwd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            env={**os.environ, "TASK_DIR": str(cwd)},
        )
    finally:
        path.unlink(missing_ok=True)


def load_cases() -> list[dict]:
    cases = []
    for line in CASES.read_text(encoding="utf-8").splitlines():
        if line.strip():
            cases.append(json.loads(line))
    if len(cases) != 20:
        raise SystemExit(f"期望 20 条，实际 {len(cases)} 条: {CASES}")
    return cases


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=["reference", "agent"], default="reference")
    parser.add_argument("--agent-cmd", default="")
    parser.add_argument("--bash", default=None)
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument("--json", type=Path, default=HERE / "terminal20-result.json")
    args = parser.parse_args()
    if args.mode == "agent" and not args.agent_cmd.strip():
        print("--mode agent 必须提供 --agent-cmd", file=sys.stderr)
        return 2

    bash = find_bash(args.bash)
    cases = load_cases()
    results = []
    started = time.time()
    for case in cases:
        with tempfile.TemporaryDirectory(prefix=f"mq-eval-{case['id']}-") as tmp:
            cwd = Path(tmp)
            setup = run_script(bash, case["setup"], cwd, args.timeout) if case["setup"] else None
            if setup is not None and setup.returncode != 0:
                results.append(
                    {
                        "id": case["id"],
                        "passed": False,
                        "stage": "setup",
                        "stderr": setup.stderr[-800:],
                    }
                )
                continue
            if args.mode == "reference":
                step = run_script(bash, case["solution"], cwd, args.timeout)
                stage = "solution"
            else:
                env = {
                    **os.environ,
                    "TASK_INSTRUCTION": case["instruction"],
                    "TASK_DIR": str(cwd),
                }
                step = subprocess.run(
                    args.agent_cmd,
                    shell=True,
                    cwd=cwd,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    timeout=args.timeout,
                    env=env,
                )
                stage = "agent"
            if step.returncode != 0:
                results.append(
                    {
                        "id": case["id"],
                        "passed": False,
                        "stage": stage,
                        "exit": step.returncode,
                        "stdout": step.stdout[-800:],
                        "stderr": step.stderr[-800:],
                    }
                )
                continue
            check = run_script(bash, case["check"], cwd, args.timeout)
            results.append(
                {
                    "id": case["id"],
                    "passed": check.returncode == 0,
                    "stage": "check",
                    "exit": check.returncode,
                    "stderr": check.stderr[-800:] if check.returncode else "",
                }
            )

    passed = sum(1 for r in results if r["passed"])
    report = {
        "mode": args.mode,
        "cases": len(cases),
        "passed": passed,
        "failed": len(cases) - passed,
        "passRate": round(passed / len(cases), 4) if cases else 0.0,
        "elapsedSec": round(time.time() - started, 2),
        "bash": bash,
        "note": (
            "reference 模式只验证夹具可执行，不是模型分数"
            if args.mode == "reference"
            else "agent 模式：外部命令在 TASK_DIR 执行，判定由 runner 执行"
        ),
        "results": results,
    }
    args.json.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(report, ensure_ascii=False, indent=2))
    print(f"report: {args.json}")
    return 0 if passed == len(cases) else 1


if __name__ == "__main__":
    raise SystemExit(main())
