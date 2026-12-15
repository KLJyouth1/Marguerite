from __future__ import annotations

import hmac
import ipaddress
import logging
import os
import time
from datetime import date, timedelta

from fastapi import APIRouter, Depends, Header, Query, Request, Response
from fastapi.responses import JSONResponse, RedirectResponse
from typing import Literal

from pydantic import BaseModel, ConfigDict, Field, model_validator
from starlette import status

from app.errors import ApiError
from app.auth import require_roles
from app.config import buyer_registration_mode, email_verification_required, mail_settings, production_mode
from app.billing import accounts as billing_accounts
from app.billing import features as billing_features
from app.billing import recharge_bonus
from app.billing import referrals as billing_referrals
from app.billing import tier_gate
from app import desktop_license
from app import rewards
from app.superbrain.defense import is_internal_ip

from .admin import AdminService
from .audit import write_audit
from .auth import ACCESS_TTL_MS, AuthService, token_hash
from .base_url import cookie_secure_for_request, public_base_url
from .db import Database
from .device import DeviceService
from .memberships import MembershipService
from .payments import PaymentService
from .quality_boundary import assert_quality_boundary
from .quota import BUSINESS_TIMEZONE, QuotaService
from .resources import ResourceService, require_membership
from .util import new_id, now_ms

router = APIRouter()
assert_quality_boundary()
logger = logging.getLogger(__name__)
ACCESS_COOKIE = "marguerite_mt_access"
REFRESH_COOKIE = "marguerite_mt_refresh"
_QUOTA_ADJUST_REASON_MAX_LENGTH = 1000
_DB_BUSY_TIMEOUT_MS = 30_000

# HARDCODED-CONSTANTS
# 组织订单列表分页边界。
DEFAULT_PAGE_LIMIT = 50
PAGE_LIMIT_MAX = 200
FIRST_PAGE = 1


class AgreementInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=1, max_length=40)
    version: str = Field(default="", max_length=40)


class RegisterInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    email: str = Field(max_length=320)
    password: str = Field(min_length=12, max_length=1024)
    # 个人注册不要求组织名；organization 模式才必填。兼容旧客户端：
    # 未传 kind 时按 org_name 是否存在推断，而不是把老注册入口直接打断。
    kind: Literal["personal", "organization"] = "personal"
    org_name: str = Field(default="", max_length=200)
    device_name: str = Field(default="browser", max_length=200)
    referral_code: str = Field(default="", max_length=40)
    display_name: str = Field(default="", max_length=40)
    agreements: list[AgreementInput] = Field(default_factory=list)
    # 蜜罐字段（2026-12-11）：真人在网页上永远看不到、也不会填；批量注册机器人
    # 会把所有 input 填满。非空即拒绝。字段名刻意用 autofill 不认识的中间名，
    # 避免浏览器自动填充把真人误伤。旧客户端不传 = 空，不受影响。
    middle_name_hp: str = Field(default="", max_length=200)

    @model_validator(mode="after")
    def _require_org_name_for_teams(self):
        # 旧客户端不传 kind、但传了非空 org_name：保持组织注册语义。
        # 新前端即使传空 org_name，只要显式 kind=personal，就绝不能被降级/误判。
        if "kind" not in self.model_fields_set and self.org_name.strip():
            self.kind = "organization"
        if self.kind == "organization" and not self.org_name.strip():
            raise ValueError("组织注册需要填写组织名称")
        return self


class ProfileInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    display_name: str | None = Field(default=None, max_length=40)
    avatar: str | None = Field(default=None, max_length=300_000)


class LoginInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    email: str = Field(max_length=320)
    password: str = Field(min_length=1, max_length=1024, repr=False)
    device_name: str = Field(default="browser", max_length=200)
    # 显式移动客户端开关。独立 /auth/mobile/login 也会置位；只改令牌投递方式，
    # 不改变邮箱密码校验、限流、会话 TTL 或组织/用户状态检查。
    client: Literal["web", "mobile"] = "web"


class RefreshInput(BaseModel):
    # 标准 /auth/refresh 的 Web 请求可以完全没有 JSON body，也可以发送 {}；
    # 只有 client=mobile 时才从 body 读取 refresh_token。
    refresh_token: str | None = Field(default=None, min_length=1, max_length=500, repr=False)
    client: Literal["web", "mobile"] = "web"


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
    # balance = 仅用账户余额结算；余额足够时无需任何第三方通道，不足则直接拒绝。
    provider: str = Field(default="sandbox", pattern="^(sandbox|wechat|alipay|stripe|balance)$")
    coupon_codes: list[str] = Field(default_factory=list, max_length=3)
    # 支付按钮统一先走余额；余额不足的部分才需要外部渠道。
    use_balance: bool = True


class RechargeInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    amount_minor: int = Field(gt=0, le=100_000_000)
    idempotency_key: str = Field(default="", max_length=200)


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
    """解析客户端真实 IP（防伪造信任链）。

    只信任 TCP 对端地址；仅当对端是回环/内网（我们自己的 Nginx 或侧车）时，
    才接受边缘代理写入的 `X-Real-IP`，其次取 `X-Forwarded-For` 的**最后一跳**
    （Nginx 用 `$proxy_add_x_forwarded_for` 追加，末项就是它看到的真实对端）。
    对端是公网时一律忽略这些头——外部客户端可以任意伪造它们。
    假设（部署必须满足）：uvicorn 只监听回环、由同机 Nginx 反代；Nginx 用
    `$remote_addr` 写 `X-Real-IP`（见 deploy/baota/nginx-site.conf.example）。
    """
    peer = request.client.host if request.client else ""
    try:
        peer_is_internal = bool(peer) and is_internal_ip(peer)
    except Exception:  # noqa: BLE001 - 解析失败按不可信处理
        peer_is_internal = False
    if peer_is_internal:
        candidate = request.headers.get("x-real-ip", "").strip()
        if not candidate:
            xff = request.headers.get("x-forwarded-for", "")
            parts = [p.strip() for p in xff.split(",") if p.strip()]
            candidate = parts[-1] if parts else ""
        if candidate:
            try:
                ipaddress.ip_address(candidate)
                return candidate
            except ValueError:
                pass
    return peer


def _observe_login_defense(ok: bool, *, ip: str, account: str) -> None:
    """把一次登录结果影子记录进超脑防御引擎（fail-open）。

    本轮只做影子记录：**不**根据引擎结论拦截登录（enforce 切换属用户决策）。
    防御记录失败绝不能影响登录语义，因此整体包在 try/except 里并落 warning 日志。
    """
    if not ip or not account:
        return
    try:
        from app.superbrain.defense_api import get_engine

        engine = get_engine()
        if ok:
            engine.record_login_success(ip=ip, account=account)
        else:
            engine.record_login_failure(ip=ip, account=account)
    except Exception:  # noqa: BLE001 - 防御记录失败不得让登录失败或抛 500
        logger.warning("superbrain defense record failed (fail-open) ip=%s account=%s", ip, account, exc_info=True)


def _defense_engine():
    """共享防御引擎句柄；未初始化/导入失败返回 None（fail-open）。"""
    try:
        from app.superbrain.defense_api import get_engine

        return get_engine()
    except Exception:  # noqa: BLE001 - 防御子系统不可用不得影响认证语义
        return None


def _defense_blocked(ip: str) -> bool:
    """该 IP 是否处于防御引擎的封禁期。

    只对可解析的公网 IP 生效（内部地址与非法值永不拦截）；引擎故障
    fail-open —— 防御系统自身的问题不得演变成全站拒绝服务。
    """
    if not ip:
        return False
    try:
        ipaddress.ip_address(ip)
    except ValueError:
        return False
    if is_internal_ip(ip):
        return False
    engine = _defense_engine()
    if engine is None:
        return False
    try:
        return bool(engine.is_ip_blocked(ip))
    except Exception:  # noqa: BLE001
        return False


def _observe_abuse(ip: str, reason: str) -> None:
    """把非登录类强信号（蜜罐命中）送进防御引擎；失败 fail-open。"""
    engine = _defense_engine()
    if engine is None or not ip:
        return
    try:
        engine.record_abuse_signal(ip=ip, reason=reason)
    except Exception:  # noqa: BLE001
        logger.warning("superbrain abuse record failed (fail-open) ip=%s", ip, exc_info=True)


def database(request: Request) -> Database:
    return Database(request.app.state.settings.database_url, busy_timeout_ms=_DB_BUSY_TIMEOUT_MS)


def auth_service(request: Request) -> AuthService:
    settings = request.app.state.settings
    mail = mail_settings()
    return AuthService(
        database(request), privacy_salt=settings.privacy_salt,
        mail_mode=mail["mode"], smtp=mail["smtp"],
    )


def session_payload(result: dict) -> dict:
    return {
        "user": result["user"], "memberships": result["memberships"],
        "csrf_token": result["session"]["csrf_token"],
        "access_expires_at_ms": result["session"]["access_expires_at_ms"],
        "refresh_expires_at_ms": result["session"]["refresh_expires_at_ms"],
        **({"delivery": result["delivery"]} if "delivery" in result else {}),
    }


