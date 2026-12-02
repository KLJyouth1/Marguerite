"""Ollama 客户端：仅暴露决策层需要的 logprobs 能力。"""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from typing import Any, Callable, Mapping, Optional

Transport = Callable[[str, Mapping[str, Any]], Mapping[str, Any]]

DEFAULT_BASE_URL: str = "http://127.0.0.1:11434"

#: num_predict=1 时 Ollama 会丢掉 logprobs（qwen3 必现，qwen2.5 不现），
#: 因此决策层固定要求 >= 2，低于该值直接报错而不是静默拿不到概率。
MIN_NUM_PREDICT: int = 2


class OllamaLogprobsError(RuntimeError):
    """logprobs 不可用（服务不可达、模型拒绝或参数不合法）。"""


def _urllib_transport(url: str, payload: Mapping[str, Any]) -> Mapping[str, Any]:
    """默认传输：POST {base_url}/api/chat。注入假传输即可离线测试。"""
    request = urllib.request.Request(
        url,
        data=json.dumps(dict(payload)).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=120) as response:
            body: Any = json.loads(response.read().decode("utf-8"))
    except urllib.error.URLError as error:
        raise OllamaLogprobsError(f"Ollama 不可达：{error}") from error
    if not isinstance(body, Mapping):
        raise OllamaLogprobsError("Ollama 响应不是 JSON 对象")
    return body


class OllamaClient:
    """最小 Ollama 客户端，只做一件事：拿首个候选 token 的 logprobs。

    ``transport`` 可注入（测试用假传输替换，不发真实网络请求）。
    """

    def __init__(
        self,
        base_url: str = DEFAULT_BASE_URL,
        transport: Optional[Transport] = None,
    ) -> None:
        self._endpoint = base_url.rstrip("/") + "/api/chat"
        self._transport = transport if transport is not None else _urllib_transport

    def chat_logprobs(
        self,
        model: str,
        prompt: str,
        num_predict: int = MIN_NUM_PREDICT,
    ) -> dict[str, Any]:
        """返回 ``{"content": str, "logprobs": [{"token": str, "logprob": float}]}``。"""
        if num_predict < MIN_NUM_PREDICT:
            raise OllamaLogprobsError(
                f"num_predict={num_predict} 会让 Ollama 丢掉 logprobs，"
                f"决策层要求 >= {MIN_NUM_PREDICT}"
            )
        payload: dict[str, Any] = {
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "stream": False,
            "options": {"num_predict": num_predict},
            "logprobs": num_predict,
        }
        body = dict(self._transport(self._endpoint, payload))
        message = body.get("message")
        if not isinstance(message, Mapping):
            raise OllamaLogprobsError("Ollama 响应缺少 message 字段")
        raw_logprobs = body.get("logprobs")
        logprobs: list[dict[str, Any]] = []
        if isinstance(raw_logprobs, list):
            logprobs = [item for item in raw_logprobs if isinstance(item, Mapping)]
        content = message.get("content", "")
        return {"content": str(content), "logprobs": [dict(item) for item in logprobs]}
