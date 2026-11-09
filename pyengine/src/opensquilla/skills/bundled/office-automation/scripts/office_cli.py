from __future__ import annotations

import json
import os
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

from errors import OfficeError

MAX_REQUEST_BYTES = 2 * 1024 * 1024
WORKER = Path(__file__).with_name("office_worker.py")
ENV_KEYS = {
    "path",
    "pathext",
    "systemroot",
    "windir",
    "comspec",
    "temp",
    "tmp",
    "userprofile",
    "appdata",
    "localappdata",
    "programfiles",
    "programfiles(x86)",
    "programw6432",
}


def _child_env() -> dict[str, str]:
    env = {key: value for key, value in os.environ.items() if key.casefold() in ENV_KEYS}
    env["PYTHONIOENCODING"] = "utf-8"
    env["PYTHONUTF8"] = "1"
    return env


def _timeout(request: dict[str, Any]) -> float:
    value = request.get("timeout_seconds", 30.0)
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return 30.0
    return float(value) if 0 < value <= 120 else 30.0


def run_worker(
    request: dict[str, Any],
    *,
    runner: Callable[..., Any] | None = None,
) -> dict[str, Any]:
    operation = request.get("operation") if isinstance(request, dict) else None
    timeout = _timeout(request)
    execute = runner or subprocess.run
    try:
        completed = execute(
            [sys.executable, str(WORKER)],
            input=json.dumps(request, ensure_ascii=False).encode("utf-8"),
            capture_output=True,
            timeout=timeout,
            check=False,
            env=_child_env(),
        )
    except subprocess.TimeoutExpired:
        return OfficeError(
            "TIMEOUT",
            f"办公操作超过 {timeout:g} 秒，worker 已终止",
            retryable=True,
            details={"timeout_seconds": timeout, "com_process_may_remain": True},
        ).as_result(operation)
    except OSError as exc:
        return OfficeError(
            "WORKER_START_FAILED",
            "无法启动办公 worker",
            details={"error": str(exc)[:500]},
        ).as_result(operation)
    if completed.returncode != 0:
        return OfficeError(
            "WORKER_FAILED",
            "办公 worker 异常退出",
            details={
                "returncode": completed.returncode,
                "stderr": completed.stderr.decode("utf-8", errors="replace")[:500],
            },
        ).as_result(operation)
    try:
        result = json.loads(completed.stdout)
    except (json.JSONDecodeError, UnicodeDecodeError) as exc:
        return OfficeError(
            "WORKER_PROTOCOL_ERROR",
            "办公 worker 未返回有效 JSON",
            details={"error": str(exc)[:300]},
        ).as_result(operation)
    if not isinstance(result, dict) or not isinstance(result.get("ok"), bool):
        return OfficeError(
            "WORKER_PROTOCOL_ERROR",
            "办公 worker 返回结构不完整",
        ).as_result(operation)
    return result


def main(stdin_bytes: bytes | None = None) -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    data = sys.stdin.buffer.read(MAX_REQUEST_BYTES + 1) if stdin_bytes is None else stdin_bytes
    if len(data) > MAX_REQUEST_BYTES:
        result = OfficeError("INPUT_TOO_LARGE", "JSON 请求超过 2 MiB 限制").as_result()
    else:
        try:
            request = json.loads(data)
            if not isinstance(request, dict):
                raise OfficeError("INVALID_PARAMS", "请求必须是 JSON 对象")
            result = run_worker(request)
        except (json.JSONDecodeError, UnicodeDecodeError):
            result = OfficeError("INVALID_JSON", "stdin 必须是 UTF-8 JSON 对象").as_result()
        except OfficeError as exc:
            result = exc.as_result()
    sys.stdout.write(json.dumps(result, ensure_ascii=False, default=str))
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
