#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Offline echo entry for the stub-hello manifest example."""

from __future__ import annotations

import argparse
import json
import sys
from typing import Any

TOOL_NAME = "stub.echo"


def error(request_id: Any, code: int, message: str, machine_code: str) -> dict[str, Any]:
    return {
        "jsonrpc": "2.0",
        "id": request_id,
        "error": {
            "code": code,
            "message": message,
            "data": {"code": machine_code, "retryable": False},
        },
    }


def call_echo(request_id: Any, params: Any) -> dict[str, Any]:
    if not isinstance(params, dict) or params.get("name") != TOOL_NAME:
        return error(request_id, -32602, "unknown tool", "TOOL_NOT_FOUND")
    arguments = params.get("arguments")
    if not isinstance(arguments, dict) or set(arguments) != {"text"}:
        return error(request_id, -32602, "arguments must contain only text", "INVALID_PARAMS")
    text = arguments["text"]
    if not isinstance(text, str) or len(text) > 4096:
        return error(request_id, -32602, "text must be a string of at most 4096 chars", "INVALID_PARAMS")
    return {
        "jsonrpc": "2.0",
        "id": request_id,
        "result": {"ok": True, "data": {"text": text}},
    }


def handle(request: Any) -> dict[str, Any]:
    if not isinstance(request, dict):
        return error(None, -32600, "request must be an object", "INVALID_REQUEST")
    request_id = request.get("id")
    if request.get("jsonrpc") != "2.0" or request.get("method") != "tools/call":
        return error(request_id, -32601, "only tools/call is accepted", "METHOD_NOT_FOUND")
    return call_echo(request_id, request.get("params"))


def emit(value: dict[str, Any]) -> None:
    print(json.dumps(value, ensure_ascii=False, separators=(",", ":")), flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--call", metavar="TEXT", help="echo once without entering stdin/stdout mode")
    args = parser.parse_args()
    if args.call is not None:
        emit(handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": TOOL_NAME, "arguments": {"text": args.call}
        }}))
        return 0

    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError:
            emit(error(None, -32700, "invalid JSON", "PARSE_ERROR"))
            continue
        emit(handle(request))
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    sys.exit(main())
