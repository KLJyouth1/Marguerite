from __future__ import annotations

from contextlib import closing, contextmanager
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
import hashlib
import json
import logging
import os
import re
import secrets
import smtplib
import sqlite3
import subprocess
from pathlib import Path
from typing import Literal
import uuid

from fastapi import APIRouter, Depends, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel, ConfigDict, Field, field_validator

from .auth import (
    ADMIN_KEY_LENGTH, COOKIE_NAME, LOGIN_LOCK_MINUTES, LOGIN_MAX_FAILURES,
    MFA_LOCK_MINUTES, MFA_MAX_FAILURES, PENDING_SESSION_MINUTES,
    check_login_limit, clear_admin_cookie, clear_login_limit, complete_admin_mfa, create_admin_session,
    front_account_allows_admin, log_admin_surface_denied,
    login_limit_key, normalize_admin_key, record_login_failure, require_admin,
    require_admin_pending, require_roles, session_key, set_admin_cookie, verify_password,
    write_admin_audit,
)
from .audit import write_audit
from .billing.features import assert_tier_monotonic, set_tier_features, sync_plan_features
from .db import connect
from .config import mail_status
from .email_templates import (
    TEMPLATES,
    TEMPLATE_VARIABLES,
    load_overrides,
    render_email,
    validate_template,
)
from .envfile import read_env, update_env
from .errors import ApiError
from .multitenant.api import ACCESS_COOKIE as MT_ACCESS_COOKIE
from .multitenant.api import client_ip
from .multitenant.api import current_identity as mt_current_identity
from .multitenant.api import database as multitenant_database
from .multitenant.base_url import base_url_warning, cookie_secure_for_request, public_base_url
from .multitenant.payments import PaymentService
from .multitenant.wechat_pay import config_status as wechat_config_status
from .storage import export_license_tiers, tier_dict

router = APIRouter()
TZ_UTC_8 = timezone(timedelta(hours=8))
logger = logging.getLogger(__name__)


def _observe_login_defense(ok: bool, *, ip: str, account: str) -> None:
    """把一次管理员登录结果影子记录进超脑防御引擎（fail-open）。

    本轮只做影子记录：**不**根据引擎结论拦截登录（enforce 切换属用户决策）。
    防御记录失败绝不能影响登录语义，因此整体包在 try/except 里并落 warning 日志。
    """
    if not ip or not account:
        return
    try:
        from .superbrain.defense_api import get_engine

        engine = get_engine()
        if ok:
            engine.record_login_success(ip=ip, account=account)
        else:
            engine.record_login_failure(ip=ip, account=account)
    except Exception:  # noqa: BLE001 - 防御记录失败不得让登录失败或抛 500
        logger.warning("superbrain defense record failed (fail-open) ip=%s account=%s", ip, account, exc_info=True)

# 可签发的功能键以 mt_feature_catalog 为唯一清单（见 app/billing/features.py），
# 这里不再维护第二份白名单。真正会被端上拦的键由 server/app/asset_auth.py 与
# gui/src-tauri/src/licensing.rs 判定；`support.commercial` 是保留键，只签发不售卖。
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")

# HARDCODED-CONSTANTS
# 认证库连接忙等上限（毫秒）。
BUSY_TIMEOUT_MS = 30_000


def now() -> datetime:
    return datetime.now(TZ_UTC_8)


def timestamp(value: datetime | None = None) -> str:
    return (value or now()).isoformat(timespec="seconds")


def audit(connection: sqlite3.Connection, request: Request, action: str, target: str, result: str, detail: dict) -> None:
    write_audit(connection, request, action, target, result, detail)


class LoginInput(BaseModel):
    username: str = Field(default="owner", min_length=1, max_length=100)
    password: str = Field(min_length=1, max_length=300)


class AdminKeyInput(BaseModel):
    key: str = Field(min_length=ADMIN_KEY_LENGTH, max_length=ADMIN_KEY_LENGTH + 400)


class TierInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    name: str = Field(min_length=1, max_length=200)
    price: float | int | None = Field(default=None, ge=0)
    currency: Literal["CNY"] = "CNY"
    scope: Literal["individual", "organization", "all"]
    features: list[str] = Field(max_length=100)
    # 门禁机器键。不传 = 不改动现有 feature_keys_json（向后兼容旧后台表单）。
    feature_keys: list[str] | None = Field(default=None, max_length=100)
    note: str = Field(min_length=1, max_length=1000)
    min_members: int | None = Field(default=None, ge=0)
    max_members: int | None = Field(default=None, ge=0)


class ReviewInput(BaseModel):
    status: Literal["approved", "rejected"]
    note: str = Field(default="", max_length=1000)
    tier_id: str = Field(default="personal_noncommercial", min_length=1, max_length=128)


class SmtpInput(BaseModel):
    host: str = Field(default="", max_length=300)
    port: int = Field(default=587, ge=1, le=65535)
    tls: bool = True
    username: str = Field(default="", max_length=300)
    password: str = Field(default="", max_length=500)
    from_address: str = Field(default="", max_length=300)
    reply_to: str = Field(default="", max_length=300)
    # 2026-11-14：只配 SMTP 但不切模式，验证邮件仍走 sandbox（永远收不到）。
    # 因此把模式显式暴露为配置项；None 表示保持当前值，避免旧客户端误改。
    mail_mode: Literal["sandbox", "smtp"] | None = None


class SiteInput(BaseModel):
    site_base_url: str = Field(default="", max_length=2000)


class PaymentInput(BaseModel):
    mchid: str = Field(default="", max_length=200)
    appid: str = Field(default="", max_length=200)
    api_v3_key: str = Field(default="", max_length=500)
    cert_path: str = Field(default="", max_length=1000)
    platform_cert_path: str = Field(default="", max_length=1000)
    cert_serial: str = Field(default="", max_length=300)
    notify_url: str = Field(default="", max_length=1000)


class EmailSendInput(BaseModel):
    type: Literal["registration_verification", "review_notification", "invite", "marketing"]
    recipient: str
    data: dict = Field(default_factory=dict)

    @field_validator("recipient")
    @classmethod
    def valid_recipient(cls, value: str) -> str:
        value = value.strip().lower()
        if not EMAIL_RE.fullmatch(value):
            raise ValueError("收件人邮箱无效")
        return value


class EmailTemplateInput(BaseModel):
    subject: str = Field(min_length=1, max_length=300)
    body: str = Field(min_length=1, max_length=20000)


class EmailPreviewInput(BaseModel):
    data: dict = Field(default_factory=dict)


class AccountEmailInput(BaseModel):
    email: str = Field(max_length=320)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        value = value.strip().lower()
        if not EMAIL_RE.fullmatch(value):
            raise ValueError("邮箱无效")
        return value


class TierPriceInput(BaseModel):
    price: float | int | None = Field(default=None, ge=0)
    currency: Literal["CNY"] = "CNY"


