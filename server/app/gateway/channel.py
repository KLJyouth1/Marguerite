"""渠道插件契约。

一个渠道必须声明五件事，缺一不可：
1. 凭证来源（``credential_kind``：none / env / vault；BYOK 例外，凭证由请求头带入）；
2. 协议适配（``protocol`` 与 ``complete`` / ``stream`` 的实现）；
3. 能力声明（``capabilities``：流式、工具、视觉、上下文与最大输出）；
4. 健康探测（``probe``）；
5. 计费口径（``billing``：输入/输出/缓存命中单价，整数微单位/百万 token）。

内置只注册三种合法形态：``self_hosted``、``byok``、``licensed``。
第三方渠道通过 :func:`register_channel` 自行注册；``source_type`` 仍只接受这三个值。
"""
from __future__ import annotations

import json
import logging
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Any, AsyncIterator, ClassVar

SOURCE_TYPES = ("self_hosted", "byok", "licensed")
logger = logging.getLogger("marguerite.gateway")

DEFAULT_CAPABILITIES: dict[str, Any] = {
    "stream": True,
    "tools": True,
    "vision": False,
    "context_window": 32768,
    "max_output": 4096,
}

DEFAULT_PRICE: dict[str, Any] = {
    "currency": "CNY",
    "input_micros_per_mtok": 0,
    "output_micros_per_mtok": 0,
    "cached_input_micros_per_mtok": 0,
}


@dataclass(frozen=True)
class ModelSpec:
    public_id: str
    upstream_model: str
    version: str
    # 上游可能把声明名解析成另一个名字（实测 deepseek-chat → deepseek-flash）。
    # 这里显式登记「同一模型的可接受实际名」，身份校验只认声明集合；
    # 真实服务名仍会写进内部 usage 审计（对外身份另由 public_id 擦除）。
    upstream_aliases: tuple[str, ...] = ()
    display_name: str = ""
    capabilities: dict[str, Any] = field(default_factory=lambda: dict(DEFAULT_CAPABILITIES))
    price: dict[str, Any] = field(default_factory=lambda: dict(DEFAULT_PRICE))

    @classmethod
    def from_dict(cls, value: dict[str, Any]) -> "ModelSpec":
        capabilities = dict(DEFAULT_CAPABILITIES)
        capabilities.update(value.get("capabilities") or {})
        price = dict(DEFAULT_PRICE)
        price.update(value.get("price") or {})
        for key in ("input_micros_per_mtok", "output_micros_per_mtok", "cached_input_micros_per_mtok"):
            price[key] = int(price.get(key) or 0)
            if price[key] < 0:
                raise ValueError(f"{key} 不能为负")
        aliases = value.get("upstream_aliases") or []
        if not isinstance(aliases, (list, tuple)):
            raise ValueError("upstream_aliases 必须是数组")
        public_id = str(value["public_id"]).strip()
        display_name = str(value.get("display_name") or "").strip()
        return cls(
            public_id=public_id,
            upstream_model=str(value["upstream_model"]).strip(),
            version=str(value.get("version") or "").strip(),
            upstream_aliases=tuple(str(item).strip() for item in aliases if str(item).strip()),
            display_name=display_name,
            capabilities=capabilities,
            price=price,
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "public_id": self.public_id,
            "upstream_model": self.upstream_model,
            "version": self.version,
            "upstream_aliases": list(self.upstream_aliases),
            "display_name": self.display_name,
            "capabilities": self.capabilities,
            "price": self.price,
        }


@dataclass(frozen=True)
class ChannelConfig:
    id: str
    name: str
    kind: str
    provider: str
    source_type: str
    base_url: str
    credential_kind: str
    credential_ref: str
    credential_secret: str
    authorization_ref: str
    models: tuple[ModelSpec, ...]
    priority: int
    weight: int
    enabled: bool
    health: dict[str, Any]

    def model(self, public_id: str) -> ModelSpec | None:
        for model in self.models:
            if model.public_id == public_id:
                return model
        return None


@dataclass(frozen=True)
class SseEvent:
    event: str
    data: str
    payload: dict[str, Any] | None


class ChannelError(Exception):
    def __init__(self, status_code: int, code: str, message: str) -> None:
        super().__init__(message)
        self.status_code = status_code
        self.code = code
        self.message = message


