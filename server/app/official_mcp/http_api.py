"""FastAPI HTTP 接线：MCP JSON-RPC、申请、Key 管理与一次性领取。

主会话应通过 ``create_router`` 注入数据库、身份解析、CSRF/写权限校验和
SMTP sender；本模块不在 main.py 注册，也不读取既有会话私钥。默认 resolver
fail-closed，避免在未接真实 identity 时把请求误当匿名或管理员。
"""

from __future__ import annotations

import logging
import time
from typing import Any, Callable, Mapping

from fastapi import APIRouter, Request, Response
from fastapi.responses import JSONResponse

from app.multitenant.util import new_id, now_ms

from . import applications as app_service
from . import claims as claim_service
from .errors import HTTP_UNPROCESSABLE_ENTITY, MCPError
from .keys import (
    authenticate,
    check_rpm,
    list_keys,
    pause_key,
    require_admin,
    resume_key,
    revoke_key,
    rotate_key,
    safe_request_id,
    update_key_policy,
    write_audit,
)
from .protocol import (
    INVALID_REQUEST,
    MAX_BATCH_SIZE,
    ToolRegistry,
    builtin_tools,
    dispatch_message,
    error_response,
    parse_request_body,
    preflight_message,
)

DEFAULT_MAX_BODY_BYTES = 1024 * 1024
DEFAULT_RPM = 60
DEFAULT_ENDPOINT = "/api/mcp/v1"
MILLISECONDS_PER_SECOND = 1000
logger = logging.getLogger(__name__)

IdentityResolver = Callable[[Request], Any]
CsrfValidator = Callable[[Request, Any], Any]
EmailVerified = Callable[[Any], bool]
ClaimCipherProvider = Callable[[], Any]
SenderProvider = Callable[[], Any]


def _json_error(exc: MCPError) -> JSONResponse:
    headers = {}
    if exc.extra.get("www_authenticate"):
        headers["WWW-Authenticate"] = str(exc.extra["www_authenticate"])
    if exc.extra.get("retry_after"):
        headers["Retry-After"] = str(exc.extra["retry_after"])
    body = {"ok": False, "code": exc.code, "error": exc.message}
    if exc.extra:
        body["details"] = {key: value for key, value in exc.extra.items()
                           if key not in {"www_authenticate", "retry_after"}}
    return JSONResponse(status_code=exc.status_code, content=body, headers=headers)


def _db(request: Request):
    provider = getattr(request.app.state, "mcp_db_provider", None)
    if provider is None:
        # 与主会话现有 app.state.gateway_db 对齐，但仅作为显式配置后的回退。
        provider = lambda req: getattr(req.app.state, "gateway_db", None)  # noqa: E731
    database = provider(request) if callable(provider) else provider
    if database is None:
        raise MCPError(503, "MCP_DATABASE_UNAVAILABLE", "MCP 数据库尚未接入")
    return database


def _identity(request: Request) -> Any:
    resolver = getattr(request.app.state, "mcp_identity_resolver", None)
    if resolver is None:
        raise MCPError(503, "MCP_IDENTITY_NOT_CONFIGURED", "用户身份解析尚未接入")
    return resolver(request)


def _verify_writable(request: Request, identity: Any) -> None:
    validator = getattr(request.app.state, "mcp_csrf_validator", None)
    if validator is not None:
        validator(request, identity)


def _is_same_identity(left: Any, right: Any) -> bool:
    return left is right or left == right


def _admin_identity(request: Request) -> Any:
    """解析平台管理员，兼容主会话现有 admin session/MFA。

    普通站点用户的组织角色不算平台管理员。测试或独立部署可注入
    ``mcp_admin_identity_resolver``；未注入时只读现有 ``lookup_admin_identity``。
    """
    user_identity: Any = None
    user_error: Exception | None = None
    try:
        user_identity = _identity(request)
    except Exception as exc:
        status_code = getattr(exc, "status_code", None)
        if status_code != 401:
            raise
        user_error = exc
    from .keys import is_admin

    if user_identity is not None and is_admin(user_identity):
        return user_identity
    resolver = getattr(request.app.state, "mcp_admin_identity_resolver", None)
    if callable(resolver):
        admin = resolver(request)
        if admin is not None and is_admin(admin):
            return admin
    else:
        try:
            from app.auth import lookup_admin_identity

            admin = lookup_admin_identity(request)
        except Exception:
            admin = None
        if admin is not None and admin.get("mfa_verified") is True and is_admin(admin):
            return admin
    if user_identity is not None:
        require_admin(user_identity)
    if user_error is not None:
        raise user_error
    raise MCPError(403, "ADMIN_REQUIRED", "需要管理员或审核员权限")


