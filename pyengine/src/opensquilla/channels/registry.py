"""Discovery-backed registry for gateway-managed channel entry models/builders."""

from __future__ import annotations

import importlib
import inspect
import pkgutil
from collections.abc import Callable
from dataclasses import dataclass
from functools import lru_cache
from importlib.metadata import entry_points
from typing import TYPE_CHECKING, Any, cast

import structlog
from pydantic import BaseModel

if TYPE_CHECKING:
    from opensquilla.channels.types import ManagedChannel

log = structlog.get_logger(__name__)

_COMMON_ENTRY_FIELDS = frozenset(
    {
        "name",
        "type",
        "enabled",
        "agent_id",
        "group_session_scope",
        "busy_input_mode",
        "dm_access",
        "allowed_senders",
    }
)
_INTERNAL = frozenset({
    "manager",
    "registry",
    "transports",
    "types",
    # Support modules, not channels. They used to be enumerated by discovery and
    # then silently dropped by `_discover_builtin` (no `*ChannelEntry` to bind to),
    # which made the discovery list useless as a registry census. Declaring them
    # here keeps `discover_channel_names()` == "things that may become channels".
    "admission",
    "approval_prompt",
    "artifact_delivery",
    "command_registry",
    "contract",
    "delivery_store",
    "stream_policy",
    "system_messages",
})
# Adapters that exist on disk but are intentionally hidden from
# auto-discovery. The implementation is kept for future first-class
# promotion; until then the runtime does not advertise them and there is
# no packaging extra installable for their third-party SDK.
#
# `terminal` / `websocket` join `msteams` for a different reason: `gateway/config.py`
# has no `*ChannelEntry` whose `type` default matches them, so `_resolve_entry_model`
# returned None and the adapter was dropped **without a word**. Listing them here
# states the gap instead of hiding it — promotion needs an entry model plus a
# consumer, not a re-export in `channels/__init__.py`.
_HIDDEN = frozenset({"msteams", "terminal", "websocket"})
_PLAIN_TEXT_MARKDOWN_HINT = (
    "This channel renders Markdown markers as literal text. Reply in plain text: "
    "avoid Markdown headings, bold/italic markers, tables, and fenced code unless "
    "the user explicitly asks for raw Markdown."
)
_REWRITTEN_MARKDOWN_HINT = (
    "This channel rewrites or strips Markdown markup before delivery, so headings, "
    "emphasis and code blocks do not survive as formatting. Reply in plain text "
    "and do not rely on Markdown structure to carry meaning."
)
_MIXED_MARKDOWN_HINT = (
    "This channel's reply paths disagree about Markdown: one path renders it and "
    "another delivers the characters literally, so the same message may look like "
    "markup to one reader and like formatting to another. Default to plain text."
)
_SLACK_MARKDOWN_HINT = (
    "This channel uses Slack's own mrkdwn dialect, not CommonMark: *bold*, "
    "_italic_, ~strike~, `code`, >quotes, bullet •, and <https://url|label> links. "
    "CommonMark '#' headings, '**bold**' and pipe tables arrive as literal "
    "characters, so never use them."
)
_FEISHU_MARKDOWN_HINT = (
    "This channel rewrites Markdown before sending: '#' headings, '**bold**' and "
    "`code` markers are stripped (the words stay), fenced code blocks lose their "
    "fences, '-' bullets become •, and links become 'text (url)'. Single-star "
    "*italic* and pipe tables are not converted and arrive as literal characters. "
    "Nothing renders as formatting, so write plain text and never rely on headings, "
    "emphasis, tables, or code blocks to carry meaning."
)
# Membership in the hint domain is **derived** from each adapter's
# `OUTBOUND_TEXT_RENDERING` declaration (validated by `channels/contract.py`
# against the 8 public vendor adapters) — this table only carries wording that
# differs from its class default, keyed by registry **type slug** (the value of a
# channel entry's `type`, which by construction equals the adapter module name).
#
# Keys are never user-chosen channel names: the engine only ever sees the name
# (`ToolContext.channel_kind` doubles as the per-channel tool-policy key), so a
# name-shaped lookup can never match and the hint silently stops being injected.
_MARKDOWN_RENDER_HINTS = {
    "slack": _SLACK_MARKDOWN_HINT,
    "feishu": _FEISHU_MARKDOWN_HINT,
}
_HINT_BY_RENDERING = {
    "verbatim": _PLAIN_TEXT_MARKDOWN_HINT,
    "rewritten": _REWRITTEN_MARKDOWN_HINT,
    "mixed": _MIXED_MARKDOWN_HINT,
}


