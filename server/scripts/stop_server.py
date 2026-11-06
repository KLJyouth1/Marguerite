#!/usr/bin/env python3
from __future__ import annotations

import ctypes
import subprocess
import sys
import time

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def alive(kernel32, pid: int) -> bool:
    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        return False
    kernel32.CloseHandle(handle)
    return True


def main() -> int:
    pid = int(sys.argv[1])
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    if not alive(kernel32, pid):
        print(f"server_not_running pid={pid}")
        return 0
    result = subprocess.run(
        ["taskkill", "/PID", str(pid), "/T", "/F"],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if result.returncode != 0:
        print(f"stop_failed pid={pid} taskkill_exit={result.returncode} output={result.stdout.strip()}")
        return result.returncode
    for _ in range(50):
        if not alive(kernel32, pid):
            print(f"server_stopped pid={pid} taskkill_exit={result.returncode} tree=true")
            return 0
        time.sleep(0.1)
    print(f"stop_failed pid={pid} reason=still_active")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
