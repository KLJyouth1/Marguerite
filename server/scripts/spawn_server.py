#!/usr/bin/env python3
"""在 Windows 上脱离当前会话启动 uvicorn，并打印真正监听端口的进程号。

包装进程与 uvicorn 可能不是同一个 PID（venv 启动器/解释器差异），
所以这里在子进程启动后轮询端口占用者，把监听者 PID 交给 start.sh。
"""
from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]

# HARDCODED-CONSTANTS
# netstat 输出是空格分隔的 5 列：状态在第 4 列、PID 在第 5 列（0 基下标 3/4）。
NETSTAT_TIMEOUT_SECONDS = 5
NETSTAT_MIN_COLUMNS = 5
NETSTAT_STATE_COLUMN = 3
NETSTAT_PID_COLUMN = 4
PORT_RELEASE_POLL_SECONDS = 0.2


def listener_pid(port: int) -> int | None:
    try:
        result = subprocess.run(
            ["netstat", "-ano", "-p", "TCP"], capture_output=True, text=True, timeout=NETSTAT_TIMEOUT_SECONDS
        )
    except (OSError, subprocess.SubprocessError):
        return None
    for line in (result.stdout or "").splitlines():
        parts = line.split()
        if len(parts) < NETSTAT_MIN_COLUMNS or parts[NETSTAT_STATE_COLUMN].upper() != "LISTENING":
            continue
        if parts[1].rsplit(":", 1)[-1] == str(port):
            try:
                return int(parts[NETSTAT_PID_COLUMN])
            except ValueError:
                return None
    return None


def main() -> int:
    host = sys.argv[1]
    port = int(sys.argv[2])
    log = (ROOT / "logs" / "server.log").open("ab")
    kwargs = {}
    if os.name == "nt":
        kwargs["creationflags"] = (
            subprocess.DETACHED_PROCESS
            | subprocess.CREATE_NEW_PROCESS_GROUP
            | getattr(subprocess, "CREATE_BREAKAWAY_FROM_JOB", 0x01000000)
        )
    else:
        kwargs["start_new_session"] = True
    command = [sys.executable, "-m", "uvicorn", "app.main:app", "--host", host, "--port", str(port)]
    try:
        process = subprocess.Popen(
            command,
            cwd=ROOT,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            close_fds=True,
            **kwargs,
        )
    except OSError:
        # 某些作业对象不允许 breakaway：退回普通新进程组
        kwargs.pop("creationflags", None)
        if os.name == "nt":
            kwargs["creationflags"] = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP
        process = subprocess.Popen(
            command,
            cwd=ROOT,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            close_fds=True,
            **kwargs,
        )
    log.close()
    # 只做短暂等待：若启动器已把解释器拉起，尽量把真正的监听者 PID 报给调用方。
    # 更长的就绪等待由 start.sh 负责（不依赖这里）。
    deadline = time.time() + 8
    while time.time() < deadline:
        owner = listener_pid(port)
        if owner:
            print(owner)
            return 0
        time.sleep(PORT_RELEASE_POLL_SECONDS)
    print(process.pid)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
