"""数据面密钥：签发、校验、吊销、RPM。

密钥只在签发时返回一次明文；库里存前缀（用于定位）与 SHA-256（用于比对）。
身份仍挂在现有 ``mt_orgs`` / ``mt_users`` 上，不另建账号体系。
"""
from __future__ import annotations

import hashlib
import hmac
import json
import secrets
import threading
import time
from collections import defaultdict, deque
from typing import Any

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

PREFIX = "mgw"
_RPM_LOCK = threading.Lock()
_RPM_WINDOWS: dict[str, deque[float]] = defaultdict(deque)

# HARDCODED-CONSTANTS
# RPM 滑动窗口长度与最小重试间隔；0 = 密钥未配置 RPM。
NO_RPM = 0
RATE_WINDOW_SECONDS = 60
MIN_RETRY_AFTER_SECONDS = 1


def issue_key(connection, *, org_id: str, user_id: str | None, name: str,
              allowed_models: list[str] | None, rpm: int) -> tuple[str, dict[str, Any]]:
    from app.billing import tier_gate

    org = connection.execute("SELECT id FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
    if org is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在，无法签发密钥")
    if user_id:
        member = connection.execute(
            "SELECT 1 AS present FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id)
        ).fetchone()
        if member is None:
            raise ApiError(422, "MEMBERSHIP_REQUIRED", "用户不属于该组织")
    tier = tier_gate.resolve_org_tier(connection, org_id)
    tier_gate.assert_gateway_allowed(tier)
    tier_gate.assert_key_limit(connection, tier, org_id)
    tier_gate.assert_models_subset(tier, list(allowed_models or []))
    effective_rpm = tier_gate.effective_rpm(tier, rpm)
    token = secrets.token_urlsafe(32)
    handle = secrets.token_hex(4)
    prefix = f"{PREFIX}_{handle}"
    plaintext = f"{prefix}_{token}"
    key_id = new_id()
    connection.execute(
        """INSERT INTO gw_api_keys
        (id,org_id,user_id,name,prefix,key_hash,allowed_models_json,rpm,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?)""",
        (key_id, org_id, user_id, name.strip() or "default", prefix,
         hashlib.sha256(plaintext.encode("utf-8")).hexdigest(),
         json.dumps(sorted(allowed_models or []), ensure_ascii=False),
         effective_rpm, now_ms()),
    )
    row = connection.execute("SELECT * FROM gw_api_keys WHERE id=?", (key_id,)).fetchone()
    return plaintext, dict(row)


def authenticate(connection, authorization: str | None) -> dict[str, Any]:
    raw = (authorization or "").strip()
    if raw.lower().startswith("bearer "):
        raw = raw[7:].strip()
    if not raw.startswith(f"{PREFIX}_") or raw.count("_") < 2:
        raise ApiError(401, "INVALID_API_KEY", "缺少或格式错误的网关密钥")
    prefix = "_".join(raw.split("_")[:2])
    row = connection.execute("SELECT * FROM gw_api_keys WHERE prefix=?", (prefix,)).fetchone()
    if row is None or row["revoked_at_ms"]:
        raise ApiError(401, "INVALID_API_KEY", "网关密钥无效或已吊销")
    digest = hashlib.sha256(raw.encode("utf-8")).hexdigest()
    if not hmac.compare_digest(digest, row["key_hash"]):
        raise ApiError(401, "INVALID_API_KEY", "网关密钥无效或已吊销")
    connection.execute("UPDATE gw_api_keys SET last_used_at_ms=? WHERE id=?", (now_ms(), row["id"]))
    return dict(row)


def check_rpm(key: dict[str, Any]) -> None:
    limit = int(key.get("rpm") or NO_RPM)
    if limit <= 0:
        return
    now = time.monotonic()
    window = _RPM_WINDOWS[key["id"]]
    with _RPM_LOCK:
        while window and now - window[0] >= RATE_WINDOW_SECONDS:
            window.popleft()
        if len(window) >= limit:
            retry_after = max(MIN_RETRY_AFTER_SECONDS, int(RATE_WINDOW_SECONDS - (now - window[0])))
            raise ApiError(429, "RATE_LIMITED", f"该密钥每分钟最多 {limit} 次请求，请 {retry_after}s 后重试")
        window.append(now)


def revoke_key(connection, key_id: str) -> bool:
    cursor = connection.execute(
        "UPDATE gw_api_keys SET revoked_at_ms=? WHERE id=? AND revoked_at_ms IS NULL", (now_ms(), key_id)
    )
    return cursor.rowcount == 1


def key_view(row: Any) -> dict[str, Any]:
    value = dict(row)
    value.pop("key_hash", None)
    return {
        "id": value["id"],
        "org_id": value["org_id"],
        "user_id": value.get("user_id"),
        "name": value["name"],
        "prefix": value["prefix"],
        "allowed_models": json.loads(value.get("allowed_models_json") or "[]"),
        "rpm": value.get("rpm") or 0,
        "revoked_at_ms": value.get("revoked_at_ms"),
        "created_at_ms": value["created_at_ms"],
        "last_used_at_ms": value.get("last_used_at_ms"),
    }
