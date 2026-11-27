# -*- coding: utf-8 -*-
"""Marguerite 网关 WS JSON-RPC 客户端。"""

from __future__ import annotations

import json
import time
from typing import Any, Dict, List, Optional

from .util import assert_loopback, ws_url_for
from .ws import WebSocket, WsError


class GatewayError(Exception):
    def __init__(self, code: str, message: str, payload: Any = None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.payload = payload


class Gateway:
    def __init__(self, url: str, token: str = "", timeout: float = 8.0):
        assert_loopback(url, "网关地址")
        self.url = url
        self.token = token
        self.timeout = timeout
        self.ws: Optional[WebSocket] = None
        self.hello: Dict[str, Any] = {}
        self.methods: List[str] = []
        self.events: List[Dict[str, Any]] = []
        self._next_id = 0
        self.last_error: Optional[str] = None

    def _id(self) -> str:
        self._next_id += 1
        return f"mdc-{self._next_id}"

    def _recv_json(self, deadline: float) -> Dict[str, Any]:
        assert self.ws is not None
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise GatewayError("TIMEOUT", "等待网关响应超时")
            self.ws.sock.settimeout(max(0.1, remaining))
            try:
                raw = self.ws.recv_text()
            except WsError as exc:
                raise GatewayError("WS_CLOSED", str(exc)) from exc
            try:
                return json.loads(raw)
            except json.JSONDecodeError:
                continue

    def connect(self) -> Dict[str, Any]:
        self.close()
        ws = WebSocket(ws_url_for(self.url), timeout=self.timeout)
        self.ws = ws
        deadline = time.monotonic() + self.timeout
        while True:
            frame = self._recv_json(deadline)
            if frame.get("type") == "event" and frame.get("event") == "connect.challenge":
                break
            if frame.get("type") == "ping":
                ws.send_json({"type": "pong"})

        params: Dict[str, Any] = {
            "minProtocol": 3,
            "maxProtocol": 3,
            "client": {"name": "marguerite-desktop-control", "version": "0.1.0"},
        }
        if self.token:
            params["auth"] = {"token": self.token}
        request_id = self._id()
        ws.send_json({"type": "req", "id": request_id, "method": "connect", "params": params})
        deadline = time.monotonic() + self.timeout
        while True:
            frame = self._recv_json(deadline)
            if frame.get("type") == "res" and frame.get("id") == request_id:
                if not frame.get("ok"):
                    error = frame.get("error") or {}
                    raise GatewayError(
                        str(error.get("code") or "CONNECT_REJECTED"),
                        str(error.get("message") or "网关拒绝握手"),
                        frame,
                    )
                if "protocol" not in frame:
                    raise GatewayError("BAD_HELLO", "网关 Hello 帧缺少 protocol", frame)
                self.hello = frame
                self.methods = list((frame.get("features") or {}).get("methods") or [])
                self.last_error = None
                return frame
            if frame.get("type") == "ping":
                ws.send_json({"type": "pong"})

    def request(self, method: str, params: Optional[Dict[str, Any]] = None, timeout: Optional[float] = None) -> Any:
        if self.ws is None:
            self.connect()
        assert self.ws is not None
        request_id = self._id()
        self.ws.send_json({"type": "req", "id": request_id, "method": method, "params": params or {}})
        deadline = time.monotonic() + (timeout or self.timeout)
        while True:
            frame = self._recv_json(deadline)
            frame_type = frame.get("type")
            if frame_type == "ping":
                self.ws.send_json({"type": "pong"})
                continue
            if frame_type == "event":
                self.events.append({"event": frame.get("event"), "payload": frame.get("payload")})
                del self.events[:-50]
                continue
            if frame_type == "res" and frame.get("id") == request_id:
                if not frame.get("ok"):
                    error = frame.get("error") or {}
                    raise GatewayError(
                        str(error.get("code") or "RPC_ERROR"),
                        str(error.get("message") or f"{method} 失败"),
                        frame.get("payload"),
                    )
                return frame.get("payload", frame)

    def close(self) -> None:
        if self.ws is not None:
            self.ws.close()
            self.ws = None
