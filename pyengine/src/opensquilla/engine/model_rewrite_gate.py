"""Squilla router 的模型 id 改写闸门。

路由会把本轮的执行模型从「配置的主模型」改写成「命中档位的模型」
（``apply_squilla_router`` 写 ``ctx.model``），随后把实际执行的模型镜像进
``routed_model`` 遥测（``apply_model_override`` 与失败回退后的 realign）。
如果档位写的 id 目标 provider 根本不提供，改写的直接后果就是每个请求 400。

规则只有一条，三处写点共用同一实现：

    目标 provider 的 ``GET /models`` 清单里有该 id  -> 允许改写
    清单里没有                                    -> 不改写，保持原值，记 rewrite_rejected
    清单取不到（无凭证 / 网络失败 / 解析失败 / 尚未缓存） -> 不改写，保持原值，同样记

「取不到就不改」是刻意的 fail-closed：宁可不省这一档的钱，也不发一个必然 400 的 id。

清单缓存
--------
进程级 ``(provider, base_url)`` -> 清单元数据，TTL 见 :data:`LISTING_TTL_SECONDS`
（300 秒）。成功与失败共用同一 TTL：provider 挂掉时每 5 分钟只探一次，而不是每条
消息打一次 ``/models`` 把 429/限流放大。

异步写点（``apply_squilla_router``）先 ``await ensure_listing(...)`` 把清单预热；
同步写点（``apply_model_override``、``_realign_routed_model_after_fallback``）只查
缓存——同步路径不能发网络请求，缓存冷即按「取不到」处理并记录，这正是上述规则。
"""

from __future__ import annotations

import asyncio
import inspect
import threading
import time
from dataclasses import dataclass
from typing import Any, Literal

import structlog

log = structlog.get_logger(__name__)

# 清单缓存有效期（秒）。成功/失败同 TTL，理由见模块 docstring。
LISTING_TTL_SECONDS = 300.0

# 单次 /models 请求的硬超时（秒）：路由热路径上的探测不能拖住整轮对话。
FETCH_TIMEOUT_SECONDS = 5.0

CatalogStatus = Literal["present", "absent", "unavailable"]


@dataclass(frozen=True)
class CatalogLookup:
    """一次清单查询的结果（不含任何凭证）。"""

    status: CatalogStatus
    ids: frozenset[str]
    source: str
    detail: str = ""


@dataclass(frozen=True)
class RewriteDecision:
    """是否允许把 ``original`` 改写成 ``attempted``。"""

    allowed: bool
    status: CatalogStatus
    reason: str
    source: str
    original: str
    attempted: str
    provider: str


@dataclass(frozen=True)
class _CachedListing:
    available: bool
    ids: frozenset[str]
    source: str
    detail: str
    expires_at: float


_lock = threading.Lock()
_cache: dict[tuple[str, str], _CachedListing] = {}


def endpoint_key(provider: str, base_url: str) -> tuple[str, str]:
    """归一化 ``(provider, base_url)``：小写、去尾斜杠，便于跨调用点命中同一缓存。"""
    return (
        str(provider or "").strip().lower(),
        str(base_url or "").strip().lower().rstrip("/"),
    )


def normalize_model_id(model_id: str) -> str:
    return str(model_id or "").strip().lower()


def reset_cache() -> None:
    """清空进程级缓存（测试与 provider 配置热切换时使用）。"""
    with _lock:
        _cache.clear()


def _fresh(entry: _CachedListing | None, now: float) -> bool:
    return entry is not None and entry.expires_at > now


def _store(
    key: tuple[str, str],
    *,
    available: bool,
    ids: frozenset[str],
    source: str,
    detail: str = "",
) -> CatalogLookup:
    entry = _CachedListing(
        available=available,
        ids=ids,
        source=source,
        detail=detail,
        expires_at=time.monotonic() + LISTING_TTL_SECONDS,
    )
    with _lock:
        _cache[key] = entry
        # 同一 provider 的清单同时登记一份 provider 级索引：同步写点手上常常只有
        # provider id、没有 base_url（``_realign_routed_model_after_fallback`` 的
        # current_config 可能不带 endpoint），没有这条索引就会一律按「取不到」拒绝。
        if key[1]:
            _cache[(key[0], "")] = entry
    return CatalogLookup(
        status="unavailable" if not available else "present",
        ids=ids,
        source=source,
        detail=detail,
    )


