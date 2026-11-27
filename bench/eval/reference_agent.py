#!/usr/bin/env python3
"""仅用于验证 promptfoo provider 的夹具执行器：按题面找到参考解并执行。

这不是模型，也没有推理能力；它和 `run_terminal20.py --mode reference` 一样，
只证明「题面 → 临时目录 → check」的链路是通的。不要把它的 20/20 当作模型分数。
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def main() -> int:
    instruction = os.environ.get("TASK_INSTRUCTION", "")
    task_dir = Path(os.environ.get("TASK_DIR", "."))
    for line in (HERE / "terminal20.jsonl").read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        case = json.loads(line)
        if case["instruction"] == instruction:
            bash = os.environ.get("BASH") or r"C:\Program Files\Git\bin\bash.exe"
            return subprocess.run(
                [bash, "-c", case["solution"]],
                cwd=task_dir,
                text=True,
                encoding="utf-8",
                errors="replace",
            ).returncode
    print(f"no case matched instruction: {instruction!r}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