def _admin_actor_and_user(request: Request) -> tuple[Any, Any]:
    """返回 (管理员 actor, 可选前台 actor)，供审核与 CSRF 分流。"""
    user_identity = None
    try:
        user_identity = _identity(request)
    except Exception:
        pass
    return _admin_identity(request), user_identity


def _verify_admin_writable(request: Request, admin_identity: Any, user_identity: Any = None) -> None:
    if user_identity is not None and _is_same_identity(admin_identity, user_identity):
        _verify_writable(request, user_identity)
        return
    validator = getattr(request.app.state, "mcp_admin_csrf_validator", None)
    if validator is not None:
        validator(request, admin_identity)
        return
    # 复用既有后台 MFA + X-Admin-CSRF 校验，不接受普通用户会话替代。
    from app.auth import require_admin as require_platform_admin

    require_platform_admin(request)


def _is_email_verified(request: Request, identity: Any) -> bool:
    checker = getattr(request.app.state, "mcp_email_verified", None)
    if checker is not None:
        return bool(checker(identity))
    if isinstance(identity, Mapping):
        if identity.get("email_verified") is True:
            return True
        user = identity.get("user")
        if isinstance(user, Mapping):
            return user.get("email_verified_at_ms") is not None or user.get("email_verified") is True
    return False


def _user_id(identity: Any) -> str:
    if isinstance(identity, Mapping):
        value = identity.get("user_id")
        user = identity.get("user")
        if not value and isinstance(user, Mapping):
            value = user.get("id")
        if value:
            return str(value)
        if identity.get("id") and not identity.get("admin_user_id"):
            return str(identity["id"])
    elif isinstance(identity, str) and identity:
        return identity
    raise MCPError(401, "UNAUTHORIZED", "需要登录")


def _org_id(identity: Any) -> str | None:
    if isinstance(identity, Mapping):
        value = identity.get("org_id")
        if value:
            return str(value)
        user = identity.get("user")
        if isinstance(user, Mapping) and user.get("org_id"):
            return str(user["org_id"])
        memberships = identity.get("memberships")
        if isinstance(memberships, list) and memberships:
            first = memberships[0]
            if isinstance(first, Mapping) and first.get("org_id"):
                return str(first["org_id"])
    return None


def _email(identity: Any) -> str:
    if isinstance(identity, Mapping):
        value = identity.get("email")
        user = identity.get("user")
        if not value and isinstance(user, Mapping):
            value = user.get("email")
        if value:
            return str(value)
    raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "EMAIL_REQUIRED", "当前账号没有可用邮箱")


def _claim_cipher(request: Request, *, required: bool = True) -> Any:
    provider = getattr(request.app.state, "mcp_claim_cipher", None)
    try:
        cipher = provider() if callable(provider) else provider
    except MCPError as exc:
        if not required and exc.code == "MCP_CLAIM_CIPHER_NOT_CONFIGURED":
            # 无领取加密时仍允许网页当场显示一次 Key，但绝不创建明文领取记录。
            return None
        raise
    if cipher is None and required:
        raise MCPError(503, "MCP_CLAIM_CIPHER_NOT_CONFIGURED", "一次性领取加密尚未配置")
    return cipher


def _sender(request: Request) -> Any:
    provider = getattr(request.app.state, "mcp_email_sender", None)
    sender = provider() if callable(provider) else provider
    if sender is None:
        raise MCPError(503, "MCP_EMAIL_SENDER_NOT_CONFIGURED", "邮件发送尚未接入")
    return sender


def _setting(request: Request, name: str, default: Any) -> Any:
    return getattr(request.app.state, name, default)


