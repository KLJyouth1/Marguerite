# -*- coding: utf-8 -*-
"""测试执行器：按功能/页面/界面/按钮/能力/模式/编排逐项跑，输出通过/失败/原因/现场。"""

from __future__ import annotations

import json
import os
import time
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

from . import actions
from .desktop import Desktop, state_summary
from .util import as_bool, now_iso, resolve_out_path, trim, write_json_file
from .verify import evaluate_expectations

BUILTIN_SUITES = ("builtin:smoke", "builtin:routes", "builtin:capabilities", "builtin:orchestration", "builtin:all")

DEFAULT_ROUTES = [
    "/chat", "/task", "/sessions", "/skills", "/plugins", "/market", "/tools",
    "/app-control", "/control-center", "/engine", "/mcp", "/harness", "/memory",
    "/rules", "/artifacts", "/review", "/usage", "/logs", "/settings", "/ops",
]

ACTION_ALIASES = {"click", "input", "fill", "toggle", "select", "press", "hover", "drag", "scroll",
                  "navigate", "read"}


def _case(case_id: str, category: str, title: str, steps: List[Dict[str, Any]], **extra: Any) -> Dict[str, Any]:
    body = {"id": case_id, "category": category, "title": title, "steps": steps}
    body.update(extra)
    return body


def builtin_smoke() -> List[Dict[str, Any]]:
    return [
        _case("gateway.health", "capability", "网关健康检查", [
            {"action": "rpc", "method": "health", "expect": {"ok": True}},
        ]),
        _case("gateway.methods", "capability", "网关方法清单可用", [
            {"action": "status", "expect": {"ok": True, "minCount": {"path": "gateway.methods", "n": 10}}},
        ]),
        _case("ui.app-control", "ui", "应用自控 API 已安装", [
            {"action": "eval", "expression": "typeof window.MargueriteAppControl",
             "expect": {"jsonPath": {"path": "value", "equals": "object"}}},
        ]),
        _case("page.chat", "page", "聊天页可导航并渲染", [
            {"action": "navigate", "path": "/chat", "expect": {"urlContains": "/chat"}},
            {"action": "snapshot", "expect": {"minElements": 1, "noAlerts": True}},
        ]),
        _case("page.app-control", "page", "应用自控页可渲染", [
            {"action": "navigate", "path": "/app-control", "expect": {"urlContains": "/app-control"}},
            {"action": "snapshot", "expect": {"selectorExists": '[data-testid="ac-refresh"]', "minElements": 1}},
        ]),
        _case("mode.get", "mode", "运行时模式可读取", [
            {"action": "rpc", "method": "mode.get", "expect": {"ok": True}},
        ]),
    ]


def builtin_capabilities() -> List[Dict[str, Any]]:
    return [
        _case("capability.methods", "capability", "能力方法总数", [
            {"action": "status", "expect": {"ok": True, "minCount": {"path": "gateway.methods", "n": 10}}},
        ]),
        _case("capability.routes", "capability", "可巡检路由清单", [
            {"action": "eval", "expression": "window.MargueriteAppControl.routes()",
             "expect": {"minCount": {"path": "value", "n": 10}}},
        ]),
        _case("capability.inventory", "ui", "当前页可交互元素枚举", [
            {"action": "snapshot", "expect": {"minElements": 1}},
        ]),
        _case("capability.tools", "capability", "工具目录可读", [
            {"action": "rpc", "method": "tools.catalog", "expect": {"ok": True}},
        ]),
        _case("capability.skills", "capability", "技能清单可读", [
            {"action": "rpc", "method": "skills.list", "expect": {"ok": True}},
        ]),
    ]


