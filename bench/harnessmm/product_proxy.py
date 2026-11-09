#!/usr/bin/env python3
"""Bench-local EDG decision proxy for a real Marguerite provider path."""
from __future__ import annotations

import hashlib
import http.server
import json
import threading
from dataclasses import dataclass
from typing import Any

from harnessmm import sha256_text


@dataclass
class ProxyDecision:
    reused: bool
    reason: str
    response: dict[str, Any] | None
    audit: dict[str, Any]


class EdgProxyState:
    """Episode-local, single-node GDR. It never emits a tool result."""

    def __init__(self, enabled: bool):
        self.enabled = enabled
        self.used_nodes: set[str] = set()

    def decide(self, request: dict[str, Any]) -> ProxyDecision:
        if not self.enabled:
            return self._native("DISABLED")
        messages = request.get("messages") or []
        if not messages or messages[-1].get("role") != "tool":
            return self._native("NEW_EVIDENCE" if len(messages) > 1 else "NO_CANDIDATE")
        if len(messages) < 2 or messages[-2].get("role") != "assistant":
            return self._native("NEW_EVIDENCE")
        calls = messages[-2].get("tool_calls") or []
        if len(calls) != 1:
            return self._native("NO_CANDIDATE")
        call = calls[0]
        function = call.get("function") or {}
        if function.get("name") != "write_file":
            return self._native("NO_CANDIDATE")
        if messages[-1].get("tool_call_id") != call.get("id"):
            return self._native("CAUSAL_DEPENDENCY_MISSING")
        result_text = str(messages[-1].get("content") or "").lower()
        if "error" in result_text or "failed" in result_text:
            return self._native("WRITE_FAILED")
        try:
            args = json.loads(function.get("arguments") or "{}")
        except json.JSONDecodeError:
            return self._native("INVALID_GRAPH")
        if args.get("path") != "solution.py" or not isinstance(args.get("content"), str):
            return self._native("NO_CANDIDATE")
        code = args["content"]
        marker = "# EDG_CONTINUATION: "
        lines = [line for line in code.splitlines() if line.startswith(marker)]
        if len(lines) != 1:
            return self._native("INVALID_GRAPH")
        try:
            graph = json.loads(lines[0][len(marker):])
        except json.JSONDecodeError:
            return self._native("INVALID_GRAPH")
        actions = graph.get("actions") if graph.get("version") == 1 else None
        if not isinstance(actions, list) or len(actions) != 1:
            return self._native("TOOL_NOT_REUSABLE")
        action = actions[0]
        action_args = action.get("args") or {}
        if (
            action.get("name") != "shell_exec"
            or set(action_args) != {"command", "timeout_sec"}
            or action_args.get("command") != "python evaluate.py"
        ):
            return self._native("TOOL_NOT_REUSABLE")
        try:
            timeout = int(action_args["timeout_sec"])
        except (TypeError, ValueError):
            return self._native("PARAMS_CHANGED")
        if timeout < 1 or timeout > 60 or str(action_args["timeout_sec"]) != str(timeout):
            return self._native("PARAMS_CHANGED")

        task_text = next((str(message.get("content") or "") for message in messages if message.get("role") == "user"), "")
        task_hash = sha256_text(task_text)
        solution_hash = sha256_text(code)
        node_id = hashlib.sha256(json.dumps({
            "task": task_hash,
            "solution": solution_hash,
            "action": action,
        }, sort_keys=True).encode("utf-8")).hexdigest()
        if node_id in self.used_nodes:
            return self._native("ALREADY_USED", node_id=node_id)
        self.used_nodes.add(node_id)
        response = {
            "id": f"edg-{node_id[:16]}",
            "object": "chat.completion",
            "created": 0,
            "model": request.get("model", "unknown"),
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "id": f"edg-call-{node_id[:16]}",
                        "type": "function",
                        "function": {"name": "shell_exec", "arguments": json.dumps(action_args, separators=(",", ":"))},
                    }],
                },
                "finish_reason": "tool_calls",
            }],
            "usage": {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0},
            "x_edg_reused": True,
        }
        audit = {
            "node_id": node_id,
            "task_hash": task_hash,
            "solution_hash": solution_hash,
            "action": action,
            "upstream_calls": 0,
            "tool_result_fabricated": False,
        }
        return ProxyDecision(True, "HIT", response, audit)

    def _native(self, reason: str, node_id: str | None = None) -> ProxyDecision:
        return ProxyDecision(False, reason, None, {"reason": reason, "node_id": node_id, "upstream_calls": 1})


@dataclass
class HttpResponse:
    status: int
    body: bytes
    content_type: str


class ProxyApplication:
    def __init__(self, state: EdgProxyState):
        self.state = state
        self.audit: list[dict[str, Any]] = []

    def handle_chat(self, request: dict[str, Any], upstream: Any) -> HttpResponse:
        decision = self.state.decide(request)
        if decision.reused:
            self.audit.append(decision.audit)
            return HttpResponse(
                200,
                json.dumps(decision.response, ensure_ascii=False).encode("utf-8"),
                "application/json",
            )
        response = upstream(request)
        self.audit.append({**decision.audit, "upstream_calls": 1})
        return response


class ProxyServer:
    def __init__(self, host: str, port: int, state: EdgProxyState, upstream: Any):
        self.application = ProxyApplication(state)
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                if self.path != "/v1/chat/completions":
                    self.send_error(404)
                    return
                length = int(self.headers.get("Content-Length", "0"))
                if length < 1 or length > 64 * 1024 * 1024:
                    self.send_error(413)
                    return
                try:
                    payload = json.loads(self.rfile.read(length).decode("utf-8"))
                    response = owner.application.handle_chat(payload, upstream)
                except (ValueError, UnicodeDecodeError, json.JSONDecodeError):
                    self.send_error(400)
                    return
                self.send_response(response.status)
                self.send_header("Content-Type", response.content_type)
                self.send_header("Content-Length", str(len(response.body)))
                self.end_headers()
                self.wfile.write(response.body)

            def log_message(self, format: str, *args: Any) -> None:
                return

        self.server = http.server.ThreadingHTTPServer((host, port), Handler)
        self.server.daemon_threads = True
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        host, port = self.server.server_address
        self.url = f"http://{host}:{port}"

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)
