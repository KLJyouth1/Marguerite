# -*- coding: utf-8 -*-
"""对真实 Marguerite 桌面窗口做一轮 UIA 实机检查（只读优先，写入仅限搜索框）。

用法：python live_uia_check.py [--out PATH]
依赖：Windows + 已启动的 marguerite-gui；不需要 CDP。
"""

from __future__ import annotations

import argparse
import json
import os
import time
from pathlib import Path

import server


def call(name: str, args: dict) -> dict:
    return server.call_tool(name, args)


def state_of(payload: dict) -> dict:
    return payload.get("state") or {}


def doc_url(state: dict) -> str:
    for element in state.get("elements") or []:
        if element.get("controlType") == "Document":
            return str(element.get("value") or "")
    return ""


def names(state: dict) -> list[str]:
    return [str(e.get("name") or "") for e in state.get("elements") or [] if e.get("name")]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="")
    args = parser.parse_args()

    steps: list[dict] = []
    started = time.time()

    def record(step_id: str, ok: bool, detail: dict) -> None:
        steps.append({"id": step_id, "ok": bool(ok), "detail": detail})

    snap = call("md_snapshot", {"max_elements": 400})
    base_state = state_of(snap)
    record("snapshot", bool(snap.get("ok")) and bool(base_state.get("elements")),
           {"source": base_state.get("source"), "count": base_state.get("elementCount"),
            "url": doc_url(base_state)})

    click_market = call("md_act", {"action": "click", "target": {"name": "市场"}, "wait_ms": 900})
    market_state = state_of(click_market)
    market_url = doc_url(market_state)
    record("click.market", bool(click_market.get("ok")) and "/market" in market_url,
           {"ok": click_market.get("ok"), "changed": click_market.get("changed"),
            "url": market_url, "count": market_state.get("elementCount")})

    fill = call("md_act", {"action": "fill", "target": {"name": "搜索市场", "control_type": "Edit"},
                           "value": "自动化测试", "wait_ms": 250})
    read = call("md_act", {"action": "read", "target": {"name": "搜索市场", "control_type": "Edit"}})
    read_value = str((read.get("result") or {}).get("value") or "")
    record("input.market-search", bool(fill.get("ok")) and read_value == "自动化测试",
           {"fill": fill.get("result"), "value": read_value})

    clear = call("md_act", {"action": "fill", "target": {"name": "搜索市场", "control_type": "Edit"},
                          "value": "", "wait_ms": 150})
    record("input.market-search.clear", bool(clear.get("ok")), {"result": clear.get("result")})

    collapse = call("md_act", {"action": "click", "target": {"name": "收起侧边栏"}, "wait_ms": 600})
    collapsed_state = state_of(collapse)
    collapsed_names = names(collapsed_state)
    expanded_present = any("展开侧边栏" == name for name in collapsed_names)
    record("toggle.sidebar-collapse", bool(collapse.get("ok")) and expanded_present,
           {"ok": collapse.get("ok"), "changed": collapse.get("changed"),
            "hasExpandButton": expanded_present,
            "hasCollapseButton": any("收起侧边栏" == name for name in collapsed_names)})
    if expanded_present:
        call("md_act", {"action": "click", "target": {"name": "展开侧边栏"}, "wait_ms": 400})

    sessions = call("md_act", {"action": "click", "target": {"name": "任务记录"}, "wait_ms": 900})
    sessions_state = state_of(sessions)
    sessions_url = doc_url(sessions_state)
    record("click.task-records", bool(sessions.get("ok")) and "/sessions" in sessions_url,
           {"ok": sessions.get("ok"), "changed": sessions.get("changed"),
            "url": sessions_url, "count": sessions_state.get("elementCount")})

    passed = sum(1 for step in steps if step["ok"])
    report = {
        "suite": "live-uia",
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "durationMs": int((time.time() - started) * 1000),
        "total": len(steps),
        "passed": passed,
        "failed": len(steps) - passed,
        "steps": steps,
        "layer": "uia",
        "window": base_state.get("window"),
    }
    out = Path(args.out) if args.out else (
        Path(os.environ.get("TEMP", ".")) / "marguerite-desktop-control" / "reports" /
        ("live-uia-" + time.strftime("%Y%m%d-%H%M%S") + ".json"))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False))
    print("REPORT=" + str(out))
    return 0 if passed == len(steps) else 1


if __name__ == "__main__":
    raise SystemExit(main())
