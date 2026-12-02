"""协议适配器（设计稿 §4.3）。

- OpenAI 兼容适配器：默认实现，覆盖 90% 接入场景。完整实现请求体组装与
  响应解析（标准库 urllib），但本骨架阶段不由任何调用方实际发请求；
  ``call()`` 只在配置了 base_url 与凭证引用时才可执行，且凭证引用须由
  部署方的安全存储在运行时解析——本模块永远不接收密钥明文。
- Anthropic 原生适配器 / Gemini 原生适配器：原生适配器接口 + 明确标注
  “未实现，待接入”。不用 OpenAI 兼容层去“冒充”它们；只在用户明确选了
  对应协议时启用。
- Responses API（``/v1/responses``）：仅协议枚举位预留（见 contract.py），
  本模块不设适配器。

协议差异是真实的（设计稿 §4.2）：认证头、系统提示词位置、工具调用结构、
流式事件、max_tokens 必填与否、模型名位置在各厂商间均有差异。翻译层只能
覆盖单轮文本——不要把“能调通一次”等同于“协议等价”。
"""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from abc import ABC, abstractmethod
from typing import Any, Optional

from .contract import (
    ModelRequest,
    ModelResponse,
    ModelUsage,
    Protocol,
    Refusal,
    RefusalKind,
    ToolCallSpec,
)
from .registry import ModelRecord, ProviderRecord

# 结构化输出降级链（设计稿 §4.3，厂商自述、未核实）：
# 原生函数调用强制 tool_choice → JSON mode → 文本内嵌 JSON 再解析。
STRUCTURED_OUTPUT_LADDER = ("tool_choice", "json_mode", "embedded_json")


class AdapterNotImplementedError(NotImplementedError):
    """原生适配器插槽尚未实现。调用方须据此诚实返回“待接入”，不得回退
    到 OpenAI 兼容层冒充该协议。"""


class ProtocolAdapter(ABC):
    """适配器基类：内部契约 ↔ 厂商请求/响应。"""

    protocol: Protocol

    def __init__(self, provider: ProviderRecord, model: ModelRecord) -> None:
        self.provider = provider
        self.model = model

    @abstractmethod
    def build_request_body(self, request: ModelRequest) -> dict[str, Any]:
        """把内部契约翻成厂商请求体（纯函数，可单测，不发网络）。"""

    @abstractmethod
    def parse_response_body(self, body: dict[str, Any]) -> ModelResponse:
        """把厂商响应翻回内部契约（纯函数，可单测，不发网络）。"""

    def call(self, request: ModelRequest, *, timeout_s: float = 60.0,
             credential: Optional[str] = None) -> ModelResponse:
        """执行一次调用。骨架阶段的调用入口。

        ``credential`` 只能由部署方的安全存储在运行时传入，不得来自配置
        文件、日志或本模块的任何持久化。未配置时直接诚实失败，不伪造响应。
        """
        raise NotImplementedError("子类决定调用方式；未配置时返回诚实失败")


def _openai_messages(request: ModelRequest) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    if request.system_prompt:
        messages.append({"role": "system", "content": request.system_prompt})
    messages.extend(request.messages)
    return messages