@dataclass(frozen=True)
class ChannelRegistration:
    """Resolved config model plus adapter factory for one channel type."""

    type_name: str
    entry_model: type[BaseModel]
    build_channel: Callable[[BaseModel], ManagedChannel]


@lru_cache(maxsize=64)
def _declared_text_rendering(type_slug: str) -> str | None:
    """Read an adapter module's ``OUTBOUND_TEXT_RENDERING``, if it declares one.

    Only names `discover_channel_names()` already yields are imported, so a
    config-supplied type string can never pull an arbitrary module off the path.
    """
    if type_slug not in discover_channel_names():
        return None
    try:
        module = importlib.import_module(f"opensquilla.channels.{type_slug}")
    except ImportError:
        return None
    rendering = getattr(module, "OUTBOUND_TEXT_RENDERING", None)
    return rendering if isinstance(rendering, str) else None


def markdown_render_hint_for(type_name: str) -> str | None:
    """Return the prompt hint for channels that do not render the model's Markdown.

    Membership is derived from the adapter's own declaration, which keeps the
    claim next to the send path it describes instead of in a parallel list that
    rots. Adapters that declare nothing (support modules, hidden adapters,
    third-party registrations) get no instruction rather than a guessed one.
    """

    slug = str(type_name or "").strip().lower()
    if not slug:
        return None
    rendering = _declared_text_rendering(slug)
    if rendering is None or rendering == "markdown":
        return None
    return _MARKDOWN_RENDER_HINTS.get(slug) or _HINT_BY_RENDERING.get(rendering)


def channel_type_for_name(config: Any, name: str) -> str | None:
    """Resolve a configured channel's registry ``type`` from its ``name``.

    The engine only carries the channel *name*, while the hint table is keyed by
    *type*. Reading the already-parsed config entries (same accessor shape as
    ``gateway/rpc_channels.py``) keeps one source of truth instead of guessing
    from a name that a user typed by hand.
    """

    needle = str(name or "").strip().lower()
    if not needle or config is None:
        return None
    entries = getattr(getattr(config, "channels", None), "channels", None) or []
    for entry in entries:
        data = entry.model_dump(mode="python") if hasattr(entry, "model_dump") else entry
        if not isinstance(data, dict):
            continue
        if str(data.get("name") or "").strip().lower() == needle:
            channel_type = str(data.get("type") or "").strip().lower()
            return channel_type or None
    return None


def discover_channel_names() -> list[str]:
    """Return builtin channel module names that may contribute registrations."""
    import opensquilla.channels as pkg

    return [
        name
        for _, name, ispkg in pkgutil.iter_modules(pkg.__path__)
        if not ispkg
        and not name.startswith("_")
        and name not in _INTERNAL
        and name not in _HIDDEN
    ]


def parse_channel_entry(value: Any) -> BaseModel:
    """Validate a raw channel entry dict against the registered entry model."""
    if isinstance(value, BaseModel):
        channel_type = getattr(value, "type", None)
    elif isinstance(value, dict):
        channel_type = value.get("type")
    else:
        raise TypeError("channel entries must be dicts or pydantic models")

    if not isinstance(channel_type, str) or not channel_type:
        raise ValueError("channel entries require a non-empty string type")

    registration = get_channel_registration(channel_type)
    if registration is None:
        raise ValueError(f"unknown channel type: {channel_type}")

    if isinstance(value, registration.entry_model):
        return value
    return registration.entry_model.model_validate(value)


def build_managed_channel(entry: BaseModel) -> ManagedChannel | None:
    """Build a managed adapter instance for ``entry`` from the registry."""
    channel_type = getattr(entry, "type", None)
    if not isinstance(channel_type, str) or not channel_type:
        return None
    registration = get_channel_registration(channel_type)
    if registration is None:
        return None
    return registration.build_channel(entry)


def get_channel_registration(type_name: str) -> ChannelRegistration | None:
    """Look up a registration by channel type."""
    return discover_all().get(type_name)


