from __future__ import annotations

import os

from fastapi import APIRouter, Depends, Header, Request, Response
from pydantic import BaseModel, ConfigDict, Field
from starlette import status

from app.errors import ApiError
from app.auth import require_roles

from .admin import AdminService
from .auth import AuthService, token_hash
from .base_url import cookie_secure_for_request, public_base_url
from .db import Database
from .device import DeviceService
from .memberships import MembershipService
from .payments import PaymentService
from .quality_boundary import assert_quality_boundary
from .quota import QuotaService
from .resources import ResourceService, require_membership

router = APIRouter()
assert_quality_boundary()
ACCESS_COOKIE = "marguerite_mt_access"
REFRESH_COOKIE = "marguerite_mt_refresh"
_QUOTA_ADJUST_REASON_MAX_LENGTH = 1000
_DB_BUSY_TIMEOUT_MS = 30_000


class RegisterInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    email: str = Field(max_length=320)
    password: str = Field(min_length=12, max_length=1024)
    org_name: str = Field(min_length=1, max_length=200)
    device_name: str = Field(default="browser", max_length=200)


class LoginInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    email: str = Field(max_length=320)
    password: str = Field(min_length=1, max_length=1024)
    device_name: str = Field(default="browser", max_length=200)


class EmailInput(BaseModel):
    email: str = Field(max_length=320)


class TokenInput(BaseModel):
    token: str = Field(min_length=1, max_length=500)


class ResetInput(TokenInput):
    password: str = Field(min_length=12, max_length=1024)


class DeviceCodeInput(BaseModel):
    client_name: str = Field(default="Marguerite Desktop", max_length=200)


class DeviceVerifyInput(BaseModel):
    user_code: str = Field(min_length=1, max_length=20)
    org_id: str = Field(min_length=1, max_length=100)
    action: str = Field(pattern="^(approve|deny)$")


class DeviceTokenInput(BaseModel):
    device_code: str = Field(min_length=1, max_length=500)


class OrderInput(BaseModel):
    plan_code: str = Field(min_length=1, max_length=100)
    provider: str = Field(default="sandbox", pattern="^(sandbox|wechat|alipay|stripe)$")


class ResourceInput(BaseModel):
    kind: str
    scope: str = "tenant"
    payload: dict


class ShareInput(BaseModel):
    allowed_org_id: str = Field(min_length=1, max_length=100)


class MemberInput(BaseModel):
    email: str = Field(max_length=320)
    role: str = Field(pattern="^(admin|member)$")


class UsageInput(BaseModel):
    amount: int | None = Field(default=None, ge=1)
    usage_id: str = Field(min_length=1, max_length=200)
    metering_state: str = "METERED"
    saved_amount: int | None = Field(default=None, ge=0)
    host_known_model_tool_rounds: int | None = Field(default=None, ge=0)
    traffic_class: str = "production"
    checkpoint_id: str | None = Field(default=None, max_length=200)


class PlanInput(BaseModel):
    price_minor: int = Field(ge=0)
    active: bool


class CampaignInput(BaseModel):
    starts_at_ms: int
    ends_at_ms: int
    percent_off: int = Field(ge=0, le=100)
    priority: int = 0
    active: bool = True


class QuotaAdjustInput(BaseModel):
    unit: str
    delta: int
    hard_limit: int | None = Field(default=None, ge=0)
    reason: str = Field(min_length=1, max_length=_QUOTA_ADJUST_REASON_MAX_LENGTH)


def client_ip(request: Request) -> str:
    return request.client.host if request.client else ""


def database(request: Request) -> Database:
    return Database(request.app.state.settings.database_url, busy_timeout_ms=_DB_BUSY_TIMEOUT_MS)


def auth_service(request: Request) -> AuthService:
    settings = request.app.state.settings
    smtp = {
        "host": os.environ.get("SMTP_HOST", ""), "port": os.environ.get("SMTP_PORT", "587"),
        "tls": os.environ.get("SMTP_TLS", "true").lower() == "true",
        "username": os.environ.get("SMTP_USERNAME", ""), "password": os.environ.get("SMTP_PASSWORD", ""),
        "from_address": os.environ.get("SMTP_FROM", ""),
    }
    return AuthService(
        database(request), privacy_salt=settings.privacy_salt,
        mail_mode=os.environ.get("MT_MAIL_MODE", "sandbox"), smtp=smtp,
    )


