# -*- coding: utf-8 -*-
"""断言：把测试步骤的 expect 映射成可核验的检查项。"""

from __future__ import annotations

from typing import Any, Dict, List

from .desktop import Desktop, page_of
from .util import json_path


def evaluate_expectations(expect: Any, result: Dict[str, Any], state: Dict[str, Any],
                          desktop: Desktop, duration_ms: int = 0) -> Dict[str, Any]:
    if not expect:
        return {"ok": True, "checks": []}
    if not isinstance(expect, dict):
        return {"ok": False, "checks": [{"name": "expect", "ok": False, "error": "expect 必须是对象"}]}
    page = page_of(result) or page_of(state)
    checks: List[Dict[str, Any]] = []

    def add(name: str, ok: bool, expected: Any = None, actual: Any = None) -> None:
        checks.append({"name": name, "ok": bool(ok), "expected": expected, "actual": actual})

    for key, expected in expect.items():
        if key == "ok":
            add(key, bool(result.get("ok")) == bool(expected), expected, result.get("ok"))
        elif key == "urlContains":
            actual = str(page.get("url") or "")
            add(key, str(expected) in actual, expected, actual)
        elif key == "urlNotContains":
            actual = str(page.get("url") or "")
            add(key, str(expected) not in actual, expected, actual)
        elif key == "pathContains":
            actual = str(page.get("path") or "")
            add(key, str(expected) in actual, expected, actual)
        elif key == "titleContains":
            actual = str(page.get("title") or "")
            add(key, str(expected).lower() in actual.lower(), expected, actual)
        elif key == "textContains":
            text = str(state.get("text") or "") + "\n" + str(page.get("heading") or "")
            add(key, str(expected) in text, expected, text[:200])
        elif key == "textNotContains":
            text = str(state.get("text") or "")
            add(key, str(expected) not in text, expected, text[:200])
        elif key == "noAlerts":
            alerts = page.get("alerts") or []
            add(key, (len(alerts) == 0) == bool(expected), expected, alerts)
        elif key == "selectorExists":
            exists = desktop.has_element(str(expected))
            add(key, exists, expected, exists)
        elif key == "selectorAbsent":
            exists = desktop.has_element(str(expected))
            add(key, not exists, expected, exists)
        elif key == "minElements":
            count = len(state.get("elements") or [])
            add(key, count >= int(expected), expected, count)
        elif key == "minCount":
            path = str((expected or {}).get("path") or "")
            minimum = int((expected or {}).get("n") or 0)
            value = json_path(result, path)
            if isinstance(value, (int, float)):
                count = value
            else:
                count = len(value) if isinstance(value, (list, dict, str)) else 0
            add(key, count >= minimum, expected, count)
        elif key == "valueEquals":
            actual = result.get("value")
            if actual is None:
                actual = json_path(result, "result.value")
            add(key, actual == expected, expected, actual)
        elif key == "jsonPath":
            path = str((expected or {}).get("path") or "")
            want = (expected or {}).get("equals")
            actual = json_path(result, path)
            add(key, actual == want, {"path": path, "equals": want}, actual)
        elif key == "errorCode":
            add(key, str(result.get("code") or "") == str(expected), expected, result.get("code"))
        elif key == "changed":
            add(key, bool(result.get("changed")) == bool(expected), expected, result.get("changed"))
        elif key == "maxMs":
            add(key, duration_ms <= int(expected), expected, duration_ms)
        else:
            add(key, False, expected, "未知断言")
    return {"ok": all(check["ok"] for check in checks), "checks": checks}
