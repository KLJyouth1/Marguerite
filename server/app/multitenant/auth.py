from __future__ import annotations

import hashlib
import hmac
import re
import secrets
import smtplib
from email.message import EmailMessage
from urllib.parse import quote

from starlette import status

from app.errors import ApiError

from .audit import write_audit
from .util import iso_ms, new_id, now_ms

EMAIL = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
ACCESS_TTL_MS = 30 * 60 * 1000
REFRESH_TTL_MS = 30 * 24 * 60 * 60 * 1000
VERIFY_TTL_MS = 24 * 60 * 60 * 1000
RECOVERY_TTL_MS = 30 * 60 * 1000
SCRYPT_N = 32_768
SCRYPT_R = 8
SCRYPT_P = 1
_SMTP_TIMEOUT_SECONDS = 10
_LOGIN_FAILURE_COUNT_INITIAL = 0
_LOGIN_FAILURE_COUNT_STEP = 1
_LOGIN_LOCKOUT_MS = 15 * 60 * 1000
_LOGIN_LOCKOUT_AFTER_FAILURES = 5


def normalize_email(value: str) -> str:
    normalized = value.strip().lower()
    if not EMAIL.fullmatch(normalized):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "EMAIL_INVALID", "邮箱格式无效")
    return normalized


def hash_password(password: str) -> str:
    raw = password.encode("utf-8")
    if len(raw) < 12 or len(raw) > 1024:
        raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "PASSWORD_INVALID", "口令需为 12–1024 字节")
    salt = secrets.token_bytes(16)
    digest = hashlib.scrypt(raw, salt=salt, n=SCRYPT_N, r=SCRYPT_R, p=SCRYPT_P, dklen=32, maxmem=64 * 1024 * 1024)
    return f"scrypt${SCRYPT_N}${SCRYPT_R}${SCRYPT_P}${salt.hex()}${digest.hex()}"


def verify_password(password: str, encoded: str) -> bool:
    try:
        algorithm, n, r, p, salt, expected = encoded.split("$", 5)
        if algorithm != "scrypt":
            return False
        actual = hashlib.scrypt(
            password.encode("utf-8"), salt=bytes.fromhex(salt), n=int(n), r=int(r), p=int(p),
            dklen=len(bytes.fromhex(expected)), maxmem=64 * 1024 * 1024,
        )
        return hmac.compare_digest(actual, bytes.fromhex(expected))
    except (ValueError, TypeError):
        return False