def mobile_session_payload(result: dict) -> dict:
    """移动端令牌响应：只经 JSON body 返回，绝不由 Set-Cookie 投递。"""
    session = result["session"]
    return {
        "access_token": session["access_token"],
        "refresh_token": session["refresh_token"],
        "token_type": "Bearer",
        "expires_in": ACCESS_TTL_MS // 1000,
        "access_expires_at_ms": session["access_expires_at_ms"],
        "refresh_expires_at_ms": session["refresh_expires_at_ms"],
        "user": result["user"],
        "memberships": result["memberships"],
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
    identity["auth_source"] = (
        "bearer" if scheme.lower() == "bearer" and bearer_token else "cookie"
    )
    return identity


def writable_identity(request: Request) -> dict:
    identity = current_identity(request)
    if identity["auth_source"] != "bearer":
        supplied = request.headers.get("x-csrf-token", "")
        with database(request).connection() as connection:
            row = connection.execute("SELECT csrf_hash FROM mt_sessions WHERE id=?", (identity["session_id"],)).fetchone()
        if row is None or not supplied or token_hash(supplied) != row["csrf_hash"]:
            raise ApiError(status.HTTP_403_FORBIDDEN, "CSRF_REQUIRED", "写操作需要有效 X-CSRF-Token")
    if not _is_email_verification_self_service(request):
        _assert_email_verified(identity)
    return identity


def _is_email_verification_self_service(request: Request) -> bool:
    """未验证邮箱仍可退出、吊销自己的会话、补发验证；其余写操作一律先验证。"""
    path = request.url.path
    if request.method == "POST" and path in {
        "/api/v1/auth/logout", "/api/v1/auth/mobile/logout",
        "/api/v1/auth/send-verification",
    }:
        return True
    return request.method == "DELETE" and path.startswith("/api/v1/auth/sessions/")


def _assert_email_verified(identity: dict) -> None:
    if not email_verification_required():
        return
    user = identity.get("user") or {}
    if user.get("email_verified_at_ms") is not None:
        return
    raise ApiError(
        status.HTTP_403_FORBIDDEN,
        "EMAIL_NOT_VERIFIED",
        "请先完成邮箱验证，再进行下单、支付、设备授权或账户资料修改；"
        "可在个人中心重发验证邮件，或联系管理员核验后标记已验证",
    )


def session_snapshot(request: Request) -> dict:
    """公开会话探测：匿名是正常状态，永远不抛 401。

    官网顶栏只需要知道「有没有登录、显示谁」，不应靠捕获 401 来判断。
    这里不回传 CSRF/refresh token，写操作仍走 /auth/me 与 CSRF 校验。
    """
    anonymous = {
        "authenticated": False, "auth": "anonymous", "auth_source": "",
        "user": None, "memberships": [], "reason": "",
    }
    scheme, _, bearer_token = request.headers.get("authorization", "").partition(" ")
    has_credential = bool(request.cookies.get(ACCESS_COOKIE)) or (
        scheme.lower() == "bearer" and bool(bearer_token)
    )
    if not has_credential:
        anonymous["reason"] = "no_credential"
        return anonymous
    try:
        identity = current_identity(request)
    except ApiError:
        anonymous["reason"] = "credential_invalid"
        return anonymous
    return _with_private_hints(request, {
        "authenticated": True, "auth": "session", "auth_source": identity["auth_source"],
        "user": identity["user"], "memberships": identity["memberships"], "reason": "",
    }, identity.get("user"))


@router.get("/auth/session")
def auth_session(request: Request):
    return session_snapshot(request)


@router.patch("/auth/me/profile")
def update_profile(payload: ProfileInput, request: Request,
                   identity: dict = Depends(writable_identity)):
    user = auth_service(request).update_profile(
        user_id=identity["user"]["id"], display_name=payload.display_name, avatar=payload.avatar,
    )
    return {"user": user}


@router.post("/auth/register", status_code=201)
def register(payload: RegisterInput, request: Request, response: Response):
    request_ip = client_ip(request)
    if _defense_blocked(request_ip):
        # 封禁期内的 IP 统一拒绝；不回显封禁原因与剩余时长（不给探测面）。
        raise ApiError(status.HTTP_403_FORBIDDEN, "IP_BLOCKED", "请求被拒绝")
    # 蜜罐命中：不暴露「这是蜜罐」，只给通用拒绝；不落库、不发信、不留 token。
    if payload.middle_name_hp.strip():
        _observe_abuse(request_ip, "注册表单蜜罐命中")
        raise ApiError(
            status.HTTP_400_BAD_REQUEST, "INVALID_REQUEST",
            "注册请求被拒绝",
        )
    # 注册口径的唯一开关：invite 模式下买家只能走 /api/license/activate
    # （邀请码 / 管理员建号），自助注册在这里 fail-closed。
    if buyer_registration_mode() == "invite":
        raise ApiError(
            status.HTTP_403_FORBIDDEN, "REGISTRATION_INVITE_ONLY",
            "当前仅支持邀请注册，请使用邀请码或联系管理员开通授权",
        )
    result = auth_service(request).register(
        email=payload.email, password=payload.password, org_name=payload.org_name,
        kind=payload.kind,
        device_name=payload.device_name, client_ip=client_ip(request),
        base_url=public_base_url(request, request.app.state.settings),
        referral_code=payload.referral_code,
        display_name=payload.display_name,
        agreements=[item.model_dump() for item in payload.agreements],
        request_evidence={
            "ip": client_ip(request),
            "user_agent": request.headers.get("user-agent", ""),
            "request_id": request.headers.get("x-request-id", ""),
            "surface": request.headers.get("x-eco-surface", "account")[:40],
        },
    )
    set_session_cookies(request, response, result["session"])
    payload = session_payload(result)
    # 注册成功页据此展示「已赠送 N 天」；关闭赠礼时为 None。只回摘要，
    # 不把 $0 订单/权益内部 ID 暴露给浏览器。
    # grant_at_registration 在赠礼关闭时仍返回一个字典（trial/order/entitlement 全为
    # None 的占位），所以必须看内层 trial 行：外层字典恒为真，直接解引用会在事务
    # 提交后抛 TypeError —— 账号已落库而响应失败。
    gift = result.get("trial") or {}
    trial = gift.get("trial")
    payload["registration_gift"] = None if not trial else {
        "days": trial["days"],
        "plan_code": trial["plan_code"],
        "ends_at_ms": trial["ends_at_ms"],
        "feature_keys": gift.get("feature_keys") or [],
    }
    return payload


@router.post("/auth/login")
def login(payload: LoginInput, request: Request, response: Response):
    mobile = payload.client == "mobile"
    ip = client_ip(request)
    if _defense_blocked(ip):
        # 封禁期内的 IP 统一拒绝（登录与注册同一口径）。
        raise ApiError(status.HTTP_403_FORBIDDEN, "IP_BLOCKED", "请求被拒绝")
    # 账号口径与 AuthService.login 的 normalize_email 一致（strip+lower），
    # 但不做格式校验，避免在登录前引入新的 422 路径。
    account = payload.email.strip().lower()
    try:
        result = auth_service(request).login(
            payload.email, payload.password, payload.device_name, ip,
            require_active_org=mobile,
        )
    except ApiError as exc:
        # 只有「邮箱或口令错误」（401）算登录失败；429 是已触发限流，不改其语义。
        if exc.status_code == status.HTTP_401_UNAUTHORIZED:
            _observe_login_defense(False, ip=ip, account=account)
        raise
    _observe_login_defense(True, ip=ip, account=account)
    if mobile:
        response.headers["Cache-Control"] = "no-store"
        return mobile_session_payload(result)
    set_session_cookies(request, response, result["session"])
    return session_payload(result)


@router.post("/auth/mobile/login")
def mobile_login(payload: LoginInput, request: Request, response: Response):
    # 显式移动入口不接受隐式 Web 语义；请求体里的 client 只能是 mobile。
    if payload.client != "mobile":
        payload.client = "mobile"
    return login(payload, request, response)


@router.post("/auth/refresh")
def refresh(request: Request, response: Response, payload: RefreshInput | None = None):
    mobile = payload is not None and payload.client == "mobile"
    raw = (
        (payload.refresh_token or "") if mobile and payload is not None
        else request.cookies.get(REFRESH_COOKIE, "")
    )
    if not raw:
        raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "缺少刷新令牌")
    result = auth_service(request).refresh(
        raw, client_ip(request), require_active_org=mobile, require_active_user=mobile,
    )
    if mobile:
        response.headers["Cache-Control"] = "no-store"
        return mobile_session_payload(result)
    set_session_cookies(request, response, result["session"])
    return session_payload(result)


