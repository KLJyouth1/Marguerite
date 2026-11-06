from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import json
import re
import secrets
import sqlite3
import uuid

from fastapi import APIRouter, Depends, Request
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from pydantic import BaseModel, Field, field_validator, model_validator

from .audit import write_audit
from .auth import hash_password, require_roles, verify_password
from .db import connect
from .errors import ApiError
from .licensing import sign_entitlement

router = APIRouter()
bearer = HTTPBearer(auto_error=False)
TZ_UTC_8 = timezone(timedelta(hours=8))
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def timestamp(value: datetime | None = None) -> str:
    return (value or datetime.now(TZ_UTC_8)).isoformat(timespec="seconds")


def normalized_email(value: str) -> str:
    value = value.strip().lower()
    if not EMAIL_RE.fullmatch(value):
        raise ValueError("邮箱无效")
    return value


class ActivationInput(BaseModel):
    email: str
    invite_code: str | None = Field(default=None, min_length=1, max_length=200)
    password: str | None = Field(default=None, min_length=1, max_length=300)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        return normalized_email(value)

    @model_validator(mode="after")
    def one_credential(self):
        if bool(self.invite_code) == bool(self.password):
            raise ValueError("invite_code 与 password 必须且只能提供一项")
        return self


class UserCreateInput(BaseModel):
    email: str
    password: str = Field(min_length=8, max_length=300)
    tier_id: str = Field(min_length=1, max_length=128)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        return normalized_email(value)


class LicenseTierInput(BaseModel):
    tier_id: str = Field(min_length=1, max_length=128)


def user_dict(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"],
        "email": row["email"],
        "created_at": row["created_at"],
        "disabled_at": row["disabled_at"],
        "license_id": row["license_id"],
        "tier_id": row["tier_id"],
        "license_status": row["license_status"],
        "activated_at": row["activated_at"],
        "revoked_at": row["revoked_at"],
    }


def active_tier(connection: sqlite3.Connection, tier_id: str) -> sqlite3.Row:
    row = connection.execute(
        "SELECT t.*, r.revoked_at AS tier_revoked_at FROM license_tiers t "
        "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE t.id=?",
        (tier_id,),
    ).fetchone()
    if row is None:
        raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
    if row["tier_revoked_at"]:
        raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
    return row


def issue_response(settings, connection: sqlite3.Connection, user_id: str, access_token: str | None = None) -> dict:
    row = connection.execute(
        "SELECT u.id AS user_id, l.status, l.tier_id, t.feature_keys_json, r.revoked_at AS tier_revoked_at "
        "FROM license_users u JOIN licenses l ON l.user_id=u.id "
        "JOIN license_tiers t ON t.id=l.tier_id "
        "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE u.id=?",
        (user_id,),
    ).fetchone()
    if row is None:
        raise ApiError(404, "LICENSE_NOT_FOUND", "账号尚未激活授权")
    if row["status"] != "active":
        raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
    if row["tier_revoked_at"]:
        raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
    if not settings.license_private_key or not settings.license_public_key:
        raise ApiError(503, "LICENSE_SIGNING_NOT_CONFIGURED", "服务端授权签名密钥未配置")
    token, payload = sign_entitlement(
        settings.license_private_key,
        settings.license_key_id,
        row["user_id"],
        row["tier_id"],
        json.loads(row["feature_keys_json"]),
    )
    result = {"ok": True, "token_type": "Bearer", "entitlement_token": token, "entitlement": payload}
    if access_token is not None:
        result["access_token"] = access_token
    return result


def new_access_token(connection: sqlite3.Connection, user_id: str) -> str:
    raw = secrets.token_urlsafe(32)
    connection.execute(
        "INSERT INTO activation_tokens (id, user_id, created_at) VALUES (?, ?, ?)",
        (hashlib.sha256(raw.encode("utf-8")).hexdigest(), user_id, timestamp()),
    )
    return raw


@router.post("/api/license/activate", status_code=201)
def activate(payload: ActivationInput, request: Request):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        if payload.invite_code:
            invite = connection.execute(
                "SELECT i.*, COALESCE(g.tier_id, 'personal_noncommercial') AS grant_tier_id, "
                "r.revoked_at AS tier_revoked_at FROM invites i "
                "LEFT JOIN invite_grants g ON g.code=i.code "
                "LEFT JOIN license_tier_revocations r ON r.tier_id=COALESCE(g.tier_id, 'personal_noncommercial') "
                "WHERE i.code=?",
                (payload.invite_code,),
            ).fetchone()
            if invite is None:
                raise ApiError(404, "INVITE_NOT_FOUND", "邀请码不存在")
            if invite["revoked_at"]:
                raise ApiError(409, "INVITE_REVOKED", "邀请码已吊销")
            if invite["used_at"]:
                raise ApiError(409, "INVITE_ALREADY_USED", "邀请码已使用")
            if invite["email"].lower() != payload.email:
                raise ApiError(422, "INVITE_EMAIL_MISMATCH", "邀请码与邮箱不匹配")
            if datetime.fromisoformat(invite["expires_at"]) < datetime.now(TZ_UTC_8):
                raise ApiError(410, "INVITE_EXPIRED", "邀请码已过期")
            if invite["tier_revoked_at"]:
                raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
            tier_id = invite["grant_tier_id"]
            user = connection.execute("SELECT * FROM license_users WHERE email=? COLLATE NOCASE", (payload.email,)).fetchone()
            if user is None:
                user_id = uuid.uuid4().hex
                connection.execute(
                    "INSERT INTO license_users (id, email, password_hash, created_at) VALUES (?, ?, NULL, ?)",
                    (user_id, payload.email, timestamp()),
                )
            else:
                user_id = user["id"]
                if user["disabled_at"]:
                    raise ApiError(409, "LICENSE_USER_DISABLED", "授权账号已停用")
                existing = connection.execute("SELECT status FROM licenses WHERE user_id=?", (user_id,)).fetchone()
                if existing:
                    if existing["status"] != "active":
                        raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
                    raise ApiError(409, "LICENSE_ALREADY_ACTIVE", "账号已有有效授权")
            license_id = uuid.uuid4().hex
            connection.execute(
                "INSERT INTO licenses (id, user_id, tier_id, activated_at) VALUES (?, ?, ?, ?)",
                (license_id, user_id, tier_id, timestamp()),
            )
            connection.execute("UPDATE invites SET used_at=? WHERE code=?", (timestamp(), payload.invite_code))
        else:
            user = connection.execute("SELECT * FROM license_users WHERE email=? COLLATE NOCASE", (payload.email,)).fetchone()
            if user is None or user["disabled_at"] or not user["password_hash"] or not verify_password(payload.password or "", user["password_hash"]):
                raise ApiError(401, "UNAUTHORIZED", "授权账号或口令错误")
            user_id = user["id"]
            license_row = connection.execute("SELECT * FROM licenses WHERE user_id=?", (user_id,)).fetchone()
            if license_row is None:
                raise ApiError(404, "LICENSE_NOT_FOUND", "账号尚未分配授权")
            if license_row["status"] != "active":
                raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
            active_tier(connection, license_row["tier_id"])
            tier_id = license_row["tier_id"]
        access_token = new_access_token(connection, user_id)
        write_audit(connection, request, "license.activate", user_id, "activated", {"tier_id": tier_id})
        result = issue_response(settings, connection, user_id, access_token)
        connection.commit()
    return result