def builtin_orchestration() -> List[Dict[str, Any]]:
    return [
        _case("orchestration.plans", "orchestration", "计划能力清单", [
            {"action": "rpc", "method": "plans.capabilities", "expect": {"ok": True}},
        ]),
        _case("orchestration.lines", "orchestration", "对话产线目录", [
            {"action": "rpc", "method": "line.catalog", "expect": {"ok": True}},
        ]),
        _case("orchestration.tactics", "orchestration", "战术推演目录", [
            {"action": "rpc", "method": "tactics.catalog", "expect": {"ok": True}},
        ]),
        _case("orchestration.compositions", "orchestration", "团队编制清单", [
            {"action": "rpc", "method": "team.compositions.list", "expect": {"ok": True}},
        ]),
        _case("orchestration.mode", "mode", "当前模式与 3×3 视图", [
            {"action": "rpc", "method": "mode.get", "expect": {"ok": True}},
        ]),
    ]


def _load_cases(suite: str, args: Dict[str, Any]) -> Tuple[str, List[Dict[str, Any]]]:
    raw_file = args.get("file") or (suite if suite and not suite.startswith("builtin:") else None)
    if not raw_file:
        if suite == "builtin:capabilities":
            return suite, builtin_capabilities()
        if suite == "builtin:orchestration":
            return suite, builtin_orchestration()
        return "builtin:smoke", builtin_smoke()
    path = Path(os.path.expandvars(os.path.expanduser(str(raw_file))))
    if not path.is_absolute():
        base = os.environ.get("MARGUERITE_WORKSPACE") or os.getcwd()
        path = Path(base) / path
        if not path.is_file():
            path = Path(__file__).resolve().parent.parent / str(raw_file)
    if not path.is_file():
        raise FileNotFoundError(f"测试用例文件不存在：{path}")
    payload = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(payload, dict):
        name = str(payload.get("suite") or path.stem)
        cases = payload.get("cases") or []
    elif isinstance(payload, list):
        name = path.stem
        cases = payload
    else:
        raise ValueError("测试用例文件必须是对象（含 cases）或数组")
    if not isinstance(cases, list):
        raise ValueError("cases 必须是数组")
    normalized = []
    for index, item in enumerate(cases):
        if not isinstance(item, dict):
            raise ValueError(f"cases[{index}] 必须是对象")
        normalized.append({
            "id": str(item.get("id") or f"case-{index + 1}"),
            "category": str(item.get("category") or "uncategorized"),
            "title": str(item.get("title") or item.get("id") or f"case-{index + 1}"),
            "steps": item.get("steps") or [],
            **{key: value for key, value in item.items() if key not in {"id", "category", "title", "steps"}},
        })
    return name, normalized


def _exec_step(desktop: Desktop, step: Dict[str, Any], defaults: Dict[str, Any]) -> Dict[str, Any]:
    action = str(step.get("action") or "").strip().lower()
    if not action:
        return {"ok": False, "code": "INVALID_STEP", "error": "step 缺少 action"}
    if action == "rpc":
        return actions.rpc(desktop, {
            "method": step.get("method"),
            "params": step.get("params") or {},
            "confirm": as_bool(step.get("confirm"), False),
            "timeout_ms": step.get("timeout_ms") or defaults.get("timeout_ms"),
        })
    if action == "status":
        return actions.status(desktop, {"probe_uia": step.get("probe_uia", False)})
    if action == "eval":
        return actions.evaluate(desktop, {
            "expression": step.get("expression"),
            "await_promise": step.get("await_promise", True),
            "timeout_ms": step.get("timeout_ms") or 30000,
        })
    if action == "navigate":
        path = str(step.get("path") or "")
        result = desktop.perform("navigate", options={"path": path})
        settle = int(step.get("settle_ms") or 700)
        time.sleep(settle / 1000.0)
        state = desktop.snapshot(int(step.get("max_elements") or 160))
        return {"ok": bool(result.get("ok")) and bool(state.get("ok")), "navigate": result,
                "state": state, "page": state.get("page"), "elements": state.get("elements") or [],
                "routes": state.get("routes") or [], "text": state.get("text") or ""}
    if action == "snapshot":
        result = actions.snapshot(desktop, {"max_elements": step.get("max_elements") or 160})
        state = desktop.snapshot(int(step.get("max_elements") or 160))
        return {**result, "state": state, "page": state.get("page"), "elements": state.get("elements") or [],
                "text": state.get("text") or "", "routes": state.get("routes") or []}
    if action in ACTION_ALIASES:
        payload = dict(step)
        payload.setdefault("wait_ms", 350)
        return actions.act(desktop, payload)
    if action == "wait":
        return actions.wait_for(desktop, step)
    if action == "screenshot":
        return actions.screenshot(desktop, step)
    if action == "scan":
        paths = step.get("paths") or []
        expression = (
            "(async () => { const api = window.MargueriteAppControl; "
            "if (!api) return {ok:false, code:'APP_CONTROL_UNAVAILABLE', error:'AppControl 不存在'}; "
            f"const value = await api.scan({json.dumps(paths, ensure_ascii=False)}); "
            "return JSON.parse(JSON.stringify(value)); })()"
        )
        try:
            entries = desktop.eval(expression, timeout=min(120.0, 10.0 + len(paths) * 1.2))
            return {"ok": isinstance(entries, list), "entries": entries}
        except Exception as exc:
            return {"ok": False, "code": "SCAN_FAILED", "error": str(exc)}
    if action in {"assert", "noop"}:
        return {"ok": True}
    return {"ok": False, "code": "UNKNOWN_ACTION", "error": f"不支持的 step action：{action}"}