@router.post("/auth/mobile/refresh")
def mobile_refresh(payload: RefreshInput, request: Request, response: Response):
    payload.client = "mobile"
    return refresh(request, response, payload)


@router.post("/auth/logout")
def logout(request: Request, response: Response, identity: dict = Depends(writable_identity)):
    auth_service(request).revoke_session(identity["user"]["id"], identity["session_id"])
    clear_session_cookies(response)
    return {"authenticated": False}


@router.post("/auth/mobile/logout")
def mobile_logout(request: Request, response: Response, identity: dict = Depends(writable_identity)):
    if identity["auth_source"] != "bearer":
        raise ApiError(status.HTTP_401_UNAUTHORIZED, "BEARER_REQUIRED", "移动端退出需要 Bearer access token")
    auth_service(request).revoke_session(identity["user"]["id"], identity["session_id"])
    response.headers["Cache-Control"] = "no-store"
    return {"authenticated": False, "revoked": True}


def _with_private_hints(request: Request, payload: dict, user: dict | None) -> dict:
    """只对 ADMIN_EMAIL 匹配的账户返回后台入口提示。

    普通用户、匿名会话与未配置 ADMIN_EMAIL 时都不得出现该字段——它不是权限
    判定（真正的门槛仍在 main.py 的 admin_surface_gate + require_admin），
    只是让被指定的管理员在登录后找得到入口；前台因此不需要任何公开后台链接。
    """
    settings = request.app.state.settings
    expected = (getattr(settings, "admin_email", "") or "").strip().lower()
    email = str((user or {}).get("email") or "").strip().lower()
    if expected and email and hmac.compare_digest(expected, email):
        payload["admin_entry"] = "/admin/login"
    return payload


@router.get("/auth/me")
def me(request: Request, identity: dict = Depends(current_identity)):
    return _with_private_hints(request, identity, identity.get("user"))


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


@router.post("/auth/send-verification")
def send_verification(request: Request, identity: dict = Depends(writable_identity)):
    """登录态自助补发验证邮件；邮箱取自会话用户，不接受客户端指定。"""
    try:
        return auth_service(request).send_verification_for_user(
            identity["user"]["id"], public_base_url(request, request.app.state.settings),
        )
    except ApiError as exc:
        # 429 附带真实发送状态：main.py 的通用处理器只渲染 ok/code/error，
        # 这里直接返回 JSONResponse 才能把 mode/last_delivery_result 带给前端。
        if exc.code == "EMAIL_RATE_LIMITED" and exc.extra:
            return JSONResponse(
                status_code=exc.status_code,
                content={"ok": False, "code": exc.code, "error": exc.message, **exc.extra},
            )
        raise


@router.post("/auth/password/forgot")
def forgot_password(payload: EmailInput, request: Request):
    delivery = auth_service(request).forgot_password(
        payload.email, public_base_url(request, request.app.state.settings), client_ip(request),
    )
    return {"accepted": True, "delivery": delivery}


