# -*- coding: utf-8 -*-
"""桌面控制器：网关 + CDP/AppControl + UIA 三层编排。"""

from __future__ import annotations

import json
import os
import subprocess
import time
import urllib.parse
from pathlib import Path
from typing import Any, Dict, List, Optional

from .cdp import Cdp
from .gateway import Gateway, GatewayError
from .js import PAGE_STATE_JS, NAV_LINKS_JS, action_expression, drag_points_expression, wait_expression
from .uia import Uia
from .util import DesktopError, as_bool, discover_endpoint, env, http_json, now_iso, trim

MAX_TEXT = 4000
MAX_ELEMENTS = 400


def target_selector(target: Any) -> Optional[str]:
    if isinstance(target, str):
        return target
    if isinstance(target, dict):
        if target.get("selector"):
            return str(target["selector"])
        if target.get("testid"):
            return "testid:" + str(target["testid"])
        if target.get("id"):
            return "#" + str(target["id"])
    return None


def target_spec(target: Any) -> Dict[str, Any]:
    if isinstance(target, dict):
        return target
    if isinstance(target, str):
        return {"selector": target}
    return {}


def page_of(result: Dict[str, Any]) -> Dict[str, Any]:
    if isinstance(result.get("page"), dict):
        return result["page"]
    state = result.get("state")
    if isinstance(state, dict):
        page = state.get("page")
        if isinstance(page, dict):
            return page
        # `state_summary()` 把 page 字段平铺在 state 上；不要把它当成“没有页面”，
        # 否则 noAlerts/urlContains 会永远拿到空对象而假通过。
        if any(key in state for key in ("url", "path", "title", "alerts")):
            return state
    return {}


def state_summary(state: Dict[str, Any], max_elements: int = 25) -> Dict[str, Any]:
    page = state.get("page") or {}
    elements = state.get("elements") or []
    return {
        "source": state.get("source"),
        "url": page.get("url"),
        "path": page.get("path"),
        "title": page.get("title"),
        "heading": page.get("heading"),
        "alerts": page.get("alerts") or [],
        "errors": (page.get("errors") or [])[-5:],
        "appControl": page.get("appControl"),
        "elementCount": len(elements),
        "elements": elements[:max_elements],
    }


def diff_state(before: Dict[str, Any], after: Dict[str, Any]) -> Dict[str, Any]:
    before_page = page_of(before)
    after_page = page_of(after)
    before_elements = before.get("elements") or []
    after_elements = after.get("elements") or []
    return {
        "urlChanged": before_page.get("url") != after_page.get("url"),
        "titleChanged": before_page.get("title") != after_page.get("title"),
        "elementCount": [len(before_elements), len(after_elements)],
        "alertsAdded": [item for item in (after_page.get("alerts") or []) if item not in (before_page.get("alerts") or [])],
        "errorsAdded": [item for item in (after_page.get("errors") or []) if item not in (before_page.get("errors") or [])],
    }


