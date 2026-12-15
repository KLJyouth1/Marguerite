"""标准 JSON-RPC 2.0 / MCP 协议纯函数与工具注册表。

传输层只负责 HTTP、Bearer、RPM、请求体上限和审计；本模块不读取数据库、
不发送邮件，便于直接做协议单元测试，也便于主会话后续注册股票工具。
"""

from __future__ import annotations

import inspect
import json
import logging
from dataclasses import dataclass, field
from typing import Any, Awaitable, Callable, Mapping

from .errors import MCPError
from .keys import READ_SCOPES

logger = logging.getLogger(__name__)

JSONRPC_VERSION = "2.0"
LATEST_PROTOCOL_VERSION = "2025-03-26"
SUPPORTED_PROTOCOL_VERSIONS = ("2025-06-18", "2025-03-26", "2024-11-05")
SERVER_NAME = "marguerite-official-mcp"
SERVER_VERSION = "1.0.0"
MAX_BATCH_SIZE = 10
MAX_PARAMS_DEPTH = 20

PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
INTERNAL_ERROR = -32603

RESEARCH_DISCLAIMER = "仅用于研究与模拟，不构成投资建议，不承诺收益；不提供真实券商下单或代客理财。"

ToolHandler = Callable[..., Any | Awaitable[Any]]


@dataclass
class Tool:
    name: str
    scope: str
    handler: ToolHandler
    description: str
    input_schema: dict[str, Any] = field(default_factory=lambda: {
        "type": "object", "properties": {}, "additionalProperties": False,
    })
    read_only: bool = True
    open_world: bool = False

    def descriptor(self) -> dict[str, Any]:
        return {
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
            "annotations": {
                "title": self.name,
                "readOnlyHint": self.read_only,
                "destructiveHint": not self.read_only,
                "idempotentHint": self.read_only,
                "openWorldHint": self.open_world,
            },
            "_meta": {"required_scope": self.scope},
        }


class ToolRegistry:
    def __init__(self, tools: list[Tool] | tuple[Tool, ...] | None = None) -> None:
        self._tools: dict[str, Tool] = {}
        for tool in tools or ():
            self.register(tool)

    def register(self, tool: Tool) -> None:
        if not isinstance(tool, Tool) or not tool.name or not callable(tool.handler):
            raise ValueError("Tool 需要 name、scope、handler")
        if not tool.scope:
            raise ValueError(f"工具 {tool.name} 必须声明 scope")
        if tool.name in self._tools:
            raise ValueError(f"工具重复注册：{tool.name}")
        self._tools[tool.name] = tool

    def get(self, name: str) -> Tool | None:
        return self._tools.get(name)

    def names(self) -> list[str]:
        return sorted(self._tools)

    def descriptors(self) -> list[dict[str, Any]]:
        return [self._tools[name].descriptor() for name in sorted(self._tools)]


def builtin_tools() -> ToolRegistry:
    """两个不依赖外部行情源的只读工具，用于协议与账号 scope 验收。"""

    def market_ping(arguments: Mapping[str, Any], context: Mapping[str, Any]) -> dict[str, Any]:
        return {
            "pong": True,
            "service": SERVER_NAME,
            "protocol": LATEST_PROTOCOL_VERSION,
            "data_status": "not_applicable",
            "disclaimer": RESEARCH_DISCLAIMER,
        }

    def account_whoami(arguments: Mapping[str, Any], context: Mapping[str, Any]) -> dict[str, Any]:
        key = context.get("key") or {}
        return {
            "user_id": key.get("user_id"),
            "org_id": key.get("org_id"),
            "key_id": key.get("id"),
            "key_prefix": key.get("prefix"),
            "scopes": list(key.get("scopes") or []),
            "environment": "official_mcp",
        }

    return ToolRegistry([
        Tool(
            name="market.ping",
            scope="market.read",
            handler=market_ping,
            description="检查官方 MCP 协议与市场读取权限；不请求外部行情，不返回编造数据。",
        ),
        Tool(
            name="account.whoami",
            scope="account.read",
            handler=account_whoami,
            description="只读返回当前 Key 的绑定用户、组织、前缀和 scopes；不返回 hash 或明文。",
        ),
    ])


def error_response(request_id: Any, code: int, message: str,
                   data: Any = None) -> dict[str, Any]:
    error: dict[str, Any] = {"code": code, "message": message}
    if data is not None:
        error["data"] = data
    return {"jsonrpc": JSONRPC_VERSION, "id": request_id, "error": error}


