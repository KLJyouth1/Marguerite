# -*- coding: utf-8 -*-
"""Marguerite Desktop Control MCP stdio server。

协议：行分隔 JSON-RPC 2.0（与仓库 echo-mcp 示例一致）。
stdout 只写协议帧；诊断日志写 stderr。
"""

from __future__ import annotations

import json
import sys
import traceback
from typing import Any, Dict

from mdc import actions, runner
from mdc.desktop import Desktop
from mdc.util import trim

SERVER_NAME = "marguerite-desktop-control"
VERSION = "0.1.0"
DESKTOP = Desktop()


def _schema(properties: Dict[str, Any], required: list[str] | None = None) -> Dict[str, Any]:
    return {
        "type": "object",
        "properties": properties,
        "required": required or [],
        "additionalProperties": True,
    }


TARGET_SCHEMA = {
    "type": ["object", "string"],
    "description": "目标元素。字符串可为 testid:foo、#id、CSS 或裸 data-testid；对象支持 {testid,selector,id,text,name,role,index,path}。",
}

TOOLS = [
    {
        "name": "md_status",
        "description": "诊断连接：网关 WS、CDP、window.MargueriteAppControl、Windows UI Automation 各自是否可用；不修改任何状态。",
        "inputSchema": _schema({
            "force": {"type": "boolean", "description": "强制重连"},
            "probe_uia": {"type": "boolean", "description": "额外枚举 Windows 窗口（较慢）"},
        }),
    },
    {
        "name": "md_connect",
        "description": "显式建立/重建连接。可覆盖网关 URL、token、CDP 地址或端口；返回各层状态。",
        "inputSchema": _schema({
            "url": {"type": "string", "description": "网关地址，默认 http://127.0.0.1:18790"},
            "token": {"type": "string", "description": "网关 token；默认从实例指针/gateway-token 自动读取"},
            "cdp_url": {"type": "string", "description": "CDP 基址，如 http://127.0.0.1:9333"},
            "cdp_port": {"type": "integer", "description": "CDP 端口，默认探测 9333/9222/9229/8315"},
            "probe_uia": {"type": "boolean", "description": "连接后枚举 Windows 窗口"},
        }),
    },
    {
        "name": "md_list_capabilities",
        "description": "枚举当前可操作内容：网关方法、页面路由、可交互元素、功能（工具/技能/智能体/插件/市场）、模式、编排。",
        "inputSchema": _schema({
            "include": {
                "type": "array",
                "items": {"type": "string", "enum": ["methods", "pages", "elements", "features", "modes", "orchestration"]},
                "description": "要枚举的面；默认全部",
            },
            "max_elements": {"type": "integer", "description": "元素上限，默认 120"},
        }),
    },
    {
        "name": "md_snapshot",
        "description": "读取当前界面状态：URL/标题/标题栏/告警/控制台错误/可交互元素（含 testid、role、name、selector、rect、value、checked、disabled）。",
        "inputSchema": _schema({
            "max_elements": {"type": "integer", "description": "元素上限，默认 400"},
        }),
    },
    {
        "name": "md_act",
        "description": "对界面元素执行点击/输入/切换/选择/按键/悬停/拖拽/滚动/导航，并回读操作前后状态与差异。",
        "inputSchema": _schema({
            "action": {
                "type": "string",
                "enum": ["click", "input", "fill", "toggle", "select", "press", "hover", "drag", "scroll", "navigate", "read"],
            },
            "target": TARGET_SCHEMA,
            "value": {"description": "输入值、选择值、按键名或导航路径"},
            "to_target": TARGET_SCHEMA,
            "path": {"type": "string", "description": "navigate 的目标路径，如 /app-control"},
            "key": {"type": "string", "description": "press 的按键名，默认 Enter"},
            "modifiers": {"type": "array", "items": {"type": "string"}, "description": "ctrl/shift/alt/meta"},
            "wait_ms": {"type": "integer", "description": "操作后等待毫秒，默认 350"},
            "verify": {"type": "object", "description": "断言对象，如 {urlContains:'/chat', selectorExists:'[data-testid=...]', noAlerts:true}"},
            "max_elements": {"type": "integer", "description": "回读元素上限，默认 160"},
        }, ["action"]),
    },
    {
        "name": "md_eval",
        "description": "在控制台页面执行 JavaScript（仅 CDP）。用于高级校验或调用 window.MargueriteAppControl 的复合方法。",
        "inputSchema": _schema({
            "expression": {"type": "string", "description": "要执行的 JS 表达式"},
            "await_promise": {"type": "boolean", "description": "是否等待 Promise，默认 true"},
            "timeout_ms": {"type": "integer", "description": "超时，默认 15000"},
        }, ["expression"]),
    },
    {
        "name": "md_rpc",
        "description": "直接调用 Marguerite 网关 RPC（模式切换、编排、能力、会话等）。写操作必须 confirm=true。",
        "inputSchema": _schema({
            "method": {"type": "string", "description": "RPC 方法名，如 mode.get / line.catalog"},
            "params": {"type": "object", "description": "RPC 参数"},
            "confirm": {"type": "boolean", "description": "确认执行可能有副作用的写方法"},
            "timeout_ms": {"type": "integer", "description": "超时，默认 15000"},
        }, ["method"]),
    },
    {
        "name": "md_wait_for",
        "description": "等待元素/文本/URL/值条件成立；超时返回最后观察到的状态。",
        "inputSchema": _schema({
            "target": TARGET_SCHEMA,
            "text": {"type": "string", "description": "页面文本包含"},
            "url_contains": {"type": "string", "description": "URL 包含"},
            "value_equals": {"description": "目标元素的值等于"},
            "timeout_ms": {"type": "integer", "description": "默认 5000"},
            "interval_ms": {"type": "integer", "description": "轮询间隔，默认 120"},
        }),
    },
    {
        "name": "md_screenshot",
        "description": "截图：页面（CDP）或窗口/整屏（Windows UI Automation）。返回落盘路径。",
        "inputSchema": _schema({
            "target": {"type": "string", "enum": ["page", "window", "screen"], "description": "默认 page"},
            "path": {"type": "string", "description": "输出 PNG 路径；默认写入临时报告目录"},
            "full_page": {"type": "boolean", "description": "页面整页截图"},
            "window_title": {"type": "string", "description": "窗口标题过滤，默认 Marguerite"},
        }),
    },
    {
        "name": "md_run_tests",
        "description": "按功能/页面/界面/按钮/能力/模式/编排逐项执行测试，输出通过/失败/跳过、失败原因与对应界面状态；报告落盘。",
        "inputSchema": _schema({
            "suite": {
                "type": "string",
                "description": "builtin:smoke / builtin:routes / builtin:capabilities / builtin:orchestration / builtin:all，或测试用例 JSON 路径",
            },
            "file": {"type": "string", "description": "测试用例 JSON 文件（与 suite 二选一）"},
            "paths": {"type": "array", "items": {"type": "string"}, "description": "builtin:routes 的路由子集"},
            "categories": {"type": "array", "items": {"type": "string"}, "description": "只跑指定类别"},
            "max_cases": {"type": "integer", "description": "最多执行用例数，默认 60"},
            "out": {"type": "string", "description": "报告 JSON 路径"},
            "screenshot_on_failure": {"type": "boolean", "description": "失败时截图，默认 true"},
        }),
    },
    {
        "name": "md_launch",
        "description": "可选：以 WebView2 远程调试端口启动 Marguerite 桌面端（需 confirm=true）。",
        "inputSchema": _schema({
            "exe": {"type": "string", "description": "marguerite-gui 可执行文件路径"},
            "port": {"type": "integer", "description": "网关端口，默认 18790"},
            "cdp_port": {"type": "integer", "description": "CDP 端口，默认 9333"},
            "wait_ms": {"type": "integer", "description": "等待网关就绪毫秒，默认 90000"},
            "confirm": {"type": "boolean", "description": "确认拉起新进程"},
        }, ["confirm"]),
    },
]


