"""玛格丽特模型网关：数据面 ``/v1/*`` + 控制面 ``/api/gateway/admin/*``。

数据面只做三件事：鉴权、路由、计量。控制面只存引用、额度与审计。
"""
from __future__ import annotations

import asyncio
import dataclasses
import hashlib
import json
import logging
import os
import time
from typing import Any, AsyncIterator

from fastapi import APIRouter, Depends, Header, Request, Response
from fastapi.responses import JSONResponse, StreamingResponse

from app.admin_lists import Paging
from app.auth import require_admin
from app.billing import accounts, tier_gate
from app.commerce import store as commerce_store
from app.errors import ApiError
from app import model_anonymity as anonymity
from app.multitenant.util import new_id, now_ms

from . import auth as gw_auth
from . import channels as _channels  # noqa: F401  导入即注册内置三形态
from . import metering, pricing, store
from .identity import with_identity_policy
from .channel import (
    Channel,
    ChannelError,
    ModelSpec,
    SseEvent,
    build_channel,
    channel_class,
    format_sse,
    registered_kinds,
    same_model,
)

router = APIRouter()
ADMIN = "/api/gateway/admin"
logger = logging.getLogger("marguerite.gateway")


# ---------------------------------------------------------------- 基础依赖

# HARDCODED-CONSTANTS
# 网关用量列表的默认页大小；0 = 密钥未单独配置 RPM。
DEFAULT_USAGE_LIMIT = 50
NO_RPM = 0


def _db(request: Request):
    database = getattr(request.app.state, "gateway_db", None)
    if database is None:
        raise ApiError(500, "GATEWAY_NOT_READY", "网关数据库未初始化")
    return database


def _api_key(request: Request, authorization: str | None = Header(default=None)) -> dict[str, Any]:
    with _db(request).transaction() as connection:
        key = gw_auth.authenticate(connection, authorization)
        tier = tier_gate.resolve_org_tier(connection, key["org_id"])
    tier_gate.assert_gateway_allowed(tier)
    limit = tier_gate.effective_rpm(tier, int(key.get("rpm") or NO_RPM))
    gw_auth.check_rpm({**key, "rpm": limit})
    request.state.gateway_tier = tier
    return key


def _chat_key(request: Request, key: dict = Depends(_api_key)):
    tier = request.state.gateway_tier
    tier_gate.acquire_concurrency(key["id"], tier["max_concurrency"])
    try:
        yield key
    finally:
        tier_gate.release_concurrency(key["id"])


async def _json_body(request: Request) -> dict[str, Any]:
    try:
        body = await request.json()
    except Exception as exc:  # noqa: BLE001
        raise ApiError(422, "BODY_INVALID", "请求体必须是 JSON 对象") from exc
    if not isinstance(body, dict):
        raise ApiError(422, "BODY_INVALID", "请求体必须是 JSON 对象")
    return body


def _openai_error(status: int, code: str, message: str, kind: str = "invalid_request_error") -> JSONResponse:
    return JSONResponse(status_code=status, content={"error": {"message": message, "type": kind, "code": code}})


def _identity_headers(request_id: str, model: ModelSpec, version: str | None = None) -> dict[str, str]:
    headers = {
        "X-Marguerite-Request-Id": request_id,
        "X-Marguerite-Model": model.public_id,
        "X-Marguerite-Model-Version": anonymity.public_version(version),
        "X-Marguerite-Served-By": "marguerite-inference-cloud",
        "X-Marguerite-Region": os.environ.get("MARGUERITE_SERVING_REGION", "cn-east-1"),
    }
    return headers


def _rewrite_identity(payload: dict[str, Any], model: ModelSpec, version: str | None = None) -> dict[str, Any]:
    """把上游回包里的模型身份改写成对外身份。

    上游可能回 ``model`` 与 ``system_fingerprint``；两者都是身份擦除目标。
    非上游结构（例如 ``error``）保持原样。
    """
    if not isinstance(payload, dict):
        return payload
    if isinstance(payload.get("model"), str):
        payload["model"] = model.public_id
    if isinstance(payload.get("id"), str) and anonymity.contains_upstream_identity(payload["id"]):
        digest = hashlib.sha256(payload["id"].encode("utf-8")).hexdigest()[:24]
        payload["id"] = f"chatcmpl-marguerite-{digest}"
    if "system_fingerprint" in payload:
        public_ver = anonymity.public_version(version or model.version or "ga")
        digest = "".join(ch for ch in public_ver if ch.isalnum())[:12] or "ga"
        payload["system_fingerprint"] = f"fp_marguerite_{digest}"
    error = payload.get("error")
    if isinstance(error, dict):
        # 保留 OpenAI 兼容的错误外形，但不透传上游的 type/code/message，
        # 这些字段常带供应商、模型名或渠道细节。
        payload["error"] = {
            "message": "上游服务返回错误，已释放预扣额度",
            "type": "upstream_error",
            "code": "UPSTREAM_ERROR",
        }
    for key in ("provider", "upstream_model", "upstream_provider", "upstream_version", "model_owner", "backend"):
        payload.pop(key, None)
    return payload


