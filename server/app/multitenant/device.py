from __future__ import annotations

import secrets

from app.errors import ApiError

from .auth import AuthService, public_user, token_hash
from .resources import require_membership
from .util import new_id, now_ms

ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
TTL_MS = 15 * 60 * 1000
CLIENT_NAME_MAX_LENGTH = 200
POLL_INTERVAL_SECONDS = 5


class DeviceService:
    def __init__(self, db) -> None:
        self.db = db

    def start(self, *, base_url: str, client_name: str) -> dict:
        raw = secrets.token_urlsafe(32)
        user_code = "-".join("".join(secrets.choice(ALPHABET) for _ in range(4)) for _ in range(2))
        at = now_ms()
        with self.db.transaction() as connection:
            connection.execute(
                """INSERT INTO mt_device_grants
                (device_code_hash,user_code,client_name,status,user_id,org_id,base_url_snapshot,
                 interval_seconds,created_at_ms,expires_at_ms,verified_at_ms,consumed_at_ms)
                VALUES(?,?,?,'pending',NULL,NULL,?,?,?,?,NULL,NULL)""",
                (token_hash(raw), user_code, client_name[:CLIENT_NAME_MAX_LENGTH], base_url.rstrip("/"), POLL_INTERVAL_SECONDS, at, at + TTL_MS),
            )
        verification_uri = f"{base_url.rstrip('/')}/api/v1/auth/device/verify"
        return {
            "device_code": raw, "user_code": user_code, "verification_uri": verification_uri,
            "verification_uri_complete": f"{verification_uri}?user_code={user_code}",
            "expires_in": TTL_MS // 1000, "interval": POLL_INTERVAL_SECONDS,
        }

    def verify(self, *, user_id: str, user_code: str, org_id: str, action: str) -> dict:
        if action not in {"approve", "deny"}:
            raise ApiError(422, "DEVICE_ACTION_INVALID", "设备授权动作无效")
        at = now_ms()
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id)
            row = connection.execute(
                "SELECT * FROM mt_device_grants WHERE user_code=? AND status='pending'", (user_code.upper(),),
            ).fetchone()
            if row is None:
                raise ApiError(404, "DEVICE_CODE_NOT_FOUND", "待授权设备码不存在")
            if row["expires_at_ms"] <= at:
                raise ApiError(410, "DEVICE_CODE_EXPIRED", "设备码已过期")
            status = "approved" if action == "approve" else "denied"
            connection.execute(
                "UPDATE mt_device_grants SET status=?,user_id=?,org_id=?,verified_at_ms=? WHERE device_code_hash=? AND status='pending'",
                (status, user_id, org_id, at, row["device_code_hash"]),
            )
        return {"status": status, "user_code": user_code.upper()}

    def token(self, *, device_code: str, client_ip: str) -> dict:
        at = now_ms()
        with self.db.transaction() as connection:
            row = connection.execute(
                "SELECT * FROM mt_device_grants WHERE device_code_hash=?", (token_hash(device_code),),
            ).fetchone()
            if row is None:
                raise ApiError(404, "DEVICE_CODE_NOT_FOUND", "设备码不存在")
            if row["status"] == "consumed":
                raise ApiError(409, "DEVICE_CODE_CONSUMED", "设备码已兑换，不能重复使用")
            if row["status"] == "pending":
                raise ApiError(400, "AUTHORIZATION_PENDING", "用户尚未批准设备")
            if row["status"] == "denied":
                raise ApiError(403, "ACCESS_DENIED", "用户已拒绝设备")
            if row["expires_at_ms"] <= at:
                raise ApiError(410, "DEVICE_CODE_EXPIRED", "设备码已过期")
            user = connection.execute("SELECT * FROM mt_users WHERE id=?", (row["user_id"],)).fetchone()
            auth = AuthService(self.db, privacy_salt="")
            session = auth._new_session(connection, row["user_id"], row["client_name"], client_ip, at)
            cursor = connection.execute(
                "UPDATE mt_device_grants SET status='consumed',consumed_at_ms=? WHERE device_code_hash=? AND status='approved'",
                (at, row["device_code_hash"]),
            )
            if cursor.rowcount != 1:
                raise ApiError(409, "DEVICE_CODE_CONSUMED", "设备码已被其他请求兑换")
            memberships = auth._memberships(connection, row["user_id"])
            return {
                "access_token": session["access_token"], "refresh_token": session["refresh_token"],
                "token_type": "Bearer", "expires_in": 1800, "csrf_token": session["csrf_token"],
                "user": public_user(user), "memberships": memberships,
            }
