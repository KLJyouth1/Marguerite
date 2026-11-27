# -*- coding: utf-8 -*-
"""Windows UI Automation 兜底：调用同目录 uia.ps1。"""

from __future__ import annotations

import base64
import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any, Dict, Optional

HERE = Path(__file__).resolve().parent
DEFAULT_SCRIPT = HERE.parent / "uia.ps1"


class Uia:
    def __init__(self, script: Path = DEFAULT_SCRIPT):
        self.script = script
        self.last_error: Optional[str] = None

    @property
    def available(self) -> bool:
        return os.name == "nt" and self.script.is_file() and bool(shutil.which("powershell") or shutil.which("pwsh"))

    def run(self, action: str, timeout: float = 20.0, **kwargs: Any) -> Dict[str, Any]:
        if not self.available:
            return {"ok": False, "code": "UIA_UNAVAILABLE", "error": "仅 Windows 且存在 powershell 时可用"}
        powershell = shutil.which("powershell") or shutil.which("pwsh")
        payload = json.dumps(kwargs, ensure_ascii=False)
        encoded = base64.b64encode(payload.encode("utf-8")).decode("ascii")
        command = [
            str(powershell),
            "-NoProfile",
            "-Sta",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            str(self.script),
            "-Action",
            action,
            "-ArgsB64",
            encoded,
        ]
        try:
            proc = subprocess.run(
                command,
                capture_output=True,
                timeout=timeout,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )
        except subprocess.TimeoutExpired:
            return {"ok": False, "code": "UIA_TIMEOUT", "error": f"UI Automation {action} 超时"}
        stdout = proc.stdout.decode("utf-8-sig", "replace").strip()
        stderr = proc.stderr.decode("utf-8-sig", "replace").strip()
        if not stdout:
            return {
                "ok": False,
                "code": "UIA_NO_OUTPUT",
                "error": (stderr or f"powershell 退出码 {proc.returncode}")[:1000],
            }
        try:
            return json.loads(stdout)
        except json.JSONDecodeError:
            start = stdout.find("{")
            end = stdout.rfind("}")
            if start >= 0 and end > start:
                try:
                    return json.loads(stdout[start : end + 1])
                except json.JSONDecodeError:
                    pass
            return {"ok": False, "code": "UIA_BAD_JSON", "error": stdout[:1000], "stderr": stderr[:500]}
