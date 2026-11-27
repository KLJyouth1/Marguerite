"""内置渠道形态：自托管开源权重、BYOK、企业授权渠道。

三种形态共用 OpenAI 兼容协议实现，差异只在「凭证从哪里来」与「允许的 source_type」。
协议本身允许插件替换：第三方可以注册自己的 Channel 子类（例如 Anthropic Messages）。
"""
from __future__ import annotations

import logging
import time
from typing import Any, AsyncIterator

import httpx

from .channel import Channel, ChannelError, ModelSpec, SseEvent, iter_sse, register_channel

logger = logging.getLogger("marguerite.gateway")

# HARDCODED-CONSTANTS
# 上游探测/转发的超时预算：探测要短，转发要长；connect 单独给。
PROBE_TIMEOUT_SECONDS = 8.0
PROBE_CONNECT_SECONDS = 4.0
FORWARD_TIMEOUT_SECONDS = 300.0
FORWARD_CONNECT_SECONDS = 15.0
MS_PER_SECOND = 1000

# 上游转发一律 trust_env=False：base_url 由运营方显式配置，不应静默继承宿主
# HTTP_PROXY/ALL_PROXY/NO_PROXY（既可能把上游凭证泄给环境代理，也会因畸形 NO_PROXY
# 触发 httpx 0.28.1 的 IPv6 代理挂载解析缺陷而构造即崩）。代理须显式声明，不走环境。
UPSTREAM_TRUST_ENV = False


def _join(base_url: str, path: str) -> str:
    base = base_url.rstrip("/")
    if base.endswith("/v1"):
        return base + path
    return base + "/v1" + path


class OpenAICompatibleChannel(Channel):
    """最常用的协议适配：请求/响应/流式都按 OpenAI 规范。"""

    def _headers(self, credential: str, stream: bool) -> dict[str, str]:
        headers = {"Content-Type": "application/json", "Accept": "text/event-stream" if stream else "application/json"}
        if credential:
            headers["Authorization"] = f"Bearer {credential}"
        return headers

    async def probe(self) -> dict[str, Any]:
        if self.config.source_type == "byok":
            return {
                "ok": None,
                "status": 0,
                "latency_ms": 0,
                "checked_at_ms": int(time.time() * 1000),
                "detail": "BYOK 凭证由终端用户请求头带入，后台不做无凭证探测",
            }
        started = time.perf_counter()
        try:
            credential = self.resolve_credential({})
            async with httpx.AsyncClient(timeout=httpx.Timeout(PROBE_TIMEOUT_SECONDS, connect=PROBE_CONNECT_SECONDS), trust_env=UPSTREAM_TRUST_ENV) as client:
                response = await client.get(_join(self.config.base_url, "/models"), headers=self._headers(credential, False))
            latency = int((time.perf_counter() - started) * MS_PER_SECOND)
            return {
                "ok": response.status_code == 200,
                "status": response.status_code,
                "latency_ms": latency,
                "checked_at_ms": int(time.time() * 1000),
                "detail": "" if response.status_code == 200 else response.text[:200],
            }
        except Exception as exc:  # noqa: BLE001 - 探测失败要转成健康事实
            latency = int((time.perf_counter() - started) * MS_PER_SECOND)
            return {
                "ok": False,
                "status": 0,
                "latency_ms": latency,
                "checked_at_ms": int(time.time() * 1000),
                "detail": str(exc)[:200],
            }

    def _payload(self, payload: dict[str, Any], model: ModelSpec) -> dict[str, Any]:
        forwarded = dict(payload)
        forwarded["model"] = model.upstream_model
        return forwarded

    async def complete(
        self, payload: dict[str, Any], model: ModelSpec, headers: dict[str, str]
    ) -> dict[str, Any]:
        credential = self.resolve_credential(headers)
        request_headers = self._headers(credential, False)
        if headers.get("x-request-id"):
            request_headers["X-Request-Id"] = headers["x-request-id"]
        async with httpx.AsyncClient(timeout=httpx.Timeout(FORWARD_TIMEOUT_SECONDS, connect=FORWARD_CONNECT_SECONDS), trust_env=UPSTREAM_TRUST_ENV) as client:
            response = await client.post(
                _join(self.config.base_url, "/chat/completions"),
                json=self._payload(payload, model),
                headers=request_headers,
            )
        if response.status_code != 200:
            logger.warning("upstream completion HTTP %s: %s", response.status_code, response.text[:300])
            raise ChannelError(
                502 if response.status_code >= 500 else response.status_code,
                "UPSTREAM_HTTP_ERROR",
                f"上游服务返回 HTTP {response.status_code}，请求未完成，预扣额度已释放",
            )
        try:
            body = response.json()
        except ValueError as exc:
            raise ChannelError(502, "UPSTREAM_BAD_JSON", "上游返回的不是 JSON") from exc
        if not isinstance(body, dict):
            raise ChannelError(502, "UPSTREAM_BAD_SHAPE", "上游响应结构异常")
        return body

    async def stream(
        self, payload: dict[str, Any], model: ModelSpec, headers: dict[str, str]
    ) -> AsyncIterator[SseEvent]:
        credential = self.resolve_credential(headers)
        request_headers = self._headers(credential, True)
        if headers.get("x-request-id"):
            request_headers["X-Request-Id"] = headers["x-request-id"]
        async with httpx.AsyncClient(timeout=httpx.Timeout(FORWARD_TIMEOUT_SECONDS, connect=FORWARD_CONNECT_SECONDS), trust_env=UPSTREAM_TRUST_ENV) as client:
            async with client.stream(
                "POST",
                _join(self.config.base_url, "/chat/completions"),
                json=self._payload(payload, model),
                headers=request_headers,
            ) as response:
                if response.status_code != 200:
                    raw = (await response.aread()).decode("utf-8", "replace")[:300]
                    logger.warning("upstream stream HTTP %s: %s", response.status_code, raw)
                    raise ChannelError(
                        502 if response.status_code >= 500 else response.status_code,
                        "UPSTREAM_HTTP_ERROR",
                        f"上游服务返回 HTTP {response.status_code}，请求未完成，预扣额度已释放",
                    )
                async for event in iter_sse(response.aiter_lines()):
                    yield event


