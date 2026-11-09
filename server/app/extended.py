from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
import hashlib
import json
import os
import re
import secrets
import smtplib
import sqlite3
from typing import Literal
import uuid

from fastapi import APIRouter, Depends, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel, ConfigDict, Field, field_validator

from .auth import COOKIE_NAME, require_admin, require_roles, session_key, verify_password
from .audit import write_audit
from .db import connect
from .email_templates import render_email
from .envfile import update_env
from .errors import ApiError
from .multitenant.base_url import base_url_warning, cookie_secure_for_request, public_base_url
from .storage import export_license_tiers, tier_dict

router = APIRouter()
TZ_UTC_8 = timezone(timedelta(hours=8))
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def now() -> datetime:
    return datetime.now(TZ_UTC_8)


def timestamp(value: datetime | None = None) -> str:
    return (value or now()).isoformat(timespec="seconds")


def audit(connection: sqlite3.Connection, request: Request, action: str, target: str, result: str, detail: dict) -> None:
    write_audit(connection, request, action, target, result, detail)


class LoginInput(BaseModel):
    username: str = Field(default="owner", min_length=1, max_length=100)
    password: str = Field(min_length=1, max_length=300)


class TierInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    name: str = Field(min_length=1, max_length=200)
    price: float | int | None = Field(default=None, ge=0)
    currency: Literal["CNY"] = "CNY"
    scope: Literal["individual", "organization", "all"]
    features: list[str] = Field(max_length=100)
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


class SiteInput(BaseModel):
    site_base_url: str = Field(default="", max_length=2000)


class PaymentInput(BaseModel):
    mchid: str = Field(default="", max_length=200)
    appid: str = Field(default="", max_length=200)
    api_v3_key: str = Field(default="", max_length=500)
    cert_path: str = Field(default="", max_length=1000)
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
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        user = connection.execute("SELECT * FROM admin_users WHERE username=?", (payload.username,)).fetchone()
        if user is None or user["disabled_at"] or not verify_password(payload.password, user["password_hash"]):
            raise ApiError(401, "UNAUTHORIZED", "管理员用户名或口令错误")
        raw_session_id = secrets.token_urlsafe(32)
        csrf = secrets.token_urlsafe(24)
        created = now()
        connection.execute(
            "INSERT INTO admin_sessions (id, admin_user_id, csrf_token, created_at, expires_at, ip, user_agent) VALUES (?, ?, ?, ?, ?, ?, ?)",
            (session_key(raw_session_id), user["id"], csrf, timestamp(created), timestamp(created + timedelta(hours=8)),
             request.client.host if request.client else "", request.headers.get("user-agent", "")),
        )
        connection.commit()
    response = JSONResponse({"authenticated": True, "csrf_token": csrf, "admin_role": user["admin_role"]})
    response.set_cookie(
        COOKIE_NAME, raw_session_id, max_age=8 * 3600, httponly=True,
        secure=cookie_secure_for_request(request, settings), samesite="lax", path="/",
    )
    return response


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
def logout(request: Request, identity: dict = Depends(require_admin)):
    if identity["session_id"]:
        with closing(connect(request.app.state.settings.database_url)) as connection:
            connection.execute("UPDATE admin_sessions SET revoked_at=? WHERE id=? AND revoked_at IS NULL", (timestamp(), identity["session_id"]))
            connection.commit()
    response = JSONResponse({"authenticated": False})
    response.delete_cookie(COOKIE_NAME, path="/")
    return response


@router.get("/api/admin/session")
def session(identity: dict = Depends(require_admin)):
    return {"authenticated": True, "csrf_token": identity["csrf_token"], "admin_role": identity["admin_role"]}


@router.put("/api/admin/license-tiers/{tier_id}")
def update_tier(tier_id: str, payload: TierInput, request: Request, _: dict = Depends(require_roles("owner"))):
    settings = request.app.state.settings
    price_cents = None if payload.price is None else round(float(payload.price) * 100)
    with closing(connect(settings.database_url)) as connection:
        cursor = connection.execute(
            "UPDATE license_tiers SET name=?, price_cents=?, currency=?, scope=?, features_json=?, note=?, min_members=?, max_members=? WHERE id=?",
            (payload.name, price_cents, payload.currency, payload.scope,
             json.dumps(payload.features, ensure_ascii=False), payload.note, payload.min_members, payload.max_members, tier_id),
        )
        if cursor.rowcount == 0:
            raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
        audit(connection, request, "license_tier.update", tier_id, "updated", {"price_cents": price_cents})
        connection.commit()
        export_license_tiers(connection, settings.license_tiers_json_file)
        row = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
    return tier_dict(row)


