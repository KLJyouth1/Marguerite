# -*- coding: utf-8 -*-
"""Chrome DevTools Protocol 客户端（连接 WebView2 的 page target）。"""

from __future__ import annotations

import json
import time
from typing import Any, Dict, List, Optional

from .util import assert_loopback, env, http_json, is_loopback
from .ws import WebSocket, WsError

DEFAULT_CDP_PORTS = (9333, 9222, 9229, 8315)


class CdpError(Exception):
    def __init__(self, code: str, message: str, payload: Any = None):
        super().__init__(message)
        self.code = code
        self.message = message
        self.payload = payload


class Cdp:
    def __init__(self, base_url: str = "", timeout: float = 8.0):
        self.base_url = base_url
        self.timeout = timeout
        self.ws: Optional[WebSocket] = None
        self.target: Dict[str, Any] = {}
        self._next_id = 0
        self.last_error: Optional[str] = None

    @staticmethod
    def discover(explicit: Optional[str] = None, port: Optional[int] = None) -> Optional[str]:
        candidates: List[str] = []
        if explicit:
            candidates.append(explicit.rstrip("/"))
        elif env("MARGUERITE_CDP_URL"):
            candidates.append(str(env("MARGUERITE_CDP_URL")).rstrip("/"))
        else:
            ports: List[int] = []
            if port:
                ports.append(port)
            elif env("MARGUERITE_CDP_PORT"):
                try:
                    ports.append(int(str(env("MARGUERITE_CDP_PORT"))))
                except ValueError:
                    pass
            ports.extend(DEFAULT_CDP_PORTS)
            for item in ports:
                candidates.append(f"http://127.0.0.1:{item}")
        for base in candidates:
            if not is_loopback(base):
                continue
            try:
                targets = http_json(base + "/json/list", timeout=0.8)
            except Exception:
                continue
            if isinstance(targets, list):
                return base
        return None

    def connect(self) -> Dict[str, Any]:
        self.close()
        if not self.base_url:
            found = self.discover()
            if not found:
                raise CdpError("CDP_UNAVAILABLE", "未发现 WebView2 远程调试端口")
            self.base_url = found
        targets = http_json(self.base_url + "/json/list", timeout=2.0)
        pages = [
            target
            for target in targets
            if target.get("type") == "page" and target.get("webSocketDebuggerUrl")
        ]
        if not pages:
            raise CdpError("CDP_NO_PAGE", "CDP 没有可用的 page target")
        preferred = [
            target
            for target in pages
            if "/control" in str(target.get("url", ""))
            and not any(skip in str(target.get("url", "")) for skip in ("agent-layer", "agent-dock", "splash"))
            and ("marguerite" in str(target.get("title", "")).lower()
                 or "/control/" in str(target.get("url", "")))
        ]
        self.target = (preferred or pages)[0]
        ws_target = str(self.target["webSocketDebuggerUrl"])
        assert_loopback(ws_target, "CDP WebSocket")
        self.ws = WebSocket(ws_target, timeout=self.timeout)
        try:
            self.call("Runtime.enable", timeout=2.0)
        except CdpError:
            pass
        self._install_error_collector()
        self.last_error = None
        return self.target

    def _install_error_collector(self) -> None:
        expression = """
        (() => {
          if (window.__mdcHooked) return true;
          window.__mdcHooked = true;
          window.__mdcErrors = [];
          const original = console.error;
          console.error = function(...args) {
            try { window.__mdcErrors.push(args.map(a => String(a)).join(' ')); } catch (e) {}
            return original.apply(console, args);
          };
          window.addEventListener('error', e => {
            try { window.__mdcErrors.push('error: ' + (e.message || String(e))); } catch (err) {}
          });
          window.addEventListener('unhandledrejection', e => {
            try { window.__mdcErrors.push('rejection: ' + String(e.reason)); } catch (err) {}
          });
          return true;
        })()
        """
        try:
            self.call("Runtime.evaluate", {"expression": expression, "returnByValue": True}, timeout=2.0)
        except Exception:
            pass

    def call(self, method: str, params: Optional[Dict[str, Any]] = None, timeout: Optional[float] = None) -> Any:
        if self.ws is None:
            self.connect()
        assert self.ws is not None
        self._next_id += 1
        request_id = self._next_id
        self.ws.send_json({"id": request_id, "method": method, "params": params or {}})
        deadline = time.monotonic() + (timeout or self.timeout)
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise CdpError("CDP_TIMEOUT", f"CDP {method} 超时")
            self.ws.sock.settimeout(max(0.1, remaining))
            try:
                raw = self.ws.recv_text()
            except WsError as exc:
                raise CdpError("CDP_CLOSED", str(exc)) from exc
            try:
                frame = json.loads(raw)
            except json.JSONDecodeError:
                continue
            if frame.get("id") != request_id:
                continue
            if "error" in frame:
                error = frame.get("error") or {}
                raise CdpError(
                    str(error.get("code") or "CDP_ERROR"),
                    str(error.get("message") or f"CDP {method} 失败"),
                    error,
                )
            return frame.get("result", {})

    def eval(self, expression: str, await_promise: bool = True, timeout: float = 15.0) -> Any:
        result = self.call(
            "Runtime.evaluate",
            {
                "expression": expression,
                "returnByValue": True,
                "awaitPromise": await_promise,
                "userGesture": True,
                "timeout": int(max(1, timeout) * 1000),
            },
            timeout=timeout,
        )
        if result.get("exceptionDetails"):
            details = result["exceptionDetails"]
            text = ((details.get("exception") or {}).get("description")) or details.get("text") or "页面脚本异常"
            raise CdpError("EVAL_ERROR", str(text), details)
        return (result.get("result") or {}).get("value")

    def screenshot(self, path: str, full_page: bool = False) -> Dict[str, Any]:
        result = self.call(
            "Page.captureScreenshot",
            {"format": "png", "fromSurface": True, "captureBeyondViewport": bool(full_page)},
            timeout=15.0,
        )
        import base64
        from pathlib import Path

        data = base64.b64decode(result.get("data") or "")
        target = Path(path)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        return {"ok": True, "path": str(target), "bytes": len(data)}

    def close(self) -> None:
        if self.ws is not None:
            self.ws.close()
            self.ws = None