@register_channel
class SelfHostedChannel(OpenAICompatibleChannel):
    """自托管开源权重（vLLM / Ollama / llama.cpp 等）。"""

    kind = "openai_self_hosted"
    source_type = "self_hosted"

    def validate(self) -> None:
        super().validate()
        if self.config.credential_kind == "vault" and not self.config.credential_secret:
            raise ChannelError(422, "CREDENTIAL_REQUIRED", "vault 形态必须提供凭证密文")
        if self.config.credential_kind == "env" and not self.config.credential_ref:
            raise ChannelError(422, "CREDENTIAL_REF_REQUIRED", "env 形态必须提供环境变量名")


@register_channel
class ByokChannel(OpenAICompatibleChannel):
    """终端用户自带密钥。平台不保存、不转存、不记录该密钥。"""

    kind = "openai_byok"
    source_type = "byok"

    def validate(self) -> None:
        super().validate()
        if self.config.credential_kind != "none" or self.config.credential_secret:
            raise ChannelError(
                422,
                "BYOK_CREDENTIAL_FORBIDDEN",
                "BYOK 渠道不得保存任何上游凭证，密钥必须由终端用户每次请求带入",
            )


@register_channel
class LicensedChannel(OpenAICompatibleChannel):
    """企业授权渠道：凭证由运营方填入，授权凭据（合同号/授权书编号）必须留存。"""

    kind = "openai_licensed"
    source_type = "licensed"

    def validate(self) -> None:
        super().validate()
        if self.config.credential_kind not in {"env", "vault"}:
            raise ChannelError(422, "LICENSED_CREDENTIAL_REQUIRED", "授权渠道必须使用 env 或 vault 凭证")
        if self.config.credential_kind == "vault" and not self.config.credential_secret:
            raise ChannelError(422, "CREDENTIAL_REQUIRED", "vault 形态必须提供凭证密文")
        if self.config.credential_kind == "env" and not self.config.credential_ref:
            raise ChannelError(422, "CREDENTIAL_REF_REQUIRED", "env 形态必须提供环境变量名")
        if not self.config.authorization_ref:
            raise ChannelError(
                422,
                "AUTHORIZATION_REF_REQUIRED",
                "企业授权渠道必须填写授权凭据编号（合同号/授权书编号），否则无法证明可转售权利",
            )
