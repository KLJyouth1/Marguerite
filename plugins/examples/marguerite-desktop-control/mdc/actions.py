# -*- coding: utf-8 -*-
"""MCP 工具的实际实现。"""

from __future__ import annotations

import time
from typing import Any, Dict, List, Optional

from .cdp import CdpError
from .desktop import Desktop, diff_state, page_of, state_summary
from .gateway import GatewayError
from .util import DesktopError, as_bool, resolve_out_path, trim
from .verify import evaluate_expectations

READ_ONLY_METHODS = {
    "health", "status", "system.status", "doctor.status", "config.get", "config.plan.get",
    "models.list", "providers.status", "sessions.list", "sessions.get", "chat.history",
    "sessions.insights", "sessions.timeline", "sessions.fileChanges", "team.members",
    "governance.events", "agents.list", "agents.get", "experts.list", "skills.list",
    "skills.get", "skills.coverage", "skills.search", "tools.catalog", "tools.patch.get",
    "tools.ledger.list", "mode.get", "mode.spec", "mode.stage", "mode.swarm.get", "plans.list", "plans.capabilities", "line.catalog",
    "line.compile", "line.preflight", "line.plan", "tactics.catalog", "tactics.replay",
    "team.compositions.list", "cron.list", "cron.runs", "usage.status", "usage.query",
    "memory.search", "memory.list", "memory.entries", "memory.stats", "memory.validate",
    "memory.layers.status", "memory.synapse.status", "memory.tiered.status", "memory.inject.last",
    "market.list", "market.search", "market.remote.search", "market.categories", "market.sources",
    "market.harness", "plugins.mcp.list", "harness.status", "harness.ledger.status",
    "harness.ledger.query", "harness.ledger.replay", "guard.permission_matrix.status",
    "guard.approval.policy", "logs.status", "logs.tail", "ops.list_hosts", "ops.status",
    "ops.list_files", "ops.tail_logs", "ops.inspect_process", "taskBall.status",
    "orchestration.status", "workspace.status", "sandbox.status", "terminal.backends.status",
    "devices.list", "devices.status", "pages.list", "pages.search", "graph.project.list",
    "graph.project.view", "graph.project.analyze", "update.config.get", "update.check",
    "assistant.scope.get", "assistant.brief.get", "assistant.prefs.list", "context.status",
    "selfevolve.status", "selfevolve.signals", "selfevolve.history", "selfevolve.analyze",
}
READ_ONLY_PREFIXES = (
    "usage.", "memory.", "market.list", "market.search", "market.remote.search", "market.categories",
    "market.sources", "market.harness", "ops.list_", "ops.status", "ops.tail_logs", "ops.inspect_process",
    "logs.", "harness.status", "harness.ledger.status", "harness.ledger.query", "harness.ledger.replay",
    "guard.permission_matrix.", "guard.approval.", "taskBall.status", "orchestration.status",
)


def is_read_only(method: str) -> bool:
    return method in READ_ONLY_METHODS or any(method.startswith(prefix) for prefix in READ_ONLY_PREFIXES)