def result_response(request_id: Any, result: Any) -> dict[str, Any]:
    return {"jsonrpc": JSONRPC_VERSION, "id": request_id, "result": result}


def _valid_id(value: Any) -> bool:
    return value is None or isinstance(value, (str, int)) and not isinstance(value, bool)


def _validate_request(message: Any) -> tuple[dict[str, Any] | None, dict[str, Any] | None]:
    if not isinstance(message, dict):
        return None, error_response(None, INVALID_REQUEST, "Invalid Request")
    request_id = message.get("id")
    if message.get("jsonrpc") != JSONRPC_VERSION or not isinstance(message.get("method"), str):
        return None, error_response(request_id if _valid_id(request_id) else None,
                                    INVALID_REQUEST, "Invalid Request")
    if "id" in message and not _valid_id(request_id):
        return None, error_response(None, INVALID_REQUEST, "Invalid Request")
    method = message["method"]
    if not method or method.startswith("rpc."):
        return None, error_response(request_id, INVALID_REQUEST, "Invalid Request")
    params = message.get("params")
    if params is not None and not isinstance(params, (dict, list)):
        return None, error_response(request_id, INVALID_REQUEST, "Invalid Request",
                                    "params 必须是对象或数组")
    return message, None


def _initialize_result(params: Mapping[str, Any]) -> dict[str, Any]:
    requested = params.get("protocolVersion")
    version = requested if requested in SUPPORTED_PROTOCOL_VERSIONS else LATEST_PROTOCOL_VERSION
    return {
        "protocolVersion": version,
        "capabilities": {
            "tools": {"listChanged": False},
        },
        "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION},
        "instructions": (
            "先 initialize，再 tools/list；工具按 Key scope 授权。"
            "股票研究与模拟盘结果仅供研究，不构成投资建议。"
        ),
    }


def _tool_result(payload: Any) -> dict[str, Any]:
    # STK-03 红线：任何工具响应必须带免责声明，单一真源为 RESEARCH_DISCLAIMER；
    # 在协议出口单点注入，覆盖全部已注册工具（含 paper 写工具与 account.whoami）。
    if isinstance(payload, dict) and "disclaimer" not in payload:
        payload = {**payload, "disclaimer": RESEARCH_DISCLAIMER}
    text = json.dumps(payload, ensure_ascii=False, sort_keys=True, default=str)
    return {
        "content": [{"type": "text", "text": text}],
        "structuredContent": payload,
        "isError": False,
    }


def _tool_error(code: str, message: str) -> dict[str, Any]:
    payload = {"error": {"code": code, "message": message}, "isError": True}
    return {
        "content": [{"type": "text", "text": json.dumps(payload, ensure_ascii=False)}],
        "structuredContent": payload,
        "isError": True,
    }


def _check_arguments(tool: Tool, arguments: Any, request_id: Any) -> dict[str, Any]:
    if arguments is None:
        arguments = {}
    if not isinstance(arguments, dict):
        raise _RPCError(INVALID_PARAMS, "arguments 必须是对象", request_id)
    schema = tool.input_schema if isinstance(tool.input_schema, dict) else {}
    properties = schema.get("properties") if isinstance(schema.get("properties"), dict) else {}
    required = schema.get("required") if isinstance(schema.get("required"), list) else []
    missing = [name for name in required if name not in arguments]
    if missing:
        raise _RPCError(INVALID_PARAMS, "缺少必填参数", {"missing": missing})
    if schema.get("additionalProperties") is False:
        unknown = sorted(set(arguments) - set(properties))
        if unknown:
            raise _RPCError(INVALID_PARAMS, "包含未声明参数", {"unknown": unknown})
    return arguments