class Desktop:
    def __init__(self) -> None:
        self.endpoint = discover_endpoint()
        self.gateway: Optional[Gateway] = None
        self.cdp: Optional[Cdp] = None
        self.uia = Uia()
        self.gateway_error: Optional[str] = None
        self.cdp_error: Optional[str] = None
        self.app_control = False
        self.connected_at: Optional[str] = None

    # ── 连接 ──
    def connect(
        self,
        force: bool = False,
        url: Optional[str] = None,
        token: Optional[str] = None,
        cdp_url: Optional[str] = None,
        cdp_port: Optional[int] = None,
    ) -> None:
        if force:
            self.close()
        if url:
            self.endpoint["url"] = url.rstrip("/")
            parsed = urllib.parse.urlparse(url)
            if parsed.port:
                self.endpoint["port"] = parsed.port
        if token is not None:
            self.endpoint["token"] = token
            self.endpoint["token_source"] = "arg"

        if self.gateway is None:
            gateway = Gateway(self.endpoint["url"], self.endpoint.get("token") or "")
            try:
                gateway.connect()
                self.gateway = gateway
                self.gateway_error = None
            except Exception as exc:
                self.gateway_error = f"{type(exc).__name__}: {exc}"
                gateway.close()
                self.gateway = None

        if self.cdp is None:
            base = Cdp.discover(cdp_url, cdp_port)
            if base:
                cdp = Cdp(base)
                try:
                    cdp.connect()
                    self.cdp = cdp
                    self.cdp_error = None
                    self.app_control = self._probe_app_control()
                except Exception as exc:
                    self.cdp_error = f"{type(exc).__name__}: {exc}"
                    cdp.close()
                    self.cdp = None
            else:
                self.cdp_error = "未发现 CDP 端口（见 README 的 WebView2 远程调试配置）"
        if self.connected_at is None and (self.gateway or self.cdp):
            self.connected_at = now_iso()

    def close(self) -> None:
        if self.gateway:
            self.gateway.close()
        if self.cdp:
            self.cdp.close()
        self.gateway = None
        self.cdp = None
        self.app_control = False
        self.connected_at = None

    def _probe_app_control(self) -> bool:
        if not self.cdp:
            return False
        try:
            value = self.cdp.eval("typeof window.MargueriteAppControl", await_promise=False, timeout=4.0)
            return value in ("object", "function")
        except Exception:
            return False

    # ── 网关 ──
    def ensure_gateway(self) -> Gateway:
        if self.gateway is None:
            self.connect()
        if self.gateway is None:
            raise DesktopError(
                "GATEWAY_UNREACHABLE",
                f"连不上 Marguerite 网关 {self.endpoint['url']}：{self.gateway_error or '未知原因'}。"
                "请确认桌面端已启动；若端口不同，设置 MARGUERITE_GATEWAY_URL。",
            )
        return self.gateway

    def safe_rpc(self, method: str, params: Optional[Dict[str, Any]] = None, timeout: float = 4.0) -> Dict[str, Any]:
        last_error = ""
        for attempt in range(2):
            try:
                payload = self.ensure_gateway().request(method, params or {}, timeout=timeout)
                return {"ok": True, "method": method, "payload": trim(payload, 3, 40, 400)}
            except DesktopError as exc:
                return {"ok": False, "method": method, "code": exc.code, "error": exc.message}
            except GatewayError as exc:
                return {"ok": False, "method": method, "code": exc.code, "error": exc.message,
                        "payload": trim(exc.payload, 2, 20, 300)}
            except Exception as exc:
                last_error = f"{type(exc).__name__}: {exc}"
                retryable = any(marker in last_error for marker in (
                    "10053", "ConnectionAborted", "ConnectionReset", "BrokenPipe", "WinError 10054"))
                if attempt == 0 and retryable:
                    # 网关空闲/重启会关掉旧 WS；丢掉死连接后重连一次，避免后续用例集体假失败。
                    try:
                        if self.gateway:
                            self.gateway.close()
                    except Exception:
                        pass
                    self.gateway = None
                    continue
                return {"ok": False, "method": method, "code": "RPC_ERROR", "error": last_error}
        return {"ok": False, "method": method, "code": "RPC_ERROR", "error": last_error}

    # ── 页面 ──
    def ensure_cdp(self) -> Cdp:
        if self.cdp is None:
            self.connect()
        if self.cdp is None:
            raise DesktopError(
                "CDP_UNAVAILABLE",
                f"没有可用的 CDP 连接：{self.cdp_error or '未知原因'}。"
                "请用 md_launch 启动，或设置 MARGUERITE_CDP_PORT=9333 后重启桌面端。",
            )
        return self.cdp

    def eval(self, expression: str, timeout: float = 15.0, await_promise: bool = True) -> Any:
        return self.ensure_cdp().eval(expression, await_promise=await_promise, timeout=timeout)

    def app_call(self, method: str, *args: Any, timeout: float = 15.0) -> Any:
        joined = ", ".join(json.dumps(arg, ensure_ascii=False) for arg in args)
        expression = (
            "(async () => { const api = window.MargueriteAppControl; "
            "if (!api) return {ok:false, code:'APP_CONTROL_UNAVAILABLE', error:'window.MargueriteAppControl 不存在'}; "
            f"const value = await api.{method}({joined}); "
            "return JSON.parse(JSON.stringify(value === undefined ? null : value)); })()"
        )
        return self.eval(expression, timeout=timeout)

    def app_routes(self) -> List[str]:
        if not self.app_control:
            return []
        try:
            value = self.app_call("routes", timeout=5.0)
            return [str(item) for item in value] if isinstance(value, list) else []
        except Exception:
            return []

    def nav_links(self) -> List[Dict[str, Any]]:
        if not self.cdp:
            return []
        try:
            value = self.eval(NAV_LINKS_JS, timeout=8.0)
            return value if isinstance(value, list) else []
        except Exception:
            return []

    def snapshot(self, max_elements: int = MAX_ELEMENTS) -> Dict[str, Any]:
        if self.cdp:
            try:
                state = self.eval(PAGE_STATE_JS, timeout=15.0)
                if isinstance(state, dict) and state.get("ok"):
                    state["elements"] = list(state.get("elements") or [])[:max_elements]
                    state["text"] = str(state.get("text") or "")[:MAX_TEXT]
                    return state
            except Exception:
                pass
        if self.uia.available:
            tree = self.uia.run("tree", timeout=45.0, max_nodes=2000, max_depth=24)
            if tree.get("ok"):
                return {
                    "ok": True,
                    "source": "uia",
                    "timestamp": now_iso(),
                    "page": {
                        "url": "",
                        "path": "",
                        "title": tree.get("window", {}).get("title", ""),
                        "alerts": [],
                        "errors": [],
                        "appControl": False,
                    },
                    "routes": [],
                    "elements": tree.get("elements", [])[:max_elements],
                    "text": "",
                    "window": tree.get("window"),
                }
            return {"ok": False, "source": "none", "error": tree.get("error"), "code": tree.get("code"),
                    "elements": [], "routes": [], "page": {}}
        return {"ok": False, "source": "none", "error": "CDP 与 UI Automation 都不可用",
                "code": "UI_UNAVAILABLE", "elements": [], "routes": [], "page": {}}

    def has_element(self, selector: str) -> bool:
        if self.cdp:
            try:
                return bool(self.eval(f"!!document.querySelector({json.dumps(selector)})",
                                     timeout=4.0, await_promise=False))
            except Exception:
                return False
        state = self.snapshot(2000)
        return any(element.get("selector") == selector or element.get("testid") == selector
                   for element in state.get("elements", []))

    # ── 操作 ──
    def perform(self, action: str, target: Any = None, value: Any = None, to_target: Any = None,
                options: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        action = str(action or "").strip().lower()
        options = options or {}
        if action == "navigate":
            path = str(options.get("path") or value or "").strip()
            if not path:
                return {"ok": False, "code": "INVALID_ARGUMENT", "error": "navigate 需要 path"}
            return self._navigate(path)

        if self.cdp and self.app_control and action in {"click", "fill", "input", "read"}:
            selector = target_selector(target)
            if selector:
                try:
                    if action == "click":
                        result = self.app_call("click", selector, timeout=10.0)
                    elif action == "read":
                        result = self.app_call("read", selector, timeout=10.0)
                    else:
                        result = self.app_call("fill", selector, "" if value is None else str(value), timeout=10.0)
                    if isinstance(result, dict):
                        result.setdefault("layer", "app-control")
                        return result
                    return {"ok": True, "layer": "app-control", "value": result}
                except Exception as exc:
                    return {"ok": False, "code": "APP_CONTROL_ERROR", "error": f"{type(exc).__name__}: {exc}"}

        if self.cdp:
            return self._raw_perform(action, target, value, to_target, options)

        if self.uia.available:
            return self._uia_perform(action, target, value, to_target, options)

        return {"ok": False, "code": "UI_UNAVAILABLE", "error": "CDP 与 UI Automation 都不可用"}

    def _navigate(self, path: str) -> Dict[str, Any]:
        if self.cdp and self.app_control:
            try:
                self.app_call("navigate", path, timeout=15.0)
                return {"ok": True, "layer": "app-control", "path": path}
            except Exception as exc:
                return {"ok": False, "code": "NAVIGATE_FAILED", "error": f"{type(exc).__name__}: {exc}"}
        if self.cdp:
            try:
                self.eval(f"location.assign({json.dumps(path)})", timeout=5.0, await_promise=False)
                return {"ok": True, "layer": "dom", "path": path}
            except Exception as exc:
                return {"ok": False, "code": "NAVIGATE_FAILED", "error": str(exc)}
        return {"ok": False, "code": "NAVIGATE_UNSUPPORTED",
                "error": "当前只有 UI Automation，无法按前端路由导航；请用 md_launch 启动，或设置 MARGUERITE_CDP_PORT=9333 后重启桌面端。"}

    def _raw_perform(self, action: str, target: Any, value: Any, to_target: Any,
                     options: Dict[str, Any]) -> Dict[str, Any]:
        spec = target if isinstance(target, dict) else {"selector": target} if target else {}
        op = {
            "action": action,
            "value": value,
            "key": options.get("key") or value,
            "modifiers": options.get("modifiers") or [],
        }
        if action == "drag":
            destination = to_target if isinstance(to_target, dict) else {"selector": to_target} if to_target else {}
            return self._drag(spec, destination)
        try:
            result = self.eval(action_expression(spec, op), timeout=options.get("timeout", 15.0))
            if isinstance(result, dict):
                result.setdefault("layer", "dom")
                return result
            return {"ok": True, "layer": "dom", "value": result}
        except Exception as exc:
            return {"ok": False, "code": "DOM_ACTION_FAILED", "error": f"{type(exc).__name__}: {exc}"}

    def _drag(self, source: Dict[str, Any], target: Dict[str, Any]) -> Dict[str, Any]:
        try:
            points = self.eval(drag_points_expression(source, target), timeout=10.0)
        except Exception as exc:
            return {"ok": False, "code": "DRAG_PREPARE_FAILED", "error": str(exc)}
        if not isinstance(points, dict) or not points.get("ok"):
            return points if isinstance(points, dict) else {"ok": False, "error": "找不到拖拽元素"}
        from_point, to_point = points["from"], points["to"]
        try:
            cdp = self.ensure_cdp()
            cdp.call("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": from_point["x"], "y": from_point["y"]})
            cdp.call("Input.dispatchMouseEvent", {"type": "mousePressed", "x": from_point["x"], "y": from_point["y"],
                                                  "button": "left", "clickCount": 1})
            steps = 12
            for index in range(1, steps + 1):
                x = from_point["x"] + (to_point["x"] - from_point["x"]) * index / steps
                y = from_point["y"] + (to_point["y"] - from_point["y"]) * index / steps
                cdp.call("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y, "button": "left"})
                time.sleep(0.02)
            cdp.call("Input.dispatchMouseEvent", {"type": "mouseReleased", "x": to_point["x"], "y": to_point["y"],
                                                  "button": "left", "clickCount": 1})
            return {"ok": True, "layer": "cdp", "from": from_point, "to": to_point}
        except Exception as exc:
            return {"ok": False, "code": "DRAG_FAILED", "error": f"{type(exc).__name__}: {exc}"}

    def _uia_perform(self, action: str, target: Any, value: Any, to_target: Any,
                     options: Dict[str, Any]) -> Dict[str, Any]:
        spec = target if isinstance(target, dict) else {"name": target} if target else {}
        common = {
            "path": spec.get("path") or spec.get("uia_path"),
            "name": spec.get("name") or spec.get("text"),
            "automation_id": spec.get("automation_id") or spec.get("testid"),
            "control_type": spec.get("control_type") or spec.get("role"),
            "window_title": options.get("window_title") or "Marguerite",
        }
        if action in {"click", "invoke"}:
            return self.uia.run("click", timeout=20.0, **common)
        if action in {"fill", "input"}:
            return self.uia.run("fill", timeout=20.0, value="" if value is None else str(value), **common)
        if action == "toggle":
            return self.uia.run("toggle", timeout=20.0, **common)
        if action == "read":
            return self.uia.run("read", timeout=20.0, **common)
        if action == "press":
            return self.uia.run("press", timeout=20.0, keys=str(options.get("key") or value or "ENTER"), **common)
        if action == "drag":
            destination = to_target if isinstance(to_target, dict) else {"name": to_target}
            return self.uia.run("drag", timeout=25.0, source=common, target=destination)
        return {"ok": False, "code": "UIA_ACTION_UNSUPPORTED", "error": f"UIA 不支持动作 {action}"}

    # ── 状态 ──
    def status(self, probe_uia: bool = False) -> Dict[str, Any]:
        gateway_info: Dict[str, Any] = {
            "url": self.endpoint["url"],
            "connected": self.gateway is not None,
            "protocol": self.gateway.hello.get("protocol") if self.gateway else None,
            "methods": len(self.gateway.methods) if self.gateway else 0,
            "token_source": self.endpoint.get("token_source"),
            "error": self.gateway_error,
        }
        cdp_info: Dict[str, Any] = {
            "connected": self.cdp is not None,
            "base_url": self.cdp.base_url if self.cdp else None,
            "target": trim(self.cdp.target, 2, 12, 200) if self.cdp else None,
            "app_control": self.app_control,
            "error": self.cdp_error,
        }
        uia_info: Dict[str, Any] = {"available": self.uia.available}
        if probe_uia and self.uia.available:
            windows = self.uia.run("windows", timeout=15.0)
            uia_info["windows"] = windows.get("windows", [])
            uia_info["ok"] = windows.get("ok", False)
            uia_info["error"] = windows.get("error")
        hints: List[str] = []
        if self.gateway is None:
            hints.append("桌面端可能未启动，或网关端口不是 18790（设置 MARGUERITE_GATEWAY_URL）。")
        if self.cdp is None:
            hints.append("启用 WebView2 远程调试：用 md_launch 启动，或设置 MARGUERITE_CDP_PORT=9333 后重启桌面端。")
        elif not self.app_control:
            hints.append("CDP 已连上，但页面没有 window.MargueriteAppControl；确认加载的是 /control/ 控制台而不是 splash。")
        return {
            "ok": self.gateway is not None,
            "server": {"name": "marguerite-desktop-control", "version": "0.1.0"},
            "endpoint": {key: value for key, value in self.endpoint.items() if key != "token"},
            "gateway": gateway_info,
            "ui": {
                "cdp": cdp_info,
                "uia": uia_info,
                "layer": "app-control" if self.app_control else ("dom" if self.cdp else ("uia" if self.uia.available else "none")),
            },
            "connected_at": self.connected_at,
            "hints": hints,
        }

    def launch(self, exe: Optional[str] = None, port: int = 18790, cdp_port: int = 9333,
               wait_ms: int = 90000) -> Dict[str, Any]:
        """以调试端口启动桌面端（可选工具，需 confirm）。"""
        candidates: List[Path] = []
        if exe:
            candidates.append(Path(os.path.expandvars(os.path.expanduser(exe))))
        if env("MARGUERITE_GUI_EXE"):
            candidates.append(Path(str(env("MARGUERITE_GUI_EXE"))))
        # desktop.py 位于 plugins/examples/marguerite-desktop-control/mdc/；
        # 仓库根在 parents[4]（mdc → 插件 → examples → plugins → 仓库根）。
        # 旧实现只上溯到 plugins/examples，导致开发期永远找不到 gui/src-tauri 构建产物。
        here = Path(__file__).resolve()
        repo_root = here.parents[4] if len(here.parents) > 4 else here.parent
        for relative in (
            "gui/src-tauri/target/debug/marguerite-gui.exe",
            "gui/src-tauri/target/release/marguerite-gui.exe",
            "target/debug/marguerite-gui.exe",
            "target/release/marguerite-gui.exe",
        ):
            candidates.append(repo_root / relative)
        local = env("LOCALAPPDATA")
        if local:
            candidates.append(Path(local) / "Programs" / "Marguerite" / "Marguerite.exe")
        candidates.append(Path("C:/Program Files/Marguerite/Marguerite.exe"))
        found = next((path for path in candidates if path.is_file()), None)
        if not found:
            return {
                "ok": False,
                "code": "EXE_NOT_FOUND",
                "error": "没有找到 marguerite-gui 可执行文件；请用 exe 参数或 MARGUERITE_GUI_EXE 指定。",
                "searched": [str(path) for path in candidates[:10]],
            }
        environment = os.environ.copy()
        # 新构建的壳读取该变量，给所有窗口统一加远程调试参数；
        # 同时保留 WEBVIEW2_* 兼容旧构建（WRY 新版本会覆盖它，但不影响）。
        environment["MARGUERITE_CDP_PORT"] = str(cdp_port)
        existing = environment.get("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "")
        flag = f"--remote-debugging-port={cdp_port}"
        if flag not in existing:
            environment["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = (existing + " " + flag).strip()
        flags = 0
        if os.name == "nt":
            flags = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP
        # 开发构建必须从仓库根启动：壳会按 cwd 找 resources/scripts，
        # 在 target/debug 下启动会停在 splash（网关 18790 永远不监听）。
        cwd = found.parent
        if cwd.name in {"debug", "release"} and cwd.parent.name == "target":
            cwd = cwd.parent.parent
        log_dir = Path(os.environ.get("TEMP", ".")) / "marguerite-desktop-control" / "logs"
        log_dir.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        out_path = log_dir / f"launch-{stamp}.out.log"
        err_path = log_dir / f"launch-{stamp}.err.log"
        with open(out_path, "ab") as out, open(err_path, "ab") as err:
            proc = subprocess.Popen([str(found)], env=environment, cwd=str(cwd),
                                    stdout=out, stderr=err, creationflags=flags)
        deadline = time.monotonic() + max(1000, wait_ms) / 1000.0
        health: Dict[str, Any] = {}
        while time.monotonic() < deadline:
            try:
                health = http_json(f"http://127.0.0.1:{port}/api/health", timeout=1.0)
                break
            except Exception:
                time.sleep(0.4)
        self.close()
        self.endpoint["url"] = f"http://127.0.0.1:{port}"
        self.endpoint["port"] = port
        # 网关刚健康时主窗口通常还在 splash/首屏，页面层尚未就绪。
        # 留一段独立预算反复探测，避免 md_launch 返回 dom 但调用方马上用 app-control 失败。
        page_deadline = min(deadline, time.monotonic() + 20.0)
        while True:
            self.connect(force=True, cdp_port=cdp_port)
            if self.app_control or time.monotonic() >= page_deadline:
                break
            self.close()
            time.sleep(0.5)
        return {
            "ok": bool(health),
            "pid": proc.pid,
            "exe": str(found),
            "cdp_port": cdp_port,
            "app_control": self.app_control,
            "layer": "app-control" if self.app_control else ("dom" if self.cdp else "none"),
            "health": trim(health, 3, 20, 300) if health else None,
            "logs": {"stdout": str(out_path), "stderr": str(err_path)},
            "status": self.status(probe_uia=False),
        }