def session_payload(result: dict) -> dict:
    return {
        "user": result["user"], "memberships": result["memberships"],
        "csrf_token": result["session"]["csrf_token"],
        "access_expires_at_ms": result["session"]["access_expires_at_ms"],
        "refresh_expires_at_ms": result["session"]["refresh_expires_at_ms"],
        **({"delivery": result["delivery"]} if "delivery" in result else {}),
    }


def set_session_cookies(request: Request, response: Response, session: dict) -> None:
    secure = cookie_secure_for_request(request, request.app.state.settings)
    response.set_cookie(
        ACCESS_COOKIE, session["access_token"], max_age=30 * 60, httponly=True, secure=secure,
        samesite="lax", path="/",
    )
    response.set_cookie(
        REFRESH_COOKIE, session["refresh_token"], max_age=30 * 24 * 3600, httponly=True, secure=secure,
        samesite="lax", path="/",
    )


def clear_session_cookies(response: Response) -> None:
    response.delete_cookie(ACCESS_COOKIE, path="/")
    response.delete_cookie(REFRESH_COOKIE, path="/")


def current_identity(request: Request) -> dict:
    scheme, _, bearer_token = request.headers.get("authorization", "").partition(" ")
    access = bearer_token if scheme.lower() == "bearer" and bearer_token else request.cookies.get(ACCESS_COOKIE, "")
    if not access:
        raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "需要登录")
    identity = auth_service(request).authenticate(access, client_ip(request))
    identity["auth_source"] = "bearer" if bearer_token else "cookie"
    return identity


def writable_identity(request: Request) -> dict:
    identity = current_identity(request)
    if identity["auth_source"] == "bearer":
        return identity
    supplied = request.headers.get("x-csrf-token", "")
    with database(request).connection() as connection:
        row = connection.execute("SELECT csrf_hash FROM mt_sessions WHERE id=?", (identity["session_id"],)).fetchone()
    if row is None or not supplied or token_hash(supplied) != row["csrf_hash"]:
        raise ApiError(status.HTTP_403_FORBIDDEN, "CSRF_REQUIRED", "写操作需要有效 X-CSRF-Token")
    return identity


@router.post("/auth/register", status_code=201)
def register(payload: RegisterInput, request: Request, response: Response):
    result = auth_service(request).register(
        email=payload.email, password=payload.password, org_name=payload.org_name,
        device_name=payload.device_name, client_ip=client_ip(request),
        base_url=public_base_url(request, request.app.state.settings),
    )
    set_session_cookies(request, response, result["session"])
    return session_payload(result)


@router.post("/auth/login")
def login(payload: LoginInput, request: Request, response: Response):
    result = auth_service(request).login(payload.email, payload.password, payload.device_name, client_ip(request))
    set_session_cookies(request, response, result["session"])
    return session_payload(result)


@router.post("/auth/refresh")
def refresh(request: Request, response: Response):
    raw = request.cookies.get(REFRESH_COOKIE, "")
    if not raw:
        raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "缺少刷新令牌")
    result = auth_service(request).refresh(raw, client_ip(request))
    set_session_cookies(request, response, result["session"])
    return session_payload(result)


@router.post("/auth/logout")
def logout(request: Request, response: Response, identity: dict = Depends(writable_identity)):
    auth_service(request).revoke_session(identity["user"]["id"], identity["session_id"])
    clear_session_cookies(response)
    return {"authenticated": False}


@router.get("/auth/me")
def me(identity: dict = Depends(current_identity)):
    return identity


@router.get("/auth/sessions")
def sessions(request: Request, identity: dict = Depends(current_identity)):
    return auth_service(request).list_sessions(identity["user"]["id"])


@router.delete("/auth/sessions/{session_id}")
def revoke_session(session_id: str, request: Request, identity: dict = Depends(writable_identity)):
    auth_service(request).revoke_session(identity["user"]["id"], session_id)
    return {"revoked": session_id}