@router.get("/api/license/entitlement")
def entitlement(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    token_id = hashlib.sha256(supplied.encode("utf-8")).hexdigest()
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = connection.execute(
            "SELECT user_id FROM activation_tokens WHERE id=? AND revoked_at IS NULL", (token_id,)
        ).fetchone()
        if row is None:
            raise ApiError(401, "UNAUTHORIZED", "access token 无效或已吊销")
        return issue_response(request.app.state.settings, connection, row["user_id"])


@router.get("/api/admin/users")
def admin_users(request: Request, _: dict = Depends(require_roles("owner", "operator"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "LEFT JOIN licenses l ON l.user_id=u.id ORDER BY u.created_at DESC, u.id"
        ).fetchall()
    return [user_dict(row) for row in rows]


@router.post("/api/admin/users", status_code=201)
def create_user(payload: UserCreateInput, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        active_tier(connection, payload.tier_id)
        user_id = uuid.uuid4().hex
        license_id = uuid.uuid4().hex
        try:
            connection.execute(
                "INSERT INTO license_users (id, email, password_hash, created_at) VALUES (?, ?, ?, ?)",
                (user_id, payload.email, hash_password(payload.password), timestamp()),
            )
            connection.execute(
                "INSERT INTO licenses (id, user_id, tier_id, activated_at) VALUES (?, ?, ?, ?)",
                (license_id, user_id, payload.tier_id, timestamp()),
            )
        except sqlite3.IntegrityError as exc:
            connection.rollback()
            raise ApiError(409, "LICENSE_USER_EXISTS", "授权账号已存在") from exc
        write_audit(connection, request, "license.user_create", user_id, "created", {"tier_id": payload.tier_id})
        connection.commit()
        row = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "JOIN licenses l ON l.user_id=u.id WHERE u.id=?",
            (user_id,),
        ).fetchone()
    return user_dict(row)


@router.put("/api/admin/users/{user_id}/license")
def change_user_tier(user_id: str, payload: LicenseTierInput, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        active_tier(connection, payload.tier_id)
        cursor = connection.execute("UPDATE licenses SET tier_id=? WHERE user_id=?", (payload.tier_id, user_id))
        if cursor.rowcount == 0:
            raise ApiError(404, "LICENSE_NOT_FOUND", "用户授权不存在")
        write_audit(connection, request, "license.tier_change", user_id, "updated", {"tier_id": payload.tier_id})
        connection.commit()
        row = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "JOIN licenses l ON l.user_id=u.id WHERE u.id=?",
            (user_id,),
        ).fetchone()
    return user_dict(row)


@router.post("/api/admin/users/{user_id}/license/revoke")
def revoke_user_license(user_id: str, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        cursor = connection.execute(
            "UPDATE licenses SET status='revoked', revoked_at=? WHERE user_id=? AND status='active'",
            (timestamp(), user_id),
        )
        if cursor.rowcount == 0:
            raise ApiError(404, "ACTIVE_LICENSE_NOT_FOUND", "用户没有可吊销的有效授权")
        connection.execute("UPDATE activation_tokens SET revoked_at=? WHERE user_id=? AND revoked_at IS NULL", (timestamp(), user_id))
        write_audit(connection, request, "license.revoke", user_id, "revoked", {})
        connection.commit()
    return {"id": user_id, "license_status": "revoked"}


@router.post("/api/admin/license-tiers/{tier_id}/revoke")
def revoke_tier(tier_id: str, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        if connection.execute("SELECT 1 FROM license_tiers WHERE id=?", (tier_id,)).fetchone() is None:
            raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
        connection.execute(
            "INSERT INTO license_tier_revocations (tier_id, revoked_at) VALUES (?, ?) "
            "ON CONFLICT(tier_id) DO UPDATE SET revoked_at=excluded.revoked_at",
            (tier_id, timestamp()),
        )
        write_audit(connection, request, "license_tier.revoke", tier_id, "revoked", {})
        connection.commit()
    return {"id": tier_id, "status": "revoked"}
