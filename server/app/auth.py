from __future__ import annotations

import base64
from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import json
import secrets
import sqlite3

from fastapi import Depends, Request
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer

from .db import connect
from .errors import ApiError

COOKIE_NAME = "marguerite_admin_session"
ITERATIONS = 200_000
TZ_UTC_8 = timezone(timedelta(hours=8))
bearer = HTTPBearer(auto_error=False)

# 管理员二次密钥：168 位、可用文件传输、只存 PBKDF2 哈希。
ADMIN_KEY_LENGTH = 168
ADMIN_KEY_ALPHABET = (
    "ABCDEFGHJKLMNPQRSTUVWXYZ"
    "abcdefghijkmnopqrstuvwxyz"
    "23456789"
    "-_+=./"
)
PENDING_SESSION_MINUTES = 10
FULL_SESSION_HOURS = 8
SECONDS_PER_MINUTE = 60
SECONDS_PER_HOUR = 3600
LOGIN_MAX_FAILURES = 8
LOGIN_LOCK_MINUTES = 15
MFA_MAX_FAILURES = 6
MFA_LOCK_MINUTES = 15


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


def now_iso() -> str:
    return datetime.now(TZ_UTC_8).isoformat(timespec="seconds")


def generate_admin_key() -> str:
    """生成恰好 168 位的管理员密钥。"""
    return "".join(secrets.choice(ADMIN_KEY_ALPHABET) for _ in range(ADMIN_KEY_LENGTH))


def normalize_admin_key(value: str) -> str:
    """接受裸密钥或带 ``key:`` 行的密钥文件正文。"""
    text = str(value or "").strip()
    for line in text.splitlines():
        if line.strip().lower().startswith("key:"):
            text = line.split(":", 1)[1].strip()
            break
    if len(text) != ADMIN_KEY_LENGTH:
        raise ValueError(f"管理员密钥必须恰好 {ADMIN_KEY_LENGTH} 位（当前 {len(text)} 位）")
    if any(ord(ch) < 33 or ord(ch) > 126 for ch in text):
        raise ValueError("管理员密钥只能包含无空白可打印 ASCII 字符")
    return text


def admin_key_fingerprint(key: str) -> str:
    return hashlib.sha256(normalize_admin_key(key).encode("ascii")).hexdigest()[:16]


def admin_key_file_text(username: str, role: str, key: str, issued_at: str | None = None) -> str:
    key = normalize_admin_key(key)
    issued = issued_at or now_iso()
    return (
        "MARGUERITE-ADMIN-KEY-V1\n"
        f"username: {username}\n"
        f"role: {role}\n"
        f"issued_at: {issued}\n"
        f"fingerprint: {admin_key_fingerprint(key)}\n"
        f"key: {key}\n"
        "注意：此文件只应交给对应管理员本人；服务端只保存密钥哈希。\n"
    )


def ensure_owner(settings) -> None:
    """把 `.env` 中的超管账号落到 `admin_users`。

    用户名来自 ``ADMIN_USERNAME``（默认 ``owner``），口令只从哈希写入；
    `id` 固定为 owner，避免改用户名后密钥与会话失去归属。
    """
    if not settings.admin_password_hash:
        return
    username = getattr(settings, "admin_username", "owner") or "owner"
    with closing(connect(settings.database_url)) as connection:
        try:
            connection.execute(
                "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) "
                "VALUES ('owner', ?, ?, 'owner', ?) "
                "ON CONFLICT(id) DO UPDATE SET username=excluded.username, "
                "password_hash=excluded.password_hash, admin_role='owner', disabled_at=NULL",
                (username, settings.admin_password_hash, now_iso()),
            )
        except sqlite3.IntegrityError as exc:
            raise RuntimeError(
                f"ADMIN_USERNAME={username!r} 已被其他管理员占用；请改用唯一用户名"
            ) from exc
        connection.commit()


def _valid_session(row) -> bool:
    return bool(row) and not row["revoked_at"] and not row["disabled_at"] and row["expires_at"] >= now_iso()