class ApplicationInput(BaseModel):
    email: str
    reason: str = Field(default="", max_length=2000)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        value = value.strip().lower()
        if not EMAIL_RE.fullmatch(value):
            raise ValueError("邮箱无效")
        return value


class RedeemInput(BaseModel):
    code: str = Field(min_length=8, max_length=200)
    email: str

    @field_validator("email")
    @classmethod
    def normalize_email(cls, value: str) -> str:
        return value.strip().lower()


class ConsentInput(BaseModel):
    email: str

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        value = value.strip().lower()
        if not EMAIL_RE.fullmatch(value):
            raise ValueError("邮箱无效")
        return value


@router.post("/api/admin/login")
def login(payload: LoginInput, request: Request):
    """第一因子：只发待验证会话，不直接给后台权限。"""
    settings = request.app.state.settings
    # 配置 ADMIN_EMAIL 后，口令 API 也要求先完成前台账户登录，避免绕过
    # /admin/login 页面直接发请求。未配置时保留旧的 API 兼容路径。
    if settings.admin_email and not front_account_allows_admin(request):
        log_admin_surface_denied(settings, request, "admin_login_api_without_front_account")
        raise ApiError(401, "FRONT_ACCOUNT_REQUIRED", "请先登录前台账户完成身份验证")
    limit_key = login_limit_key(payload.username, request, settings)
    with closing(connect(settings.database_url)) as connection:
        if check_login_limit(connection, limit_key):
            write_admin_audit(connection, request, payload.username, "admin.login.password", "admin_user", payload.username, "locked", {"reason": "rate_limit"})
            connection.commit()
            raise ApiError(429, "ADMIN_LOGIN_RATE_LIMITED", "登录失败次数过多，请稍后再试")
        user = connection.execute("SELECT * FROM admin_users WHERE username=?", (payload.username,)).fetchone()
        valid = bool(user and not user["disabled_at"] and verify_password(payload.password, user["password_hash"]))
        # 影子记录口径与 login_limit_key 一致：IP 用 client_ip，账号 strip+lower。
        observe_ip = client_ip(request)
        observe_account = payload.username.strip().lower()
        if not valid:
            record_login_failure(connection, limit_key, max_failures=LOGIN_MAX_FAILURES, lock_minutes=LOGIN_LOCK_MINUTES)
            _observe_login_defense(False, ip=observe_ip, account=observe_account)
            write_admin_audit(connection, request, payload.username, "admin.login.password", "admin_user", payload.username, "denied", {"reason": "bad_credentials"})
            connection.commit()
            # 不区分“用户不存在”和“口令错误”，避免枚举管理员账号。
            raise ApiError(401, "UNAUTHORIZED", "管理员用户名或口令错误")
        _observe_login_defense(True, ip=observe_ip, account=observe_account)
        if not user["key_hash"]:
            write_admin_audit(connection, request, user["id"], "admin.login.password", "admin_user", user["id"], "blocked", {"reason": "key_not_provisioned"})
            connection.commit()
            raise ApiError(409, "ADMIN_KEY_NOT_PROVISIONED", "该管理员尚未生成 168 位密钥；请超管先在后台生成并发放")
        clear_login_limit(connection, limit_key)
        raw_session_id, csrf = create_admin_session(connection, user, request, mfa_verified=False)
        write_admin_audit(connection, request, user["id"], "admin.login.password", "admin_user", user["id"], "pending_mfa", {"role": user["admin_role"], "session_ttl_minutes": PENDING_SESSION_MINUTES})
        connection.commit()
    response = JSONResponse({
        "authenticated": False, "mfa_required": True, "csrf_token": csrf,
        "admin_role": user["admin_role"], "username": user["username"],
        "next": "/admin/key",
    })
    set_admin_cookie(response, raw_session_id, settings, request, pending=True)
    return response


@router.post("/api/admin/login/key")
def login_key(payload: AdminKeyInput, request: Request, identity: dict = Depends(require_admin_pending)):
    """第二因子：上传/粘贴 168 位密钥文件，成功后会话才可访问后台。"""
    settings = request.app.state.settings
    if identity["auth_source"] != "admin_ui" or not identity.get("session_id"):
        raise ApiError(400, "MFA_SESSION_REQUIRED", "二次验证只接受后台登录页创建的待验证会话")
    try:
        key = normalize_admin_key(payload.key)
    except ValueError as exc:
        raise ApiError(422, "ADMIN_KEY_FORMAT_INVALID", str(exc)) from exc
    limit_key = login_limit_key(identity["username"], request, settings, prefix="mfa")
    observe_ip = client_ip(request)
    observe_account = identity["username"].strip().lower()
    with closing(connect(settings.database_url)) as connection:
        if check_login_limit(connection, limit_key):
            write_admin_audit(connection, request, identity["admin_user_id"], "admin.login.key", "admin_user", identity["admin_user_id"], "locked", {"reason": "rate_limit"})
            connection.commit()
            raise ApiError(429, "ADMIN_KEY_RATE_LIMITED", "密钥验证失败次数过多，请稍后再试")
        user = connection.execute("SELECT * FROM admin_users WHERE id=?", (identity["admin_user_id"],)).fetchone()
        if user is None or user["disabled_at"] or not user["key_hash"]:
            raise ApiError(401, "UNAUTHORIZED", "管理员密钥不可用")
        if not verify_password(key, user["key_hash"]):
            record_login_failure(connection, limit_key, max_failures=MFA_MAX_FAILURES, lock_minutes=MFA_LOCK_MINUTES)
            _observe_login_defense(False, ip=observe_ip, account=observe_account)
            write_admin_audit(connection, request, identity["admin_user_id"], "admin.login.key", "admin_user", identity["admin_user_id"], "denied", {"reason": "bad_key"})
            connection.commit()
            raise ApiError(401, "ADMIN_KEY_INVALID", "管理员密钥不正确")
        _observe_login_defense(True, ip=observe_ip, account=observe_account)
        clear_login_limit(connection, limit_key)
        complete_admin_mfa(connection, identity["session_id"])
        write_admin_audit(connection, request, identity["admin_user_id"], "admin.login.key", "admin_user", identity["admin_user_id"], "verified", {"key_fingerprint": user["key_fingerprint"]})
        connection.commit()
    response = JSONResponse({
        "authenticated": True, "mfa_verified": True, "csrf_token": identity["csrf_token"],
        "admin_role": identity["admin_role"], "username": identity["username"],
    })
    # 重新下发同名 cookie，把浏览器端有效期从 10 分钟延长到完整会话。
    set_admin_cookie(response, request.cookies.get(COOKIE_NAME, ""), settings, request, pending=False)
    return response


@router.get("/api/admin/login/status")
def login_status(request: Request):
    identity = require_admin_pending(request)
    return {
        "authenticated": True, "mfa_verified": identity["mfa_verified"],
        "csrf_token": identity["csrf_token"], "admin_role": identity["admin_role"],
        "username": identity["username"],
    }