@router.get("/auth/password/reset")
def reset_password_link(token: str, request: Request):
    """邮件里的重置链接是 GET：302 到账户页重置视图并带上 token。"""
    from urllib.parse import quote
    base = public_base_url(request, request.app.state.settings)
    return RedirectResponse(f"{base}/account/?mode=reset&token={quote(token)}", status_code=302)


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


@router.get("/auth/device/grants")
def device_grants(request: Request, identity: dict = Depends(current_identity)):
    return {"items": DeviceService(database(request)).list_grants(user_id=identity["user"]["id"])}


@router.delete("/auth/device/grants/{user_code}")
def device_grant_revoke(user_code: str, request: Request, identity: dict = Depends(writable_identity)):
    return DeviceService(database(request)).revoke_grant(
        user_id=identity["user"]["id"], user_code=user_code,
    )


@router.post("/desktop/approve")
def desktop_approve(payload: DeviceVerifyInput, request: Request, identity: dict = Depends(writable_identity)):
    db = database(request)
    result = desktop_license.approve(
        db, user_id=identity["user"]["id"], org_id=payload.org_id,
        user_code=payload.user_code, action=payload.action,
    )
    with db.transaction() as connection:
        write_audit(
            connection, org_id=payload.org_id, actor_type="user", actor_id=identity["user"]["id"],
            action="desktop.device.approve" if payload.action == "approve" else "desktop.device.deny",
            object_type="desktop_device", object_id=payload.user_code.upper(),
            after={"status": result["status"], "tier": result.get("tier")},
        )
    return result


