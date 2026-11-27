#!/usr/bin/env python3
"""promptfoo 自定义 provider：把一条 terminal20 题真正跑在临时目录里。

promptfoo 通过 stdin 传 `{vars: {id: "t01-..."}}`，本脚本：
1. 按 id 找到题目；
2. 在临时目录执行 setup；
3. 执行 `$AGENT_CMD`（agent 只能看到 TASK_INSTRUCTION/TASK_DIR）；
4. 由本脚本执行题目自带的 check（agent 不能改判定）；
5. 输出 `RESULT: PASS|FAIL` 供 promptfoo 断言。

没有 `AGENT_CMD` 时明确失败，避免把「没接模型」伪装成 0 分或 100 分。
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from run_terminal20 import find_bash, load_cases, run_script  # noqa: E402


def main() -> int:
    try:
        # promptfoo 的 exec provider 把 provider 配置与本次 payload 作为两个 JSON
        # 参数追加在命令后面（不是 stdin）；取最后一个参数即可。直接命令行运行时
        # 没有参数，再回退到 stdin。
        raw = sys.argv[-1] if len(sys.argv) > 1 else sys.stdin.read()
        payload = json.loads(raw)
    except Exception as exc:
        print(json.dumps({"output": f"provider input error: {exc}"}))
        return 1
    case_id = (payload.get("vars") or {}).get("id")
    cases = {c["id"]: c for c in load_cases()}
    case = cases.get(case_id)
    if not case:
        print(json.dumps({"output": f"unknown case: {case_id}"}))
        return 1
    agent_cmd = os.environ.get("AGENT_CMD", "").strip()
    if not agent_cmd:
        print(json.dumps({"output": "RESULT: FAIL\nmissing AGENT_CMD"}))
        return 0

    bash = find_bash(os.environ.get("BASH"))
    with tempfile.TemporaryDirectory(prefix=f"mq-pf-{case_id}-") as tmp:
        cwd = Path(tmp)
        if case["setup"]:
            setup = run_script(bash, case["setup"], cwd, 30)
            if setup.returncode != 0:
                print(json.dumps({"output": f"RESULT: FAIL\nsetup: {setup.stderr[-500:]}"}))
                return 0
        env = {**os.environ, "TASK_INSTRUCTION": case["instruction"], "TASK_DIR": str(cwd)}
        agent = subprocess.run(
            agent_cmd,
            shell=True,
            cwd=cwd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=120,
            env=env,
        )
        check = run_script(bash, case["check"], cwd, 30)
        ok = agent.returncode == 0 and check.returncode == 0
        detail = [
            f"CASE: {case_id}",
            f"RESULT: {'PASS' if ok else 'FAIL'}",
            f"AGENT_EXIT: {agent.returncode}",
            f"CHECK_EXIT: {check.returncode}",
            f"INSTRUCTION: {case['instruction']}",
            "--- agent stdout ---",
            agent.stdout[-1200:],
            "--- agent stderr ---",
            agent.stderr[-800:],
        ]
        print(json.dumps({"output": "\n".join(detail)}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