class OpenAICompatibleAdapter(ProtocolAdapter):
    """OpenAI 兼容适配器（默认实现）。

    认证：``Authorization: Bearer <key>``；系统提示词在 messages 数组里；
    工具调用是独立的 tool_calls 数组 + role 为 tool 的消息；流式是 data 块 +
    ``[DONE]``；max_tokens 可选；模型名在请求体里。
    """

    protocol = Protocol.OPENAI_COMPATIBLE

    def build_request_body(self, request: ModelRequest) -> dict[str, Any]:
        body: dict[str, Any] = {
            "model": self.model.model_name,
            "messages": _openai_messages(request),
        }
        if request.max_output_tokens:
            body["max_tokens"] = request.max_output_tokens
        if request.temperature is not None:
            body["temperature"] = request.temperature
        if request.tools:
            body["tools"] = [
                {"type": "function",
                 "function": {"name": t.name, "parameters": t.arguments}}
                for t in request.tools
            ]
        if request.needs.json_mode:
            body["response_format"] = {"type": "json_object"}
        return body

    def parse_response_body(self, body: dict[str, Any]) -> ModelResponse:
        choices = body.get("choices") or []
        choice = choices[0] if choices else {}
        message = choice.get("message") or {}
        text = message.get("content") or ""
        tool_calls: list[ToolCallSpec] = []
        for raw in message.get("tool_calls") or []:
            fn = raw.get("function") or {}
            try:
                args = json.loads(fn.get("arguments") or "{}")
            except (ValueError, TypeError):
                args = {}
            tool_calls.append(ToolCallSpec(
                name=fn.get("name", ""),
                arguments=args if isinstance(args, dict) else {}))
        usage_raw = body.get("usage") or {}
        usage = ModelUsage(
            input_tokens=int(usage_raw.get("prompt_tokens") or 0),
            output_tokens=int(usage_raw.get("completion_tokens") or 0),
            cached_input_tokens=int(
                (usage_raw.get("prompt_tokens_details") or {}).get("cached_tokens") or 0),
            reasoning_tokens=int(
                (usage_raw.get("completion_tokens_details") or {}).get("reasoning_tokens") or 0),
        )
        refusal = None
        if choice.get("finish_reason") == "content_filter":
            refusal = Refusal(kind=RefusalKind.SAFETY,
                              message="上游内容策略拒答（content_filter）")
        return ModelResponse(
            text=text, tool_calls=tool_calls, usage=usage,
            model_id=self.model.id, provider_id=self.provider.id,
            refusal=refusal,
            finish_reason=str(choice.get("finish_reason") or ""),
        )

    def call(self, request: ModelRequest, *, timeout_s: float = 60.0,
             credential: Optional[str] = None) -> ModelResponse:
        if not self.provider.base_url:
            raise ValueError("未配置接入地址（base_url）：模型待配置")
        if not credential:
            raise ValueError("未配置凭证引用：模型待配置（凭证只存引用，不存明文）")
        url = self.provider.base_url.rstrip("/") + "/chat/completions"
        payload = json.dumps(self.build_request_body(request)).encode("utf-8")
        req = urllib.request.Request(
            url, data=payload, method="POST",
            headers={"Content-Type": "application/json",
                     "Authorization": f"Bearer {credential}"},
        )
        try:
            with urllib.request.urlopen(req, timeout=timeout_s) as resp:
                body = json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            # 技术失败进降级链（由 fallback.py 判定）；这里只原样抛出状态。
            raise RuntimeError(f"上游 HTTP {exc.code}") from exc
        except (urllib.error.URLError, TimeoutError) as exc:
            raise RuntimeError(f"上游不可达/超时: {exc}") from exc
        return self.parse_response_body(body)


class AnthropicAdapter(ProtocolAdapter):
    """Anthropic 原生适配器插槽 —— 未实现，待接入。

    原生差异（设计稿 §4.2，接入时按此实现，不可省略）：
    认证用 ``x-api-key`` + ``anthropic-version`` 请求头；系统提示词是顶层
    system 字段；工具调用是 assistant 轮次内有序的 tool_use 内容块，工具
    结果是 user 轮次内的 tool_result 块（含 is_error 标志）；max_tokens 必填；
    流式是具名 SSE 事件。
    """

    protocol = Protocol.ANTHROPIC

    def build_request_body(self, request: ModelRequest) -> dict[str, Any]:
        raise AdapterNotImplementedError(
            "Anthropic 原生适配器未实现，待接入：请勿用 OpenAI 兼容层冒充该协议")

    def parse_response_body(self, body: dict[str, Any]) -> ModelResponse:
        raise AdapterNotImplementedError(
            "Anthropic 原生适配器未实现，待接入：请勿用 OpenAI 兼容层冒充该协议")


class GeminiAdapter(ProtocolAdapter):
    """Gemini 原生适配器插槽 —— 未实现，待接入。

    原生差异（设计稿 §4.2，接入时按此实现，不可省略）：
    模型名在 URL 路径里而不在请求体；系统提示词是顶层 systemInstruction；
    Gemini 独有的按有害类别设阈值的安全设置只在原生适配器里处理。
    """

    protocol = Protocol.GEMINI

    def build_request_body(self, request: ModelRequest) -> dict[str, Any]:
        raise AdapterNotImplementedError(
            "Gemini 原生适配器未实现，待接入：请勿用 OpenAI 兼容层冒充该协议")

    def parse_response_body(self, body: dict[str, Any]) -> ModelResponse:
        raise AdapterNotImplementedError(
            "Gemini 原生适配器未实现，待接入：请勿用 OpenAI 兼容层冒充该协议")


_ADAPTERS: dict[Protocol, type[ProtocolAdapter]] = {
    Protocol.OPENAI_COMPATIBLE: OpenAICompatibleAdapter,
    Protocol.ANTHROPIC: AnthropicAdapter,
    Protocol.GEMINI: GeminiAdapter,
}


def adapter_for(provider: ProviderRecord, model: ModelRecord) -> ProtocolAdapter:
    """按 Provider 的协议选择实例化适配器（协议选择独立于模型名）。"""
    cls = _ADAPTERS.get(provider.protocol)
    if cls is None:
        raise ValueError(f"协议未实现或仅预留枚举位: {provider.protocol.value}")
    return cls(provider, model)