def _step_state(desktop: Desktop, result: Dict[str, Any]) -> Dict[str, Any]:
    if isinstance(result.get("state"), dict):
        return result["state"]
    if isinstance(result.get("elements"), list):
        return {
            "elements": result.get("elements") or [],
            "page": result.get("page") or {},
            "text": result.get("text") or "",
            "routes": result.get("routes") or [],
            "source": "step",
        }
    return desktop.snapshot(60)


def _run_case(desktop: Desktop, case: Dict[str, Any], defaults: Dict[str, Any],
              screenshots: bool = True) -> Dict[str, Any]:
    started = time.monotonic()
    steps_out: List[Dict[str, Any]] = []
    status = "pass"
    reason: Optional[str] = None
    state: Dict[str, Any] = {}
    for index, step in enumerate(case.get("steps") or []):
        step_started = time.monotonic()
        step_out: Dict[str, Any] = {"index": index + 1, "action": step.get("action")}
        try:
            result = _exec_step(desktop, step, defaults)
        except Exception as exc:
            result = {"ok": False, "code": "STEP_EXCEPTION", "error": f"{type(exc).__name__}: {exc}"}
        step_duration = int((time.monotonic() - step_started) * 1000)
        state = _step_state(desktop, result)
        verification = evaluate_expectations(step.get("expect"), result, state, desktop, step_duration)
        step_ok = bool(result.get("ok")) and verification.get("ok", True)
        step_out.update({
            "ok": step_ok,
            "duration_ms": step_duration,
            "expect": step.get("expect"),
            "checks": verification.get("checks") or [],
            "result": trim(result, 2, 25, 300),
            "state": state_summary(state, 12),
        })
        unavailable = str(result.get("code") or "") in {"METHOD_NOT_IMPLEMENTED", "NOT_IMPLEMENTED", "GATEWAY_UNREACHABLE"}
        if not step_ok and as_bool(step.get("skip_if_unavailable"), False) and unavailable:
            step_out["skipped"] = True
            step_out["reason"] = result.get("error") or result.get("code")
            steps_out.append(step_out)
            status = "skipped"
            reason = step_out["reason"]
            break
        steps_out.append(step_out)
        if not step_ok:
            status = "fail"
            failed = [check for check in step_out["checks"] if not check["ok"]]
            reason = (failed[0].get("name") + " 不满足") if failed else (result.get("error") or "步骤失败")
            break
    duration_ms = int((time.monotonic() - started) * 1000)
    record: Dict[str, Any] = {
        "id": case.get("id"),
        "category": case.get("category"),
        "title": case.get("title"),
        "status": status,
        "duration_ms": duration_ms,
        "reason": reason,
        "steps": steps_out,
        "state": state_summary(state, 10),
    }
    if status == "fail" and screenshots and desktop.cdp:
        try:
            stamp = time.strftime("%Y%m%d-%H%M%S")
            path = resolve_out_path(None, f"fail-{case.get('id', 'case')}-{stamp}.png")
            shot = desktop.cdp.screenshot(str(path))
            record["screenshot"] = shot.get("path")
        except Exception:
            pass
    return record