def lookup_admin_identity(request: Request) -> dict | None:
    """返回当前管理员身份；口令会话未过第二因子时 ``mfa_verified`` 为 False。"""
    settings = request.app.state.settings
    supplied = ""
    credentials = getattr(request, "_admin_bearer", None)
    if credentials is None:
        authorization = request.headers.get("authorization", "")
        if authorization.lower().startswith("bearer "):
            supplied = authorization[7:].strip()
    if supplied and settings.admin_token and hmac.compare_digest(supplied, settings.admin_token):
        return {
            "admin_user_id": "bearer", "username": "bearer", "admin_role": "owner",
            "session_id": None, "csrf_token": None, "auth_source": "api",
            "mfa_verified": True, "key_fingerprint": "",
        }
    raw_id = request.cookies.get(COOKIE_NAME, "")
    key = session_key(raw_id) if raw_id else ""
    if not key:
        return None
    with closing(connect(settings.database_url)) as connection:
        row = connection.execute(
            "SELECT s.id, s.admin_user_id, s.csrf_token, s.expires_at, s.revoked_at, s.mfa_verified_at, "
            "u.username, u.admin_role, u.disabled_at, u.key_fingerprint "
            "FROM admin_sessions s JOIN admin_users u ON u.id=s.admin_user_id WHERE s.id=?",
            (key,),
        ).fetchone()
    if not _valid_session(row):
        return None
    return {
        "admin_user_id": row["admin_user_id"], "username": row["username"],
        "admin_role": row["admin_role"], "session_id": row["id"],
        "csrf_token": row["csrf_token"], "auth_source": "admin_ui",
        "mfa_verified": bool(row["mfa_verified_at"]), "key_fingerprint": row["key_fingerprint"] or "",
    }


def front_account_allows_admin(request: Request) -> bool:
    """管理员入口的前台身份门槛。

    必须持有有效的 ``marguerite_mt_access`` 会话；若配置了 ``ADMIN_EMAIL``，
    该会话的邮箱还必须完全匹配。任何异常一律拒绝（fail-closed），
    避免把后台入口提前暴露给未登录或普通账户。
    """
    settings = request.app.state.settings
    try:
        from .multitenant.api import ACCESS_COOKIE
    except Exception:
        ACCESS_COOKIE = "marguerite_mt_access"
    raw = request.cookies.get(ACCESS_COOKIE, "")
    if not raw:
        return False
    try:
        from .multitenant.auth import AuthService
        from .multitenant.db import Database

        database = Database(settings.database_url)
        try:
            identity = AuthService(database, privacy_salt=settings.privacy_salt).authenticate(
                raw, client_ip=request.client.host if request.client else ""
            )
        finally:
            database.close()
        user = identity.get("user") or {}
        if user.get("status") != "active":
            return False
        expected = getattr(settings, "admin_email", "") or ""
        if expected and str(user.get("email") or "").strip().lower() != expected:
            return False
        return True
    except Exception:
        return False


def require_admin_pending(request: Request) -> dict:
    identity = lookup_admin_identity(request)
    if identity is None:
        raise ApiError(401, "UNAUTHORIZED", "需要有效 Bearer token 或未吊销的后台 session")
    if request.method not in {"GET", "HEAD", "OPTIONS"} and identity["auth_source"] == "admin_ui":
        supplied_csrf = request.headers.get("x-admin-csrf", "")
        if not supplied_csrf or not identity["csrf_token"] or not hmac.compare_digest(supplied_csrf, identity["csrf_token"]):
            raise ApiError(403, "CSRF_REQUIRED", "session 写操作需要 X-Admin-CSRF")
    request.state.admin_identity = identity
    return identity


def require_admin(request: Request) -> dict:
    identity = lookup_admin_identity(request)
    if identity is None:
        raise ApiError(401, "UNAUTHORIZED", "需要有效 Bearer token 或未吊销的后台 session")
    if not identity["mfa_verified"]:
        raise ApiError(401, "MFA_REQUIRED", "请先上传 168 位管理员密钥完成第二次验证")
    if request.method not in {"GET", "HEAD", "OPTIONS"} and identity["auth_source"] == "admin_ui":
        supplied_csrf = request.headers.get("x-admin-csrf", "")
        if not supplied_csrf or identity["csrf_token"] is None or not hmac.compare_digest(supplied_csrf, identity["csrf_token"]):
            raise ApiError(403, "CSRF_REQUIRED", "session 写操作需要 X-Admin-CSRF")
    request.state.admin_identity = identity
    return identity


def require_roles(*roles: str):
    def dependency(request: Request, identity: dict = Depends(require_admin)) -> dict:
        if identity["admin_role"] not in roles:
            raise ApiError(403, "RBAC_FORBIDDEN", f"需要角色：{'/'.join(roles)}")
        return identity
    return dependency


