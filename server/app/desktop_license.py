"""Desktop device-code login and account-to-license bridge.

The site already has two account systems: ``mt_users`` for the account console
and ``license_users`` for the desktop entitlement. This module is the narrow,
explicit bridge between them. It deliberately does not merge passwords or copy
sessions: a desktop device gets only a scoped license token.
"""
from __future__ import annotations

import hashlib
import secrets
import sqlite3
import uuid
from datetime import datetime, timedelta, timezone

from .billing import tier_gate
from .errors import ApiError
from .license_service import issue_response, new_access_token, timestamp

TZ_UTC_8 = timezone(timedelta(hours=8))
ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
TTL_MS = 15 * 60 * 1000
POLL_INTERVAL_SECONDS = 5
CLIENT_NAME_MAX = 200
PENDING_PER_IP = 10

# HARDCODED-CONSTANTS
# 档位未配置设备上限时的缺省：1 台（会员档最小可用）。
DEFAULT_DEVICE_LIMIT = 1
NON_NEGATIVE = 0


def now_ms() -> int:
    return int(datetime.now(TZ_UTC_8).timestamp() * 1000)


def token_hash(value: str) -> str:
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def _license_for_org(connection: sqlite3.Connection, org_id: str) -> str:
    tier = tier_gate.resolve_org_tier(connection, org_id)
    tier_id = str(tier["id"])
    revoked = connection.execute(
        "SELECT 1 FROM license_tier_revocations WHERE tier_id=?", (tier_id,)
    ).fetchone()
    if revoked:
        raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
    return tier_id


def ensure_bridge_license(
    connection: sqlite3.Connection, *, user_id: str, org_id: str,
) -> str:
    """Return a license_users.id linked to the site account.

    A license created here has ``source='account'`` and follows the org's
    active plan (or the free tier). A pre-existing manual license is returned
    untouched so an admin grant cannot be silently overwritten by a purchase.
    """
    user = connection.execute(
        "SELECT id,email,status FROM mt_users WHERE id=?", (user_id,)
    ).fetchone()
    if user is None or user["status"] != "active":
        raise ApiError(403, "ACCOUNT_UNAVAILABLE", "站点账号不可用")
    membership = connection.execute(
        "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?",
        (org_id, user_id),
    ).fetchone()
    if membership is None:
        raise ApiError(403, "ORG_MEMBERSHIP_REQUIRED", "当前账号不属于该组织")
    tier_id = _license_for_org(connection, org_id)

    existing = connection.execute(
        "SELECT * FROM license_users WHERE mt_user_id=? OR email=? COLLATE NOCASE "
        "ORDER BY CASE WHEN mt_user_id=? THEN 0 ELSE 1 END LIMIT 1",
        (user_id, user["email"], user_id),
    ).fetchone()
    if existing is not None:
        if existing["disabled_at"]:
            raise ApiError(403, "LICENSE_USER_DISABLED", "授权账号已停用")
        if existing["mt_user_id"] and existing["mt_user_id"] != user_id:
            raise ApiError(409, "LICENSE_IDENTITY_CONFLICT", "该授权已绑定其他站点账号")
        connection.execute(
            "UPDATE license_users SET mt_user_id=?, mt_org_id=? WHERE id=?",
            (user_id, org_id, existing["id"]),
        )
        license_user_id = existing["id"]
    else:
        license_user_id = uuid.uuid4().hex
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at,mt_user_id,mt_org_id) "
            "VALUES (?,?,NULL,?,?,?)",
            (license_user_id, user["email"], timestamp(), user_id, org_id),
        )

    license_row = connection.execute(
        "SELECT * FROM licenses WHERE user_id=?", (license_user_id,)
    ).fetchone()
    if license_row is None:
        connection.execute(
            "INSERT INTO licenses (id,user_id,tier_id,status,activated_at,source) "
            "VALUES (?,?,?,'active',?,'account')",
            (uuid.uuid4().hex, license_user_id, tier_id, timestamp()),
        )
    elif license_row["status"] != "active":
        raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
    elif license_row["source"] == "account" and license_row["tier_id"] != tier_id:
        connection.execute(
            "UPDATE licenses SET tier_id=? WHERE user_id=?", (tier_id, license_user_id)
        )
    return license_user_id