class _RPCError(Exception):
    def __init__(self, code: int, message: str, data: Any = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.data = data


def preflight_message(message: Any, registry: ToolRegistry, key: Mapping[str, Any]) -> None:
    """执行前检查 tools/call 的工具存在性和 scope，供 HTTP 映射 403/400。"""
    valid, error = _validate_request(message)
    if error is not None:
        return
    method = valid["method"]
    if method != "tools/call" or "id" not in valid:
        return
    params = valid.get("params") or {}
    if not isinstance(params, dict):
        return
    name = params.get("name")
    if not isinstance(name, str) or not name:
        return
    tool = registry.get(name)
    if tool is None:
        return
    scopes = set(key.get("scopes") or [])
    if tool.scope not in scopes:
        raise MCPError(
            403, "INSUFFICIENT_SCOPE", f"Key 缺少 scope：{tool.scope}",
            extra={"required_scope": tool.scope, "tool": name},
        )


async def dispatch_message(
    message: Any,
    *,
    registry: ToolRegistry,
    key: Mapping[str, Any],
    request_id: str,
) -> dict[str, Any] | None:
    """处理单条消息；notification 返回 None（包括未知 notification）。"""
    valid, invalid = _validate_request(message)
    if invalid is not None:
        return invalid
    assert valid is not None
    rpc_id = valid.get("id")
    is_notification = "id" not in valid
    method = valid["method"]
    params = valid.get("params") or {}
    try:
        if method == "notifications/initialized":
            return None
        if is_notification:
            # 其它 notification 不产生 JSON-RPC 响应；未知 notification 也不报错。
            return None
        if method == "initialize":
            if not isinstance(params, dict):
                raise _RPCError(INVALID_PARAMS, "initialize params 必须是对象")
            return result_response(rpc_id, _initialize_result(params))
        if method == "ping":
            return result_response(rpc_id, {})
        if method == "tools/list":
            if not isinstance(params, dict):
                raise _RPCError(INVALID_PARAMS, "tools/list params 必须是对象")
            return result_response(rpc_id, {"tools": registry.descriptors()})
        if method == "tools/call":
            if not isinstance(params, dict):
                raise _RPCError(INVALID_PARAMS, "tools/call params 必须是对象")
            name = params.get("name")
            if not isinstance(name, str) or not name:
                raise _RPCError(INVALID_PARAMS, "tools/call 缺少字符串 name")
            tool = registry.get(name)
            if tool is None:
                raise _RPCError(INVALID_PARAMS, f"未知工具：{name}", {"tool": name})
            arguments = _check_arguments(tool, params.get("arguments"), rpc_id)
            if tool.scope not in set(key.get("scopes") or []):
                # 正常由 preflight 转为 HTTP 403；直接调用 dispatch 时也 fail-closed。
                raise MCPError(403, "INSUFFICIENT_SCOPE", f"Key 缺少 scope：{tool.scope}")
            context = {
                "key": dict(key), "request_id": request_id, "tool": name,
                # HTTP 层在同一事务中执行 tools/call，模拟盘可回读同一连接；
                # 纯协议单测没有 connection，只有 paper.* 工具会明确报 503。
                "connection": getattr(registry, "connection", None),
            }
            try:
                outcome = tool.handler(arguments, context)
                if inspect.isawaitable(outcome):
                    outcome = await outcome
            except MCPError as exc:
                return result_response(rpc_id, _tool_error(exc.code, exc.message))
            except Exception as exc:
                # 股票研究领域错误带稳定 code/status_code/message；不能把
                # 资金不足、无数据、幂等冲突等可读业务错误统一洗成 -32603。
                code = getattr(exc, "code", None)
                message = getattr(exc, "message", None)
                if isinstance(code, str) and isinstance(message, str):
                    return result_response(rpc_id, _tool_error(code, message[:500]))
                if isinstance(exc, ValueError):
                    return result_response(rpc_id, _tool_error("TOOL_ARGUMENT_INVALID", str(exc)[:300]))
                # 只记录异常类型，不记录可能含参数/上游响应的异常文本。
                logger.error(
                    "official_mcp tool failed request_id=%s key_id=%s tool=%s exception=%s",
                    request_id, key.get("id"), name, type(exc).__name__,
                )
                return error_response(rpc_id, INTERNAL_ERROR, "工具执行失败",
                                      {"request_id": request_id})
            if isinstance(outcome, dict) and ("content" in outcome or "isError" in outcome):
                return result_response(rpc_id, outcome)
            return result_response(rpc_id, _tool_result(outcome))
        return error_response(rpc_id, METHOD_NOT_FOUND, f"Method not found: {method}")
    except _RPCError as exc:
        return error_response(rpc_id, exc.code, exc.message, exc.data)


def parse_request_body(body: bytes) -> tuple[Any, dict[str, Any] | None]:
    try:
        text = body.decode("utf-8")
    except UnicodeDecodeError:
        return None, error_response(None, PARSE_ERROR, "Parse error: body must be UTF-8")
    try:
        value = json.loads(text)
    except (json.JSONDecodeError, RecursionError):
        return None, error_response(None, PARSE_ERROR, "Parse error")
    if isinstance(value, list):
        if not value:
            return None, error_response(None, INVALID_REQUEST, "Invalid Request: empty batch")
        if len(value) > MAX_BATCH_SIZE:
            return None, error_response(
                None, INVALID_REQUEST, "JSON-RPC batch too large",
                {"max_batch_size": MAX_BATCH_SIZE},
            )
    return value, None