@router.get("/desktop/devices")
def desktop_devices(request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        return desktop_license.list_devices(connection, user_id=identity["user"]["id"])


@router.delete("/desktop/devices/{device_id}")
def desktop_device_revoke(device_id: str, request: Request, identity: dict = Depends(writable_identity)):
    db = database(request)
    result = desktop_license.revoke_device(db, user_id=identity["user"]["id"], device_id=device_id)
    with db.transaction() as connection:
        write_audit(
            connection, org_id=None, actor_type="user", actor_id=identity["user"]["id"],
            action="desktop.device.revoke", object_type="desktop_device", object_id=device_id,
            after=result,
        )
    return result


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
    return PaymentService(database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", "")).create_order(
        user_id=identity["user"]["id"], org_id=org_id, plan_code=payload.plan_code, provider=payload.provider,
        idempotency_key=idempotency_key or "", base_url=public_base_url(request, settings),
        coupon_codes=payload.coupon_codes, use_balance=payload.use_balance,
    )


@router.get("/orgs/{org_id}/orders/{order_id}")
def get_order(org_id: str, order_id: str, request: Request, identity: dict = Depends(current_identity)):
    return PaymentService(database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", "")).get_order(
        identity["user"]["id"], org_id, order_id,
    )


@router.post("/orgs/{org_id}/orders/{order_id}/pay")
def pay_order(org_id: str, order_id: str, request: Request,
              identity: dict = Depends(writable_identity)):
    """去支付：按订单渠道拿支付参数（微信返回扫码 code_url）。"""
    return PaymentService(
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    ).create_payment(identity["user"]["id"], org_id, order_id)


@router.get("/orgs/{org_id}/entitlements")
def list_entitlements(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        rows = connection.execute(
            """SELECT id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms
            FROM mt_entitlements WHERE org_id=? ORDER BY created_at_ms DESC,id""", (org_id,),
        ).fetchall()
    return [dict(row) for row in rows]


@router.get("/orgs/{org_id}/balance")
def money_balance(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        return billing_accounts.balance_of(connection, org_id)


def _env_flag(name: str, default: bool = False) -> bool:
    value = os.environ.get(name)
    if value is None:
        return default
    return value.strip().lower() in {"1", "true", "yes", "on"}


def _recharge_state() -> dict:
    # 沙箱充值不接真实渠道，开启即等于「免费加余额」；生产环境强制关闭。
    enabled = _env_flag("MARGUERITE_RECHARGE_ENABLED") and not production_mode()
    return {
        "enabled": enabled, "channel_open": enabled, "mode": "sandbox" if enabled else "closed",
        "provider": "sandbox", "message": "沙箱充值通道（不接真实渠道）" if enabled else "充值通道未开放",
        "code": None if enabled else "RECHARGE_DISABLED",
    }


@router.get("/orgs/{org_id}/recharge")
def recharge_status(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
    return {"org_id": org_id, **_recharge_state()}


@router.post("/orgs/{org_id}/recharge", status_code=201)
def recharge(org_id: str, payload: RechargeInput, request: Request,
             identity: dict = Depends(writable_identity)):
    state = _recharge_state()
    if not state["enabled"]:
        raise ApiError(status.HTTP_503_SERVICE_UNAVAILABLE, "RECHARGE_DISABLED", "充值通道未开放")
    user_id = identity["user"]["id"]
    key = payload.idempotency_key or f"recharge-{new_id()}"
    db = database(request)
    with db.transaction() as connection:
        require_membership(connection, user_id, org_id, ("owner", "admin"))
        before = billing_accounts.balance_of(connection, org_id)["balance_minor"]
        result = billing_accounts.topup(
            connection, org_id=org_id, amount_minor=payload.amount_minor, idempotency_key=key,
            actor_type="user", actor_id=user_id, memo="沙箱充值",
        )
        after = billing_accounts.balance_of(connection, org_id)["balance_minor"]
        expected = before if result["duplicate"] else before + payload.amount_minor
        if after != expected:
            raise ApiError(500, "RECHARGE_READBACK", f"充值回读不一致 before={before} after={after}")
        bonus = {"rule": None, "stars": 0, "cards": 0, "rules": [], "stacked": False}
        if not result["duplicate"]:
            # 充值送（2026-11-14）：匹配、叠加、单用户上限与兑换记录都由
            # billing.recharge_bonus 统一裁决，接口层只负责幂等键与回读。
            bonus = recharge_bonus.apply(
                connection, org_id=org_id, user_id=user_id,
                amount_minor=payload.amount_minor, source_key=key,
            )
        write_audit(
            connection, org_id=org_id, actor_type="user", actor_id=user_id, action="balance.recharge",
            object_type="account", object_id=billing_accounts.org_account_id(org_id),
            before={"balance_minor": before},
            after={"balance_minor": after, "amount_minor": payload.amount_minor,
                   "provider": "sandbox", "idempotency_key": key, "duplicate": result["duplicate"],
                   "bonus": bonus},
        )
    return {"org_id": org_id, "amount_minor": payload.amount_minor, "balance_minor": after,
            "duplicate": result["duplicate"], "idempotency_key": key, "bonus": bonus, **state}


@router.get("/orgs/{org_id}/reset-cards")
def reset_cards(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    """组织卡包：可用数量、到期时间与来源（口令本身不可回读）。"""
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        return rewards.available_cards(connection, org_id=org_id)


@router.post("/orgs/{org_id}/reset-cards/use")
def use_reset_card(org_id: str, request: Request, identity: dict = Depends(writable_identity)):
    """不输入口令，直接使用最早到账的一张可用重置卡。"""
    user_id = identity["user"]["id"]
    with database(request).transaction() as connection:
        require_membership(connection, user_id, org_id, ("owner", "admin"))
        result = rewards.redeem_next_card(connection, org_id=org_id, user_id=user_id)
    return result


@router.get("/orgs/{org_id}/orders")
def list_orders(org_id: str, request: Request, limit: int = Query(default=DEFAULT_PAGE_LIMIT, ge=FIRST_PAGE, le=PAGE_LIMIT_MAX),
                identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        rows = connection.execute(
            """SELECT id,plan_code,amount_minor,payable_minor,balance_applied_minor,status,provider,
            created_at_ms,paid_at_ms FROM mt_orders WHERE org_id=? ORDER BY created_at_ms DESC,id LIMIT ?""",
            (org_id, limit),
        ).fetchall()
    return [dict(row) for row in rows]


def _shanghai_date(at_ms: int | None = None) -> str:
    moment = now_ms() if at_ms is None else at_ms
    return time.strftime("%Y-%m-%d", time.gmtime(moment / 1000 + 8 * 3600))


def _checkin_rows(connection, org_id: str, user_id: str) -> list[str]:
    rows = connection.execute(
        "SELECT checkin_date FROM mt_checkins WHERE org_id=? AND user_id=? ORDER BY checkin_date DESC",
        (org_id, user_id),
    ).fetchall()
    return [str(row[0]) for row in rows]


def _streak(dates: list[str], today: str) -> int:
    if not dates or dates[0] != today:
        return 0
    streak = 1
    cursor = date.fromisoformat(dates[0])
    for value in dates[1:]:
        expected = (cursor - timedelta(days=1)).isoformat()
        if value != expected:
            break
        streak += 1
        cursor = date.fromisoformat(value)
    return streak


def _checkin_state(connection, org_id: str, user_id: str) -> dict:
    enabled = _env_flag("MARGUERITE_CHECKIN_ENABLED")
    if not enabled:
        return {"enabled": False, "available": False, "checked_in_today": False,
                "code": "CHECKIN_DISABLED", "message": "签到功能未启用"}
    dates = _checkin_rows(connection, org_id, user_id)
    today = _shanghai_date()
    return {
        "enabled": True, "available": True, "checked_in_today": bool(dates and dates[0] == today),
        "today": today, "streak": _streak(dates, today), "total": len(dates),
        "last_checkin_date": dates[0] if dates else None,
        "stars": rewards.balance_of(connection, org_id),
    }


@router.get("/orgs/{org_id}/checkin")
def checkin_status(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        return {"org_id": org_id, **_checkin_state(connection, org_id, identity["user"]["id"])}


@router.post("/orgs/{org_id}/checkin", status_code=201)
def checkin(org_id: str, request: Request, identity: dict = Depends(writable_identity)):
    if not _env_flag("MARGUERITE_CHECKIN_ENABLED"):
        raise ApiError(status.HTTP_404_NOT_FOUND, "CHECKIN_DISABLED", "签到功能未启用")
    user_id = identity["user"]["id"]
    today = _shanghai_date()
    db = database(request)
    with db.transaction() as connection:
        require_membership(connection, user_id, org_id)
        cursor = connection.execute(
            """INSERT INTO mt_checkins(id,org_id,user_id,checkin_date,points,created_at_ms)
            VALUES(?,?,?,?,1,?) ON CONFLICT(org_id,user_id,checkin_date) DO NOTHING""",
            (new_id(), org_id, user_id, today, now_ms()),
        )
        duplicate = cursor.rowcount != 1
        if not duplicate:
            rewards.apply(
                connection, org_id=org_id, delta=1, kind="checkin",
                reason="每日签到", source_id=today, actor_type="user", actor_id=user_id,
            )
            write_audit(connection, org_id=org_id, actor_type="user", actor_id=user_id,
                        action="checkin.create", object_type="checkin",
                        object_id=f"{org_id}:{user_id}:{today}", after={"date": today, "points": 1})
        state = _checkin_state(connection, org_id, user_id)
    return {"org_id": org_id, "duplicate": duplicate, **state}


@router.get("/orgs/{org_id}/rewards")
def org_rewards(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    """账户侧星辰与重置卡：只返回当前用户所属组织的数据。"""
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        data = rewards.overview(connection, org_id=org_id)
        data["org_id"] = org_id
        data["star_balance"] = rewards.balance_of(connection, org_id)
        data["cards"] = [card for card in data["cards"] if card.get("status") in {"issued", "redeemed"}]
    return data


class ResetCardRedeemInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=4, max_length=40)


@router.post("/orgs/{org_id}/reset-cards/redeem")
def redeem_reset_card(org_id: str, payload: ResetCardRedeemInput, request: Request,
                      identity: dict = Depends(writable_identity)):
    with database(request).transaction() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        result = rewards.redeem_card(
            connection, org_id=org_id, code=payload.code, user_id=identity["user"]["id"],
        )
    return {**result, "message": "重置卡已兑付：本期已用额度已恢复"}


@router.get("/me/overview")
def me_overview(request: Request, identity: dict = Depends(current_identity)):
    """个人中心：档位、余额、当期额度与消耗、购买记录、登录设备。"""
    user = identity["user"]
    db = database(request)
    at = now_ms()
    orgs = []
    with db.connection() as connection:
        memberships = connection.execute(
            "SELECT org_id,role FROM mt_memberships WHERE user_id=? ORDER BY org_id", (user["id"],),
        ).fetchall()
        for membership in memberships:
            org_id = membership["org_id"]
            quotas = [
                {
                    **dict(row),
                    "available": max(0, int(row["granted"]) - int(row["consumed"])),
                }
                for row in connection.execute(
                    """SELECT unit,granted,consumed,soft_limit,hard_limit,period_start_ms,period_end_ms
                    FROM mt_quota_balances WHERE org_id=? AND period_start_ms<=? AND period_end_ms>?
                    ORDER BY unit""", (org_id, at, at),
                ).fetchall()
            ]
            orders = [
                dict(row) for row in connection.execute(
                    """SELECT id,plan_code,amount_minor,payable_minor,balance_applied_minor,status,provider,
                    created_at_ms,paid_at_ms FROM mt_orders WHERE org_id=? ORDER BY created_at_ms DESC,id LIMIT 20""",
                    (org_id,),
                ).fetchall()
            ]
            # 网关 24h 汇总：个人中心必须能回答「这一档今天用了多少、花了多少」。
            # 旧库可能还没有 gw_* 表：此时 return None（界面显示“无网关数据”），
            # 绝不用 0 冒充“没有消费”。
            gateway = None
            try:
                request_row = connection.execute(
                    """SELECT COUNT(*) AS requests,
                              COALESCE(SUM(CASE WHEN status='succeeded' THEN 1 ELSE 0 END),0) AS ok
                       FROM gw_requests WHERE org_id=? AND started_at_ms>=?""",
                    (org_id, at - 86_400_000),
                ).fetchone()
                usage_row = connection.execute(
                    """SELECT COALESCE(SUM(total_tokens),0) AS tokens,
                              COALESCE(SUM(amount_micros),0) AS micros
                       FROM gw_usage WHERE org_id=? AND created_at_ms>=?""",
                    (org_id, at - 86_400_000),
                ).fetchone()
                requests = int(request_row["requests"] or 0)
                gateway = {
                    "requests_24h": requests,
                    "success_rate_24h": (int(request_row["ok"] or 0) / requests) if requests else None,
                    "tokens_24h": int(usage_row["tokens"] or 0),
                    "amount_micros_24h": int(usage_row["micros"] or 0),
                }
            except Exception:  # noqa: BLE001 - 表不存在只表示没有网关数据
                gateway = None
            tier = tier_gate.resolve_org_tier(connection, org_id)
            # 管理员赠送/注册试用可能叠加多笔：个人中心逐笔列出到期时间，
            # 不能只展示 tier（tier 取最高档，会把较低档的赠送藏起来）。
            grants = [
                dict(row) for row in connection.execute(
                    """SELECT id,plan_code,days,status,starts_at_ms,ends_at_ms,granted_by
                    FROM mt_trials WHERE org_id=? AND status='active' AND ends_at_ms>?
                    ORDER BY ends_at_ms DESC""",
                    (org_id, at),
                ).fetchall()
            ]
            # 个人中心直接给出生效能力键，口径与 /orgs/{org_id}/features 同源（同一个 effective()）。
            features = [
                item["feature_key"]
                for item in billing_features.effective(connection, org_id=org_id, user_id=user["id"])
                if item.get("enabled")
            ]
            bound = connection.execute(
                "SELECT COUNT(*) AS n FROM desktop_devices WHERE org_id=? AND revoked_at_ms IS NULL",
                (org_id,),
            ).fetchone()
            org_row = connection.execute(
                "SELECT name,kind FROM mt_orgs WHERE id=?", (org_id,),
            ).fetchone()
            orgs.append({
                "org_id": org_id, "role": membership["role"],
                "name": org_row["name"] if org_row is not None else "",
                "kind": org_row["kind"] if org_row is not None else "organization",
                "tier": tier,
                "grants": grants,
                "features": features,
                "balance": billing_accounts.balance_of(connection, org_id),
                "quota": quotas, "orders": orders, "gateway": gateway,
                # 2026-11-14：个人中心要能直接回答「还能绑几台设备、还有几张重置卡」。
                "desktop_devices": {
                    "bound": int(bound["n"] if bound is not None else 0),
                    "limit": int(tier["plan"]["max_devices"]),
                },
                "reset_cards": rewards.available_cards(connection, org_id=org_id, at_ms=at),
            })
    return {"user": user, "orgs": orgs, "sessions": auth_service(request).list_sessions(user["id"])}


@router.get("/orgs/{org_id}/features")
def effective_features(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        return billing_features.effective(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/orgs/{org_id}/features/{feature_key}")
def check_feature(org_id: str, feature_key: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).connection() as connection:
        require_membership(connection, identity["user"]["id"], org_id)
        return billing_features.check(connection, org_id=org_id, user_id=identity["user"]["id"],
                                       feature_key=feature_key)


@router.get("/orgs/{org_id}/referral-code")
def referral_code(org_id: str, request: Request, identity: dict = Depends(current_identity)):
    with database(request).transaction() as connection:
        require_membership(connection, identity["user"]["id"], org_id, ("owner", "admin"))
        code = billing_referrals.code_for_org(connection, org_id)
    return {"org_id": org_id, "code": code}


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
    # 周期边界按业务时区切分：北京时间 00:00 = UTC 前一日 16:00。
    result["billing_timezone"] = BUSINESS_TIMEZONE
    result["period_boundary"] = "周期起点为 Asia/Shanghai 自然日/周/月 00:00（UTC 前一日 16:00）"
    return result


@router.post("/orgs/{org_id}/quota/{unit}/consume")
def consume_quota(org_id: str, unit: str, payload: UsageInput, request: Request,
                  identity: dict = Depends(writable_identity)):
    # TODO(#14 客户端自报用量)：当前 amount 完全由客户端上报，服务端无法核验真实用量。
    # 关闭这个缺口的正确路径是落地 API Key 体系（网关签发 key → 用量由网关侧计量），
    # 在此之前这里只做鉴权与幂等，不做用量真实性校验；缺口保留在交付报告里。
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
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    ).process_callback("sandbox", dict(request.headers), body)


@router.get("/payments/qr")
def payment_qr(data: str = Query(min_length=8, max_length=512),
               identity: dict = Depends(current_identity)):
    """把渠道返回的支付链接渲染成二维码 SVG。

    只接受 weixin:// 支付链接，避免被当成通用二维码生成器；
    未安装 segno 时明确 503，由前端降级成「复制链接」而不是空白图。
    """
    import io

    if not data.startswith("weixin://"):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "QR_PAYLOAD_INVALID", "只支持微信支付链接")
    try:
        import segno
    except ImportError as exc:
        raise ApiError(
            status.HTTP_503_SERVICE_UNAVAILABLE, "QR_UNAVAILABLE",
            "未安装 segno：请执行 pip install -r server/requirements.txt",
        ) from exc
    buffer = io.BytesIO()
    segno.make(data, error="m").save(buffer, kind="svg", scale=6, border=2)
    return Response(content=buffer.getvalue(), media_type="image/svg+xml",
                    headers={"Cache-Control": "no-store"})


@router.post("/payments/wechat/callback")
async def wechat_callback(request: Request):
    body = await request.body()
    result = PaymentService(
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    ).process_callback("wechat", dict(request.headers), body)
    # 微信要求 200 + 该结构；重复回调也必须回 SUCCESS，否则会持续重推。
    return {"code": "SUCCESS", "message": "成功", "order_status": result["order"]["status"]}


@router.post("/payments/alipay/callback")
async def alipay_callback(request: Request):
    body = await request.body()
    PaymentService(
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    ).process_callback("alipay", dict(request.headers), body)
    # 支付宝异步通知要求回纯文本 success；否则会持续重推。
    return Response(content="success", media_type="text/plain")


@router.post("/payments/{provider}/callback")
async def unsupported_provider_callback(provider: str, request: Request):
    if provider == "sandbox":
        raise ApiError(status.HTTP_409_CONFLICT, "ROUTE_CONFLICT", "沙箱回调应使用固定路由")
    if provider == "wechat":
        raise ApiError(status.HTTP_409_CONFLICT, "ROUTE_CONFLICT", "微信回调应使用固定路由")
    if provider == "alipay":
        raise ApiError(status.HTTP_409_CONFLICT, "ROUTE_CONFLICT", "支付宝回调应使用固定路由")
    raise ApiError(status.HTTP_501_NOT_IMPLEMENTED, "PAYMENT_PROVIDER_NOT_CONFIGURED", "真实支付 provider 未配置")