def site_payload(request: Request) -> dict:
    settings = request.app.state.settings
    return {
        "site_base_url": settings.site_base_url,
        "effective_base_url": public_base_url(request, settings),
        "warning": base_url_warning(settings.site_base_url),
        "cookie_secure": cookie_secure_for_request(request, settings),
    }


@router.get("/api/admin/site")
def get_site(request: Request, _: None = Depends(require_admin)):
    return site_payload(request)


@router.put("/api/admin/site")
def put_site(payload: SiteInput, request: Request, _: dict = Depends(require_roles("owner"))):
    settings = request.app.state.settings
    previous = settings.site_base_url
    value = payload.site_base_url.strip().rstrip("/")
    update_env({"SITE_BASE_URL": value})
    settings.site_base_url = value
    with closing(connect(settings.database_url)) as connection:
        audit(connection, request, "site.base_url.update", "site", "updated", {"previous": previous, "current": value})
        connection.commit()
    return site_payload(request)


@router.post("/api/admin/logout")
def logout(request: Request, identity: dict = Depends(require_admin_pending)):
    if identity["session_id"]:
        with closing(connect(request.app.state.settings.database_url)) as connection:
            connection.execute("UPDATE admin_sessions SET revoked_at=? WHERE id=? AND revoked_at IS NULL", (timestamp(), identity["session_id"]))
            connection.commit()
    response = JSONResponse({"authenticated": False})
    clear_admin_cookie(response, request.app.state.settings, request)
    return response


@router.get("/api/admin/session")
def session(identity: dict = Depends(require_admin)):
    return {
        "authenticated": True, "mfa_verified": True, "csrf_token": identity["csrf_token"],
        "admin_role": identity["admin_role"], "username": identity["username"],
    }


def _sync_plan_price(connection, tier_id: str, price_cents: int | None) -> None:
    """档位价是展示真源；关联计划价必须跟随，避免官网与订单两套价格。"""
    row = connection.execute(
        "SELECT code FROM mt_plans WHERE tier_id=? ORDER BY price_minor,code LIMIT 1", (tier_id,)
    ).fetchone()
    if row is None:
        return
    connection.execute(
        "UPDATE mt_plans SET price_minor=?,updated_at_ms=? WHERE code=?",
        (0 if price_cents is None else int(price_cents), int(now().timestamp() * 1000), row["code"]),
    )


@router.put("/api/admin/license-tiers/{tier_id}")
def update_tier(tier_id: str, payload: TierInput, request: Request, _: dict = Depends(require_roles("owner"))):
    settings = request.app.state.settings
    price_cents = None if payload.price is None else round(float(payload.price) * 100)
    feature_keys = None
    with closing(connect(settings.database_url)) as connection:
        if payload.feature_keys is not None:
            feature_keys = list(dict.fromkeys(payload.feature_keys))
            known = {
                row["key"] for row in connection.execute("SELECT key FROM mt_feature_catalog").fetchall()
            }
            unknown = [key for key in feature_keys if key not in known]
            if unknown:
                raise ApiError(
                    422,
                    "FEATURE_KEY_UNKNOWN",
                    "不可签发的功能键：" + ", ".join(unknown),
                )
        assignments = "name=?, price_cents=?, currency=?, scope=?, features_json=?, note=?, min_members=?, max_members=?"
        params: list[object] = [
            payload.name, price_cents, payload.currency, payload.scope,
            json.dumps(payload.features, ensure_ascii=False), payload.note,
            payload.min_members, payload.max_members,
        ]
        params.append(tier_id)
        cursor = connection.execute(f"UPDATE license_tiers SET {assignments} WHERE id=?", params)
        if cursor.rowcount == 0:
            raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
        _sync_plan_price(connection, tier_id, price_cents)
        if feature_keys is not None:
            # 权益真源是授权档；统一入口写档位并同步计划缓存，再校验阶梯单调性。
            set_tier_features(connection, tier_id, feature_keys)
            assert_tier_monotonic(connection)
        else:
            sync_plan_features(connection, tier_id)
        audit(connection, request, "license_tier.update", tier_id, "updated",
              {"price_cents": price_cents, "feature_keys": feature_keys})
        connection.commit()
        export_license_tiers(connection, settings.license_tiers_json_file)
        row = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
    return tier_dict(row)


@router.put("/api/admin/license-tiers/{tier_id}/price")
def update_tier_price(tier_id: str, payload: TierPriceInput, request: Request,
                      _: dict = Depends(require_roles("owner"))):
    """只改价格，不动 note。note（首版定价说明）必须已存在，否则拒绝。"""
    settings = request.app.state.settings
    price_cents = None if payload.price is None else round(float(payload.price) * 100)
    with closing(connect(settings.database_url)) as connection:
        before = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
        if before is None:
            raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
        note = (before["note"] or "").strip()
        if not note:
            raise ApiError(409, "TIER_NOTE_REQUIRED", "档位缺少「首版定价」备注，禁止改价")
        connection.execute(
            "UPDATE license_tiers SET price_cents=?,currency=? WHERE id=?",
            (price_cents, payload.currency, tier_id),
        )
        _sync_plan_price(connection, tier_id, price_cents)
        after = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
        if after["price_cents"] != price_cents or (after["note"] or "") != before["note"]:
            raise ApiError(500, "TIER_PRICE_READBACK", "档位改价后回读不一致")
        audit(connection, request, "license_tier.price.update", tier_id, "updated",
              {"before_price_cents": before["price_cents"], "price_cents": price_cents,
               "note_preserved": True})
        connection.commit()
        export_license_tiers(connection, settings.license_tiers_json_file)
    return tier_dict(after)


@router.get("/api/admin/smtp")
def get_smtp(_: None = Depends(require_admin)):
    status = mail_status()
    return {
        "host": os.environ.get("SMTP_HOST", ""),
        "port": int(os.environ.get("SMTP_PORT", "587")),
        "tls": os.environ.get("SMTP_TLS", "true").lower() == "true",
        "implicit_tls": int(os.environ.get("SMTP_PORT", "587")) == 465,
        "username": os.environ.get("SMTP_USERNAME", ""),
        "password_configured": bool(os.environ.get("SMTP_PASSWORD")),
        "from_address": os.environ.get("SMTP_FROM", ""),
        "reply_to": os.environ.get("SMTP_REPLY_TO", ""),
        "mail_mode": status["mode"],
        "configured": bool(os.environ.get("SMTP_HOST") and os.environ.get("SMTP_PORT") and os.environ.get("SMTP_FROM")),
        "ready": status["ready"],
        "delivers_mail": status["delivers_mail"],
        "missing": status["missing"],
        "detail": status["detail"],
        "unconfigured_code": "SMTP_NOT_CONFIGURED",
    }