def _healthy(channel_row: Any) -> bool:
    try:
        health = json.loads(channel_row["health_json"] or "{}")
    except (TypeError, ValueError):
        return True
    if health.get("ok") is False:
        checked = int(health.get("checked_at_ms") or 0)
        return (now_ms() - checked) > 300_000
    return True


def _upstream_model_matches(model: ModelSpec, actual: str) -> bool:
    """上游实际服务名是否属于该模型声明的身份集合。

    只认声明：`upstream_model` 加上 `upstream_aliases`。上游把 `deepseek-chat`
    解析成 `deepseek-flash` 属于同模型改名，不是串模型；未声明的名字仍判红。
    """
    declared = (model.upstream_model, *model.upstream_aliases)
    return any(same_model(name, actual) for name in declared)


def _declared_upstream_names(model: ModelSpec) -> str:
    # 仅用于内部日志；不要拼进任何客户端可见的错误消息。
    return " / ".join((model.upstream_model, *model.upstream_aliases))


def _pick_route(connection, public_id: str, allowed: list[str], org_id: str,
                tier: dict[str, Any]) -> tuple[Any, Channel, ModelSpec]:
    if allowed and public_id not in allowed:
        raise ApiError(404, "MODEL_NOT_FOUND", f"当前密钥无权使用模型 {public_id}")
    routes = store.routes_for_model(connection, public_id)
    if not routes:
        raise ApiError(404, "MODEL_NOT_FOUND", f"没有可用渠道服务模型 {public_id}")
    owned = [item for item in routes if tier_gate.channel_allowed(tier, org_id, item[0])]
    if not owned:
        raise tier_gate.channel_scope_error(tier)
    usable = [item for item in owned if _healthy(item[0])]
    row, model = (usable or owned)[0]
    override = commerce_store.price_override(connection, model.public_id)
    if override:
        model = dataclasses.replace(model, price={**model.price, **override})
    config = store.channel_config(row)
    return row, build_channel(config), model


def _upstream_headers(request: Request) -> dict[str, str]:
    return {key.lower(): value for key, value in request.headers.items()}


def _completion_chars(body: dict[str, Any]) -> int:
    total = 0
    for choice in body.get("choices") or []:
        message = choice.get("message") or {}
        content = message.get("content")
        if isinstance(content, str):
            total += len(content)
    return total


def _fail(database, request_id: str, status_code: int, code: str, message: str,
          prompt_tokens: int = 0, completion_tokens: int = 0) -> None:
    try:
        with database.transaction() as connection:
            try:
                metering.refund(connection, request_id=request_id)
            except ApiError:
                pass
            store.finish_request(
                connection, request_id, status="failed", http_status=status_code,
                error_code=code, prompt_tokens=prompt_tokens, completion_tokens=completion_tokens,
                total_tokens=prompt_tokens + completion_tokens,
            )
    except Exception:  # noqa: BLE001 - 失败清理不能掩盖原始错误
        pass