def create_admin_session(connection: sqlite3.Connection, user, request: Request, *, mfa_verified: bool) -> tuple[str, str]:
    raw_session_id = secrets.token_urlsafe(32)
    csrf = secrets.token_urlsafe(24)
    created = datetime.now(TZ_UTC_8)
    ttl = timedelta(hours=FULL_SESSION_HOURS) if mfa_verified else timedelta(minutes=PENDING_SESSION_MINUTES)
    connection.execute(
        "INSERT INTO admin_sessions (id, admin_user_id, csrf_token, created_at, expires_at, ip, user_agent, mfa_verified_at) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        (
            session_key(raw_session_id), user["id"], csrf, created.isoformat(timespec="seconds"),
            (created + ttl).isoformat(timespec="seconds"),
            request.client.host if request.client else "", request.headers.get("user-agent", ""),
            created.isoformat(timespec="seconds") if mfa_verified else None,
        ),
    )
    return raw_session_id, csrf


def complete_admin_mfa(connection: sqlite3.Connection, session_id: str) -> None:
    now = datetime.now(TZ_UTC_8)
    connection.execute(
        "UPDATE admin_sessions SET mfa_verified_at=?, expires_at=? WHERE id=? AND revoked_at IS NULL",
        (now.isoformat(timespec="seconds"), (now + timedelta(hours=FULL_SESSION_HOURS)).isoformat(timespec="seconds"), session_id),
    )


def clear_admin_cookie(response, settings, request: Request) -> None:
    from .multitenant.base_url import cookie_secure_for_request

    response.delete_cookie(COOKIE_NAME, path="/", secure=cookie_secure_for_request(request, settings))


def set_admin_cookie(response, raw_session_id: str, settings, request: Request, *, pending: bool) -> None:
    from .multitenant.base_url import cookie_secure_for_request

    max_age_seconds = (
        PENDING_SESSION_MINUTES * SECONDS_PER_MINUTE if pending
        else FULL_SESSION_HOURS * SECONDS_PER_HOUR
    )
    response.set_cookie(
        COOKIE_NAME, raw_session_id, max_age=max_age_seconds, httponly=True,
        secure=cookie_secure_for_request(request, settings), samesite="lax", path="/",
    )


def login_limit_key(username: str, request: Request, settings, prefix: str = "password") -> str:
    ip = request.client.host if request.client else ""
    salt = settings.privacy_salt or "marguerite-admin"
    return hashlib.sha256(f"{prefix}:{salt}:{username.strip().lower()}:{ip}".encode("utf-8")).hexdigest()


def check_login_limit(connection: sqlite3.Connection, key: str) -> bool:
    row = connection.execute("SELECT locked_until FROM admin_login_limits WHERE key_hash=?", (key,)).fetchone()
    return bool(row and row["locked_until"] and row["locked_until"] > now_iso())


def record_login_failure(connection: sqlite3.Connection, key: str, *, max_failures: int, lock_minutes: int) -> None:
    now = datetime.now(TZ_UTC_8)
    row = connection.execute("SELECT * FROM admin_login_limits WHERE key_hash=?", (key,)).fetchone()
    if row is None:
        connection.execute(
            "INSERT INTO admin_login_limits (key_hash, failure_count, first_failed_at, locked_until) VALUES (?, 1, ?, NULL)",
            (key, now.isoformat(timespec="seconds")),
        )
        return
    count = int(row["failure_count"] or 0) + 1
    locked = (now + timedelta(minutes=lock_minutes)).isoformat(timespec="seconds") if count >= max_failures else None
    connection.execute(
        "UPDATE admin_login_limits SET failure_count=?, locked_until=? WHERE key_hash=?",
        (count, locked, key),
    )


def clear_login_limit(connection: sqlite3.Connection, key: str) -> None:
    connection.execute("DELETE FROM admin_login_limits WHERE key_hash=?", (key,))


def write_admin_audit(
    connection: sqlite3.Connection,
    request: Request,
    actor: str,
    action: str,
    object_type: str,
    object_id: str,
    result: str,
    detail: dict,
) -> None:
    summary = f"{request.method} {request.url.path}"
    if request.url.query:
        summary += f"?{request.url.query}"
    connection.execute(
        "INSERT INTO admin_audit (at, admin_user_id, action, object_type, object_id, result, ip, request_summary_hash, detail) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        (
            now_iso(), actor, action, object_type, object_id[:200], result,
            request.client.host if request.client else "",
            hashlib.sha256(summary.encode("utf-8")).hexdigest(),
            json.dumps(detail, ensure_ascii=False)[:4000],
        ),
    )


def log_admin_surface_denied(settings, request: Request, reason: str) -> None:
    """静态后台未授权访问写审计；审计失败不能把 404 变成 500。"""
    path = request.url.path[:300]
    try:
        with closing(connect(settings.database_url)) as connection:
            write_admin_audit(
                connection, request, "anonymous", "admin.surface.denied", "admin_console", path,
                "denied", {"reason": reason, "path": path},
            )
            connection.commit()
    except (sqlite3.Error, OSError):
        return