def status(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    if args.get("force"):
        desktop.connect(force=True)
    else:
        desktop.connect()
    return desktop.status(probe_uia=as_bool(args.get("probe_uia"), False))


def connect(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    desktop.connect(
        force=True,
        url=args.get("url"),
        token=args.get("token"),
        cdp_url=args.get("cdp_url"),
        cdp_port=int(args["cdp_port"]) if args.get("cdp_port") else None,
    )
    return desktop.status(probe_uia=as_bool(args.get("probe_uia"), True))


def list_capabilities(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    include = set(args.get("include") or ["methods", "pages", "elements", "features", "modes", "orchestration"])
    max_elements = int(args.get("max_elements") or 120)
    desktop.connect()
    out: Dict[str, Any] = {
        "ok": desktop.gateway is not None or desktop.cdp is not None,
        "server": {"name": "marguerite-desktop-control", "version": "0.1.0"},
        "layers": desktop.status(probe_uia=False)["ui"],
        "errors": [],
    }
    if "methods" in include and desktop.gateway:
        methods = list(desktop.gateway.methods)
        groups: Dict[str, int] = {}
        for method in methods:
            prefix = method.split(".")[0]
            groups[prefix] = groups.get(prefix, 0) + 1
        out["methods"] = methods
        out["method_count"] = len(methods)
        out["method_groups"] = dict(sorted(groups.items(), key=lambda item: (-item[1], item[0])))
    elif "methods" in include:
        out["errors"].append({"source": "gateway", "error": desktop.gateway_error})

    if "pages" in include:
        routes = desktop.app_routes()
        out["pages"] = routes
        out["page_count"] = len(routes)
        if not routes:
            out["errors"].append({"source": "app-control", "error": "routes() 为空（CDP 未连或页面未安装 AppControl）"})
        nav = desktop.nav_links()
        if nav:
            out["nav"] = nav

    if "elements" in include:
        state = desktop.snapshot(max_elements)
        out["elements"] = state.get("elements") or []
        out["element_count"] = len(out["elements"])
        out["page"] = state.get("page")
        if not state.get("ok"):
            out["errors"].append({"source": "snapshot", "error": state.get("error"), "code": state.get("code")})

    if "modes" in include:
        out["modes"] = desktop.safe_rpc("mode.get", {}, timeout=5.0)
        if not out["modes"].get("ok"):
            out["errors"].append({"source": "mode.get", "error": out["modes"].get("error")})

    if "features" in include:
        features: Dict[str, Any] = {}
        for key, method in (
            ("tools", "tools.catalog"),
            ("skills", "skills.list"),
            ("agents", "agents.list"),
            ("experts", "experts.list"),
            ("plugins", "plugins.mcp.list"),
            ("market", "market.list"),
        ):
            result = desktop.safe_rpc(method, {}, timeout=5.0)
            features[key] = result
            if not result.get("ok"):
                out["errors"].append({"source": method, "error": result.get("error"), "code": result.get("code")})
        out["features"] = features

    if "orchestration" in include:
        orchestration: Dict[str, Any] = {}
        for key, method in (
            ("plans", "plans.capabilities"),
            ("lines", "line.catalog"),
            ("tactics", "tactics.catalog"),
            ("compositions", "team.compositions.list"),
        ):
            result = desktop.safe_rpc(method, {}, timeout=5.0)
            orchestration[key] = result
            if not result.get("ok"):
                out["errors"].append({"source": method, "error": result.get("error"), "code": result.get("code")})
        out["orchestration"] = orchestration

    out["test_entry"] = {
        "tool": "md_run_tests",
        "builtin_suites": ["builtin:smoke", "builtin:routes", "builtin:capabilities", "builtin:orchestration", "builtin:all"],
    }
    return out


def snapshot(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    desktop.connect()
    max_elements = int(args.get("max_elements") or 400)
    state = desktop.snapshot(max_elements)
    if not state.get("ok"):
        return {"ok": False, "code": state.get("code") or "UI_UNAVAILABLE",
                "error": state.get("error") or "无法读取界面状态", "state": state_summary(state)}
    return {
        "ok": True,
        "state": state_summary(state, max_elements),
        "text": state.get("text", "")[:4000],
        "routes": state.get("routes", []),
    }


def act(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    action = str(args.get("action") or "").strip().lower()
    if not action:
        return {"ok": False, "code": "INVALID_ARGUMENT", "error": "缺少 action"}
    desktop.connect()
    wait_ms = max(0, min(int(args.get("wait_ms") or 350), 15000))
    before: Dict[str, Any] = {}
    if action != "navigate":
        before = desktop.snapshot(120)
    started = time.monotonic()
    result = desktop.perform(
        action,
        args.get("target"),
        args.get("value"),
        args.get("to_target"),
        {
            "path": args.get("path"),
            "key": args.get("key"),
            "modifiers": args.get("modifiers") or [],
            "timeout": min(float(args.get("timeout_ms") or 15000) / 1000.0, 60.0),
        },
    )
    if wait_ms:
        time.sleep(wait_ms / 1000.0)
    after = desktop.snapshot(int(args.get("max_elements") or 160))
    duration_ms = int((time.monotonic() - started) * 1000)
    changed = bool(before and after.get("ok") and (
        page_of(before).get("url") != page_of(after).get("url")
        or page_of(before).get("title") != page_of(after).get("title")
        or len(before.get("elements") or []) != len(after.get("elements") or [])
    ))
    verification = evaluate_expectations(args.get("verify"), result, after, desktop, duration_ms)
    ok = bool(result.get("ok")) and verification.get("ok", True)
    return {
        "ok": ok,
        "action": action,
        "layer": result.get("layer"),
        "result": result,
        "changed": changed,
        "diff": diff_state(before, after) if before else {},
        "verification": verification,
        "state": state_summary(after),
        "duration_ms": duration_ms,
    }


def evaluate(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    expression = args.get("expression")
    if not expression:
        return {"ok": False, "code": "INVALID_ARGUMENT", "error": "缺少 expression"}
    desktop.connect()
    timeout = min(float(args.get("timeout_ms") or 15000) / 1000.0, 180.0)
    try:
        value = desktop.eval(str(expression), timeout=timeout, await_promise=as_bool(args.get("await_promise"), True))
        return {"ok": True, "value": value, "type": type(value).__name__}
    except Exception as exc:
        return {"ok": False, "code": "EVAL_ERROR", "error": f"{type(exc).__name__}: {exc}"}


def rpc(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    method = str(args.get("method") or "").strip()
    if not method:
        return {"ok": False, "code": "INVALID_ARGUMENT", "error": "缺少 method"}
    if not is_read_only(method) and not as_bool(args.get("confirm"), False):
        return {
            "ok": False,
            "code": "CONFIRM_REQUIRED",
            "error": f"`{method}` 可能改变应用状态；确认副作用后以 confirm=true 重试。",
            "method": method,
            "read_only": False,
        }
    desktop.connect()
    timeout = min(float(args.get("timeout_ms") or 15000) / 1000.0, 120.0)
    try:
        payload = desktop.ensure_gateway().request(method, args.get("params") or {}, timeout=timeout)
        return {"ok": True, "method": method, "payload": payload, "read_only": is_read_only(method)}
    except DesktopError as exc:
        return {"ok": False, "method": method, "code": exc.code, "error": exc.message}
    except GatewayError as exc:
        return {"ok": False, "method": method, "code": exc.code, "error": exc.message,
                "details": trim(exc.payload, 2, 20, 300)}
    except Exception as exc:
        return {"ok": False, "method": method, "code": "RPC_ERROR", "error": f"{type(exc).__name__}: {exc}"}


def wait_for(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    timeout_ms = max(10, min(int(args.get("timeout_ms") or 5000), 120000))
    interval_ms = max(20, min(int(args.get("interval_ms") or 120), 2000))
    target = args.get("target") or args.get("selector")
    text = args.get("text")
    url_contains = args.get("url_contains")
    value_equals = args.get("value_equals")
    if not any([target, text, url_contains, value_equals is not None]):
        return {"ok": False, "code": "INVALID_ARGUMENT",
                "error": "需要 target/selector、text、url_contains 或 value_equals 之一"}
    desktop.connect()
    started = time.monotonic()
    if desktop.cdp and desktop.app_control and isinstance(target, str) and not text and url_contains is None and value_equals is None:
        try:
            result = desktop.app_call("waitFor", target,
                                      timeout_ms, timeout=timeout_ms / 1000.0 + 3)
            return {"ok": bool(result.get("ok")), "elapsed_ms": int((time.monotonic() - started) * 1000),
                    "result": result, "target": target}
        except Exception:
            pass
    from .js import wait_expression

    selector = target if isinstance(target, (dict, str)) else None
    expression = wait_expression(selector, text, url_contains, value_equals)
    last: Dict[str, Any] = {}
    deadline = started + timeout_ms / 1000.0
    while True:
        try:
            observed = desktop.eval(expression, timeout=5.0)
            last = observed if isinstance(observed, dict) else {"ok": bool(observed)}
        except Exception as exc:
            last = {"ok": False, "error": str(exc)}
        if last.get("ok"):
            return {"ok": True, "elapsed_ms": int((time.monotonic() - started) * 1000), "observed": last}
        if time.monotonic() >= deadline:
            return {"ok": False, "code": "WAIT_TIMEOUT",
                    "elapsed_ms": int((time.monotonic() - started) * 1000),
                    "error": f"等待超时（{timeout_ms}ms）", "observed": last}
        time.sleep(interval_ms / 1000.0)


def screenshot(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    desktop.connect()
    target = str(args.get("target") or "page").lower()
    stamp = time.strftime("%Y%m%d-%H%M%S")
    path = resolve_out_path(args.get("path"), f"screenshot-{stamp}.png")
    if target == "page":
        if not desktop.cdp:
            return {"ok": False, "code": "CDP_UNAVAILABLE", "error": "页面截图需要 CDP"}
        try:
            result = desktop.cdp.screenshot(str(path), full_page=as_bool(args.get("full_page"), False))
            return {**result, "target": "page"}
        except CdpError as exc:
            return {"ok": False, "code": exc.code, "error": exc.message}
    if not desktop.uia.available:
        return {"ok": False, "code": "UIA_UNAVAILABLE", "error": "窗口/屏幕截图需要 Windows UI Automation"}
    result = desktop.uia.run("screenshot", timeout=20.0, path=str(path),
                             window_title=args.get("window_title") or "Marguerite",
                             screen=(target == "screen"))
    result["target"] = target
    return result


def launch(desktop: Desktop, args: Dict[str, Any]) -> Dict[str, Any]:
    if not as_bool(args.get("confirm"), False):
        return {"ok": False, "code": "CONFIRM_REQUIRED",
                "error": "启动桌面端会拉起新进程；确认后以 confirm=true 重试。"}
    return desktop.launch(
        exe=args.get("exe"),
        port=int(args.get("port") or 18790),
        cdp_port=int(args.get("cdp_port") or 9333),
        wait_ms=int(args.get("wait_ms") or 90000),
    )
