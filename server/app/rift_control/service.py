"""裂隙行动官网管控业务层：规则状态、签名信封、审计/遥测与入场强制。

表结构（惰性 ``CREATE TABLE IF NOT EXISTS``，只用 TEXT/INTEGER 与表级
UNIQUE 约束，便于 SQLite 与 app.sqlcompat 的 MySQL 方言翻译）：

* ``rift_control_state``：单行（id='global'）键值状态，保存 rules/manifest 及其版本；
* ``rift_audit``：用户与后台审计事件，``UNIQUE (user_id, idem_key)`` 幂等；
* ``rift_telemetry``：客户端遥测事件，``UNIQUE (user_id, idem_key)`` 幂等。

默认状态版本均为 1。所有写入函数只执行 SQL，事务提交由调用方负责。
"""
from __future__ import annotations

from datetime import datetime, timedelta, timezone
import json
import secrets
from typing import Any

from ..errors import ApiError
from . import signing

TZ = timezone(timedelta(hours=8))
STATE_ID = "global"

ALLOWED_MAPS: tuple[str, ...] = ("desert", "spacebase")
ALLOWED_TIERS: tuple[str, ...] = ("scout", "raid", "abyss")

AUDIT_ACTIONS: frozenset[str] = frozenset({
    "game_enter_requested",
    "game_enter_ok",
    "game_enter_failed",
    "game_settled",
    "game_abandoned",
    "rules_applied",
    "client_started",
    "client_exit",
    "redemption_requested",
})

SENSITIVE_KEYS: frozenset[str] = frozenset({
    "password", "passwd", "token", "access_token", "refresh_token",
    "authorization", "cookie", "email", "phone", "secret",
})

AUDIT_DETAIL_MAX_BYTES = 4096
TELEMETRY_MAX_BYTES = 8192
TELEMETRY_RATE_LIMIT_PER_MINUTE = 60
TELEMETRY_WINDOW_SECONDS = 60
DEFAULT_LIST_LIMIT = 50
IDEM_KEY_MAX_LENGTH = 120
NOTICE_MAX_LENGTH = 200
RUN_ID_MAX_LENGTH = 80

DEFAULT_RULES: dict = {
    "kill_switch": False,
    "allowed_maps": ["desert", "spacebase"],
    "allowed_tiers": ["scout", "raid", "abyss"],
    "notice": "官网管控已连接",
    "anti_cheat": {"min_integrity_score": 60, "max_kills_per_min": 10},
}

DEFAULT_MANIFEST: dict = {
    "game": "RiftStrike",
    "title": "裂隙行动",
    "platform": "windows-x64",
    "desktop_only": True,
    "client_version": "1.0.0",
    "channel": "desktop",
    "download_path": "/downloads/RiftStrikeUE5_1.0.0_x64-win64.zip",
    "rules_endpoint": "/api/v1/rift/rules",
    "manifest_endpoint": "/api/v1/rift/manifest",
}

SCHEMA_STATEMENTS: tuple[str, ...] = (
    """CREATE TABLE IF NOT EXISTS rift_control_state (
        id TEXT PRIMARY KEY,
        rules_json TEXT NOT NULL,
        rules_version INTEGER NOT NULL,
        manifest_json TEXT NOT NULL,
        manifest_version INTEGER NOT NULL,
        updated_at TEXT NOT NULL,
        updated_by TEXT NOT NULL
    )""",
    """CREATE TABLE IF NOT EXISTS rift_audit (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        org_id TEXT NOT NULL,
        action TEXT NOT NULL,
        run_id TEXT NOT NULL,
        detail_json TEXT NOT NULL,
        idem_key TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (user_id, idem_key)
    )""",
    """CREATE TABLE IF NOT EXISTS rift_telemetry (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        org_id TEXT NOT NULL,
        event TEXT NOT NULL,
        run_id TEXT NOT NULL,
        payload_json TEXT NOT NULL,
        idem_key TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (user_id, idem_key)
    )""",
)