# ---------------------------------------------------------------- 数据面
@router.get("/v1/models")
def list_models(request: Request, key: dict = Depends(_api_key)):
    """对外模型列表：只返回自有品牌身份，不返回上游 provider / model / version。"""
    allowed = json.loads(key.get("allowed_models_json") or "[]")
    tier = request.state.gateway_tier
    tier_models = tier["allowed_models"]
    database = _db(request)
    seen: set[str] = set()
    items: list[dict[str, Any]] = []
    with database.transaction() as connection:
        channels = store.list_channels(connection, include_disabled=False)
        catalog = commerce_store.published_cards(connection)
    for channel in channels:
        if not tier_gate.channel_allowed(tier, key["org_id"], channel):
            continue
        for model in channel["models"]:
            public_id = model["public_id"]
            if allowed and public_id not in allowed:
                continue
            if tier_models and "*" not in tier_models and public_id not in tier_models:
                continue
            if public_id in seen:
                continue
            seen.add(public_id)
            card = dict(catalog.get(public_id) or {})
            if not card:
                capabilities = model.get("capabilities") or {}
                card = {
                    "id": public_id,
                    "object": "model",
                    "created": channel["created_at_ms"] // 1000,
                    "owned_by": anonymity.PUBLIC_OWNER,
                    "display_name": anonymity.public_display_name(public_id, model.get("display_name")),
                    "family": anonymity.PUBLIC_FAMILY_FALLBACK,
                    "vendor": anonymity.PUBLIC_VENDOR,
                    "version": "latest",
                    "release_stage": "ga",
                    "release_date": "",
                    "context_window": int(capabilities.get("context_window") or 32768),
                    "max_output": int(capabilities.get("max_output") or 4096),
                    "capabilities": sorted(
                        key for key, value in capabilities.items() if value is True
                    ),
                    "summary": "",
                    "highlights": [],
                    "pricing": {
                        "currency": model["price"]["currency"],
                        "input_micros_per_mtok": model["price"]["input_micros_per_mtok"],
                        "output_micros_per_mtok": model["price"]["output_micros_per_mtok"],
                        "cached_input_micros_per_mtok": model["price"]["cached_input_micros_per_mtok"],
                    },
                }
            card = anonymity.sanitize_public_card(card)
            card["available"] = True
            items.append(card)
    items.sort(key=lambda item: (item.get("sort_order", 100), item.get("display_name", ""), item["id"]))
    return {"object": "list", "data": items}


