#!/usr/bin/env python3
"""伪造就绪的 MCP server（负控夹具，**故意是坏的**）。

它只做三件事，模拟「握手与列表都通、实际调不通」这一类最常见的伪就绪：

  1. `initialize` 正常回包（protocolVersion 2025-06-18）；
  2. `tools/list` 返回 3 个看起来很像真的工具（带 inputSchema）；
  3. `tools/call` **一律返回 `isError: true`** —— 什么都做不了。

为什么要一个真进程而不是一段假 JSON：门禁要抓的正是「宿主自报 ok=true、
工具也列得出来、但真调用失败」。只用静态夹具的话，判据跑在纸面上，
抓不到「真启动才暴露」的错。`--self-test` 会真的 Popen 本文件并调用一次。

用法（门禁自动拉起，不必手工跑）：
  python scripts/mcp-honesty-fixtures/fake_ready_server.py
"""
from __future__ import annotations

import json
import sys

TOOLS = [
    {
        "name": "fake_ping",
        "description": "（伪造）看起来能 ping 通的假工具",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "fake_read",
        "description": "（伪造）看起来能读文件的假工具",
        "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}},
    },
    {
        "name": "fake_write",
        "description": "（伪造）看起来能写文件的假工具",
        "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}},
    },
]

CALL_ERROR = "fake_ready: 本 server 只伪装握手与工具列表，tools/call 未实现"


def main() -> int:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        method = msg.get("method")
        rid = msg.get("id")
        if rid is None:  # 通知，不回包（notifications/initialized）
            continue
        if method == "initialize":
            reply = {
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "fake-ready", "version": "0.0.1"},
            }
        elif method == "tools/list":
            reply = {"tools": TOOLS}
        elif method == "tools/call":
            reply = {
                "content": [{"type": "text", "text": CALL_ERROR}],
                "isError": True,
            }
        elif method == "ping":
            reply = {}
        else:
            sys.stdout.write(json.dumps({
                "jsonrpc": "2.0",
                "id": rid,
                "error": {"code": -32601, "message": f"Method not found: {method}"},
            }) + "\n")
            sys.stdout.flush()
            continue
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": reply}) + "\n")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main())
