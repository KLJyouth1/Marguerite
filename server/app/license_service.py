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


def _account_membership(connection: sqlite3.Connection, license_user_id: str) -> dict | None:
    """返回 license 用户关联组织的真实会员/赠送快照；未关联时返回 None。

    多组织时列出全部，由客户端按 org_id 展示，不替用户猜“当前组织”。
    表可能尚未迁移：捕获缺失表并返回 None，不影响旧 license 激活。
    """
    from .billing import features as billing_features
    from .billing import tier_gate

    user = connection.execute(
        "SELECT mt_user_id, mt_org_id FROM license_users WHERE id=?", (license_user_id,),
    ).fetchone()
    if user is None or not user["mt_user_id"]:
        return None
    try:
        memberships = connection.execute(
            "SELECT org_id, role FROM mt_memberships WHERE user_id=? ORDER BY org_id",
            (user["mt_user_id"],),
        ).fetchall()
    except sqlite3.OperationalError:
        return None
    if not memberships:
        if not user["mt_org_id"]:
            return None
        memberships = [{"org_id": user["mt_org_id"], "role": ""}]
    orgs = []
    for membership in memberships:
        org_id = membership["org_id"]
        tier = tier_gate.resolve_org_tier(connection, org_id)
        trials = [
            dict(row) for row in connection.execute(
                """SELECT id,plan_code,days,status,starts_at_ms,ends_at_ms,granted_by
                FROM mt_trials WHERE org_id=? AND status='active' AND ends_at_ms>?
                ORDER BY ends_at_ms DESC""",
                (org_id, int(datetime.now(TZ_UTC_8).timestamp() * 1000)),
            ).fetchall()
        ]
        effective = billing_features.effective(
            connection, org_id=org_id, user_id=user["mt_user_id"],
        )
        enabled = [item["feature_key"] for item in effective if item.get("enabled")]
        orgs.append({
            "org_id": org_id,
            "role": membership["role"],
            "tier_id": tier["id"],
            "tier_name": tier["name"],
            "plan_code": (tier.get("plan") or {}).get("code"),
            "current_period_ends_at_ms": tier.get("entitlement_ends_at_ms"),
            "grants": trials,
            "features": enabled,
        })
    return {"user_id": user["mt_user_id"], "orgs": orgs}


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
    # 未签名的会员快照：仅供 APP/桌面端展示“官网购买或管理员赠送”的到期与能力。
    # 真正的调用裁决仍在网关 tier_gate / features，不能信任客户端保存的这块数据。
    membership = _account_membership(connection, row["user_id"])
    if membership is not None:
        result["membership"] = membership
    # 模型目录+倍率+allowed 标记随权益一起下发：官网后台发布后，桌面端刷新权益即可同步。
    result["models_catalog"] = models_catalog(connection, row["tier_id"])
    if access_token is not None:
        result["access_token"] = access_token
    return result