def _run_route_sweep(desktop: Desktop, paths: List[str], max_cases: int, screenshots: bool) -> List[Dict[str, Any]]:
    paths = [path for path in paths if path][:max_cases]
    if not paths:
        return []
    if desktop.cdp and desktop.app_control:
        expression = (
            "(async () => { const api = window.MargueriteAppControl; "
            f"const value = await api.scan({json.dumps(paths, ensure_ascii=False)}); "
            "return JSON.parse(JSON.stringify(value)); })()"
        )
        try:
            entries = desktop.eval(expression, timeout=min(180.0, 15.0 + len(paths) * 1.5))
        except Exception as exc:
            return [{
                "id": "route-sweep", "category": "page", "title": "逐路由巡检",
                "status": "fail", "duration_ms": 0, "reason": f"scan 调用失败：{exc}",
                "steps": [], "state": {},
            }]
        cases: List[Dict[str, Any]] = []
        for entry in entries if isinstance(entries, list) else []:
            ok = bool(entry.get("ok"))
            reason = None
            if not ok:
                if entry.get("alerts"):
                    reason = "alert: " + str(entry["alerts"][0])
                elif entry.get("errors"):
                    reason = "error: " + str(entry["errors"][0])
                elif int(entry.get("elements") or 0) <= 0:
                    reason = "页面没有可交互元素（可能白屏）"
                else:
                    reason = "巡检判失败"
            record = {
                "id": f"route:{entry.get('path')}",
                "category": "page",
                "title": f"路由 {entry.get('path')}",
                "status": "pass" if ok else "fail",
                "duration_ms": int(entry.get("ms") or 0),
                "reason": reason,
                "steps": [{"index": 1, "action": "scan", "ok": ok, "result": trim(entry, 3, 10, 300)}],
                "state": {"path": entry.get("path"), "elementCount": entry.get("elements")},
            }
            cases.append(record)
        return cases
    # 没有 AppControl：逐路由导航 + 快照
    cases = []
    for path in paths:
        started = time.monotonic()
        result = _exec_step(desktop, {"action": "navigate", "path": path, "settle_ms": 700}, {})
        state = result.get("state") or _step_state(desktop, result)
        page = state.get("page") or {}
        alerts = page.get("alerts") or []
        errors = page.get("errors") or []
        elements = len(state.get("elements") or [])
        ok = bool(result.get("ok")) and not alerts and not errors and elements > 0
        reason = None
        if not ok:
            reason = ("alert: " + alerts[0]) if alerts else ("error: " + errors[0]) if errors else "页面没有可交互元素"
        record = {
            "id": f"route:{path}", "category": "page", "title": f"路由 {path}",
            "status": "pass" if ok else "fail",
            "duration_ms": int((time.monotonic() - started) * 1000),
            "reason": reason, "steps": [], "state": state_summary(state, 8),
        }
        if not ok and screenshots and desktop.cdp:
            try:
                shot = desktop.cdp.screenshot(str(resolve_out_path(None, f"fail-route-{abs(hash(path))}.png")))
                record["screenshot"] = shot.get("path")
            except Exception:
                pass
        cases.append(record)
    return cases


