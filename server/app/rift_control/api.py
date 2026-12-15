"""裂隙行动官网管控 HTTP 面（挂载于 /api/v1/rift）。

* 用户接口复用官网既有账号（multitenant: current_identity / writable_identity），
  Bearer 客户端写操作不需要 CSRF（与 ecosystem.api 的 _identity/_write_identity 同口径）；
* 后台接口复用既有 require_roles 角色矩阵：owner/operator/reviewer 可读，
  owner/operator 可写；已登录的普通账户访问后台返回 403，匿名返回 401；
* 所有响应带 Cache-Control: no-store。
"""
from __future__ import annotations

from contextlib import closing

from fastapi import APIRouter, Depends, Header, Query, Request, Response
from pydantic import BaseModel, Field

from ..auth import require_admin, require_roles
from ..db import connect
from ..errors import ApiError
from ..multitenant.api import current_identity, writable_identity
from . import service, signing

router = APIRouter()

_ADMIN_READ_ROLES: tuple[str, ...] = ("owner", "operator", "reviewer")
_ADMIN_WRITE_ROLES: tuple[str, ...] = ("owner", "operator")
_admin_read_check = require_roles(*_ADMIN_READ_ROLES)
_admin_write_check = require_roles(*_ADMIN_WRITE_ROLES)
# 后台审计/遥测列表的默认页大小（与 service.DEFAULT_LIST_LIMIT 同口径）。
DEFAULT_LIST_LIMIT = 50


def _conn(request: Request):
    return connect(request.app.state.settings.database_url)


def _no_store(response: Response) -> None:
    response.headers["Cache-Control"] = "no-store"


def _identity(request: Request) -> dict:
    try:
        return current_identity(request)
    except ApiError as exc:
        if exc.status_code in {401, 403}:
            raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _write_identity(request: Request) -> dict:
    """写操作身份：Cookie 会话必须带 X-CSRF-Token，Bearer 客户端不适用 CSRF。"""
    try:
        return writable_identity(request)
    except ApiError as exc:
        if exc.status_code == 401:
            raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _actor_parts(identity: dict) -> tuple[str, str]:
    user = identity.get("user") or {}
    user_id = str(user.get("id") or "")
    if not user_id:
        raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续")
    org_id = ""
    for membership in identity.get("memberships") or []:
        candidate = str(membership.get("org_id") or membership.get("id") or "")
        if candidate:
            org_id = candidate
            break
    return user_id, org_id


def _require_idempotency_key(raw: str | None) -> str:
    key = (raw or "").strip()
    if not key or len(key) > service.IDEM_KEY_MAX_LENGTH:
        raise ApiError(
            400, "RIFT_IDEMPOTENCY_REQUIRED",
            f"请求头 Idempotency-Key 必填，长度 1-{service.IDEM_KEY_MAX_LENGTH} 字符",
        )
    return key


def _admin_guard(request: Request, roles: tuple[str, ...], check) -> dict:
    """先走既有 require_admin，再用 require_roles 产出的依赖函数校验角色。

    普通官网账户（有效 Bearer/Cookie 但不是管理员）访问后台按 403 处理；
    匿名或无效凭据保持 401。
    """
    try:
        identity = require_admin(request)
    except ApiError as exc:
        if exc.code == "UNAUTHORIZED":
            try:
                current_identity(request)
            except ApiError:
                raise exc
            raise ApiError(403, "RBAC_FORBIDDEN", f"需要角色：{'/'.join(roles)}") from exc
        raise
    return check(request, identity)


def _admin_read(request: Request) -> dict:
    return _admin_guard(request, _ADMIN_READ_ROLES, _admin_read_check)


def _admin_write(request: Request) -> dict:
    return _admin_guard(request, _ADMIN_WRITE_ROLES, _admin_write_check)


class AuditInput(BaseModel):
    action: str = Field(min_length=1, max_length=60)
    run_id: str | None = Field(default=None, max_length=service.RUN_ID_MAX_LENGTH)
    detail: dict = Field(default_factory=dict)