@router.post("/auth/verify-email")
def verify_email(payload: TokenInput, request: Request):
    return auth_service(request).verify_email(payload.token)


@router.get("/auth/verify-email")
def verify_email_link(token: str, request: Request):
    return auth_service(request).verify_email(token)


@router.post("/auth/password/forgot")
def forgot_password(payload: EmailInput, request: Request):
    delivery = auth_service(request).forgot_password(
        payload.email, public_base_url(request, request.app.state.settings),
    )
    return {"accepted": True, "delivery": delivery}


@router.post("/auth/password/reset")
def reset_password(payload: ResetInput, request: Request):
    return auth_service(request).reset_password(payload.token, payload.password)


@router.post("/auth/device/code")
def device_code(payload: DeviceCodeInput, request: Request):
    return DeviceService(database(request)).start(
        base_url=public_base_url(request, request.app.state.settings), client_name=payload.client_name,
    )


@router.post("/auth/device/verify")
def device_verify(payload: DeviceVerifyInput, request: Request, identity: dict = Depends(writable_identity)):
    return DeviceService(database(request)).verify(
        user_id=identity["user"]["id"], user_code=payload.user_code,
        org_id=payload.org_id, action=payload.action,
    )


@router.post("/auth/device/token")
def device_token(payload: DeviceTokenInput, request: Request):
    return DeviceService(database(request)).token(device_code=payload.device_code, client_ip=client_ip(request))


@router.post("/orgs/{org_id}/resources", status_code=201)
def create_resource(org_id: str, payload: ResourceInput, request: Request, identity: dict = Depends(writable_identity)):
    return ResourceService(database(request)).create(
        user_id=identity["user"]["id"], org_id=org_id, kind=payload.kind, scope=payload.scope, payload=payload.payload,
    )


@router.get("/orgs/{org_id}/resources/{resource_id}")
def read_resource(org_id: str, resource_id: str, request: Request, identity: dict = Depends(current_identity)):
    return ResourceService(database(request)).read(identity["user"]["id"], org_id, resource_id)


@router.put("/orgs/{org_id}/resources/{resource_id}")
def update_resource(org_id: str, resource_id: str, payload: dict, request: Request, identity: dict = Depends(writable_identity)):
    return ResourceService(database(request)).update(identity["user"]["id"], org_id, resource_id, payload)


@router.post("/orgs/{org_id}/resources/{resource_id}/shares")
def share_resource(org_id: str, resource_id: str, payload: ShareInput, request: Request, identity: dict = Depends(writable_identity)):
    return ResourceService(database(request)).share(
        user_id=identity["user"]["id"], org_id=org_id, resource_id=resource_id, allowed_org_id=payload.allowed_org_id,
    )


@router.post("/orgs/{org_id}/orders", status_code=201)
def create_order(org_id: str, payload: OrderInput, request: Request,
                 idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
                 identity: dict = Depends(writable_identity)):
    settings = request.app.state.settings
    return PaymentService(database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", "marguerite-sandbox-only")).create_order(
        user_id=identity["user"]["id"], org_id=org_id, plan_code=payload.plan_code, provider=payload.provider,
        idempotency_key=idempotency_key or "", base_url=public_base_url(request, settings),
    )


@router.get("/orgs/{org_id}/orders/{order_id}")
def get_order(org_id: str, order_id: str, request: Request, identity: dict = Depends(current_identity)):
    return PaymentService(database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", "marguerite-sandbox-only")).get_order(
        identity["user"]["id"], org_id, order_id,
    )


@router.get("/orgs/{org_id}/entitlements")
def list_entitlements(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        rows = connection.execute(
            """SELECT id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms
            FROM mt_entitlements WHERE org_id=? ORDER BY created_at_ms DESC,id""", (org_id,),
        ).fetchall()
    return [dict(row) for row in rows]


@router.get("/orgs/{org_id}/quota/balances")
def quota_balance(org_id: str, unit: str, request: Request, identity: dict = Depends(current_identity)):
    if unit not in {"token", "edg_cache"}:
        raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "QUOTA_UNIT_INVALID", "未知计费单元")
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        row = connection.execute(
            """SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=?
            ORDER BY period_start_ms DESC LIMIT 1""", (org_id, unit),
        ).fetchone()
    if row is None:
        raise ApiError(status.HTTP_404_NOT_FOUND, "QUOTA_BALANCE_NOT_FOUND", "当前组织尚无配额余额")
    result = dict(row)
    result["available"] = row["granted"] - row["consumed"]
    return result