def sync_bridge_license(connection: sqlite3.Connection, license_user_id: str) -> None:
    """Refresh an account-sourced license from the current org plan.

    Manual licenses are left alone. This is what makes a purchase visible on
    the next desktop refresh without a second fulfillment pipeline.
    """
    row = connection.execute(
        "SELECT mt_org_id FROM license_users WHERE id=?", (license_user_id,)
    ).fetchone()
    if row is None or not row["mt_org_id"]:
        return
    license_row = connection.execute(
        "SELECT tier_id,source,status FROM licenses WHERE user_id=?", (license_user_id,)
    ).fetchone()
    if license_row is None or license_row["source"] != "account" or license_row["status"] != "active":
        return
    tier_id = _license_for_org(connection, row["mt_org_id"])
    if license_row["tier_id"] != tier_id:
        connection.execute(
            "UPDATE licenses SET tier_id=? WHERE user_id=?", (tier_id, license_user_id)
        )


def start(db, *, base_url: str, client_name: str, client_ip: str) -> dict:
    raw = secrets.token_urlsafe(32)
    user_code = "-".join("".join(secrets.choice(ALPHABET) for _ in range(4)) for _ in range(2))
    at = now_ms()
    with db.transaction() as connection:
        # Expired rows are inert; prune only old terminal rows, never an active code.
        connection.execute(
            "DELETE FROM desktop_device_grants WHERE expires_at_ms < ? AND status IN ('pending','denied')",
            (at - 3600_000,),
        )
        pending = connection.execute(
            "SELECT COUNT(*) AS n FROM desktop_device_grants "
            "WHERE client_ip=? AND status='pending' AND expires_at_ms>?",
            (client_ip, at),
        ).fetchone()
        if int(pending["n"]) >= PENDING_PER_IP:
            raise ApiError(429, "DEVICE_CODE_RATE_LIMITED", "设备码申请过于频繁，请稍后再试")
        connection.execute(
            """INSERT INTO desktop_device_grants
            (device_code_hash,user_code,client_name,client_ip,status,user_id,org_id,
             base_url_snapshot,interval_seconds,created_at_ms,expires_at_ms,verified_at_ms,consumed_at_ms)
            VALUES(?,?,?,?,'pending',NULL,NULL,?,?,?,?,NULL,NULL)""",
            (token_hash(raw), user_code, client_name[:CLIENT_NAME_MAX], client_ip,
             base_url.rstrip("/"), POLL_INTERVAL_SECONDS, at, at + TTL_MS),
        )
    verification = f"{base_url.rstrip('/')}/account/?device={user_code}"
    return {
        "device_code": raw,
        "user_code": user_code,
        "verification_uri": verification,
        "verification_uri_complete": verification,
        "expires_in": TTL_MS // 1000,
        "interval": POLL_INTERVAL_SECONDS,
    }