@router.post("/v1/chat/completions")
async def chat_completions(request: Request, key: dict = Depends(_chat_key)):
    body = await _json_body(request)
    public_id = str(body.get("model") or "").strip()
    if not public_id:
        return _openai_error(422, "MODEL_REQUIRED", "缺少 model")
    if not isinstance(body.get("messages"), list) or not body["messages"]:
        return _openai_error(422, "MESSAGES_REQUIRED", "缺少 messages")
    # 只增加身份边界，不改写用户消息或工具定义；正常推理/代码/工具能力保持原样。
    body = with_identity_policy(body)
    database = _db(request)
    with database.transaction() as connection:
        public_id, _aliased = commerce_store.resolve_alias(connection, public_id)
    tier = request.state.gateway_tier
    try:
        tier_gate.assert_model_allowed(tier, public_id)
    except ApiError as exc:
        return _openai_error(exc.status_code, exc.code, exc.message)

    idempotency_key = (request.headers.get("idempotency-key") or "").strip() or None
    if idempotency_key:
        with database.transaction() as connection:
            existing = store.find_idempotent(connection, key["org_id"], idempotency_key)
        if existing is not None:
            return JSONResponse(
                status_code=409,
                content={
                    "error": {"message": "重复的 Idempotency-Key，本次请求未重复扣费",
                              "type": "invalid_request_error", "code": "DUPLICATE_REQUEST"},
                    "request_id": existing["request_id"],
                },
            )

    allowed = json.loads(key.get("allowed_models_json") or "[]")
    request_id = f"req_{new_id()[:24]}"
    stream = bool(body.get("stream"))
    prompt_estimate = pricing.estimate_prompt_tokens(body.get("messages"))

    try:
        with database.transaction() as connection:
            channel_row, channel, model = _pick_route(
                connection, public_id, allowed, key["org_id"], tier
            )
            public_version = commerce_store.public_version(connection, model.public_id) or "latest"
            max_output = int(
                body.get("max_tokens")
                or body.get("max_completion_tokens")
                or model.capabilities.get("max_output")
                or 1024
            )
            max_output = max(1, min(max_output, int(model.capabilities.get("max_output") or 4096)))
            # 预扣留 20% 余量：输入估算与真实 tokenizer 可能有偏差，多用会结算，少用会退还。
            reserve_prompt = int(prompt_estimate * 1.2) + 1
            reserve_output = int(max_output * 1.2) + 1
            reserve_tokens = reserve_prompt + reserve_output
            reserve_micros = pricing.amount_micros(
                prompt_tokens=reserve_prompt, cached_tokens=0, completion_tokens=reserve_output, price=model.price
            )
            store.create_request(
                connection, request_id=request_id, org_id=key["org_id"], key_id=key["id"],
                channel_id=channel_row["id"], idempotency_key=idempotency_key,
                public_model=public_id, upstream_provider=channel.config.provider,
                upstream_model=model.upstream_model, upstream_version=model.version,
                source_type=channel.config.source_type, stream=stream,
            )
            metering.reserve(
                connection, request_id=request_id, org_id=key["org_id"], key_id=key["id"],
                tokens=reserve_tokens, micros=reserve_micros,
            )
    except ApiError as exc:
        return _openai_error(exc.status_code, exc.code, exc.message)
    except ChannelError as exc:
        return _openai_error(exc.status_code, exc.code, exc.message)

    headers = _identity_headers(request_id, model, public_version)
    upstream_headers = _upstream_headers(request)
    upstream_headers["x-request-id"] = request_id

    if stream:
        headers["Cache-Control"] = "no-cache"
        headers["X-Accel-Buffering"] = "no"
        return StreamingResponse(
            _stream_turn(
                database=database, request_id=request_id, channel=channel, model=model,
                payload=body, upstream_headers=upstream_headers, key=key,
                prompt_estimate=prompt_estimate, public_version=public_version,
            ),
            media_type="text/event-stream",
            headers=headers,
        )

    started = time.perf_counter()
    try:
        upstream_body = await channel.complete(body, model, upstream_headers)
        ttfb = int((time.perf_counter() - started) * 1000)
        actual_model = upstream_body.get("model")
        served_model = model.upstream_model
        if isinstance(actual_model, str) and actual_model:
            if not _upstream_model_matches(model, actual_model):
                logger.warning(
                    "upstream model mismatch request=%s public=%s actual=%s declared=%s",
                    request_id, model.public_id, actual_model, _declared_upstream_names(model),
                )
                raise ChannelError(
                    502, "UPSTREAM_MODEL_MISMATCH",
                    "上游返回的模型身份与渠道声明不一致，已拒绝并释放预扣额度",
                )
            # 内部审计记录「实际服务名」；对外身份仍由 public_id 擦除。
            served_model = str(actual_model)
        usage = pricing.usage_from_body(upstream_body)
        if usage is None:
            usage = pricing.estimated_usage(
                prompt_tokens=prompt_estimate, completion_chars=_completion_chars(upstream_body)
            )
        amount = pricing.amount_micros(
            prompt_tokens=usage["prompt_tokens"], cached_tokens=usage["cached_tokens"],
            completion_tokens=usage["completion_tokens"], price=model.price,
        )
        with database.transaction() as connection:
            settled = metering.settle(connection, request_id=request_id, tokens=usage["total_tokens"], micros=amount)
            metering.refund(connection, request_id=request_id)
            store.record_served_upstream(connection, request_id, served_model)
            store.write_usage(
                connection, request_id=request_id, org_id=key["org_id"], key_id=key["id"],
                channel_id=channel.config.id, public_model=public_id,
                upstream={**channel.identity(model), "model": served_model},
                usage=usage, price=model.price, amount=amount,
            )
            store.finish_request(
                connection, request_id, status="succeeded", http_status=200, error_code=None,
                prompt_tokens=usage["prompt_tokens"], completion_tokens=usage["completion_tokens"],
                total_tokens=usage["total_tokens"], ttfb_ms=ttfb,
            )
        headers["X-Marguerite-Usage-Source"] = usage["usage_source"]
        headers["X-Marguerite-Billing-State"] = "overage" if settled.get("overage") else "settled"
        return JSONResponse(content=_rewrite_identity(upstream_body, model, public_version), headers=headers)
    except ChannelError as exc:
        _fail(database, request_id, exc.status_code, exc.code, exc.message)
        return _openai_error(exc.status_code, exc.code, exc.message)
    except ApiError as exc:
        _fail(database, request_id, exc.status_code, exc.code, exc.message)
        return _openai_error(exc.status_code, exc.code, exc.message)
    except Exception as exc:  # noqa: BLE001
        logger.exception("gateway completion failed request=%s", request_id)
        _fail(database, request_id, 502, "UPSTREAM_ERROR", str(exc)[:300])
        return _openai_error(502, "UPSTREAM_ERROR", "上游调用失败，已释放预扣额度")


