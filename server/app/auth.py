from __future__ import annotations

import base64
from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import secrets

from fastapi import Depends, Request
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer

from .db import connect
from .errors import ApiError

COOKIE_NAME = "marguerite_admin_session"
ITERATIONS = 200_000
TZ_UTC_8 = timezone(timedelta(hours=8))
bearer = HTTPBearer(auto_error=False)


def _b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def _unb64(value: str) -> bytes:
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def hash_password(password: str) -> str:
    salt = secrets.token_bytes(16)
    digest = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, ITERATIONS)
    return f"pbkdf2_sha256${ITERATIONS}${_b64(salt)}${_b64(digest)}"


def verify_password(password: str, encoded: str) -> bool:
    try:
        algorithm, iterations, salt, expected = encoded.split("$", 3)
        if algorithm != "pbkdf2_sha256":
            return False
        actual = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), _unb64(salt), int(iterations))
        return hmac.compare_digest(actual, _unb64(expected))
    except (ValueError, TypeError):
        return False


def session_key(raw_session_id: str) -> str:
    return hashlib.sha256(raw_session_id.encode("utf-8")).hexdigest()


def ensure_owner(settings) -> None:
    if not settings.admin_password_hash:
        return
    with closing(connect(settings.database_url)) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) VALUES ('owner', 'owner', ?, 'owner', ?) "
            "ON CONFLICT(id) DO UPDATE SET password_hash=excluded.password_hash, admin_role='owner', disabled_at=NULL",
            (settings.admin_password_hash, datetime.now(TZ_UTC_8).isoformat(timespec="seconds")),
        )
        connection.commit()


def require_admin(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)) -> dict:
    settings = request.app.state.settings
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if supplied and settings.admin_token and hmac.compare_digest(supplied, settings.admin_token):
        identity = {"admin_user_id": "bearer", "admin_role": "owner", "session_id": None, "csrf_token": None, "auth_source": "api"}
        request.state.admin_identity = identity
        return identity
    raw_id = request.cookies.get(COOKIE_NAME, "")
    key = session_key(raw_id) if raw_id else ""
    identity = None
    if key:
        with closing(connect(settings.database_url)) as connection:
            row = connection.execute(
                "SELECT s.id, s.admin_user_id, s.csrf_token, s.expires_at, s.revoked_at, u.admin_role, u.disabled_at "
                "FROM admin_sessions s JOIN admin_users u ON u.id=s.admin_user_id WHERE s.id=?",
                (key,),
            ).fetchone()
        if row and not row["revoked_at"] and not row["disabled_at"] and row["expires_at"] >= datetime.now(TZ_UTC_8).isoformat(timespec="seconds"):
            identity = {
                "admin_user_id": row["admin_user_id"], "admin_role": row["admin_role"],
                "session_id": row["id"], "csrf_token": row["csrf_token"], "auth_source": "admin_ui",
            }
    if identity is None:
        raise ApiError(401, "UNAUTHORIZED", "需要有效 Bearer token 或未吊销的后台 session")
    if request.method not in {"GET", "HEAD", "OPTIONS"}:
        supplied_csrf = request.headers.get("x-admin-csrf", "")
        if not supplied_csrf or not hmac.compare_digest(supplied_csrf, identity["csrf_token"]):
            raise ApiError(403, "CSRF_REQUIRED", "session 写操作需要 X-Admin-CSRF")
    request.state.admin_identity = identity
    return identity


def require_roles(*roles: str):
    def dependency(request: Request, identity: dict = Depends(require_admin)) -> dict:
        if identity["admin_role"] not in roles:
            raise ApiError(403, "RBAC_FORBIDDEN", f"需要角色：{'/'.join(roles)}")
        return identity
    return dependency