@lru_cache(maxsize=1)
def discover_all() -> dict[str, ChannelRegistration]:
    """Return builtin registrations merged with external plugins."""
    builtin: dict[str, ChannelRegistration] = {}
    for module_name in discover_channel_names():
        try:
            registration = _discover_builtin(module_name)
        except ImportError as exc:
            log.warning("channel_registry.builtin_load_failed", module=module_name, error=str(exc))
            continue
        if registration is not None:
            builtin[registration.type_name] = registration

    external = discover_plugins()
    shadowed = set(external) & set(builtin)
    if shadowed:
        log.warning("channel_registry.plugin_shadowed", types=sorted(shadowed))

    return {**external, **builtin}


def discover_plugins() -> dict[str, ChannelRegistration]:
    """Discover external channel registrations from entry points."""
    plugins: dict[str, ChannelRegistration] = {}
    for ep in entry_points(group="opensquilla.channels"):
        try:
            registration = _coerce_registration(ep.load())
        except Exception as exc:
            log.warning("channel_registry.plugin_load_failed", name=ep.name, error=str(exc))
            continue
        if registration is not None:
            plugins[registration.type_name] = registration
    return plugins


def _coerce_registration(candidate: Any) -> ChannelRegistration | None:
    if isinstance(candidate, ChannelRegistration):
        return candidate
    if callable(candidate):
        built = candidate()
        if isinstance(built, ChannelRegistration):
            return built
    return None


def _discover_builtin(module_name: str) -> ChannelRegistration | None:
    module = importlib.import_module(f"opensquilla.channels.{module_name}")
    explicit = _coerce_registration(getattr(module, "CHANNEL_REGISTRATION", None))
    if explicit is not None:
        return explicit

    entry_model = _resolve_entry_model(module_name, module)
    channel_class = _resolve_local_class(module, "Channel")
    if entry_model is None or channel_class is None:
        return None

    custom_builder = getattr(module, "build_channel_from_entry", None)
    if callable(custom_builder):
        return ChannelRegistration(module_name, entry_model, custom_builder)

    config_class = _resolve_local_class(module, "ChannelConfig")
    return ChannelRegistration(
        module_name,
        entry_model,
        lambda entry: _build_generic_channel(
            channel_class=channel_class,
            entry=entry,
            config_class=config_class,
        ),
    )


def _resolve_entry_model(module_name: str, module: Any) -> type[BaseModel] | None:
    local = _resolve_local_class(module, "ChannelEntry")
    if local is not None and issubclass(local, BaseModel):
        return local

    gateway_config = importlib.import_module("opensquilla.gateway.config")
    for obj in vars(gateway_config).values():
        if (
            isinstance(obj, type)
            and issubclass(obj, BaseModel)
            and obj.__module__ == gateway_config.__name__
            and obj.__name__.endswith("ChannelEntry")
            and obj.model_fields.get("type") is not None
            and obj.model_fields["type"].default == module_name
        ):
            return obj
    return None


def _resolve_local_class(module: Any, suffix: str) -> type[Any] | None:
    for obj in vars(module).values():
        if (
            isinstance(obj, type)
            and obj.__module__ == module.__name__
            and obj.__name__.endswith(suffix)
        ):
            return obj
    return None


def _build_generic_channel(
    *,
    channel_class: type[Any],
    entry: BaseModel,
    config_class: type[Any] | None,
) -> ManagedChannel:
    data = entry.model_dump(exclude=cast(Any, _COMMON_ENTRY_FIELDS))
    signature = inspect.signature(channel_class)
    accepted = {
        name
        for name, param in signature.parameters.items()
        if param.kind in (inspect.Parameter.POSITIONAL_OR_KEYWORD, inspect.Parameter.KEYWORD_ONLY)
    }

    if config_class is not None and "config" in accepted:
        config_fields = getattr(config_class, "model_fields", {})
        config_kwargs = {key: value for key, value in data.items() if key in config_fields}
        if "name" in config_fields and hasattr(entry, "name"):
            config_kwargs["name"] = entry.name
        return cast("ManagedChannel", channel_class(config=config_class(**config_kwargs)))

    kwargs = {key: value for key, value in data.items() if key in accepted}
    return cast("ManagedChannel", channel_class(**kwargs))