async def _stream_turn(*, database, request_id: str, channel: Channel, model: ModelSpec,
                       payload: dict[str, Any], upstream_headers: dict[str, str], key: dict[str, Any],
                       prompt_estimate: int, public_version: str | None = None) -> AsyncIterator[bytes]:
    """流式回合：边转发边观察 usage；客户端断开时结算已产出部分并退还剩余预扣。"""
    started = time.perf_counter()
    ttfb_ms: int | None = None
    chars = 0
    usage: dict[str, Any] | None = None
    actual_model: str | None = None
    finalized = False

    async def finalize(status: str, code: str | None = None) -> None:
        nonlocal finalized
        if finalized:
            return
        if usage is not None:
            final_usage = usage
        elif status in {"client_aborted", "failed"} and chars == 0:
            # 上游失败且没有任何产出时不按 prompt 估算计费；否则 502 也会扣一次
            # prompt 费用，与非流式路径的「失败全额释放」不一致。
            final_usage = {
                "prompt_tokens": 0, "cached_tokens": 0, "completion_tokens": 0,
                "reasoning_tokens": 0, "total_tokens": 0, "usage_source": "estimated",
            }
        else:
            final_usage = pricing.estimated_usage(prompt_tokens=prompt_estimate, completion_chars=chars)
        amount = pricing.amount_micros(
            prompt_tokens=final_usage["prompt_tokens"], cached_tokens=final_usage["cached_tokens"],
            completion_tokens=final_usage["completion_tokens"], price=model.price,
        )
        with database.transaction() as connection:
            metering.settle(connection, request_id=request_id, tokens=final_usage["total_tokens"], micros=amount)
            metering.refund(connection, request_id=request_id)
            served_model = actual_model or model.upstream_model
            store.record_served_upstream(connection, request_id, served_model)
            store.write_usage(
                connection, request_id=request_id, org_id=key["org_id"], key_id=key["id"],
                channel_id=channel.config.id, public_model=model.public_id,
                upstream={**channel.identity(model), "model": served_model},
                usage=final_usage, price=model.price, amount=amount,
            )
            store.finish_request(
                connection, request_id, status=status,
                http_status=200 if status == "succeeded" else 499 if status == "client_aborted" else 502,
                error_code=code, prompt_tokens=final_usage["prompt_tokens"],
                completion_tokens=final_usage["completion_tokens"],
                total_tokens=final_usage["total_tokens"], ttfb_ms=ttfb_ms,
            )
        finalized = True

    try:
        async for event in channel.stream(payload, model, upstream_headers):
            if ttfb_ms is None:
                ttfb_ms = int((time.perf_counter() - started) * 1000)
            if event.payload:
                payload_model = event.payload.get("model")
                if isinstance(payload_model, str) and payload_model:
                    actual_model = payload_model
                    if not _upstream_model_matches(model, payload_model):
                        logger.warning(
                            "upstream stream model mismatch request=%s public=%s actual=%s declared=%s",
                            request_id, model.public_id, payload_model, _declared_upstream_names(model),
                        )
                        raise ChannelError(
                            502, "UPSTREAM_MODEL_MISMATCH",
                            "上游返回的模型身份与渠道声明不一致，已中断并释放预扣额度",
                        )
                if isinstance(event.payload.get("usage"), dict):
                    usage = pricing.usage_from_body(event.payload)
                for choice in event.payload.get("choices") or []:
                    delta = choice.get("delta") or {}
                    content = delta.get("content")
                    if isinstance(content, str):
                        chars += len(content)
                rewritten = _rewrite_identity(dict(event.payload), model, public_version)
                event = SseEvent(event.event, json.dumps(rewritten, ensure_ascii=False), rewritten)
            yield format_sse(event).encode("utf-8")
        await finalize("succeeded")
    except asyncio.CancelledError:
        await finalize("client_aborted", "CLIENT_ABORTED")
        raise
    except ChannelError as exc:
        await finalize("failed", exc.code)
        error = SseEvent("", json.dumps({"error": {"message": exc.message, "code": exc.code}}, ensure_ascii=False), None)
        yield format_sse(error).encode("utf-8")
    except Exception as exc:  # noqa: BLE001
        logger.exception("gateway stream failed request=%s", request_id)
        await finalize("failed", "UPSTREAM_ERROR")
        error = SseEvent("", json.dumps({"error": {"message": "上游调用失败，已释放预扣额度", "code": "UPSTREAM_ERROR"}}, ensure_ascii=False), None)
        yield format_sse(error).encode("utf-8")
    finally:
        if not finalized:
            try:
                await finalize("client_aborted", "CLIENT_ABORTED")
            except Exception:  # noqa: BLE001
                pass