def now_iso() -> str:
    return datetime.now(TZ).isoformat(timespec="seconds")


def new_id(prefix: str) -> str:
    return f"{prefix}_{secrets.token_hex(10)}"


def _dumps(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def _loads(raw: Any, fallback: Any) -> Any:
    if isinstance(raw, (dict, list)):
        return raw
    if not raw:
        return fallback
    try:
        parsed = json.loads(raw)
    except (TypeError, ValueError):
        return fallback
    return parsed if isinstance(parsed, type(fallback)) else fallback


# ---------------------------------------------------------------------------
# Schema 与状态
# ---------------------------------------------------------------------------

def _insert_default_state(connection) -> None:
    at = now_iso()
    try:
        connection.execute(
            """INSERT INTO rift_control_state
            (id, rules_json, rules_version, manifest_json, manifest_version, updated_at, updated_by)
            VALUES (?, ?, 1, ?, 1, ?, ?)""",
            (STATE_ID, _dumps(DEFAULT_RULES), _dumps(DEFAULT_MANIFEST), at, "system"),
        )
    except Exception:
        # 并发初始化：若另一请求已写入状态行则视为成功，否则原样抛出。
        row = connection.execute(
            "SELECT id FROM rift_control_state WHERE id=?", (STATE_ID,)
        ).fetchone()
        if row is None:
            raise


def ensure_schema(connection) -> None:
    """惰性建表与默认状态种子；sqlite3 与 app.sqlcompat 连接均可用。"""
    try:
        connection.execute(
            "SELECT (SELECT COUNT(*) FROM rift_control_state), "
            "(SELECT COUNT(*) FROM rift_audit), "
            "(SELECT COUNT(*) FROM rift_telemetry)"
        ).fetchone()
    except Exception:
        for statement in SCHEMA_STATEMENTS:
            connection.execute(statement)
    existing = connection.execute(
        "SELECT id FROM rift_control_state WHERE id=?", (STATE_ID,)
    ).fetchone()
    if existing is None:
        _insert_default_state(connection)


def get_state(connection) -> dict:
    ensure_schema(connection)
    row = connection.execute(
        "SELECT * FROM rift_control_state WHERE id=?", (STATE_ID,)
    ).fetchone()
    if row is None:
        raise ApiError(500, "RIFT_STATE_MISSING", "裂隙行动管控状态缺失")
    rules = _loads(row["rules_json"], DEFAULT_RULES)
    manifest = _loads(row["manifest_json"], DEFAULT_MANIFEST)
    return {
        "rules": rules if isinstance(rules, dict) else dict(DEFAULT_RULES),
        "rules_version": int(row["rules_version"]),
        "manifest": manifest if isinstance(manifest, dict) else dict(DEFAULT_MANIFEST),
        "manifest_version": int(row["manifest_version"]),
        "updated_at": row["updated_at"],
        "updated_by": row["updated_by"],
    }


def rules_payload(state: dict) -> dict:
    payload = dict(state["rules"])
    payload["rules_version"] = int(state["rules_version"])
    return payload


def manifest_payload(state: dict) -> dict:
    payload = dict(state["manifest"])
    payload["rules_version"] = int(state["rules_version"])
    payload["generated_at"] = now_iso()
    return payload


def rules_envelope(connection, settings) -> dict:
    state = get_state(connection)
    return signing.sign_envelope(rules_payload(state), settings)


def manifest_envelope(connection, settings) -> dict:
    state = get_state(connection)
    return signing.sign_envelope(manifest_payload(state), settings)


# ---------------------------------------------------------------------------
# 入场强制（由 ecosystem.service.game_enter 调用）
# ---------------------------------------------------------------------------

def enforce_game_enter(connection, map_code: str, tier: str) -> dict:
    """官方规则强制：kill-switch 优先，其次地图/层级白名单；不通过即抛 ApiError。"""
    state = get_state(connection)
    rules = state["rules"]
    if rules.get("kill_switch") is True:
        raise ApiError(423, "RIFT_CONTROL_KILL_SWITCH", "官方已暂停裂隙行动入场")
    allowed_maps = rules.get("allowed_maps")
    allowed_tiers = rules.get("allowed_tiers")
    if (
        not isinstance(allowed_maps, list)
        or not isinstance(allowed_tiers, list)
        or map_code not in allowed_maps
        or tier not in allowed_tiers
    ):
        raise ApiError(403, "RIFT_CONTROL_MAP_BLOCKED", "官方规则未开放该行动")
    return {"map": map_code, "tier": tier, "rules_version": state["rules_version"]}


# ---------------------------------------------------------------------------
# 规则更新（后台 CAS）
# ---------------------------------------------------------------------------

def _validate_choice_list(value: Any, allowed: tuple[str, ...], field: str) -> list[str]:
    if not isinstance(value, list) or not value:
        raise ApiError(422, "RIFT_RULES_INVALID", f"{field} 必须是非空数组")
    cleaned: list[str] = []
    for item in value:
        if not isinstance(item, str) or item not in allowed:
            raise ApiError(
                422, "RIFT_RULES_INVALID",
                f"{field} 只能包含：{'/'.join(allowed)}",
            )
        if item not in cleaned:
            cleaned.append(item)
    return cleaned


def update_rules(connection, settings, actor: str, payload: dict) -> dict:
    state = get_state(connection)
    current_version = int(state["rules_version"])
    expected_version = int(payload.get("expected_version"))
    if expected_version != current_version:
        raise ApiError(409, "RIFT_RULES_VERSION_CONFLICT", "规则版本已变化，请刷新后重试")

    rules = dict(state["rules"])
    changes: dict = {}
    if payload.get("kill_switch") is not None:
        rules["kill_switch"] = bool(payload["kill_switch"])
        changes["kill_switch"] = rules["kill_switch"]
    if payload.get("allowed_maps") is not None:
        maps = _validate_choice_list(payload["allowed_maps"], ALLOWED_MAPS, "allowed_maps")
        rules["allowed_maps"] = maps
        changes["allowed_maps"] = maps
    if payload.get("allowed_tiers") is not None:
        tiers = _validate_choice_list(payload["allowed_tiers"], ALLOWED_TIERS, "allowed_tiers")
        rules["allowed_tiers"] = tiers
        changes["allowed_tiers"] = tiers
    if payload.get("notice") is not None:
        notice = payload["notice"]
        if not isinstance(notice, str) or len(notice) > NOTICE_MAX_LENGTH:
            raise ApiError(422, "RIFT_RULES_INVALID", f"notice 长度不能超过 {NOTICE_MAX_LENGTH}")
        rules["notice"] = notice
        changes["notice"] = notice

    new_version = current_version + 1
    at = now_iso()
    updated = connection.execute(
        """UPDATE rift_control_state
        SET rules_json=?, rules_version=?, updated_at=?, updated_by=?
        WHERE id=? AND rules_version=?""",
        (_dumps(rules), new_version, at, actor, STATE_ID, current_version),
    )
    if getattr(updated, "rowcount", 0) != 1:
        raise ApiError(409, "RIFT_RULES_VERSION_CONFLICT", "规则版本已变化，请刷新后重试")

    detail = {
        "expected_version": expected_version,
        "rules_version": new_version,
        "changes": changes,
        "rules": rules,
    }
    audit_id = new_id("raud")
    connection.execute(
        """INSERT INTO rift_audit
        (id, user_id, org_id, action, run_id, detail_json, idem_key, created_at)
        VALUES (?, ?, '', 'rules_updated', '', ?, ?, ?)""",
        (audit_id, actor, _dumps(detail), f"admin-rules-v{new_version}", at),
    )
    new_state = get_state(connection)
    return signing.sign_envelope(rules_payload(new_state), settings)


# ---------------------------------------------------------------------------
# 用户审计与遥测
# ---------------------------------------------------------------------------

def _existing_audit(connection, user_id: str, idem_key: str):
    return connection.execute(
        "SELECT * FROM rift_audit WHERE user_id=? AND idem_key=?",
        (user_id, idem_key),
    ).fetchone()


def record_audit(
    connection,
    *,
    user_id: str,
    org_id: str,
    idem_key: str,
    action: str,
    run_id: str = "",
    detail: dict | None = None,
) -> dict:
    ensure_schema(connection)
    existing = _existing_audit(connection, user_id, idem_key)
    if existing is not None:
        if existing["action"] != action:
            raise ApiError(409, "RIFT_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同操作")
        return {
            "audit_id": existing["id"],
            "recorded": True,
            "duplicate": True,
            "created_at": existing["created_at"],
        }
    if action not in AUDIT_ACTIONS:
        raise ApiError(422, "RIFT_ACTION_INVALID", "未知的审计动作")
    run = str(run_id or "")
    if len(run) > RUN_ID_MAX_LENGTH:
        raise ApiError(422, "RIFT_RUN_ID_INVALID", f"run_id 长度不能超过 {RUN_ID_MAX_LENGTH}")
    detail_value = detail if isinstance(detail, dict) else {}
    detail_json = _dumps(detail_value)
    if len(detail_json.encode("utf-8")) > AUDIT_DETAIL_MAX_BYTES:
        raise ApiError(413, "RIFT_AUDIT_DETAIL_TOO_LARGE", "审计详情超过 4096 字节上限")
    audit_id = new_id("raud")
    at = now_iso()
    try:
        connection.execute(
            """INSERT INTO rift_audit
            (id, user_id, org_id, action, run_id, detail_json, idem_key, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
            (audit_id, user_id, org_id, action, run, detail_json, idem_key, at),
        )
    except Exception:
        # 并发同键写入：唯一索引兜底，读到已存在行时按幂等语义返回。
        existing = _existing_audit(connection, user_id, idem_key)
        if existing is None:
            raise
        if existing["action"] != action:
            raise ApiError(409, "RIFT_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同操作")
        return {
            "audit_id": existing["id"],
            "recorded": True,
            "duplicate": True,
            "created_at": existing["created_at"],
        }
    return {"audit_id": audit_id, "recorded": True, "duplicate": False, "created_at": at}


def strip_sensitive(value: Any) -> Any:
    """递归移除敏感键（大小写无关，dict 与 list 内均处理）。"""
    if isinstance(value, dict):
        cleaned = {}
        for key, item in value.items():
            if str(key).strip().lower() in SENSITIVE_KEYS:
                continue
            cleaned[key] = strip_sensitive(item)
        return cleaned
    if isinstance(value, list):
        return [strip_sensitive(item) for item in value]
    return value


def _existing_telemetry(connection, user_id: str, idem_key: str):
    return connection.execute(
        "SELECT * FROM rift_telemetry WHERE user_id=? AND idem_key=?",
        (user_id, idem_key),
    ).fetchone()


def _telemetry_rate_limited(connection, user_id: str) -> bool:
    cutoff = (datetime.now(TZ) - timedelta(seconds=TELEMETRY_WINDOW_SECONDS)).isoformat(timespec="seconds")
    count = connection.execute(
        "SELECT COUNT(*) FROM rift_telemetry WHERE user_id=? AND created_at>=?",
        (user_id, cutoff),
    ).fetchone()[0]
    return int(count) >= TELEMETRY_RATE_LIMIT_PER_MINUTE


def record_telemetry(
    connection,
    *,
    user_id: str,
    org_id: str,
    idem_key: str,
    event: str,
    run_id: str = "",
    payload: dict | None = None,
) -> dict:
    ensure_schema(connection)
    existing = _existing_telemetry(connection, user_id, idem_key)
    if existing is not None:
        if existing["event"] != event:
            raise ApiError(409, "RIFT_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同事件")
        return {
            "telemetry_id": existing["id"],
            "accepted": True,
            "duplicate": True,
            "created_at": existing["created_at"],
        }
    run = str(run_id or "")
    if len(run) > RUN_ID_MAX_LENGTH:
        raise ApiError(422, "RIFT_RUN_ID_INVALID", f"run_id 长度不能超过 {RUN_ID_MAX_LENGTH}")
    if _telemetry_rate_limited(connection, user_id):
        raise ApiError(429, "RIFT_TELEMETRY_RATE_LIMIT", "遥测上报过于频繁，请稍后再试")
    sanitized = strip_sensitive(payload if isinstance(payload, dict) else {})
    payload_json = _dumps(sanitized)
    if len(payload_json.encode("utf-8")) > TELEMETRY_MAX_BYTES:
        raise ApiError(413, "RIFT_TELEMETRY_TOO_LARGE", "遥测负载超过 8192 字节上限")
    telemetry_id = new_id("rtel")
    at = now_iso()
    try:
        connection.execute(
            """INSERT INTO rift_telemetry
            (id, user_id, org_id, event, run_id, payload_json, idem_key, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
            (telemetry_id, user_id, org_id, event, run, payload_json, idem_key, at),
        )
    except Exception:
        existing = _existing_telemetry(connection, user_id, idem_key)
        if existing is None:
            raise
        if existing["event"] != event:
            raise ApiError(409, "RIFT_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同事件")
        return {
            "telemetry_id": existing["id"],
            "accepted": True,
            "duplicate": True,
            "created_at": existing["created_at"],
        }
    return {"telemetry_id": telemetry_id, "accepted": True, "duplicate": False, "created_at": at}


# ---------------------------------------------------------------------------
# 后台读取
# ---------------------------------------------------------------------------

def _audit_view(row) -> dict:
    return {
        "id": row["id"],
        "audit_id": row["id"],
        "user_id": row["user_id"],
        "org_id": row["org_id"],
        "action": row["action"],
        "run_id": row["run_id"],
        "detail": _loads(row["detail_json"], {}),
        "idem_key": row["idem_key"],
        "created_at": row["created_at"],
    }


def _telemetry_view(row) -> dict:
    return {
        "id": row["id"],
        "telemetry_id": row["id"],
        "user_id": row["user_id"],
        "org_id": row["org_id"],
        "event": row["event"],
        "run_id": row["run_id"],
        "payload": _loads(row["payload_json"], {}),
        "idem_key": row["idem_key"],
        "created_at": row["created_at"],
    }


def list_audit(connection, limit: int = DEFAULT_LIST_LIMIT) -> list[dict]:
    ensure_schema(connection)
    rows = connection.execute(
        "SELECT * FROM rift_audit ORDER BY created_at DESC, id DESC LIMIT ?",
        (int(limit),),
    ).fetchall()
    return [_audit_view(row) for row in rows]


def list_telemetry(connection, limit: int = DEFAULT_LIST_LIMIT) -> list[dict]:
    ensure_schema(connection)
    rows = connection.execute(
        "SELECT * FROM rift_telemetry ORDER BY created_at DESC, id DESC LIMIT ?",
        (int(limit),),
    ).fetchall()
    return [_telemetry_view(row) for row in rows]


def admin_overview(connection, settings) -> dict:
    ensure_schema(connection)
    state = get_state(connection)
    audit_count = int(connection.execute("SELECT COUNT(*) FROM rift_audit").fetchone()[0] or 0)
    telemetry_count = int(connection.execute("SELECT COUNT(*) FROM rift_telemetry").fetchone()[0] or 0)
    try:
        users_count = int(connection.execute("SELECT COUNT(*) FROM mt_users").fetchone()[0] or 0)
    except Exception:
        users_count = 0
    return {
        "rules": signing.sign_envelope(rules_payload(state), settings),
        "manifest": signing.sign_envelope(manifest_payload(state), settings),
        "counts": {
            "audit": audit_count,
            "telemetry": telemetry_count,
            "users": users_count,
        },
        "recent_audit": list_audit(connection, 30),
        "recent_telemetry": list_telemetry(connection, 30),
        "key_id": signing.key_id(settings),
        "rules_version": int(state["rules_version"]),
        "manifest_version": int(state["manifest_version"]),
    }

