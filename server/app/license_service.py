"""Licensed entitlement issuance shared by email activation and desktop device login."""
from __future__ import annotations

import hashlib
import json
import secrets
import sqlite3
from datetime import datetime, timedelta, timezone

from .errors import ApiError
from .licensing import sign_entitlement

TZ_UTC_8 = timezone(timedelta(hours=8))


def timestamp() -> str:
    return datetime.now(TZ_UTC_8).isoformat(timespec="seconds")


def new_access_token(connection: sqlite3.Connection, user_id: str) -> str:
    raw = secrets.token_urlsafe(32)
    connection.execute(
        "INSERT INTO activation_tokens (id, user_id, created_at) VALUES (?, ?, ?)",
        (hashlib.sha256(raw.encode("utf-8")).hexdigest(), user_id, timestamp()),
    )
    return raw


def models_catalog(connection: sqlite3.Connection, tier_id: str | None) -> list[dict]:
    """对外模型目录（权益同步载荷）：已发布模型 + 档位 allowed 标记 + 倍率。

    目录是**未签名伴随字段**：签名授权体保持既有形状（桌面端 Rust 校验不受影响），
    真正的调用裁决始终在网关 tier_gate；目录只供桌面端展示与锁标记同步。
    """
    from .commerce.store import public_model_card  # 函数内导入：避免 commerce 路由链被授权模块拉起

    allowed: list[str] = []
    if tier_id:
        tier = connection.execute(
            "SELECT allowed_models_json FROM license_tiers WHERE id=?", (tier_id,)
        ).fetchone()
        if tier is not None and tier["allowed_models_json"]:
            try:
                parsed = json.loads(tier["allowed_models_json"])
                if isinstance(parsed, list):
                    allowed = [str(item) for item in parsed]
            except (TypeError, ValueError):
                allowed = []
    wildcard = "*" in allowed
    rows = connection.execute(
        "SELECT * FROM sf_models WHERE status='published' ORDER BY sort_order, id"
    ).fetchall()
    items: list[dict] = []
    for row in rows:
        card = public_model_card(row, available=True)
        card["allowed"] = bool(wildcard or row["id"] in allowed)
        items.append(card)
    return items


def issue_response(settings, connection: sqlite3.Connection, user_id: str, access_token: str | None = None,
                   *, tier_id: str | None = None) -> dict:
    row = connection.execute(
        "SELECT u.id AS user_id, l.status, t.id AS tier_id, t.feature_keys_json, r.revoked_at AS tier_revoked_at "
        "FROM license_users u JOIN licenses l ON l.user_id=u.id "
        "JOIN license_tiers t ON t.id=COALESCE(?,l.tier_id) "
        "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE u.id=?",
        (tier_id, user_id),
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
    # 模型目录+倍率+allowed 标记随权益一起下发：官网后台发布后，桌面端刷新权益即可同步。
    result["models_catalog"] = models_catalog(connection, row["tier_id"])
    if access_token is not None:
        result["access_token"] = access_token
    return result