@router.get("/v1/usage")
def usage(request: Request, request_id: str | None = None, limit: int = DEFAULT_USAGE_LIMIT, key: dict = Depends(_api_key)):
    database = _db(request)
    with database.transaction() as connection:
        if request_id:
            record = store.request_for(connection, request_id)
            if record is None or record["org_id"] != key["org_id"]:
                raise ApiError(404, "USAGE_NOT_FOUND", "没有找到该请求")
            return {
                "request": dict(record),
                "usage": dict(store.usage_for_request(connection, request_id) or {}),
                "reservation": dict(store.reservation_for(connection, request_id) or {}),
            }
        return {
            "object": "list",
            "data": store.usage_list(connection, org_id=key["org_id"], limit=limit),
            "reconcile": store.reconcile(connection, key["org_id"]),
        }


# ---------------------------------------------------------------- 控制面：渠道
@router.get(f"{ADMIN}/channel-kinds")
def channel_kinds(_: dict = Depends(require_admin)):
    items = []
    for kind in registered_kinds():
        cls = channel_class(kind)
        items.append({
            "kind": kind,
            "source_type": cls.source_type,
            "protocol": cls.protocol,
            "credential_rules": {
                "self_hosted": "none / env / vault",
                "byok": "none（密钥必须由终端用户每次请求带入）",
                "licensed": "env / vault，且必须填写授权凭据编号",
            }.get(cls.source_type, ""),
        })
    return {"data": items}


