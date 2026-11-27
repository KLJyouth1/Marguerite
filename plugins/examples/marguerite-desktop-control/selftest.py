#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""离线自测：用假网关 + 假 CDP 验证协议、连接、工具与测试执行器。

不依赖桌面端、不访问外网。运行：
    python selftest.py
"""

from __future__ import annotations

import base64
import hashlib
import json
import os
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from typing import Any, Dict, List, Tuple

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

PASSED: List[str] = []
FAILED: List[str] = []
ART = Path(tempfile.gettempdir()) / "marguerite-desktop-control-selftest"
ART.mkdir(parents=True, exist_ok=True)


def check(name: str, condition: bool, detail: str = "") -> None:
    if condition:
        PASSED.append(name)
        print(f"[PASS] {name}")
    else:
        FAILED.append(name)
        print(f"[FAIL] {name} {detail}")


def read_http(conn) -> Tuple[str, str, Dict[str, str], bytes]:
    data = b""
    while b"\r\n\r\n" not in data:
        chunk = conn.recv(4096)
        if not chunk:
            break
        data += chunk
    head, _, rest = data.partition(b"\r\n\r\n")
    lines = head.decode("latin-1", "replace").split("\r\n")
    method, path = (lines[0].split(" ") + ["", ""])[:2]
    headers: Dict[str, str] = {}
    for line in lines[1:]:
        if ":" in line:
            key, value = line.split(":", 1)
            headers[key.strip().lower()] = value.strip()
    return method, path, headers, rest


class FrameReader:
    def __init__(self, conn, initial: bytes = b""):
        self.conn = conn
        self.buf = initial

    def exact(self, n: int) -> bytes:
        while len(self.buf) < n:
            chunk = self.conn.recv(4096)
            if not chunk:
                raise ConnectionError("closed")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def text(self) -> str:
        first, second = self.exact(2)
        opcode = first & 0x0F
        masked = bool(second & 0x80)
        length = second & 0x7F
        if length == 126:
            length = struct.unpack("!H", self.exact(2))[0]
        elif length == 127:
            length = struct.unpack("!Q", self.exact(8))[0]
        mask = self.exact(4) if masked else b""
        payload = self.exact(length)
        if masked:
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        if opcode == 0x9:
            self.send(0xA, payload)
            return self.text()
        return payload.decode("utf-8", "replace")

    def send(self, opcode: int, payload: bytes) -> None:
        header = bytearray([0x80 | opcode])
        length = len(payload)
        if length < 126:
            header.append(length)
        elif length < 65536:
            header.append(126)
            header += struct.pack("!H", length)
        else:
            header.append(127)
            header += struct.pack("!Q", length)
        self.conn.sendall(bytes(header) + payload)

    def send_json(self, payload: Any) -> None:
        self.send(0x1, json.dumps(payload, ensure_ascii=False).encode("utf-8"))


def ws_upgrade(conn, headers: Dict[str, str], extra: bytes) -> FrameReader:
    key = headers.get("sec-websocket-key", "")
    accept = base64.b64encode(
        hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
    ).decode()
    conn.sendall(
        (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
        ).encode()
    )
    return FrameReader(conn, extra)


FAKE_METHODS = [
    "health", "status", "mode.get", "mode.switch", "tools.catalog", "skills.list",
    "plans.capabilities", "line.catalog", "tactics.catalog", "team.compositions.list",
    "sessions.list", "usage.status", "memory.stats", "plugins.mcp.list",
]

FAKE_RESPONSES = {
    "health": {"ok": True, "status": "ok"},
    "mode.get": {"ok": True, "mode": "standard", "userModes": [{"id": "solo"}, {"id": "team"}]},
    "mode.switch": {"ok": True, "from": "standard", "to": "solo"},
    "tools.catalog": {"ok": True, "tools": [{"name": "read_file"}, {"name": "shell_exec"}]},
    "skills.list": {"ok": True, "skills": [{"name": "browser-ops"}]},
    "plans.capabilities": {"ok": True, "capabilities": [{"id": "plan"}]},
    "line.catalog": {"ok": True, "lines": [{"id": "swarm"}]},
    "tactics.catalog": {"ok": True, "tactics": [{"id": "recon"}]},
    "team.compositions.list": {"ok": True, "compositions": []},
    "sessions.list": {"ok": True, "sessions": []},
    "usage.status": {"ok": True, "today": 0},
    "memory.stats": {"ok": True, "entries": 0},
    "plugins.mcp.list": {"ok": True, "plugins": []},
}


class FakeGatewayHandler(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        method, path, headers, extra = read_http(self.request)
        if path.startswith("/api/health"):
            body = json.dumps({"ok": True, "status": "ok"}).encode()
            self.request.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                + f"Content-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode()
                + body
            )
            return
        if path != "/ws":
            self.request.sendall(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
            return
        reader = ws_upgrade(self.request, headers, extra)
        reader.send_json({"type": "event", "event": "connect.challenge", "nonce": "test"})
        while True:
            try:
                raw = reader.text()
            except Exception:
                return
            try:
                frame = json.loads(raw)
            except json.JSONDecodeError:
                continue
            if frame.get("method") == "connect":
                reader.send_json({
                    "type": "res", "id": frame.get("id"), "ok": True, "protocol": 3,
                    "policy": {"tick_interval_ms": 30000},
                    "features": {"methods": FAKE_METHODS, "events": ["tick"]},
                })
                continue
            method = frame.get("method")
            request_id = frame.get("id")
            if method in FAKE_RESPONSES:
                reader.send_json({"type": "res", "id": request_id, "ok": True,
                                  "payload": FAKE_RESPONSES[method]})
            else:
                reader.send_json({"type": "res", "id": request_id, "ok": False,
                                  "error": {"code": "NOT_IMPLEMENTED", "message": method}})


class FakeCdpHandler(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        method, path, headers, extra = read_http(self.request)
        port = self.server.server_address[1]
        if path.startswith("/json/list"):
            body = json.dumps([{
                "type": "page", "title": "Marguerite", "url": "http://127.0.0.1:18790/control/app-control",
                "webSocketDebuggerUrl": f"ws://127.0.0.1:{port}/devtools/page/1",
            }]).encode()
            self.request.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                + f"Content-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body
            )
            return
        if not path.startswith("/devtools/page/"):
            self.request.sendall(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
            return
        reader = ws_upgrade(self.request, headers, extra)
        while True:
            try:
                frame = json.loads(reader.text())
            except Exception:
                return
            request_id = frame.get("id")
            method = frame.get("method")
            if method == "Runtime.enable":
                reader.send_json({"id": request_id, "result": {}})
                continue
            if method == "Page.captureScreenshot":
                png = base64.b64decode(
                    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAFgwJ/lK3Q6wAAAABJRU5ErkJggg=="
                )
                reader.send_json({"id": request_id, "result": {"data": base64.b64encode(png).decode()}})
                continue
            if method == "Input.dispatchMouseEvent":
                reader.send_json({"id": request_id, "result": {}})
                continue
            if method != "Runtime.evaluate":
                reader.send_json({"id": request_id, "result": {}})
                continue
            expression = str((frame.get("params") or {}).get("expression") or "")
            value: Any = True
            if "typeof window.MargueriteAppControl" in expression:
                value = "object"
            elif "const api = window.MargueriteAppControl" in expression and "let elements" in expression:
                current_path = getattr(self.server, "current_path", "/app-control")
                value = {
                    "ok": True, "source": "app-control", "timestamp": "2026-01-01T00:00:00Z",
                    "page": {
                        "url": f"http://127.0.0.1:18790/control{current_path}",
                        "path": current_path, "title": "Marguerite", "heading": "App Control",
                        "readyState": "complete", "alerts": [], "errors": [], "appControl": True,
                    },
                    "routes": ["/chat", "/app-control", "/control-center"],
                    "elements": [
                        {"testid": "ac-refresh", "role": "button", "name": "刷新", "selector": "[data-testid=\"ac-refresh\"]",
                         "disabled": False, "value": None, "checked": None, "rect": {"x": 1, "y": 1, "width": 10, "height": 10}},
                    ],
                    "text": "App Control 刷新 巡检",
                }
            elif "api.routes()" in expression:
                value = ["/chat", "/app-control", "/control-center"]
            elif "api.scan(" in expression:
                value = [
                    {"path": "/chat", "ok": True, "elements": 12, "alerts": [], "errors": [], "ms": 120},
                    {"path": "/control-center", "ok": False, "elements": 0, "alerts": ["boom"], "errors": [], "ms": 90},
                ]
            elif "api.click" in expression:
                value = {"ok": True, "selector": "[data-testid=\"ac-refresh\"]", "name": "刷新"}
            elif "api.fill" in expression:
                value = {"ok": True, "selector": "#input", "name": "输入", "value": "hello"}
            elif "api.read" in expression:
                value = {"ok": True, "selector": "#input", "name": "输入", "value": "hello"}
            elif "api.navigate" in expression:
                import re as _re
                match = _re.search(r'api\.navigate\("([^"]+)"', expression)
                if match:
                    self.server.current_path = match.group(1)
                value = None
            elif "location.assign" in expression:
                value = None
            elif "document.querySelector" in expression:
                value = True
            reader.send_json({"id": request_id, "result": {"result": {"type": "object", "value": value}}})
            continue


class FakeServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def start(handler) -> Tuple[FakeServer, int]:
    server = FakeServer(("127.0.0.1", 0), handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, port


def main() -> int:
    gateway, gateway_port = start(FakeGatewayHandler)
    cdp, cdp_port = start(FakeCdpHandler)
    cdp.current_path = "/app-control"
    os.environ["MARGUERITE_GATEWAY_URL"] = f"http://127.0.0.1:{gateway_port}"
    os.environ["MARGUERITE_GATEWAY_TOKEN"] = ""
    os.environ["MARGUERITE_CDP_URL"] = f"http://127.0.0.1:{cdp_port}"

    from mdc import actions, runner
    from mdc.desktop import Desktop

    desktop = Desktop()
    status = actions.status(desktop, {})
    check("status.gateway", status["gateway"]["connected"], json.dumps(status["gateway"], ensure_ascii=False))
    check("status.cdp", status["ui"]["cdp"]["connected"], json.dumps(status["ui"]["cdp"], ensure_ascii=False))
    check("status.app_control", status["ui"]["layer"] == "app-control", status["ui"]["layer"])
    check("status.methods", status["gateway"]["methods"] >= 10, str(status["gateway"]["methods"]))

    caps = actions.list_capabilities(desktop, {})
    check("capabilities.ok", caps["ok"] is True)
    check("capabilities.methods", caps.get("method_count", 0) >= 10, str(caps.get("method_count")))
    check("capabilities.pages", caps.get("page_count", 0) >= 2, str(caps.get("pages")))
    check("capabilities.elements", caps.get("element_count", 0) >= 1, str(caps.get("element_count")))
    check("capabilities.modes", bool(caps.get("modes", {}).get("ok")), str(caps.get("modes")))

    snap = actions.snapshot(desktop, {})
    check("snapshot.ok", snap["ok"] is True, str(snap.get("error")))
    check("snapshot.testid", any(e.get("testid") == "ac-refresh" for e in snap["state"]["elements"]))

    clicked = actions.act(desktop, {"action": "click", "target": {"testid": "ac-refresh"}})
    check("act.click", clicked["ok"] is True, json.dumps(clicked, ensure_ascii=False)[:400])
    check("act.layer", clicked.get("layer") == "app-control", str(clicked.get("layer")))

    navigated = actions.act(desktop, {"action": "navigate", "path": "/app-control", "wait_ms": 10})
    check("act.navigate", navigated["ok"] is True, json.dumps(navigated, ensure_ascii=False)[:300])

    health = actions.rpc(desktop, {"method": "health"})
    check("rpc.health", health["ok"] is True, str(health))
    blocked = actions.rpc(desktop, {"method": "mode.switch", "params": {"mode": "solo"}})
    check("rpc.write_gate", blocked["ok"] is False and blocked.get("code") == "CONFIRM_REQUIRED", str(blocked))
    allowed = actions.rpc(desktop, {"method": "mode.switch", "params": {"kind": "agent"}, "confirm": True})
    check("rpc.write_confirm", allowed["ok"] is True, str(allowed))
    check("rpc.readonly.mode_spec", actions.is_read_only("mode.spec") is True)
    missing = actions.rpc(desktop, {"method": "unknown.method", "confirm": True})
    check("rpc.error", missing["ok"] is False and missing.get("code") == "NOT_IMPLEMENTED", str(missing))

    wait = actions.wait_for(desktop, {"target": {"testid": "ac-refresh"}, "timeout_ms": 500})
    check("wait.element", wait["ok"] is True, str(wait))

    from mdc.verify import evaluate_expectations
    negative = evaluate_expectations({"noAlerts": True}, {"ok": True, "state": {"alerts": ["boom"]}}, {}, desktop)
    check("verify.noalerts_negative", negative["ok"] is False, json.dumps(negative, ensure_ascii=False))

    shot = actions.screenshot(desktop, {"target": "page", "path": str(ART / "page.png")})
    check("screenshot.page", shot["ok"] is True and Path(shot["path"]).is_file(), str(shot))

    smoke = runner.run(desktop, {"suite": "builtin:smoke", "out": str(ART / "smoke.json")})
    check("tests.smoke", smoke["summary"]["total"] >= 5, json.dumps(smoke["summary"], ensure_ascii=False))
    check("tests.smoke_pass", smoke["summary"]["failed"] == 0,
          json.dumps([c for c in smoke["cases"] if c["status"] != "pass"], ensure_ascii=False)[:800])

    routes = runner.run(desktop, {"suite": "builtin:routes", "paths": ["/chat", "/control-center"],
                                  "out": str(ART / "routes.json")})
    check("tests.routes", routes["summary"]["total"] == 2, json.dumps(routes["summary"], ensure_ascii=False))
    check("tests.routes_failure_recorded", routes["summary"]["failed"] >= 1,
          json.dumps(routes["summary"], ensure_ascii=False))

    custom = runner.run(desktop, {"file": str(HERE / "testcases" / "desktop-control.testcases.json"),
                                  "categories": ["connection"], "max_cases": 2,
                                  "out": str(ART / "custom.json")})
    check("tests.custom_file", custom["summary"]["total"] == 2 and custom["summary"]["failed"] == 0,
          json.dumps(custom["summary"], ensure_ascii=False))

    read_step = runner._exec_step(desktop, {"action": "read", "target": {"testid": "ac-refresh"}}, {})
    check("tests.read_step", read_step.get("ok") is True,
          json.dumps(read_step, ensure_ascii=False)[:400])

    # MCP stdio 端到端
    env = os.environ.copy()
    proc = subprocess.Popen(
        [sys.executable, str(HERE / "server.py")],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        text=True, encoding="utf-8", cwd=str(HERE), env=env,
    )
    requests = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
         "params": {"name": "md_status", "arguments": {}}},
    ]
    stdout, stderr = proc.communicate("\n".join(json.dumps(r, ensure_ascii=False) for r in requests) + "\n", timeout=30)
    lines = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    check("mcp.initialize", any(item.get("id") == 1 and item.get("result", {}).get("serverInfo", {}).get("name") == "marguerite-desktop-control" for item in lines),
          stdout[:300] + stderr[:300])
    tools = next((item for item in lines if item.get("id") == 2), {})
    tool_names = [tool["name"] for tool in tools.get("result", {}).get("tools", [])]
    check("mcp.tools", len(tool_names) == 11, str(tool_names))
    status_call = next((item for item in lines if item.get("id") == 3), {})
    text = (status_call.get("result", {}).get("content") or [{}])[0].get("text", "")
    check("mcp.status", '"gateway"' in text and '"connected": true' in text, text[:400])

    gateway.shutdown()
    cdp.shutdown()
    print(f"\n{len(PASSED)} passed, {len(FAILED)} failed")
    if FAILED:
        print("FAILED: " + ", ".join(FAILED))
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