def _cached(key: tuple[str, str]) -> _CachedListing | None:
    now = time.monotonic()
    with _lock:
        entry = _cache.get(key)
        if _fresh(entry, now):
            return entry
    return None


def lookup(provider: str, model_id: str, *, base_url: str = "") -> CatalogLookup:
    """同步查缓存，绝不发网络请求。

    ``base_url`` 为空时取该 provider 最近一次成功/失败缓存（同一进程里 provider 的
    endpoint 通常只有一个）。没有可用缓存即 ``unavailable``。
    """
    provider_l, base_l = endpoint_key(provider, base_url)
    if not provider_l:
        return CatalogLookup("unavailable", frozenset(), "none", "missing_provider")
    now = time.monotonic()
    with _lock:
        exact = _cache.get((provider_l, base_l))
        if not _fresh(exact, now):
            # 精确 endpoint 未命中时退到该 provider 的最近清单（provider 级索引）。
            exact = _cache.get((provider_l, ""))
        entry = exact if _fresh(exact, now) else None
    if entry is None:
        return CatalogLookup("unavailable", frozenset(), "none", "cache_miss")
    if not entry.available:
        return CatalogLookup("unavailable", frozenset(), entry.source, entry.detail)
    model_l = normalize_model_id(model_id)
    if _in_listing(model_l, entry.ids):
        return CatalogLookup("present", entry.ids, entry.source)
    return CatalogLookup("absent", entry.ids, entry.source)


def _in_listing(model_l: str, ids: frozenset[str]) -> bool:
    """精确匹配；带 provider 前缀的 id 允许用裸 id 命中裸 id 行。

    例如配置写 ``deepseek/deepseek-v4-flash``、清单只列 ``deepseek-v4-flash`` 时算命中；
    反向（配置裸 id、清单只有带前缀行）不算——那需要照抄清单里的完整 id。
    """
    if not model_l:
        return False
    if model_l in ids:
        return True
    if "/" in model_l:
        return model_l.rsplit("/", 1)[-1] in ids
    return False


def decide(
    *,
    provider: str,
    model_id: str,
    original: str,
    base_url: str = "",
) -> RewriteDecision:
    """判断 ``original`` -> ``model_id`` 这次改写是否允许（只查缓存）。"""
    original_l = normalize_model_id(original)
    attempted_l = normalize_model_id(model_id)
    common = {
        "original": str(original or ""),
        "attempted": str(model_id or ""),
        "provider": str(provider or "").strip().lower(),
    }
    if not attempted_l or attempted_l == original_l:
        return RewriteDecision(
            True,
            "present",
            "no_rewrite",
            "not_queried",
            **common,
        )
    if not common["provider"]:
        # 没有目标 provider 就没有可核对的清单：这不是「取不到」，不做改写判断，
        # 交给 selector 自己解析默认部署（生产配置里 llm.provider 总是有值）。
        return RewriteDecision(
            True,
            "unavailable",
            "no_target_provider",
            "not_queried",
            **common,
        )
    found = lookup(provider, model_id, base_url=base_url)
    if found.status == "present":
        return RewriteDecision(True, "present", "in_catalog", found.source, **common)
    if found.status == "absent":
        return RewriteDecision(False, "absent", "model_not_in_catalog", found.source, **common)
    return RewriteDecision(
        False,
        "unavailable",
        "catalog_unavailable",
        found.source or "none",
        **common,
    )


def record_rejection(turn_metadata: dict[str, Any], decision: RewriteDecision) -> dict[str, Any]:
    """把被拒的改写写进 turn metadata（并打一条 warning）。

    ``original`` / ``attempted`` / ``reason`` / ``catalog_source`` 四项是排查的最小集：
    能一眼看出原本要发什么、被改成什么、为什么没改、依据是哪份清单。
    """
    entry = {
        "original": decision.original,
        "attempted": decision.attempted,
        "reason": decision.reason,
        "catalog_source": decision.source,
        "catalog_status": decision.status,
        "provider": decision.provider,
    }
    turn_metadata["model_rewrite_rejected"] = entry
    turn_metadata.setdefault("model_rewrite_rejections", []).append(entry)
    log.warning("model.rewrite.rejected", **entry)
    return entry