def tool_result(payload: Any, is_error: bool = False) -> Dict[str, Any]:
    try:
        text = json.dumps(payload, ensure_ascii=False, indent=2, default=str)
    except Exception:
        text = json.dumps({"ok": False, "error": "结果无法序列化", "repr": repr(payload)[:2000]}, ensure_ascii=False)
    return {
        "content": [{"type": "text", "text": text}],
        "isError": is_error,
        "structuredContent": payload if isinstance(payload, dict) else {"value": payload},
    }


def call_tool(name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
    if name == "md_status":
        return actions.status(DESKTOP, arguments)
    if name == "md_connect":
        return actions.connect(DESKTOP, arguments)
    if name == "md_list_capabilities":
        return actions.list_capabilities(DESKTOP, arguments)
    if name == "md_snapshot":
        return actions.snapshot(DESKTOP, arguments)
    if name == "md_act":
        return actions.act(DESKTOP, arguments)
    if name == "md_eval":
        return actions.evaluate(DESKTOP, arguments)
    if name == "md_rpc":
        return actions.rpc(DESKTOP, arguments)
    if name == "md_wait_for":
        return actions.wait_for(DESKTOP, arguments)
    if name == "md_screenshot":
        return actions.screenshot(DESKTOP, arguments)
    if name == "md_run_tests":
        return runner.run(DESKTOP, arguments)
    if name == "md_launch":
        return actions.launch(DESKTOP, arguments)
    raise KeyError(name)


def send(payload: Dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def handle(request: Dict[str, Any]) -> None:
    method = request.get("method")
    request_id = request.get("id")
    if method == "initialize":
        send({
            "jsonrpc": "2.0",
            "id": request_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {"listChanged": False}},
                "serverInfo": {"name": SERVER_NAME, "version": VERSION},
                "instructions": "先用 md_status 看连接；再用 md_list_capabilities 枚举页面/元素/能力/模式/编排；操作后用 md_snapshot 或 md_run_tests 核验。",
            },
        })
        return
    if method in {"notifications/initialized", "initialized"}:
        return
    if method == "ping":
        send({"jsonrpc": "2.0", "id": request_id, "result": {}})
        return
    if method == "tools/list":
        send({"jsonrpc": "2.0", "id": request_id, "result": {"tools": TOOLS}})
        return
    if method == "tools/call":
        params = request.get("params") or {}
        name = str(params.get("name") or "")
        arguments = params.get("arguments") or {}
        if not isinstance(arguments, dict):
            send({"jsonrpc": "2.0", "id": request_id,
                  "result": tool_result({"ok": False, "code": "INVALID_ARGUMENT", "error": "arguments 必须是对象"}, True)})
            return
        try:
            payload = call_tool(name, arguments)
            send({"jsonrpc": "2.0", "id": request_id, "result": tool_result(payload, False)})
        except KeyError:
            send({"jsonrpc": "2.0", "id": request_id,
                  "error": {"code": -32601, "message": f"unknown tool: {name}"}})
        except Exception as exc:
            send({"jsonrpc": "2.0", "id": request_id,
                  "result": tool_result({
                      "ok": False,
                      "code": "INTERNAL",
                      "error": f"{type(exc).__name__}: {exc}",
                      "trace": traceback.format_exc(limit=8) if arguments.get("debug") else None,
                  }, True)})
        return
    if request_id is not None:
        send({"jsonrpc": "2.0", "id": request_id,
              "error": {"code": -32601, "message": f"unknown method: {method}"}})


def main() -> None:
    if hasattr(sys.stdin, "reconfigure"):
        sys.stdin.reconfigure(encoding="utf-8")
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")
    if "--version" in sys.argv:
        send({"name": SERVER_NAME, "version": VERSION})
        return
    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        try:
            request = json.loads(raw)
        except json.JSONDecodeError:
            continue
        if isinstance(request, list):
            for item in request:
                if isinstance(item, dict):
                    handle(item)
            continue
        if isinstance(request, dict):
            handle(request)


if __name__ == "__main__":
    main()