def _summarize(cases: List[Dict[str, Any]]) -> Dict[str, Any]:
    by_category: Dict[str, Dict[str, int]] = {}
    counts = {"total": len(cases), "passed": 0, "failed": 0, "skipped": 0, "error": 0}
    for case in cases:
        status = str(case.get("status") or "error")
        key = {"pass": "passed", "fail": "failed", "skipped": "skipped"}.get(status, "error")
        counts[key] += 1
        category = str(case.get("category") or "uncategorized")
        bucket = by_category.setdefault(category, {"total": 0, "passed": 0, "failed": 0, "skipped": 0})
        bucket["total"] += 1
        if key in bucket:
            bucket[key] += 1
    counts["by_category"] = by_category
    counts["ok"] = counts["failed"] == 0 and counts["error"] == 0
    counts["complete"] = counts["ok"] and counts["skipped"] == 0
    return counts


def run(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    suite = str(args.get("suite") or ("builtin:all" if args.get("all") else "builtin:smoke"))
    # file 是显式用例入口，优先级高于 suite；否则 suite 默认 builtin:smoke 会把 file 吞掉。
    if args.get("file"):
        suite = str(args.get("file"))
    max_cases = max(1, min(int(args.get("max_cases") or 60), 200))
    categories = set(args.get("categories") or [])
    screenshots = as_bool(args.get("screenshot_on_failure"), True)
    started_at = now_iso()
    started = time.monotonic()
    cases: List[Dict[str, Any]] = []
    try:
        if suite in {"builtin:routes", "builtin:all"} and (not categories or "page" in categories):
            paths = args.get("paths")
            if not paths:
                paths = desktop.app_routes() or DEFAULT_ROUTES
            cases.extend(_run_route_sweep(desktop, list(paths), max_cases, screenshots))
        if suite in {"builtin:smoke", "builtin:all", "builtin:capabilities", "builtin:orchestration"}:
            if suite == "builtin:all":
                selected = builtin_smoke() + builtin_capabilities() + builtin_orchestration()
            elif suite == "builtin:smoke":
                selected = builtin_smoke()
            elif suite == "builtin:capabilities":
                selected = builtin_capabilities()
            else:
                selected = builtin_orchestration()
            selected = [c for c in selected if not categories or c.get("category") in categories][:max_cases]
            for case in selected:
                cases.append(_run_case(desktop, case, args, screenshots))
        elif suite not in {"builtin:routes"}:
            name, selected = _load_cases(suite, args)
            suite = name
            selected = [c for c in selected if not categories or c.get("category") in categories][:max_cases]
            for case in selected:
                cases.append(_run_case(desktop, case, args, screenshots))
    except Exception as exc:
        return {"ok": False, "code": "SUITE_ERROR", "error": f"{type(exc).__name__}: {exc}",
                "suite": suite, "cases": cases, "summary": _summarize(cases)}
    if categories:
        cases = [case for case in cases if case.get("category") in categories]
    summary = _summarize(cases)
    duration_ms = int((time.monotonic() - started) * 1000)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    out = resolve_out_path(args.get("out"), f"report-{stamp}.json")
    report = {
        "ok": summary["ok"],
        "complete": summary["complete"],
        "suite": suite,
        "started_at": started_at,
        "duration_ms": duration_ms,
        "layers": desktop.status(probe_uia=False)["ui"],
        "summary": summary,
        "cases": cases,
        "report_path": str(out),
    }
    try:
        write_json_file(out, report)
    except Exception as exc:
        report["report_write_error"] = str(exc)
    report["summary_text"] = _summary_text(report)
    return report


def _summary_text(report: Dict[str, Any]) -> str:
    summary = report.get("summary") or {}
    lines = [
        f"suite={report.get('suite')} total={summary.get('total')} "
        f"passed={summary.get('passed')} failed={summary.get('failed')} skipped={summary.get('skipped')} "
        f"duration={report.get('duration_ms')}ms",
    ]
    for category, bucket in sorted((summary.get("by_category") or {}).items()):
        lines.append(f"- {category}: {bucket.get('passed')}/{bucket.get('total')} passed")
    for case in report.get("cases") or []:
        if case.get("status") != "pass":
            lines.append(f"[{case.get('status')}] {case.get('id')} · {case.get('title')} · {case.get('reason') or ''}")
    return "\n".join(lines)