def _try_deliver_claim_email(request: Request, result: Mapping[str, Any], *, user_id: str) -> None:
    """新 Key 的 claim 邮件失败不得回滚已提交申请；失败必须落库并可见。"""
    claim = result.get("claim") or {}
    claim_token = claim.get("token")
    if not claim_token or not _setting(request, "mcp_auto_email", False):
        return
    try:
        with _db(request).transaction() as connection:
            claim_service.deliver_claim_email(
                connection, claim["id"],
                sender=_sender(request), endpoint=_setting(request, "mcp_endpoint", ""),
                claim_base_url=_setting(request, "mcp_claim_base_url", ""),
                docs_url=_setting(request, "mcp_docs_url", ""), token=claim_token,
            )
    except Exception as exc:
        code = getattr(exc, "code", None) or "CLAIM_EMAIL_TRIGGER_FAILED"
        logger.error("official_mcp claim email trigger failed code=%s", code)
        try:
            with _db(request).transaction() as connection:
                row = claim_service.get_claim_row(connection, claim["id"])
                if row["delivery_status"] != "failed":
                    connection.execute(
                        "UPDATE mcp_claim_tokens SET delivery_status='failed',"
                        "last_error_code=?,updated_at_ms=? WHERE id=?",
                        (str(code)[:80], now_ms(), claim["id"]),
                    )
                    write_audit(
                        connection, action="claim.email.send", result="failed",
                        application_id=result["application"]["id"],
                        user_id=user_id, key_id=result["key_info"]["id"],
                        detail={"claim_id": claim["id"], "error_code": str(code)[:80]},
                    )
        except Exception:
            logger.exception("official_mcp claim email failure audit unavailable")


def _safe_audit(database: Any, **kwargs: Any) -> None:
    """审计失败要可见；不把异常文本（可能含 SQL/参数）写入应用日志。"""
    try:
        with database.transaction() as connection:
            write_audit(connection, **kwargs)
    except Exception as exc:
        logger.error("official_mcp audit unavailable action=%s exception=%s",
                     kwargs.get("action"), type(exc).__name__)


