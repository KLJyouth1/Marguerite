from __future__ import annotations

import secrets

from app.errors import ApiError

from .audit import write_audit
from .auth import AuthService, public_user, token_hash
from .resources import require_membership
from .util import new_id, now_ms

ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
TTL_MS = 15 * 60 * 1000
CLIENT_NAME_MAX_LENGTH = 200
POLL_INTERVAL_SECONDS = 5
# 设备码授权页是官网上的可交互页面；旧值指向 POST /api/v1/auth/device/verify，
# 用户点开只会得到 405（#9）。页面读取 ?user_code= 预填设备码。
VERIFICATION_PAGE_PATH = "/device.html"
GRANT_STATUS_PENDING = "pending"
GRANT_STATUS_APPROVED = "approved"
GRANT_STATUS_DENIED = "denied"
GRANT_STATUS_CONSUMED = "consumed"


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
        verification_uri = f"{base_url.rstrip('/')}{VERIFICATION_PAGE_PATH}"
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
            if row["revoked_at_ms"] is not None:
                raise ApiError(403, "ACCESS_DENIED", "用户已撤销该设备授权")
            if row["status"] == GRANT_STATUS_CONSUMED:
                raise ApiError(409, "DEVICE_CODE_CONSUMED", "设备码已兑换，不能重复使用")
            if row["status"] == GRANT_STATUS_PENDING:
                raise ApiError(400, "AUTHORIZATION_PENDING", "用户尚未批准设备")
            if row["status"] == GRANT_STATUS_DENIED:
                raise ApiError(403, "ACCESS_DENIED", "用户已拒绝设备")
            if row["expires_at_ms"] <= at:
                raise ApiError(410, "DEVICE_CODE_EXPIRED", "设备码已过期")
            user = connection.execute("SELECT * FROM mt_users WHERE id=?", (row["user_id"],)).fetchone()
            auth = AuthService(self.db, privacy_salt="")
            session = auth._new_session(connection, row["user_id"], row["client_name"], client_ip, at)
            cursor = connection.execute(
                "UPDATE mt_device_grants SET status='consumed',consumed_at_ms=?,session_id=? "
                "WHERE device_code_hash=? AND status='approved' AND revoked_at_ms IS NULL",
                (at, session["id"], row["device_code_hash"]),
            )
            if cursor.rowcount != 1:
                raise ApiError(409, "DEVICE_CODE_CONSUMED", "设备码已被其他请求兑换")
            memberships = auth._memberships(connection, row["user_id"])
            return {
                "access_token": session["access_token"], "refresh_token": session["refresh_token"],
                "token_type": "Bearer", "expires_in": 1800, "csrf_token": session["csrf_token"],
                "user": public_user(user), "memberships": memberships,
            }

    def list_grants(self, *, user_id: str) -> list[dict]:
        """当前用户发起过的设备码授权记录；永不返回 device_code_hash。"""
        with self.db.connection() as connection:
            rows = connection.execute(
                """SELECT user_code,client_name,status,created_at_ms,expires_at_ms,
                          verified_at_ms,consumed_at_ms,revoked_at_ms,session_id
                   FROM mt_device_grants WHERE user_id=?
                   ORDER BY created_at_ms DESC,user_code""",
                (user_id,),
            ).fetchall()
        return [dict(row) for row in rows]

    def revoke_grant(self, *, user_id: str, user_code: str) -> dict:
        """撤销一条设备码授权：未兑换的作废设备码，已兑换的同步吊销其会话。

        幂等：已撤销的记录重复调用返回当前状态（session_revoked=False），不重复写审计。
        """
        code = user_code.upper()
        at = now_ms()
        session_revoked = False
        with self.db.transaction() as connection:
            row = connection.execute(
                "SELECT * FROM mt_device_grants WHERE user_code=? AND user_id=?", (code, user_id),
            ).fetchone()
            if row is None:
                raise ApiError(404, "DEVICE_GRANT_NOT_FOUND", "设备授权记录不存在")
            if row["revoked_at_ms"] is None:
                status = row["status"]
                if status in (GRANT_STATUS_PENDING, GRANT_STATUS_APPROVED):
                    # 未兑换的授权作废：状态改为 denied，轮询 token 的客户端会收到 ACCESS_DENIED。
                    connection.execute(
                        "UPDATE mt_device_grants SET status='denied',revoked_at_ms=? "
                        "WHERE user_code=? AND user_id=? AND revoked_at_ms IS NULL",
                        (at, code, user_id),
                    )
                    status = GRANT_STATUS_DENIED
                else:
                    connection.execute(
                        "UPDATE mt_device_grants SET revoked_at_ms=? "
                        "WHERE user_code=? AND user_id=? AND revoked_at_ms IS NULL",
                        (at, code, user_id),
                    )
                if row["session_id"]:
                    cursor = connection.execute(
                        "UPDATE mt_sessions SET revoked_at_ms=? "
                        "WHERE id=? AND user_id=? AND revoked_at_ms IS NULL",
                        (at, row["session_id"], user_id),
                    )
                    session_revoked = cursor.rowcount == 1
                write_audit(
                    connection, org_id=row["org_id"], actor_type="user", actor_id=user_id,
                    action="device.grant.revoke", object_type="device_grant", object_id=code,
                    before={"status": row["status"]},
                    after={"status": status, "session_revoked": session_revoked},
                )
            final = connection.execute(
                "SELECT status,revoked_at_ms,session_id FROM mt_device_grants WHERE user_code=? AND user_id=?",
                (code, user_id),
            ).fetchone()
        return {
            "revoked": True, "user_code": code, "status": final["status"],
            "revoked_at_ms": final["revoked_at_ms"], "session_id": final["session_id"],
            "session_revoked": session_revoked,
        }