@router.put("/api/admin/smtp")
def put_smtp(payload: SmtpInput, request: Request, _: dict = Depends(require_roles("owner"))):
    updates = {
        "SMTP_HOST": payload.host, "SMTP_PORT": str(payload.port), "SMTP_TLS": str(payload.tls).lower(),
        "SMTP_USERNAME": payload.username, "SMTP_FROM": payload.from_address, "SMTP_REPLY_TO": payload.reply_to,
    }
    if payload.password:
        updates["SMTP_PASSWORD"] = payload.password
    if payload.mail_mode is not None:
        updates["MT_MAIL_MODE"] = payload.mail_mode
    update_env(updates)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        audit(connection, request, "smtp.update", "smtp", "updated", {
            "host": payload.host, "password_changed": bool(payload.password),
            "mail_mode": payload.mail_mode or os.environ.get("MT_MAIL_MODE", "sandbox"),
        })
        connection.commit()
    return get_smtp()


@router.post("/api/admin/smtp/test")
def test_smtp(_: dict = Depends(require_roles("owner"))):
    """真实验证 SMTP 连通性：只做连接 + EHLO + 可选 login，不发邮件。

    返回 {reachable, authenticated, tls_mode, detail}；配置缺失或连通失败时
    reachable 为 False，不抛错，便于管理台如实显示“尚未验证/验证失败”而非静态文案。
    tls_mode 取值：implicit（465 隐式 TLS）、starttls、none。
    """
    host = os.environ.get("SMTP_HOST", "")
    try:
        port = int(os.environ.get("SMTP_PORT", "587"))
    except ValueError:
        return {"reachable": False, "authenticated": False, "tls_mode": "none",
                "detail": "SMTP 端口不是有效数字"}
    tls = os.environ.get("SMTP_TLS", "true").lower() == "true"
    tls_mode = "implicit" if port == 465 else ("starttls" if tls else "none")
    if not host or not os.environ.get("SMTP_FROM", ""):
        return {"reachable": False, "authenticated": False, "tls_mode": tls_mode,
                "detail": "SMTP 未配置：缺少 SMTP_HOST 或 SMTP_FROM"}
    username = os.environ.get("SMTP_USERNAME", "")
    try:
        with _open_smtp(host, port, tls) as smtp:
            code, _ = smtp.ehlo()
            if not 200 <= code < 300:
                return {"reachable": False, "authenticated": False, "tls_mode": tls_mode,
                        "detail": f"SMTP EHLO 未通过（{code}）"}
            authenticated = False
            if username:
                smtp.login(username, os.environ.get("SMTP_PASSWORD", ""))
                authenticated = True
    except (OSError, smtplib.SMTPException) as exc:
        return {"reachable": False, "authenticated": False, "tls_mode": tls_mode,
                "detail": f"SMTP 连接失败：{type(exc).__name__}：{exc}"}
    if authenticated:
        detail = f"SMTP 连接成功（{host}:{port}，{tls_mode}），账号已通过验证"
    else:
        detail = f"SMTP 连接成功（{host}:{port}，{tls_mode}），未配置登录账号"
    return {"reachable": True, "authenticated": authenticated, "tls_mode": tls_mode, "detail": detail}


PAYMENT_ENV = {
    "mchid": "WECHAT_MCHID", "appid": "WECHAT_APPID", "cert_path": "WECHAT_CERT_PATH",
    "platform_cert_path": "WECHAT_PLATFORM_CERT_PATH",
    "cert_serial": "WECHAT_CERT_SERIAL", "notify_url": "WECHAT_NOTIFY_URL",
}


def payment_configured() -> bool:
    keys = [*PAYMENT_ENV.values(), "WECHAT_APIV3_KEY"]
    return all(os.environ.get(key, "") for key in keys)


@router.get("/api/admin/payment")
def get_payment(_: None = Depends(require_admin)):
    result = {field: os.environ.get(key, "") for field, key in PAYMENT_ENV.items()}
    result["api_v3_key_configured"] = bool(os.environ.get("WECHAT_APIV3_KEY"))
    status = wechat_config_status()
    result["configured"] = status["configured"]
    result["mode"] = "wechat_native" if status["configured"] else "unconfigured"
    # 缺什么、为什么不可用：只回字段名与原因，不回任何密钥值。
    result["missing"] = status["missing"]
    result["issues"] = status["issues"]
    result["unconfigured_code"] = "PAYMENT_NOT_CONFIGURED"
    return result


def _validate_payment_save(payload: PaymentInput) -> None:
    """保存前校验新值（只校验本次提交的非空字段；空字段表示保持原值，不校验）。

    曾有事故：AppID 栏被存成管理员账号名（非 wx 开头），且保存时空字段会把
    已存的其它项清空。两项都在这里堵住：格式不对直接 422 拒绝写入；空字段
    一律不写入 .env。"""
    if payload.appid and not re.fullmatch(r"wx[0-9a-f]{16}", payload.appid):
        raise ApiError(422, "PAYMENT_CONFIG_INVALID",
                       "AppID 格式错误：微信 AppID 以 wx 开头、共 18 位（wx + 16 位十六进制字符），请填写微信开放平台的 AppID，不是管理员账号名")
    if payload.mchid and not payload.mchid.isdigit():
        raise ApiError(422, "PAYMENT_CONFIG_INVALID", "商户号格式错误：微信商户号为纯数字")
    if payload.api_v3_key and len(payload.api_v3_key.encode("utf-8")) != 32:
        raise ApiError(422, "PAYMENT_CONFIG_INVALID", "APIv3 密钥必须是 32 字节")
    if payload.notify_url and not payload.notify_url.startswith("https://"):
        raise ApiError(422, "PAYMENT_CONFIG_INVALID", "回调地址必须是 https:// 开头的公网地址")
    if payload.cert_path and not os.path.isfile(payload.cert_path):
        raise ApiError(422, "PAYMENT_CONFIG_INVALID", "商户证书文件不存在：请先把证书上传到服务器，再填写服务器上的真实路径")
    if payload.platform_cert_path and not os.path.isfile(payload.platform_cert_path):
        raise ApiError(422, "PAYMENT_CONFIG_INVALID", "微信平台证书文件不存在：请先把证书上传到服务器，再填写服务器上的真实路径")


@router.put("/api/admin/payment")
def put_payment(payload: PaymentInput, request: Request, _: dict = Depends(require_roles("owner"))):
    _validate_payment_save(payload)
    # 空字段 = 保持已保存的值，不覆盖。旧写法把全部字段（含空串）原样写入 .env，
    # 只填一项保存就会把其余已填项清空；APIv3 密钥之前已是这个语义（留空不变），
    # 现将其扩展到全部字段。想清空某项须由运维直接改服务器 .env。
    updates = {key: getattr(payload, field) for field, key in PAYMENT_ENV.items()
               if getattr(payload, field)}
    if payload.api_v3_key:
        updates["WECHAT_APIV3_KEY"] = payload.api_v3_key
    if not updates:
        raise ApiError(422, "PAYMENT_CONFIG_EMPTY", "没有可写入的支付配置字段（空字段表示保持原值，不会清空已有配置）")
    update_env(updates)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        audit(connection, request, "payment.update", "wechat", "updated", {"secret_changed": bool(payload.api_v3_key)})
        connection.commit()
    return get_payment()


class WechatOrderInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    plan_code: str = Field(min_length=1, max_length=100)
    org_id: str | None = Field(default=None, max_length=100)
    idempotency_key: str | None = Field(default=None, max_length=200)


def site_identity(request: Request) -> dict:
    """官网支付只认站点会话（mt_access cookie 或 Bearer），未登录给可读的 401。"""
    scheme, _, bearer = request.headers.get("authorization", "").partition(" ")
    has_credential = bool(request.cookies.get(MT_ACCESS_COOKIE)) or (
        scheme.lower() == "bearer" and bool(bearer)
    )
    if not has_credential:
        raise ApiError(401, "SESSION_REQUIRED", "请先登录站点账号后再发起支付")
    return mt_current_identity(request)


def resolve_order_org(connection, user_id: str, requested: str | None) -> str:
    """缺省取第一个 owner/admin 组织；显式指定但无资格时 403，不回落默认组织。"""
    if requested:
        row = connection.execute(
            """SELECT m.role FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
            WHERE m.user_id=? AND m.org_id=? AND o.status='active'""",
            (user_id, requested),
        ).fetchone()
        if row is None or row["role"] not in {"owner", "admin"}:
            raise ApiError(403, "ORG_FORBIDDEN", "当前账号无权为该组织下单")
        return requested
    row = connection.execute(
        """SELECT m.org_id FROM mt_memberships m JOIN mt_orgs o ON o.id=m.org_id
        WHERE m.user_id=? AND o.status='active' AND m.role IN ('owner','admin')
        ORDER BY m.org_id LIMIT 1""",
        (user_id,),
    ).fetchone()
    if row is None:
        raise ApiError(403, "ORG_FORBIDDEN", "当前账号没有可下单的组织")
    return row["org_id"]


@router.post("/api/payments/wechat/orders")
def create_wechat_order(payload: WechatOrderInput, request: Request,
                        identity: dict = Depends(site_identity)):
    """官网收银台下单：走多租户 PaymentService 的真实微信 Native 链路。"""
    user_id = identity["user"]["id"]
    db = multitenant_database(request)
    with db.connection() as connection:
        org_id = resolve_order_org(connection, user_id, payload.org_id)
    service = PaymentService(db, sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""))
    order = service.create_order(
        user_id=user_id, org_id=org_id, plan_code=payload.plan_code, provider="wechat",
        idempotency_key=payload.idempotency_key or uuid.uuid4().hex,
        base_url=public_base_url(request, request.app.state.settings), self_serve=True,
    )
    bundle = service.create_payment(user_id, org_id, order["id"])
    payment = bundle["payment"]
    order = bundle["order"]
    return {
        "order_id": order["id"],
        "provider": "wechat",
        "code_url": payment["code_url"],
        "amount_minor": order["amount_minor"],
        "payable_minor": order["payable_minor"],
        "currency": order["currency"],
        "order": order,
    }


@router.post("/api/payments/wechat/notify")
async def wechat_notify(request: Request):
    """微信支付回调：先取原始报文，再交给真实验签/解密链路。"""
    raw_body = await request.body()
    PaymentService(
        multitenant_database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    ).process_callback("wechat", dict(request.headers), raw_body)
    return {"code": "SUCCESS", "message": "成功"}


@contextmanager
def _open_smtp(host: str, port: int, tls: bool):
    """打开 SMTP 连接：465 端口走隐式 TLS（SMTP_SSL），其余端口保持 SMTP + STARTTLS。

    465 是隐式 TLS 端口，SMTP + starttls() 在此端口上必然握手失败；
    tls 配置只对非 465 端口有意义，465 下忽略。
    """
    if port == 465:
        with smtplib.SMTP_SSL(host, port, timeout=10) as smtp:
            yield smtp
    else:
        with smtplib.SMTP(host, port, timeout=10) as smtp:
            if tls:
                smtp.starttls()
            yield smtp