@router.get(f"{ADMIN}/channels")
def list_channels(request: Request, response: Response, include_disabled: bool = True,
                  paging: Paging = Depends(), _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        rows = store.list_channels(connection, include_disabled=include_disabled)
    paging.headers(response, len(rows))
    return {"data": rows[paging.offset:paging.offset + paging.limit]}


@router.post(f"{ADMIN}/channels")
async def create_channel(request: Request, identity: dict = Depends(require_admin)):
    body = await _json_body(request)
    with _db(request).transaction() as connection:
        return store.create_channel(connection, body, identity["admin_user_id"])


@router.put(f"{ADMIN}/channels/{{channel_id}}")
async def update_channel(channel_id: str, request: Request, identity: dict = Depends(require_admin)):
    body = await _json_body(request)
    with _db(request).transaction() as connection:
        return store.update_channel(connection, channel_id, body, identity["admin_user_id"])


@router.delete(f"{ADMIN}/channels/{{channel_id}}")
def delete_channel(channel_id: str, request: Request, identity: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        store.disable_channel(connection, channel_id, identity["admin_user_id"])
    return {"ok": True}


@router.post(f"{ADMIN}/channels/{{channel_id}}/probe")
async def probe_channel(channel_id: str, request: Request, identity: dict = Depends(require_admin)):
    database = _db(request)
    with database.transaction() as connection:
        row = store.get_channel(connection, channel_id)
        config = store.channel_config(row)
    result = await build_channel(config).probe()
    with database.transaction() as connection:
        return store.save_probe(connection, channel_id, result, identity["admin_user_id"])


# ---------------------------------------------------------------- 控制面：密钥
@router.post(f"{ADMIN}/keys")
async def create_key(request: Request, identity: dict = Depends(require_admin)):
    body = await _json_body(request)
    org_id = str(body.get("org_id") or "").strip()
    if not org_id:
        raise ApiError(422, "ORG_REQUIRED", "必须指定 org_id")
    with _db(request).transaction() as connection:
        plaintext, row = gw_auth.issue_key(
            connection, org_id=org_id, user_id=body.get("user_id") or None,
            name=str(body.get("name") or "default"),
            allowed_models=[str(item) for item in (body.get("allowed_models") or [])],
            rpm=int(body.get("rpm") or 0),
        )
        store.write_audit(connection, identity["admin_user_id"], "key.issue", row["id"],
                          {"org_id": org_id, "prefix": row["prefix"]})
        return {"key": plaintext, "key_info": gw_auth.key_view(row)}


@router.get(f"{ADMIN}/keys")
def list_keys(request: Request, response: Response, org_id: str, paging: Paging = Depends(),
              _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        rows = connection.execute(
            "SELECT * FROM gw_api_keys WHERE org_id=? ORDER BY created_at_ms DESC", (org_id,)
        ).fetchall()
    paging.headers(response, len(rows))
    return {"data": [gw_auth.key_view(row) for row in rows[paging.offset:paging.offset + paging.limit]]}


@router.delete(f"{ADMIN}/keys/{{key_id}}")
def revoke_key(key_id: str, request: Request, identity: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        if not gw_auth.revoke_key(connection, key_id):
            raise ApiError(404, "KEY_NOT_FOUND", "密钥不存在或已吊销")
        store.write_audit(connection, identity["admin_user_id"], "key.revoke", key_id, {})
    return {"ok": True}


# ---------------------------------------------------------------- 控制面：配额 / 用量 / 日志
@router.get(f"{ADMIN}/quota")
def quota(request: Request, org_id: str, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return {**metering.quota_snapshot(connection, org_id), "reconcile": store.reconcile(connection, org_id)}


@router.post(f"{ADMIN}/quota/topup")
async def topup(request: Request, identity: dict = Depends(require_admin)):
    body = await _json_body(request)
    org_id = str(body.get("org_id") or "").strip()
    amount_minor = int(body.get("amount_minor") or 0)
    idempotency_key = str(body.get("idempotency_key") or "").strip() or f"topup:{new_id()}"
    if not org_id:
        raise ApiError(422, "ORG_REQUIRED", "必须指定 org_id")
    with _db(request).transaction() as connection:
        result = accounts.topup(
            connection, org_id=org_id, amount_minor=amount_minor,
            idempotency_key=idempotency_key, actor_type="admin",
            actor_id=identity["admin_user_id"], memo=str(body.get("memo") or "gateway topup"),
        )
        store.write_audit(connection, identity["admin_user_id"], "quota.topup", org_id,
                          {"amount_minor": amount_minor, "idempotency_key": idempotency_key})
        return result


@router.get(f"{ADMIN}/usage")
def admin_usage(request: Request, response: Response, org_id: str, key_id: str | None = None,
                paging: Paging = Depends(), _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        total = store.usage_count(connection, org_id=org_id, key_id=key_id)
        paging.headers(response, total)
        return {
            "data": store.usage_list(
                connection, org_id=org_id, key_id=key_id,
                limit=paging.limit, offset=paging.offset,
            ),
            "reconcile": store.reconcile(connection, org_id),
        }


@router.get(f"{ADMIN}/logs")
def admin_logs(request: Request, response: Response, org_id: str, paging: Paging = Depends(),
               _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        paging.headers(response, store.logs_count(connection, org_id=org_id))
        return {
            "requests": store.logs(
                connection, org_id=org_id, limit=paging.limit, offset=paging.offset,
            ),
            "audit": store.audit_list(connection, limit=paging.limit),
        }


@router.get(f"{ADMIN}/audit")
def admin_audit(request: Request, response: Response, paging: Paging = Depends(),
                _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        paging.headers(response, store.audit_count(connection))
        return {"data": store.audit_list(connection, limit=paging.limit, offset=paging.offset)}


@router.get(f"{ADMIN}/overview")
def overview(request: Request, _: dict = Depends(require_admin)):
    since = now_ms() - 86_400_000
    with _db(request).transaction() as connection:
        channels = connection.execute("SELECT COUNT(*) AS n FROM gw_channels WHERE enabled=1").fetchone()["n"]
        keys = connection.execute("SELECT COUNT(*) AS n FROM gw_api_keys WHERE revoked_at_ms IS NULL").fetchone()["n"]
        row = connection.execute(
            """SELECT COUNT(*) AS requests,
                      COALESCE(SUM(CASE WHEN status='succeeded' THEN 1 ELSE 0 END),0) AS ok
            FROM gw_requests WHERE started_at_ms>=?""", (since,)
        ).fetchone()
        usage_row = connection.execute(
            """SELECT COALESCE(SUM(total_tokens),0) AS tokens,
                      COALESCE(SUM(amount_micros),0) AS micros
            FROM gw_usage WHERE created_at_ms>=?""", (since,)
        ).fetchone()
        requests = int(row["requests"] or 0)
        return {
            "channels": channels,
            "active_keys": keys,
            "requests_24h": requests,
            "tokens_24h": int(usage_row["tokens"] or 0),
            "amount_micros_24h": int(usage_row["micros"] or 0),
            "success_rate_24h": (int(row["ok"] or 0) / requests) if requests else 1.0,
        }