@router.get("/api/admin/smtp")
def get_smtp(_: None = Depends(require_admin)):
    return {
        "host": os.environ.get("SMTP_HOST", ""),
        "port": int(os.environ.get("SMTP_PORT", "587")),
        "tls": os.environ.get("SMTP_TLS", "true").lower() == "true",
        "username": os.environ.get("SMTP_USERNAME", ""),
        "password_configured": bool(os.environ.get("SMTP_PASSWORD")),
        "from_address": os.environ.get("SMTP_FROM", ""),
        "reply_to": os.environ.get("SMTP_REPLY_TO", ""),
        "configured": bool(os.environ.get("SMTP_HOST") and os.environ.get("SMTP_PORT") and os.environ.get("SMTP_FROM")),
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
    update_env(updates)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        audit(connection, request, "smtp.update", "smtp", "updated", {"host": payload.host, "password_changed": bool(payload.password)})
        connection.commit()
    return get_smtp()


PAYMENT_ENV = {
    "mchid": "WECHAT_MCHID", "appid": "WECHAT_APPID", "cert_path": "WECHAT_CERT_PATH",
    "cert_serial": "WECHAT_CERT_SERIAL", "notify_url": "WECHAT_NOTIFY_URL",
}


def payment_configured() -> bool:
    keys = [*PAYMENT_ENV.values(), "WECHAT_APIV3_KEY"]
    return all(os.environ.get(key, "") for key in keys)


@router.get("/api/admin/payment")
def get_payment(_: None = Depends(require_admin)):
    result = {field: os.environ.get(key, "") for field, key in PAYMENT_ENV.items()}
    result["api_v3_key_configured"] = bool(os.environ.get("WECHAT_APIV3_KEY"))
    result["configured"] = payment_configured()
    result["mode"] = "placeholder_only"
    result["unconfigured_code"] = "PAYMENT_NOT_CONFIGURED"
    return result


@router.put("/api/admin/payment")
def put_payment(payload: PaymentInput, request: Request, _: dict = Depends(require_roles("owner"))):
    updates = {key: getattr(payload, field) for field, key in PAYMENT_ENV.items()}
    if payload.api_v3_key:
        updates["WECHAT_APIV3_KEY"] = payload.api_v3_key
    update_env(updates)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        audit(connection, request, "payment.update", "wechat", "placeholder_updated", {"secret_changed": bool(payload.api_v3_key)})
        connection.commit()
    return get_payment()


def payment_unavailable():
    if not payment_configured():
        raise ApiError(503, "PAYMENT_NOT_CONFIGURED", "微信支付参数未配置")
    raise ApiError(501, "PAYMENT_NOT_IMPLEMENTED", "当前版本仅预留支付参数，未实现微信支付交易")


@router.post("/api/payments/wechat/orders")
def wechat_order_placeholder():
    payment_unavailable()


@router.post("/api/payments/wechat/notify")
def wechat_notify_placeholder():
    payment_unavailable()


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
    rendered = render_email(payload.type, payload.recipient, data)
    message = EmailMessage()
    message["Subject"] = rendered["subject"]
    message["From"] = from_address
    message["To"] = payload.recipient
    if os.environ.get("SMTP_REPLY_TO"):
        message["Reply-To"] = os.environ["SMTP_REPLY_TO"]
    message.set_content(rendered["body"])
    try:
        with smtplib.SMTP(host, int(os.environ["SMTP_PORT"]), timeout=10) as smtp:
            if os.environ.get("SMTP_TLS", "true").lower() == "true":
                smtp.starttls()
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
        since = timestamp(now() - timedelta(hours=24))
        count = connection.execute(
            "SELECT COUNT(*) FROM applications WHERE created_at>=? AND (email=? OR ip_hash=?)",
            (since, payload.email, ip_hash),
        ).fetchone()[0]
        if count >= 3:
            raise ApiError(429, "APPLICATION_RATE_LIMITED", "同邮箱或同 IP 每 24 小时最多申请 3 次")
        connection.execute(
            "INSERT INTO applications (id, email, ip_hash, reason, created_at) VALUES (?, ?, ?, ?, ?)",
            (application_id, payload.email, ip_hash, payload.reason, timestamp()),
        )
        connection.commit()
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