def token_hash(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


_DUMMY_HASH = "scrypt$32768$8$1$00000000000000000000000000000000$" + hashlib.scrypt(
    b"not-the-password", salt=bytes(16), n=SCRYPT_N, r=SCRYPT_R, p=SCRYPT_P, dklen=32, maxmem=64 * 1024 * 1024
).hex()


def public_user(row) -> dict:
    return {
        "id": row["id"], "email": row["email"], "status": row["status"],
        "email_verified_at_ms": row["email_verified_at_ms"], "created_at_ms": row["created_at_ms"],
    }


class AuthService:
    def __init__(self, db, *, privacy_salt: str, mail_mode: str = "sandbox", smtp: dict | None = None) -> None:
        self.db = db
        self.privacy_salt = privacy_salt
        self.mail_mode = mail_mode
        self.smtp = smtp or {}

    def _memberships(self, connection, user_id: str) -> list[dict]:
        rows = connection.execute(
            "SELECT org_id,role FROM mt_memberships WHERE user_id=? ORDER BY org_id", (user_id,)
        ).fetchall()
        return [{"org_id": row["org_id"], "role": row["role"]} for row in rows]

    def _new_session(self, connection, user_id: str, device_name: str, client_ip: str, at_ms: int) -> dict:
        access = secrets.token_urlsafe(32)
        refresh = secrets.token_urlsafe(32)
        csrf = secrets.token_urlsafe(24)
        session_id = new_id()
        connection.execute(
            """INSERT INTO mt_sessions
            (id,user_id,access_hash,refresh_hash,csrf_hash,device_name,client_ip,created_at_ms,
             last_seen_at_ms,access_expires_at_ms,refresh_expires_at_ms,revoked_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,NULL)""",
            (session_id, user_id, token_hash(access), token_hash(refresh), token_hash(csrf), device_name[:200],
             client_ip, at_ms, at_ms, at_ms + ACCESS_TTL_MS, at_ms + REFRESH_TTL_MS),
        )
        return {
            "id": session_id, "access_token": access, "refresh_token": refresh,
            "access_expires_at_ms": at_ms + ACCESS_TTL_MS, "refresh_expires_at_ms": at_ms + REFRESH_TTL_MS,
            "csrf_token": csrf,
        }

    def _delivery(self, connection, *, user_id: str, email: str, purpose: str, base_url: str, at_ms: int) -> dict:
        raw = secrets.token_urlsafe(32)
        ttl = VERIFY_TTL_MS if purpose == "verify" else RECOVERY_TTL_MS
        connection.execute(
            """INSERT INTO mt_email_tokens
            (id,user_id,token_hash,purpose,base_url_snapshot,created_at_ms,expires_at_ms,consumed_at_ms)
            VALUES(?,?,?,?,?,?,?,NULL)""",
            (new_id(), user_id, token_hash(raw), purpose, base_url, at_ms, at_ms + ttl),
        )
        route = "verify-email" if purpose == "verify" else "password/reset"
        url = f"{base_url}/api/v1/auth/{route}?token={quote(raw)}"
        result = "sandbox"
        if self.mail_mode == "smtp":
            if not all(self.smtp.get(key) for key in ("host", "port", "from_address")):
                raise ApiError(status.HTTP_503_SERVICE_UNAVAILABLE, "SMTP_NOT_CONFIGURED", "SMTP 未配置，邮件未发送")
            message = EmailMessage()
            message["Subject"] = "Marguerite 邮箱验证" if purpose == "verify" else "Marguerite 口令找回"
            message["From"] = self.smtp["from_address"]
            message["To"] = email
            message.set_content(f"请使用以下一次性链接继续：\n{url}\n")
            try:
                with smtplib.SMTP(self.smtp["host"], int(self.smtp["port"]), timeout=_SMTP_TIMEOUT_SECONDS) as smtp:
                    if self.smtp.get("tls", True):
                        smtp.starttls()
                    if self.smtp.get("username"):
                        smtp.login(self.smtp["username"], self.smtp.get("password", ""))
                    smtp.send_message(message)
                result = "accepted"
            except (OSError, smtplib.SMTPException) as exc:
                raise ApiError(status.HTTP_502_BAD_GATEWAY, "SMTP_SEND_FAILED", "SMTP 发送失败，账号/令牌事务已回滚") from exc
        connection.execute(
            """INSERT INTO mt_email_deliveries
            (id,user_id,email,purpose,mode,result,base_url_snapshot,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?)""",
            (new_id(), user_id, email, purpose, self.mail_mode, result, base_url, at_ms),
        )
        delivery = {"mode": self.mail_mode, "result": result, "base_url_snapshot": base_url}
        if self.mail_mode == "sandbox":
            delivery["debug_url"] = url
        return delivery

    def register(self, *, email: str, password: str, org_name: str, device_name: str, client_ip: str, base_url: str) -> dict:
        email = normalize_email(email)
        if not org_name.strip():
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "ORG_NAME_REQUIRED", "组织名称不能为空")
        encoded = hash_password(password)
        at = now_ms()
        user_id, org_id = new_id(), new_id()
        with self.db.transaction() as connection:
            if connection.execute("SELECT 1 FROM mt_users WHERE email=?", (email,)).fetchone():
                raise ApiError(status.HTTP_409_CONFLICT, "USER_EXISTS", "邮箱已注册")
            connection.execute(
                "INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,created_at_ms,updated_at_ms) VALUES(?,?,?,NULL,'active',?,?)",
                (user_id, email, encoded, at, at),
            )
            connection.execute(
                "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,'active',?,?)",
                (org_id, org_name.strip()[:200], at, at),
            )
            connection.execute(
                "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'owner',?)",
                (org_id, user_id, at),
            )
            session = self._new_session(connection, user_id, device_name, client_ip, at)
            delivery = self._delivery(
                connection, user_id=user_id, email=email, purpose="verify", base_url=base_url.rstrip("/"), at_ms=at,
            )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="user.register",
                object_type="org", object_id=org_id, after={"email": email}, at_ms=at,
            )
            user = public_user(connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone())
            org = dict(connection.execute("SELECT * FROM mt_orgs WHERE id=?", (org_id,)).fetchone())
            memberships = self._memberships(connection, user_id)
        return {"user": user, "org": org, "session": session, "csrf_token": session["csrf_token"],
                "memberships": memberships, "delivery": delivery}

    def _rate_key(self, email: str, client_ip: str) -> str:
        return token_hash(f"{self.privacy_salt}:{email}:{client_ip}")

    def login(self, email: str, password: str, device_name: str, client_ip: str) -> dict:
        email = normalize_email(email)
        at = now_ms()
        key = self._rate_key(email, client_ip)
        failure: ApiError | None = None
        outcome: dict | None = None
        with self.db.transaction() as connection:
            limited = connection.execute("SELECT * FROM mt_login_rate_limits WHERE key_hash=?", (key,)).fetchone()
            if limited and limited["locked_until_ms"] > at:
                raise ApiError(status.HTTP_429_TOO_MANY_REQUESTS, "LOGIN_RATE_LIMITED", "失败次数过多，请稍后再试")
            row = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            valid = row is not None and row["status"] == "active" and verify_password(password, row["password_hash"] if row else _DUMMY_HASH)
            if row is None:
                verify_password(password, _DUMMY_HASH)
            if not valid:
                count = (limited["failure_count"] if limited else _LOGIN_FAILURE_COUNT_INITIAL) + _LOGIN_FAILURE_COUNT_STEP
                locked_until = at + _LOGIN_LOCKOUT_MS if count >= _LOGIN_LOCKOUT_AFTER_FAILURES else 0
                if limited:
                    connection.execute(
                        "UPDATE mt_login_rate_limits SET failure_count=?,locked_until_ms=? WHERE key_hash=?",
                        (count, locked_until, key),
                    )
                else:
                    connection.execute(
                        "INSERT INTO mt_login_rate_limits(key_hash,failure_count,first_failed_at_ms,locked_until_ms) VALUES(?,?,?,?)",
                        (key, count, at, locked_until),
                    )
                failure = ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "邮箱或口令错误")
            else:
                connection.execute("DELETE FROM mt_login_rate_limits WHERE key_hash=?", (key,))
                session = self._new_session(connection, row["id"], device_name, client_ip, at)
                write_audit(
                    connection, org_id=None, actor_type="user", actor_id=row["id"], action="session.login",
                    object_type="session", object_id=session["id"], at_ms=at,
                )
                outcome = {"user": public_user(row), "session": session, "csrf_token": session["csrf_token"],
                           "memberships": self._memberships(connection, row["id"])}
        if failure is not None:
            raise failure
        return outcome

    def authenticate(self, access_token: str, client_ip: str = "") -> dict:
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                """SELECT s.*,u.email,u.status,u.email_verified_at_ms,u.created_at_ms AS user_created_at_ms
                FROM mt_sessions s JOIN mt_users u ON u.id=s.user_id
                WHERE s.access_hash=? AND s.revoked_at_ms IS NULL""",
                (token_hash(access_token),),
            ).fetchone()
            if row is None or row["access_expires_at_ms"] <= at or row["status"] != "active":
                raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "会话无效或已过期")
            connection.execute("UPDATE mt_sessions SET last_seen_at_ms=? WHERE id=?", (at, row["id"]))
            return {
                "session_id": row["id"],
                "user": {"id": row["user_id"], "email": row["email"], "status": row["status"],
                         "email_verified_at_ms": row["email_verified_at_ms"], "created_at_ms": row["user_created_at_ms"]},
                "memberships": self._memberships(connection, row["user_id"]),
            }

    def refresh(self, refresh_token: str, client_ip: str) -> dict:
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                "SELECT * FROM mt_sessions WHERE refresh_hash=? AND revoked_at_ms IS NULL", (token_hash(refresh_token),)
            ).fetchone()
            if row is None or row["refresh_expires_at_ms"] <= at:
                raise ApiError(status.HTTP_401_UNAUTHORIZED, "UNAUTHORIZED", "刷新令牌无效或已过期")
            access = secrets.token_urlsafe(32)
            new_refresh = secrets.token_urlsafe(32)
            csrf = secrets.token_urlsafe(24)
            connection.execute(
                """UPDATE mt_sessions SET access_hash=?,refresh_hash=?,csrf_hash=?,last_seen_at_ms=?,
                access_expires_at_ms=?,refresh_expires_at_ms=? WHERE id=?""",
                (token_hash(access), token_hash(new_refresh), token_hash(csrf), at,
                 at + ACCESS_TTL_MS, at + REFRESH_TTL_MS, row["id"]),
            )
            user = public_user(connection.execute("SELECT * FROM mt_users WHERE id=?", (row["user_id"],)).fetchone())
            session = {"id": row["id"], "access_token": access, "refresh_token": new_refresh,
                       "access_expires_at_ms": at + ACCESS_TTL_MS, "refresh_expires_at_ms": at + REFRESH_TTL_MS,
                       "csrf_token": csrf}
            result = {"user": user, "session": session, "csrf_token": csrf,
                      "memberships": self._memberships(connection, row["user_id"])}
            result.update(session)
            return result

    def list_sessions(self, user_id: str) -> list[dict]:
        with self.db.connection() as connection:
            rows = connection.execute(
                """SELECT id,device_name,client_ip,created_at_ms,last_seen_at_ms,
                access_expires_at_ms,refresh_expires_at_ms,revoked_at_ms
                FROM mt_sessions WHERE user_id=? ORDER BY created_at_ms DESC""", (user_id,),
            ).fetchall()
        return [dict(row) for row in rows]

    def revoke_session(self, user_id: str, session_id: str) -> None:
        with self.db.transaction() as connection:
            cursor = connection.execute(
                "UPDATE mt_sessions SET revoked_at_ms=? WHERE id=? AND user_id=? AND revoked_at_ms IS NULL",
                (now_ms(), session_id, user_id),
            )
            if cursor.rowcount == 0:
                raise ApiError(status.HTTP_404_NOT_FOUND, "SESSION_NOT_FOUND", "设备会话不存在")
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=user_id, action="session.revoke",
                object_type="session", object_id=session_id,
            )

    def forgot_password(self, email: str, base_url: str) -> dict:
        email = normalize_email(email)
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute("SELECT * FROM mt_users WHERE email=?", (email,)).fetchone()
            if row is None:
                return {"mode": self.mail_mode, "result": "accepted"}
            return self._delivery(
                connection, user_id=row["id"], email=email, purpose="recovery", base_url=base_url.rstrip("/"), at_ms=at,
            )

    def _consume_email_token(self, connection, raw: str, purpose: str):
        row = connection.execute(
            "SELECT * FROM mt_email_tokens WHERE token_hash=? AND purpose=? AND consumed_at_ms IS NULL",
            (token_hash(raw), purpose),
        ).fetchone()
        if row is None or row["expires_at_ms"] <= now_ms():
            raise ApiError(status.HTTP_410_GONE, "EMAIL_TOKEN_INVALID", "邮件令牌无效或已过期")
        connection.execute("UPDATE mt_email_tokens SET consumed_at_ms=? WHERE id=?", (now_ms(), row["id"]))
        return row

    def verify_email(self, raw: str) -> dict:
        with self.db.transaction() as connection:
            token = self._consume_email_token(connection, raw, "verify")
            connection.execute("UPDATE mt_users SET email_verified_at_ms=?,updated_at_ms=? WHERE id=?",
                               (now_ms(), now_ms(), token["user_id"]))
        return {"verified": True}

    def reset_password(self, raw: str, password: str) -> dict:
        encoded = hash_password(password)
        with self.db.transaction() as connection:
            token = self._consume_email_token(connection, raw, "recovery")
            connection.execute("UPDATE mt_users SET password_hash=?,updated_at_ms=? WHERE id=?",
                               (encoded, now_ms(), token["user_id"]))
            connection.execute("UPDATE mt_sessions SET revoked_at_ms=? WHERE user_id=? AND revoked_at_ms IS NULL",
                               (now_ms(), token["user_id"]))
            write_audit(
                connection, org_id=None, actor_type="user", actor_id=token["user_id"], action="password.reset",
                object_type="user", object_id=token["user_id"],
            )
        return {"reset": True}