def record_email(settings, kind: str, recipient: str, result: str, reason: str = "", base_url_snapshot: str = "") -> None:
    with closing(connect(settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO email_messages (at, type, recipient, template, result, failure_reason, retry_count, provider_message_id, base_url_snapshot) VALUES (?, ?, ?, ?, ?, ?, 0, NULL, ?)",
            (timestamp(), kind, recipient, kind, result, reason, base_url_snapshot),
        )
        connection.commit()


@router.post("/api/admin/email/send")
def send_email(payload: EmailSendInput, request: Request, _: dict = Depends(require_roles("owner", "operator"))):
    settings = request.app.state.settings
    snapshot = public_base_url(request, settings)
    host = os.environ.get("SMTP_HOST", "")
    from_address = os.environ.get("SMTP_FROM", "")
    if not host or not os.environ.get("SMTP_PORT") or not from_address:
        record_email(settings, payload.type, payload.recipient, "failed", "SMTP_NOT_CONFIGURED", snapshot)
        raise ApiError(503, "SMTP_NOT_CONFIGURED", "SMTP 未配置，未发送邮件")
    data = dict(payload.data)
    if payload.type == "marketing":
        with closing(connect(settings.database_url)) as connection:
            consent = connection.execute(
                "SELECT * FROM email_consent_events WHERE email=? ORDER BY id DESC LIMIT 1", (payload.recipient,)
            ).fetchone()
        if consent is None or consent["status"] != "subscribed":
            record_email(settings, payload.type, payload.recipient, "failed", "EMAIL_NOT_SUBSCRIBED", snapshot)
            raise ApiError(422, "EMAIL_NOT_SUBSCRIBED", "收件人当前未同意营销邮件")
        data["unsubscribe_url"] = f"{snapshot}/api/unsubscribe/{consent['unsubscribe_token']}"
    with closing(connect(settings.database_url)) as connection:
        overrides = load_overrides(connection)
    rendered = render_email(payload.type, payload.recipient, data, overrides)
    message = EmailMessage()
    message["Subject"] = rendered["subject"]
    message["From"] = from_address
    message["To"] = payload.recipient
    if os.environ.get("SMTP_REPLY_TO"):
        message["Reply-To"] = os.environ["SMTP_REPLY_TO"]
    message.set_content(rendered["body"])
    message.add_alternative(rendered["html"], subtype="html")
    try:
        with _open_smtp(host, int(os.environ["SMTP_PORT"]),
                        os.environ.get("SMTP_TLS", "true").lower() == "true") as smtp:
            username = os.environ.get("SMTP_USERNAME", "")
            if username:
                smtp.login(username, os.environ.get("SMTP_PASSWORD", ""))
            smtp.send_message(message)
    except (OSError, smtplib.SMTPException) as exc:
        record_email(settings, payload.type, payload.recipient, "failed", type(exc).__name__, snapshot)
        raise ApiError(502, "SMTP_SEND_FAILED", "SMTP 发送失败，详见发送记录") from exc
    record_email(settings, payload.type, payload.recipient, "sent", base_url_snapshot=snapshot)
    return {"result": "sent"}


@router.get("/api/admin/email/logs")
def email_logs(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT id, at, type, recipient, template, result, failure_reason, retry_count, provider_message_id, base_url_snapshot FROM email_messages ORDER BY id DESC LIMIT 200"
        ).fetchall()
    return [dict(row) for row in rows]


def _template_view(kind: str, subject: str, body: str, source: str) -> dict:
    spec = TEMPLATE_VARIABLES[kind]
    return {
        "kind": kind, "subject": subject, "body": body, "source": source,
        "variables": {"required": sorted(spec["required"]), "optional": sorted(spec["optional"])},
    }


@router.get("/api/admin/email/templates")
def list_email_templates(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        overrides = load_overrides(connection)
    return [
        _template_view(kind, *(overrides.get(kind) or TEMPLATES[kind]), "custom" if kind in overrides else "default")
        for kind in TEMPLATES
    ]


@router.get("/api/admin/email/templates/{kind}")
def get_email_template(kind: str, request: Request, _: None = Depends(require_admin)):
    if kind not in TEMPLATES:
        raise ApiError(404, "EMAIL_TEMPLATE_NOT_FOUND", "邮件模板不存在")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        overrides = load_overrides(connection)
    subject, body = overrides.get(kind) or TEMPLATES[kind]
    return _template_view(kind, subject, body, "custom" if kind in overrides else "default")


@router.put("/api/admin/email/templates/{kind}")
def put_email_template(kind: str, payload: EmailTemplateInput, request: Request,
                       _: dict = Depends(require_roles("owner", "operator"))):
    if kind not in TEMPLATES:
        raise ApiError(404, "EMAIL_TEMPLATE_NOT_FOUND", "邮件模板不存在")
    try:
        validate_template(kind, payload.subject, payload.body)
    except ValueError as exc:
        raise ApiError(422, "EMAIL_TEMPLATE_VARIABLE_INVALID", str(exc)) from exc
    with closing(connect(request.app.state.settings.database_url)) as connection:
        connection.execute(
            """INSERT INTO mt_email_templates(kind,subject,body,updated_at_ms) VALUES(?,?,?,?)
            ON CONFLICT(kind) DO UPDATE SET subject=excluded.subject,body=excluded.body,updated_at_ms=excluded.updated_at_ms""",
            (kind, payload.subject, payload.body, int(now().timestamp() * 1000)),
        )
        row = connection.execute("SELECT * FROM mt_email_templates WHERE kind=?", (kind,)).fetchone()
        if row["subject"] != payload.subject or row["body"] != payload.body:
            raise ApiError(500, "EMAIL_TEMPLATE_READBACK", "模板保存后回读不一致")
        audit(connection, request, "email_template.update", kind, "updated",
              {"subject": payload.subject, "body_length": len(payload.body)})
        connection.commit()
    return _template_view(kind, row["subject"], row["body"], "custom")


@router.post("/api/admin/email/templates/{kind}/reset")
def reset_email_template(kind: str, request: Request,
                         _: dict = Depends(require_roles("owner", "operator"))):
    """恢复默认模板：删除 mt_email_templates 的覆盖行，后续渲染回落到代码默认值。

    覆盖行正文缺必需变量时每次保存都会被校验挡回（死锁态），本接口是不经校验
    的唯一出口；不改 TEMPLATE_VARIABLES，不手写默认正文。
    """
    if kind not in TEMPLATES:
        raise ApiError(404, "EMAIL_TEMPLATE_NOT_FOUND", "邮件模板不存在")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        connection.execute("DELETE FROM mt_email_templates WHERE kind=?", (kind,))
        audit(connection, request, "email_template.reset", kind, "reset_to_default",
              {"subject": TEMPLATES[kind][0]})
        connection.commit()
    return _template_view(kind, *TEMPLATES[kind], "default")


@router.post("/api/admin/email/templates/{kind}/preview")
def preview_email_template(kind: str, payload: EmailPreviewInput, request: Request,
                           _: None = Depends(require_admin)):
    if kind not in TEMPLATES:
        raise ApiError(404, "EMAIL_TEMPLATE_NOT_FOUND", "邮件模板不存在")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        overrides = load_overrides(connection)
    try:
        rendered = render_email(kind, "preview@example.invalid", payload.data, overrides)
    except (ValueError, KeyError) as exc:
        raise ApiError(422, "EMAIL_TEMPLATE_RENDER_FAILED", str(exc)) from exc
    return {"kind": kind, "subject": rendered["subject"], "body": rendered["body"], "html": rendered["html"]}


def _mt_auth_service(request: Request):
    from .multitenant.auth import AuthService
    from .multitenant.db import Database

    settings = request.app.state.settings
    smtp = {
        "host": os.environ.get("SMTP_HOST", ""), "port": os.environ.get("SMTP_PORT", "587"),
        "tls": os.environ.get("SMTP_TLS", "true").lower() == "true",
        "username": os.environ.get("SMTP_USERNAME", ""), "password": os.environ.get("SMTP_PASSWORD", ""),
        "from_address": os.environ.get("SMTP_FROM", ""),
    }
    return AuthService(
        Database(settings.database_url, busy_timeout_ms=BUSY_TIMEOUT_MS), privacy_salt=settings.privacy_salt,
        mail_mode=os.environ.get("MT_MAIL_MODE", "sandbox"), smtp=smtp,
    )


@router.post("/api/admin/email/verification")
def admin_send_verification(payload: AccountEmailInput, request: Request,
                            _: dict = Depends(require_roles("owner", "operator"))):
    delivery = _mt_auth_service(request).send_verification(
        payload.email, public_base_url(request, request.app.state.settings),
    )
    return {"email": payload.email, "delivery": delivery}


@router.post("/api/admin/email/password-reset")
def admin_send_password_reset(payload: AccountEmailInput, request: Request,
                              _: dict = Depends(require_roles("owner", "operator"))):
    delivery = _mt_auth_service(request).send_password_reset(
        payload.email, public_base_url(request, request.app.state.settings),
    )
    return {"email": payload.email, "delivery": delivery}


@router.post("/api/email/consent", status_code=201)
def subscribe(payload: ConsentInput, request: Request):
    token = secrets.token_urlsafe(24)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO email_consent_events (email, status, at, source, unsubscribe_token) VALUES (?, 'subscribed', ?, 'explicit', ?)",
            (payload.email, timestamp(), token),
        )
        connection.commit()
    return {"email": payload.email, "status": "subscribed"}


@router.get("/api/unsubscribe/{token}")
def unsubscribe(token: str, request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = connection.execute(
            "SELECT email FROM email_consent_events WHERE unsubscribe_token=? ORDER BY id DESC LIMIT 1", (token,)
        ).fetchone()
        if row is None:
            raise ApiError(404, "UNSUBSCRIBE_TOKEN_NOT_FOUND", "退订链接无效")
        connection.execute(
            "INSERT INTO email_consent_events (email, status, at, source, unsubscribe_token) VALUES (?, 'unsubscribed', ?, 'unsubscribe_link', ?)",
            (row["email"], timestamp(), secrets.token_urlsafe(24)),
        )
        connection.commit()
    return {"email": row["email"], "status": "unsubscribed"}


@router.post("/api/applications", status_code=201)
def apply(payload: ApplicationInput, request: Request):
    settings = request.app.state.settings
    ip = request.client.host if request.client else ""
    ip_hash = hashlib.sha256((settings.privacy_salt + ip).encode("utf-8")).hexdigest()
    application_id = uuid.uuid4().hex
    with closing(connect(settings.database_url)) as connection:
        # 计数与写入必须在同一写临界区：先拿写锁再计数，避免并发下同时通过检查。
        connection.execute("BEGIN IMMEDIATE")
        try:
            since = timestamp(now() - timedelta(hours=24))
            count = connection.execute(
                "SELECT COUNT(*) FROM applications WHERE created_at>=? AND (email=? OR ip_hash=?)",
                (since, payload.email, ip_hash),
            ).fetchone()[0]
            if count >= 3:
                connection.rollback()
                raise ApiError(429, "APPLICATION_RATE_LIMITED", "同邮箱或同 IP 每 24 小时最多申请 3 次")
            connection.execute(
                "INSERT INTO applications (id, email, ip_hash, reason, created_at) VALUES (?, ?, ?, ?, ?)",
                (application_id, payload.email, ip_hash, payload.reason, timestamp()),
            )
            connection.commit()
        except Exception:
            if connection.in_transaction:
                connection.rollback()
            raise
    return {"id": application_id, "status": "pending"}


@router.get("/api/admin/applications")
def applications(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT id, email, reason, status, review_note, created_at, reviewed_at FROM applications ORDER BY created_at DESC"
        ).fetchall()
    return [dict(row) for row in rows]


@router.post("/api/admin/applications/{application_id}/review")
def review_application(application_id: str, payload: ReviewInput, request: Request, _: dict = Depends(require_roles("owner", "reviewer"))):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        row = connection.execute("SELECT * FROM applications WHERE id=?", (application_id,)).fetchone()
        if row is None:
            raise ApiError(404, "APPLICATION_NOT_FOUND", "申请不存在")
        if row["status"] != "pending":
            raise ApiError(409, "APPLICATION_ALREADY_REVIEWED", "申请已审核")
        reviewed_at = timestamp()
        connection.execute(
            "UPDATE applications SET status=?, review_note=?, reviewed_at=? WHERE id=?",
            (payload.status, payload.note, reviewed_at, application_id),
        )
        result = {"id": application_id, "status": payload.status}
        if payload.status == "approved":
            tier = connection.execute(
                "SELECT t.id, r.revoked_at AS tier_revoked_at FROM license_tiers t "
                "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE t.id=?",
                (payload.tier_id,),
            ).fetchone()
            if tier is None:
                raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
            if tier["tier_revoked_at"]:
                raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
            code = secrets.token_urlsafe(24)
            expires_at = timestamp(now() + timedelta(days=7))
            connection.execute(
                "INSERT INTO invites (code, application_id, email, expires_at, created_at) VALUES (?, ?, ?, ?, ?)",
                (code, application_id, row["email"], expires_at, reviewed_at),
            )
            connection.execute("INSERT INTO invite_grants (code, tier_id) VALUES (?, ?)", (code, payload.tier_id))
            result.update({"invite_code": code, "expires_at": expires_at, "tier_id": payload.tier_id})
        audit(connection, request, "application.review", application_id, payload.status, {"note": payload.note})
        connection.commit()
    return result


@router.post("/api/admin/invites/{code}/revoke")
def revoke_invite(code: str, request: Request, _: dict = Depends(require_roles("owner", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = connection.execute("SELECT * FROM invites WHERE code=?", (code,)).fetchone()
        if row is None:
            raise ApiError(404, "INVITE_NOT_FOUND", "邀请码不存在")
        if row["used_at"]:
            raise ApiError(409, "INVITE_ALREADY_USED", "邀请码已使用，不能吊销")
        connection.execute("UPDATE invites SET revoked_at=? WHERE code=?", (timestamp(), code))
        audit(connection, request, "invite.revoke", code, "revoked", {})
        connection.commit()
    return {"code": code, "status": "revoked"}


@router.get("/api/admin/invites")
def invites(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT i.code, i.application_id, i.email, COALESCE(g.tier_id, 'personal_noncommercial') AS tier_id, "
            "i.expires_at, i.used_at, i.revoked_at, i.created_at FROM invites i "
            "LEFT JOIN invite_grants g ON g.code=i.code ORDER BY i.created_at DESC"
        ).fetchall()
    return [dict(row) for row in rows]


@router.post("/api/trials/redeem", status_code=201)
def redeem_trial(payload: RedeemInput, request: Request):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        row = connection.execute("SELECT * FROM invites WHERE code=?", (payload.code,)).fetchone()
        if row is None:
            raise ApiError(404, "INVITE_NOT_FOUND", "邀请码不存在")
        if row["revoked_at"]:
            raise ApiError(409, "INVITE_REVOKED", "邀请码已吊销")
        if row["used_at"]:
            raise ApiError(409, "INVITE_ALREADY_USED", "邀请码已使用")
        if row["email"].lower() != payload.email:
            raise ApiError(422, "INVITE_EMAIL_MISMATCH", "邀请码与邮箱不匹配")
        if datetime.fromisoformat(row["expires_at"]) < now():
            raise ApiError(410, "INVITE_EXPIRED", "邀请码已过期")
        started = now()
        used_at = timestamp(started)
        expires_at = timestamp(started + timedelta(days=14))
        trial_id = uuid.uuid4().hex
        connection.execute("UPDATE invites SET used_at=? WHERE code=?", (used_at, payload.code))
        connection.execute(
            "INSERT INTO trials (id, invite_code, email, started_at, expires_at, status) VALUES (?, ?, ?, ?, ?, 'active')",
            (trial_id, payload.code, payload.email, used_at, expires_at),
        )
        connection.commit()
    return {"id": trial_id, "status": "active", "started_at": used_at, "expires_at": expires_at, "scope": "website_trial_record_only"}


@router.get("/api/admin/trials")
def trials(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute("SELECT * FROM trials ORDER BY started_at DESC").fetchall()
    return [dict(row) for row in rows]


@router.get("/api/admin/downloads")
def downloads(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT id, asset_id, at, ip_hash, ua_hash FROM downloads ORDER BY id DESC LIMIT 200"
        ).fetchall()
    return [dict(row) for row in rows]


@router.get("/api/admin/audit")
def audit_logs(request: Request, _: None = Depends(require_admin)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT id, at, admin_user_id, action, object_type, object_id, object_id AS target, result, ip, request_summary_hash, detail FROM admin_audit ORDER BY id DESC LIMIT 200"
        ).fetchall()
    return [dict(row) for row in rows]


# `.env` 备份清单：后台只生成“要备份哪些键、哪些缺失”，不回传任何值。
# 实际打包脚本由部署侧实现；两边以这里的 required 清单为准。
BACKUP_ENV_KEYS: tuple[tuple[str, str, bool, str], ...] = (
    ("ADMIN_TOKEN", "admin", True, "管理员 Bearer token；丢失后 token 方式调用后台会失效"),
    ("ADMIN_PASSWORD_HASH", "admin", True, "管理员口令哈希；丢失只能重置口令"),
    ("SESSION_SECRET", "session", True, "会话签名密钥；更换会使所有后台会话失效"),
    ("PRIVACY_SALT", "privacy", True, "IP/UA 加盐摘要盐；丢失后历史摘要不可复现"),
    ("LICENSE_PRIVATE_KEY", "licensing", True, "Ed25519 私钥，用于签发授权凭证"),
    ("LICENSE_PUBLIC_KEY", "licensing", True, "Ed25519 公钥，必须与私钥配对"),
    ("LICENSE_KEY_ID", "licensing", False, "密钥标识；缺失会回退默认值"),
    ("SMTP_PASSWORD", "email", False, "SMTP 密码"),
    ("SANDBOX_PAYMENT_SECRET", "billing", False, "沙箱支付回调 HMAC 密钥"),
    ("DATABASE_URL", "database", False, "数据库连接串；SQLite 还需另行备份库文件本身"),
)


@router.get("/api/admin/backup/env-manifest")
def env_manifest(request: Request, _: dict = Depends(require_roles("owner"))):
    path = request.app.state.settings.site_env_file
    file_values = read_env()
    items = []
    for key, category, required, note in BACKUP_ENV_KEYS:
        in_file = key in file_values
        items.append({
            "key": key,
            "category": category,
            "required": required,
            "in_file": in_file,
            "in_process": bool(os.environ.get(key)),
            "note": note,
        })
    key_digest = hashlib.sha256(
        "\n".join(sorted(file_values)).encode("utf-8")
    ).hexdigest()
    missing_required = [item["key"] for item in items if item["required"] and not item["in_file"]]
    return {
        "source": "env-file",
        "env_file": str(path),
        "exists": path.is_file(),
        "line_count": len(file_values),
        "key_names_sha256": key_digest,
        "items": items,
        "missing_required": missing_required,
        "notes": [
            "清单只含键名与存在性，不含任何值；实际打包由部署侧脚本读取 .env 完成。",
            "SQLite 部署还需备份 DATABASE_URL 指向的库文件及其 -wal/-shm 旁路文件。",
            "网关渠道密钥（credential_ref 指向的环境变量）由网关线维护，不在本清单内。",
        ],
    }

# ---------------- 容灾备份管理（阶段二） ----------------
# 备份产物只暴露元数据（名称/大小/SHA256/manifest 状态），不回传任何密钥值；
# 手动触发走 scripts/backup_full.py 同步执行，超时保护 600 秒。
_BACKUP_ROOT = Path("/var/lib/marguerite-backups")
_BACKUP_SCRIPT = Path("/opt/marguerite-server/scripts/backup_full.py")
_BACKUP_VENV_PY = Path("/opt/marguerite-server/.venv/bin/python")


def _backup_audit(request: Request, action: str, result: str, detail: dict | None = None) -> None:
    with closing(connect(request.app.state.settings.database_url)) as connection:
        audit(connection, request, action, "backup", result, detail or {})
        connection.commit()


def _backup_run_record(run_dir: Path) -> dict:
    record = {"name": run_dir.name, "created_at_utc": "", "status": "unknown", "artifacts": {}, "warnings": [], "fatal": []}
    manifest_path = run_dir / "manifest.json"
    if manifest_path.is_file():
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            manifest = {}
        record["created_at_utc"] = manifest.get("created_at_utc", "")
        record["status"] = manifest.get("status", "unknown")
        record["warnings"] = manifest.get("warnings", [])
        record["fatal"] = manifest.get("fatal", [])
        record["with_downloads"] = manifest.get("with_downloads", False)
        record["artifacts"] = manifest.get("artifacts", {})
    return record


@router.get("/api/admin/backup/runs")
def backup_runs(request: Request, _: dict = Depends(require_roles("owner"))):
    _backup_audit(request, "backup.list", "ok")
    runs = []
    if _BACKUP_ROOT.is_dir():
        for entry in sorted(_BACKUP_ROOT.iterdir(), key=lambda p: p.name, reverse=True):
            if entry.is_dir() and entry.name.startswith("full-"):
                runs.append(_backup_run_record(entry))
    return {"runs": runs, "count": len(runs), "backup_root": str(_BACKUP_ROOT)}


@router.post("/api/admin/backup/run")
def backup_run(request: Request, _: dict = Depends(require_roles("owner"))):
    _backup_audit(request, "backup.run", "started")
    if not _BACKUP_SCRIPT.is_file():
        raise ApiError(503, "BACKUP_SCRIPT_MISSING", "备份脚本不存在：%s" % _BACKUP_SCRIPT)
    if not _BACKUP_VENV_PY.is_file():
        raise ApiError(503, "BACKUP_VENV_MISSING", "应用虚拟环境解释器不存在：%s" % _BACKUP_VENV_PY)
    try:
        proc = subprocess.run(
            [str(_BACKUP_VENV_PY), str(_BACKUP_SCRIPT), "--with-downloads", "--keep", "7"],
            capture_output=True,
            text=True,
            timeout=600,
        )
    except subprocess.TimeoutExpired:
        _backup_audit(request, "backup.run", "timeout")
        raise ApiError(504, "BACKUP_TIMEOUT", "备份执行超过 600 秒仍未完成") from None
    summary = {}
    try:
        summary = json.loads(proc.stdout) if proc.stdout.strip() else {}
    except ValueError:
        summary = {"raw_stdout": proc.stdout[-2000:]}
    result = "ok" if proc.returncode == 0 else "failed"
    _backup_audit(request, "backup.run", result)
    if proc.returncode != 0:
        raise ApiError(500, "BACKUP_FAILED", "备份执行失败：%s" % (summary.get("fatal") or proc.stderr[-300:] or "未知错误"))
    return summary