def create_router(
    *,
    prefix: str = DEFAULT_ENDPOINT,
    registry: ToolRegistry | None = None,
    max_body_bytes: int = DEFAULT_MAX_BODY_BYTES,
) -> APIRouter:
    """创建独立 router；调用方可在 include_router 时再加鉴权中间件。"""
    if max_body_bytes < 1024:
        raise ValueError("max_body_bytes 不能小于 1024")
    tools = registry or builtin_tools()
    router = APIRouter(prefix=prefix, tags=["official-mcp"])

    @router.post("")
    @router.post("/")
    async def mcp_endpoint(request: Request):
        started = time.perf_counter()
        request_id = safe_request_id(request.headers.get("x-request-id"))
        key: dict[str, Any] | None = None
        database = _db(request)
        body = await request.body()
        if len(body) > max_body_bytes:
            raise MCPError(413, "REQUEST_TOO_LARGE", f"请求体不能超过 {max_body_bytes} 字节")
        try:
            with database.connection() as connection:
                key = authenticate(connection, request.headers.get("authorization"))
                connection.execute(
                    "INSERT INTO mcp_key_audit(id,key_id,application_id,user_id,org_id,action,"
                    "request_id,result,http_status,created_at_ms) "
                    "VALUES(?,?,?,?,?,'mcp.request',?,'accepted',200,?)",
                    (
                        __import__("uuid").uuid4().hex, key["id"], key["application_id"],
                        key["user_id"], key.get("org_id"), request_id,
                        __import__("app.multitenant.util", fromlist=["now_ms"]).now_ms(),
                    ),
                )
        except MCPError as exc:
            # 无效/超限请求不能依赖已认证 key，但仍记录 request_id/状态，不记录 Authorization。
            try:
                with database.transaction() as connection:
                    write_audit(
                        connection, action="mcp.auth", result="rejected",
                        key_id=(key or {}).get("id"), request_id=request_id,
                        http_status=exc.status_code,
                        detail={"code": exc.code},
                    )
            except Exception as audit_exc:
                # 审计故障不能把 401/429 洗成 200，但必须在服务日志中可见。
                logger.error("official_mcp auth audit unavailable request_id=%s exception=%s",
                             request_id, type(audit_exc).__name__)
            return _json_error(exc)

        payload, parse_error = parse_request_body(body)
        if parse_error is not None:
            return JSONResponse(status_code=400, content=parse_error)
        messages = payload if isinstance(payload, list) else [payload]
        # 每个 HTTP 请求最多 10 条；RPM 按实际消息数预占，避免批量绕过限流。
        try:
            for _ in messages:
                check_rpm(key)
        except MCPError as exc:
            _safe_audit(database, action="mcp.rate_limit", result="rejected", key=key,
                        request_id=request_id, http_status=exc.status_code,
                        detail={"code": exc.code})
            return _json_error(exc)

        responses: list[dict[str, Any]] = []
        status = 200
        try:
            for message in messages:
                preflight_message(message, tools, key or {})
        except MCPError as exc:
            status = exc.status_code
            rpc_id = message.get("id") if isinstance(message, Mapping) else None
            _safe_audit(database, action="mcp.call", result="rejected", key=key,
                        request_id=request_id, http_status=status,
                        tool_name=(message.get("params") or {}).get("name")
                        if isinstance(message, Mapping) and isinstance(message.get("params"), Mapping)
                        else None,
                        detail={"code": exc.code})
            rpc_error = error_response(
                rpc_id, INVALID_REQUEST, exc.message, {"code": exc.code, **exc.extra}
            )
            responses = [rpc_error]
        else:
            with database.transaction() as connection:
                # 只在本次调用的注册表副本上挂连接，避免并发请求共享同一 connection。
                import copy
                request_tools = copy.copy(tools)
                request_tools.connection = connection
                for message in messages:
                    item = await dispatch_message(
                        message, registry=request_tools, key=key or {}, request_id=request_id,
                    )
                    if item is not None:
                        responses.append(item)
                duration_ms = int((time.perf_counter() - started) * MILLISECONDS_PER_SECOND)
                tool_name = None
                if isinstance(payload, Mapping) and payload.get("method") == "tools/call":
                    params = payload.get("params") or {}
                    tool_name = params.get("name") if isinstance(params, Mapping) else None
                write_audit(
                    connection, action="mcp.call", result="success", key=key,
                    request_id=request_id, tool_name=tool_name, http_status=200,
                    duration_ms=duration_ms,
                    detail={"messages": len(messages), "batch": isinstance(payload, list)},
                )
        if not responses:
            return Response(status_code=202, headers={"MCP-Request-Id": request_id})
        content: Any = responses if isinstance(payload, list) else responses[0]
        return JSONResponse(
            status_code=status, content=content,
            headers={"MCP-Request-Id": request_id, "Cache-Control": "no-store"},
        )

    @router.get("/healthz")
    async def healthz():
        return {"ok": True, "service": "official-mcp", "protocol": "2025-03-26"}

    # ---- 以下管理路由由主会话挂接现有登录态、CSRF、管理员门禁。 ----

    @router.get("/applications/me")
    async def my_application(request: Request):
        identity = _identity(request)
        with _db(request).connection() as connection:
            return {"application": app_service.get_own_application(
                connection, user_id=_user_id(identity)
            )}

    @router.post("/applications")
    async def submit_application(request: Request):
        identity = _identity(request)
        _verify_writable(request, identity)
        if not _is_email_verified(request, identity):
            raise MCPError(403, "EMAIL_NOT_VERIFIED", "请先完成邮箱验证再提交 MCP 申请")
        try:
            data = await request.json()
        except Exception as exc:
            raise MCPError(400, "INVALID_JSON", "请求体必须是 JSON 对象") from exc
        if not isinstance(data, Mapping):
            raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "VALIDATION_ERROR", "请求体必须是 JSON 对象")
        user_id = _user_id(identity)
        cipher = _claim_cipher(request, required=False)
        default_scopes = _setting(request, "mcp_default_scopes", ["market.read", "account.read"])
        default_rpm = int(_setting(request, "mcp_default_rpm", DEFAULT_RPM))
        with _db(request).transaction() as connection:
            result = app_service.submit_application(
                connection,
                user_id=user_id,
                org_id=_org_id(identity),
                email=_email(identity),
                purpose=str(data.get("purpose") or ""),
                website_url=str(data.get("website_url") or data.get("website") or ""),
                scene=str(data.get("scene") or ""),
                agreement_version=str(data.get("agreement_version") or ""),
                idempotency_key=str(data.get("idempotency_key") or ""),
                email_verified=True,
                agreement_accepted=data.get("agreement_accepted") is True,
                # auto_approve 与请求体 scopes/rpm 一律不读取：审核由风险策略决定，
                # 权限/配额只来自服务端 state。
                scopes=default_scopes,
                rpm=default_rpm,
                server_default_rpm=default_rpm,
                claim_cipher=cipher,
                actor=identity,
            )
        if result.get("created"):
            _try_deliver_claim_email(request, result, user_id=user_id)
        return JSONResponse(
            status_code=201 if result.get("created") else 200,
            content=result,
            headers={"Cache-Control": "no-store"},
        )

    @router.get("/applications/{application_id}")
    async def application_detail(application_id: str, request: Request):
        identity = _identity(request)
        with _db(request).connection() as connection:
            return {"application": app_service.get_application(
                connection, application_id, actor=identity
            )}

    @router.get("/admin/applications")
    async def admin_applications(
        request: Request, status: str | None = None,
        limit: int = app_service.DEFAULT_APPLICATION_PAGE_LIMIT, offset: int = 0,
    ):
        identity = _admin_identity(request)
        with _db(request).connection() as connection:
            return {"applications": app_service.list_applications(
                connection, actor=identity, status=status, limit=limit, offset=offset
            )}

    @router.post("/admin/applications/{application_id}/approve")
    async def approve(application_id: str, request: Request):
        identity, user_identity = _admin_actor_and_user(request)
        _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request)
        with _db(request).transaction() as connection:
            result = app_service.approve_application(
                connection, application_id, reviewer=identity,
                reason=str(data.get("reason") or "manual_review_passed"),
                scopes=data.get("scopes"),
                rpm=int(data.get("rpm") or DEFAULT_RPM),
                claim_cipher=_claim_cipher(request, required=False),
            )
        if result.get("created"):
            _try_deliver_claim_email(
                request, result, user_id=result["application"]["user_id"]
            )
        return JSONResponse(content=result, headers={"Cache-Control": "no-store"})

    @router.post("/admin/applications/{application_id}/reject")
    async def reject(application_id: str, request: Request):
        identity, user_identity = _admin_actor_and_user(request)
        _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request)
        with _db(request).transaction() as connection:
            result = app_service.reject_application(
                connection, application_id, reviewer=identity,
                reason=str(data.get("reason") or "manual_review_rejected"),
            )
        return result

    @router.get("/keys")
    async def keys(request: Request, application_id: str | None = None):
        identity = _identity(request)
        with _db(request).connection() as connection:
            return {"keys": list_keys(connection, actor=identity, application_id=application_id)}

    @router.post("/keys/{key_id}/revoke")
    async def revoke(key_id: str, request: Request):
        try:
            user_identity = _identity(request)
        except Exception:
            user_identity = None
        if user_identity is not None and not _is_admin_identity(user_identity):
            identity = user_identity
            _verify_writable(request, identity)
        else:
            identity = _admin_identity(request)
            _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request, optional=True)
        with _db(request).transaction() as connection:
            revoke_actor = identity
            if _is_admin_identity(identity):
                from .keys import actor_id

                revoke_actor = dict(identity)
                revoke_actor["user_id"] = "admin:" + (actor_id(identity) or "unknown")
            return {"key": revoke_key(
                connection, key_id, actor=revoke_actor, reason=str(data.get("reason") or "")
            )}

    @router.post("/applications/{application_id}/keys")
    async def create_application_key(application_id: str, request: Request):
        identity = _identity(request)
        _verify_writable(request, identity)
        if not _is_email_verified(request, identity):
            raise MCPError(403, "EMAIL_NOT_VERIFIED", "请先完成邮箱验证再签发 Key")
        data = await _json_object(request, optional=True)
        cipher = _claim_cipher(request, required=False)
        with _db(request).transaction() as connection:
            result = app_service.create_key_for_application(
                connection, application_id, actor=identity,
                scopes=data.get("scopes"), rpm=data.get("rpm"),
                claim_cipher=cipher,
            )
            row = app_service.get_application_row(connection, application_id)
        result.setdefault("application", app_service.application_view(row))
        _try_deliver_claim_email(
            request, result, user_id=result["application"]["user_id"]
        )
        return JSONResponse(content=result, status_code=201, headers={"Cache-Control": "no-store"})

    @router.post("/keys/{key_id}/rotate")
    async def rotate(key_id: str, request: Request):
        identity = _identity(request)
        _verify_writable(request, identity)
        data = await _json_object(request, optional=True)
        with _db(request).transaction() as connection:
            result = rotate_key(
                connection, key_id, actor=identity,
                expires_at_ms=data.get("expires_at_ms"),
            )
        return JSONResponse(content=result, headers={"Cache-Control": "no-store"})

    @router.post("/admin/keys/{key_id}/policy")
    async def update_policy(key_id: str, request: Request):
        identity, user_identity = _admin_actor_and_user(request)
        _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request)
        with _db(request).transaction() as connection:
            result = update_key_policy(
                connection, key_id, actor=identity,
                scopes=data.get("scopes"), rpm=data.get("rpm"),
                reason=str(data.get("reason") or "admin_policy_update"),
            )
        return result

    @router.post("/keys/{key_id}/pause")
    async def pause(key_id: str, request: Request):
        identity, user_identity = _admin_actor_and_user(request)
        _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request, optional=True)
        with _db(request).transaction() as connection:
            return {"key": pause_key(
                connection, key_id, actor=identity, reason=str(data.get("reason") or "")
            )}

    @router.post("/keys/{key_id}/resume")
    async def resume(key_id: str, request: Request):
        identity, user_identity = _admin_actor_and_user(request)
        _verify_admin_writable(request, identity, user_identity)
        data = await _json_object(request, optional=True)
        with _db(request).transaction() as connection:
            return {"key": resume_key(
                connection, key_id, actor=identity, reason=str(data.get("reason") or "")
            )}

    @router.post("/claims/consume")
    async def consume(request: Request):
        identity = _identity(request)
        _verify_writable(request, identity)
        if not _is_email_verified(request, identity):
            raise MCPError(403, "EMAIL_NOT_VERIFIED", "请先完成邮箱验证再领取 Key")
        data = await _json_object(request)
        token = str(data.get("token") or "")
        with _db(request).transaction() as connection:
            result = claim_service.consume_claim(
                connection, token, user_id=_user_id(identity), email_verified=True,
                current_email=_email(identity), cipher=_claim_cipher(request),
            )
        return JSONResponse(content=result, headers={"Cache-Control": "no-store"})

    @router.post("/claims/{claim_id}/resend")
    async def resend(claim_id: str, request: Request):
        identity = _identity(request)
        _verify_writable(request, identity)
        with _db(request).connection() as connection:
            row = claim_service.get_claim_row(connection, claim_id)
            if not _is_admin_identity(identity) and str(row["user_id"]) != _user_id(identity):
                raise MCPError(404, "CLAIM_NOT_FOUND", "领取记录不存在或无权访问")
        with _db(request).transaction() as connection:
            result = claim_service.retry_failed_delivery(
                connection, claim_id, sender=_sender(request),
                endpoint=_setting(request, "mcp_endpoint", ""),
                claim_base_url=_setting(request, "mcp_claim_base_url", ""),
                docs_url=_setting(request, "mcp_docs_url", ""),
            )
        return {"claim": result}

    return router


def _is_admin_identity(identity: Any) -> bool:
    from .keys import is_admin

    return is_admin(identity)


async def _json_object(request: Request, *, optional: bool = False) -> dict[str, Any]:
    try:
        data = await request.json()
    except Exception:
        if optional:
            return {}
        raise MCPError(400, "INVALID_JSON", "请求体必须是 JSON 对象")
    if not isinstance(data, Mapping):
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "VALIDATION_ERROR", "请求体必须是 JSON 对象")
    return dict(data)
