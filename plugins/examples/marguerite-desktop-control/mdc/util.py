# -*- coding: utf-8 -*-
"""基础工具：环境、端点发现、裁剪、路径、HTTP。"""

from __future__ import annotations

import json
import os
import tempfile
import urllib.parse
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


class DesktopError(Exception):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code
        self.message = message


def now_iso() -> str:
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")


def env(name: str, default: Optional[str] = None) -> Optional[str]:
    value = os.environ.get(name)
    if value is None:
        return default
    value = value.strip()
    return value or default


def as_bool(value: Any, default: bool = False) -> bool:
    if value is None:
        return default
    if isinstance(value, bool):
        return value
    return str(value).strip().lower() in {"1", "true", "yes", "on", "y"}


def trim(value: Any, depth: int = 3, max_items: int = 40, max_str: int = 500) -> Any:
    """把任意 RPC 返回裁到可读大小；不改变类型语义。"""
    if depth <= 0:
        if isinstance(value, str):
            return value[:max_str]
        if isinstance(value, (int, float, bool)) or value is None:
            return value
        return "<trimmed>"
    if isinstance(value, str):
        return value if len(value) <= max_str else value[: max_str - 1] + "…"
    if isinstance(value, dict):
        out: Dict[str, Any] = {}
        for index, (key, item) in enumerate(value.items()):
            if index >= max_items:
                out["__truncated__"] = len(value) - max_items
                break
            out[str(key)] = trim(item, depth - 1, max_items, max_str)
        return out
    if isinstance(value, (list, tuple)):
        out = [trim(item, depth - 1, max_items, max_str) for item in value[:max_items]]
        if len(value) > max_items:
            out.append(f"<truncated {len(value) - max_items} items>")
        return out
    return value


def json_path(value: Any, path: str) -> Any:
    current = value
    for part in [p for p in str(path).split(".") if p]:
        if isinstance(current, dict):
            current = current.get(part)
        elif isinstance(current, list) and part.isdigit():
            index = int(part)
            current = current[index] if 0 <= index < len(current) else None
        else:
            return None
    return current


def resolve_out_path(raw: Optional[str], default_name: str) -> Path:
    if raw:
        path = Path(os.path.expandvars(os.path.expanduser(raw)))
        if not path.is_absolute():
            base = env("MARGUERITE_WORKSPACE") or os.getcwd()
            path = Path(base) / path
        return path
    root = Path(tempfile.gettempdir()) / "marguerite-desktop-control" / "reports"
    return root / default_name


def write_json_file(path: Path, payload: Any) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    return path


def http_json(url: str, timeout: float = 2.0) -> Any:
    request = urllib.request.Request(url, headers={"Accept": "application/json"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        body = response.read().decode("utf-8", "replace")
    return json.loads(body)


def is_loopback(url: str) -> bool:
    try:
        parsed = urllib.parse.urlparse(url)
    except ValueError:
        return False
    host = (parsed.hostname or "").lower()
    return host in {"127.0.0.1", "localhost", "::1", "0:0:0:0:0:0:0:1"}


def assert_loopback(url: str, what: str = "URL") -> None:
    if is_loopback(url) or as_bool(env("MARGUERITE_ALLOW_REMOTE")):
        return
    raise DesktopError(
        "NON_LOOPBACK_BLOCKED",
        f"{what} 不是回环地址：{url}。默认只允许 127.0.0.1/localhost；"
        "确需远程请在环境变量 MARGUERITE_ALLOW_REMOTE=1 后重试。",
    )


def candidate_data_dirs() -> List[Path]:
    dirs: List[Path] = []
    for raw in (env("MARGUERITE_DATA_DIR"), env("MARGUERITE_HOME")):
        if raw:
            dirs.append(Path(os.path.expandvars(os.path.expanduser(raw))))
    dirs.append(Path.home() / ".marguerite")
    # 某些 agent/服务进程不会继承 LOCALAPPDATA/APPDATA；Windows 桌面端实际数据目录
    # 仍固定在用户目录下，按 Known Folder 的默认布局补两条兜底。
    home = Path.home()
    dirs.append(home / "AppData" / "Local" / "Marguerite")
    dirs.append(home / "AppData" / "Roaming" / "Marguerite")
    local = env("LOCALAPPDATA")
    roaming = env("APPDATA")
    if local:
        dirs.append(Path(local) / "Marguerite")
    if roaming:
        dirs.append(Path(roaming) / "Marguerite")
    seen: set[str] = set()
    out: List[Path] = []
    for directory in dirs:
        key = str(directory).lower()
        if key not in seen:
            seen.add(key)
            out.append(directory)
    return out


def pid_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        import ctypes

        handle = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
        if handle:
            ctypes.windll.kernel32.CloseHandle(handle)
            return True
        return False
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def discover_endpoint() -> Dict[str, Any]:
    """定位网关地址与 token。token 只用于握手，绝不返回给模型。"""
    url = env("MARGUERITE_GATEWAY_URL")
    token = env("MARGUERITE_GATEWAY_TOKEN")
    token_source = "MARGUERITE_GATEWAY_TOKEN" if token else None
    port = int(env("MARGUERITE_GATEWAY_PORT") or 18790)
    data_dir: Optional[Path] = None
    pointer: Optional[Path] = None

    if not url:
        pointers: List[Tuple[float, Path, Dict[str, Any]]] = []
        for directory in candidate_data_dirs():
            inst = directory / "instances"
            if not inst.is_dir():
                continue
            for path in inst.glob("*.json"):
                try:
                    raw = json.loads(path.read_text(encoding="utf-8"))
                except Exception:
                    continue
                pid = int(raw.get("pid") or 0)
                if pid and not pid_alive(pid):
                    continue
                pointers.append((path.stat().st_mtime, path, raw))
        pointers.sort(key=lambda item: item[0], reverse=True)
        if pointers:
            _, pointer, raw = pointers[0]
            port = int(raw.get("port") or port)
            data_dir = Path(raw.get("dataDir") or pointer.parent.parent)
            if not token:
                token_file = raw.get("tokenPath")
                if token_file:
                    candidate = Path(os.path.expandvars(os.path.expanduser(str(token_file))))
                    if candidate.is_file():
                        token = candidate.read_text(encoding="utf-8").strip()
                        token_source = str(candidate)
        url = f"http://127.0.0.1:{port}"

    if not token:
        for directory in ([data_dir] if data_dir else []) + candidate_data_dirs():
            if not directory:
                continue
            candidate = Path(directory) / "gateway-token"
            if candidate.is_file():
                token = candidate.read_text(encoding="utf-8").strip()
                token_source = str(candidate)
                data_dir = Path(directory)
                break

    parsed = urllib.parse.urlparse(url)
    if parsed.port:
        port = parsed.port
    return {
        "url": url.rstrip("/"),
        "port": port,
        "token": token or "",
        "token_source": token_source or "none",
        "data_dir": str(data_dir) if data_dir else None,
        "pointer": str(pointer) if pointer else None,
    }


def ws_url_for(base_url: str) -> str:
    parsed = urllib.parse.urlparse(base_url)
    scheme = "wss" if parsed.scheme == "https" else "ws"
    path = parsed.path or ""
    target = path if path.endswith("/ws") else path.rstrip("/") + "/ws"
    return urllib.parse.urlunparse((scheme, parsed.netloc, target, "", "", ""))