def approve(db, *, user_id: str, org_id: str, user_code: str, action: str) -> dict:
    if action not in {"approve", "deny"}:
        raise ApiError(422, "DEVICE_ACTION_INVALID", "设备授权动作无效")
    at = now_ms()
    with db.transaction() as connection:
        membership = connection.execute(
            "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?",
            (org_id, user_id),
        ).fetchone()
        if membership is None:
            raise ApiError(403, "ORG_MEMBERSHIP_REQUIRED", "当前账号不属于该组织")
        if membership["role"] not in ("owner", "admin"):
            raise ApiError(403, "ORG_ADMIN_REQUIRED", "只有组织所有者或管理员可以为桌面开通授权")
        row = connection.execute(
            "SELECT * FROM desktop_device_grants WHERE user_code=? AND status='pending'",
            (user_code.upper(),),
        ).fetchone()
        if row is None:
            raise ApiError(404, "DEVICE_CODE_NOT_FOUND", "待授权设备码不存在")
        if row["expires_at_ms"] <= at:
            raise ApiError(410, "DEVICE_CODE_EXPIRED", "设备码已过期")
        if action == "deny":
            connection.execute(
                "UPDATE desktop_device_grants SET status='denied',user_id=?,org_id=?,verified_at_ms=? "
                "WHERE device_code_hash=? AND status='pending'",
                (user_id, org_id, at, row["device_code_hash"]),
            )
            return {"status": "denied", "user_code": user_code.upper()}
        license_user_id = ensure_bridge_license(connection, user_id=user_id, org_id=org_id)
        connection.execute(
            "UPDATE desktop_device_grants SET status='approved',user_id=?,org_id=?,verified_at_ms=? "
            "WHERE device_code_hash=? AND status='pending'",
            (user_id, org_id, at, row["device_code_hash"]),
        )
        license_row = connection.execute(
            "SELECT l.tier_id FROM licenses l WHERE l.user_id=?", (license_user_id,)
        ).fetchone()
        return {
            "status": "approved",
            "user_code": user_code.upper(),
            "expires_in": max(0, (row["expires_at_ms"] - at) // 1000),
            "tier": license_row["tier_id"] if license_row else None,
        }


def poll(db, settings, *, device_code: str) -> dict:
    at = now_ms()
    with db.transaction() as connection:
        row = connection.execute(
            "SELECT * FROM desktop_device_grants WHERE device_code_hash=?",
            (token_hash(device_code),),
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
        if not row["user_id"] or not row["org_id"]:
            raise ApiError(409, "DEVICE_GRANT_INCOMPLETE", "设备授权缺少账号或组织")
        license_user_id = ensure_bridge_license(
            connection, user_id=row["user_id"], org_id=row["org_id"],
        )
        sync_bridge_license(connection, license_user_id)
        # 档位设备上限（2026-11-14）：按组织统计未吊销设备；到顶按档位策略处置：
        # reject=拒绝新绑定；evict_oldest=自动吊销最早绑定的一台并继续签发。
        tier = tier_gate.resolve_org_tier(connection, row["org_id"])
        limit = int(tier.get("plan", {}).get("max_devices", DEFAULT_DEVICE_LIMIT) or NON_NEGATIVE)
        policy = str(tier.get("plan", {}).get("device_limit_policy", "reject") or "reject")
        bound = int(connection.execute(
            "SELECT COUNT(*) AS n FROM desktop_devices WHERE org_id=? AND revoked_at_ms IS NULL",
            (row["org_id"],),
        ).fetchone()["n"])
        evicted = None
        if limit > 0 and bound >= limit:
            if policy == "evict_oldest":
                oldest = connection.execute(
                    """SELECT * FROM desktop_devices
                    WHERE org_id=? AND revoked_at_ms IS NULL
                    ORDER BY created_at_ms ASC, id ASC LIMIT 1""",
                    (row["org_id"],),
                ).fetchone()
                if oldest is not None:
                    connection.execute(
                        "UPDATE desktop_devices SET revoked_at_ms=? WHERE id=? AND revoked_at_ms IS NULL",
                        (at, oldest["id"]),
                    )
                    connection.execute(
                        "UPDATE activation_tokens SET revoked_at=? WHERE id=? AND revoked_at IS NULL",
                        (timestamp(), oldest["activation_token_id"]),
                    )
                    evicted = {"id": oldest["id"], "device_name": oldest["device_name"]}
                    from .multitenant.audit import write_audit

                    write_audit(
                        connection, org_id=row["org_id"], actor_type="system", actor_id="device-policy",
                        action="desktop.device.evict_oldest", object_type="desktop_device",
                        object_id=oldest["id"],
                        after={"reason": "device_limit_policy=evict_oldest", "limit": limit,
                               "device_name": oldest["device_name"]},
                        at_ms=at,
                    )
            else:
                raise ApiError(
                    409, "DEVICE_LIMIT_REACHED",
                    f"{tier['name']}档最多绑定 {limit} 台设备，当前已绑定 {bound} 台；"
                    "请先在个人中心吊销不再使用的设备",
                )
        raw_token = new_access_token(connection, license_user_id)
        token_id = token_hash(raw_token)
        device_id = uuid.uuid4().hex
        connection.execute(
            "INSERT INTO desktop_devices "
            "(id,user_id,org_id,license_user_id,device_name,activation_token_id,created_at_ms,last_seen_at_ms,revoked_at_ms) "
            "VALUES (?,?,?,?,?,?,?,?,NULL)",
            (device_id, row["user_id"], row["org_id"], license_user_id,
             row["client_name"], token_id, at, at),
        )
        cursor = connection.execute(
            "UPDATE desktop_device_grants SET status='consumed',consumed_at_ms=? "
            "WHERE device_code_hash=? AND status='approved'",
            (at, row["device_code_hash"]),
        )
        if cursor.rowcount != 1:
            raise ApiError(409, "DEVICE_CODE_CONSUMED", "设备码已被其他请求兑换")
        result = issue_response(settings, connection, license_user_id, raw_token)
        result.update({
            "state": "active",
            "device": {"id": device_id, "name": row["client_name"]},
            "evicted_device": evicted,
            "license": {
                "tier": result["entitlement"].get("tier"),
                "features": result["entitlement"].get("features", []),
                "exp": result["entitlement"].get("exp"),
            },
        })
        return result


def heartbeat(db, *, access_token: str, client_name: str | None = None) -> dict:
    """Record that an authorized desktop is alive.

    The token is the scoped access token issued by the device-code flow. Only
    the matching, non-revoked ``desktop_devices`` row is touched; the endpoint
    deliberately returns no entitlement and cannot mint a new token.
    """
    at = now_ms()
    digest = token_hash(access_token)
    with db.transaction() as connection:
        row = connection.execute(
            """SELECT d.id,d.user_id,d.org_id,d.device_name,d.created_at_ms,
                      d.last_seen_at_ms,d.revoked_at_ms
               FROM desktop_devices d
               JOIN activation_tokens t ON t.id=d.activation_token_id
               WHERE d.activation_token_id=?
                 AND d.revoked_at_ms IS NULL
                 AND t.revoked_at IS NULL""",
            (digest,),
        ).fetchone()
        if row is None:
            raise ApiError(401, "DESKTOP_DEVICE_NOT_BOUND", "该令牌尚未绑定桌面设备，或设备已被吊销")
        name = (client_name or "").strip()[:CLIENT_NAME_MAX] or None
        connection.execute(
            "UPDATE desktop_devices SET last_seen_at_ms=?, device_name=COALESCE(?, device_name) "
            "WHERE id=? AND revoked_at_ms IS NULL",
            (at, name, row["id"]),
        )
        return {
            "device_id": row["id"],
            "device_name": name or row["device_name"],
            "last_seen_at_ms": at,
            "created_at_ms": row["created_at_ms"],
            "state": "online",
        }


def list_devices(connection: sqlite3.Connection, *, user_id: str) -> list[dict]:
    rows = connection.execute(
        """SELECT d.id,d.org_id,d.device_name,d.created_at_ms,d.last_seen_at_ms,d.revoked_at_ms,
                  l.tier_id,l.status AS license_status
        FROM desktop_devices d LEFT JOIN licenses l ON l.user_id=d.license_user_id
        WHERE d.user_id=? ORDER BY d.created_at_ms DESC""",
        (user_id,),
    ).fetchall()
    return [dict(row) for row in rows]


def revoke_device(db, *, user_id: str, device_id: str) -> dict:
    at = now_ms()
    with db.transaction() as connection:
        row = connection.execute(
            "SELECT * FROM desktop_devices WHERE id=? AND user_id=?", (device_id, user_id),
        ).fetchone()
        if row is None:
            raise ApiError(404, "DESKTOP_DEVICE_NOT_FOUND", "桌面设备不存在")
        connection.execute(
            "UPDATE desktop_devices SET revoked_at_ms=? WHERE id=? AND revoked_at_ms IS NULL",
            (at, device_id),
        )
        connection.execute(
            "UPDATE activation_tokens SET revoked_at=? WHERE id=? AND revoked_at IS NULL",
            (timestamp(), row["activation_token_id"]),
        )
    return {"revoked": True, "id": device_id}


def admin_revoke_device(db, *, org_id: str, device_id: str, actor_id: str) -> dict:
    """后台按组织解绑设备；不需要知道设备属于哪个用户。"""
    at = now_ms()
    with db.transaction() as connection:
        row = connection.execute(
            "SELECT * FROM desktop_devices WHERE id=? AND org_id=?", (device_id, org_id),
        ).fetchone()
        if row is None:
            raise ApiError(404, "DESKTOP_DEVICE_NOT_FOUND", "该组织下没有这台设备")
        connection.execute(
            "UPDATE desktop_devices SET revoked_at_ms=? WHERE id=? AND revoked_at_ms IS NULL",
            (at, device_id),
        )
        connection.execute(
            "UPDATE activation_tokens SET revoked_at=? WHERE id=? AND revoked_at IS NULL",
            (timestamp(), row["activation_token_id"]),
        )
        from .multitenant.audit import write_audit

        write_audit(
            connection, org_id=org_id, actor_type="admin", actor_id=actor_id,
            action="desktop.device.admin_revoke", object_type="desktop_device", object_id=device_id,
            before={"revoked": row["revoked_at_ms"] is not None, "device_name": row["device_name"]},
            after={"revoked": True}, at_ms=at,
        )
    return {"revoked": True, "id": device_id}