class Channel(ABC):
    """渠道插件基类。子类至少实现 probe / complete / stream。"""

    kind: ClassVar[str] = ""
    source_type: ClassVar[str] = ""
    protocol: ClassVar[str] = "openai"

    def __init__(self, config: ChannelConfig) -> None:
        self.config = config

    # ---- 声明面 ----
    def identity(self, model: ModelSpec) -> dict[str, Any]:
        return {
            "provider": self.config.provider,
            "model": model.upstream_model,
            "version": model.version,
            "source_type": self.config.source_type,
        }

    def capabilities(self, model: ModelSpec) -> dict[str, Any]:
        return dict(model.capabilities)

    def billing(self, model: ModelSpec) -> dict[str, Any]:
        return dict(model.price)

    def validate(self) -> None:
        if self.config.source_type not in SOURCE_TYPES:
            raise ChannelError(422, "SOURCE_TYPE_INVALID", "渠道来源类型不合法，请联系运营方")
        if self.config.credential_kind not in {"none", "env", "vault"}:
            raise ChannelError(422, "CREDENTIAL_KIND_INVALID", "凭证类型只能是 none/env/vault")
        if not self.config.models:
            raise ChannelError(422, "MODELS_REQUIRED", "渠道至少声明一个模型")
        for model in self.config.models:
            if not model.public_id or not model.upstream_model or not model.version:
                raise ChannelError(422, "MODEL_FIELDS_REQUIRED", "模型的公开 ID、渠道声明与版本都不能为空")

    # ---- 凭证面 ----
    def resolve_credential(self, headers: dict[str, str]) -> str:
        if self.config.source_type == "byok":
            supplied = (headers.get("x-marguerite-upstream-key") or "").strip()
            if not supplied:
                raise ChannelError(401, "UPSTREAM_KEY_REQUIRED", "BYOK 渠道需要请求头 X-Marguerite-Upstream-Key")
            return supplied
        if self.config.credential_kind == "none":
            return ""
        if self.config.credential_kind == "env":
            import os

            value = os.environ.get(self.config.credential_ref, "").strip()
            if not value:
                logger.warning("upstream credential env missing: %s", self.config.credential_ref)
                # 环境变量名常含供应商名，不能返回给非管理员。
                raise ChannelError(500, "UPSTREAM_ENV_MISSING", "上游凭证未配置，请联系运营方")
            return value
        if self.config.credential_kind == "vault":
            from .secrets import open_sealed

            value = open_sealed(self.config.credential_secret).strip()
            if not value:
                raise ChannelError(500, "UPSTREAM_SECRET_EMPTY", "vault 凭证为空")
            return value
        raise ChannelError(500, "CREDENTIAL_KIND_INVALID", "未知凭证类型")

    # ---- 运行面 ----
    @abstractmethod
    async def probe(self) -> dict[str, Any]:
        """返回 {ok, status, latency_ms, checked_at_ms, detail}。"""

    @abstractmethod
    async def complete(
        self, payload: dict[str, Any], model: ModelSpec, headers: dict[str, str]
    ) -> dict[str, Any]:
        """非流式调用，返回上游 JSON。"""

    @abstractmethod
    def stream(
        self, payload: dict[str, Any], model: ModelSpec, headers: dict[str, str]
    ) -> AsyncIterator[SseEvent]:
        """流式调用，逐事件返回；调用方负责再编码为 SSE。"""


_REGISTRY: dict[str, type[Channel]] = {}


def register_channel(channel_cls: type[Channel]) -> type[Channel]:
    """注册渠道插件。第三方在应用启动时调用即可。"""
    kind = getattr(channel_cls, "kind", "")
    if not kind:
        raise ValueError("渠道插件必须有非空 kind")
    _REGISTRY[kind] = channel_cls
    return channel_cls


def channel_class(kind: str) -> type[Channel]:
    if kind not in _REGISTRY:
        raise ChannelError(422, "CHANNEL_KIND_UNKNOWN", "渠道类型未注册，请联系运营方")
    return _REGISTRY[kind]


def registered_kinds() -> list[str]:
    return sorted(_REGISTRY)


def build_channel(config: ChannelConfig) -> Channel:
    return channel_class(config.kind)(config)


def same_model(expected: str, actual: str) -> bool:
    """严格但不滑稽的模型身份比较：只允许大小写/下划线/服务商前缀差异。"""

    def normalize(value: str) -> str:
        text = str(value or "").strip().lower()
        if "/" in text:
            text = text.rsplit("/", 1)[-1]
        return text.replace("_", "-")

    return normalize(expected) == normalize(actual)


def parse_payload(data: str) -> dict[str, Any] | None:
    try:
        parsed = json.loads(data)
    except (TypeError, ValueError):
        return None
    return parsed if isinstance(parsed, dict) else None


async def iter_sse(lines: AsyncIterator[str]) -> AsyncIterator[SseEvent]:
    event_name = ""
    data_lines: list[str] = []
    async for line in lines:
        if line.startswith("event:"):
            event_name = line[6:].strip()
        elif line.startswith("data:"):
            data_lines.append(line[5:].strip())
        elif line == "":
            if event_name or data_lines:
                data = "\n".join(data_lines)
                yield SseEvent(event_name, data, parse_payload(data))
            event_name = ""
            data_lines = []
    if event_name or data_lines:
        data = "\n".join(data_lines)
        yield SseEvent(event_name, data, parse_payload(data))


def format_sse(event: SseEvent) -> str:
    parts: list[str] = []
    if event.event:
        parts.append(f"event: {event.event}")
    for line in (event.data.splitlines() or [""]):
        parts.append(f"data: {line}")
    return "\n".join(parts) + "\n\n"
