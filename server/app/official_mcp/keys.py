"""``mgmcp_`` developer API keys, scopes, RPM and audit helpers.

Key 明文格式为 ``mgmcp_<handle>_<secret>``；数据库只保存可定位的 prefix 与
SHA-256。RPM 是进程内滑动窗口：部署多个 worker/多台主机时，各进程分别计数，
生产全局限流应由主会话接入 Redis/数据库（本模块不假装它是全局配额）。
"""

from __future__ import annotations

import hashlib
import hmac
import json
import re
import secrets
import threading
import time
from collections import defaultdict, deque
from typing import Any, Mapping

from app.multitenant.util import new_id, now_ms

from .errors import HTTP_TOO_MANY_REQUESTS, HTTP_UNPROCESSABLE_ENTITY, MCPError

KEY_PREFIX = "mgmcp"
DEFAULT_SCOPES = ("market.read", "account.read")
ALL_SCOPES = ("market.read", "backtest.run", "paper.trade", "account.read")
READ_SCOPES = frozenset(DEFAULT_SCOPES)
NO_RPM = 0
DEFAULT_RPM = 60
MAX_RPM = 10_000
RATE_WINDOW_SECONDS = 60
MIN_RETRY_AFTER_SECONDS = 1
MAX_REQUEST_ID_LENGTH = 128

_RPM_LOCK = threading.Lock()
_RPM_WINDOWS: dict[str, deque[float]] = defaultdict(deque)
_REQUEST_ID_RE = re.compile(r"^[A-Za-z0-9._:-]{1,128}$")
_SENSITIVE_DETAIL_FRAGMENTS = (
    "plaintext", "api_key", "apikey", "secret", "token", "authorization",
    "cookie", "password", "key_hash", "wrapped_key", "private_key",
)
_SECRET_TEXT_RE = re.compile(r"(?:mgmcp|mcpclaim)_[A-Za-z0-9_./~+=-]+")


def hash_key(raw: str) -> str:
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def hash_token(raw: str) -> str:
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def normalize_scopes(scopes: Any = None) -> list[str]:
    if scopes is None:
        values = list(DEFAULT_SCOPES)
    elif isinstance(scopes, str):
        values = [item.strip() for item in scopes.split(",") if item.strip()]
    else:
        try:
            values = [str(item).strip() for item in scopes]
        except TypeError as exc:
            raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "SCOPES_INVALID", "scopes 必须是字符串数组") from exc
    unknown = sorted(set(values) - set(ALL_SCOPES))
    if unknown:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "SCOPE_UNKNOWN", f"未知 scope：{', '.join(unknown)}")
    return sorted(set(values))


def parse_scopes(row_or_value: Any) -> list[str]:
    if isinstance(row_or_value, str):
        raw = row_or_value
    elif isinstance(row_or_value, Mapping):
        raw = row_or_value.get("scopes_json") or "[]"
    else:
        raw = row_or_value["scopes_json"]
    try:
        value = json.loads(raw or "[]")
    except (TypeError, ValueError):
        return []
    return [str(item) for item in value] if isinstance(value, list) else []


def _row_dict(row: Any) -> dict[str, Any]:
    return dict(row) if row is not None else {}


def actor_id(actor: Any) -> str:
    if isinstance(actor, str):
        return actor
    if isinstance(actor, Mapping):
        value = actor.get("user_id") or actor.get("admin_user_id") or actor.get("id")
        if not value and isinstance(actor.get("user"), Mapping):
            value = actor["user"].get("id") or actor["user"].get("user_id")
        if value:
            return str(value)
    return ""


def is_admin(actor: Any) -> bool:
    """平台管理员判定。

    普通会话里的组织 owner/admin 不能因此获得平台审核权。主会话必须把
    ``require_roles``/管理员中间件得到的 actor 显式传成 ``is_admin=True``
    或带 ``admin_user_id``/``global_roles``。
    """
    if not isinstance(actor, Mapping):
        return False
    if actor.get("is_admin") is True or actor.get("admin") is True:
        return True
    if actor.get("admin_user_id"):
        return True
    roles = actor.get("global_roles") or actor.get("admin_roles")
    if isinstance(roles, str):
        roles = [roles]
    return any(str(role) in {"owner", "admin", "operator"} for role in (roles or []))