class TelemetryInput(BaseModel):
    event: str = Field(min_length=1, max_length=60)
    run_id: str | None = Field(default=None, max_length=service.RUN_ID_MAX_LENGTH)
    payload: dict = Field(default_factory=dict)


class RulesUpdateInput(BaseModel):
    expected_version: int
    kill_switch: bool | None = None
    allowed_maps: list[str] | None = Field(default=None, max_length=20)
    allowed_tiers: list[str] | None = Field(default=None, max_length=20)
    notice: str | None = Field(default=None, max_length=service.NOTICE_MAX_LENGTH)


# ---------------------------------------------------------------------------
# 公共与用户接口
# ---------------------------------------------------------------------------

@router.get("/pubkey")
def pubkey(request: Request, response: Response):
    _no_store(response)
    return signing.public_key_info(request.app.state.settings)


@router.get("/manifest")
def manifest(request: Request, response: Response):
    _no_store(response)
    _identity(request)
    with closing(_conn(request)) as connection:
        data = service.manifest_envelope(connection, request.app.state.settings)
        connection.commit()
        return data


@router.get("/rules")
def rules(request: Request, response: Response):
    _no_store(response)
    _identity(request)
    with closing(_conn(request)) as connection:
        data = service.rules_envelope(connection, request.app.state.settings)
        connection.commit()
        return data


@router.post("/audit")
def audit(
    payload: AuditInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    user_id, org_id = _actor_parts(identity)
    with closing(_conn(request)) as connection:
        data = service.record_audit(
            connection,
            user_id=user_id,
            org_id=org_id,
            idem_key=key,
            action=payload.action,
            run_id=payload.run_id or "",
            detail=payload.detail,
        )
        connection.commit()
        return data


@router.post("/telemetry")
def telemetry(
    payload: TelemetryInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    user_id, org_id = _actor_parts(identity)
    with closing(_conn(request)) as connection:
        data = service.record_telemetry(
            connection,
            user_id=user_id,
            org_id=org_id,
            idem_key=key,
            event=payload.event,
            run_id=payload.run_id or "",
            payload=payload.payload,
        )
        connection.commit()
        return data


# ---------------------------------------------------------------------------
# 后台接口
# ---------------------------------------------------------------------------

@router.get("/admin/overview")
def admin_overview(
    request: Request,
    response: Response,
    _: dict = Depends(_admin_read),
):
    _no_store(response)
    with closing(_conn(request)) as connection:
        data = service.admin_overview(connection, request.app.state.settings)
        connection.commit()
        return data


@router.put("/admin/rules")
def admin_update_rules(
    payload: RulesUpdateInput,
    request: Request,
    response: Response,
    identity: dict = Depends(_admin_write),
):
    _no_store(response)
    actor = str(identity.get("admin_user_id") or identity.get("username") or "admin")
    with closing(_conn(request)) as connection:
        data = service.update_rules(
            connection, request.app.state.settings, actor, payload.model_dump(),
        )
        connection.commit()
        return data


@router.get("/admin/audit")
def admin_audit(
    request: Request,
    response: Response,
    limit: int = Query(default=DEFAULT_LIST_LIMIT, ge=1, le=200),
    _: dict = Depends(_admin_read),
):
    _no_store(response)
    with closing(_conn(request)) as connection:
        items = service.list_audit(connection, limit)
        connection.commit()
        return {"items": items, "count": len(items), "limit": limit}


@router.get("/admin/telemetry")
def admin_telemetry(
    request: Request,
    response: Response,
    limit: int = Query(default=DEFAULT_LIST_LIMIT, ge=1, le=200),
    _: dict = Depends(_admin_read),
):
    _no_store(response)
    with closing(_conn(request)) as connection:
        items = service.list_telemetry(connection, limit)
        connection.commit()
        return {"items": items, "count": len(items), "limit": limit}
