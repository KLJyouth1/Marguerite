#!/usr/bin/env python3
"""探测 TCP 端口占用者（跨平台，仅标准库）。

用法: port_probe.py <port>
输出: free | pid=<n> | unknown
退出码恒为 0，调用方解析文本，避免 `set -e` 下的歧义。
"""
from __future__ import annotations

import os
import re
import socket
import subprocess
import sys


def _run(cmd: list[str]) -> str:
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
        return result.stdout or ""
    except (OSError, subprocess.SubprocessError):
        return ""


def _windows_pid(port: int) -> int | None:
    for line in _run(["netstat", "-ano", "-p", "TCP"]).splitlines():
        parts = line.split()
        if len(parts) < 5 or parts[3].upper() != "LISTENING":
            continue
        if parts[1].rsplit(":", 1)[-1] == str(port):
            try:
                return int(parts[4])
            except ValueError:
                return None
    return None


def _posix_pid(port: int) -> int | None:
    out = _run(["ss", "-ltnp"])
    if out:
        for line in out.splitlines():
            if re.search(rf":{port}\s", line):
                match = re.search(r"pid=(\d+)", line)
                return int(match.group(1)) if match else None
        return None
    out = _run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"])
    for token in out.split():
        if token.isdigit():
            return int(token)
    return None


def _accepts_connections(port: int) -> bool:
    for family, host in ((socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1")):
        try:
            with socket.socket(family, socket.SOCK_STREAM) as sock:
                sock.settimeout(1.0)
                if sock.connect_ex((host, port)) == 0:
                    return True
        except OSError:
            continue
    return False


def main() -> int:
    if len(sys.argv) != 2:
        print("unknown")
        return 0
    port = int(sys.argv[1])
    pid = _windows_pid(port) if os.name == "nt" else _posix_pid(port)
    if pid:
        print(f"pid={pid}")
    elif _accepts_connections(port):
        print("unknown")
    else:
        print("free")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