def can_manage(actor: Any, row: Mapping[str, Any]) -> bool:
    if is_admin(actor):
        return True
    uid = actor_id(actor)
    if uid and uid == str(row.get("user_id") or ""):
        return True
    org_id = str(row.get("org_id") or "")
    if org_id and isinstance(actor, Mapping):
        org_roles = actor.get("org_roles")
        if isinstance(org_roles, Mapping) and org_roles.get(org_id) in {"owner", "admin"}:
            return True
        org_ids = actor.get("admin_org_ids") or ()
        if isinstance(org_ids, str):
            org_ids = [org_ids]
        if org_id in {str(item) for item in org_ids}:
            return True
    return False


def require_admin(actor: Any) -> None:
    if not is_admin(actor):
        raise MCPError(403, "ADMIN_REQUIRED", "需要管理员或审核员权限")


def require_manage(actor: Any, row: Mapping[str, Any]) -> None:
    if not can_manage(actor, row):
        # 对非所有者隐藏资源是否存在；管理员入口另行返回 ADMIN_REQUIRED。
        raise MCPError(404, "MCP_RESOURCE_NOT_FOUND", "MCP 资源不存在或无权访问")


def issue_key(
    connection,
    *,
    application_id: str,
    user_id: str,
    org_id: str | None = None,
    name: str = "default",
    scopes: Any = None,
    rpm: int = DEFAULT_RPM,
    expires_at_ms: int | None = None,
    created_by: str = "system",
    rotated_from_key_id: str | None = None,
    now: int | None = None,
) -> tuple[str, dict[str, Any]]:
    """低层签发函数；调用方必须已完成业务权限/事务校验。

    返回 ``(明文 key, 不含 hash 的 key view)``。调用方应把明文仅放入一次性
    响应或加密领取记录，不得写日志。
    """
    if not application_id or not user_id:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "KEY_OWNER_REQUIRED", "Key 必须绑定申请和用户")
    try:
        rpm_value = int(rpm)
    except (TypeError, ValueError) as exc:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "RPM_INVALID", "rpm 必须是整数") from exc
    if rpm_value < 0 or rpm_value > MAX_RPM:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "RPM_INVALID", f"rpm 必须在 0–{MAX_RPM} 之间，0 表示不限制")
    if expires_at_ms is not None and int(expires_at_ms) <= int(now if now is not None else now_ms()):
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "EXPIRY_INVALID", "过期时间必须晚于当前时间")
    scope_values = normalize_scopes(scopes)
    handle = secrets.token_hex(6)
    prefix = f"{KEY_PREFIX}_{handle}"
    secret = secrets.token_urlsafe(32)
    plaintext = f"{prefix}_{secret}"
    key_id = new_id()
    at = int(now if now is not None else now_ms())
    connection.execute(
        """INSERT INTO mcp_api_keys
        (id,application_id,user_id,org_id,name,prefix,key_hash,scopes_json,rpm,status,
         expires_at_ms,created_by,created_at_ms,rotated_from_key_id)
        VALUES(?,?,?,?,?,?,?,?,?,'active',?,?,?,?)""",
        (
            key_id, application_id, user_id, org_id, str(name or "default")[:80], prefix,
            hash_key(plaintext), json.dumps(scope_values, ensure_ascii=False), rpm_value,
            expires_at_ms, str(created_by or "system"), at, rotated_from_key_id,
        ),
    )
    row = connection.execute("SELECT * FROM mcp_api_keys WHERE id=?", (key_id,)).fetchone()
    return plaintext, key_view(row)


def authenticate(connection, authorization: str | None, *, now: int | None = None) -> dict[str, Any]:
    """校验 Bearer/原始 key，并返回带 ``scopes`` 的安全 key 字典。"""
    raw = (authorization or "").strip()
    if raw.lower().startswith("bearer "):
        raw = raw[7:].strip()
    parts = raw.split("_", 2)
    if len(parts) != 3 or parts[0] != KEY_PREFIX or not parts[1] or not parts[2]:
        raise MCPError(401, "INVALID_API_KEY", "缺少或格式错误的 MCP API Key",
                       extra={"www_authenticate": "Bearer"})
    prefix = f"{KEY_PREFIX}_{parts[1]}"
    row = connection.execute("SELECT * FROM mcp_api_keys WHERE prefix=?", (prefix,)).fetchone()
    if row is None:
        raise MCPError(401, "INVALID_API_KEY", "MCP API Key 无效或已吊销",
                       extra={"www_authenticate": "Bearer"})
    stored_hash = row["key_hash"]
    if not hmac.compare_digest(hash_key(raw), stored_hash):
        raise MCPError(401, "INVALID_API_KEY", "MCP API Key 无效或已吊销",
                       extra={"www_authenticate": "Bearer"})
    status = row["status"]
    if row["revoked_at_ms"] is not None or status == "revoked":
        raise MCPError(401, "KEY_REVOKED", "MCP API Key 已吊销",
                       extra={"www_authenticate": "Bearer"})
    if row["suspended_at_ms"] is not None or status == "suspended":
        raise MCPError(401, "KEY_SUSPENDED", "MCP API Key 已暂停",
                       extra={"www_authenticate": "Bearer"})
    if status != "active":
        raise MCPError(401, "INVALID_API_KEY", "MCP API Key 不可用",
                       extra={"www_authenticate": "Bearer"})
    expires_at = row["expires_at_ms"]
    if expires_at is not None and int(expires_at) <= int(now if now is not None else now_ms()):
        raise MCPError(401, "KEY_EXPIRED", "MCP API Key 已过期",
                       extra={"www_authenticate": "Bearer"})
    at = int(now if now is not None else now_ms())
    connection.execute("UPDATE mcp_api_keys SET last_used_at_ms=? WHERE id=?", (at, row["id"]))
    result = dict(row)
    result["scopes"] = parse_scopes(row)
    return result