@router.post("/orgs/{org_id}/quota/{unit}/consume")
def consume_quota(org_id: str, unit: str, payload: UsageInput, request: Request,
                  identity: dict = Depends(writable_identity)):
    result = QuotaService(database(request)).consume(
        identity["user"]["id"], org_id, unit, payload.amount, payload.usage_id,
        metering_state=payload.metering_state, saved_amount=payload.saved_amount,
        host_known_model_tool_rounds=payload.host_known_model_tool_rounds,
        traffic_class=payload.traffic_class, checkpoint_id=payload.checkpoint_id,
    )
    if result["effect"] == "throttle":
        raise ApiError(status.HTTP_429_TOO_MANY_REQUESTS, "QUOTA_THROTTLED", "配额已达上限，请等待周期重置")
    return result


@router.get("/orgs/{org_id}/metering/{unit}")
def metering_report(org_id: str, unit: str, request: Request, identity: dict = Depends(current_identity)):
    db = database(request)
    with db.connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
    return QuotaService(db).report(org_id, unit)


@router.post("/orgs/{org_id}/members", status_code=201)
def add_member(org_id: str, payload: MemberInput, request: Request, identity: dict = Depends(writable_identity)):
    return MembershipService(database(request)).add(
        actor_user_id=identity["user"]["id"], org_id=org_id, email=payload.email, role=payload.role,
    )


@router.put("/admin/plans/{code}")
def update_plan(code: str, payload: PlanInput, request: Request, admin: dict = Depends(require_roles("owner"))):
    return AdminService(database(request)).update_plan(
        actor_id=admin["admin_user_id"], code=code, price_minor=payload.price_minor, active=payload.active,
    )


@router.put("/admin/campaigns/{campaign_id}")
def upsert_campaign(campaign_id: str, payload: CampaignInput, request: Request,
                    admin: dict = Depends(require_roles("owner"))):
    return AdminService(database(request)).upsert_campaign(
        actor_id=admin["admin_user_id"], campaign_id=campaign_id,
        starts_at_ms=payload.starts_at_ms, ends_at_ms=payload.ends_at_ms,
        percent_off=payload.percent_off, priority=payload.priority, active=payload.active,
    )


@router.post("/admin/orgs/{org_id}/quota/adjust")
def adjust_quota(org_id: str, payload: QuotaAdjustInput, request: Request,
                 admin: dict = Depends(require_roles("owner"))):
    return AdminService(database(request)).adjust_quota(
        actor_id=admin["admin_user_id"], org_id=org_id, unit=payload.unit,
        delta=payload.delta, hard_limit=payload.hard_limit, reason=payload.reason,
    )


@router.get("/admin/audit")
def admin_audit(request: Request, _: dict = Depends(require_roles("owner"))):
    return AdminService(database(request)).audit()


@router.get("/admin/orgs/{org_id}/metering/{unit}")
def admin_metering_report(org_id: str, unit: str, request: Request, _: dict = Depends(require_roles("owner"))):
    return QuotaService(database(request)).report(org_id, unit)


@router.post("/payments/sandbox/callback")
async def sandbox_callback(request: Request):
    body = await request.body()
    return PaymentService(
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", "marguerite-sandbox-only"),
    ).process_callback("sandbox", dict(request.headers), body)


@router.post("/payments/{provider}/callback")
async def unsupported_provider_callback(provider: str, request: Request):
    if provider == "sandbox":
        raise ApiError(status.HTTP_409_CONFLICT, "ROUTE_CONFLICT", "沙箱回调应使用固定路由")
    raise ApiError(status.HTTP_501_NOT_IMPLEMENTED, "PAYMENT_PROVIDER_NOT_CONFIGURED", "真实支付 provider 未配置")