def gate_and_record(
    *,
    turn_metadata: dict[str, Any],
    provider: str,
    model_id: str,
    original: str,
    base_url: str = "",
) -> str:
    """返回允许写出的模型 id：允许则 ``model_id``，否则保持 ``original``。

    同步写点统一走这里；异步写点先 ``await ensure_listing(...)`` 预热再调用。
    """
    decision = decide(
        provider=provider,
        model_id=model_id,
        original=original,
        base_url=base_url,
    )
    if decision.allowed:
        return model_id
    record_rejection(turn_metadata, decision)
    return original


# ---------------------------------------------------------------------------
# 清单获取（仅在异步写点/预热时调用）
# ---------------------------------------------------------------------------


def _resolve(config: Any, provider: str, model: str, session_key: str) -> Any:
    """解析目标部署；失败返回 None（调用方按「取不到」处理）。"""
    if config is None:
        return None
    try:
        from opensquilla.provider.deployment import resolve_provider_deployment

        from .selector_override import acquire_profile_credential

        return resolve_provider_deployment(
            config,
            provider,
            model,
            session_key=session_key,
            replay_provider_state=False,
            credential_pool_acquirer=acquire_profile_credential,
        )
    except Exception:  # noqa: BLE001 - 解析失败等价于清单取不到
        return None


def _model_id_of(row: Any) -> str:
    value = getattr(row, "model_id", None)
    if value is None and isinstance(row, dict):
        value = row.get("id") or row.get("model_id")
    return normalize_model_id(str(value or ""))


async def _collect_models(provider_obj: Any) -> list[Any]:
    list_models = provider_obj.list_models
    try:
        strict = "raise_on_error" in inspect.signature(list_models).parameters
    except (TypeError, ValueError):
        strict = False
    if strict:
        return await list_models(raise_on_error=True)
    return await list_models()


async def _fetch_listing(
    provider: str,
    model: str,
    resolution: Any,
) -> tuple[frozenset[str], str]:
    """真正发一次 ``/models``；测试通过替换本函数注入清单。"""
    provider_config = getattr(resolution, "provider_config", None)
    if provider_config is None:
        raise RuntimeError("deployment_unresolved")
    from opensquilla.provider.selector import build_provider_from_config

    built = build_provider_from_config(provider_config)
    rows = await asyncio.wait_for(
        _collect_models(built),
        timeout=FETCH_TIMEOUT_SECONDS,
    )
    ids = frozenset(filter(None, (_model_id_of(row) for row in rows or [])))
    return ids, f"GET /models [{provider}]"


async def ensure_listing(
    *,
    config: Any,
    provider: str,
    model: str,
    session_key: str = "",
    base_url: str = "",
) -> CatalogLookup:
    """确保 ``(provider, base_url)`` 的清单在缓存里（TTL 内直接复用）。"""
    provider_l = str(provider or "").strip().lower()
    if not provider_l:
        return CatalogLookup("unavailable", frozenset(), "none", "missing_provider")

    if not base_url and _cached((provider_l, "")) is not None:
        # 缓存已热时不必再解析部署（解析会读 profile / 环境变量，属每条消息的固定开销）。
        return lookup(provider_l, model)

    resolution = None
    if not base_url:
        resolution = _resolve(config, provider_l, model, session_key)
        provider_config = getattr(resolution, "provider_config", None)
        base_url = str(getattr(provider_config, "base_url", "") or "")

    key = endpoint_key(provider_l, base_url)
    if _cached(key) is not None or _cached((provider_l, "")) is not None:
        return lookup(provider_l, model, base_url=base_url)

    if resolution is not None and not getattr(resolution, "ready", False):
        return _store(
            key,
            available=False,
            ids=frozenset(),
            source=f"deployment:{getattr(resolution, 'reason', 'unready')}",
            detail=f"deployment:{getattr(resolution, 'reason', 'unready')}",
        )

    try:
        ids, source = await _fetch_listing(provider_l, model, resolution)
    except Exception as exc:  # noqa: BLE001 - 取不到就不改写，绝不抛出
        return _store(
            key,
            available=False,
            ids=frozenset(),
            source="GET /models [failed]",
            detail=type(exc).__name__,
        )

    if not ids:
        return _store(
            key,
            available=False,
            ids=frozenset(),
            source=f"{source} [empty]",
            detail="empty_listing",
        )

    _store(key, available=True, ids=ids, source=source)
    return lookup(provider_l, model, base_url=base_url)