def require_scope(key: Mapping[str, Any], scope: str) -> None:
    if scope not in set(key.get("scopes") or parse_scopes(key)):
        raise MCPError(
            403, "INSUFFICIENT_SCOPE", f"Key 缺少 scope：{scope}",
            extra={"required_scope": scope},
        )


def check_rpm(key: Mapping[str, Any], *, now: float | None = None) -> None:
    limit = int(key.get("rpm") or NO_RPM)
    if limit <= 0:
        return
    monotonic = time.monotonic() if now is None else float(now)
    key_id = str(key["id"])
    with _RPM_LOCK:
        window = _RPM_WINDOWS[key_id]
        while window and monotonic - window[0] >= RATE_WINDOW_SECONDS:
            window.popleft()
        if len(window) >= limit:
            retry_after = max(
                MIN_RETRY_AFTER_SECONDS,
                int(RATE_WINDOW_SECONDS - (monotonic - window[0])) + 1,
            )
            raise MCPError(
                HTTP_TOO_MANY_REQUESTS, "RATE_LIMITED", f"该 Key 每分钟最多 {limit} 次请求",
                extra={"retry_after": retry_after},
            )
        window.append(monotonic)


def reset_rate_windows() -> None:
    """测试隔离用；生产无需调用。"""
    with _RPM_LOCK:
        _RPM_WINDOWS.clear()


def get_key_row(connection, key_id: str) -> Any:
    row = connection.execute("SELECT * FROM mcp_api_keys WHERE id=?", (key_id,)).fetchone()
    if row is None:
        raise MCPError(404, "KEY_NOT_FOUND", "MCP Key 不存在")
    return row


def list_keys(connection, *, actor: Any, user_id: str | None = None,
              application_id: str | None = None) -> list[dict[str, Any]]:
    if is_admin(actor):
        clauses: list[str] = []
        params: list[Any] = []
        if user_id:
            clauses.append("user_id=?")
            params.append(user_id)
        if application_id:
            clauses.append("application_id=?")
            params.append(application_id)
        where = " WHERE " + " AND ".join(clauses) if clauses else ""
        rows = connection.execute(
            f"SELECT * FROM mcp_api_keys{where} ORDER BY created_at_ms DESC", tuple(params)
        ).fetchall()
        return [key_view(row) for row in rows]
    uid = actor_id(actor)
    if not uid:
        raise MCPError(401, "UNAUTHORIZED", "需要登录")
    rows = connection.execute(
        "SELECT * FROM mcp_api_keys WHERE user_id=? ORDER BY created_at_ms DESC", (uid,)
    ).fetchall()
    result = []
    for row in rows:
        item = key_view(row)
        if application_id and item["application_id"] != application_id:
            continue
        result.append(item)
    return result


def revoke_key(connection, key_id: str, *, actor: Any, reason: str = "",
               now: int | None = None) -> dict[str, Any]:
    row = get_key_row(connection, key_id)
    value = dict(row)
    require_manage(actor, value)
    at = int(now if now is not None else now_ms())
    if value["revoked_at_ms"] is None:
        connection.execute(
            """UPDATE mcp_api_keys SET status='revoked',revoked_at_ms=?,revoked_by=?,
               revoke_reason=? WHERE id=?""",
            (at, actor_id(actor) or "system", str(reason)[:500], key_id),
        )
        connection.execute(
            "UPDATE mcp_developer_applications SET active_key_id=NULL,updated_at_ms=? "
            "WHERE id=? AND active_key_id=?",
            (at, value["application_id"], key_id),
        )
        write_audit(
            connection, action="key.revoke", result="success", key=value,
            actor=actor, detail={"reason": str(reason)[:200]}, now=at,
        )
    return key_view(get_key_row(connection, key_id))


def rotate_key(
    connection,
    key_id: str,
    *,
    actor: Any,
    expires_at_ms: int | None = None,
    now: int | None = None,
) -> dict[str, Any]:
    """立即吊销旧 Key 并签发同族新 Key；旧明文不会再次返回。"""
    old = dict(get_key_row(connection, key_id))
    require_manage(actor, old)
    if old["status"] != "active" or old["revoked_at_ms"] is not None or old["suspended_at_ms"] is not None:
        raise MCPError(409, "KEY_NOT_ACTIVE", "只有未吊销、未暂停的 Key 可以轮换")
    at = int(now if now is not None else now_ms())
    plaintext, created = issue_key(
        connection,
        application_id=old["application_id"], user_id=old["user_id"], org_id=old["org_id"],
        name=old["name"], scopes=parse_scopes(old), rpm=old["rpm"],
        expires_at_ms=expires_at_ms, created_by=actor_id(actor) or "system",
        rotated_from_key_id=key_id, now=at,
    )
    connection.execute(
        """UPDATE mcp_api_keys SET status='revoked',revoked_at_ms=?,revoked_by=?,
           revoke_reason='rotated',replaced_by_key_id=? WHERE id=?""",
        (at, actor_id(actor) or "system", created["id"], key_id),
    )
    connection.execute(
        "UPDATE mcp_developer_applications SET active_key_id=?,issued_count=issued_count+1,"
        "updated_at_ms=? WHERE id=? AND active_key_id=?",
        (created["id"], at, old["application_id"], key_id),
    )
    write_audit(connection, action="key.rotate", result="success", key=old, actor=actor,
                detail={"replacement_key_id": created["id"]}, now=at)
    write_audit(connection, action="key.issue", result="success", key=created, actor=actor,
                detail={"rotated_from_key_id": key_id}, now=at)
    return {"key": plaintext, "key_info": created, "plaintext_shown_once": True}


def pause_key(connection, key_id: str, *, actor: Any, reason: str = "",
              now: int | None = None) -> dict[str, Any]:
    require_admin(actor)
    row = dict(get_key_row(connection, key_id))
    if row["revoked_at_ms"] is not None:
        raise MCPError(409, "KEY_REVOKED", "已吊销的 Key 不能暂停")
    at = int(now if now is not None else now_ms())
    if row["suspended_at_ms"] is None:
        connection.execute(
            "UPDATE mcp_api_keys SET status='suspended',suspended_at_ms=?,suspended_by=? WHERE id=?",
            (at, actor_id(actor) or "admin", key_id),
        )
        write_audit(connection, action="key.pause", result="success", key=row, actor=actor,
                    detail={"reason": str(reason)[:200]}, now=at)
    return key_view(get_key_row(connection, key_id))


def resume_key(connection, key_id: str, *, actor: Any, reason: str = "",
               now: int | None = None) -> dict[str, Any]:
    require_admin(actor)
    row = dict(get_key_row(connection, key_id))
    if row["revoked_at_ms"] is not None:
        raise MCPError(409, "KEY_REVOKED", "已吊销的 Key 不能恢复")
    at = int(now if now is not None else now_ms())
    if row["status"] != "active":
        connection.execute(
            """UPDATE mcp_api_keys SET status='active',suspended_at_ms=NULL,suspended_by=NULL,
               resume_reason=? WHERE id=?""",
            (str(reason)[:500], key_id),
        )
        write_audit(connection, action="key.resume", result="success", key=row, actor=actor,
                    detail={"reason": str(reason)[:200]}, now=at)
    return key_view(get_key_row(connection, key_id))


def update_key_policy(
    connection,
    key_id: str,
    *,
    actor: Any,
    scopes: Any = None,
    rpm: Any = None,
    reason: str = "",
    now: int | None = None,
) -> dict[str, Any]:
    """管理员调整现有 Key 的 scope/RPM；不轮换明文，立即对下一次请求生效。"""
    require_admin(actor)
    row = dict(get_key_row(connection, key_id))
    if row["revoked_at_ms"] is not None:
        raise MCPError(409, "KEY_REVOKED", "已吊销的 Key 不能调整策略")
    if scopes is None and rpm is None:
        raise MCPError(422, "POLICY_EMPTY", "至少提供 scopes 或 rpm")
    scope_values = parse_scopes(row) if scopes is None else normalize_scopes(scopes)
    if rpm is None:
        rpm_value = int(row["rpm"])
    else:
        try:
            rpm_value = int(rpm)
        except (TypeError, ValueError) as exc:
            raise MCPError(422, "RPM_INVALID", "rpm 必须是整数") from exc
        if rpm_value < 0 or rpm_value > MAX_RPM:
            raise MCPError(422, "RPM_INVALID", f"rpm 必须在 0–{MAX_RPM} 之间，0 表示不限制")
    at = int(now if now is not None else now_ms())
    connection.execute(
        "UPDATE mcp_api_keys SET scopes_json=?,rpm=? WHERE id=?",
        (json.dumps(scope_values, ensure_ascii=False), rpm_value, key_id),
    )
    write_audit(
        connection, action="key.policy.update", result="success", key=row, actor=actor,
        detail={
            "reason": str(reason)[:200],
            "before": {"scopes": parse_scopes(row), "rpm": int(row["rpm"])},
            "after": {"scopes": scope_values, "rpm": rpm_value},
        },
        now=at,
    )
    return key_view(get_key_row(connection, key_id))


def key_view(row: Any) -> dict[str, Any]:
    """白名单视图；任何 GET/审计/日志都不包含 hash 或明文。"""
    value = dict(row)
    return {
        "id": value["id"],
        "application_id": value["application_id"],
        "user_id": value["user_id"],
        "org_id": value.get("org_id"),
        "name": value.get("name") or "default",
        "prefix": value["prefix"],
        "scopes": parse_scopes(value),
        "rpm": int(value.get("rpm") or 0),
        "status": value.get("status"),
        "expires_at_ms": value.get("expires_at_ms"),
        "last_used_at_ms": value.get("last_used_at_ms"),
        "created_at_ms": value["created_at_ms"],
        "revoked_at_ms": value.get("revoked_at_ms"),
        "revoked_by": value.get("revoked_by"),
        "revoke_reason": value.get("revoke_reason") or "",
        "suspended_at_ms": value.get("suspended_at_ms"),
        "suspended_by": value.get("suspended_by"),
        "rotated_from_key_id": value.get("rotated_from_key_id"),
        "replaced_by_key_id": value.get("replaced_by_key_id"),
    }


def safe_request_id(value: str | None) -> str:
    candidate = str(value or "").strip()
    if _REQUEST_ID_RE.fullmatch(candidate):
        return candidate
    return f"req_{secrets.token_hex(12)}"


def _sanitize(value: Any, depth: int = 0) -> Any:
    if depth > 4:
        return "[truncated]"
    if isinstance(value, Mapping):
        cleaned = {}
        for key, item in value.items():
            name = str(key).lower()
            if any(fragment in name for fragment in _SENSITIVE_DETAIL_FRAGMENTS):
                cleaned[str(key)] = "[redacted]"
            else:
                cleaned[str(key)] = _sanitize(item, depth + 1)
        return cleaned
    if isinstance(value, (list, tuple)):
        return [_sanitize(item, depth + 1) for item in list(value)[:50]]
    if isinstance(value, str):
        return _SECRET_TEXT_RE.sub("[redacted]", value)[:500]
    if isinstance(value, (int, float, bool)) or value is None:
        return value
    return f"[{type(value).__name__}]"


def write_audit(
    connection,
    *,
    action: str,
    result: str,
    key: Mapping[str, Any] | None = None,
    actor: Any = None,
    key_id: str | None = None,
    application_id: str | None = None,
    user_id: str | None = None,
    org_id: str | None = None,
    request_id: str | None = None,
    tool_name: str | None = None,
    http_status: int | None = None,
    duration_ms: int | None = None,
    detail: Mapping[str, Any] | None = None,
    now: int | None = None,
) -> str:
    """只写结构化元数据；敏感 detail 字段会被脱敏，绝不记录明文 Key。"""
    key_value = key or {}
    audit_id = new_id()
    at = int(now if now is not None else now_ms())
    connection.execute(
        """INSERT INTO mcp_key_audit
        (id,key_id,application_id,user_id,org_id,action,request_id,tool_name,result,
         http_status,duration_ms,detail_json,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (
            audit_id,
            key_id or key_value.get("id"),
            application_id or key_value.get("application_id"),
            user_id or key_value.get("user_id") or (actor_id(actor) if not is_admin(actor) else None),
            org_id or key_value.get("org_id"), action, request_id, tool_name, result,
            http_status, duration_ms,
            json.dumps(_sanitize(detail or {}), ensure_ascii=False, sort_keys=True), at,
        ),
    )
    return audit_id
